//! The production client (T12.13, ADR-0213, ADR-0295; spec BLD-044, BLD-045, BLD-050,
//! BLD-051): an application mode for the workshop covering the window: a header (who is signed
//! in, the order and step, help), a menu, the orders to choose from, the dashboard of the
//! order's work steps and the work list of the current step. Order management, the settings
//! and the monitoring sit behind the administration's access code, which the server checks
//! along with the caller's role.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use eframe::egui;
use seized_core::prod_admin::{ProductionSettings, SettingsChange};
use seized_core::prod_devices::{HolderResult, Interface, Scan, SignedIn};
use seized_core::prod_notes as pn;
use seized_core::prod_order::{OrderSummary, WorkState, WorkStep};
use seized_core::prod_schemes::{
    self as ps, Button, ConnectionChoices, DEFAULT_SCHEME, FilterField, UserSettings, WorkflowView,
};
use seized_core::prod_work::{self as pw, End, ItemRef, WorkAction};

use crate::prod_order_ui::{ListView, ProductionView};
use crate::state::AppState;

pub mod admin;
pub mod devices;
mod mine;
pub mod notes;
pub mod schematic;
mod settings_form;
#[cfg(test)]
pub(crate) mod tests;
pub mod work;

/// What a step of the client's window did, or why not.
type Done = Result<(), String>;

/// What the client shows below its menu.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Page {
    /// Signing in at a workplace and choosing an order.
    #[default]
    Choose,
    /// The order's work steps.
    Dashboard,
    /// The work list of the current step.
    Work,
    /// Order management (administration).
    Orders,
    /// The settings (administration).
    Settings,
    /// The monitoring (administration).
    Monitoring,
}

/// The production client's state.
#[derive(Debug, Clone, Default)]
pub struct ProductionClient {
    pub page: Page,
    /// The access code that opened the administration; none while it is closed.
    pub admin_code: Option<String>,
    /// The access code field.
    pub code: String,
    /// The orders to choose from and manage, as last read.
    pub orders: Vec<OrderSummary>,
    /// The settings being edited, when open, with a new access code if one is typed.
    pub settings: Option<ProductionSettings>,
    pub new_code: String,
    /// The help page the administrator set; empty for none.
    pub help_url: String,
    /// The scan field of the components step (BLD-036).
    pub search: String,
    /// The dialog editing or adding elements (BLD-038, BLD-046).
    pub edit: Option<work::EditDialog>,
    /// The item whose properties show in a dialog.
    pub properties: Option<ItemRef>,
    /// The annotations dialog (BLD-033): for the order (none) or the selected item.
    pub annotations: Option<Option<ItemRef>>,
    /// The comment being written with its files, and the mail recipients.
    pub comment: String,
    pub files: Vec<seized_core::mail::MailFile>,
    pub mail_to: String,
    pub notes_tab: notes::Tab,
    /// Order management (BLD-028) and the monitoring (BLD-049), as shown.
    pub manage: admin::Manage,
    pub monitoring: Option<admin::MonitoringView>,
    /// The workplace signed in at (BLD-048), and the sign-in fields.
    pub workplace: Option<SignedIn>,
    pub workplace_id: u16,
    pub pin: String,
    /// The workflow switches and schemes from the server (BLD-045, BLD-046).
    pub workflow: WorkflowView,
    /// The user's own settings, kept on this computer (BLD-044, BLD-045), and whether their
    /// window is open.
    pub user: UserSettings,
    pub user_open: bool,
    /// The language the application was told to speak instead of its setting's, restored when
    /// the client is left.
    application_language: Option<String>,
    /// An installed item about to be reset, waiting for a yes (BLD-046).
    pub reset: Option<work::Reset>,
    /// When the mouse or the keyboard was last used, in the window's seconds (BLD-046).
    pub last_input: Option<f64>,
    pub message: Option<String>,
    /// The label printing dialog (BLD-039).
    pub print: Option<devices::PrintDialog>,
}

/// A row of the work list (BLD-051).
#[derive(Debug, Clone, PartialEq)]
pub struct WorkRow {
    pub item: String,
    /// The cells of the chosen column scheme (BLD-047).
    pub cells: Vec<String>,
    pub state: WorkState,
}

impl ProductionClient {
    /// The column scheme, property list or button scheme chosen in `of` for `step`.
    fn chosen(of: &BTreeMap<WorkStep, String>, step: WorkStep) -> Option<&str> {
        of.get(&step).map(String::as_str)
    }
}

impl AppState {
    pub(crate) fn production_client_of(&self) -> Result<seized_cloud::Client, String> {
        let c = crate::cloud_ui::load_connection(&self.config.root)
            .ok_or("Connect to the server first")?;
        self.cloud_client(&c)
    }

    /// Switches the application into the production client, or back (BLD-051).
    pub fn set_production_mode(&mut self, on: bool) {
        if on {
            self.production_client = Some(ProductionClient {
                user: load_user_settings(&self.config.root),
                application_language: match &self.production_client {
                    Some(p) => p.application_language.clone(),
                    None => self.lang_override.clone(),
                },
                ..ProductionClient::default()
            });
            self.production_language();
            if let Err(e) = self.production_refresh()
                && let Some(p) = self.production_client.as_mut()
            {
                p.message = Some(e);
            }
            return;
        }
        if self.production.is_some()
            && let Err(e) = self.production_close_order()
        {
            // The server keeps the order in use; an administrator can free it.
            self.report_error(e);
        }
        if let Some(p) = self.production_client.take()
            && self.lang_override != p.application_language
        {
            self.lang_override = p.application_language;
            self.apply_settings();
        }
        self.production = None;
    }

    /// The language the client speaks (BLD-044): the one the user chose for the workshop, else
    /// the application's.
    fn production_language(&mut self) {
        let Some(p) = &self.production_client else {
            return;
        };
        let want = Some(p.user.language.clone())
            .filter(|l| !l.is_empty())
            .or_else(|| p.application_language.clone());
        if self.lang_override != want {
            self.lang_override = want;
            self.apply_settings();
        }
    }

    /// Reads the switches, the help page and the orders again.
    pub fn production_refresh(&mut self) -> Result<(), String> {
        let client = self.production_client_of()?;
        let workflow = client.production_workflow()?;
        let help = client.production_help()?.help_url;
        let orders = client.orders()?;
        let p = self.production_client.as_mut().ok_or("Open production")?;
        p.workflow = workflow;
        p.help_url = help;
        p.orders = orders;
        Ok(())
    }

    /// The orders to choose from (BLD-048): at a workplace those assigned to it or to none.
    pub fn production_choices(&self) -> Vec<OrderSummary> {
        let Some(p) = &self.production_client else {
            return Vec::new();
        };
        let here = p.workplace.as_ref().map(|w| &w.name);
        p.orders
            .iter()
            .filter(|o| here.is_none_or(|w| o.workplaces.is_empty() || o.workplaces.contains(w)))
            .cloned()
            .collect()
    }

    /// The columns of the current step under the user's scheme (BLD-045, BLD-047); a list of
    /// cables has its own (BLD-037).
    pub fn production_columns(&self) -> Vec<String> {
        let (Some(p), Some(v)) = (&self.production_client, &self.production) else {
            return Vec::new();
        };
        let Some(step) = v.step else {
            return Vec::new();
        };
        if step == WorkStep::Connections && v.lists_cables() {
            return ps::CABLE_COLUMNS.iter().map(|c| c.to_string()).collect();
        }
        let chosen = ProductionClient::chosen(&p.user.workflow.column_scheme, step);
        p.workflow.schemes.columns(step, chosen)
    }

    /// Keeps the user's settings on this computer (BLD-044).
    pub fn production_save_user(&mut self) -> Result<(), String> {
        let p = self.production_client.as_ref().ok_or("Open production")?;
        save_user_settings(&self.config.root, &p.user)?;
        self.production_language();
        Ok(())
    }

    /// Chooses scheme `name` in what `of` picks, for the current step (BLD-045 AC: it shows at
    /// once), and keeps the choice.
    fn production_choose(
        &mut self,
        name: &str,
        of: fn(&mut ps::UserWorkflow) -> &mut BTreeMap<WorkStep, String>,
    ) -> Result<(), String> {
        let step = self
            .production
            .as_ref()
            .and_then(|v| v.step)
            .ok_or("Open a work step")?;
        let p = self.production_client.as_mut().ok_or("Open production")?;
        let choice = of(&mut p.user.workflow);
        if name == DEFAULT_SCHEME {
            choice.remove(&step);
        } else {
            choice.insert(step, name.to_string());
        }
        self.production_save_user()
    }

    /// The four properties shown for the selected item (BLD-035, BLD-047), or the connection's
    /// details, simplified or full (BLD-045), each with its value; empty ones of a connection
    /// are left out.
    pub fn production_details(&self) -> Vec<(String, String)> {
        let (Some(p), Some(v)) = (&self.production_client, &self.production) else {
            return Vec::new();
        };
        let (Some(step), Some(index)) = (v.step, v.selected) else {
            return Vec::new();
        };
        let value = |k: &str| ps::value(&v.order, step, index, k);
        if step == WorkStep::Connections {
            let shown = if p.user.workflow.simplified_connections {
                ps::SIMPLIFIED_CONNECTION
            } else {
                ps::CONNECTION_PROPERTIES
            };
            return shown
                .iter()
                .map(|k| (k.to_string(), value(k)))
                .filter(|(_, x)| !x.is_empty())
                .collect();
        }
        let chosen = ProductionClient::chosen(&p.user.workflow.property_list, step);
        p.workflow
            .schemes
            .property_list(step, chosen)
            .into_iter()
            .map(|k| {
                let x = value(&k);
                (k, x)
            })
            .collect()
    }

    /// The actions shown for the selected item and those behind "More actions" (BLD-047).
    pub fn production_buttons(&self) -> (Vec<Button>, Vec<Button>) {
        let (Some(p), Some(step)) = (
            &self.production_client,
            self.production.as_ref().and_then(|v| v.step),
        ) else {
            return Default::default();
        };
        let chosen = ProductionClient::chosen(&p.user.workflow.button_scheme, step);
        p.workflow
            .schemes
            .button_scheme(step, chosen, &p.workflow.workflow, |d| p.has_device(d))
    }

    /// The values filter `field` offers in the current step (BLD-046: narrowed by the other
    /// filters with smart filter on).
    pub fn production_filter_choices(&self, field: FilterField) -> Vec<String> {
        let (Some(v), Some(p)) = (&self.production, &self.production_client) else {
            return Vec::new();
        };
        let Some(step) = v.step else {
            return Vec::new();
        };
        let smart = p.workflow.workflow.smart_filter;
        ps::filter_choices(&v.order, step, &v.filter, field, smart)
    }

    /// The values the connections list's filters offer (BLD-037, BLD-046).
    pub fn production_connection_choices(&self) -> ConnectionChoices {
        match (&self.production, &self.production_client) {
            (Some(v), Some(p)) => {
                let smart = p.workflow.workflow.smart_filter;
                ps::connection_choices(&v.order, &v.connections, smart)
            }
            _ => ConnectionChoices::default(),
        }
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
        let code = self.admin_code()?;
        self.production_refresh()?;
        let settings = self.production_client_of()?.production_settings(&code)?;
        if let Some(p) = self.production_client.as_mut() {
            p.manage.machines = settings
                .workplaces
                .list
                .into_iter()
                .flat_map(|w| w.devices)
                .filter(|d| d.interface == Interface::WireFabrication)
                .collect();
        }
        self.production_page(Page::Orders);
        Ok(())
    }

    /// Opens the settings (BLD-050): administrators only.
    pub fn open_production_settings(&mut self) -> Result<(), String> {
        let code = self.admin_code()?;
        let s = self.production_client_of()?.production_settings(&code)?;
        if let Some(p) = self.production_client.as_mut() {
            p.settings = Some(s);
        }
        self.production_page(Page::Settings);
        Ok(())
    }

    /// Stores `change` (BLD-050); the client works by it at once.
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
        self.production_refresh()
    }

    fn production_page(&mut self, page: Page) {
        if let Some(p) = self.production_client.as_mut() {
            p.page = page;
            p.message = None;
        }
    }

    /// Opens order `id` for work and shows its dashboard (BLD-051); an order open before is
    /// closed.
    pub fn production_open(&mut self, id: &str) -> Result<(), String> {
        if self.production.as_ref().is_some_and(|v| v.order.id != id) {
            self.production_close_order()?;
        }
        let client = self.production_client_of()?;
        let order = client.open_order(id)?;
        let workflow = client.production_workflow()?;
        self.production = Some(ProductionView::new(order, None, None));
        self.production3d.models.ask_again();
        let p = self.production_client.get_or_insert_with(Default::default);
        p.workflow = workflow;
        self.production_schematic = None;
        self.production_page(Page::Dashboard);
        Ok(())
    }

    /// Enters `step` of the open order (BLD-030, BLD-051): its work list shows.
    pub fn production_enter(&mut self, step: WorkStep) -> Result<(), String> {
        let v = self.production.as_ref().ok_or("Open an order")?;
        let order = self
            .production_client_of()?
            .enter_order_step(&v.order.id, step)?;
        let enclosure = v.enclosure.clone();
        self.production = Some(ProductionView::new(order, Some(step), enclosure));
        self.production_page(Page::Work);
        Ok(())
    }

    /// Closes the open order: it is no longer in use (BLD-028).
    pub fn production_close_order(&mut self) -> Result<(), String> {
        let Some(v) = &self.production else {
            return Ok(());
        };
        let id = v.order.id.clone();
        self.production_client_of()?.close_order(&id)?;
        self.production = None;
        if let Some(p) = self.production_client.as_mut() {
            p.edit = None;
            p.properties = None;
            p.annotations = None;
            p.reset = None;
        }
        self.production_page(Page::Choose);
        self.production_refresh()
    }

    /// Signs the user out (BLD-046): the order is closed, the workplace and the
    /// administration are left.
    pub fn production_sign_out(&mut self) -> Result<(), String> {
        let closed = self.production_close_order();
        if let Some(p) = self.production_client.as_mut() {
            p.workplace = None;
            p.admin_code = None;
            p.settings = None;
            p.monitoring = None;
            p.user_open = false;
            p.pin.clear();
            p.code.clear();
        }
        self.production_page(Page::Choose);
        closed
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

    /// The items an action on item `index` of the current step is for: the marked ones when it
    /// is among them (BLD-035: multi-selection), else it alone.
    fn production_targets(&self, index: usize) -> Result<Vec<ItemRef>, String> {
        let v = self.production.as_ref().ok_or("Open a work step")?;
        let step = v.step.ok_or("Open a work step")?;
        let all = if v.marked.contains(&index) {
            v.marked.iter().copied().collect()
        } else {
            vec![index]
        };
        Ok(all
            .into_iter()
            .map(|index| ItemRef { step, index })
            .collect())
    }

    /// A click on the status of item `index` of the current step: installed (or open
    /// again), and the next open item opened (BLD-035).
    pub fn production_click(&mut self, index: usize) -> Result<(), String> {
        let (step, filter) = self
            .production
            .as_ref()
            .and_then(|v| v.step.map(|s| (s, v.filter.clone())))
            .ok_or("Open a work step")?;
        if step == WorkStep::Modifications {
            let done = self
                .production
                .as_ref()
                .and_then(|v| v.order.modifications.get(index))
                .is_some_and(|m| m.done);
            return self.production_work(WorkAction::Modification { index, done: !done });
        }
        self.production_work(WorkAction::Click {
            item: ItemRef { step, index },
            filter,
        })
    }

    /// Sets item `index`, or the marked items when it is among them, to `state` (BLD-035:
    /// bulk status change).
    pub fn production_set(&mut self, index: usize, state: WorkState) -> Result<(), String> {
        let items = self.production_targets(index)?;
        self.production_work(WorkAction::Set { items, state })
    }

    /// Sets components `indexes` to `state` (BLD-036, a door of the multi view).
    pub fn production_set_all(
        &mut self,
        indexes: &[usize],
        state: WorkState,
    ) -> Result<(), String> {
        let items = indexes
            .iter()
            .map(|index| ItemRef {
                step: WorkStep::Components,
                index: *index,
            })
            .collect();
        self.production_work(WorkAction::Set { items, state })
    }

    /// Groups the marked terminals around item `index`, or dissolves its group (BLD-036).
    pub fn production_group(&mut self, index: usize, on: bool) -> Result<(), String> {
        let items = self.production_targets(index)?;
        self.production_work(WorkAction::Group { items, on })
    }

    /// The page of item `index`'s part in the parts portal (BLD-035).
    pub fn production_part_page(&self, index: usize) -> Option<String> {
        let v = self.production.as_ref()?;
        let step = v.step?;
        let column = match step {
            WorkStep::Connections => "Type number",
            _ => "Part number",
        };
        self.production_client
            .as_ref()?
            .workflow
            .part_page(&ps::value(&v.order, step, index, column))
    }

    /// Sets rail `rail` and everything on it to `state` (BLD-036, the multi view).
    pub fn production_rail_node(&mut self, rail: usize, state: WorkState) -> Result<(), String> {
        self.production_work(WorkAction::RailNode { rail, state })
    }

    /// Locks or unlocks item `index` of the current step (BLD-035).
    pub fn production_lock(&mut self, index: usize, lock: bool) -> Result<(), String> {
        for item in self.production_targets(index)? {
            self.production_work(WorkAction::Lock { item, lock })?;
        }
        Ok(())
    }

    /// Installs end `end` of connection `index`, or the whole connection (BLD-037); the next
    /// open connection of the list opens once it is installed. When it was the last of the
    /// connection type listed, the next type opens (BLD-046).
    pub fn production_install(&mut self, index: usize, end: Option<End>) -> Result<(), String> {
        let filter = self
            .production
            .as_ref()
            .ok_or("Open an order")?
            .connections
            .clone();
        self.production_work(match end {
            Some(end) => WorkAction::End { index, end, filter },
            None => WorkAction::Whole { index, filter },
        })?;
        self.production_next_type(index);
        Ok(())
    }

    /// After connection `done` was installed: once every connection of the type listed is, the
    /// list moves to the next type with open ones and says so, when the administrator wants it
    /// (BLD-046: "connection type finished, moving to next type").
    fn production_next_type(&mut self, done: usize) {
        let (Some(v), Some(p)) = (self.production.as_mut(), self.production_client.as_mut()) else {
            return;
        };
        let wires = &v.order.data.connections;
        let Some(kind) = v.connections.kind.filter(|_| {
            p.workflow.workflow.messages.type_finished && wires[done].state == WorkState::Done
        }) else {
            return;
        };
        let open = |f: &pw::ConnectionFilter| {
            pw::connection_rows(&v.order, f)
                .into_iter()
                .find(|k| matches!(wires[*k].state, WorkState::Open | WorkState::Partial))
        };
        let of = |kind| pw::ConnectionFilter {
            kind: Some(kind),
            ..Default::default()
        };
        if open(&of(kind)).is_some() {
            return;
        }
        let next = ps::connection_choices(&v.order, &v.connections, false)
            .kinds
            .into_iter()
            .find_map(|k| open(&of(k)).map(|row| (k, row)));
        let i = &self.i18n;
        let finished = format!("{}: {}", i.tr(work::kind_label(kind)), i.tr("finished"));
        p.message = Some(match next {
            Some((k, row)) => {
                v.connections = of(k);
                v.selected = Some(row);
                format!(
                    "{finished}. {}: {}",
                    i.tr("Next type"),
                    i.tr(work::kind_label(k))
                )
            }
            None => finished,
        });
    }

    /// Sets `property` of `items` to `value` (BLD-038).
    pub fn production_edit(
        &mut self,
        items: Vec<ItemRef>,
        property: &str,
        value: &str,
    ) -> Result<(), String> {
        self.production_work(WorkAction::Edit {
            items,
            property: property.to_string(),
            value: value.to_string(),
        })
    }

    /// Adds an element with properties `values` to the current step (BLD-046).
    pub fn production_add(&mut self, values: BTreeMap<String, String>) -> Result<(), String> {
        let step = self
            .production
            .as_ref()
            .and_then(|v| v.step)
            .ok_or("Open a work step")?;
        self.production_work(WorkAction::Add { step, values })
    }

    /// A click in the check of connection `index` (BLD-041).
    pub fn production_check(&mut self, index: usize) -> Result<(), String> {
        self.production_work(WorkAction::Check { index })
    }

    /// Opens the monitoring of the last `days` days (BLD-049): administrators only.
    pub fn open_monitoring(&mut self, days: u32) -> Result<(), String> {
        self.admin_code()?;
        let now = self.env.now();
        let m = self
            .production_client_of()?
            .monitoring(now - i64::from(days) * 24 * 3600, now)?;
        if let Some(p) = self.production_client.as_mut() {
            p.monitoring = Some(admin::MonitoringView {
                days,
                data: m,
                all: false,
                order: p.monitoring.take().and_then(|m| m.order),
                enclosure: None,
            });
        }
        self.production_page(Page::Monitoring);
        Ok(())
    }

    /// Shows order `id` in the monitoring (BLD-028, BLD-049).
    pub fn monitor_order(&mut self, id: &str) -> Result<(), String> {
        let order = self.production_client_of()?.order(id)?;
        self.open_monitoring(admin::DEFAULT_DAYS)?;
        if let Some(m) = self
            .production_client
            .as_mut()
            .and_then(|p| p.monitoring.as_mut())
        {
            m.order = Some(Box::new(order));
        }
        Ok(())
    }

    /// Comments on the order (no target) or an item (BLD-033), with `files` attached.
    pub fn production_comment(
        &mut self,
        target: Option<ItemRef>,
        text: &str,
        files: Vec<seized_core::mail::MailFile>,
    ) -> Result<(), String> {
        self.production_work(WorkAction::Comment {
            target,
            text: text.to_string(),
            files,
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
            &pn::MailComments {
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
            &pn::TagRequest {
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

    /// Reads the wire-fabrication machine's CSV at `path` into the open order (BLD-048): the
    /// holders it assigns.
    pub fn production_machine_file(&mut self, path: &Path) -> Result<HolderResult, String> {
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
            Scan::Show { hits, selected } => {
                v.selected = Some(selected);
                let n = hits.len();
                v.hits = Some(hits);
                Ok(n)
            }
            Scan::Restore => {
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
        let mut keep: BTreeSet<usize> = match step {
            WorkStep::Connections => pw::connection_rows(&v.order, &v.connections),
            _ => pw::rows(&v.order, step, &v.filter),
        }
        .into_iter()
        .collect();
        if step == WorkStep::Connections && v.order.check_mode {
            // BLD-041: the check lists installed connections only.
            let installed: BTreeSet<usize> = seized_core::prod_check::check_rows(&v.order)
                .into_iter()
                .collect();
            keep.retain(|k| installed.contains(k));
        }
        if step == WorkStep::Components {
            if let Some(h) = &v.hits {
                keep.retain(|k| h.contains(k));
            }
            if v.view == ListView::Strips {
                keep.retain(|k| !v.order.data.components[*k].strip.is_empty());
            }
        }
        let columns = self.production_columns();
        let hidden = self
            .production_client
            .as_ref()
            .map(|p| p.user.workflow.hidden_tag_parts.clone())
            .unwrap_or_default();
        keep.into_iter()
            .map(|k| (k, self.work_row(v, step, k, &columns, &hidden)))
            .collect()
    }

    /// Row `k` of `step` in `columns`, device tags without the parts in `hidden` (BLD-045).
    fn work_row(
        &self,
        v: &ProductionView,
        step: WorkStep,
        k: usize,
        columns: &[String],
        hidden: &BTreeSet<String>,
    ) -> WorkRow {
        if step == WorkStep::Modifications {
            let m = &v.order.modifications[k];
            let what = self.i18n.tr(work::modification_label(m.kind));
            return WorkRow {
                item: m.item.clone(),
                cells: vec![
                    m.item.clone(),
                    format!("{what} {}", m.to).trim().to_string(),
                ],
                state: if m.done {
                    WorkState::Done
                } else {
                    WorkState::Open
                },
            };
        }
        let r = ItemRef { step, index: k };
        let cells = columns
            .iter()
            .map(|c| {
                let x = ps::value(&v.order, step, k, c);
                match c.as_str() {
                    "Device tag" | "Source" | "Target" => ps::shown_tag(&x, hidden),
                    // Names of the program, not of the order.
                    "Status" | "Type" => self.i18n.tr(&x).to_string(),
                    _ => x,
                }
            })
            .collect();
        WorkRow {
            item: pn::item_label(&v.order, r),
            cells,
            state: pw::state(&v.order, r).unwrap_or_default(),
        }
    }
}

/// The user's settings file on this computer (BLD-044).
fn user_settings_path(root: &Path) -> std::path::PathBuf {
    root.join("production-user.json")
}

/// The user's settings, the defaults when none were kept or the file is unreadable.
fn load_user_settings(root: &Path) -> UserSettings {
    std::fs::read_to_string(user_settings_path(root))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save_user_settings(root: &Path, u: &UserSettings) -> Result<(), String> {
    let text = serde_json::to_string_pretty(u).map_err(|e| e.to_string())?;
    std::fs::write(user_settings_path(root), text).map_err(|e| e.to_string())
}

pub(crate) fn step_label(s: WorkStep) -> &'static str {
    match s {
        WorkStep::RailsAndDucts => "Rails and ducts",
        WorkStep::Components => "Components",
        WorkStep::Connections => "Connections",
        WorkStep::Modifications => "Modifications",
    }
}

/// The design and accent colour the window shows (BLD-044): the production client's while it
/// is open, else the application's `theme` with its own colours.
pub fn apply_look(state: &AppState, ctx: &egui::Context, theme: &str) {
    let user = state.production_client.as_ref().map(|p| &p.user);
    crate::app::apply_theme(
        ctx,
        match user {
            Some(u) if u.dark => "dark",
            Some(_) => "light",
            None => theme,
        },
    );
    for t in [egui::Theme::Light, egui::Theme::Dark] {
        let plain = t.default_visuals().selection;
        let want = match user {
            Some(u) => {
                let c = accent(u.red);
                egui::style::Selection {
                    bg_fill: c,
                    stroke: egui::Stroke::new(plain.stroke.width, egui::Color32::WHITE),
                }
            }
            None => plain,
        };
        if ctx.style_of(t).visuals.selection != want {
            ctx.style_mut_of(t, |s| s.visuals.selection = want);
        }
    }
}

/// The accent colour: blue or red (BLD-044).
fn accent(red: bool) -> egui::Color32 {
    if red {
        egui::Color32::from_rgb(0xb7, 0x1c, 0x1c)
    } else {
        egui::Color32::from_rgb(0x15, 0x65, 0xc0)
    }
}

/// Signs an idle user out after the administrator's minutes (BLD-046).
fn auto_logout(state: &mut AppState, ctx: &egui::Context) {
    let (now, used) = ctx.input(|i| {
        let used = !i.events.is_empty() || i.pointer.is_moving() || i.pointer.any_down();
        (i.time, used)
    });
    let Some(p) = state.production_client.as_mut() else {
        return;
    };
    let since = *p.last_input.get_or_insert(now);
    if used {
        p.last_input = Some(now);
        return;
    }
    let nobody = p.workplace.is_none() && p.admin_code.is_none() && state.production.is_none();
    let Some(minutes) = p.workflow.workflow.auto_logout_minutes.filter(|_| !nobody) else {
        return;
    };
    let left = f64::from(minutes) * 60.0 - (now - since);
    if left > 0.0 {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
        return;
    }
    let said = format!(
        "{} {minutes} {}",
        state.i18n.tr("Signed out: not used for"),
        state.i18n.tr("minutes")
    );
    let message = match state.production_sign_out() {
        Ok(()) => said,
        Err(e) => format!("{said}. {e}"),
    };
    if let Some(p) = state.production_client.as_mut() {
        p.message = Some(message);
        p.last_input = Some(now);
    }
}

/// Draws the production client over the whole window.
pub fn show(state: &mut AppState, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    auto_logout(state, &ctx);
    let mut result: Result<(), String> = work::shortcuts(state, &ctx);
    egui::Panel::top("production_header").show(ui, |ui| header(state, ui, &mut result));
    let Some(page) = state.production_client.as_ref().map(|p| p.page) else {
        return;
    };
    let working = page == Page::Work && state.production.is_some();
    if working {
        // BLD-042: the 3D view beside the work list.
        crate::prod_view3d::show(state, ui);
    }
    if !(working && state.production3d.covers()) {
        egui::CentralPanel::default().show(ui, |ui| match page {
            Page::Choose => choose(state, ui, &mut result),
            Page::Dashboard => dashboard(state, ui, &mut result),
            Page::Work => work::show(state, ui, &mut result),
            Page::Orders => admin::orders(state, ui, &mut result),
            Page::Settings => admin::settings(state, ui, &mut result),
            Page::Monitoring => admin::monitoring(state, ui, &mut result),
        });
    }
    work::dialogs(state, &ctx, &mut result);
    notes::dialog(state, &ctx, &mut result);
    mine::dialog(state, &ctx, &mut result);
    if let Err(e) = result
        && let Some(p) = state.production_client.as_mut()
    {
        p.message = Some(e);
    }
}

/// The header (BLD-051): the order, step and enclosure with the order's annotations, who works
/// where, and the menu.
fn header(state: &mut AppState, ui: &mut egui::Ui, result: &mut Result<(), String>) {
    let i = state.i18n.clone();
    let Some(p) = state.production_client.clone() else {
        return;
    };
    ui.horizontal_wrapped(|ui| {
        ui.strong(i.tr("Production"));
        if let Some(v) = &state.production {
            ui.label(&v.order.name);
            if let Some(s) = v.step {
                ui.label(i.tr(step_label(s)));
            }
            if let Some(e) = &v.enclosure {
                ui.label(e);
            }
            let account = v.order.in_use_by.clone().unwrap_or_default();
            // The order's instructions, and the step's while in it (BLD-032).
            let mut told = pn::instructions_at(&v.order, pn::Level::Order, None, "");
            if v.step.is_some() {
                told.extend(pn::instructions_at(&v.order, pn::Level::Step, v.step, ""));
            }
            let mark = notes::indicator_label(pn::indicator(told, &account));
            let label = format!("{} {}", i.tr("Annotations"), i.tr(mark));
            if ui.button(label.trim()).clicked()
                && let Some(p) = state.production_client.as_mut()
            {
                p.annotations = Some(None);
            }
        }
        if let Some(w) = &p.workplace {
            ui.label(format!("{} {}", i.tr("Workplace"), w.name));
        }
        if ui.button(i.tr("My settings")).clicked()
            && let Some(p) = state.production_client.as_mut()
        {
            p.user_open = !p.user_open;
        }
    });
    ui.horizontal_wrapped(|ui| {
        let tab = |ui: &mut egui::Ui, page: Page, label: &str| {
            ui.selectable_label(p.page == page, i.tr(label)).clicked()
        };
        if tab(ui, Page::Choose, "Orders") {
            *result = state.production_refresh();
            state.production_page(Page::Choose);
        }
        if state.production.is_some() && tab(ui, Page::Dashboard, "Dashboard") {
            state.production_page(Page::Dashboard);
        }
        if p.admin_code.is_some() {
            ui.separator();
            if tab(ui, Page::Orders, "Manage orders") {
                *result = state.open_order_management();
            }
            if tab(ui, Page::Settings, "Settings") {
                *result = state.open_production_settings();
            }
            if tab(ui, Page::Monitoring, "Monitoring") {
                *result = state.open_monitoring(admin::DEFAULT_DAYS);
            }
        }
        ui.separator();
        if !p.help_url.is_empty() && ui.button(i.tr("Help")).clicked() {
            ui.ctx().open_url(egui::OpenUrl::new_tab(&p.help_url));
        }
        if state.production.is_some() && ui.button(i.tr("Close order")).clicked() {
            *result = state.production_close_order();
        }
        if (p.workplace.is_some() || p.admin_code.is_some())
            && ui.button(i.tr("Sign out")).clicked()
        {
            *result = state.production_sign_out();
        }
        if ui.button(i.tr("Leave production")).clicked() {
            state.set_production_mode(false);
        }
    });
    if let Some(m) = state
        .production_client
        .as_ref()
        .and_then(|p| p.message.clone())
    {
        ui.horizontal_wrapped(|ui| {
            ui.label(i.tr(&m));
            if ui.small_button(i.tr("Close message")).clicked()
                && let Some(p) = state.production_client.as_mut()
            {
                p.message = None;
            }
        });
    }
}

/// Signing in and choosing an order.
fn choose(state: &mut AppState, ui: &mut egui::Ui, result: &mut Result<(), String>) {
    let i = state.i18n.clone();
    let Some(p) = state.production_client.clone() else {
        return;
    };
    let sign_in = p.workflow.workplaces && p.workplace.is_none();
    if sign_in {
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
                *result = state.production_sign_in(p.workplace_id, &p.pin);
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
                *result = state.production_unlock(&p.code);
            }
        });
    }
    if sign_in {
        ui.label(i.tr("Sign in at your workplace to see its orders."));
        return;
    }
    ui.heading(i.tr("Orders"));
    let orders = state.production_choices();
    if orders.is_empty() {
        ui.label(i.tr("There are no orders here."));
    }
    egui::ScrollArea::vertical()
        .id_salt("production_choose")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Grid::new("production_choose_rows")
                .striped(true)
                .show(ui, |ui| {
                    for o in &orders {
                        admin::status(ui, &i, o);
                        if ui.button(&o.name).clicked() {
                            *result = state.production_open(&o.id);
                        }
                        ui.label(o.workplaces.join(", "));
                        ui.end_row();
                    }
                });
        });
}

/// The dashboard (BLD-051): the order's work steps with their progress and instructions, and
/// the check.
fn dashboard(state: &mut AppState, ui: &mut egui::Ui, result: &mut Result<(), String>) {
    let i = state.i18n.clone();
    let (Some(p), Some(v)) = (state.production_client.clone(), state.production.clone()) else {
        return;
    };
    let o = &v.order;
    if p.workflow.workflow.order_information {
        order_information(state, ui, o);
    }
    let account = o.in_use_by.clone().unwrap_or_default();
    let progress = seized_core::prod_check::progress(o, None);
    ui.horizontal_wrapped(|ui| {
        for s in o.work_steps() {
            let (done, all) = match s {
                WorkStep::RailsAndDucts => progress.rails,
                WorkStep::Components => progress.components,
                WorkStep::Connections => progress.connections,
                WorkStep::Modifications => (
                    o.modifications.iter().filter(|m| m.done).count(),
                    o.modifications.len(),
                ),
            };
            ui.group(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(180.0);
                    // BLD-041: only the check goes on while the order is checked.
                    let open = !o.check_mode || s != WorkStep::Modifications;
                    let label = format!("{} {done}/{all}", i.tr(step_label(s)));
                    let button = egui::Button::new(label).min_size(egui::vec2(170.0, 36.0));
                    if ui.add_enabled(open, button).clicked() {
                        *result = state.production_enter(s);
                    }
                    let share = done as f32 / all.max(1) as f32;
                    ui.add(
                        egui::ProgressBar::new(share)
                            .corner_radius(2)
                            .desired_width(170.0),
                    );
                    let told = pn::instructions_at(o, pn::Level::Step, Some(s), "");
                    notes::mark(ui, &i, pn::indicator(told, &account));
                });
            });
        }
        // BLD-041: greyed until a connection is installed.
        ui.group(|ui| {
            ui.vertical(|ui| {
                ui.set_width(180.0);
                let (done, all) = progress.checked;
                let label = if o.check_mode {
                    format!("{} {done}/{all}", i.tr("Check"))
                } else {
                    i.tr("Check").to_string()
                };
                let button = egui::Button::new(label).min_size(egui::vec2(170.0, 36.0));
                let r = ui
                    .add_enabled(o.check_mode, button)
                    .on_disabled_hover_text(i.tr(if seized_core::prod_check::may_check(o) {
                        "The administrator switches the check on"
                    } else {
                        "The check needs an installed connection"
                    }));
                if r.clicked() {
                    *result = state.production_enter(WorkStep::Connections);
                }
                let share = done as f32 / all.max(1) as f32;
                ui.add(
                    egui::ProgressBar::new(share)
                        .corner_radius(2)
                        .desired_width(170.0),
                );
            });
        });
    });
}

/// What the administrator lets the dashboard say about the order (BLD-046: order information).
fn order_information(state: &AppState, ui: &mut egui::Ui, o: &seized_core::prod_order::Order) {
    let i = &state.i18n;
    let time = |t: i64| state.display_format().date_time.date_time(t);
    egui::Grid::new("production_order_information").show(ui, |ui| {
        for (label, text) in [
            ("Order", o.name.clone()),
            ("Project", o.data.project.clone()),
            ("Workplaces", o.workplaces.join(", ")),
            ("Created", time(o.created)),
            ("Last changed", time(o.edited)),
        ] {
            if !text.is_empty() {
                ui.label(i.tr(label));
                ui.label(text);
                ui.end_row();
            }
        }
    });
    ui.separator();
}
