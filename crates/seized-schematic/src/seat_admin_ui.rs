//! The administration of a seat server (T14.32, ADR-0307; spec SYS-019 to SYS-026, SYS-028,
//! SYS-031): its properties, bundles, borrowing, usage log, rights and standby server. It runs
//! in the application and by itself with `--seat-administration`, where `--seat-monitor`
//! shows only the monitor.

use std::collections::BTreeSet;
use std::path::Path;

use eframe::egui;
use seized_cloud::seats::{Admin, Client, Error};
use seized_core::action::{ActionDef, ActionRegistry};
use seized_core::features;
use seized_core::seats::{
    Access, AccountChange, Administration, Bundle, Configuration, ConfirmRequest, DirectoryEntry,
    Failover, Keep, Kind, Limits, Overview, PrimaryServer, Principal, RequestFile, Role, Status,
};

use crate::i18n::I18n;
use crate::picker::{FileKind, FilePicker};
use crate::seat_monitor_ui::{Monitor, Report, Work, module_label, number, pairing, take};
use crate::seats_ui::module_boxes;
use crate::state::AppState;

/// A combo box over `all`, whose labels are translated.
pub fn combo<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    i: &I18n,
    id: &str,
    value: &mut T,
    all: &[(T, &str)],
) {
    let shown = all.iter().find(|(v, _)| v == value).map_or("", |(_, l)| l);
    egui::ComboBox::from_id_salt(id)
        .selected_text(i.tr(shown))
        .show_ui(ui, |ui| {
            for (v, label) in all {
                ui.selectable_value(value, *v, i.tr(label));
            }
        });
}

/// A number that may be left open.
fn optional(ui: &mut egui::Ui, i: &I18n, label: &str, value: &mut Option<u32>) {
    let mut set = value.is_some();
    if ui.checkbox(&mut set, i.tr(label)).changed() {
        *value = set.then_some(1);
    }
    match value {
        Some(n) => {
            ui.add(egui::DragValue::new(n).range(0..=1_000_000));
        }
        None => {
            ui.weak(i.tr("any number"));
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Properties,
    Bundles,
    Borrow,
    Log,
    Rights,
    Failover,
    Requests,
}

const TABS: [(Tab, &str); 7] = [
    (Tab::Properties, "Properties"),
    (Tab::Bundles, "Module bundles"),
    (Tab::Borrow, "Borrowing"),
    (Tab::Log, "Event log"),
    (Tab::Rights, "Rights management"),
    (Tab::Failover, "Failover"),
    (Tab::Requests, "Requests"),
];
/// The standby server follows the primary one in all but this.
const STANDBY_TABS: [(Tab, &str); 2] = [
    (Tab::Failover, "Connection to the primary server"),
    (Tab::Borrow, "Borrowing"),
];

enum Done {
    /// Everything the window shows.
    State(Result<Box<(Admin, Administration, Overview)>, Error>),
    Found(Result<Vec<DirectoryEntry>, Error>),
    /// Something was done; how the server stands is asked anew.
    Did(Result<String, Error>),
    /// It says something and changes nothing here.
    Said(Result<String, Error>),
}

/// A form in the window.
enum Form {
    Password {
        old: String,
        new: String,
        again: String,
    },
    Bundle {
        /// The bundle to change, or to copy when it is a new one.
        id: Option<u32>,
        new: bool,
        name: String,
        variable: bool,
    },
    Delete(u32),
    Confirm {
        request: RequestFile,
        bundle: u32,
        modules: BTreeSet<String>,
        days: u32,
        ignore_rights: bool,
    },
    Report(Box<Report>),
}

pub struct SeatAdmin {
    address: String,
    password: String,
    admin: Option<Admin>,
    shown: Option<Administration>,
    overview: Option<Overview>,
    /// The configuration as it is edited here.
    c: Configuration,
    tab: Tab,
    bundle: u32,
    /// Selected modules: of the bundle, and of the pool.
    inside: BTreeSet<String>,
    outside: BTreeSet<String>,
    account: AccountChange,
    find: String,
    found: Vec<DirectoryEntry>,
    primary: PrimaryServer,
    running: Option<Work<Done>>,
    message: Option<Result<String, String>>,
    form: Option<Form>,
    /// Closing was refused once because of what is not applied.
    warned: bool,
}

impl SeatAdmin {
    pub fn new(address: &str) -> SeatAdmin {
        SeatAdmin {
            address: address.to_string(),
            password: String::new(),
            admin: None,
            shown: None,
            overview: None,
            c: Configuration::default(),
            tab: Tab::Properties,
            bundle: seized_core::seats::DEFAULT_BUNDLE,
            inside: BTreeSet::new(),
            outside: BTreeSet::new(),
            account: AccountChange {
                name: String::new(),
                password: None,
            },
            find: String::new(),
            found: Vec::new(),
            primary: PrimaryServer {
                address: String::new(),
                code: String::new(),
            },
            running: None,
            message: None,
            form: None,
            warned: false,
        }
    }

    #[cfg(test)]
    pub fn is_idle(&self) -> bool {
        self.running.is_none()
    }

    fn dirty(&self) -> bool {
        self.shown
            .as_ref()
            .is_some_and(|s| s.configuration != self.c)
    }

    /// Whether the window may close; with changes that are not applied, only the second time.
    pub fn may_close(&mut self) -> bool {
        if self.warned || !self.dirty() {
            return true;
        }
        self.warned = true;
        self.message = Some(Err(
            "Your changes are not applied. Close the window again to drop them.".into(),
        ));
        false
    }

    fn sign_in(&mut self) {
        let (address, password) = (self.address.clone(), std::mem::take(&mut self.password));
        self.running = Some(Work::start(move || {
            Done::State(Client::new(&address).and_then(|c| {
                let a = c.sign_in(&password)?;
                let (s, o) = (a.administration()?, a.overview()?);
                Ok(Box::new((a, s, o)))
            }))
        }));
    }

    fn refresh(&mut self) {
        self.with_admin(|a| {
            Done::State(
                a.administration()
                    .and_then(|s| a.overview().map(|o| Box::new((a.clone(), s, o)))),
            )
        });
    }

    fn with_admin(&mut self, work: impl FnOnce(Admin) -> Done + Send + 'static) {
        if let Some(a) = self.admin.clone() {
            self.message = None;
            self.running = Some(Work::start(move || work(a)));
        }
    }

    /// Has the server do something, and says `done` then.
    fn have(
        &mut self,
        done: &'static str,
        work: impl FnOnce(Admin) -> Result<(), Error> + Send + 'static,
    ) {
        self.with_admin(move |a| Done::Did(work(a).map(|()| done.to_string())));
    }

    fn poll(&mut self, ctx: &egui::Context) {
        match take(&mut self.running, ctx) {
            Some(Done::State(Ok(state))) => {
                let (admin, s, o) = *state;
                // What is edited here and not applied stays.
                if !self.dirty() {
                    self.c = s.configuration.clone();
                }
                if self.admin.is_none() && s.role == Role::Standby {
                    self.tab = Tab::Failover;
                }
                (self.admin, self.shown, self.overview) = (Some(admin), Some(s), Some(o));
            }
            Some(Done::Found(Ok(all))) => self.found = all,
            Some(Done::Did(Ok(m))) => {
                self.refresh();
                self.message = Some(Ok(m));
            }
            Some(Done::Said(Ok(m))) => self.message = Some(Ok(m)),
            Some(
                Done::State(Err(e)) | Done::Found(Err(e)) | Done::Did(Err(e)) | Done::Said(Err(e)),
            ) => self.message = Some(Err(e.text)),
            None => {}
        }
    }

    /// Draws the window's content; whether the monitor is asked for.
    pub fn ui(&mut self, ui: &mut egui::Ui, i: &I18n, picker: &dyn FilePicker, user: &str) -> bool {
        self.poll(ui.ctx());
        let mut monitor = false;
        let idle = self.running.is_none();
        let Some(shown) = self.shown.clone() else {
            self.connect_form(ui, i);
            self.say(ui, i);
            return false;
        };
        ui.add_enabled_ui(idle, |ui| {
            ui.horizontal_wrapped(|ui| {
                let dirty = self.dirty();
                if ui
                    .add_enabled(dirty, egui::Button::new(i.tr("Apply")))
                    .clicked()
                {
                    let c = self.c.clone();
                    // From here on the server's state is the one shown.
                    if let Some(s) = &mut self.shown {
                        s.configuration = c.clone();
                    }
                    self.warned = false;
                    self.have(
                        "Applied. Update the service to use the changes.",
                        move |a| a.apply(&c),
                    );
                }
                let waiting = shown.unpublished && !dirty;
                if ui
                    .add_enabled(waiting, egui::Button::new(i.tr("Update service")))
                    .on_hover_text(i.tr(
                        "The service uses what was applied; programs see it when they connect next",
                    ))
                    .clicked()
                {
                    self.have("The service uses the changes", |a| a.publish());
                }
                if ui.button(i.tr("Refresh")).clicked() {
                    self.refresh();
                }
                monitor = ui.button(i.tr("Monitor")).clicked();
                if ui.button(i.tr("Create report…")).clicked() {
                    self.form = Some(Form::Report(Box::new(Report::new(self.admin.clone()))));
                }
                if ui.button(i.tr("Change password…")).clicked() {
                    self.form = Some(Form::Password {
                        old: String::new(),
                        new: String::new(),
                        again: String::new(),
                    });
                }
                if ui.button(i.tr("Sign out")).clicked() {
                    if let Some(a) = self.admin.take() {
                        std::thread::spawn(move || a.sign_out());
                    }
                    *self = SeatAdmin::new(&self.address);
                }
            });
            self.say(ui, i);
            for p in &shown.problems {
                ui.colored_label(ui.visuals().warn_fg_color, p);
            }
            self.form(ui, i, picker, user);
            let tabs: &[(Tab, &str)] = match shown.role {
                Role::Primary => &TABS,
                Role::Standby => &STANDBY_TABS,
            };
            ui.horizontal_wrapped(|ui| {
                for (tab, label) in tabs {
                    let n = shown.requests.len();
                    let text = match tab {
                        Tab::Requests if n > 0 => format!("{} ({n})", i.tr(label)),
                        _ => i.tr(label).to_string(),
                    };
                    ui.selectable_value(&mut self.tab, *tab, text);
                }
            });
            ui.separator();
            match self.tab {
                Tab::Properties => self.properties(ui, i, picker, &shown),
                Tab::Bundles => self.bundles(ui, i, picker),
                Tab::Borrow => self.borrowing(ui, i),
                Tab::Log => self.log(ui, i, picker),
                Tab::Rights => self.rights(ui, i),
                Tab::Failover => self.failover(ui, i, &shown),
                Tab::Requests => self.requests(ui, i, &shown),
            }
        });
        monitor
    }

    fn say(&self, ui: &mut egui::Ui, i: &I18n) {
        if self.running.is_some() {
            ui.spinner();
        }
        match &self.message {
            Some(Ok(m)) => {
                ui.label(i.tr(m));
            }
            Some(Err(e)) => crate::backstage::show_error(ui, &Some(i.tr(e).to_string())),
            None => {}
        }
    }

    fn connect_form(&mut self, ui: &mut egui::Ui, i: &I18n) {
        egui::Grid::new("seat_admin").num_columns(2).show(ui, |ui| {
            let l = ui.label(i.tr("Seat server (name:port)"));
            ui.add(
                egui::TextEdit::singleline(&mut self.address)
                    .hint_text("seats.example.com:8660")
                    .desired_width(240.0),
            )
            .labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Administrator password"));
            ui.add(
                egui::TextEdit::singleline(&mut self.password)
                    .password(true)
                    .desired_width(240.0),
            )
            .labelled_by(l.id);
            ui.end_row();
        });
        let enter = ui.input(|k| k.key_pressed(egui::Key::Enter));
        let ready = self.running.is_none() && !self.address.trim().is_empty();
        if (ui
            .add_enabled(ready, egui::Button::new(i.tr("Sign in")))
            .clicked()
            || enter)
            && ready
        {
            self.message = None;
            self.sign_in();
        }
    }

    fn properties(
        &mut self,
        ui: &mut egui::Ui,
        i: &I18n,
        picker: &dyn FilePicker,
        shown: &Administration,
    ) {
        let c = &mut self.c;
        egui::Grid::new("seat_properties")
            .num_columns(2)
            .show(ui, |ui| {
                if let Some(o) = &self.overview {
                    ui.label(i.tr("Server"));
                    ui.label(format!("{} ({})", o.name, o.version));
                    ui.end_row();
                }
                ui.label(i.tr("Connection"));
                ui.label(self.admin.as_ref().map_or("", |a| a.client().url()));
                ui.end_row();
                for (label, value) in [
                    ("Computers at the same time, at most", &mut c.max_computers),
                    (
                        "Computers that borrow at the same time, at most",
                        &mut c.max_borrowing_computers,
                    ),
                ] {
                    optional(ui, i, label, value);
                    ui.end_row();
                }
                let l = ui.label(i.tr("Longest borrowing period, in days"));
                ui.add(egui::DragValue::new(&mut c.max_borrow_days).range(0..=3650))
                    .labelled_by(l.id);
                ui.end_row();
                let l = ui.label(i.tr("Seconds without an answer until a seat is free again"));
                ui.add(egui::DragValue::new(&mut c.silence).range(30..=480))
                    .labelled_by(l.id);
                ui.end_row();
                let l = ui.label(i.tr("Last day of the modules (2027-12-31)"));
                let mut until = c.until.clone().unwrap_or_default();
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut until)
                            .hint_text(i.tr("no end"))
                            .desired_width(100.0),
                    )
                    .labelled_by(l.id)
                    .changed()
                {
                    c.until = Some(until).filter(|u| !u.trim().is_empty());
                }
                ui.end_row();
            });
        ui.checkbox(
            &mut c.cross_domain,
            i.tr("Users of other domains may start"),
        );
        ui.checkbox(
            &mut c.open_monitor,
            i.tr("The monitor shows names without the password"),
        );
        if ui.button(i.tr("Confirm a request file…")).clicked()
            && let Some(p) = picker.open_file(Path::new(""), FileKind::Json)
        {
            self.read_request(&p);
        }
        ui.collapsing(i.tr("How many of each module there are"), |ui| {
            egui::Grid::new("seat_scope")
                .num_columns(2)
                .striped(true)
                .show(ui, |ui| {
                    for m in features::modules() {
                        let mut n = self.c.quantity(m.key);
                        let before = n;
                        optional(ui, i, m.label, &mut n);
                        if n != before {
                            self.c.modules.insert(m.key.into(), n);
                        }
                        ui.end_row();
                    }
                });
        });
        ui.collapsing(i.tr("Accounts of the seat server"), |ui| {
            ui.label(i.tr(
                "For people the server's directory does not know. They sign in with this name and password.",
            ));
            for name in &shown.accounts {
                ui.horizontal(|ui| {
                    ui.label(name);
                    if ui.button(i.tr("Remove")).clicked() {
                        let change = AccountChange {
                            name: name.clone(),
                            password: None,
                        };
                        self.have("The account is removed", move |a| a.change_account(&change));
                    }
                });
            }
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Name"));
                ui.add(egui::TextEdit::singleline(&mut self.account.name).desired_width(140.0))
                    .labelled_by(l.id);
                let l = ui.label(i.tr("Password"));
                let password = self.account.password.get_or_insert_default();
                ui.add(
                    egui::TextEdit::singleline(password)
                        .password(true)
                        .desired_width(140.0),
                )
                .labelled_by(l.id);
                if ui.button(i.tr("Add account")).clicked() {
                    let change = self.account.clone();
                    self.account.password = None;
                    self.have("The account is added", move |a| a.change_account(&change));
                }
            });
        });
    }

    fn read_request(&mut self, file: &Path) {
        let read = || -> Result<RequestFile, String> {
            let t = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
            serde_json::from_str(&t).map_err(|_| "this is no request file".into())
        };
        match read() {
            Ok(request) => {
                let b = self.c.bundles.first().map_or(0, |b| b.id);
                self.form = Some(Form::Confirm {
                    days: request.days,
                    request,
                    bundle: b,
                    modules: self.content(b),
                    ignore_rights: false,
                });
            }
            Err(e) => self.message = Some(Err(format!("{}: {e}", file.display()))),
        }
    }

    fn content(&self, id: u32) -> BTreeSet<String> {
        self.c
            .bundle(id)
            .map(|b| self.c.content(b))
            .unwrap_or_default()
    }

    fn form(&mut self, ui: &mut egui::Ui, i: &I18n, picker: &dyn FilePicker, user: &str) {
        let Some(mut form) = self.form.take() else {
            return;
        };
        let mut keep = true;
        ui.group(|ui| match &mut form {
            Form::Report(r) => keep = !r.ui(ui, i, picker, user),
            Form::Password { old, new, again } => {
                egui::Grid::new("seat_password")
                    .num_columns(2)
                    .show(ui, |ui| {
                        for (label, text) in [
                            ("Old password", &mut *old),
                            ("New password", &mut *new),
                            ("Repeat the new password", &mut *again),
                        ] {
                            let l = ui.label(i.tr(label));
                            ui.add(egui::TextEdit::singleline(text).password(true))
                                .labelled_by(l.id);
                            ui.end_row();
                        }
                    });
                match crate::app::ok_cancel(ui, i, "Change password") {
                    Some(true) if new != again => {
                        self.message = Some(Err("The two new passwords differ".into()));
                    }
                    Some(true) => {
                        let (old, new) = (old.clone(), new.clone());
                        self.have("The password is changed", move |a| {
                            a.change_password(&old, &new)
                        });
                        keep = false;
                    }
                    Some(false) => keep = false,
                    None => {}
                }
            }
            Form::Bundle {
                id,
                new,
                name,
                variable,
            } => {
                ui.horizontal(|ui| {
                    let l = ui.label(i.tr("Name"));
                    ui.text_edit_singleline(name).labelled_by(l.id);
                    ui.checkbox(variable, i.tr("Variable bundle"));
                });
                match crate::app::ok_cancel(ui, i, "OK") {
                    Some(true) => match self.change_bundle(*id, *new, name, *variable) {
                        Ok(()) => keep = false,
                        Err(e) => self.message = Some(Err(e)),
                    },
                    Some(false) => keep = false,
                    None => {}
                }
            }
            Form::Delete(id) => {
                ui.label(i.tr(
                    "Programs use this bundle now. They lose their seats when the service is updated. Delete it?",
                ));
                match crate::app::ok_cancel(ui, i, "Delete") {
                    Some(true) => {
                        self.delete_bundle(*id);
                        keep = false;
                    }
                    Some(false) => keep = false,
                    None => {}
                }
            }
            Form::Confirm {
                request,
                bundle,
                modules,
                days,
                ignore_rights,
            } => {
                ui.strong(format!("{} ({})", request.user, request.computer));
                if !request.extend.is_empty() {
                    ui.label(i.tr("Asks for more days of the seat borrowed already."));
                }
                ui.horizontal(|ui| {
                    ui.label(i.tr("Module bundle"));
                    let all: Vec<(u32, &str)> = self
                        .c
                        .bundles
                        .iter()
                        .map(|b| (b.id, b.name.as_str()))
                        .collect();
                    let before = *bundle;
                    combo(ui, i, "seat_confirm", bundle, &all);
                    if *bundle != before {
                        *modules = self.content(*bundle);
                    }
                    let l = ui.label(i.tr("Days"));
                    ui.add(egui::DragValue::new(days).range(1..=3650))
                        .labelled_by(l.id);
                });
                let content = self.content(*bundle);
                if self.c.bundle(*bundle).is_some_and(|b| b.kind == Kind::Static) {
                    let all = features::modules().filter(|m| content.contains(m.key));
                    ui.collapsing(i.tr("Modules to borrow"), |ui| {
                        module_boxes(ui, i, all, modules);
                    });
                }
                ui.checkbox(
                    ignore_rights,
                    i.tr("Without regard to the rights management"),
                );
                match crate::app::ok_cancel(ui, i, "Write confirmation file…") {
                    Some(true) => {
                        let name = format!("seat-confirmation-{}.json", request.computer);
                        if let Some(to) = picker.save_file(Path::new(""), &name, FileKind::Json) {
                            let ask = ConfirmRequest {
                                request: request.clone(),
                                bundle: *bundle,
                                modules: modules.clone(),
                                days: *days,
                                ignore_rights: *ignore_rights,
                            };
                            let written = i.tr("Written to").to_string();
                            self.with_admin(move |a| {
                                Done::Did(a.confirm(&ask).and_then(|c| {
                                    let text = serde_json::to_string_pretty(&c)
                                        .map_err(|e| e.to_string())?;
                                    let file = to.display();
                                    std::fs::write(&to, text)
                                        .map_err(|e| format!("{file}: {e}"))?;
                                    Ok(format!("{written} {file}"))
                                }))
                            });
                            keep = false;
                        }
                    }
                    Some(false) => keep = false,
                    None => {}
                }
            }
        });
        if keep && self.form.is_none() {
            self.form = Some(form);
        }
    }

    fn change_bundle(
        &mut self,
        id: Option<u32>,
        new: bool,
        name: &str,
        variable: bool,
    ) -> Result<(), String> {
        let kind = if variable {
            Kind::Variable
        } else {
            Kind::Static
        };
        // Checked on a copy: a refused change leaves everything as it was.
        let mut c = self.c.clone();
        let changed = match id {
            None => c.add(name, kind)?,
            Some(id) if new => c.copy(id, name, kind)?,
            Some(id) => {
                c.set_kind(id, kind)?;
                if let Some(b) = c.bundles.iter_mut().find(|b| b.id == id) {
                    b.name = name.trim().to_string();
                }
                id
            }
        };
        c.check()?;
        (self.c, self.bundle) = (c, changed);
        self.inside.clear();
        Ok(())
    }

    fn delete_bundle(&mut self, id: u32) {
        self.c.bundles.retain(|b| b.is_default() || b.id != id);
        self.bundle = seized_core::seats::DEFAULT_BUNDLE;
        self.inside.clear();
    }

    /// How many seats of bundle `name` are used, and how many of its modules borrowed.
    fn busy(&self, name: &str) -> (u32, u32) {
        let rows = self.overview.iter().flat_map(|o| &o.rows);
        rows.filter(|r| r.bundle == name).fold((0, 0), |(u, b), r| {
            (u + r.counts.used, b + r.counts.borrowed)
        })
    }

    fn bundles(&mut self, ui: &mut egui::Ui, i: &I18n, picker: &dyn FilePicker) {
        let current = self.c.bundle(self.bundle).cloned();
        let own = current.as_ref().is_some_and(|b| !b.is_default());
        ui.horizontal_wrapped(|ui| {
            if ui.button(i.tr("New bundle…")).clicked() {
                self.form = Some(Form::Bundle {
                    id: None,
                    new: true,
                    name: String::new(),
                    variable: false,
                });
            }
            let button = |ui: &mut egui::Ui, label: &str| {
                ui.add_enabled(own, egui::Button::new(i.tr(label))).clicked()
            };
            if let Some(b) = &current {
                let form = |new: bool| Form::Bundle {
                    id: Some(b.id),
                    new,
                    name: b.name.clone(),
                    variable: b.kind == Kind::Variable,
                };
                if button(ui, "Copy bundle…") {
                    self.form = Some(form(true));
                }
                if button(ui, "Bundle properties…") {
                    self.form = Some(form(false));
                }
                if button(ui, "Delete bundle") {
                    match self.busy(&b.name) {
                        (_, n) if n > 0 => {
                            self.message = Some(Err(
                                "Modules of this bundle are borrowed: it can be deleted when they are back"
                                    .into(),
                            ));
                        }
                        (n, _) if n > 0 => self.form = Some(Form::Delete(b.id)),
                        _ => self.delete_bundle(b.id),
                    }
                }
                if button(ui, "Add new modules") {
                    self.c.add_new_modules(b.id);
                }
                if button(ui, "Delete unavailable modules") {
                    self.c.remove_missing(b.id);
                }
            }
            if ui.button(i.tr("Export…")).clicked()
                && let Some(to) = picker.save_file(Path::new(""), "bundles.json", FileKind::Json)
            {
                self.message = Some(match std::fs::write(&to, self.c.export_bundles()) {
                    Ok(()) => Ok(format!("{} {}", i.tr("Written to"), to.display())),
                    Err(e) => Err(format!("{}: {e}", to.display())),
                });
            }
            if ui.button(i.tr("Import…")).clicked()
                && let Some(from) = picker.open_file(Path::new(""), FileKind::Json)
            {
                let read = std::fs::read_to_string(&from).map_err(|e| e.to_string());
                self.message = Some(match read.and_then(|t| self.c.import_bundles(&t)) {
                    Ok(n) => Ok(format!("{} {n}", i.tr("Imported bundles:"))),
                    Err(e) => Err(format!("{}: {e}", from.display())),
                });
            }
        });
        ui.columns(2, |columns| {
            let ui = &mut columns[0];
            ui.strong(i.tr("Defined bundles"));
            for b in &self.c.bundles {
                let (sign, why) = match self.c.status(b) {
                    Status::Ok => ("✔", "All its modules are there"),
                    Status::Warning => (
                        "⚠",
                        "Some of its modules are not there; it starts without them",
                    ),
                    Status::Error => ("✖", "It cannot start: modules it needs are not there"),
                };
                let kind = if b.is_default() {
                    i.tr("everything")
                } else {
                    i.tr(b.kind.label())
                };
                let text = format!("{sign} {} ({kind})", i.tr(&b.name));
                if ui
                    .selectable_label(self.bundle == b.id, text)
                    .on_hover_text(i.tr(why))
                    .clicked()
                {
                    self.bundle = b.id;
                    self.inside.clear();
                }
            }
            ui.separator();
            if let Some(b) = &current {
                self.inside(ui, i, b);
            }
            let ui = &mut columns[1];
            ui.strong(i.tr("Available systems and extensions"));
            self.pool(ui, i, current.as_ref().filter(|b| !b.is_default()));
        });
    }

    /// The modules of bundle `b`.
    fn inside(&mut self, ui: &mut egui::Ui, i: &I18n, b: &Bundle) {
        if b.is_default() {
            ui.label(i.tr("The default bundle has every module and cannot be edited."));
            return;
        }
        egui::Grid::new("seat_bundle")
            .num_columns(2)
            .striped(true)
            .show(ui, |ui| {
                for (key, n) in &b.modules {
                    if pick(ui, &mut self.inside, key, i) {
                        self.shift(i, std::slice::from_ref(key), -1);
                    }
                    if b.kind == Kind::Static {
                        let mut count = *n;
                        let most = self
                            .c
                            .pool(key)
                            .map_or(1_000_000, |left| left.saturating_add(*n));
                        if ui
                            .add(egui::DragValue::new(&mut count).range(0..=most))
                            .on_hover_text(i.tr("How many the bundle has; 0 takes the module out"))
                            .changed()
                        {
                            self.set_count(key, count);
                        }
                    }
                    ui.end_row();
                }
            });
        let some = !self.inside.is_empty();
        if ui
            .add_enabled(some, egui::Button::new(i.tr("Take out ➡")))
            .on_hover_text(i.tr("One less of each selected module"))
            .clicked()
        {
            let all: Vec<String> = self.inside.iter().cloned().collect();
            self.shift(i, &all, -1);
        }
    }

    fn pool(&mut self, ui: &mut egui::Ui, i: &I18n, to: Option<&Bundle>) {
        let there: Vec<features::Module> =
            features::modules().filter(|m| self.c.has(m.key)).collect();
        egui::Grid::new("seat_pool")
            .num_columns(3)
            .striped(true)
            .show(ui, |ui| {
                for m in there {
                    let twice = pick(ui, &mut self.outside, m.key, i);
                    if twice && to.is_some() {
                        self.shift(i, &[m.key.to_string()], 1);
                    }
                    ui.weak(i.tr(m.kind.label()));
                    ui.label(number(self.c.pool(m.key), i));
                    ui.end_row();
                }
            });
        let some = to.is_some() && !self.outside.is_empty();
        if ui
            .add_enabled(some, egui::Button::new(i.tr("⬅ Add to the bundle")))
            .on_hover_text(i.tr("One more of each selected module"))
            .clicked()
        {
            let all: Vec<String> = self.outside.iter().cloned().collect();
            self.shift(i, &all, 1);
        }
    }

    fn set_count(&mut self, module: &str, count: u32) {
        if let Err(e) = self.c.set_count(self.bundle, module, count) {
            self.message = Some(Err(e));
        }
        if count == 0 {
            self.inside.remove(module);
        }
    }

    /// Puts one more, or one less, of each of `modules` in the selected bundle.
    fn shift(&mut self, i: &I18n, modules: &[String], by: i32) {
        self.message = None;
        let Some(b) = self.c.bundle(self.bundle).cloned() else {
            return;
        };
        for m in modules {
            let has = b.modules.get(m).copied().unwrap_or(0);
            let count = if b.kind == Kind::Variable {
                u32::from(by > 0)
            } else {
                has.saturating_add_signed(by)
            };
            if let Err(e) = self.c.set_count(self.bundle, m, count) {
                let label = module_label(m, i);
                self.message = Some(Err(format!("{label}: {}", i.tr(&e))));
            }
            if count == 0 {
                self.inside.remove(m);
            }
        }
    }

    fn borrowing(&mut self, ui: &mut egui::Ui, i: &I18n) {
        ui.horizontal(|ui| {
            optional(
                ui,
                i,
                "Systems borrowed on one computer, at most",
                &mut self.c.borrow_per_computer,
            );
        });
        if self.shown.as_ref().is_some_and(|s| s.role == Role::Standby) {
            ui.label(i.tr("These settings count while this server stands in."));
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Longest borrowing period, in days"));
                ui.add(egui::DragValue::new(&mut self.c.max_borrow_days).range(0..=3650))
                    .labelled_by(l.id);
            });
        }
        let limits = |ui: &mut egui::Ui, l: &mut Limits| {
            optional(ui, i, "Borrowed, at most", &mut l.number);
            optional(ui, i, "Days, at most", &mut l.days);
            optional(ui, i, "Systems per computer, at most", &mut l.per_computer);
        };
        egui::Grid::new("seat_borrow")
            .num_columns(7)
            .striped(true)
            .show(ui, |ui| {
                for b in &mut self.c.bundles {
                    ui.strong(i.tr(&b.name));
                    limits(ui, &mut b.limits);
                    ui.end_row();
                }
            });
        ui.collapsing(i.tr("Single modules of the default bundle"), |ui| {
            egui::Grid::new("seat_borrow_modules")
                .num_columns(7)
                .striped(true)
                .show(ui, |ui| {
                    for m in features::modules() {
                        ui.label(i.tr(m.label));
                        let before = self.c.borrow.get(m.key).copied().unwrap_or_default();
                        let mut l = before;
                        limits(ui, &mut l);
                        if l == Limits::default() {
                            self.c.borrow.remove(m.key);
                        } else if l != before {
                            self.c.borrow.insert(m.key.into(), l);
                        }
                        ui.end_row();
                    }
                });
        });
    }

    fn log(&mut self, ui: &mut egui::Ui, i: &I18n, picker: &dyn FilePicker) {
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Folder on the server"));
            ui.add(
                egui::TextEdit::singleline(&mut self.c.log_directory)
                    .hint_text(i.tr("empty for the one in the data directory"))
                    .desired_width(260.0),
            )
            .labelled_by(l.id);
            if ui.button(i.tr("Browse…")).clicked()
                && let Some(p) = picker.pick_folder(Path::new(""))
            {
                self.c.log_directory = p.display().to_string();
            }
        });
        let kind = match self.c.keep {
            Keep::Forever => 0,
            Keep::Until(_) => 1,
            Keep::Days(_) => 2,
        };
        ui.horizontal(|ui| {
            ui.label(i.tr("Keep the log"));
            let mut chosen = kind;
            for (k, label) in [
                (0, "without limit"),
                (1, "until a date"),
                (2, "for the last days"),
            ] {
                ui.radio_value(&mut chosen, k, i.tr(label));
            }
            if chosen != kind {
                self.c.keep = match chosen {
                    0 => Keep::Forever,
                    1 => Keep::Until("2030-12-31".into()),
                    _ => Keep::Days(30),
                };
            }
            match &mut self.c.keep {
                Keep::Forever => {}
                Keep::Until(d) => {
                    ui.add(egui::TextEdit::singleline(d).desired_width(100.0));
                }
                Keep::Days(n) => {
                    ui.add(egui::DragValue::new(n).range(1..=36_500));
                }
            }
        });
        ui.checkbox(
            &mut self.c.reporting,
            i.tr("The reporting service gives out the log"),
        );
    }

    fn rights(&mut self, ui: &mut egui::Ui, i: &I18n) {
        ui.checkbox(&mut self.c.rights, i.tr("Activate rights management"));
        ui.checkbox(
            &mut self.c.follow_groups,
            i.tr("Recognise changes in group membership automatically"),
        );
        let all: Vec<(u32, String)> = self
            .c
            .bundles
            .iter()
            .map(|b| (b.id, b.name.clone()))
            .collect();
        ui.horizontal(|ui| {
            ui.label(i.tr("Module bundle"));
            let all: Vec<(u32, &str)> = all.iter().map(|(id, n)| (*id, n.as_str())).collect();
            combo(ui, i, "seat_rights", &mut self.bundle, &all);
        });
        let mut wanted = None;
        let Some(b) = self.c.bundles.iter_mut().find(|b| b.id == self.bundle) else {
            return;
        };
        const VALUES: [(bool, &str); 2] = [(true, "Allowed"), (false, "Not permitted")];
        let mut remove = None;
        egui::Grid::new("seat_access")
            .num_columns(5)
            .striped(true)
            .show(ui, |ui| {
                for h in ["Name", "Type", "Use", "Borrow", ""] {
                    ui.strong(i.tr(h));
                }
                ui.end_row();
                for (k, a) in b.access.iter_mut().enumerate() {
                    let kind = match a.principal {
                        Principal::Everyone => "Everyone",
                        Principal::User(_) => "User",
                        Principal::Group(_) => "Group",
                        Principal::Account(_) => "Account of the seat server",
                    };
                    ui.label(match &a.principal {
                        Principal::Everyone => i.tr("Everyone"),
                        p => p.name(),
                    });
                    ui.label(i.tr(kind));
                    combo(ui, i, &format!("seat_use_{k}"), &mut a.may_use, &VALUES);
                    combo(
                        ui,
                        i,
                        &format!("seat_borrow_{k}"),
                        &mut a.may_borrow,
                        &VALUES,
                    );
                    if ui.button(i.tr("Remove")).clicked() {
                        remove = Some(k);
                    }
                    ui.end_row();
                }
            });
        if let Some(k) = remove {
            b.access.remove(k);
        }
        ui.label(i.tr("Whom one entry does not permit it may not, whatever another one allows."));
        let mut search = false;
        ui.horizontal_wrapped(|ui| {
            let l = ui.label(i.tr("Add users or groups"));
            let r = ui
                .add(egui::TextEdit::singleline(&mut self.find).desired_width(160.0))
                .labelled_by(l.id);
            let enter = r.lost_focus() && ui.input(|k| k.key_pressed(egui::Key::Enter));
            search = ui.button(i.tr("Find")).clicked() || enter;
            let name = self.find.trim().to_string();
            let named = !name.is_empty();
            if ui
                .add_enabled(named, egui::Button::new(i.tr("Add as user")))
                .clicked()
            {
                wanted = Some(Principal::User(name.clone()));
            }
            if ui
                .add_enabled(named, egui::Button::new(i.tr("Add as group")))
                .clicked()
            {
                wanted = Some(Principal::Group(name));
            }
            if ui.button(i.tr("Add everyone")).clicked() {
                wanted = Some(Principal::Everyone);
            }
        });
        for e in &self.found {
            ui.horizontal(|ui| {
                if ui.button(i.tr("Add")).clicked() {
                    wanted = Some(e.principal.clone());
                }
                ui.label(e.principal.name());
                ui.weak(&e.description);
            });
        }
        if let Some(p) = wanted
            && b.access.iter().all(|a| a.principal != p)
        {
            b.access.push(Access::new(p));
        }
        if search {
            let find = self.find.trim().to_string();
            self.with_admin(move |a| Done::Found(a.directory(&find)));
        }
    }

    fn failover(&mut self, ui: &mut egui::Ui, i: &I18n, shown: &Administration) {
        egui::Grid::new("seat_pairing")
            .num_columns(2)
            .show(ui, |ui| pairing(ui, i, &shown.pairing));
        ui.separator();
        let mut test = None;
        if shown.role == Role::Standby {
            ui.label(i.tr(
                "The primary server's administration shows its pairing code under \"Failover\".",
            ));
            egui::Grid::new("seat_primary")
                .num_columns(2)
                .show(ui, |ui| {
                    let l = ui.label(i.tr("Primary server (name:port)"));
                    ui.text_edit_singleline(&mut self.primary.address)
                        .labelled_by(l.id);
                    ui.end_row();
                    let l = ui.label(i.tr("Pairing code"));
                    ui.add(egui::TextEdit::singleline(&mut self.primary.code).password(true))
                        .labelled_by(l.id);
                    ui.end_row();
                });
            ui.horizontal(|ui| {
                if ui.button(i.tr("Test connection")).clicked() {
                    test = Some(self.primary.address.clone());
                }
                if ui.button(i.tr("Connect to the primary server")).clicked() {
                    let p = self.primary.clone();
                    self.have("The primary server is set", move |a| a.set_primary(&p));
                }
            });
        } else {
            ui.horizontal(|ui| {
                ui.label(i.tr("Standby server"));
                combo(
                    ui,
                    i,
                    "seat_failover",
                    &mut self.c.failover,
                    &[(Failover::On, "Switch on"), (Failover::Off, "Switch off")],
                );
            });
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Its address for this server (name:port)"));
                ui.add(
                    egui::TextEdit::singleline(&mut self.c.standby)
                        .hint_text("https://standby.example.com:8661")
                        .desired_width(240.0),
                )
                .labelled_by(l.id);
                if ui.button(i.tr("Test connection")).clicked() {
                    test = Some(self.c.standby.clone());
                }
            });
            ui.horizontal(|ui| {
                ui.label(i.tr("Pairing code"));
                if ui.button(i.tr("Copy")).clicked() {
                    ui.ctx().copy_text(shown.pairing_code.clone());
                    self.message = Some(Ok(
                        "The pairing code is copied. The standby server's administration asks for it."
                            .into(),
                    ));
                }
            });
            let paired = !shown.configuration.standby.is_empty();
            if ui
                .add_enabled(
                    paired,
                    egui::Button::new(i.tr("Switch off and sign out from the standby server")),
                )
                .on_hover_text(i.tr("Before the standby server is replaced by another one"))
                .clicked()
            {
                self.c.standby.clear();
                self.c.failover = Failover::Off;
                if let Some(s) = &mut self.shown {
                    s.configuration = self.c.clone();
                }
                self.have("The standby server is signed out", |a| a.sign_out_standby());
            }
        }
        if let Some(address) = test {
            let reached = i.tr("The other server answers:").to_string();
            self.with_admin(move |a| {
                Done::Said(a.test(&address).map(|name| format!("{reached} {name}")))
            });
        }
    }

    fn requests(&mut self, ui: &mut egui::Ui, i: &I18n, shown: &Administration) {
        if shown.requests.is_empty() {
            ui.label(i.tr("Nobody asks for modules."));
        }
        for r in &shown.requests {
            ui.horizontal_wrapped(|ui| {
                ui.strong(format!("{} ({})", r.user, r.computer));
                ui.label(crate::seats_ui::labels(&r.modules, i));
                if ui.button(i.tr("Done")).clicked() {
                    let id = r.id.clone();
                    self.have("The request is settled", move |a| a.request_done(&id));
                }
            });
        }
    }
}

/// A module to select, several with Ctrl; whether it was clicked twice.
fn pick(ui: &mut egui::Ui, chosen: &mut BTreeSet<String>, key: &str, i: &I18n) -> bool {
    let r = ui.selectable_label(chosen.contains(key), module_label(key, i));
    if r.clicked() {
        let more = ui.input(|k| k.modifiers.command || k.modifiers.shift);
        let had = chosen.contains(key);
        if !more {
            chosen.clear();
        }
        if more && had {
            chosen.remove(key);
        } else {
            chosen.insert(key.into());
        }
    }
    r.double_clicked()
}

/// The two windows in the application.
#[derive(Default)]
pub struct Tools {
    pub admin: Option<Box<SeatAdmin>>,
    pub monitor: Option<Box<Monitor>>,
}

impl AppState {
    /// The seat server this computer uses, for the administrator who sits at it.
    fn seat_server(&self) -> String {
        self.kept_seats().map(|k| k.server).unwrap_or_default()
    }

    pub fn open_seat_administration(&mut self) {
        if self.seat_tools.admin.is_none() {
            self.seat_tools.admin = Some(Box::new(SeatAdmin::new(&self.seat_server())));
        }
    }

    pub fn open_seat_monitor(&mut self) {
        let admin = self.seat_tools.admin.as_ref().and_then(|a| a.admin.clone());
        let server = match &admin {
            Some(a) => a.client().url().to_string(),
            None => self.seat_server(),
        };
        self.seat_tools.monitor = Some(Box::new(Monitor::new(&server, admin)));
    }
}

pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let i = state.i18n.clone();
    let user = state.editor();
    if let Some(mut t) = state.seat_tools.admin.take() {
        let (mut open, mut monitor) = (true, false);
        egui::Window::new(i.tr("Seat server administration"))
            .id(egui::Id::unique("seat_administration"))
            .open(&mut open)
            .default_size([760.0, 640.0])
            .vscroll(true)
            .show(ctx, |ui| monitor = t.ui(ui, &i, &*state.picker, &user));
        if open || !t.may_close() {
            state.seat_tools.admin = Some(t);
        }
        if monitor {
            state.open_seat_monitor();
        }
    }
    if let Some(mut m) = state.seat_tools.monitor.take() {
        let mut open = true;
        egui::Window::new(i.tr("Seat monitor"))
            .id(egui::Id::unique("seat_monitor"))
            .open(&mut open)
            .default_size([620.0, 480.0])
            .vscroll(true)
            .show(ctx, |ui| m.ui(ui, &i, &*state.picker, &user));
        if open {
            state.seat_tools.monitor = Some(m);
        }
    }
}

/// The administration or only the monitor in a window of its own (`--seat-administration`,
/// `--seat-monitor`), for a server without the application in use.
pub struct Standalone {
    state: AppState,
    admin: Option<SeatAdmin>,
}

impl Standalone {
    pub fn new(mut state: AppState, administration: bool) -> Standalone {
        let admin = administration.then(|| SeatAdmin::new(&state.seat_server()));
        if !administration {
            state.open_seat_monitor();
        }
        Standalone { state, admin }
    }

    pub fn title(&self) -> &'static str {
        if self.admin.is_some() {
            "Seat server administration"
        } else {
            "Seat monitor"
        }
    }

    fn language(&mut self, ui: &mut egui::Ui) {
        let mut code = self.state.i18n.lang().to_string();
        let before = code.clone();
        egui::ComboBox::from_id_salt("seat_language")
            .selected_text(crate::help::language_name(&code))
            .show_ui(ui, |ui| {
                for l in I18n::languages() {
                    ui.selectable_value(&mut code, l.to_string(), crate::help::language_name(l));
                }
            });
        if code != before {
            let value = seized_core::value::Value::Text(code);
            if let Err(e) = self.state.set_setting("user.gui.language", value) {
                self.state.status = e;
            }
            self.state.apply_settings();
        }
    }
}

impl eframe::App for Standalone {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            self.language(ui);
            let i = self.state.i18n.clone();
            let user = self.state.editor();
            let mut monitor = false;
            egui::ScrollArea::vertical().show(ui, |ui| {
                if let Some(t) = &mut self.admin {
                    monitor = t.ui(ui, &i, &*self.state.picker, &user);
                } else if let Some(m) = &mut self.state.seat_tools.monitor {
                    m.ui(ui, &i, &*self.state.picker, &user);
                }
            });
            if monitor {
                let a = self.admin.as_ref().and_then(|t| t.admin.clone());
                let at = a.as_ref().map_or("", |a| a.client().url()).to_string();
                self.state.seat_tools.monitor = Some(Box::new(Monitor::new(&at, a)));
            }
            if self.admin.is_some() {
                window(&mut self.state, ui.ctx());
            }
        });
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    r.register(
        ActionDef::new(
            "tools.seat_administration",
            "Seat server administration…",
            "Set up a seat server: bundles of modules, who may use and borrow them, the usage log and the standby server",
        )
        .ui_only(),
        |s: &mut AppState, _| {
            s.open_seat_administration();
            Ok(())
        },
    );
    r.register(
        ActionDef::new(
            "tools.seat_monitor",
            "Seat monitor…",
            "Show who uses which modules of a seat server now",
        )
        .ui_only(),
        |s: &mut AppState, _| {
            s.open_seat_monitor();
            Ok(())
        },
    );
}
