//! The system message log viewer (T5.32, ADR-0084; spec RPT-014): a node per session with
//! its messages nested under their parents, the selected message's full text, all sessions
//! or only the current one, another log file opened to read, and the CSV export.

use std::path::PathBuf;

use eframe::egui;
use seized_store::system_log::{LogEntry, LogFile, LogSession, Severity};

use crate::i18n::I18n;
use crate::state::AppState;

/// The viewer's state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LogView {
    /// Every stored session, not only the current one.
    pub all_sessions: bool,
    pub selected: Option<i64>,
    /// Another log file shown instead of this workstation's.
    pub other: Option<PathBuf>,
    pub error: Option<String>,
}

impl AppState {
    /// The sessions and messages the viewer shows (RPT-014): of the log opened, else of
    /// this workstation's; only the current session unless all are asked for.
    pub fn log_contents(&mut self) -> Result<(Vec<LogSession>, Vec<LogEntry>), String> {
        if let Some(path) = self.log_view.other.clone() {
            let log = LogFile::open(&path)?;
            return Ok((log.sessions()?, log.entries(None)?));
        }
        // Opening the log on first look, as the first message would.
        if self.system_log.is_none() {
            self.log_message(
                seized_store::system_log::modules::APPLICATION,
                0,
                Severity::Note,
                "System message log opened",
                None,
            );
        }
        let log = self
            .system_log
            .as_ref()
            .ok_or("The system message log cannot be opened")?;
        let current = log.session();
        let sessions: Vec<LogSession> = log
            .sessions()?
            .into_iter()
            .filter(|s| self.log_view.all_sessions || s.id == current)
            .collect();
        let entries = log.entries((!self.log_view.all_sessions).then_some(current))?;
        Ok((sessions, entries))
    }
}

fn icon(s: Severity) -> &'static str {
    match s {
        Severity::Note => "ℹ",
        Severity::Warning => "⚠",
        Severity::Error | Severity::Fatal => "⛔",
    }
}

/// The log section of the System messages window.
pub fn show(state: &mut AppState, ui: &mut egui::Ui, i: &I18n) {
    let mut v = std::mem::take(&mut state.log_view);
    ui.horizontal_wrapped(|ui| {
        ui.checkbox(&mut v.all_sessions, i.tr("Display all sessions"));
        if ui.button(i.tr("Open log…")).clicked()
            && let Some(p) = state
                .picker
                .open_file(&state.config.root, crate::picker::FileKind::SystemLog)
        {
            v.other = Some(p);
            v.selected = None;
        }
        if v.other.is_some() && ui.button(i.tr("This workstation's log")).clicked() {
            v.other = None;
            v.selected = None;
        }
    });
    state.log_view = v;
    let contents = state.log_contents();
    let mut v = std::mem::take(&mut state.log_view);
    match contents {
        Err(e) => {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
        Ok((sessions, entries)) => {
            if ui.button(i.tr("Export CSV…")).clicked()
                && let Some(f) = state.picker.save_file(
                    &state.projects_dir,
                    "system_log.csv",
                    crate::picker::FileKind::Csv,
                )
            {
                let csv = seized_store::system_log::to_csv(&sessions, &entries);
                v.error = std::fs::write(&f, csv)
                    .err()
                    .map(|e| format!("{}: {e}", f.display()));
            }
            let fmt = state.display_format();
            egui::ScrollArea::vertical()
                .id_salt("system_log")
                .max_height(260.0)
                .show(ui, |ui| {
                    for s in sessions.iter().rev() {
                        let title = format!(
                            "{} {} · {} {} · {} · {}",
                            i.tr("Session"),
                            s.id,
                            i.tr("process"),
                            s.process,
                            s.editor,
                            s.workstation
                        );
                        let own: Vec<&LogEntry> =
                            entries.iter().filter(|e| e.session == s.id).collect();
                        egui::CollapsingHeader::new(title)
                            .id_salt(("log_session", s.id))
                            .default_open(true)
                            .show(ui, |ui| tree(ui, &own, None, &mut v, &fmt));
                    }
                });
            if let Some(e) = v
                .selected
                .and_then(|id| entries.iter().find(|e| e.id == id))
            {
                ui.separator();
                let mut text = format!(
                    "{:06} {} {}\n{}",
                    e.number,
                    i.tr(e.severity.label()),
                    seized_core::value::Value::DateTime(e.time).display(&fmt),
                    e.text
                );
                ui.add(
                    crate::widgets::multiline(&mut text)
                        .interactive(false)
                        .desired_rows(3),
                );
            }
        }
    }
    if let Some(e) = &v.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    state.log_view = v;
}

/// The messages of `entries` under `parent`, each with its children.
fn tree(
    ui: &mut egui::Ui,
    entries: &[&LogEntry],
    parent: Option<i64>,
    v: &mut LogView,
    fmt: &seized_core::value::DisplayFormat,
) {
    for e in entries.iter().filter(|e| e.parent == parent) {
        let label = format!(
            "{} {:06} {}",
            icon(e.severity),
            e.number,
            e.text.lines().next().unwrap_or("")
        );
        let has_children = entries.iter().any(|c| c.parent == Some(e.id));
        if has_children {
            let r = egui::CollapsingHeader::new(label)
                .id_salt(("log_entry", e.id))
                .show(ui, |ui| tree(ui, entries, Some(e.id), v, fmt));
            if r.header_response.clicked() {
                v.selected = Some(e.id);
            }
        } else if ui
            .selectable_label(v.selected == Some(e.id), label)
            .on_hover_text(seized_core::value::Value::DateTime(e.time).display(fmt))
            .clicked()
        {
            v.selected = Some(e.id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    #[test]
    fn reported_errors_are_logged_by_session() {
        // RPT-014 acceptance: an error is logged with its number and severity in this
        // session; the export holds it.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.report_error("Disk full");
        let (sessions, entries) = s.log_contents().unwrap();
        assert_eq!(sessions.len(), 1);
        let e = entries.iter().find(|e| e.text == "Disk full").unwrap();
        assert_eq!(e.number, 1001);
        assert_eq!(e.severity, Severity::Error);
        let csv = seized_store::system_log::to_csv(&sessions, &entries);
        assert!(csv.contains("Disk full"));
        // Another log file opened to read.
        let path = s.system_log.as_ref().unwrap().path().to_path_buf();
        s.log_view.other = Some(path);
        assert!(!s.log_contents().unwrap().1.is_empty());
        // The error was reported on purpose.
        s.errors.clear();
    }
}
