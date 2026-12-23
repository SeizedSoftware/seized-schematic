//! Multi-user editing in the app (ADR-0095; spec PRJ-054…056, PAGE-015, UI-045): joining
//! a project opened in default mode, refreshing other users' changes, page and project
//! locks, and the conflict window with its e-mail.

use eframe::egui;
use seized_core::command::{Conflict, Holder, SinkError};
use seized_core::object::ObjectId;
use seized_store::ProjectDb;
use seized_store::multi_user::{IDENTIFIER_LOCK, PROJECT_LOCK};
use seized_store::project_file::{OpenMode, OpenProject, Presence};
use seized_store::system_log::{Severity, modules};

use crate::state::AppState;

/// How often other users' changes are taken over, in seconds.
pub const REFRESH_SECONDS: f64 = 2.0;

/// The conflict window (PRJ-054, PRJ-056): who holds the data.
#[derive(Debug, Clone, PartialEq)]
pub struct ConflictWindow {
    pub conflict: Conflict,
}

fn holder(p: &Presence) -> Holder {
    Holder {
        sign_in: p.sign_in.clone(),
        name: p.name.clone(),
        phone: p.phone.clone(),
        email: p.email.clone(),
        computer: p.computer.clone(),
    }
}

/// The mail link writing to `holders` about a conflict (PRJ-056); none without addresses.
pub fn conflict_mail(holders: &[Holder]) -> Option<String> {
    let to: Vec<&str> = holders
        .iter()
        .map(|h| h.email.trim())
        .filter(|e| !e.is_empty())
        .collect();
    (!to.is_empty()).then(|| format!("mailto:{}?subject=Multi-user%20conflict", to.join(",")))
}

/// Joins `p` with others when it is open in default mode and announced (ADR-0095);
/// returns why it could not.
pub(crate) fn join(p: &mut OpenProject, who: &Presence) -> Result<(), String> {
    if p.mode != OpenMode::Default {
        return Ok(());
    }
    let Some(lease) = p.lease_id() else {
        return Ok(());
    };
    let users = p.users_dir();
    match p.session.sink_mut::<ProjectDb>() {
        Some(db) => db
            .join(&lease, &holder(who), &users)
            .map_err(|e| e.to_string()),
        None => Ok(()),
    }
}

impl AppState {
    fn shared_db(&mut self) -> Option<&mut ProjectDb> {
        self.project
            .as_mut()?
            .session
            .sink_mut::<ProjectDb>()
            .filter(|db| db.is_joined())
    }

    /// Locks `ids` for this user (PRJ-055). A conflict opens the conflict window and comes
    /// back as its message.
    pub fn lock_objects(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let Some(db) = self.shared_db() else {
            return Ok(());
        };
        match db.lock(ids) {
            Ok(()) => Ok(()),
            Err(SinkError::Storage(e)) => Err(e),
            Err(SinkError::Conflict(c)) => {
                let text = c.to_string();
                self.conflict = Some(ConflictWindow { conflict: c });
                Err(text)
            }
        }
    }

    /// Takes the project-wide lock (PRJ-054: project properties and settings, compressing,
    /// backup, master data synchronisation; UI-045).
    pub fn lock_project(&mut self) -> Result<(), String> {
        self.lock_objects(&[PROJECT_LOCK])
    }

    /// Takes the lock of structure identifier management (PRJ-054).
    pub fn lock_identifiers(&mut self) -> Result<(), String> {
        self.lock_objects(&[IDENTIFIER_LOCK])
    }

    /// Locks page `id` as it opens (PAGE-015: one user edits a page). Held by another user
    /// it stays open for viewing, and the message names that user; editing it gives the
    /// conflict window.
    /// `what` names it in the message ("page", or "document" for a harness document).
    pub(crate) fn lock_opened_page(&mut self, id: ObjectId, what: &str) {
        let Some(db) = self.shared_db() else {
            return;
        };
        if let Err(SinkError::Conflict(c)) = db.lock(&[id]) {
            let who: Vec<String> = c
                .holders
                .iter()
                .map(|h| format!("{} ({})", h.name, h.sign_in))
                .collect();
            let text = format!(
                "The {what} is being edited by {}: it is open for viewing only",
                who.join(", ")
            );
            self.log_message(modules::PROJECT, 20, Severity::Note, &text, None);
            self.status = text;
        }
    }

    /// The locks this user keeps: the pages open in the editor, the harness 3D document
    /// open in the 3D view (HPRJ-002), and the project and identifier locks while their
    /// dialogs are open.
    fn kept_locks(&self) -> Vec<ObjectId> {
        let mut keep = crate::dock::page_tabs(&self.dock);
        keep.extend(self.open_harness_document_id());
        if self.dialog.is_some() || self.settings_ui.open {
            keep.push(PROJECT_LOCK);
        }
        if self.identifier_editor.is_some() {
            keep.push(IDENTIFIER_LOCK);
        }
        keep
    }

    /// Takes over what other users changed in the open projects and releases this user's
    /// locks no longer needed (ADR-0095). Locks are kept while a dialog is open: it may be
    /// editing what they protect. Returns how many objects changed.
    pub fn refresh_shared(&mut self) -> usize {
        let keep = self.kept_locks();
        let dialog = self.dialog.is_some();
        let mut changed = 0;
        let mut failures = Vec::new();
        let projects = self
            .project
            .iter_mut()
            .chain(self.others.iter_mut().map(|o| &mut o.project));
        for p in projects {
            let Some(db) = p
                .session
                .sink_mut::<ProjectDb>()
                .filter(|db| db.is_joined())
            else {
                continue;
            };
            if !dialog && let Err(e) = db.release_all_but(&keep) {
                failures.push(e.to_string());
            }
            match db.refresh() {
                Ok(objects) => {
                    changed += objects.len();
                    p.session.apply_external(objects);
                }
                Err(e) => failures.push(e.to_string()),
            }
        }
        for e in failures {
            let text = format!("Taking over other users' changes failed: {e}");
            self.log_message(modules::PROJECT, 21, Severity::Warning, &text, None);
        }
        changed
    }

    /// Shows the conflict an edit of the current project ran into (PRJ-054).
    pub fn take_conflict(&mut self) {
        if let Some(c) = self
            .project
            .as_mut()
            .and_then(|p| p.session.last_conflict.take())
        {
            self.conflict = Some(ConflictWindow { conflict: c });
        }
    }
}

/// The conflict window (PRJ-054, PRJ-056).
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(w) = state.conflict.clone() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let mut close = false;
    egui::Window::new(i.tr("Conflict"))
        .open(&mut open)
        .collapsible(false)
        .show(ctx, |ui| {
            ui.label(i.tr(
                "Editing is not possible: other users are editing this data. It stays \
                 viewable; refresh once they are done.",
            ));
            egui::Grid::new("conflict_holders")
                .striped(true)
                .show(ui, |ui| {
                    for h in ["Sign-in name", "Name", "Phone", "E-mail", "Computer name"] {
                        ui.strong(i.tr(h));
                    }
                    ui.end_row();
                    for h in &w.conflict.holders {
                        for v in [&h.sign_in, &h.name, &h.phone, &h.email, &h.computer] {
                            ui.label(v);
                        }
                        ui.end_row();
                    }
                });
            ui.separator();
            ui.horizontal(|ui| {
                let mail = conflict_mail(&w.conflict.holders);
                if ui
                    .add_enabled(
                        mail.is_some(),
                        egui::Button::new(i.tr("Send e-mail message")),
                    )
                    .on_hover_text(i.tr("Write to the users listed"))
                    .clicked()
                {
                    state.launch = mail;
                }
                if ui.button(i.tr("Refresh")).clicked() {
                    state.refresh_shared();
                }
                if ui.button(i.tr("Close")).clicked() {
                    close = true;
                }
            });
        });
    if !open || close {
        state.conflict = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_conflict_mail_goes_to_every_holder_with_an_address() {
        // PRJ-056 acceptance: two users, two recipients, subject "Multi-user conflict".
        let h = |e: &str| Holder {
            email: e.into(),
            ..Holder::default()
        };
        assert_eq!(
            conflict_mail(&[h("a@x.org"), h(""), h("b@x.org")]).unwrap(),
            "mailto:a@x.org,b@x.org?subject=Multi-user%20conflict"
        );
        assert!(conflict_mail(&[h(" ")]).is_none());
    }

    use crate::actions::tests::{other_user, test_state};
    use seized_core::command::{Change, CommitError};
    use seized_core::value::Value;

    fn rename(s: &mut AppState, page: ObjectId, name: &str) -> Result<(), CommitError> {
        s.project.as_mut().unwrap().session.commit(
            "rename",
            vec![Change::set(page, "page_name", Value::Text(name.into()))],
        )
    }

    fn name(s: &AppState, page: ObjectId) -> String {
        s.session()
            .unwrap()
            .doc
            .get(page)
            .unwrap()
            .text("page_name")
            .to_string()
    }

    #[test]
    fn two_users_share_a_project_and_conflict_on_the_same_page() {
        // T6.33 acceptance: two instances edit different pages at the same time; the same
        // page gives the second user the conflict window naming the first.
        let tmp = tempfile::tempdir().unwrap();
        let mut a = test_state(&tmp.path().join("a"));
        a.settings
            .set("user.identity.name", Value::Text("Anna".into()))
            .unwrap();
        a.create_project(tmp.path(), "P").unwrap();
        let ty = seized_core::PageType::SchematicMultiLine;
        let p1 = a.create_page("1", ty, "", "", "").unwrap();
        let p2 = a.create_page("2", ty, "", "", "").unwrap();
        let path = a.project.as_ref().unwrap().path.clone();
        // A is done setting up: no page open, and its next refresh releases its locks.
        crate::dock::prune_pages(&mut a.dock, |_| false);
        a.refresh_shared();
        let mut b = other_user(&tmp.path().join("b"));
        b.open_project(&path, OpenMode::Default).unwrap();
        assert!(b.shared_db().is_some(), "B shares the project");
        // Opening the project opened (and locked) its first page for B; B closes it.
        crate::dock::prune_pages(&mut b.dock, |_| false);
        b.refresh_shared();
        assert_eq!(name(&b, p1), "1");
        // Different pages at the same time.
        a.open_page(p1);
        b.open_page(p2);
        rename(&mut a, p1, "1a").unwrap();
        rename(&mut b, p2, "2b").unwrap();
        a.refresh_shared();
        b.refresh_shared();
        assert_eq!(name(&a, p2), "2b");
        assert_eq!(name(&b, p1), "1a");
        // PAGE-015: A has page 1 open; B opens it for viewing only, told by whom.
        b.open_page(p1);
        assert!(b.status.contains("Anna"), "{}", b.status);
        assert!(matches!(
            rename(&mut b, p1, "1b"),
            Err(CommitError::Conflict(_))
        ));
        b.take_conflict();
        let w = b.conflict.take().expect("the conflict window");
        assert_eq!(w.conflict.holders[0].name, "Anna");
        assert_eq!(name(&b, p1), "1a", "rolled back");
        // A closes page 1: after A's next refresh its lock goes, and B may edit it.
        crate::dock::prune_pages(&mut a.dock, |id| id != p1);
        a.refresh_shared();
        rename(&mut b, p1, "1b").unwrap();
        // PRJ-054: compressing needs the project to oneself.
        a.lock_project().unwrap();
        let mut values = std::collections::BTreeMap::new();
        values.insert("general.layers".to_string(), Value::Bool(true));
        assert!(
            b.run_rules(crate::compress_ui::Run::Compress, "Default", &values)
                .is_err()
        );
        assert!(b.conflict.is_some());
    }
}
