//! The seat window (T14.32, ADR-0307; spec SYS-022, SYS-023, SYS-025, CLD-015): connecting to a
//! seat server, choosing a bundle, borrowing a seat with and without a connection, and asking
//! the administrators for modules. Without a seat it holds the program until there is one.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use eframe::egui;
use seized_cloud::seats::{Client, Error, Kept, Seat};
use seized_core::action::{ActionDef, ActionRegistry};
use seized_core::features::{self, BASE};
use seized_core::seats::{BorrowRequest, Choice, Lent};

use crate::i18n::I18n;
use crate::picker::FileKind;
use crate::seats::{Source, choices, confirmation, is_remote_session};
use crate::state::AppState;

/// How long after the start a held Shift key opens the window.
const GREETING: Duration = Duration::from_secs(4);

/// What came of a call to the server.
enum Done {
    Choices(Result<Vec<Choice>, Error>),
    Seat(Result<Seat, Error>),
    Lent(Result<Lent, Error>),
    Returned(Result<(), Error>),
    Asked(Result<(), Error>),
}

/// What the user wants done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ask {
    Connect,
    Disconnect,
    Start,
    Borrow,
    Return,
    WriteRequest,
    LoadConfirmation,
    Modules,
    Exit,
}

pub struct SeatTool {
    kept: Kept,
    password: String,
    choices: Vec<Choice>,
    chosen: u32,
    days: u32,
    /// The modules to borrow of a static bundle.
    part: BTreeSet<String>,
    /// The modules asked for.
    wanted: BTreeSet<String>,
    running: Option<Receiver<Done>>,
    message: Option<Result<String, String>>,
    remote: bool,
}

/// The labels of `modules`, in the catalogue's order.
pub fn labels(modules: &BTreeSet<String>, i: &I18n) -> String {
    let all: Vec<&str> = features::modules()
        .filter(|m| modules.contains(m.key))
        .map(|m| i.tr(m.label))
        .collect();
    all.join(", ")
}

/// A checkbox for each of `modules`; [`BASE`] always belongs to them.
pub fn module_boxes(
    ui: &mut egui::Ui,
    i: &I18n,
    modules: impl Iterator<Item = features::Module>,
    chosen: &mut BTreeSet<String>,
) {
    for m in modules {
        let mut on = m.key == BASE || chosen.contains(m.key);
        let free = m.key != BASE;
        if ui
            .add_enabled(free, egui::Checkbox::new(&mut on, i.tr(m.label)))
            .changed()
        {
            if on {
                chosen.insert(m.key.into());
            } else {
                chosen.remove(m.key);
            }
        }
    }
}

#[cfg(test)]
impl SeatTool {
    pub fn is_idle(&self) -> bool {
        self.running.is_none()
    }

    pub fn said(&self) -> Option<&Result<String, String>> {
        self.message.as_ref()
    }

    pub fn has_choices(&self) -> bool {
        self.is_idle() && !self.choices.is_empty()
    }
}

impl SeatTool {
    fn start(&mut self, work: impl FnOnce() -> Done + Send + 'static) {
        let (tx, rx) = channel();
        self.running = Some(rx);
        std::thread::spawn(move || {
            // The window may be gone meanwhile. A seat nobody takes is given back then.
            let _ = tx.send(work());
        });
    }

    fn choice(&self) -> Option<&Choice> {
        self.choices.iter().find(|c| c.id == self.chosen)
    }

    /// Whether a borrowed seat runs, and until when.
    fn loan(&self, now: i64) -> Option<&Lent> {
        self.kept.loan.as_ref().filter(|l| now < l.loan.until)
    }

    fn connection(&mut self, ui: &mut egui::Ui, i: &I18n) -> Option<Ask> {
        let mut ask = None;
        egui::Grid::new("seat_server")
            .num_columns(2)
            .show(ui, |ui| {
                let l = ui.label(i.tr("Seat server (name:port)"));
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.kept.server)
                            .hint_text("seats.example.com:8660")
                            .desired_width(240.0),
                    )
                    .labelled_by(l.id);
                    let named = !self.kept.server.trim().is_empty();
                    if ui
                        .add_enabled(named, egui::Button::new(i.tr("Connect")))
                        .clicked()
                    {
                        ask = Some(Ask::Connect);
                    }
                    if ui
                        .add_enabled(named, egui::Button::new(i.tr("Disconnect")))
                        .clicked()
                    {
                        ask = Some(Ask::Disconnect);
                    }
                });
                ui.end_row();
                let l = ui.label(i.tr("Account at the seat server"));
                ui.add(
                    egui::TextEdit::singleline(&mut self.kept.account)
                        .hint_text(i.tr("empty for your account on this computer"))
                        .desired_width(240.0),
                )
                .labelled_by(l.id);
                ui.end_row();
                if !self.kept.account.is_empty() {
                    let l = ui.label(i.tr("Password"));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.password)
                            .password(true)
                            .desired_width(240.0),
                    )
                    .labelled_by(l.id);
                    ui.end_row();
                }
            });
        ask
    }

    fn bundles(&mut self, ui: &mut egui::Ui, i: &I18n) -> Option<Ask> {
        let mut ask = None;
        ui.strong(i.tr("Bundles for you"));
        for c in &self.choices {
            ui.horizontal_wrapped(|ui| {
                let r = ui
                    .radio_value(&mut self.chosen, c.id, i.tr(&c.name))
                    .on_hover_text(labels(&c.modules, i));
                if r.changed() {
                    self.part = c.modules.clone();
                }
                if let Some(why) = c.refused {
                    ui.colored_label(ui.visuals().warn_fg_color, i.tr(why.text()));
                }
            });
        }
        let Some(c) = self.choice().cloned() else {
            return ask;
        };
        ui.checkbox(
            &mut self.kept.always,
            i.tr("Always use this bundle, without asking"),
        );
        let free = c.refused.is_none();
        if ui
            .add_enabled(free, egui::Button::new(i.tr("Start with this bundle")))
            .clicked()
        {
            ask = Some(Ask::Start);
        }
        ui.separator();
        ui.strong(i.tr("Borrow a seat"));
        ui.label(
            i.tr("A borrowed seat works without a connection to the server until its period ends."),
        );
        if self.remote {
            ui.label(i.tr("A seat cannot be borrowed in a remote desktop session."));
            return ask;
        }
        if !c.may_borrow {
            ui.label(i.tr("You may not borrow this bundle."));
            return ask;
        }
        if c.kind == seized_core::seats::Kind::Static {
            ui.collapsing(i.tr("Modules to borrow"), |ui| {
                let all = features::modules().filter(|m| c.modules.contains(m.key));
                module_boxes(ui, i, all, &mut self.part);
            });
        }
        ui.horizontal(|ui| {
            self.days_field(ui, i);
            if ui
                .add_enabled(free, egui::Button::new(i.tr("Borrow")))
                .clicked()
            {
                ask = Some(Ask::Borrow);
            }
            ui.label(format!("{} {}", i.tr("At most, in days:"), c.longest));
        });
        ask
    }

    fn days_field(&mut self, ui: &mut egui::Ui, i: &I18n) {
        let l = ui.label(i.tr("Days"));
        ui.add(egui::DragValue::new(&mut self.days).range(1..=3650))
            .labelled_by(l.id);
    }

    /// Borrowing by files, for a computer that does not reach the server.
    fn files(&mut self, ui: &mut egui::Ui, i: &I18n, extend: bool) -> Option<Ask> {
        let mut ask = None;
        ui.label(i.tr(
            "Write a request file, send it to the administrator of the seat server, and load the confirmation file you get back.",
        ));
        if extend {
            ui.label(i.tr("The request asks for more days of the borrowed seat."));
        }
        if self.remote {
            ui.label(i.tr("A seat cannot be borrowed in a remote desktop session."));
            return None;
        }
        ui.horizontal(|ui| {
            self.days_field(ui, i);
            if ui.button(i.tr("Write request file…")).clicked() {
                ask = Some(Ask::WriteRequest);
            }
            let asked = self.kept.request.is_some();
            if ui
                .add_enabled(asked, egui::Button::new(i.tr("Load confirmation file…")))
                .clicked()
            {
                ask = Some(Ask::LoadConfirmation);
            }
        });
        ask
    }
}

/// How things stand, in a sentence or two.
fn standing(state: &AppState, ui: &mut egui::Ui, i: &I18n) {
    match &state.seats.source {
        Source::Everything => {
            ui.label(i.tr("No seat server is used: every module is available."));
        }
        Source::Policy(file) => {
            ui.label(i.tr("A module policy says which modules are available."))
                .on_hover_text(file.display().to_string());
        }
        Source::Loan(l) => {
            ui.label(format!(
                "{} {}",
                i.tr("Borrowed until"),
                state.shown_time(l.loan.until)
            ));
            ui.label(format!(
                "{}: {}",
                i.tr(&l.bundle),
                labels(&l.loan.modules, i)
            ));
        }
        Source::Server(seat) => {
            let ((at, _), c) = (seat.servers(), seat.choice());
            ui.label(format!("{} {at}", i.tr("Connected to")));
            ui.label(format!("{}: {}", i.tr(&c.name), labels(&c.modules, i)));
        }
        Source::Nothing(_) => {}
    }
    if let Some(why) = state.seats.lost() {
        ui.colored_label(ui.visuals().error_fg_color, i.tr(why));
        // At the start there is no work yet.
        if !matches!(state.seats.source, Source::Nothing(_)) {
            ui.label(i.tr("Your work is saved. The program goes on as soon as there is a seat."));
        }
    }
}

impl AppState {
    pub fn open_seat_tool(&mut self) {
        let (kept, message) = match self.kept_seats() {
            Ok(k) => (k, None),
            Err(e) => (Kept::default(), Some(Err(e))),
        };
        self.seats.tool = Some(Box::new(SeatTool {
            chosen: kept.bundle.unwrap_or_default(),
            password: self.seats.password.clone().unwrap_or_default(),
            kept,
            choices: Vec::new(),
            days: 7,
            part: BTreeSet::new(),
            wanted: BTreeSet::new(),
            running: None,
            message,
            remote: is_remote_session(),
        }));
        // The bundles are there to choose from at once.
        if self
            .seats
            .tool
            .as_ref()
            .is_some_and(|t| !t.kept.server.is_empty())
        {
            let mut tool = self.seats.tool.take();
            if let Some(t) = &mut tool {
                self.seat_ask(t, Ask::Connect);
            }
            self.seats.tool = tool;
        }
    }

    /// Does what the user asked for; what the server is needed for goes on in the background.
    fn seat_ask(&mut self, t: &mut SeatTool, ask: Ask) {
        t.message = None;
        self.seats.password = Some(t.password.clone()).filter(|p| !p.is_empty());
        let who = self.seat_caller(t.kept.account.trim());
        let kept = t.kept.clone();
        let done = match ask {
            Ask::Connect => {
                t.choices.clear();
                t.start(move || {
                    let all = choices(&kept.server, &kept.standby, &who);
                    Done::Choices(all.map(|(_, all)| all))
                });
                Ok(None)
            }
            Ask::Start => {
                let bundle = t.chosen;
                t.start(move || Done::Seat(Seat::start(&kept.server, &kept.standby, who, bundle)));
                Ok(None)
            }
            Ask::Borrow => {
                let r = BorrowRequest {
                    caller: who,
                    bundle: t.chosen,
                    modules: t.part.clone(),
                    days: t.days,
                    extend: t
                        .loan(self.env.now())
                        .map(|l| l.loan.id.clone())
                        .unwrap_or_default(),
                };
                let server = match t.loan(self.env.now()) {
                    Some(l) => l.server.clone(),
                    None => kept.server,
                };
                t.start(move || Done::Lent(Client::new(&server).and_then(|c| c.borrow(&r))));
                Ok(None)
            }
            Ask::Return => {
                if let Some(l) = kept.loan {
                    t.start(move || {
                        Done::Returned(Client::new(&l.server).and_then(|c| c.give_back(&l.loan.id)))
                    });
                }
                Ok(None)
            }
            Ask::Modules => {
                let wanted = t.wanted.clone();
                t.start(move || {
                    Done::Asked(Client::new(&kept.server).and_then(|c| c.ask_for(&who, &wanted)))
                });
                Ok(None)
            }
            Ask::Disconnect => self.disconnect_seats().map(|()| {
                t.kept = self.kept_seats().unwrap_or_default();
                t.choices.clear();
                Some("Disconnected from the seat server")
            }),
            Ask::WriteRequest => {
                match self
                    .picker
                    .save_file(Path::new(""), "seat-request.json", FileKind::Json)
                {
                    Some(to) => self
                        .write_seat_request(&mut t.kept, t.days, &to)
                        .map(|()| Some("The request file is written")),
                    None => Ok(None),
                }
            }
            Ask::LoadConfirmation => match self.picker.open_file(Path::new(""), FileKind::Json) {
                Some(from) => confirmation(&from, &t.kept, self.env.now()).and_then(|l| {
                    self.use_loan(t.kept.clone(), l)?;
                    t.kept = self.kept_seats()?;
                    Ok(Some("The seat is borrowed"))
                }),
                None => Ok(None),
            },
            Ask::Exit => {
                self.exit_requested = true;
                Ok(None)
            }
        };
        t.message = done.map(|m| m.map(String::from)).transpose();
    }

    /// Takes what the server answered; whether the window may close.
    fn seat_answer(&mut self, t: &mut SeatTool, done: Done) -> bool {
        let said = match done {
            Done::Choices(all) => all.map(|all| {
                if !all.iter().any(|c| c.id == t.chosen) {
                    t.chosen = all.first().map_or(0, |c| c.id);
                }
                t.choices = all;
                t.part = t.choice().map(|c| c.modules.clone()).unwrap_or_default();
                None
            }),
            Done::Seat(seat) => match seat {
                Ok(seat) => {
                    let mut kept = t.kept.clone();
                    kept.bundle = Some(t.chosen);
                    kept.account = kept.account.trim().to_string();
                    if let Err(e) = self.hold_seat(kept, seat) {
                        self.report_error(e);
                    }
                    self.after_seats(true);
                    self.status = self.i18n.tr("Connected to the seat server").into();
                    return true;
                }
                Err(e) => Err(e),
            },
            Done::Lent(l) => l.and_then(|l| {
                self.use_loan(t.kept.clone(), l)?;
                t.kept = self.kept_seats()?;
                Ok(Some("The seat is borrowed"))
            }),
            Done::Returned(r) => r.and_then(|()| {
                t.kept.loan = None;
                t.kept.save(&self.config.root)?;
                self.begin_seats(&crate::seats::Start {
                    silent: true,
                    ..Default::default()
                });
                Ok(Some("The seat is returned"))
            }),
            Done::Asked(r) => r.map(|()| {
                t.wanted.clear();
                Some("The administrators see your request")
            }),
        };
        t.message = match said {
            Ok(m) => m.map(|m| Ok(m.to_string())),
            Err(e) => Some(Err(e.text)),
        };
        false
    }

    /// Shift held while the program starts opens the window (SYS-023).
    fn seat_greeting(&mut self, ctx: &egui::Context) {
        let Some(until) = self.seats.greeting else {
            return;
        };
        let held = ctx.input(|i| i.modifiers.shift);
        if held || Instant::now() > until {
            self.seats.greeting = None;
        } else {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        if held && self.seats.tool.is_none() {
            self.open_seat_tool();
        }
    }

    pub fn greet_seats(&mut self) {
        self.seats.greeting = Some(Instant::now() + GREETING);
    }
}

pub fn window(state: &mut AppState, ctx: &egui::Context) {
    state.seat_greeting(ctx);
    if state.poll_seats() {
        ctx.request_repaint_after(Duration::from_secs(2));
    }
    // Without a seat the window is there whatever closed it.
    if state.seats.lost().is_some() && state.seats.tool.is_none() {
        state.open_seat_tool();
    }
    let Some(mut t) = state.seats.tool.take() else {
        return;
    };
    let answer = t.running.as_ref().map(Receiver::try_recv);
    match answer {
        Some(Err(TryRecvError::Empty)) => ctx.request_repaint_after(Duration::from_millis(100)),
        Some(Err(TryRecvError::Disconnected)) => t.running = None,
        Some(Ok(done)) => {
            t.running = None;
            if state.seat_answer(&mut t, done) {
                return;
            }
        }
        None => {}
    }
    let i = state.i18n.clone();
    let (mut open, mut ask) = (true, None);
    let locked = state.seats.lost().is_some();
    let height = ctx.content_rect().height() - 140.0;
    let mut content = |ui: &mut egui::Ui| {
        ui.set_width(520.0);
        egui::ScrollArea::vertical()
            .max_height(height)
            // Otherwise it stays as small as the window was before a section opened.
            .min_scrolled_height(height)
            .show(ui, |ui| ask = body(state, &mut t, ui, &i, locked));
    };
    if locked && matches!(state.dialog, Some(crate::state::Dialog::ConfirmExit)) {
        // The question whether to save a configurator's model comes first.
    } else if locked {
        egui::Modal::new(egui::Id::unique("seats")).show(ctx, |ui| {
            ui.heading(i.tr("Seats"));
            content(ui);
        });
    } else {
        egui::Window::new(i.tr("Seats"))
            .id(egui::Id::unique("seats"))
            .open(&mut open)
            .resizable(false)
            .show(ctx, |ui| content(ui));
    }
    if let Some(ask) = ask {
        state.seat_ask(&mut t, ask);
    }
    if open {
        state.seats.tool = Some(t);
    }
}

fn body(
    state: &AppState,
    t: &mut SeatTool,
    ui: &mut egui::Ui,
    i: &I18n,
    locked: bool,
) -> Option<Ask> {
    let mut ask = None;
    let mut take = |a: Option<Ask>| ask = ask.or(a);
    standing(state, ui, i);
    let idle = t.running.is_none();
    let loan = t.loan(state.env.now()).cloned();
    ui.add_enabled_ui(idle, |ui| {
        ui.separator();
        if loan.is_some() {
            ui.horizontal(|ui| {
                t.days_field(ui, i);
                if ui.button(i.tr("Extend from today")).clicked() {
                    take(Some(Ask::Borrow));
                }
                if ui.button(i.tr("Return the seat")).clicked() {
                    take(Some(Ask::Return));
                }
            });
            ui.label(i.tr("Both need a connection to the seat server."));
        } else {
            take(t.connection(ui, i));
            if !t.choices.is_empty() {
                ui.separator();
                take(t.bundles(ui, i));
            }
        }
        ui.separator();
        ui.collapsing(i.tr("Borrow without a connection"), |ui| {
            take(t.files(ui, i, loan.is_some()));
        });
        let missing: Vec<features::Module> = features::modules()
            .filter(|m| m.key != BASE && !state.permits(m.key))
            .collect();
        if !t.kept.server.is_empty() && !missing.is_empty() {
            ui.collapsing(i.tr("Ask for modules"), |ui| {
                module_boxes(ui, i, missing.into_iter(), &mut t.wanted);
                let some = !t.wanted.is_empty();
                if ui
                    .add_enabled(some, egui::Button::new(i.tr("Send the request")))
                    .clicked()
                {
                    take(Some(Ask::Modules));
                }
            });
        }
    });
    ui.separator();
    if !idle {
        ui.spinner();
    }
    match &t.message {
        Some(Ok(m)) => {
            ui.label(i.tr(m));
        }
        Some(Err(e)) => crate::backstage::show_error(ui, &Some(i.tr(e).to_string())),
        None => {}
    }
    if locked && ui.button(i.tr("Exit the program")).clicked() {
        take(Some(Ask::Exit));
    }
    ask
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    r.register(
        ActionDef::new(
            "tools.seats",
            "Seats…",
            "Connect to a seat server, choose a bundle of modules, borrow a seat for work without a connection, and ask for modules",
        )
        .ui_only(),
        |s: &mut AppState, _| {
            s.open_seat_tool();
            Ok(())
        },
    );
}
