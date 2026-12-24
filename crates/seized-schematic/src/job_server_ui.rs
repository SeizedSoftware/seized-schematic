//! The view of the job server (ECC-030, ECC-042 to ECC-045, ADR-0199): its workers with their
//! definitions, its jobs with what can be done with them, and its logs. The same things as the
//! server's page in the browser, read over the same API.

use std::collections::BTreeMap;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use eframe::egui;
use seized_cloud::Client;
use seized_core::cloud::{DefinitionState, JobInfo, JobState, LogLine, WorkerInfo};
use seized_core::config_job::{self as cj, LogAge};

use crate::i18n::I18n;
use crate::state::AppState;

/// How often a visible view asks the server again.
const REFRESH: Duration = Duration::from_secs(2);

/// The page sizes of the job list (ECC-044).
const PAGE_SIZES: [usize; 4] = [10, 25, 50, 100];

/// The severities of the logs (ECC-045), as the server names them, with their labels.
const SEVERITIES: [(&str, &str); 5] = [
    ("info", "Information"),
    ("startstop", "Start and stop"),
    ("error", "Errors"),
    ("warning", "Warnings"),
    ("detail", "Details"),
];

/// The states of a job (ECC-044) with their labels.
const STATES: [(JobState, &str); 5] = [
    (JobState::Queued, "Queued"),
    (JobState::Running, "Running"),
    (JobState::Succeeded, "Finished successfully"),
    (JobState::Failed, "Finished in error"),
    (JobState::Cancelled, "Cancelled"),
];

fn state_label(s: JobState) -> &'static str {
    STATES.iter().find(|(x, _)| *x == s).map_or("", |(_, l)| l)
}

fn worker_label(status: &str) -> (&'static str, &'static str) {
    match status {
        "idle" => ("○", "Waiting for jobs"),
        "working" => ("▶", "Working on jobs"),
        "full" => ("■", "Working, no free slot"),
        _ => ("✖", "Unavailable"),
    }
}

/// What the server last said.
#[derive(Debug, Clone, Default)]
struct Snapshot {
    workers: Vec<WorkerInfo>,
    definitions: Vec<DefinitionState>,
    jobs: Vec<JobInfo>,
    log: Vec<LogLine>,
    cleanup_days: u32,
}

/// What a user asks of the server.
#[derive(Debug, Clone, PartialEq)]
enum Command {
    Refresh,
    /// A queued job to a place in the queue.
    Move(String, &'static str),
    Stop(String),
    Cancel(String),
    Delete(String),
    Note(String, String),
}

/// The thread that talks to the server: a slow server never holds up the window.
struct Link {
    server: String,
    token: String,
    commands: mpsc::Sender<Command>,
    answers: mpsc::Receiver<Result<Snapshot, String>>,
    /// Commands sent and not yet answered.
    open: usize,
    asked: Instant,
}

impl Link {
    fn start(server: &str, token: &str, client: Client) -> Link {
        let (commands, todo) = mpsc::channel::<Command>();
        let (tx, answers) = mpsc::channel();
        // Ends with the view's side of the channel.
        std::thread::spawn(move || {
            for c in todo {
                if tx.send(run(&client, &c)).is_err() {
                    return;
                }
            }
        });
        let mut l = Link {
            server: server.to_string(),
            token: token.to_string(),
            commands,
            answers,
            open: 0,
            asked: Instant::now(),
        };
        l.send(Command::Refresh);
        l
    }

    fn send(&mut self, c: Command) {
        if self.commands.send(c).is_ok() {
            self.open += 1;
            self.asked = Instant::now();
        }
    }
}

/// Does `c`, then reads everything anew.
fn run(client: &Client, c: &Command) -> Result<Snapshot, String> {
    match c {
        Command::Refresh => {}
        Command::Move(id, to) => drop(client.move_job(id, to)?),
        Command::Stop(id) => drop(client.stop_job(id)?),
        Command::Cancel(id) => drop(client.cancel_job(id)?),
        Command::Delete(id) => client.remove_job(id)?,
        Command::Note(id, text) => drop(client.set_job_note(id, text)?),
    }
    Ok(Snapshot {
        workers: client.workers()?,
        definitions: client.job_definitions()?,
        jobs: client.jobs()?,
        log: client.job_log()?,
        cleanup_days: client.job_settings()?.cleanup_days,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Page {
    #[default]
    Workers,
    Jobs,
    Logs,
}

/// The job list's filters (ECC-044); empty ones let everything through.
#[derive(Debug, Clone, Default)]
struct Filter {
    state: Option<JobState>,
    priority: String,
    name: String,
    definition: String,
    worker: String,
}

impl Filter {
    /// Whether job `j`, run by the worker called `worker`, is listed.
    fn shows(&self, j: &JobInfo, worker: &str) -> bool {
        let has = |text: &str, part: &str| {
            part.trim().is_empty() || text.to_lowercase().contains(&part.trim().to_lowercase())
        };
        self.state.is_none_or(|s| s == j.state)
            && (self.priority.is_empty() || self.priority == j.priority)
            && has(&j.name, &self.name)
            && has(&j.definition, &self.definition)
            && has(worker, &self.worker)
    }
}

/// The view's state.
pub(crate) struct JobServerView {
    link: Option<Link>,
    data: Snapshot,
    error: Option<String>,
    page: Page,
    /// The token typed here, kept for this session only.
    token: String,
    filter: Filter,
    size: usize,
    /// The job list's page, from 0.
    at: usize,
    /// The severities not shown.
    hidden: Vec<&'static str>,
    all_logs: bool,
    /// The job whose details are open, and its note while it is edited.
    job: Option<(String, String)>,
    /// Whether the open job's log is shown.
    log_of: Option<String>,
}

impl Default for JobServerView {
    fn default() -> JobServerView {
        JobServerView {
            link: None,
            data: Snapshot::default(),
            error: None,
            page: Page::default(),
            token: String::new(),
            filter: Filter::default(),
            size: 25,
            at: 0,
            hidden: Vec::new(),
            all_logs: false,
            job: None,
            log_of: None,
        }
    }
}

impl JobServerView {
    /// The token for the job server: typed in the view, else the environment's.
    pub(crate) fn token(&self) -> Option<String> {
        Some(self.token.trim().to_string())
            .filter(|t| !t.is_empty())
            .or_else(|| std::env::var("SEIZED_TOKEN").ok())
            .filter(|t| !t.trim().is_empty())
    }

    /// Takes what the server answered.
    fn receive(&mut self) {
        let Some(l) = self.link.as_mut() else {
            return;
        };
        while let Ok(r) = l.answers.try_recv() {
            l.open = l.open.saturating_sub(1);
            match r {
                Ok(d) => {
                    self.data = d;
                    self.error = None;
                }
                Err(e) => self.error = Some(e),
            }
        }
    }

    fn worker_name<'a>(&'a self, id: Option<&'a str>) -> &'a str {
        let id = id.unwrap_or_default();
        self.data
            .workers
            .iter()
            .find(|w| w.id == id)
            .map_or(id, |w| w.alias.as_str())
    }
}

fn severity_color(ui: &egui::Ui, severity: &str) -> egui::Color32 {
    let dark = ui.visuals().dark_mode;
    match severity {
        "startstop" if dark => egui::Color32::from_rgb(0x4c, 0xc3, 0x6a),
        "startstop" => egui::Color32::from_rgb(0x1a, 0x7f, 0x37),
        "error" => ui.visuals().error_fg_color,
        "warning" => egui::Color32::from_rgb(0xe0, 0x70, 0x00),
        "detail" => ui.visuals().weak_text_color(),
        _ => ui.visuals().text_color(),
    }
}

/// The view.
pub(crate) fn view(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    let server = state
        .settings
        .text("user.jobserver.server")
        .trim()
        .to_string();
    let mut actions: Vec<&'static str> = Vec::new();
    let mut commands: Vec<Command> = Vec::new();
    let mut open: Option<String> = None;
    let mut asks = Vec::new();
    let busy = state.job_worker.as_ref().map(|w| w.busy());
    ui.horizontal_wrapped(|ui| {
        let start = egui::Button::new(i.tr("Start worker"));
        if ui.add_enabled(busy.is_none(), start).clicked() {
            actions.push("JobWorkerStart");
        }
        let stop = egui::Button::new(i.tr("Stop worker"));
        if ui.add_enabled(busy.is_some(), stop).clicked() {
            actions.push("JobWorkerStop");
        }
        if ui.button(i.tr("Open in the browser")).clicked() {
            actions.push("JobServerBrowser");
        }
        match busy {
            Some(n) => ui.label(format!("{}: {n}", i.tr("Jobs on this computer"))),
            None => ui.weak(i.tr("This computer takes no jobs")),
        };
        // The perspective of this view shows no catalog, where the choice stands otherwise.
        crate::config_workbench_ui::perspective_choice(state, ui, &mut asks);
    });
    let v = &mut *state.job_server;
    if server.is_empty() {
        ui.label(i.tr("Enter the job server's address in the settings, page Job server"));
    } else {
        connect(v, ui, &i, &server);
        ui.separator();
        if v.token().is_none() {
            ui.label(i.tr("Enter your token for the job server; your administrator gives you one"));
        }
        ui.horizontal(|ui| {
            for (p, label) in [
                (Page::Workers, "Workers"),
                (Page::Jobs, "Jobs"),
                (Page::Logs, "Logs"),
            ] {
                ui.selectable_value(&mut v.page, p, i.tr(label));
            }
        });
        egui::ScrollArea::both()
            .id_salt("job_server")
            .auto_shrink(false)
            .show(ui, |ui| match v.page {
                Page::Workers => workers(v, ui, &i, &mut open),
                Page::Jobs => jobs(v, ui, &i, &mut commands),
                Page::Logs => logs(v, ui, &i),
            });
        details(v, ui.ctx(), &i, &server, &mut commands, &mut open);
        job_log(v, ui.ctx(), &i);
        if let Some(l) = v.link.as_mut() {
            for c in commands {
                l.send(c);
            }
        }
        ui.ctx().request_repaint_after(REFRESH);
    }
    if let Some(url) = open {
        state.launch = Some(url);
    }
    for a in asks {
        if let Err(e) = a(state) {
            state.report_error(e);
        }
    }
    for a in actions {
        let mut c = seized_core::action::ActionContext::new();
        if let Err(e) = state.run_action(None, a, &mut c) {
            state.report_error(e.to_string());
        }
    }
}

/// Keeps the connection to `server`: made when there is a token, made again when either
/// changed, asked again while the view is seen.
fn connect(v: &mut JobServerView, ui: &mut egui::Ui, i: &I18n, server: &str) {
    v.receive();
    let from_environment = v.token.is_empty() && v.token().is_some();
    ui.horizontal_wrapped(|ui| {
        ui.label(server);
        if !from_environment {
            let l = ui.label(i.tr("Token"));
            // Taken over when it is complete, not with each letter.
            let mut typed = ui.data_mut(|d| {
                d.get_temp::<String>(egui::Id::unique("job_server_token"))
                    .unwrap_or_else(|| v.token.clone())
            });
            let r = ui
                .add(
                    egui::TextEdit::singleline(&mut typed)
                        .password(true)
                        .desired_width(200.0),
                )
                .labelled_by(l.id);
            if r.lost_focus() {
                v.token = typed.trim().to_string();
            }
            ui.data_mut(|d| d.insert_temp(egui::Id::unique("job_server_token"), typed));
        }
    });
    if let Some(e) = &v.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    let Some(token) = v.token() else {
        return;
    };
    match v.link.as_mut() {
        Some(l) if l.server == server && l.token == token => {
            if l.open == 0 && l.asked.elapsed() >= REFRESH {
                l.send(Command::Refresh);
            }
            if l.open > 0 {
                // The answer comes from another thread, which cannot wake the window.
                ui.ctx().request_repaint_after(Duration::from_millis(100));
            }
        }
        _ => {
            v.data = Snapshot::default();
            v.link = Some(Link::start(server, &token, Client::new(server, &token)));
        }
    }
}

/// The workers with their definitions (ECC-042, ECC-043).
fn workers(v: &JobServerView, ui: &mut egui::Ui, i: &I18n, open: &mut Option<String>) {
    if v.data.workers.is_empty() && v.error.is_none() && v.token().is_some() {
        ui.weak(i.tr("No worker has registered"));
    }
    for w in &v.data.workers {
        let (mark, label) = worker_label(&w.status);
        egui::CollapsingHeader::new(format!(
            "{mark} {}: {} ({} / {})",
            w.alias,
            i.tr(label),
            w.running,
            w.slots
        ))
        .id_salt(("job_worker", &w.id))
        .default_open(true)
        .show(ui, |ui| {
            for d in v.data.definitions.iter().filter(|d| d.worker == w.id) {
                definition(d, ui, i, open);
            }
        });
    }
}

/// The marker colours of a definition (ECC-043): yellow where it differs, red where it cannot
/// run.
fn marker(ui: &egui::Ui, d: &DefinitionState) -> Option<(&'static str, egui::Color32)> {
    match d.marker.as_str() {
        "differs" if ui.visuals().dark_mode => {
            Some(("⚠", egui::Color32::from_rgb(0xf2, 0xc9, 0x4c)))
        }
        "differs" => Some(("⚠", egui::Color32::from_rgb(0x9a, 0x6b, 0x00))),
        "error" => Some(("✖", ui.visuals().error_fg_color)),
        _ => None,
    }
}

fn definition(d: &DefinitionState, ui: &mut egui::Ui, i: &I18n, open: &mut Option<String>) {
    let mark = marker(ui, d);
    let title = match mark {
        Some((m, c)) => egui::RichText::new(format!("{m} {}", d.file)).color(c),
        None => egui::RichText::new(&d.file),
    };
    let r = egui::CollapsingHeader::new(title)
        .id_salt(("job_definition", &d.worker, &d.file))
        .show(ui, |ui| {
            if !d.text.is_empty() {
                let c = mark.map_or(ui.visuals().text_color(), |(_, c)| c);
                ui.colored_label(c, &d.text);
            }
            egui::Grid::new(("job_definition_details", &d.worker, &d.file)).show(ui, |ui| {
                let missing = d.expected.keys().filter(|k| !d.details.contains_key(*k));
                for k in d.details.keys().chain(missing) {
                    detail(d, k, ui, i, open);
                    ui.end_row();
                }
            });
        });
    if !d.text.is_empty() {
        r.header_response.on_hover_text(&d.text);
    }
}

/// One detail of a definition: what differs in the marker's colour, with the reference's value
/// as its tooltip; a place in the network as a link.
fn detail(d: &DefinitionState, key: &str, ui: &mut egui::Ui, i: &I18n, open: &mut Option<String>) {
    ui.label(i.tr(key));
    let value = d.details.get(key).map_or("—", String::as_str);
    let expected = d.expected.get(key);
    let mut text = egui::RichText::new(value);
    if let (Some(_), Some((_, c))) = (expected, marker(ui, d)) {
        text = text.color(c);
    }
    let r = match d.links.get(key) {
        Some(url) => {
            let r = ui.link(text);
            if r.clicked() {
                *open = Some(url.clone());
            }
            r
        }
        None => ui.label(text),
    };
    if let Some(e) = expected {
        let e = if e.is_empty() { "—" } else { e };
        r.on_hover_text(format!("{}: {e}", i.tr("Expected")));
    }
}

/// The job list (ECC-044).
fn jobs(v: &mut JobServerView, ui: &mut egui::Ui, i: &I18n, commands: &mut Vec<Command>) {
    let before = (v.size, format!("{:?}", v.filter));
    ui.horizontal_wrapped(|ui| {
        let all = i.tr("All");
        let l = ui.label(i.tr("Status"));
        egui::ComboBox::from_id_salt("job_state_filter")
            .selected_text(v.filter.state.map_or(all, |s| i.tr(state_label(s))))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut v.filter.state, None, all);
                for (s, label) in STATES {
                    ui.selectable_value(&mut v.filter.state, Some(s), i.tr(label));
                }
            })
            .response
            .labelled_by(l.id);
        let l = ui.label(i.tr("Priority"));
        let shown = match v.filter.priority.as_str() {
            "" => all,
            p => i.tr(priority_label(p)),
        };
        egui::ComboBox::from_id_salt("job_priority_filter")
            .selected_text(shown)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut v.filter.priority, String::new(), all);
                for p in PRIORITIES {
                    let label = i.tr(priority_label(p));
                    ui.selectable_value(&mut v.filter.priority, p.to_string(), label);
                }
            })
            .response
            .labelled_by(l.id);
        for (label, text) in [
            ("Name", &mut v.filter.name),
            ("Definition", &mut v.filter.definition),
            ("Worker", &mut v.filter.worker),
        ] {
            let l = ui.label(i.tr(label));
            ui.add(egui::TextEdit::singleline(text).desired_width(100.0))
                .labelled_by(l.id);
        }
        let l = ui.label(i.tr("Jobs per page"));
        egui::ComboBox::from_id_salt("job_page_size")
            .selected_text(v.size.to_string())
            .show_ui(ui, |ui| {
                for n in PAGE_SIZES {
                    ui.selectable_value(&mut v.size, n, n.to_string());
                }
            })
            .response
            .labelled_by(l.id);
    });
    if before != (v.size, format!("{:?}", v.filter)) {
        v.at = 0;
    }
    let shown: Vec<&JobInfo> = v
        .data
        .jobs
        .iter()
        .filter(|j| v.filter.shows(j, v.worker_name(j.worker.as_deref())))
        .collect();
    let pages = shown.len().div_ceil(v.size).max(1);
    let at = v.at.min(pages - 1);
    let mut picked: Option<(String, String)> = None;
    let mut log_of: Option<String> = None;
    egui::Grid::new("job_list").striped(true).show(ui, |ui| {
        for h in [
            "Status",
            "Job",
            "Definition",
            "Priority",
            "Worker",
            "Actions",
        ] {
            ui.strong(i.tr(h));
        }
        ui.end_row();
        for j in shown.iter().skip(at * v.size).take(v.size) {
            ui.label(i.tr(state_label(j.state)))
                .on_hover_text(cj::time_text(j.finished.unwrap_or(j.submitted)));
            let r = ui.selectable_label(v.job.as_ref().is_some_and(|(id, _)| *id == j.id), &j.name);
            if r.clicked() {
                picked = Some((j.id.clone(), j.note.clone()));
            }
            ui.label(&j.definition);
            ui.label(i.tr(priority_label(&j.priority)));
            ui.label(v.worker_name(j.worker.as_deref()));
            ui.horizontal(|ui| {
                row_actions(j, ui, i, commands);
                if ui.small_button(i.tr("Log")).clicked() {
                    log_of = Some(j.id.clone());
                }
            });
            ui.end_row();
        }
    });
    v.at = at;
    if picked.is_some() {
        v.job = picked;
    }
    if log_of.is_some() {
        v.log_of = log_of;
    }
    ui.horizontal(|ui| {
        if ui
            .add_enabled(at > 0, egui::Button::new("<"))
            .on_hover_text(i.tr("Previous page"))
            .clicked()
        {
            v.at = at - 1;
        }
        ui.label(format!("{} / {pages}", at + 1));
        if ui
            .add_enabled(at + 1 < pages, egui::Button::new(">"))
            .on_hover_text(i.tr("Next page"))
            .clicked()
        {
            v.at = at + 1;
        }
    });
    kept(v, ui, i);
}

/// How long finished jobs are kept (ECC-044, ECC-045).
fn kept(v: &JobServerView, ui: &mut egui::Ui, i: &I18n) {
    if v.data.cleanup_days > 0 {
        ui.weak(format!(
            "{}: {}",
            i.tr("Finished jobs are kept, in days"),
            v.data.cleanup_days
        ));
    }
}

/// The priorities as the server names them, first to last.
const PRIORITIES: [&str; 4] = ["highest", "high", "normal", "low"];

fn priority_label(p: &str) -> &'static str {
    match p {
        "highest" => "Highest",
        "high" => "High",
        "low" => "Low",
        _ => "Normal",
    }
}

/// What can be done with job `j` in its state.
fn row_actions(j: &JobInfo, ui: &mut egui::Ui, i: &I18n, commands: &mut Vec<Command>) {
    let mut button = |label: &str, tip: &str, c: Command| {
        if ui
            .small_button(i.tr(label))
            .on_hover_text(i.tr(tip))
            .clicked()
        {
            commands.push(c);
        }
    };
    let id = || j.id.clone();
    if j.state == JobState::Queued {
        button(
            "Highest",
            "Next, right after the running jobs",
            Command::Move(id(), "highestPriority"),
        );
        button(
            "Next highest",
            "Below the jobs that already have the highest priority",
            Command::Move(id(), "nextHighest"),
        );
        button(
            "Lowest",
            "To the end of the queue",
            Command::Move(id(), "lowest"),
        );
    }
    if j.state == JobState::Running {
        button(
            "Stop",
            "Stop it at its next safe point and queue it again from its first step",
            Command::Stop(id()),
        );
    }
    if j.state.is_over() {
        button("Delete", "Remove it from the list", Command::Delete(id()));
    } else {
        button("Cancel", "End it for good", Command::Cancel(id()));
    }
}

/// The open job: its message, note, input, result data and files (ECC-044).
fn details(
    v: &mut JobServerView,
    ctx: &egui::Context,
    i: &I18n,
    server: &str,
    commands: &mut Vec<Command>,
    open: &mut Option<String>,
) {
    let Some((id, mut note)) = v.job.clone() else {
        return;
    };
    let Some(j) = v.data.jobs.iter().find(|j| j.id == id) else {
        v.job = None;
        return;
    };
    let on_server = |href: &str| {
        if href.starts_with('/') {
            format!("{}{href}", server.trim_end_matches('/'))
        } else {
            href.to_string()
        }
    };
    let mut keep = true;
    egui::Window::new(i.tr("Job"))
        .id(egui::Id::unique("job_server_job"))
        .open(&mut keep)
        .default_width(420.0)
        .show(ctx, |ui| {
            ui.strong(&j.name);
            egui::Grid::new("job_details").show(ui, |ui| {
                let mut row = |k: &str, value: &str| {
                    if !value.is_empty() {
                        ui.label(i.tr(k));
                        ui.label(value);
                        ui.end_row();
                    }
                };
                row("Status", i.tr(state_label(j.state)));
                row("Job number", &j.id);
                row("Message", &j.message);
                row("Queued", &cj::time_text(j.submitted));
                row("Finished", &j.finished.map_or(String::new(), cj::time_text));
                row("Results folder", j.folder.as_deref().unwrap_or_default());
                for (k, value) in &j.params {
                    row(k, value);
                }
            });
            let l = ui.label(i.tr("Job note"));
            ui.add(crate::widgets::multiline(&mut note).desired_rows(2))
                .labelled_by(l.id);
            if ui
                .add_enabled(note != j.note, egui::Button::new(i.tr("Save note")))
                .clicked()
            {
                commands.push(Command::Note(j.id.clone(), note.clone()));
            }
            for d in &j.downloads {
                if ui.link(&d.title).clicked() {
                    *open = Some(on_server(&d.href));
                }
            }
            if ui.button(i.tr("Progress page")).clicked() {
                *open = Some(on_server(&format!("/jobs/status/{}", j.id)));
            }
            if !j.result.is_empty() {
                ui.strong(i.tr("Result data"));
                let text = serde_json::to_string_pretty(&j.result).unwrap_or_default();
                egui::ScrollArea::vertical()
                    .max_height(240.0)
                    .show(ui, |ui| ui.monospace(text));
            }
        });
    v.job = keep.then_some((id, note));
}

/// The severity checkboxes (ECC-045), which the server's log and a job's share.
fn severities(hidden: &mut Vec<&'static str>, ui: &mut egui::Ui, i: &I18n) {
    for (key, label) in SEVERITIES {
        let mut on = !hidden.contains(&key);
        let text = egui::RichText::new(i.tr(label)).color(severity_color(ui, key));
        if ui.checkbox(&mut on, text).changed() {
            hidden.retain(|h| *h != key);
            if !on {
                hidden.push(key);
            }
        }
    }
}

/// The server's log (ECC-045): newest first, in groups by age.
fn logs(v: &mut JobServerView, ui: &mut egui::Ui, i: &I18n) {
    ui.horizontal_wrapped(|ui| {
        severities(&mut v.hidden, ui, i);
        ui.selectable_value(&mut v.all_logs, false, i.tr("Today's"));
        ui.selectable_value(&mut v.all_logs, true, i.tr("All logs"));
    });
    let mut groups: BTreeMap<LogAge, Vec<&LogLine>> = BTreeMap::new();
    for l in &v.data.log {
        if !v.hidden.contains(&l.severity.as_str()) {
            groups.entry(LogAge::now(l.time)).or_default().push(l);
        }
    }
    for age in LogAge::ALL {
        let lines = groups.remove(&age).unwrap_or_default();
        if lines.is_empty() || (age != LogAge::Today && !v.all_logs) {
            continue;
        }
        egui::CollapsingHeader::new(i.tr(age.label()))
            .id_salt(("job_log_age", age.label()))
            .default_open(true)
            .show(ui, |ui| {
                egui::Grid::new(("job_log", age.label())).show(ui, |ui| {
                    for l in lines {
                        ui.weak(cj::time_text(l.time));
                        ui.colored_label(severity_color(ui, &l.severity), &l.text);
                        ui.end_row();
                    }
                });
            });
    }
    kept(v, ui, i);
}

/// The log of a job in a window of its own, coloured and filtered as the server's.
fn job_log(v: &mut JobServerView, ctx: &egui::Context, i: &I18n) {
    let Some(id) = v.log_of.clone() else {
        return;
    };
    let Some(j) = v.data.jobs.iter().find(|j| j.id == id) else {
        v.log_of = None;
        return;
    };
    let hidden = &mut v.hidden;
    let mut keep = true;
    egui::Window::new(i.tr("Job log"))
        .id(egui::Id::unique("job_server_log"))
        .open(&mut keep)
        .default_size([520.0, 320.0])
        .show(ctx, |ui| {
            ui.strong(&j.name);
            ui.horizontal_wrapped(|ui| severities(hidden, ui, i));
            egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
                if j.log.is_empty() {
                    ui.weak(i.tr("The log comes with the end of the job"));
                }
                for l in &j.log {
                    let s = cj::line_severity(l);
                    if !hidden.contains(&s) {
                        ui.colored_label(severity_color(ui, s), l);
                    }
                }
            });
        });
    if !keep {
        v.log_of = None;
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use egui_kittest::{Harness, kittest::Queryable};
    use seized_core::cloud::{JobDefinitionInfo, JobFinished, NewJob, WorkerRegistration};
    use seized_core::value::Value;

    use super::*;
    use crate::actions::tests::{Checked, test_state};

    const SERVER: &str = "http://jobs.example.com";

    fn definition(file: &str, model: &str, error: Option<&str>) -> JobDefinitionInfo {
        serde_json::from_value(serde_json::json!({
            "file": file,
            "name": "Feed",
            "priority": "normal",
            "worker_mutex": null,
            "global_mutex": null,
            "digest": model,
            "error": error,
            "details": { "model": model, "incoming folder": "//files/jobs/in" },
        }))
        .unwrap()
    }

    /// A server with two workers whose definitions differ and three jobs, the first failed; the
    /// view on it, on `page`.
    fn shown(dir: &std::path::Path, page: Page) -> (Client, Harness<'static, Checked>) {
        let data = dir.join("server");
        let token = seized_server::init(&data, "Acme", "a@example.com", "Ada")
            .unwrap()
            .secret;
        let client = Client::with(
            Arc::new(seized_server::InProcess::new(&data).unwrap()),
            &token,
        );
        let register = |alias: &str, definitions| {
            client
                .register_worker(&WorkerRegistration {
                    alias: alias.into(),
                    slots: 2,
                    definitions,
                })
                .unwrap()
        };
        let one = register("one", vec![definition("feed.jmx", "/srv/a.sscm", None)]);
        let broken = definition("bad.jmx", "", Some("line 3: no model"));
        register(
            "two",
            vec![definition("feed.jmx", "/srv/b.sscm", None), broken],
        );
        for n in 1..=3 {
            client
                .submit_job(&NewJob {
                    definition: "feed.jmx".into(),
                    file: Some(format!("/in/order {n}.xml")),
                })
                .unwrap();
        }
        let order = client.take_job(&one.id).unwrap().unwrap();
        let done = JobFinished {
            ok: false,
            name: "Feed_1".into(),
            folder: None,
            log: vec!["ok config.set_value".into(), "FAILED config.save".into()],
            progress: Default::default(),
        };
        client.finish_job(&one.id, &order.id, &done).unwrap();
        let mut s = test_state(&dir.join("app"));
        s.settings
            .set("user.jobserver.server", Value::Text(SERVER.into()))
            .unwrap();
        s.job_server.token = token.clone();
        s.job_server.page = page;
        s.job_server.link = Some(Link::start(SERVER, &token, client.clone()));
        let h = Harness::builder()
            .with_size(egui::vec2(1100.0, 700.0))
            .build_ui_state(|ui, s: &mut Checked| view(s, ui), s);
        (client, h)
    }

    /// Steps until the server's answers are in.
    fn answered(h: &mut Harness<Checked>) {
        for _ in 0..500 {
            h.step();
            if h.state().job_server.link.as_ref().unwrap().open == 0 {
                h.step();
                h.step();
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("the server does not answer");
    }

    fn click(h: &mut Harness<Checked>, label: &str) {
        h.get_by_label(label).click();
        h.step();
        h.step();
    }

    #[test]
    fn workers_show_their_status_and_mark_definitions_that_differ_or_do_not_read() {
        // ECC-042, ECC-043 AC: the differing value is marked, with the reference's one said.
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join("app")).unwrap();
        let (_, mut h) = shown(tmp.path(), Page::Workers);
        answered(&mut h);
        h.get_by_label_contains("one: ");
        h.get_by_label_contains("two: ");
        assert!(h.query_by_label("line 3: no model").is_none());
        click(&mut h, "✖ bad.jmx");
        h.run_steps(20);
        h.get_by_label("line 3: no model");
        click(&mut h, "⚠ feed.jmx");
        h.run_steps(20);
        h.get_by_label("/srv/b.sscm").hover();
        h.run_steps(60);
        h.get_by_label_contains(": /srv/a.sscm");
    }

    #[test]
    fn jobs_are_filtered_cancelled_and_annotated() {
        // ECC-044 AC: a cancelled job shows as cancelled, a note stays with its job.
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join("app")).unwrap();
        let (client, mut h) = shown(tmp.path(), Page::Jobs);
        answered(&mut h);
        h.get_by_label("order 2.xml");
        h.state_mut().job_server.filter.name = "ORDER 3".into();
        h.step();
        h.step();
        assert!(h.query_by_label("order 2.xml").is_none());
        let i = h.state().i18n.clone();
        click(&mut h, i.tr("Cancel"));
        answered(&mut h);
        h.get_by_label(i.tr("Cancelled"));
        let cancelled = |j: &JobInfo| j.state == JobState::Cancelled;
        assert_eq!(
            client
                .jobs()
                .unwrap()
                .iter()
                .filter(|j| cancelled(j))
                .count(),
            1
        );
        click(&mut h, "order 3.xml");
        h.state_mut().job_server.job.as_mut().unwrap().1 = "for Ada".into();
        h.step();
        click(&mut h, i.tr("Save note"));
        answered(&mut h);
        let noted = client.jobs().unwrap().into_iter().find(cancelled).unwrap();
        assert_eq!(noted.note, "for Ada");
    }

    #[test]
    fn the_logs_hide_a_severity_and_a_job_has_a_log_of_its_own() {
        // ECC-045 AC: without warnings and details the errors stay.
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join("app")).unwrap();
        let (_, mut h) = shown(tmp.path(), Page::Logs);
        answered(&mut h);
        let i = h.state().i18n.clone();
        h.get_by_label("Job Feed_1 failed");
        h.get_by_label("one: feed.jmx (Feed)");
        click(&mut h, i.tr("Details"));
        assert!(h.query_by_label("one: feed.jmx (Feed)").is_none());
        h.get_by_label("Job Feed_1 failed");
        let id = |j: &JobInfo| (j.state == JobState::Failed).then(|| j.id.clone());
        let failed = h.state().job_server.data.jobs.iter().find_map(id);
        h.state_mut().job_server.log_of = failed;
        h.step();
        h.step();
        h.get_by_label("FAILED config.save");
        assert!(h.query_by_label("ok config.set_value").is_none());
    }

    #[test]
    fn the_key_store_of_https_comes_from_the_settings_with_its_password_encrypted() {
        // ECA-013.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        assert!(
            s.job_server_key_store()
                .unwrap_err()
                .contains("--key-store")
        );
        s.set_setting(
            "user.jobserver.https.key_store",
            Value::Text("/k.p12".into()),
        )
        .unwrap();
        let key = s.config_key().unwrap();
        let sealed = seized_core::config_secret::seal(&key, "open sesame").unwrap();
        assert!(!sealed.contains("sesame"));
        s.set_setting("user.jobserver.https.password", Value::Text(sealed))
            .unwrap();
        let (file, password) = s.job_server_key_store().unwrap();
        assert_eq!(file, std::path::Path::new("/k.p12"));
        assert_eq!(password, "open sesame");
    }
}
