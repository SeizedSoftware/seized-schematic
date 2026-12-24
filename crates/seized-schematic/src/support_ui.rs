//! Mail, support reports and the information portal (T11.57, ADR-0152 amendment; spec
//! ECU-080, ECC-036, ECU-070, ECA-050, ECC-037): the send-mail command handing a MIME message
//! to the configured relay command, the problem report archive with an optional mail draft to
//! support, and the Help menu's information portal.

use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::action::{ActionContext, ActionDef, ActionError, ActionRegistry, Param};
use seized_core::mail::{Mail, recipients};
use seized_core::support::{self as sp, ReportPriority};

use crate::config_files_ui::{files_below, list};
use crate::state::AppState;

fn failed(e: impl std::fmt::Display) -> ActionError {
    ActionError::Failed(e.to_string())
}

/// What a problem report holds and where it goes (ECU-070, ECC-036).
#[derive(Debug, Clone)]
pub struct ProblemReport {
    pub description: String,
    pub priority: ReportPriority,
    pub include_model: bool,
    /// The files of the global resource path, which the model only names.
    pub include_resources: bool,
    /// The content of the plug-in folder.
    pub include_plugins: bool,
    /// What the data sources were asked, when that is logged (ECA-025).
    pub include_queries: bool,
    pub send_via_email: bool,
    /// The folder the archive is written into.
    pub folder: PathBuf,
}

impl ProblemReport {
    /// A report with everything in it, into `folder`.
    pub fn new(folder: PathBuf) -> ProblemReport {
        ProblemReport {
            description: String::new(),
            priority: ReportPriority::default(),
            include_model: true,
            include_resources: true,
            include_plugins: true,
            include_queries: true,
            send_via_email: false,
            folder,
        }
    }
}

/// What the start tells about a crash of an earlier run (ADR-0310).
#[derive(Debug, Clone)]
pub struct CrashNotice {
    /// The newest report.
    pub report: PathBuf,
    /// What was open; not reopened by itself, since drawing it may be what crashes.
    pub last: Option<crate::session::Last>,
}

/// The window telling of a crash: reopen the project, pack a problem report, or go on.
pub fn crash_window(state: &mut AppState, ctx: &egui::Context) {
    let Some(notice) = state.crash_notice.clone() else {
        return;
    };
    let i = state.i18n.clone();
    let mut done = false;
    egui::Window::new(i.tr("The program ended unexpectedly"))
        .id(egui::Id::unique("crash_notice"))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label(i.tr(
                "The last run stopped because of an error in the program. Changes to projects are saved as they are made.",
            ));
            if let Some(last) = &notice.last {
                ui.label(format!(
                    "{}: {}",
                    i.tr("Open at that time"),
                    last.project.display()
                ));
            }
            ui.label(format!("{}: {}", i.tr("Crash report"), notice.report.display()));
            ui.separator();
            ui.horizontal(|ui| {
                if let Some(last) = &notice.last
                    && ui.button(i.tr("Reopen project")).clicked()
                {
                    crate::session::reopen(state, last.clone());
                    done = true;
                }
                if ui
                    .button(i.tr("Pack problem report"))
                    .on_hover_text(i.tr(
                        "Writes an archive with the crash reports, the global resources and the plug-ins beside the report, to be sent to support.",
                    ))
                    .clicked()
                {
                    match state.pack_crash_report() {
                        Ok(p) => state.status = p.display().to_string(),
                        Err(e) => state.report_action_error(e),
                    }
                }
                if ui.button(i.tr("Close")).clicked() {
                    done = true;
                }
            });
        });
    if done {
        state.crash_notice = None;
    }
}

/// The window that asks for a problem report (ECC-036).
pub fn report_window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut r) = state.problem_report.take() else {
        return;
    };
    let i = state.i18n.clone();
    let can_send = state.support_address().is_some();
    let (mut open, mut write, mut choose) = (true, false, false);
    egui::Window::new(i.tr("Problem report"))
        .id(egui::Id::unique("problem_report"))
        .open(&mut open)
        .collapsible(false)
        .default_width(420.0)
        .show(ctx, |ui| {
            let l = ui.label(i.tr("What did you do, and what went wrong?"));
            ui.add(crate::widgets::multiline(&mut r.description).desired_rows(5))
                .labelled_by(l.id);
            ui.horizontal(|ui| {
                ui.label(i.tr("Priority"));
                for (p, label) in [
                    (ReportPriority::Low, "Low"),
                    (ReportPriority::Medium, "Medium"),
                    (ReportPriority::High, "High"),
                ] {
                    ui.radio_value(&mut r.priority, p, i.tr(label));
                }
            });
            for (on, label) in [
                (&mut r.include_model, "The complete model"),
                (&mut r.include_resources, "Files of the global resource path"),
                (&mut r.include_plugins, "Plug-ins"),
                (&mut r.include_queries, "Recorded database queries"),
            ] {
                ui.checkbox(on, i.tr(label));
            }
            ui.horizontal(|ui| {
                ui.label(i.tr("Folder"));
                ui.label(r.folder.display().to_string());
                choose = ui.button("…").on_hover_text(i.tr("Choose folder")).clicked();
            });
            ui.weak(i.tr(
                "All but the model is plain text. Look through the archive and take out what you do not want to send.",
            ));
            ui.horizontal(|ui| {
                if ui.button(i.tr("Save")).clicked() {
                    r.send_via_email = false;
                    write = true;
                }
                let send = egui::Button::new(i.tr("Save and write a mail"));
                if ui
                    .add_enabled(can_send, send)
                    .on_disabled_hover_text(i.tr(
                        "Set the support address in the settings (Mail) or the model",
                    ))
                    .clicked()
                {
                    r.send_via_email = true;
                    write = true;
                }
            });
        });
    if choose && let Some(d) = state.picker.pick_folder(&r.folder) {
        r.folder = d;
    }
    if write {
        match state.export_problem_report(&r) {
            Ok(p) => {
                state.status = p.display().to_string();
                open = false;
            }
            Err(e) => state.report_error(e),
        }
    }
    state.problem_report = open.then_some(r);
}

impl AppState {
    /// Takes in how earlier runs ended (ADR-0310), before the first frame: a crash is shown,
    /// a run that ended without a report goes to the system messages.
    pub fn note_unfinished_runs(&mut self, u: crate::crash::Unfinished) {
        use seized_store::system_log::{Severity, modules};
        if u.without_report > 0 {
            self.log_message(
                modules::APPLICATION,
                3,
                Severity::Warning,
                "An earlier run ended without closing: it was stopped, the computer lost power, or a driver failed",
                None,
            );
        }
        for r in &u.reports {
            let text = format!("An earlier run crashed: {}", r.display());
            self.log_message(modules::APPLICATION, 4, Severity::Fatal, &text, None);
        }
        self.crash_notice = u.reports.into_iter().next_back().map(|report| CrashNotice {
            report,
            last: crate::session::last(self),
        });
    }

    /// Packs the crash reports for support, with a mail draft when an address is set.
    fn pack_crash_report(&mut self) -> Result<PathBuf, String> {
        self.export_problem_report(&ProblemReport {
            description: "The program ended unexpectedly; see the crash reports.".into(),
            priority: ReportPriority::High,
            include_model: false,
            send_via_email: self.support_address().is_some(),
            ..ProblemReport::new(crate::crash::folder(&self.config.root))
        })
    }

    /// Sends `mail` (ECU-080): checked first (a missing attachment sends nothing), then
    /// handed to the relay command of the settings as a MIME message on its input. A user
    /// name and password go to the relay in `SEIZED_MAIL_USER` and `SEIZED_MAIL_PASSWORD`.
    pub fn send_mail(
        &mut self,
        mail: &Mail,
        user: Option<&str>,
        password: Option<&str>,
    ) -> Result<(), String> {
        use std::io::Write;
        mail.check()?;
        let relay = self
            .settings
            .text("user.mail.relay_command")
            .trim()
            .to_string();
        let mut words = relay.split_whitespace();
        let program = words
            .next()
            .ok_or("Set the mail relay command in the settings (Mail)")?;
        let date = seized_core::mail::rfc2822_now();
        let text = mail.mime(&date, &format!("seized-{}", std::process::id()))?;
        let mut cmd = std::process::Command::new(program);
        cmd.args(words).stdin(std::process::Stdio::piped());
        if let Some(u) = user.filter(|u| !u.is_empty()) {
            cmd.env("SEIZED_MAIL_USER", u);
        }
        if let Some(p) = password.filter(|p| !p.is_empty()) {
            cmd.env("SEIZED_MAIL_PASSWORD", p);
        }
        let mut child = cmd.spawn().map_err(|e| format!("{program}: {e}"))?;
        if let Some(mut input) = child.stdin.take() {
            input
                .write_all(text.as_bytes())
                .map_err(|e| format!("{program}: {e}"))?;
        }
        let status = child.wait().map_err(|e| format!("{program}: {e}"))?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("The mail relay ended with {status}"))
        }
    }

    /// Where support requests go (ECA-050): the model's address, else the settings'.
    pub fn support_address(&self) -> Option<String> {
        let model = self
            .config_doc()
            .and_then(seized_core::config_model::root)
            .map(|r| r.text(sp::SUPPORT_ADDRESS_KEY).to_string())
            .unwrap_or_default();
        sp::support_address(&model, &self.settings.text("user.support.address"))
    }

    /// Writes a problem report archive (ECU-070, ECC-036): the details file with the
    /// priority and description, the crash reports, and as asked the model file, the global
    /// resources, the drop-in folder's plug-ins and the recorded queries; with `send_via_email`, a mail draft to
    /// the support address is opened (the archive to be attached by hand). The archive.
    pub fn export_problem_report(&mut self, r: &ProblemReport) -> Result<PathBuf, String> {
        // Known before anything is written: a draft needs somewhere to go.
        let to = if r.send_via_email {
            Some(
                self.support_address()
                    .ok_or("Set the support address in the settings (Mail) or the model")?,
            )
        } else {
            None
        };
        let at = sp::now();
        let mut files: Vec<(String, Vec<u8>)> = Vec::new();
        let read = |p: &Path| std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()));
        let model = self
            .config_workbench
            .as_ref()
            .and_then(|w| w.model.as_ref())
            .and_then(|m| m.path.clone());
        if r.include_model
            && let Some(p) = &model
        {
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned());
            files.push((format!("model/{}", name.unwrap_or_default()), read(p)?));
        }
        let mut folder = |label: &str, dir: PathBuf| -> Result<(), String> {
            if dir.is_dir() {
                for (rel, p) in files_below(&dir)? {
                    files.push((format!("{label}/{rel}"), read(&p)?));
                }
            }
            Ok(())
        };
        let resources = self
            .settings
            .text(crate::config_script_ui::RESOURCE_PATH_SETTING);
        if r.include_resources && !resources.trim().is_empty() {
            folder("resources", PathBuf::from(resources.trim()))?;
        }
        if r.include_plugins {
            folder("dropins", self.dropins_dir())?;
        }
        // ECA-025: what the data sources were asked, when that is logged.
        let queries = self.config_query_log();
        if r.include_queries && queries.is_file() {
            files.push(("queries.log".into(), read(&queries)?));
        }
        for p in crate::crash::reports(&self.config.root) {
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned());
            files.push((format!("crashes/{}", name.unwrap_or_default()), read(&p)?));
        }
        let contents: Vec<String> = files.iter().map(|(n, _)| n.clone()).collect();
        let details = sp::report_details(
            r.priority,
            &r.description,
            env!("CARGO_PKG_VERSION"),
            at,
            &contents,
        );
        files.insert(0, ("details.txt".into(), details.into_bytes()));
        std::fs::create_dir_all(&r.folder).map_err(|e| format!("{}: {e}", r.folder.display()))?;
        let target = r.folder.join(sp::report_name(r.priority, at));
        let refs: Vec<(&str, Vec<u8>)> =
            files.iter().map(|(n, b)| (n.as_str(), b.clone())).collect();
        std::fs::write(&target, seized_io::list_file::zip(&refs))
            .map_err(|e| format!("{}: {e}", target.display()))?;
        if let Some(to) = to {
            let name = target
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            self.launch = Some(seized_core::config_form::mailto_url(
                &to,
                "",
                "",
                &format!("Problem report {name}"),
                &format!(
                    "{}\n\nPlease attach {}",
                    r.description.trim(),
                    target.display()
                ),
            ));
        }
        Ok(target)
    }
}

const SEND_MAIL: &[Param] = &[
    Param::required("From", "The sender's address"),
    Param::optional("To", "Recipients, comma-separated", ""),
    Param::optional("Cc", "Copy recipients, comma-separated", ""),
    Param::optional("Bcc", "Blind copy recipients, comma-separated", ""),
    Param::optional("Subject", "The subject", ""),
    Param::optional("HtmlContent", "The HTML content", ""),
    Param::optional("Username", "A user name for the relay", ""),
    Param::optional(
        "Password",
        "A password for the relay; prefer the relay's own authentication",
        "",
    ),
    Param::optional(
        "Attachments",
        "Absolute file paths, comma-separated; a missing file sends nothing",
        "",
    ),
];

const PROBLEM_REPORT: &[Param] = &[
    Param::optional("Description", "How to reproduce the problem", ""),
    Param::optional("Priority", "low, medium or high", "low"),
    Param::optional(
        "IncludeModel",
        "true: the model file goes into the archive",
        "true",
    ),
    Param::optional(
        "IncludeResources",
        "true: the files of the global resource path go into it",
        "true",
    ),
    Param::optional("IncludePlugins", "true: the plug-ins go into it", "true"),
    Param::optional(
        "IncludeQueries",
        "true: the recorded database queries go into it",
        "true",
    ),
    Param::optional(
        "SendViaEmail",
        "true: a mail draft to support is opened",
        "false",
    ),
    Param::optional(
        "Folder",
        "Where the archive is written; none: the model's folder",
        "",
    ),
];

fn flag(c: &ActionContext, k: &str, default: bool) -> bool {
    match c.get(k).map(|v| v.trim().to_lowercase()) {
        Some(v) if v == "true" => true,
        Some(v) if v == "false" => false,
        _ => default,
    }
}

pub(crate) fn register(r: &mut ActionRegistry<AppState>) {
    let off_ribbon = seized_core::action::Channels::new(true, true, false);
    r.register(
        ActionDef::new(
            "config.send_mail",
            "Send mail",
            "Send an HTML mail with attachments through the mail relay (ECU-080)",
        )
        .params(SEND_MAIL)
        // ADR-0197: a mail leaves the computer.
        .effect(seized_core::action::Effect::External)
        .channels(off_ribbon),
        |s: &mut AppState, c| {
            let text = |k: &str| c.get(k).unwrap_or_default().to_string();
            let mail = Mail {
                reply_to: String::new(),
                from: text("From"),
                to: recipients(&text("To")),
                cc: recipients(&text("Cc")),
                bcc: recipients(&text("Bcc")),
                subject: text("Subject"),
                html: text("HtmlContent"),
                attachments: list(&text("Attachments"))
                    .into_iter()
                    .map(PathBuf::from)
                    .collect(),
                files: Vec::new(),
            };
            s.send_mail(&mail, c.get("Username"), c.get("Password"))
                .map_err(failed)
        },
    );
    r.register(
        ActionDef::new(
            "config.export_problem_report",
            "Export problem report",
            "Pack the model and a problem description for support (ECU-070)",
        )
        .params(PROBLEM_REPORT)
        .channels(off_ribbon),
        |s: &mut AppState, c| {
            let folder = c.get("Folder").map(str::trim).unwrap_or_default();
            let folder = if folder.is_empty() {
                s.config_base_dir()
            } else {
                PathBuf::from(folder)
            };
            let report = ProblemReport {
                description: c.get("Description").unwrap_or_default().to_string(),
                priority: ReportPriority::of(c.get("Priority").unwrap_or_default())
                    .map_err(failed)?,
                include_model: flag(c, "IncludeModel", true),
                include_resources: flag(c, "IncludeResources", true),
                include_plugins: flag(c, "IncludePlugins", true),
                include_queries: flag(c, "IncludeQueries", true),
                send_via_email: flag(c, "SendViaEmail", false),
                folder,
            };
            s.export_problem_report(&report).map(drop).map_err(failed)
        },
    );
    r.register(
        ActionDef::new(
            "InformationPortal",
            "Information portal",
            "Open the online information site in the browser (ECC-037)",
        )
        .effect(seized_core::action::Effect::External),
        |s: &mut AppState, _| {
            let url = s
                .settings
                .text("user.help.information_portal")
                .trim()
                .to_string();
            if url.is_empty() {
                return Err(failed(
                    "Set the information portal's address in the settings",
                ));
            }
            s.launch = Some(url);
            Ok(())
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::action::Channel;
    use seized_core::value::Value;

    #[cfg(unix)]
    #[test]
    fn mails_go_to_the_relay_unless_an_attachment_is_missing() {
        // ECU-080 AC: a missing attachment is an error and nothing is sent.
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let out = tmp.path().join("sent.eml");
        let relay = tmp.path().join("relay.sh");
        std::fs::write(
            &relay,
            format!(
                "#!/bin/sh\necho \"$SEIZED_MAIL_USER\" > {0}.user\ncat > {0}\n",
                out.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&relay, std::fs::Permissions::from_mode(0o755)).unwrap();
        s.settings
            .set(
                "user.mail.relay_command",
                Value::Text(relay.display().to_string()),
            )
            .unwrap();
        let file = tmp.path().join("list.csv");
        std::fs::write(&file, "a;b").unwrap();
        let send = |s: &mut AppState, attachments: &str| {
            let mut c = ActionContext::from([
                ("From", "jobs@acme.example"),
                ("To", "a@acme.example"),
                ("Subject", "Parts"),
                ("HtmlContent", "<p>attached</p>"),
                ("Username", "mailer"),
                ("Attachments", attachments),
            ]);
            s.run_action(Some(Channel::Script), "config.send_mail", &mut c)
        };
        let missing = format!(
            "{}, {}",
            file.display(),
            tmp.path().join("nope.pdf").display()
        );
        let e = send(&mut s, &missing).unwrap_err();
        assert!(e.to_string().contains("does not exist"), "{e}");
        assert!(!out.exists(), "nothing was sent");
        send(&mut s, &file.display().to_string()).unwrap();
        let mail = std::fs::read_to_string(&out).unwrap();
        assert!(mail.contains("To: a@acme.example\r\n"), "{mail}");
        assert!(mail.contains("filename=\"list.csv\""), "{mail}");
        assert_eq!(
            std::fs::read_to_string(format!("{}.user", out.display()))
                .unwrap()
                .trim(),
            "mailer"
        );
    }

    #[test]
    fn a_problem_report_names_its_priority_and_drafts_a_mail() {
        // ECC-036 AC: priority High gives a zip named with "high" and a details file stating
        // it. ECU-070 AC: sendViaEmail opens a draft with the report. ECA-050 AC: a set
        // support address redirects the request.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let reports = tmp.path().join("reports");
        let mut c = ActionContext::from([
            ("Description", "The station's pop-up fails"),
            ("Priority", "High"),
            ("IncludeModel", "false"),
            ("SendViaEmail", "true"),
            ("Folder", reports.to_str().unwrap()),
        ]);
        let e = s
            .run_action(
                Some(Channel::Script),
                "config.export_problem_report",
                &mut c,
            )
            .unwrap_err();
        assert!(e.to_string().contains("support address"), "{e}");
        assert!(!reports.exists(), "nothing written");
        s.settings
            .set(
                "user.support.address",
                Value::Text("help@acme.example".into()),
            )
            .unwrap();
        s.launch = None;
        s.run_action(
            Some(Channel::Script),
            "config.export_problem_report",
            &mut c,
        )
        .unwrap();
        let zips: Vec<PathBuf> = std::fs::read_dir(&reports)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        let zip = zips.last().unwrap();
        let name = zip.file_name().unwrap().to_string_lossy().to_string();
        assert!(
            name.starts_with("Report_high_") && name.ends_with(".zip"),
            "{name}"
        );
        let entries = seized_io::list_file::unzip(&std::fs::read(zip).unwrap()).unwrap();
        let details = String::from_utf8(entries[0].1.clone()).unwrap();
        assert_eq!(entries[0].0, "details.txt");
        assert!(details.starts_with("Priority: high\n"), "{details}");
        assert!(details.contains("The station's pop-up fails"));
        let draft = s.launch.clone().unwrap();
        assert!(draft.starts_with("mailto:help@acme.example?"), "{draft}");
        assert!(draft.contains("Report_high_"), "{draft}");
    }

    #[test]
    fn the_window_writes_a_report_with_what_is_ticked() {
        // ECC-036: without a script; each attachment is optional.
        use egui_kittest::kittest::Queryable;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let plugins = s.dropins_dir();
        std::fs::create_dir_all(&plugins).unwrap();
        std::fs::write(plugins.join("a.txt"), "a").unwrap();
        let folder = tmp.path().join("reports");
        s.problem_report = Some(ProblemReport::new(folder.clone()));
        let i = s.i18n.clone();
        let mut h = egui_kittest::Harness::builder()
            .with_size(egui::vec2(700.0, 600.0))
            .build_ui_state(
                |ui, s: &mut crate::actions::tests::Checked| report_window(s, ui.ctx()),
                s,
            );
        h.run();
        for click in ["High", "Plug-ins", "Save"] {
            h.get_by_label(i.tr(click)).click();
            h.run();
        }
        assert!(h.state().problem_report.is_none(), "closed");
        let zip = std::fs::read_dir(&folder).unwrap().next().unwrap().unwrap();
        assert!(
            zip.file_name()
                .to_string_lossy()
                .starts_with("Report_high_")
        );
        let entries = seized_io::list_file::unzip(&std::fs::read(zip.path()).unwrap()).unwrap();
        assert!(!entries.iter().any(|(n, _)| n.starts_with("dropins/")));
    }

    #[test]
    fn a_start_after_a_crash_offers_the_project_and_packs_the_report() {
        let tmp = tempfile::tempdir().unwrap();
        let mut a = test_state(tmp.path());
        a.create_project(tmp.path(), "P").unwrap();
        crate::session::flush(&mut a);
        drop(a);
        let mut s = test_state(tmp.path());
        let config = s.config.root.clone();
        let crashes = crate::crash::folder(&config);
        std::fs::create_dir_all(&crashes).unwrap();
        for f in ["2026-01-01_08-00-00_7.run", "2026-01-01_08-00-00_7.txt"] {
            std::fs::write(crashes.join(f), "forced crash").unwrap();
        }

        s.note_unfinished_runs(crate::crash::take_unfinished(&config));
        // Frames record that nothing is open now; the notice still knows what was.
        crate::session::flush(&mut s);
        let notice = s.crash_notice.clone().expect("told of the crash");
        assert!(!s.has_project(), "not reopened by itself");
        crate::session::reopen(&mut s, notice.last.unwrap());
        assert!(s.has_project(), "{}", s.status);

        let zip = s.pack_crash_report().unwrap();
        assert_eq!(s.launch, None, "no support address, no mail draft");
        let entries = seized_io::list_file::unzip(&std::fs::read(zip).unwrap()).unwrap();
        assert!(
            entries
                .iter()
                .any(|(n, b)| n == "crashes/2026-01-01_08-00-00_7.txt" && b == b"forced crash")
        );
        assert!(s.errors.is_empty(), "{:?}", s.errors);
    }

    #[test]
    fn the_information_portal_opens_the_configured_address() {
        // ECC-037 AC.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.settings
            .set(
                "user.help.information_portal",
                Value::Text("https://docs.acme.example".into()),
            )
            .unwrap();
        s.run_action(
            Some(Channel::CommandLine),
            "InformationPortal",
            &mut ActionContext::new(),
        )
        .unwrap();
        assert_eq!(s.launch.as_deref(), Some("https://docs.acme.example"));
    }
}
