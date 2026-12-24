//! The seat monitor and the usage report's form (T14.32, ADR-0307, ADR-0308; spec SYS-027,
//! SYS-032 to SYS-034): who uses which modules of a seat server now, and tables of what was
//! used when.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use eframe::egui;
use seized_cloud::seats::{Admin, Client, Error, reported};
use seized_core::features;
use seized_core::seats::{Overview, Pairing};
use seized_store::project_file::{Environment, SystemEnv};
use seized_store::seat_report::{Arguments, Period, SAMPLE, Zone};

use crate::i18n::I18n;
use crate::picker::{FileKind, FilePicker};
use crate::seat_admin_ui::combo;

/// Work on a thread of its own, with its result.
pub struct Work<T>(Receiver<T>);

impl<T: Send + 'static> Work<T> {
    pub fn start(work: impl FnOnce() -> T + Send + 'static) -> Work<T> {
        let (tx, rx) = channel();
        // The window may be gone meanwhile; the result is dropped then.
        std::thread::spawn(move || tx.send(work()));
        Work(rx)
    }
}

/// The result of `work` once it is there.
pub fn take<T>(work: &mut Option<Work<T>>, ctx: &egui::Context) -> Option<T> {
    match work.as_ref()?.0.try_recv() {
        Ok(t) => {
            *work = None;
            Some(t)
        }
        Err(TryRecvError::Empty) => {
            ctx.request_repaint_after(Duration::from_millis(100));
            None
        }
        Err(TryRecvError::Disconnected) => {
            *work = None;
            None
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Users,
    Licenses,
    General,
}

const TABS: [(Tab, &str); 3] = [
    (Tab::Users, "Users"),
    (Tab::Licenses, "Modules"),
    (Tab::General, "General"),
];

/// What a look at the server brings, with the way to look again.
type Look = Result<(Client, Option<Admin>, Overview), Error>;

pub struct Monitor {
    address: String,
    password: String,
    client: Option<Client>,
    admin: Option<Admin>,
    overview: Option<Overview>,
    asking: Option<Work<Look>>,
    asked: Instant,
    /// Seconds between two looks.
    interval: u32,
    tab: Tab,
    chosen: usize,
    error: Option<String>,
    report: Option<Report>,
}

/// `n`, or what stands for any number.
pub fn number(n: Option<u32>, i: &I18n) -> String {
    n.map_or_else(|| i.tr("any number").into(), |n| n.to_string())
}

pub fn module_label<'a>(key: &'a str, i: &'a I18n) -> &'a str {
    features::module(key).map_or(key, |m| i.tr(m.label))
}

fn time(secs: i64) -> String {
    seized_core::datetime::DateTimeFormat::os().date_time(secs)
}

/// How a server stands to the other one, in rows of a grid.
pub fn pairing(ui: &mut egui::Ui, i: &I18n, p: &Pairing) {
    let mut row = |label: &str, text: String| {
        ui.label(i.tr(label));
        ui.label(text);
        ui.end_row();
    };
    let other = if p.other.is_empty() {
        i.tr("none").to_string()
    } else {
        p.other.clone()
    };
    row("The other server", other);
    if !p.other.is_empty() {
        let c = if p.connected {
            "Connected"
        } else {
            "Not connected"
        };
        row("Connection", i.tr(c).into());
    }
    for (label, at) in [
        ("May stand in until", p.valid_until),
        ("Stands in since", p.serving_since),
        ("Locked until", p.locked_until),
    ] {
        if let Some(at) = at {
            row(label, time(at));
        }
    }
    if !p.error.is_empty() {
        row("Last fault", i.tr(&p.error).into());
    }
}

impl Monitor {
    pub fn new(address: &str, admin: Option<Admin>) -> Monitor {
        let mut m = Monitor {
            address: address.to_string(),
            password: String::new(),
            client: admin.as_ref().map(|a| a.client().clone()),
            admin,
            overview: None,
            asking: None,
            asked: Instant::now(),
            interval: 30,
            tab: Tab::Users,
            chosen: 0,
            error: None,
            report: None,
        };
        if m.client.is_some() {
            m.ask();
        }
        m
    }

    #[cfg(test)]
    pub fn has_answer(&self) -> bool {
        self.overview.is_some()
    }

    /// Looks at the server again.
    fn ask(&mut self) {
        let (client, admin) = (self.client.clone(), self.admin.clone());
        let (address, password) = (self.address.clone(), self.password.clone());
        self.asked = Instant::now();
        self.asking = Some(Work::start(move || {
            let client = match client {
                Some(c) => c,
                None => Client::new(&address)?,
            };
            let admin = match admin {
                None if !password.is_empty() => Some(client.sign_in(&password)?),
                a => a,
            };
            let o = match &admin {
                Some(a) => a.overview()?,
                None => client.overview("")?,
            };
            Ok((client, admin, o))
        }));
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, i: &I18n, picker: &dyn FilePicker, user: &str) {
        match take(&mut self.asking, ui.ctx()) {
            Some(Ok((c, a, o))) => {
                self.password.clear();
                (self.client, self.admin, self.overview) = (Some(c), a, Some(o));
                self.error = None;
            }
            Some(Err(e)) => self.error = Some(e.text),
            None => {}
        }
        if self.client.is_some() && self.asking.is_none() {
            let pause = Duration::from_secs(u64::from(self.interval));
            if self.asked.elapsed() >= pause {
                self.ask();
            }
            ui.ctx().request_repaint_after(pause);
        }
        ui.horizontal_wrapped(|ui| {
            let l = ui.label(i.tr("Seat server (name:port)"));
            let on = self.client.is_some();
            ui.add_enabled(
                !on,
                egui::TextEdit::singleline(&mut self.address)
                    .hint_text("seats.example.com:8660")
                    .desired_width(220.0),
            )
            .labelled_by(l.id);
            if on {
                if ui.button(i.tr("Disconnect")).clicked() {
                    (self.client, self.admin, self.overview) = (None, None, None);
                    self.asking = None;
                }
                let l = ui.label(i.tr("Refresh, in seconds"));
                ui.add(egui::DragValue::new(&mut self.interval).range(5..=3600))
                    .labelled_by(l.id);
            } else {
                let l = ui.label(i.tr("Administrator password"));
                ui.add(
                    egui::TextEdit::singleline(&mut self.password)
                        .password(true)
                        .hint_text(i.tr("only to see names"))
                        .desired_width(140.0),
                )
                .labelled_by(l.id);
                let enter = ui.input(|k| k.key_pressed(egui::Key::Enter));
                if (ui.button(i.tr("Connect")).clicked() || enter) && self.asking.is_none() {
                    self.ask();
                }
            }
            if ui.button(i.tr("Create report…")).clicked() {
                self.report = Some(Report::new(self.admin.clone()));
            }
        });
        crate::backstage::show_error(ui, &self.error.as_ref().map(|e| i.tr(e).to_string()));
        if let Some(r) = &mut self.report
            && r.ui(ui, i, picker, user)
        {
            self.report = None;
        }
        let Some(o) = &self.overview else {
            return;
        };
        ui.horizontal(|ui| {
            for (tab, label) in TABS {
                if ui
                    .selectable_value(&mut self.tab, tab, i.tr(label))
                    .changed()
                {
                    self.chosen = 0;
                }
            }
        });
        ui.separator();
        match self.tab {
            Tab::Users => users(ui, i, o, &mut self.chosen),
            Tab::Licenses => licenses(ui, i, o, &mut self.chosen),
            Tab::General => general(ui, i, o),
        }
    }
}

fn users(ui: &mut egui::Ui, i: &I18n, o: &Overview, chosen: &mut usize) {
    ui.label(format!("{} {}", i.tr("Computers:"), o.computers));
    let Some(sessions) = &o.sessions else {
        ui.label(i.tr("This server shows names only with the administrator's password."));
        return;
    };
    egui::Grid::new("seat_users")
        .num_columns(3)
        .striped(true)
        .show(ui, |ui| {
            for h in ["User", "Computer", "Since"] {
                ui.strong(i.tr(h));
            }
            ui.end_row();
            for (k, s) in sessions.iter().enumerate() {
                ui.selectable_value(chosen, k, &s.user);
                ui.label(&s.computer);
                ui.label(time(s.started));
                ui.end_row();
            }
            for l in o.loans.iter().flatten() {
                ui.label(&l.user);
                ui.label(&l.computer);
                ui.label(format!("{} {}", i.tr("borrowed until"), time(l.until)));
                ui.end_row();
            }
        });
    if let Some(s) = sessions.get(*chosen) {
        ui.separator();
        ui.label(format!("{} {}", i.tr("Program version:"), s.version));
        let modules = crate::seats_ui::labels(&s.modules, i);
        ui.label(format!("{} {modules}", i.tr("In use:")));
    }
}

fn licenses(ui: &mut egui::Ui, i: &I18n, o: &Overview, chosen: &mut usize) {
    egui::Grid::new("seat_modules")
        .num_columns(5)
        .striped(true)
        .show(ui, |ui| {
            for h in ["Module", "Module bundle", "In use", "Borrowed", "Free"] {
                ui.strong(i.tr(h));
            }
            ui.end_row();
            for (k, r) in o.rows.iter().enumerate() {
                ui.selectable_value(chosen, k, module_label(&r.module, i));
                ui.label(i.tr(&r.bundle));
                ui.label(r.counts.used.to_string());
                ui.label(r.counts.borrowed.to_string());
                ui.label(number(r.counts.free, i));
                ui.end_row();
            }
        });
    if let Some(r) = o.rows.get(*chosen)
        && !r.holders.is_empty()
    {
        ui.separator();
        ui.label(format!("{} {}", i.tr("Used by:"), r.holders.join(", ")));
    }
}

fn general(ui: &mut egui::Ui, i: &I18n, o: &Overview) {
    egui::Grid::new("seat_general")
        .num_columns(2)
        .show(ui, |ui| {
            let state = if o.serving {
                "Gives out seats"
            } else {
                "Gives out no seats now"
            };
            for (label, text) in [
                ("Server", o.name.clone()),
                ("Version", o.version.clone()),
                ("Role", i.tr(o.role.label()).to_string()),
                ("State", i.tr(state).to_string()),
                ("Running since", time(o.started)),
            ] {
                ui.label(i.tr(label));
                ui.label(text);
                ui.end_row();
            }
            pairing(ui, i, &o.pairing);
        });
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Span {
    FullDays,
    Days,
    Hours,
    Between,
}

/// The form of a usage report.
pub struct Report {
    admin: Option<Admin>,
    server: String,
    password: String,
    definition: String,
    span: Span,
    count: u32,
    from: String,
    to: String,
    computer_time: bool,
    making: Option<Work<Result<(PathBuf, usize), String>>>,
    message: Option<Result<String, String>>,
}

impl Report {
    pub fn new(admin: Option<Admin>) -> Report {
        Report {
            admin,
            server: String::new(),
            password: String::new(),
            definition: String::new(),
            span: Span::FullDays,
            count: 1,
            from: String::new(),
            to: String::new(),
            computer_time: true,
            making: None,
            message: None,
        }
    }

    fn arguments(&self, i: &I18n) -> Result<Arguments, String> {
        if self.definition.trim().is_empty() {
            return Err("Choose an output definition".into());
        }
        Ok(Arguments {
            server: self.server.clone(),
            definition: self.definition.trim().into(),
            zone: if self.computer_time {
                Zone::Computer
            } else {
                Zone::Utc
            },
            period: match self.span {
                Span::FullDays => Period::FullDays(self.count),
                Span::Days => Period::Days(self.count),
                Span::Hours => Period::Hours(self.count),
                Span::Between => {
                    Period::Between(Period::time(&self.from)?, Period::time(&self.to)?)
                }
            },
            language: i.lang().to_string(),
            logs: None,
            password: None,
            silent: false,
        })
    }

    /// Draws the form; whether it is done.
    pub fn ui(&mut self, ui: &mut egui::Ui, i: &I18n, picker: &dyn FilePicker, user: &str) -> bool {
        if let Some(done) = take(&mut self.making, ui.ctx()) {
            self.message =
                Some(done.map(|(file, rows)| {
                    format!("{} {} ({rows})", i.tr("Written to"), file.display())
                }));
        }
        let mut close = false;
        ui.group(|ui| {
            ui.strong(i.tr("Usage report"));
            egui::Grid::new("seat_report")
                .num_columns(2)
                .show(ui, |ui| {
                    if self.admin.is_none() {
                        let l = ui.label(i.tr("Reporting service (name:port)"));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.server)
                                .hint_text("seats.example.com:8662"),
                        )
                        .labelled_by(l.id);
                        ui.end_row();
                        let l = ui.label(i.tr("Password"));
                        ui.add(egui::TextEdit::singleline(&mut self.password).password(true))
                            .labelled_by(l.id);
                        ui.end_row();
                    }
                    let l = ui.label(i.tr("Output definition"));
                    ui.horizontal(|ui| {
                        ui.text_edit_singleline(&mut self.definition)
                            .labelled_by(l.id);
                        if ui.button(i.tr("Browse…")).clicked()
                            && let Some(p) = picker.open_file(Path::new(""), FileKind::Xml)
                        {
                            self.definition = p.display().to_string();
                        }
                        if ui.button(i.tr("Write a sample…")).clicked()
                            && let Some(p) =
                                picker.save_file(Path::new(""), "seat-report.xml", FileKind::Xml)
                        {
                            self.message = match std::fs::write(&p, SAMPLE) {
                                Ok(()) => {
                                    self.definition = p.display().to_string();
                                    None
                                }
                                Err(e) => Some(Err(format!("{}: {e}", p.display()))),
                            };
                        }
                    });
                    ui.end_row();
                    ui.label(i.tr("Period"));
                    ui.horizontal(|ui| {
                        combo(
                            ui,
                            i,
                            "seat_report_span",
                            &mut self.span,
                            &[
                                (Span::FullDays, "Last full days"),
                                (Span::Days, "Last days"),
                                (Span::Hours, "Last hours"),
                                (Span::Between, "From, to"),
                            ],
                        );
                        if self.span == Span::Between {
                            let hint = "31.12.2026 23:59:59";
                            for t in [&mut self.from, &mut self.to] {
                                ui.add(
                                    egui::TextEdit::singleline(t)
                                        .hint_text(hint)
                                        .desired_width(150.0),
                                );
                            }
                        } else {
                            ui.add(egui::DragValue::new(&mut self.count).range(1..=100_000));
                        }
                    });
                    ui.end_row();
                    ui.label(i.tr("Time zone"));
                    combo(
                        ui,
                        i,
                        "seat_report_zone",
                        &mut self.computer_time,
                        &[(true, "Computer time"), (false, "UTC")],
                    );
                    ui.end_row();
                });
            ui.horizontal(|ui| {
                let idle = self.making.is_none();
                if ui
                    .add_enabled(idle, egui::Button::new(i.tr("Create")))
                    .clicked()
                {
                    self.message = None;
                    match self.arguments(i) {
                        Ok(a) => self.make(a, user.to_string()),
                        Err(e) => self.message = Some(Err(e)),
                    }
                }
                close = ui.button(i.tr("Close")).clicked();
            });
            match &self.message {
                Some(Ok(m)) => {
                    ui.label(m);
                }
                Some(Err(e)) => crate::backstage::show_error(ui, &Some(i.tr(e).to_string())),
                None => {}
            }
        });
        close
    }

    fn make(&mut self, a: Arguments, user: String) {
        let (admin, password) = (self.admin.clone(), self.password.clone());
        self.making = Some(Work::start(move || {
            let now = SystemEnv.now();
            a.make(user, now, |from, to| {
                let log = match &admin {
                    Some(admin) => admin.log(from, to),
                    None => reported(&a.server, &password, from, to),
                };
                log.map_err(String::from)
            })
        }));
    }
}
