//! The production client (T12.13, ADR-0213; spec BLD-050, BLD-051): an application mode for
//! the workshop covering the window: a header (who is signed in, the order and step, help), a
//! menu, the dashboard of the order's work steps and the work list of the current step. Order
//! management and the settings sit behind the administration's access code, which the server
//! checks along with the caller's role.

use eframe::egui;
use seized_core::prod_admin::{ProductionSettings, SettingsChange};
use seized_core::prod_order::{OrderSummary, WorkState, WorkStep};
use seized_core::prod_work::{ItemRef, WorkAction};

use crate::prod_order_ui::ProductionView;
use crate::state::AppState;

/// The production client's state.
#[derive(Debug, Clone, Default)]
pub struct ProductionClient {
    /// The access code that opened the administration; none while it is closed.
    pub admin_code: Option<String>,
    /// The access code field.
    pub code: String,
    /// The order overview, when management is open.
    pub orders: Option<Vec<OrderSummary>>,
    /// The settings being edited, when open, with a new access code if one is typed.
    pub settings: Option<ProductionSettings>,
    pub new_code: String,
    /// The scan field of the components step (BLD-036).
    pub search: String,
    /// The connection edit dialog (BLD-038): the connections and the values typed.
    pub edit: Option<(Vec<usize>, std::collections::BTreeMap<String, String>)>,
    /// The annotations dialog (BLD-033): for the order (none) or the selected item.
    pub annotations: Option<Option<ItemRef>>,
    /// The comment being written, the file to attach and the mail recipients.
    pub comment: String,
    pub attach: String,
    pub mail_to: String,
    /// The tag to put on the item.
    pub tag: String,
    /// The monitoring, when open (BLD-049).
    pub monitoring: Option<seized_core::prod_check::Monitoring>,
    /// The workplace signed in at (BLD-048), and the sign-in fields.
    pub workplace: Option<seized_core::prod_devices::SignedIn>,
    pub workplace_id: u16,
    pub pin: String,
    /// What the connection labels carry and their separator (BLD-039).
    pub labels: seized_core::prod_devices::LabelSettings,
    /// The wire-fabrication machine's CSV to read (BLD-048).
    pub machine_file: String,
    /// The workflow switches and schemes from the server (BLD-045, BLD-046).
    pub workflow: seized_core::prod_schemes::WorkflowView,
    /// The user's own settings, kept on this computer (BLD-044, BLD-045).
    pub user: seized_core::prod_schemes::UserSettings,
    pub message: Option<String>,
}

/// A row of the work list (BLD-051).
#[derive(Debug, Clone, PartialEq)]
pub struct WorkRow {
    pub item: String,
    /// The cells of the chosen column scheme (BLD-047).
    pub cells: Vec<String>,
    pub state: WorkState,
}

impl AppState {
    fn production_client_of(&self) -> Result<seized_cloud::Client, String> {
        let c = crate::cloud_ui::load_connection(&self.config.root)
            .ok_or("Connect to the server first")?;
        self.cloud_client(&c)
    }

    /// Switches the application into the production client, or back (BLD-051).
    pub fn set_production_mode(&mut self, on: bool) {
        self.production_client = on.then(|| ProductionClient {
            user: load_user_settings(&self.config.root),
            ..ProductionClient::default()
        });
        if !on {
            self.production = None;
        }
    }

    /// The columns of the current step under the user's scheme (BLD-045, BLD-047).
    pub fn production_columns(&self) -> Vec<String> {
        let (Some(p), Some(step)) = (
            &self.production_client,
            self.production.as_ref().and_then(|v| v.step),
        ) else {
            return Vec::new();
        };
        let chosen = p.user.workflow.column_scheme.get(&step).map(String::as_str);
        p.workflow.schemes.columns(step, chosen)
    }

    /// Keeps the user's settings on this computer (BLD-044).
    pub fn production_save_user(&mut self) -> Result<(), String> {
        let user = self
            .production_client
            .as_ref()
            .ok_or("Open production")?
            .user
            .clone();
        save_user_settings(&self.config.root, &user)
    }

    /// Chooses column scheme `name` for the current step (BLD-045 AC: the columns change at
    /// once), kept in the user's settings.
    pub fn production_choose_columns(&mut self, name: &str) -> Result<(), String> {
        let step = self
            .production
            .as_ref()
            .and_then(|v| v.step)
            .ok_or("Open a work step")?;
        let p = self.production_client.as_mut().ok_or("Open production")?;
        if name == seized_core::prod_schemes::DEFAULT_SCHEME {
            p.user.workflow.column_scheme.remove(&step);
        } else {
            p.user.workflow.column_scheme.insert(step, name.to_string());
        }
        let user = p.user.clone();
        save_user_settings(&self.config.root, &user)
    }

    /// The values filter `field` offers in the current step (BLD-046: narrowed by the other
    /// filters with smart filter on).
    pub fn production_filter_choices(
        &self,
        field: seized_core::prod_schemes::FilterField,
    ) -> Vec<String> {
        let (Some(v), Some(p)) = (&self.production, &self.production_client) else {
            return Vec::new();
        };
        let Some(step) = v.step else {
            return Vec::new();
        };
        seized_core::prod_schemes::filter_choices(
            &v.order,
            step,
            &v.filter,
            field,
            p.workflow.workflow.smart_filter,
        )
    }

    /// Opens the administration with access code `code` (BLD-050, BLD-051): the server
    /// checks the code and that the caller may administer.
    pub fn production_unlock(&mut self, code: &str) -> Result<(), String> {
        self.production_client_of()?.production_unlock(code)?;
        let p = self
            .production_client
            .as_mut()
            .ok_or("Switch to the production client")?;
        p.admin_code = Some(code.to_string());
        p.code.clear();
        Ok(())
    }

    fn admin_code(&self) -> Result<String, String> {
        self.production_client
            .as_ref()
            .and_then(|p| p.admin_code.clone())
            .ok_or_else(|| "Open the administration with its access code".into())
    }

    /// Opens order management (BLD-028, BLD-051): administrators only.
    pub fn open_order_management(&mut self) -> Result<(), String> {
        self.admin_code()?;
        let orders = self.production_client_of()?.orders()?;
        if let Some(p) = self.production_client.as_mut() {
            p.orders = Some(orders);
        }
        Ok(())
    }

    /// Opens the settings (BLD-050): administrators only.
    pub fn open_production_settings(&mut self) -> Result<(), String> {
        let code = self.admin_code()?;
        let s = self.production_client_of()?.production_settings(&code)?;
        if let Some(p) = self.production_client.as_mut() {
            p.settings = Some(s);
        }
        Ok(())
    }

    /// Stores `change` (BLD-050).
    pub fn save_production_settings(&mut self, change: &SettingsChange) -> Result<(), String> {
        let code = self.admin_code()?;
        let client = self.production_client_of()?;
        let stored = client.set_production_settings(&code, change)?;
        if let Some(p) = self.production_client.as_mut() {
            if let Some(new) = &change.new_access_code {
                p.admin_code = Some(new.clone());
            }
            p.settings = Some(stored);
        }
        Ok(())
    }

    /// Opens order `id` for work in `step` (BLD-051).
    pub fn production_open_order(&mut self, id: &str, step: WorkStep) -> Result<(), String> {
        let client = self.production_client_of()?;
        client.open_order(id)?;
        let order = client.enter_order_step(id, step)?;
        let workflow = client.production_workflow()?;
        self.production = Some(ProductionView::new(order, Some(step), None));
        self.production_client
            .get_or_insert_with(Default::default)
            .workflow = workflow;
        Ok(())
    }

    /// Sends `action` on the open order; the view takes the answer, and opens the item it
    /// names next (BLD-035).
    fn production_work(&mut self, action: WorkAction) -> Result<(), String> {
        let id = self
            .production
            .as_ref()
            .map(|v| v.order.id.clone())
            .ok_or("Open an order")?;
        let answer = self.production_client_of()?.order_work(&id, &action)?;
        if let Some(v) = self.production.as_mut() {
            v.order = answer.order;
            if let Some(next) = answer.next {
                v.selected = Some(next.index);
            }
        }
        Ok(())
    }

    /// A click on the status of item `index` of the current step: installed (or open
    /// again), and the next open item opened (BLD-035).
    pub fn production_click(&mut self, index: usize) -> Result<(), String> {
        let (step, filter) = self
            .production
            .as_ref()
            .and_then(|v| v.step.map(|s| (s, v.filter.clone())))
            .ok_or("Open a work step")?;
        self.production_work(WorkAction::Click {
            item: ItemRef { step, index },
            filter,
        })
    }

    /// Sets rail `rail` and everything on it to `state` (BLD-036, the multi view).
    pub fn production_rail_node(&mut self, rail: usize, state: WorkState) -> Result<(), String> {
        self.production_work(WorkAction::RailNode { rail, state })
    }

    /// Locks or unlocks item `index` of the current step (BLD-035).
    pub fn production_lock(&mut self, index: usize, lock: bool) -> Result<(), String> {
        let step = self
            .production
            .as_ref()
            .and_then(|v| v.step)
            .ok_or("Open a work step")?;
        self.production_work(WorkAction::Lock {
            item: ItemRef { step, index },
            lock,
        })
    }

    /// Installs end `end` of connection `index`, or the whole connection (BLD-037); the next
    /// open connection opens once it is installed.
    pub fn production_install(
        &mut self,
        index: usize,
        end: Option<seized_core::prod_work::End>,
    ) -> Result<(), String> {
        self.production_work(match end {
            Some(end) => WorkAction::End { index, end },
            None => WorkAction::Whole { index },
        })
    }

    /// The edit dialog's fields for the open order (BLD-038): each property with the first
    /// chosen connection's value and whether it may be edited; a locked one shows read-only.
    pub fn production_edit_fields(&self, index: usize) -> Vec<(String, String, bool)> {
        let Some(v) = &self.production else {
            return Vec::new();
        };
        let Some(w) = v.order.data.connections.get(index) else {
            return Vec::new();
        };
        let value = |p: &str| match p {
            "designation" => w.designation.clone(),
            "color" => w.color.clone(),
            "cross_section" => w.cross_section.clone(),
            "potential" => w.potential.clone(),
            other => w.extra.get(other).cloned().unwrap_or_default(),
        };
        seized_core::prod_work::EDITABLE
            .iter()
            .map(|p| p.to_string())
            .chain(v.order.data.columns.iter().cloned())
            .map(|p| {
                let editable = seized_core::prod_work::editable(&v.order, &p);
                (p.clone(), value(&p), editable)
            })
            .collect()
    }

    /// Sets `property` of connections `indexes` to `value` (BLD-038).
    pub fn production_edit(
        &mut self,
        indexes: Vec<usize>,
        property: &str,
        value: &str,
    ) -> Result<(), String> {
        let at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        self.production_work(WorkAction::Edit {
            indexes,
            property: property.to_string(),
            value: value.to_string(),
            at,
        })
    }

    /// A click in the check of connection `index` (BLD-041).
    pub fn production_check(&mut self, index: usize) -> Result<(), String> {
        self.production_work(WorkAction::Check { index })
    }

    /// Opens the monitoring of the last seven days (BLD-049): administrators only.
    pub fn open_monitoring(&mut self) -> Result<(), String> {
        self.admin_code()?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let m = self
            .production_client_of()?
            .monitoring(now - 7 * 24 * 3600, now)?;
        if let Some(p) = self.production_client.as_mut() {
            p.monitoring = Some(m);
        }
        Ok(())
    }

    /// Comments on the order (no target) or an item (BLD-033), attaching the file at
    /// `attach` (a screenshot) if given.
    pub fn production_comment(
        &mut self,
        target: Option<ItemRef>,
        text: &str,
        attach: Option<&std::path::Path>,
    ) -> Result<(), String> {
        let files = match attach {
            Some(path) => vec![seized_core::mail::MailFile {
                name: path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "attachment".into()),
                data: std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?,
            }],
            None => Vec::new(),
        };
        let at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        self.production_work(WorkAction::Comment {
            target,
            text: text.to_string(),
            files,
            at,
        })
    }

    /// Mails comments `indexes` of the open order to `to` (BLD-033).
    pub fn production_mail_comments(
        &mut self,
        indexes: Vec<usize>,
        to: &str,
    ) -> Result<(), String> {
        let id = self
            .production
            .as_ref()
            .map(|v| v.order.id.clone())
            .ok_or("Open an order")?;
        self.production_client_of()?.mail_order_comments(
            &id,
            &seized_core::prod_notes::MailComments {
                indexes,
                to: to.to_string(),
            },
        )
    }

    /// Marks instruction `index` read, confirmed where `confirm` (BLD-032).
    pub fn production_read_instruction(
        &mut self,
        index: usize,
        confirm: bool,
    ) -> Result<(), String> {
        self.production_work(WorkAction::ReadInstruction { index, confirm })
    }

    /// Puts tag `tag` on items `items` of the open order, or takes it off (BLD-034).
    pub fn production_tag(
        &mut self,
        items: Vec<ItemRef>,
        tag: &str,
        on: bool,
    ) -> Result<(), String> {
        let id = self
            .production
            .as_ref()
            .map(|v| v.order.id.clone())
            .ok_or("Open an order")?;
        let order = self.production_client_of()?.tag_order_items(
            &id,
            &seized_core::prod_notes::TagRequest {
                items,
                tag: tag.to_string(),
                on,
            },
        )?;
        if let Some(v) = self.production.as_mut() {
            v.order = order;
        }
        Ok(())
    }

    /// Signs in at workplace `id` with `pin` (BLD-048): refused at a PIN-protected workplace
    /// without its PIN.
    pub fn production_sign_in(&mut self, id: u16, pin: &str) -> Result<(), String> {
        let w = self.production_client_of()?.workplace_sign_in(id, pin)?;
        let p = self.production_client.get_or_insert_with(Default::default);
        p.workplace = Some(w);
        p.pin.clear();
        Ok(())
    }

    /// The label data of the open order's connections `indexes` (BLD-039), the fields joined
    /// by the chosen separator, for the label printer vendor's software.
    pub fn production_label_data(&self, indexes: &[usize]) -> Result<String, String> {
        let v = self.production.as_ref().ok_or("Open an order")?;
        let labels = self
            .production_client
            .as_ref()
            .map(|p| p.labels.clone())
            .unwrap_or_default();
        seized_core::prod_devices::label_data(&v.order, indexes, &labels)
    }

    /// Reads the wire-fabrication machine's CSV at `path` into the open order (BLD-048): the
    /// holders it assigns.
    pub fn production_machine_file(
        &mut self,
        path: &std::path::Path,
    ) -> Result<seized_core::prod_devices::HolderResult, String> {
        let id = self
            .production
            .as_ref()
            .ok_or("Open an order")?
            .order
            .id
            .clone();
        let csv = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let c = self.production_client_of()?;
        let r = c.order_holders(&id, &csv)?;
        let order = c.order(&id)?;
        if let Some(v) = self.production.as_mut() {
            v.order = order;
        }
        Ok(r)
    }

    /// A scanned barcode or GTIN (BLD-036, BLD-043): the components it finds listed alone,
    /// one opened; scanning the same code again steps through its hits and then restores the
    /// full list. The number of components listed by the scan, 0 once restored.
    pub fn production_search(&mut self, code: &str) -> Result<usize, String> {
        let v = self.production.as_mut().ok_or("Open an order")?;
        v.step = Some(WorkStep::Components);
        match v.scanner.scan(&v.order, code)? {
            seized_core::prod_devices::Scan::Show { hits, selected } => {
                v.selected = Some(selected);
                let n = hits.len();
                v.hits = Some(hits);
                Ok(n)
            }
            seized_core::prod_devices::Scan::Restore => {
                v.selected = None;
                v.hits = None;
                Ok(0)
            }
        }
    }

    /// The work list of the open order's current step: the rows the filter keeps (a search's
    /// hits only, after one; terminal strips only in the strip view), each with its index.
    pub fn production_work_list(&self) -> Vec<(usize, WorkRow)> {
        let Some(v) = &self.production else {
            return Vec::new();
        };
        let Some(step) = v.step else {
            return Vec::new();
        };
        let mut keep = if step == WorkStep::Connections && v.order.check_mode {
            // BLD-041: the check lists installed connections only.
            let installed = seized_core::prod_check::check_rows(&v.order);
            seized_core::prod_work::connection_rows(&v.order, &v.connections)
                .into_iter()
                .filter(|k| installed.contains(k))
                .collect()
        } else if step == WorkStep::Connections {
            seized_core::prod_work::connection_rows(&v.order, &v.connections)
        } else {
            seized_core::prod_work::rows(&v.order, step, &v.filter)
        };
        if step == WorkStep::Components {
            if let Some(h) = &v.hits {
                keep.retain(|k| h.contains(k));
            }
            if v.view == crate::prod_order_ui::ListView::Strips {
                keep.retain(|k| !v.order.data.components[*k].strip.is_empty());
            }
        }
        self.all_rows()
            .into_iter()
            .enumerate()
            .filter(|(k, _)| keep.contains(k))
            .collect()
    }

    /// Every row of the open order's current step.
    fn all_rows(&self) -> Vec<WorkRow> {
        let Some(v) = &self.production else {
            return Vec::new();
        };
        let d = &v.order.data;
        let cells = |step: WorkStep, k: usize| -> Vec<String> {
            self.production_columns()
                .iter()
                .map(|c| seized_core::prod_schemes::value(&v.order, step, k, c))
                .collect()
        };
        let rows: Vec<WorkRow> = match v.step {
            Some(step @ WorkStep::RailsAndDucts) => d
                .rails
                .iter()
                .enumerate()
                .map(|(k, r)| WorkRow {
                    item: r.designation.clone(),
                    cells: cells(step, k),
                    state: r.state,
                })
                .collect(),
            Some(step @ WorkStep::Components) => d
                .components
                .iter()
                .enumerate()
                .map(|(k, c)| WorkRow {
                    item: c.device_tag.clone(),
                    cells: cells(step, k),
                    state: c.state,
                })
                .collect(),
            Some(step @ WorkStep::Connections) => d
                .connections
                .iter()
                .enumerate()
                .map(|(k, w)| WorkRow {
                    item: format!("{} - {}", w.from, w.to),
                    cells: cells(step, k),
                    state: w.state,
                })
                .collect(),
            Some(WorkStep::Modifications) => v
                .order
                .modifications
                .iter()
                .map(|m| WorkRow {
                    item: m.item.clone(),
                    cells: vec![format!("{:?} {}", m.kind, m.to).trim().to_string()],
                    state: if m.done {
                        WorkState::Done
                    } else {
                        WorkState::Open
                    },
                })
                .collect(),
            None => Vec::new(),
        };
        rows
    }
}

/// The user's settings file on this computer (BLD-044).
fn user_settings_path(root: &std::path::Path) -> std::path::PathBuf {
    root.join("production-user.json")
}

/// The user's settings, the defaults when none were kept or the file is unreadable.
fn load_user_settings(root: &std::path::Path) -> seized_core::prod_schemes::UserSettings {
    std::fs::read_to_string(user_settings_path(root))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save_user_settings(
    root: &std::path::Path,
    u: &seized_core::prod_schemes::UserSettings,
) -> Result<(), String> {
    let text = serde_json::to_string_pretty(u).map_err(|e| e.to_string())?;
    std::fs::write(user_settings_path(root), text).map_err(|e| e.to_string())
}

fn step_label(s: WorkStep) -> &'static str {
    match s {
        WorkStep::RailsAndDucts => "Rails and ducts",
        WorkStep::Components => "Components",
        WorkStep::Connections => "Connections",
        WorkStep::Modifications => "Modifications",
    }
}

fn state_label(s: WorkState) -> &'static str {
    match s {
        WorkState::Open => "Open",
        WorkState::Done => "Done",
        WorkState::Checked => "Checked",
        WorkState::Faulty => "Faulty",
        WorkState::ToBeChecked => "To be checked",
        WorkState::Removed => "Removed",
        WorkState::MustUninstall => "Must be uninstalled",
        WorkState::Partial => "Partially installed",
    }
}

/// Draws the production client over the whole window.
pub fn show(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    let mut result: Result<(), String> = Ok(());
    egui::Panel::top("production_header").show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.strong(i.tr("Production"));
            if let Some(v) = &state.production {
                ui.label(&v.order.name);
                if let Some(s) = v.step {
                    ui.label(i.tr(step_label(s)));
                }
                if let Some(e) = &v.enclosure {
                    ui.label(e);
                }
            }
            if let Some(v) = &state.production {
                let account = v.order.in_use_by.clone().unwrap_or_default();
                let order_level = seized_core::prod_notes::instructions_at(
                    &v.order,
                    seized_core::prod_notes::Level::Order,
                    None,
                    "",
                );
                let mark =
                    indicator_label(seized_core::prod_notes::indicator(order_level, &account));
                if ui
                    .button(format!("{} {}", i.tr("Annotations"), i.tr(mark)))
                    .clicked()
                    && let Some(p) = state.production_client.as_mut()
                {
                    p.annotations = Some(None);
                }
            }
            if let Some(w) = state
                .production_client
                .as_ref()
                .and_then(|p| p.workplace.as_ref())
            {
                ui.label(format!("{} {}", i.tr("Workplace"), w.name));
            }
            if ui.button(i.tr("Orders")).clicked() {
                result = state.open_order_management();
            }
            if ui.button(i.tr("Settings")).clicked() {
                result = state.open_production_settings();
            }
            if ui.button(i.tr("Monitoring")).clicked() {
                result = state.open_monitoring();
            }
            if ui.button(i.tr("Leave production")).clicked() {
                state.set_production_mode(false);
            }
        });
    });
    // BLD-042: the 3D view beside the work list.
    crate::prod_view3d::show(state, ui);
    egui::CentralPanel::default().show(ui, |ui| {
        let Some(p) = state.production_client.clone() else {
            return;
        };
        if p.workplace.is_none() {
            // BLD-048: the workplace, with its PIN under PIN protection.
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Workplace"));
                if let Some(pc) = state.production_client.as_mut() {
                    ui.add(egui::DragValue::new(&mut pc.workplace_id).range(0..=999))
                        .labelled_by(l.id);
                    let l = ui.label(i.tr("PIN"));
                    ui.add(egui::TextEdit::singleline(&mut pc.pin).password(true))
                        .labelled_by(l.id);
                }
                if ui.button(i.tr("Sign in")).clicked() {
                    result = state.production_sign_in(p.workplace_id, &p.pin);
                }
            });
        }
        if p.admin_code.is_none() {
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Access code"));
                if let Some(pc) = state.production_client.as_mut() {
                    ui.add(egui::TextEdit::singleline(&mut pc.code).password(true))
                        .labelled_by(l.id);
                }
                if ui.button(i.tr("Administration")).clicked() {
                    result = state.production_unlock(&p.code);
                }
            });
        }
        if p.settings.is_some() {
            settings_form(state, ui, &mut result);
        }
        if let Some(m) = &p.monitoring {
            ui.heading(i.tr("Monitoring"));
            ui.label(format!(
                "{}: {}  {}: {}  {}: {}",
                i.tr("Orders"),
                m.counts.orders,
                i.tr("Items"),
                m.counts.items,
                i.tr("Connections"),
                m.counts.connections
            ));
            for o in &m.recent_orders {
                ui.label(format!("{} {:?}", o.name, o.status));
            }
            for c in &m.recent_comments {
                ui.label(format!(
                    "{}: {} {}",
                    c.order_name, c.comment.author, c.comment.text
                ));
            }
        }
        if let Some(orders) = &p.orders {
            ui.heading(i.tr("Orders"));
            for o in orders {
                ui.horizontal(|ui| {
                    if o.in_use_by.is_some() {
                        ui.colored_label(egui::Color32::GREEN, i.tr("In use"));
                    }
                    ui.label(&o.name);
                    ui.label(format!("{:?}", o.status));
                    for s in [
                        WorkStep::RailsAndDucts,
                        WorkStep::Components,
                        WorkStep::Connections,
                    ] {
                        if ui.small_button(i.tr(step_label(s))).clicked() {
                            result = state.production_open_order(&o.id, s);
                        }
                    }
                });
            }
        }
        if let Some(v) = state.production.clone() {
            // The dashboard: the order's work steps with their progress (BLD-051).
            ui.separator();
            ui.horizontal(|ui| {
                for s in v.order.work_steps() {
                    let (done, all) = match s {
                        WorkStep::RailsAndDucts => {
                            count(v.order.data.rails.iter().map(|r| r.state))
                        }
                        WorkStep::Components => {
                            count(v.order.data.components.iter().map(|c| c.state))
                        }
                        WorkStep::Connections => {
                            count(v.order.data.connections.iter().map(|w| w.state))
                        }
                        WorkStep::Modifications => (
                            v.order.modifications.iter().filter(|m| m.done).count(),
                            v.order.modifications.len(),
                        ),
                    };
                    let label = format!("{} {done}/{all}", i.tr(step_label(s)));
                    if ui
                        .add(egui::Button::selectable(v.step == Some(s), label))
                        .clicked()
                    {
                        result = state.production_open_order(&v.order.id, s);
                    }
                }
            });
            if v.order.check_mode {
                let done = seized_core::prod_check::checked_enclosures(&v.order);
                if !done.is_empty() {
                    ui.label(format!(
                        "{}: {}",
                        i.tr("Checked enclosures"),
                        done.join(", ")
                    ));
                }
            }
            ui.separator();
            work_list(state, ui, &v, &mut result);
        }
        if let Some(m) = &p.message {
            ui.label(m);
        }
        user_settings(state, ui, &mut result);
    });
    let ctx = ui.ctx().clone();
    edit_dialog(state, &ctx, &mut result);
    annotations_dialog(state, &ctx, &mut result);
    if let Err(e) = result
        && let Some(p) = state.production_client.as_mut()
    {
        p.message = Some(e);
    }
}

/// The user's own settings (BLD-044), kept on this computer.
fn user_settings(state: &mut AppState, ui: &mut egui::Ui, result: &mut Result<(), String>) {
    use seized_core::prod_schemes::RowHeight;
    let i = state.i18n.clone();
    let Some(p) = state.production_client.as_mut() else {
        return;
    };
    let before = p.user.clone();
    egui::CollapsingHeader::new(i.tr("My settings"))
        .id_salt("production_user_settings")
        .show(ui, |ui| {
            let u = &mut p.user;
            ui.checkbox(&mut u.dark, i.tr("Dark design"));
            ui.checkbox(&mut u.red, i.tr("Red accent"));
            ui.horizontal(|ui| {
                ui.label(i.tr("Row height"));
                for (h, label) in [
                    (RowHeight::Large, "Large"),
                    (RowHeight::Medium, "Medium"),
                    (RowHeight::Small, "Small"),
                ] {
                    if ui
                        .selectable_label(u.row_height == h, i.tr(label))
                        .clicked()
                    {
                        u.row_height = h;
                    }
                }
            });
            ui.checkbox(&mut u.reduced_rotation, i.tr("Reduced rotation"));
            ui.checkbox(&mut u.overview_areas, i.tr("Overview and clipping areas"));
            ui.checkbox(&mut u.undock, i.tr("Allow undocking"));
            ui.checkbox(&mut u.compact_buttons, i.tr("Compact buttons"));
            ui.checkbox(&mut u.shortcuts, i.tr("Shortcut keys"));
            ui.checkbox(&mut u.button_text, i.tr("Text beside icons"));
            ui.checkbox(
                &mut u.workflow.simplified_connections,
                i.tr("Simplified connection details"),
            );
            ui.checkbox(&mut u.workflow.colour_field, i.tr("Colour field"));
        });
    let changed = p.user != before;
    if changed {
        let dark = p.user.dark;
        ui.ctx().set_visuals(if dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        });
        *result = state.production_save_user();
    }
}

/// The connections step's devices (BLD-039, BLD-048): label data for the shown connections
/// with the chosen separator, copied for the printer vendor's software, and the
/// wire-fabrication machine's CSV.
fn devices_bar(state: &mut AppState, ui: &mut egui::Ui, result: &mut Result<(), String>) {
    use seized_core::prod_devices::Separator;
    let i = state.i18n.clone();
    let Some(p) = state.production_client.as_mut() else {
        return;
    };
    ui.horizontal(|ui| {
        ui.label(i.tr("Label separator"));
        for (sep, label) in [
            (Separator::Semicolon, ";"),
            (Separator::Comma, ","),
            (Separator::Tab, "Tab"),
            (Separator::Space, "Space"),
        ] {
            if ui
                .selectable_label(
                    p.labels.separator == sep,
                    // The punctuation is shown as itself; the names are translated.
                    if label.len() == 1 {
                        label.to_string()
                    } else {
                        i.tr(label).to_string()
                    },
                )
                .clicked()
            {
                p.labels.separator = sep;
            }
        }
        let mut own = match p.labels.separator {
            Separator::Custom(c) => c.to_string(),
            _ => String::new(),
        };
        let l = ui.label(i.tr("Own separator"));
        if ui
            .add(egui::TextEdit::singleline(&mut own).desired_width(24.0))
            .labelled_by(l.id)
            .changed()
            && let Some(c) = own.chars().last()
        {
            p.labels.separator = Separator::Custom(c);
        }
    });
    ui.horizontal(|ui| {
        if ui.button(i.tr("Copy label data")).clicked() {
            let shown: Vec<usize> = state
                .production_work_list()
                .into_iter()
                .map(|(k, _)| k)
                .collect();
            match state.production_label_data(&shown) {
                Ok(text) => ui.ctx().copy_text(text),
                Err(e) => *result = Err(e),
            }
        }
        let l = ui.label(i.tr("Machine file"));
        let mut path = state
            .production_client
            .as_ref()
            .map(|p| p.machine_file.clone())
            .unwrap_or_default();
        ui.text_edit_singleline(&mut path).labelled_by(l.id);
        if ui.button(i.tr("Read holders")).clicked() {
            *result = state
                .production_machine_file(std::path::Path::new(path.trim()))
                .map(|r| {
                    if let Some(p) = state.production_client.as_mut() {
                        p.message = Some(format!(
                            "{} {}, {} {}",
                            r.assigned,
                            i.tr("holders assigned"),
                            r.unknown.len(),
                            i.tr("wires unknown")
                        ));
                    }
                });
        }
        if let Some(p) = state.production_client.as_mut() {
            p.machine_file = path;
        }
    });
}

/// The administrator's schemes (BLD-047): per step, column schemes with their columns, the
/// property lists of four and the button schemes with their overflow.
fn schemes_form(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    s: &mut seized_core::prod_schemes::Schemes,
) {
    use seized_core::prod_schemes::{
        Button, ButtonScheme, ColumnScheme, DEFAULT_SCHEME, PropertyList, properties,
    };
    const STEPS: [WorkStep; 3] = [
        WorkStep::RailsAndDucts,
        WorkStep::Components,
        WorkStep::Connections,
    ];
    const BUTTONS: [(Button, &str); 9] = [
        (Button::Install, "Install"),
        (Button::Lock, "Lock"),
        (Button::Annotations, "Annotations"),
        (Button::Tags, "Tags"),
        (Button::Search, "Search"),
        (Button::WholeConnection, "Whole"),
        (Button::EditConnection, "Edit"),
        (Button::PrintLabels, "Print labels"),
        (Button::SendToMachine, "Send to machine"),
    ];
    egui::CollapsingHeader::new(i.tr("Column schemes"))
        .id_salt("production_column_schemes")
        .show(ui, |ui| {
            let mut remove = None;
            for (k, c) in s.columns.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(i.tr(step_label(c.step)));
                    if c.name == DEFAULT_SCHEME {
                        // The default's name is fixed.
                        ui.label(i.tr(DEFAULT_SCHEME));
                    } else {
                        let l = ui.label(i.tr("Name"));
                        ui.text_edit_singleline(&mut c.name).labelled_by(l.id);
                        if ui.small_button(i.tr("Remove")).clicked() {
                            remove = Some(k);
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    for p in properties(c.step) {
                        let mut on = c.columns.iter().any(|x| x == p);
                        if ui.checkbox(&mut on, i.tr(p)).changed() {
                            if on {
                                c.columns.push(p.to_string());
                            } else {
                                c.columns.retain(|x| x != p);
                            }
                        }
                    }
                });
            }
            if let Some(k) = remove {
                s.columns.remove(k);
            }
            ui.horizontal(|ui| {
                for step in STEPS {
                    let label = format!("{} {}", i.tr("Add scheme"), i.tr(step_label(step)));
                    if ui.small_button(label).clicked() {
                        let default = !s
                            .columns
                            .iter()
                            .any(|c| c.step == step && c.name == DEFAULT_SCHEME);
                        let columns = s.columns(step, None);
                        let n = s.columns.iter().filter(|c| c.step == step).count();
                        s.columns.push(ColumnScheme {
                            step,
                            name: if default {
                                DEFAULT_SCHEME.to_string()
                            } else {
                                format!("Scheme {n}")
                            },
                            columns,
                        });
                    }
                }
            });
        });
    egui::CollapsingHeader::new(i.tr("Property lists"))
        .id_salt("production_property_lists")
        .show(ui, |ui| {
            let mut remove = None;
            for (k, l) in s.properties.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(i.tr(step_label(l.step)));
                    let n = ui.label(i.tr("Name"));
                    ui.text_edit_singleline(&mut l.name).labelled_by(n.id);
                    for (slot, value) in l.properties.iter_mut().enumerate() {
                        egui::ComboBox::from_id_salt(("production_property", k, slot))
                            .selected_text(i.tr(value))
                            .show_ui(ui, |ui| {
                                for p in properties(l.step) {
                                    if ui.selectable_label(value == p, i.tr(p)).clicked() {
                                        *value = p.to_string();
                                    }
                                }
                            });
                    }
                    if ui.small_button(i.tr("Remove")).clicked() {
                        remove = Some(k);
                    }
                });
            }
            if let Some(k) = remove {
                s.properties.remove(k);
            }
            ui.horizontal(|ui| {
                for step in [WorkStep::RailsAndDucts, WorkStep::Components] {
                    let label = format!("{} {}", i.tr("Add list"), i.tr(step_label(step)));
                    if ui.small_button(label).clicked() {
                        let n = s.properties.iter().filter(|l| l.step == step).count();
                        s.properties.push(PropertyList {
                            step,
                            name: format!("List {}", n + 1),
                            properties: properties(step)[..4]
                                .iter()
                                .map(|p| p.to_string())
                                .collect(),
                        });
                    }
                }
            });
        });
    egui::CollapsingHeader::new(i.tr("Button schemes"))
        .id_salt("production_button_schemes")
        .show(ui, |ui| {
            let mut remove = None;
            for (k, b) in s.buttons.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(i.tr(step_label(b.step)));
                    let n = ui.label(i.tr("Name"));
                    ui.text_edit_singleline(&mut b.name).labelled_by(n.id);
                    if ui.small_button(i.tr("Remove")).clicked() {
                        remove = Some(k);
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    // Each action shown, behind "more actions", or not at all.
                    for (a, label) in BUTTONS {
                        let place = if b.actions.contains(&a) {
                            1
                        } else if b.more.contains(&a) {
                            2
                        } else {
                            0
                        };
                        let text = format!(
                            "{} {}",
                            i.tr(label),
                            match place {
                                1 => i.tr("shown"),
                                2 => i.tr("more"),
                                _ => i.tr("off"),
                            }
                        );
                        if ui.small_button(text).clicked() {
                            b.actions.retain(|x| *x != a);
                            b.more.retain(|x| *x != a);
                            match place {
                                0 => b.actions.push(a),
                                1 => b.more.push(a),
                                _ => {}
                            }
                        }
                    }
                });
            }
            if let Some(k) = remove {
                s.buttons.remove(k);
            }
            ui.horizontal(|ui| {
                for step in STEPS {
                    let label = format!("{} {}", i.tr("Add scheme"), i.tr(step_label(step)));
                    if ui.small_button(label).clicked() {
                        let n = s.buttons.iter().filter(|b| b.step == step).count();
                        s.buttons.push(ButtonScheme {
                            step,
                            name: if n == 0 {
                                DEFAULT_SCHEME.to_string()
                            } else {
                                format!("Scheme {n}")
                            },
                            actions: vec![Button::Install, Button::Lock, Button::Annotations],
                            more: Vec::new(),
                        });
                    }
                }
            });
        });
}

/// The administrator's settings (BLD-050).
fn settings_form(state: &mut AppState, ui: &mut egui::Ui, result: &mut Result<(), String>) {
    let i = state.i18n.clone();
    let Some(p) = state.production_client.as_mut() else {
        return;
    };
    let Some(s) = p.settings.as_mut() else {
        return;
    };
    ui.heading(i.tr("Settings"));
    let field = |ui: &mut egui::Ui, label: &str, text: &mut String| {
        ui.horizontal(|ui| {
            let l = ui.label(i.tr(label));
            ui.text_edit_singleline(text).labelled_by(l.id);
        });
    };
    field(ui, "Working directory", &mut s.working_directory);
    let limit = |ui: &mut egui::Ui, label: &str, v: &mut Option<u32>| {
        ui.horizontal(|ui| {
            let mut unlimited = v.is_none();
            ui.checkbox(
                &mut unlimited,
                format!("{} {}", i.tr(label), i.tr("unlimited")),
            );
            match (unlimited, v.as_mut()) {
                (true, _) => *v = None,
                (false, None) => *v = Some(100),
                (false, Some(n)) => {
                    ui.add(egui::DragValue::new(n).range(1..=100_000));
                }
            }
        });
    };
    limit(ui, "Orders kept", &mut s.cleanup.max_orders);
    limit(ui, "Idle days", &mut s.cleanup.idle_days);
    field(ui, "Mail server", &mut s.mail.address);
    ui.horizontal(|ui| {
        ui.label(i.tr("Port"));
        ui.add(egui::DragValue::new(&mut s.mail.port));
    });
    field(ui, "Encryption", &mut s.mail.encryption);
    field(ui, "Sender", &mut s.mail.sender);
    field(ui, "From address", &mut s.mail.from);
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Mail password"));
        ui.add(egui::TextEdit::singleline(&mut s.mail.password).password(true))
            .labelled_by(l.id);
    });
    field(ui, "Help URL", &mut s.help_url);
    // BLD-046: the workflow switches.
    ui.checkbox(&mut s.workflow.smart_filter, i.tr("Smart filter"));
    ui.checkbox(&mut s.workflow.column_resizing, i.tr("Column resizing"));
    ui.checkbox(&mut s.workflow.order_information, i.tr("Order information"));
    ui.checkbox(
        &mut s.workflow.messages.already_installed,
        i.tr("Ask before resetting installed items"),
    );
    ui.checkbox(
        &mut s.workflow.messages.type_finished,
        i.tr("Say when a connection type is finished"),
    );
    ui.checkbox(
        &mut s.workflow.edit_properties,
        i.tr("Edit element properties"),
    );
    ui.checkbox(&mut s.workflow.add_elements, i.tr("Add new elements"));
    ui.horizontal(|ui| {
        let mut on = s.workflow.auto_logout_minutes.is_some();
        ui.checkbox(&mut on, i.tr("Auto log-out after minutes"));
        match (on, s.workflow.auto_logout_minutes.as_mut()) {
            (false, _) => s.workflow.auto_logout_minutes = None,
            (true, None) => s.workflow.auto_logout_minutes = Some(30),
            (true, Some(m)) => {
                ui.add(egui::DragValue::new(m).range(1..=480));
            }
        }
    });
    schemes_form(ui, &i, &mut s.schemes);
    // BLD-048: the workplaces, their PINs and devices.
    ui.checkbox(&mut s.workplaces.enabled, i.tr("Workplaces"));
    ui.checkbox(&mut s.workplaces.pin_protection, i.tr("PIN protection"));
    let lacking = s.workplaces.lacking_pins();
    let mut remove = None;
    for (k, w) in s.workplaces.list.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Workplace"));
            ui.add(egui::DragValue::new(&mut w.id).range(0..=999))
                .labelled_by(l.id);
            let l = ui.label(i.tr("Name"));
            ui.text_edit_singleline(&mut w.name).labelled_by(l.id);
            let l = ui.label(i.tr("PIN"));
            ui.add(egui::TextEdit::singleline(&mut w.pin).password(true))
                .labelled_by(l.id);
            if lacking.contains(&w.id) {
                ui.colored_label(egui::Color32::RED, i.tr("No PIN"));
            }
            if ui.small_button(i.tr("Remove")).clicked() {
                remove = Some(k);
            }
        });
        for d in &mut w.devices {
            ui.horizontal(|ui| {
                ui.label(i.tr(match d.interface {
                    seized_core::prod_devices::Interface::Printer => "Label printer",
                    seized_core::prod_devices::Interface::WireFabrication => {
                        "Wire-fabrication machine"
                    }
                }));
                let l = ui.label(i.tr("Name"));
                ui.text_edit_singleline(&mut d.name).labelled_by(l.id);
                let l = ui.label(i.tr("Address"));
                ui.text_edit_singleline(&mut d.address).labelled_by(l.id);
            });
        }
        ui.horizontal(|ui| {
            for (interface, label) in [
                (
                    seized_core::prod_devices::Interface::Printer,
                    "Add label printer",
                ),
                (
                    seized_core::prod_devices::Interface::WireFabrication,
                    "Add wire-fabrication machine",
                ),
            ] {
                if ui.small_button(i.tr(label)).clicked() {
                    w.devices.push(seized_core::prod_devices::Device {
                        interface,
                        name: String::new(),
                        address: String::new(),
                    });
                }
            }
        });
    }
    if let Some(k) = remove {
        s.workplaces.list.remove(k);
    }
    if ui.button(i.tr("Add workplace")).clicked() {
        let id = s
            .workplaces
            .list
            .iter()
            .map(|w| w.id + 1)
            .max()
            .unwrap_or(1);
        s.workplaces
            .list
            .push(seized_core::prod_devices::Workplace {
                id,
                name: String::new(),
                pin: String::new(),
                devices: Vec::new(),
            });
    }
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("New access code"));
        ui.add(egui::TextEdit::singleline(&mut p.new_code).password(true))
            .labelled_by(l.id);
    });
    if ui.button(i.tr("Save")).clicked() {
        let change = SettingsChange {
            settings: s.clone(),
            new_access_code: Some(p.new_code.clone()).filter(|c| !c.is_empty()),
        };
        *result = state.save_production_settings(&change);
        if result.is_ok()
            && let Some(p) = state.production_client.as_mut()
        {
            p.new_code.clear();
        }
    }
}

/// The work list of the current step (BLD-035, BLD-036): its filter, for components the
/// view and the scan search, and per row the status button (a click installs it and opens
/// the next), the lock and the row to open.
fn work_list(
    state: &mut AppState,
    ui: &mut egui::Ui,
    v: &crate::prod_order_ui::ProductionView,
    result: &mut Result<(), String>,
) {
    use crate::prod_order_ui::ListView;
    use seized_core::prod_schemes::FilterField;
    let i = state.i18n.clone();
    // BLD-046: with smart filter on, each filter offers only what the others leave.
    let enclosures = state.production_filter_choices(FilterField::Enclosure);
    let sites = state.production_filter_choices(FilterField::MountingSite);
    ui.horizontal(|ui| {
        let shown = v
            .filter
            .enclosure
            .clone()
            .unwrap_or_else(|| i.tr("All enclosures").to_string());
        egui::ComboBox::from_id_salt("production_enclosure")
            .selected_text(shown)
            .show_ui(ui, |ui| {
                let mut pick = |e: Option<String>, label: String| {
                    if ui
                        .selectable_label(v.filter.enclosure == e, label)
                        .clicked()
                        && let Some(pv) = state.production.as_mut()
                    {
                        pv.filter.enclosure = e;
                    }
                };
                pick(None, i.tr("All enclosures").to_string());
                for e in &enclosures {
                    pick(Some(e.clone()), e.clone());
                }
            });
        if v.step == Some(WorkStep::Components) {
            let shown = v
                .filter
                .mounting_site
                .clone()
                .unwrap_or_else(|| i.tr("All mounting sites").to_string());
            egui::ComboBox::from_id_salt("production_site")
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    let mut pick = |m: Option<String>, label: String| {
                        if ui
                            .selectable_label(v.filter.mounting_site == m, label)
                            .clicked()
                            && let Some(pv) = state.production.as_mut()
                        {
                            pv.filter.mounting_site = m;
                        }
                    };
                    pick(None, i.tr("All mounting sites").to_string());
                    for m in &sites {
                        pick(Some(m.clone()), m.clone());
                    }
                });
        }
        // BLD-045: the column scheme, applied at once.
        if let Some(step) = v.step
            && step != WorkStep::Modifications
            && let Some(p) = state.production_client.clone()
        {
            let chosen = p
                .user
                .workflow
                .column_scheme
                .get(&step)
                .cloned()
                .unwrap_or_else(|| seized_core::prod_schemes::DEFAULT_SCHEME.to_string());
            egui::ComboBox::from_id_salt("production_columns")
                .selected_text(format!("{} {chosen}", i.tr("Columns")))
                .show_ui(ui, |ui| {
                    for name in p.workflow.schemes.column_scheme_names(step) {
                        if ui.selectable_label(name == chosen, &name).clicked() {
                            *result = state.production_choose_columns(&name);
                        }
                    }
                });
        }
        if v.step == Some(WorkStep::Components)
            && let Some(pv) = state.production.as_mut()
        {
            for (view, label) in [
                (ListView::Single, "Single view"),
                (ListView::Multi, "Multi view"),
                (ListView::Strips, "Terminal strips"),
            ] {
                if ui.selectable_label(pv.view == view, i.tr(label)).clicked() {
                    pv.view = view;
                }
            }
        }
    });
    if v.step == Some(WorkStep::Components) {
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Barcode or GTIN"));
            let mut code = state
                .production_client
                .as_ref()
                .map(|p| p.search.clone())
                .unwrap_or_default();
            let r = ui.text_edit_singleline(&mut code).labelled_by(l.id);
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                *result = state.production_search(&code).map(drop);
            }
            if let Some(p) = state.production_client.as_mut() {
                p.search = code;
            }
        });
    }
    if v.step == Some(WorkStep::Connections) {
        connection_filter(state, ui);
        devices_bar(state, ui, result);
    }
    let chains = seized_core::prod_work::chain_colors(&v.order);
    let rows = state.production_work_list();
    let row = |ui: &mut egui::Ui,
               state: &mut AppState,
               result: &mut Result<(), String>,
               k: usize,
               r: &WorkRow| {
        let locked = v.order.locks.get(&format!(
            "{}:{k}",
            v.step.map(|s| s.key()).unwrap_or_default()
        ));
        if v.step == Some(WorkStep::Connections) && v.order.check_mode {
            ui.label(i.tr(state_label(r.state)));
            if ui
                .button(i.tr("Check"))
                .on_hover_text(i.tr("Once: checked; again: correction required"))
                .clicked()
            {
                *result = state.production_check(k);
            }
        } else if v.step == Some(WorkStep::Connections) {
            use seized_core::prod_work::End;
            // BLD-040: a daisy chain's shared point in its colour.
            let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
            if let Some(c) = chains.get(k).copied().flatten() {
                ui.painter()
                    .rect_filled(rect, 2.0, CHAIN_COLOURS[c % CHAIN_COLOURS.len()]);
            }
            ui.label(i.tr(state_label(r.state)));
            ui.horizontal(|ui| {
                for (end, label) in [
                    (Some(End::Source), "Source"),
                    (Some(End::Target), "Target"),
                    (None, "Whole"),
                ] {
                    if ui.small_button(i.tr(label)).clicked() {
                        *result = state.production_install(k, end);
                    }
                }
                if v.order.edit_rules.enabled
                    && v.order.data.project.is_empty()
                    && ui.small_button(i.tr("Edit")).clicked()
                    && let Some(p) = state.production_client.as_mut()
                {
                    p.edit = Some((vec![k], Default::default()));
                }
            });
        } else if ui
            .button(i.tr(state_label(r.state)))
            .on_hover_text(i.tr("Set the status; the next item opens"))
            .clicked()
        {
            *result = state.production_click(k);
        }
        if ui
            .selectable_label(v.selected == Some(k), &r.item)
            .clicked()
            && let Some(pv) = state.production.as_mut()
        {
            pv.selected = Some(k);
        }
        for c in &r.cells {
            ui.label(c);
        }
        let lock_label = match locked {
            Some(who) => format!("{} {who}", i.tr("Locked by")),
            None => i.tr("Lock").to_string(),
        };
        if ui.small_button(lock_label).clicked() {
            *result = state.production_lock(k, locked.is_none());
        }
        if let Some(step) = v.step
            && step != WorkStep::Modifications
            && ui.small_button(i.tr("Annotations")).clicked()
            && let Some(p) = state.production_client.as_mut()
        {
            p.annotations = Some(Some(ItemRef { step, index: k }));
        }
        ui.end_row();
    };
    let height = state
        .production_client
        .as_ref()
        .map(|p| p.user.row_height.points())
        .unwrap_or(24.0);
    ui.spacing_mut().interact_size.y = height;
    egui::ScrollArea::vertical()
        .id_salt("production_work_list")
        .show(ui, |ui| {
            if v.step == Some(WorkStep::Components) && v.view == ListView::Multi {
                // The multi view: each rail with what it carries; a rail's state for all.
                for node in seized_core::prod_work::by_rail(&v.order) {
                    let title = match node.rail {
                        Some(k) => v.order.data.rails[k].designation.clone(),
                        None => i.tr("On no rail").to_string(),
                    };
                    ui.horizontal(|ui| {
                        ui.strong(title);
                        if let Some(k) = node.rail
                            && ui.small_button(i.tr("Install all")).clicked()
                        {
                            *result = state.production_rail_node(k, WorkState::Done);
                        }
                    });
                    egui::Grid::new(("production_node", node.rail))
                        .striped(true)
                        .show(ui, |ui| {
                            for (k, r) in rows.iter().filter(|(k, _)| node.components.contains(k)) {
                                row(ui, state, result, *k, r);
                            }
                        });
                }
            } else {
                egui::Grid::new("production_rows")
                    .striped(true)
                    .show(ui, |ui| {
                        for (k, r) in &rows {
                            row(ui, state, result, *k, r);
                        }
                    });
            }
        });
}

/// The colours of daisy chains' shared points (BLD-040).
const CHAIN_COLOURS: [egui::Color32; 6] = [
    egui::Color32::from_rgb(0xe6, 0x55, 0x0d),
    egui::Color32::from_rgb(0x31, 0x82, 0xbd),
    egui::Color32::from_rgb(0x31, 0xa3, 0x54),
    egui::Color32::from_rgb(0x75, 0x6b, 0xb1),
    egui::Color32::from_rgb(0xd6, 0x27, 0x28),
    egui::Color32::from_rgb(0x8c, 0x6d, 0x31),
];

/// The connections step's filter row (BLD-037).
fn connection_filter(state: &mut AppState, ui: &mut egui::Ui) {
    use seized_core::prod_order::ConnectionKind;
    use seized_core::prod_work::Scope;
    let i = state.i18n.clone();
    let Some(v) = state.production.as_mut() else {
        return;
    };
    let f = &mut v.connections;
    ui.horizontal(|ui| {
        for (kind, label) in [
            (None, "All types"),
            (Some(ConnectionKind::Wire), "Wires"),
            (Some(ConnectionKind::Cable), "Cables"),
            (Some(ConnectionKind::Tube), "Tubes"),
        ] {
            if ui.selectable_label(f.kind == kind, i.tr(label)).clicked() {
                f.kind = kind;
            }
        }
        let l = ui.label(i.tr("Search"));
        ui.text_edit_singleline(&mut f.text).labelled_by(l.id);
        for (scope, label) in [
            (Scope::Source, "Source"),
            (Scope::Target, "Target"),
            (Scope::Both, "Both"),
        ] {
            if ui.selectable_label(f.scope == scope, i.tr(label)).clicked() {
                f.scope = scope;
            }
        }
    });
}

/// The connection edit dialog (BLD-038): each property, locked ones read-only.
fn edit_dialog(state: &mut AppState, ctx: &egui::Context, result: &mut Result<(), String>) {
    let i = state.i18n.clone();
    let Some((indexes, mut typed)) = state
        .production_client
        .as_ref()
        .and_then(|p| p.edit.clone())
    else {
        return;
    };
    let fields = state.production_edit_fields(indexes[0]);
    let mut open = true;
    let mut apply = false;
    egui::Window::new(i.tr("Edit connection"))
        .open(&mut open)
        .collapsible(false)
        .show(ctx, |ui| {
            egui::Grid::new("production_edit").show(ui, |ui| {
                for (property, value, editable) in &fields {
                    let l = ui.label(property);
                    let text = typed
                        .entry(property.clone())
                        .or_insert_with(|| value.clone());
                    ui.add_enabled(editable.to_owned(), egui::TextEdit::singleline(text))
                        .labelled_by(l.id);
                    ui.end_row();
                }
            });
            apply = ui.button(i.tr("Apply")).clicked();
        });
    if apply {
        for (property, value, editable) in &fields {
            let new = typed.get(property).cloned().unwrap_or_default();
            if *editable && &new != value {
                *result = state.production_edit(indexes.clone(), property, &new);
                if result.is_err() {
                    break;
                }
            }
        }
        open = false;
    }
    if let Some(p) = state.production_client.as_mut() {
        p.edit = open.then_some((indexes, typed));
    }
}

fn indicator_label(i: seized_core::prod_notes::Indicator) -> &'static str {
    use seized_core::prod_notes::Indicator;
    match i {
        Indicator::None => "",
        Indicator::Plain => "(instructions)",
        Indicator::NeedsConfirmation => "(to confirm)",
        Indicator::AllConfirmed => "(confirmed)",
    }
}

/// The annotations dialog (BLD-033): comments with a file and mail, tags (items only),
/// instructions with read confirmation and, for items, the additional information.
fn annotations_dialog(state: &mut AppState, ctx: &egui::Context, result: &mut Result<(), String>) {
    use seized_core::prod_notes::{self as pn, Level};
    let i = state.i18n.clone();
    let (Some(target), Some(v)) = (
        state.production_client.as_ref().and_then(|p| p.annotations),
        state.production.clone(),
    ) else {
        return;
    };
    let account = v.order.in_use_by.clone().unwrap_or_default();
    let mut open = true;
    egui::Window::new(i.tr("Annotations"))
        .open(&mut open)
        .show(ctx, |ui| {
            ui.heading(i.tr("Comments"));
            let comments: Vec<usize> = (0..v.order.comments.len())
                .filter(|k| v.order.comments[*k].target == target)
                .collect();
            for k in &comments {
                let c = &v.order.comments[*k];
                ui.label(format!(
                    "{}: {} ({} {})",
                    c.author,
                    c.text,
                    c.files.len(),
                    i.tr("files")
                ));
            }
            if let Some(p) = state.production_client.as_mut() {
                let l = ui.label(i.tr("Comment"));
                ui.add(crate::widgets::multiline(&mut p.comment))
                    .labelled_by(l.id);
                let l = ui.label(i.tr("Attach file"));
                ui.text_edit_singleline(&mut p.attach).labelled_by(l.id);
            }
            if ui.button(i.tr("Add comment")).clicked() {
                let (text, attach) = state
                    .production_client
                    .as_ref()
                    .map(|p| (p.comment.clone(), p.attach.trim().to_string()))
                    .unwrap_or_default();
                let path = (!attach.is_empty()).then(|| std::path::PathBuf::from(attach));
                *result = state.production_comment(target, &text, path.as_deref());
                if result.is_ok()
                    && let Some(p) = state.production_client.as_mut()
                {
                    p.comment.clear();
                    p.attach.clear();
                }
            }
            ui.horizontal(|ui| {
                if let Some(p) = state.production_client.as_mut() {
                    let l = ui.label(i.tr("Mail to"));
                    ui.text_edit_singleline(&mut p.mail_to).labelled_by(l.id);
                }
                if ui.button(i.tr("Send comments")).clicked() {
                    let to = state
                        .production_client
                        .as_ref()
                        .map(|p| p.mail_to.clone())
                        .unwrap_or_default();
                    *result = state.production_mail_comments(comments.clone(), &to);
                }
            });
            ui.separator();
            ui.heading(i.tr("Instructions"));
            let shown: Vec<usize> = (0..v.order.instructions.len())
                .filter(|k| {
                    let ins = &v.order.instructions[*k];
                    match target {
                        None => ins.level == Level::Order,
                        Some(r) => {
                            ins.level == Level::Item
                                && ins.step == Some(r.step)
                                && ins.item == pn::item_label(&v.order, r)
                        }
                    }
                })
                .collect();
            for k in shown {
                let ins = &v.order.instructions[k];
                ui.horizontal(|ui| {
                    ui.label(&ins.text);
                    if ins.read.contains(&account) {
                        ui.label(i.tr("Read"));
                    } else if ins.confirmation {
                        if ui.button(i.tr("Confirm and mark read")).clicked() {
                            *result = state.production_read_instruction(k, true);
                        }
                    } else if ui.button(i.tr("Mark read")).clicked() {
                        *result = state.production_read_instruction(k, false);
                    }
                });
            }
            if let Some(r) = target {
                ui.separator();
                ui.heading(i.tr("Tags"));
                let have = pn::tags_of(&v.order, r);
                ui.horizontal(|ui| {
                    for t in have.iter() {
                        if ui.small_button(format!("{t} x")).clicked() {
                            *result = state.production_tag(vec![r], t, false);
                        }
                    }
                });
                ui.horizontal(|ui| {
                    if let Some(p) = state.production_client.as_mut() {
                        let l = ui.label(i.tr("Tag"));
                        ui.text_edit_singleline(&mut p.tag).labelled_by(l.id);
                    }
                    if ui.button(i.tr("Add tag")).clicked() {
                        let tag = state
                            .production_client
                            .as_ref()
                            .map(|p| p.tag.trim().to_string())
                            .unwrap_or_default();
                        *result = state.production_tag(vec![r], &tag, true);
                    }
                });
                let info = pn::additional_info(&v.order, r);
                if !info.is_empty() {
                    ui.separator();
                    ui.heading(i.tr("Additional information"));
                    for (k, val) in info {
                        ui.label(format!("{k}: {val}"));
                    }
                }
            }
        });
    if !open && let Some(p) = state.production_client.as_mut() {
        p.annotations = None;
    }
}

fn count(states: impl Iterator<Item = WorkState>) -> (usize, usize) {
    let all: Vec<WorkState> = states.collect();
    (
        all.iter().filter(|s| **s != WorkState::Open).count(),
        all.len(),
    )
}

#[cfg(test)]
mod tests {
    use crate::actions::tests::test_state;
    use seized_core::cloud::{NewAccount, Transport};
    use seized_core::cloud_access::Role;
    use seized_core::prod_admin::INITIAL_ACCESS_CODE;
    use seized_core::prod_order::{NewOrder, OrderSource, WorkState, WorkStep, template};

    #[test]
    fn a_non_admin_user_cannot_open_order_management() {
        // BLD-051 AC; a Designer with the access code works the overview and the work list.
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("server");
        let admin = seized_server::init(&data, "Acme", "admin@example.com", "Admin")
            .unwrap()
            .secret;
        let server: std::sync::Arc<dyn Transport> =
            std::sync::Arc::new(seized_server::InProcess::new(&data).unwrap());
        let admin = seized_cloud::Client::with(server.clone(), &admin);
        let token = |role: Role, email: &str| {
            let a = admin
                .add_account(&NewAccount {
                    email: email.into(),
                    name: email.into(),
                    role,
                })
                .unwrap();
            admin.token_for(&a.id, None).unwrap().secret
        };
        admin
            .create_order(&NewOrder {
                name: "Cabinet 1".into(),
                source: OrderSource::Rows { rows: template() },
                workplaces: vec![],
            })
            .unwrap();
        let mut s = test_state(tmp.path());
        s.cloud_transport = Some(server);
        let connect = |s: &mut crate::state::AppState, token: String| {
            crate::cloud_ui::save_connection(
                &s.config.root,
                &crate::cloud_ui::Connection {
                    url: "https://orders.example.com".into(),
                    token,
                },
            )
            .unwrap();
        };
        connect(&mut s, token(Role::User, "u@example.com"));
        s.set_production_mode(true);
        assert!(s.open_order_management().is_err(), "no access code yet");
        assert!(s.production_unlock(INITIAL_ACCESS_CODE).is_err(), "a user");
        assert!(s.open_order_management().is_err());
        assert!(s.open_production_settings().is_err());
        // A Designer with the code.
        connect(&mut s, token(Role::Designer, "d@example.com"));
        assert!(s.production_unlock("1111").is_err(), "a wrong code");
        s.production_unlock(INITIAL_ACCESS_CODE).unwrap();
        s.open_order_management().unwrap();
        let orders = s
            .production_client
            .as_ref()
            .unwrap()
            .orders
            .clone()
            .unwrap();
        assert_eq!(orders[0].name, "Cabinet 1");
        s.production_open_order(&orders[0].id, WorkStep::Components)
            .unwrap();
        let rows = s.production_work_list();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].1.item, "-K1");
        assert_eq!(rows[0].1.state, WorkState::Open);
        s.production_open_order(&orders[0].id, WorkStep::RailsAndDucts)
            .unwrap();
        assert_eq!(s.production_work_list().len(), 2);
        s.open_production_settings().unwrap();
        assert!(s.production_client.as_ref().unwrap().settings.is_some());
        s.set_production_mode(false);
        assert!(s.production.is_none());
    }

    #[test]
    fn clicking_rail_one_installs_it_and_opens_rail_two() {
        // BLD-035 AC through the client and the order service; BLD-036 AC: the multi view's
        // rail node marks every child.
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("server");
        let admin = seized_server::init(&data, "Acme", "admin@example.com", "Admin")
            .unwrap()
            .secret;
        let server: std::sync::Arc<dyn Transport> =
            std::sync::Arc::new(seized_server::InProcess::new(&data).unwrap());
        let client = seized_cloud::Client::with(server.clone(), &admin);
        // The template with Rail and Strip columns: two terminals of -X1 on rail R1.
        let mut rows = template();
        rows[0].extend(["Rail".to_string(), "Strip".to_string()]);
        for r in rows.iter_mut().skip(1) {
            r.extend([String::new(), String::new()]);
        }
        for tag in ["-X1:1", "-X1:2"] {
            let mut r = template()[3].clone();
            r[1] = tag.into();
            r[2] = "TB-2.5".into();
            r.extend(["R1".to_string(), "-X1".to_string()]);
            rows.push(r);
        }
        let id = client
            .create_order(&NewOrder {
                name: "Cabinet 1".into(),
                source: OrderSource::Rows { rows },
                workplaces: vec![],
            })
            .unwrap()
            .id;
        let mut s = test_state(tmp.path());
        s.cloud_transport = Some(server);
        crate::cloud_ui::save_connection(
            &s.config.root,
            &crate::cloud_ui::Connection {
                url: "https://orders.example.com".into(),
                token: admin,
            },
        )
        .unwrap();
        s.set_production_mode(true);
        s.production_open_order(&id, WorkStep::RailsAndDucts)
            .unwrap();
        s.production_click(0).unwrap();
        let v = s.production.as_ref().unwrap();
        assert_eq!(v.order.data.rails[0].state, WorkState::Done);
        assert_eq!(v.selected, Some(1), "rail 2 opens");
        // The multi view: R1 with its two terminals, installed at once.
        s.production_open_order(&id, WorkStep::Components).unwrap();
        s.production_rail_node(0, WorkState::Done).unwrap();
        let v = s.production.as_ref().unwrap();
        let done: Vec<&str> = v
            .order
            .data
            .components
            .iter()
            .filter(|c| c.state == WorkState::Done)
            .map(|c| c.device_tag.as_str())
            .collect();
        assert_eq!(done, ["-X1:1", "-X1:2"]);
        // The strip view lists the strip's terminals; the scan finds them by part.
        s.production.as_mut().unwrap().view = crate::prod_order_ui::ListView::Strips;
        assert_eq!(s.production_work_list().len(), 2);
        assert_eq!(s.production_search("TB-2.5").unwrap(), 2);
        // BLD-043: the same code steps to the second hit, then restores the list.
        assert_eq!(s.production_search("TB-2.5").unwrap(), 2);
        assert_eq!(s.production_search("TB-2.5").unwrap(), 0);
        assert!(s.production.as_ref().unwrap().hits.is_none());
        // A lock keeps the item for its holder.
        s.production_lock(0, true).unwrap();
        assert_eq!(
            s.production.as_ref().unwrap().order.locks.len(),
            1,
            "locked"
        );
    }

    #[test]
    fn connections_install_by_ends_and_locked_properties_are_read_only() {
        // BLD-037 AC: source then target, partially then fully installed; BLD-038 AC: a
        // locked property is read-only in the edit dialog.
        use seized_core::prod_order::{EditRules, OrderSettings};
        use seized_core::prod_work::End;
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("server");
        let admin = seized_server::init(&data, "Acme", "admin@example.com", "Admin")
            .unwrap()
            .secret;
        let server: std::sync::Arc<dyn Transport> =
            std::sync::Arc::new(seized_server::InProcess::new(&data).unwrap());
        let client = seized_cloud::Client::with(server.clone(), &admin);
        let id = client
            .create_order(&NewOrder {
                name: "Cabinet 1".into(),
                source: OrderSource::Rows { rows: template() },
                workplaces: vec![],
            })
            .unwrap()
            .id;
        client
            .order_settings(
                &id,
                &OrderSettings {
                    edit_rules: Some(EditRules {
                        enabled: true,
                        ranges: Default::default(),
                        locked: vec!["cross_section".into()],
                    }),
                    ..Default::default()
                },
            )
            .unwrap();
        let mut s = test_state(tmp.path());
        s.cloud_transport = Some(server);
        crate::cloud_ui::save_connection(
            &s.config.root,
            &crate::cloud_ui::Connection {
                url: "https://orders.example.com".into(),
                token: admin,
            },
        )
        .unwrap();
        s.set_production_mode(true);
        s.production_open_order(&id, WorkStep::Connections).unwrap();
        s.production_install(0, Some(End::Source)).unwrap();
        assert_eq!(s.production_work_list()[0].1.state, WorkState::Partial);
        s.production_install(0, Some(End::Target)).unwrap();
        assert_eq!(s.production_work_list()[0].1.state, WorkState::Done);
        let fields = s.production_edit_fields(0);
        let field = |p: &str| fields.iter().find(|f| f.0 == p).unwrap().clone();
        assert!(!field("cross_section").2, "locked: read-only");
        assert!(field("designation").2);
        assert_eq!(field("cross_section").1, "1.5");
        s.production_edit(vec![0], "designation", "W7").unwrap();
        assert!(s.production_edit(vec![0], "cross_section", "2.5").is_err());
        let v = s.production.as_ref().unwrap();
        assert_eq!(v.order.data.connections[0].designation, "W7");
        assert!(v.order.data.connections[0].edited);
    }

    #[test]
    fn a_screenshot_attached_to_a_comment_goes_out_with_its_mail() {
        // BLD-033 AC through the client; BLD-032: confirmation before read.
        use seized_core::prod_admin::{INITIAL_ACCESS_CODE, SettingsChange};
        use seized_core::prod_notes::INSTRUCTION_HEADER;
        use seized_core::prod_work::ItemRef;
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("server");
        let admin = seized_server::init(&data, "Acme", "admin@example.com", "Admin")
            .unwrap()
            .secret;
        let server: std::sync::Arc<dyn Transport> =
            std::sync::Arc::new(seized_server::InProcess::new(&data).unwrap());
        let client = seized_cloud::Client::with(server.clone(), &admin);
        let id = client
            .create_order(&NewOrder {
                name: "Cabinet 1".into(),
                source: OrderSource::Rows { rows: template() },
                workplaces: vec![],
            })
            .unwrap()
            .id;
        client
            .import_instructions(
                &id,
                vec![
                    INSTRUCTION_HEADER.map(String::from).to_vec(),
                    ["Order", "", "", "", "Wear gloves", "y"]
                        .map(String::from)
                        .to_vec(),
                ],
            )
            .unwrap();
        let mut settings = client.production_settings(INITIAL_ACCESS_CODE).unwrap();
        settings.mail.address = "smtp.example.com".into();
        settings.mail.port = 25;
        settings.mail.from = "orders@example.com".into();
        client
            .set_production_settings(
                INITIAL_ACCESS_CODE,
                &SettingsChange {
                    settings,
                    new_access_code: None,
                },
            )
            .unwrap();
        let mut s = test_state(tmp.path());
        s.cloud_transport = Some(server);
        crate::cloud_ui::save_connection(
            &s.config.root,
            &crate::cloud_ui::Connection {
                url: "https://orders.example.com".into(),
                token: admin,
            },
        )
        .unwrap();
        s.set_production_mode(true);
        s.production_open_order(&id, WorkStep::Components).unwrap();
        assert!(s.production_read_instruction(0, false).is_err());
        s.production_read_instruction(0, true).unwrap();
        let shot = tmp.path().join("screenshot.png");
        std::fs::write(&shot, [0x89, b'P', b'N', b'G']).unwrap();
        let k1 = ItemRef {
            step: WorkStep::Components,
            index: 0,
        };
        s.production_comment(Some(k1), "Loose coil", Some(&shot))
            .unwrap();
        s.production_mail_comments(vec![0], "lead@example.com")
            .unwrap();
        let out = seized_server::take_mails(&data).unwrap();
        let m = out.iter().find(|m| m.to == "lead@example.com").unwrap();
        assert_eq!(m.attachments[0].name, "screenshot.png");
        assert_eq!(m.attachments[0].data, [0x89, b'P', b'N', b'G']);
    }

    #[test]
    fn two_check_clicks_mark_correction_required_and_monitoring_is_for_administrators() {
        // BLD-041 AC through the client; BLD-049: the monitoring behind the access code.
        use seized_core::prod_admin::INITIAL_ACCESS_CODE;
        use seized_core::prod_order::OrderSettings;
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("server");
        let admin = seized_server::init(&data, "Acme", "admin@example.com", "Admin")
            .unwrap()
            .secret;
        let server: std::sync::Arc<dyn Transport> =
            std::sync::Arc::new(seized_server::InProcess::new(&data).unwrap());
        let client = seized_cloud::Client::with(server.clone(), &admin);
        let id = client
            .create_order(&NewOrder {
                name: "Cabinet 1".into(),
                source: OrderSource::Rows { rows: template() },
                workplaces: vec![],
            })
            .unwrap()
            .id;
        let mut s = test_state(tmp.path());
        s.cloud_transport = Some(server);
        crate::cloud_ui::save_connection(
            &s.config.root,
            &crate::cloud_ui::Connection {
                url: "https://orders.example.com".into(),
                token: admin,
            },
        )
        .unwrap();
        s.set_production_mode(true);
        s.production_open_order(&id, WorkStep::Connections).unwrap();
        s.production_install(0, None).unwrap();
        client
            .order_settings(
                &id,
                &OrderSettings {
                    check_mode: Some(true),
                    ..Default::default()
                },
            )
            .unwrap();
        s.production_open_order(&id, WorkStep::Connections).unwrap();
        assert_eq!(s.production_work_list().len(), 1);
        s.production_check(0).unwrap();
        s.production_check(0).unwrap();
        assert_eq!(s.production_work_list()[0].1.state, WorkState::Faulty);
        assert!(s.open_monitoring().is_err(), "the administration is closed");
        s.production_unlock(INITIAL_ACCESS_CODE).unwrap();
        s.open_monitoring().unwrap();
        let m = s
            .production_client
            .as_ref()
            .unwrap()
            .monitoring
            .clone()
            .unwrap();
        assert_eq!(m.counts.connections, 3);
    }

    #[test]
    fn a_protected_workplace_signs_in_with_its_pin_and_labels_use_the_separator() {
        // BLD-048 and BLD-039 AC through the client; the machine file gives holders.
        use seized_core::prod_admin::{INITIAL_ACCESS_CODE, SettingsChange};
        use seized_core::prod_devices::{Separator, Workplace};
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("server");
        let admin = seized_server::init(&data, "Acme", "admin@example.com", "Admin")
            .unwrap()
            .secret;
        let server: std::sync::Arc<dyn Transport> =
            std::sync::Arc::new(seized_server::InProcess::new(&data).unwrap());
        let client = seized_cloud::Client::with(server.clone(), &admin);
        let mut settings = client.production_settings(INITIAL_ACCESS_CODE).unwrap();
        settings.workplaces.enabled = true;
        settings.workplaces.pin_protection = true;
        settings.workplaces.list = vec![Workplace {
            id: 7,
            name: "Bench 7".into(),
            pin: "2468".into(),
            devices: vec![],
        }];
        client
            .set_production_settings(
                INITIAL_ACCESS_CODE,
                &SettingsChange {
                    settings,
                    new_access_code: None,
                },
            )
            .unwrap();
        let id = client
            .create_order(&NewOrder {
                name: "Cabinet 1".into(),
                source: OrderSource::Rows { rows: template() },
                workplaces: vec![],
            })
            .unwrap()
            .id;
        let mut s = test_state(tmp.path());
        s.cloud_transport = Some(server);
        crate::cloud_ui::save_connection(
            &s.config.root,
            &crate::cloud_ui::Connection {
                url: "https://orders.example.com".into(),
                token: admin,
            },
        )
        .unwrap();
        s.set_production_mode(true);
        assert!(s.production_sign_in(7, "").is_err(), "no PIN");
        s.production_sign_in(7, "2468").unwrap();
        assert_eq!(
            s.production_client
                .as_ref()
                .unwrap()
                .workplace
                .as_ref()
                .unwrap()
                .name,
            "Bench 7"
        );
        s.production_open_order(&id, WorkStep::Connections).unwrap();
        s.production_client.as_mut().unwrap().labels.separator = Separator::Custom('#');
        assert_eq!(s.production_label_data(&[0]).unwrap(), "-K1:A1#-X1:1\n");
        let csv = tmp.path().join("machine.csv");
        std::fs::write(&csv, "Wire;Holder\nW1;H4\n").unwrap();
        assert_eq!(s.production_machine_file(&csv).unwrap().assigned, 1);
        assert_eq!(
            s.production.as_ref().unwrap().order.data.connections[0].holder,
            "H4"
        );
    }

    #[test]
    fn selecting_a_scheme_changes_the_columns_at_once_and_the_smart_filter_narrows() {
        // BLD-045 and BLD-046 AC through the client; the choice is kept on this computer.
        use seized_core::prod_admin::{INITIAL_ACCESS_CODE, SettingsChange};
        use seized_core::prod_schemes::{ColumnScheme, FilterField};
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("server");
        let admin = seized_server::init(&data, "Acme", "admin@example.com", "Admin")
            .unwrap()
            .secret;
        let server: std::sync::Arc<dyn Transport> =
            std::sync::Arc::new(seized_server::InProcess::new(&data).unwrap());
        let client = seized_cloud::Client::with(server.clone(), &admin);
        let mut settings = client.production_settings(INITIAL_ACCESS_CODE).unwrap();
        settings.workflow.smart_filter = true;
        settings.schemes.columns = vec![ColumnScheme {
            step: WorkStep::Components,
            name: "Short".into(),
            columns: vec!["Device tag".into(), "Location".into()],
        }];
        client
            .set_production_settings(
                INITIAL_ACCESS_CODE,
                &SettingsChange {
                    settings,
                    new_access_code: None,
                },
            )
            .unwrap();
        let mut rows = template();
        let base = rows[3].clone();
        rows.truncate(3);
        for (tag, enclosure, site) in [("-K1", "+A", "P1"), ("-K2", "+B", "P2")] {
            let mut r = base.clone();
            r[1] = tag.into();
            r[4] = enclosure.into();
            r[5] = site.into();
            rows.push(r);
        }
        let id = client
            .create_order(&NewOrder {
                name: "Cabinet 1".into(),
                source: OrderSource::Rows { rows },
                workplaces: vec![],
            })
            .unwrap()
            .id;
        let mut s = test_state(tmp.path());
        s.cloud_transport = Some(server);
        crate::cloud_ui::save_connection(
            &s.config.root,
            &crate::cloud_ui::Connection {
                url: "https://orders.example.com".into(),
                token: admin,
            },
        )
        .unwrap();
        s.set_production_mode(true);
        s.production_open_order(&id, WorkStep::Components).unwrap();
        assert_eq!(s.production_work_list()[0].1.cells.len(), 4, "default");
        s.production_choose_columns("Short").unwrap();
        assert_eq!(s.production_work_list()[0].1.cells, ["-K1", "+A"]);
        // The choice outlives the session.
        s.set_production_mode(true);
        assert_eq!(
            s.production_client
                .as_ref()
                .unwrap()
                .user
                .workflow
                .column_scheme[&WorkStep::Components],
            "Short"
        );
        s.production_open_order(&id, WorkStep::Components).unwrap();
        assert_eq!(
            s.production_filter_choices(FilterField::MountingSite),
            ["P1", "P2"]
        );
        s.production.as_mut().unwrap().filter.enclosure = Some("+B".into());
        assert_eq!(
            s.production_filter_choices(FilterField::MountingSite),
            ["P2"]
        );
    }
}
