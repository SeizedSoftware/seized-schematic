//! Multi-user editing in the app (ADR-0095; spec PRJ-054…056, PAGE-015, UI-045): joining
//! a project opened in default mode, refreshing other users' changes, page and project
//! locks, and the conflict window with its e-mail.

use std::collections::BTreeSet;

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

/// The conflict window (PRJ-054, PRJ-056): who holds the data, and the rows chosen to write
/// to.
#[derive(Debug, Clone, PartialEq)]
pub struct ConflictWindow {
    pub conflict: Conflict,
    pub selected: BTreeSet<usize>,
}

impl ConflictWindow {
    /// The only holder is chosen at once; of several the user picks.
    pub fn new(conflict: Conflict) -> Self {
        let selected = (conflict.holders.len() == 1).then_some(0);
        ConflictWindow {
            conflict,
            selected: selected.into_iter().collect(),
        }
    }

    fn chosen(&self) -> Vec<Holder> {
        self.selected
            .iter()
            .filter_map(|k| self.conflict.holders.get(*k).cloned())
            .collect()
    }
}

/// The objects an open properties dialog edits (EDT-041, PRJ-055): locked for this user, or
/// held by another and shown for viewing only (PRJ-054).
#[derive(Debug, Clone, PartialEq)]
pub struct DialogLock {
    pub ids: Vec<ObjectId>,
    /// Who holds them, as the dialog names them; none while they are this user's.
    pub held_by: Option<String>,
}

/// Where the dialog being drawn finds who holds its data, and where its Refresh button
/// leaves that it was pressed: the dialogs' drawing functions are many and share the
/// context, not the state.
fn held_by_id() -> egui::Id {
    egui::Id::unique("dialog_held_by")
}

fn refresh_id() -> egui::Id {
    egui::Id::unique("dialog_refresh")
}

/// Says who holds the data of the dialog drawn next (PRJ-054); none: nobody else.
pub(crate) fn set_held_by(ctx: &egui::Context, who: Option<String>) {
    ctx.data_mut(|d| d.insert_temp(held_by_id(), who));
}

/// Whether Refresh was pressed in the dialog drawn since the last call.
pub(crate) fn refresh_pressed(ctx: &egui::Context) -> bool {
    ctx.data_mut(|d| d.remove_temp::<bool>(refresh_id()).unwrap_or(false))
}

fn held_by(ctx: &egui::Context) -> Option<String> {
    ctx.data(|d| d.get_temp::<Option<String>>(held_by_id()))
        .flatten()
}

/// Whether the dialog being drawn shows data another user holds.
pub fn view_only(ctx: &egui::Context) -> bool {
    held_by(ctx).is_some()
}

/// The fields of a properties dialog, below its tabs. While another user holds the data
/// (PRJ-054) they are greyed below a line that says who does, with a button to look
/// whether it is free again; they then scroll as a whole, since a greyed area does not
/// scroll itself (see [`scrolls`]).
pub fn fields<R>(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let Some(who) = held_by(ui.ctx()) else {
        return add(ui);
    };
    ui.horizontal(|ui| {
        ui.colored_label(
            ui.visuals().warn_fg_color,
            format!("{} {who}", i.tr("Open for viewing only: held by")),
        );
        if ui.button(i.tr("Refresh")).clicked() {
            ui.data_mut(|d| d.insert_temp(refresh_id(), true));
        }
    });
    egui::ScrollArea::vertical()
        .id_salt("view_only_fields")
        .max_height(480.0)
        .show(ui, |ui| {
            ui.disable();
            add(ui)
        })
        .inner
}

/// Whether a scroll area inside [`fields`] scrolls itself; otherwise it shows everything.
pub fn scrolls(ui: &egui::Ui) -> bool {
    !view_only(ui.ctx())
}

/// The holders by name and sign-in name.
fn names(holders: &[Holder]) -> String {
    holders
        .iter()
        .map(|h| format!("{} ({})", h.name, h.sign_in))
        .collect::<Vec<_>>()
        .join(", ")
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
                self.conflict = Some(ConflictWindow::new(c));
                Err(text)
            }
        }
    }

    /// Locks what the properties dialog about `ids` edits, with the pages they are on
    /// (EDT-041, PRJ-055): all of them or, when another user holds one, none; the conflict
    /// window then says by whom and the dialog shows them for viewing (PRJ-054). Asks once
    /// for each dialog; no `ids`: no such dialog is open.
    pub(crate) fn lock_dialog(&mut self, ids: Vec<ObjectId>) {
        if ids.is_empty() {
            self.dialog_lock = None;
            return;
        }
        if self.dialog_lock.as_ref().is_some_and(|l| l.ids == ids) {
            return;
        }
        let with_pages = self
            .session()
            .map(|s| seized_store::multi_user::with_pages(&s.doc, &ids))
            .unwrap_or_default();
        let held_by = self.lock_objects(&with_pages).err().map(|e| {
            self.conflict
                .as_ref()
                .map_or(e, |w| names(&w.conflict.holders))
        });
        self.dialog_lock = Some(DialogLock { ids, held_by });
    }

    /// Locks what the open properties dialog edits as it opens (PRJ-054, PRJ-055). After
    /// Refresh, a dialog whose data is free again is opened anew with it.
    pub(crate) fn lock_dialog_shown(&mut self) {
        let ids = match (&self.dialog, &self.net_point) {
            (Some(d), _) => d.edited(),
            (None, Some(d)) => vec![d.id],
            (None, None) => Vec::new(),
        };
        self.lock_dialog(ids);
        if !std::mem::take(&mut self.dialog_refresh) || !self.retry_dialog_lock() {
            return;
        }
        if let Some(d) = self.dialog.take() {
            self.dialog = Some(self.reopened(d));
        } else if let Some(d) = self.net_point.take() {
            self.open_net_point(d.id);
        }
    }

    /// Who holds the data of the open properties dialog, when another user does.
    pub(crate) fn dialog_held_by(&self) -> Option<String> {
        self.dialog_lock.as_ref()?.held_by.clone()
    }

    /// Asks again for the data of a properties dialog open for viewing (PRJ-054): free
    /// again, the other user's changes are taken over, the data is locked, and the dialog
    /// is to be opened anew with them. Whether it is.
    pub(crate) fn retry_dialog_lock(&mut self) -> bool {
        let Some(l) = self.dialog_lock.take() else {
            return false;
        };
        self.refresh_shared();
        self.lock_dialog(l.ids);
        let free = self.dialog_held_by().is_none();
        if free {
            self.conflict = None;
        }
        free
    }

    /// Whether another user holds one of `ids` or a page they are on, as of the last
    /// refresh (PRJ-054: shown greyed in the property tables).
    pub fn held_by_others(&self, ids: &[ObjectId]) -> bool {
        !self.held.is_empty()
            && self.session().is_some_and(|s| {
                seized_store::multi_user::with_pages(&s.doc, ids)
                    .iter()
                    .any(|id| self.held.contains(id))
            })
    }

    /// Takes the project-wide lock (PRJ-054: project properties and settings, compressing,
    /// backup, master data synchronisation; UI-045).
    pub fn lock_project(&mut self) -> Result<(), String> {
        self.lock_objects(&[PROJECT_LOCK])
    }

    /// Takes the lock of structure identifier management (PRJ-054), or says who manages the
    /// identifiers already.
    pub fn identifier_manager(&mut self) -> Result<Option<String>, String> {
        let Some(db) = self.shared_db() else {
            return Ok(None);
        };
        match db.lock(&[IDENTIFIER_LOCK]) {
            Ok(()) => Ok(None),
            Err(SinkError::Conflict(c)) => Ok(Some(names(&c.holders))),
            Err(SinkError::Storage(e)) => Err(e),
        }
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
            let text = format!(
                "The {what} is being edited by {}: it is open for viewing only",
                names(&c.holders)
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
        // PRJ-054: a layout space is one user's while it is open.
        keep.extend(self.view3d.layout_space);
        keep.extend(self.views3d.values().filter_map(|v| v.layout_space));
        if let Some(l) = &self.dialog_lock
            && let Some(s) = self.session()
        {
            keep.extend(seized_store::multi_user::with_pages(&s.doc, &l.ids));
        }
        if self.dialog.is_some() || self.settings_ui.open {
            keep.push(PROJECT_LOCK);
        }
        if let Some(ed) = &self.identifier_editor {
            keep.push(IDENTIFIER_LOCK);
            keep.extend(ed.rows.iter().filter_map(|r| r.draft.id));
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
        let held = self.shared_db().map(|db| db.locked_by_others());
        self.held = match held {
            Some(Ok(ids)) => ids.into_iter().collect(),
            Some(Err(e)) => {
                failures.push(e.to_string());
                Default::default()
            }
            None => Default::default(),
        };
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
            self.conflict = Some(ConflictWindow::new(c));
        }
    }
}

/// The conflict window (PRJ-054, PRJ-056).
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut w) = state.conflict.clone() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let mut close = false;
    let mut refresh = false;
    egui::Window::new(i.tr("Conflict"))
        .open(&mut open)
        .collapsible(false)
        .show(ctx, |ui| {
            ui.label(i.tr(
                "Editing is not possible: other users are editing this data. It stays \
                 viewable; refresh once they are done.",
            ));
            let mut send = holders_table(ui, &i, &mut w);
            ui.separator();
            ui.horizontal(|ui| {
                send |= ui
                    .add_enabled(
                        conflict_mail(&w.chosen()).is_some(),
                        egui::Button::new(i.tr("Send e-mail message")),
                    )
                    .on_hover_text(i.tr("Write to the users selected"))
                    .on_disabled_hover_text(i.tr("Select a user, or the E-mail column for all"))
                    .clicked();
                if send {
                    state.launch = conflict_mail(&w.chosen());
                }
                if ui.button(i.tr("Refresh")).clicked() {
                    refresh = true;
                }
                if ui.button(i.tr("Close")).clicked() {
                    close = true;
                }
            });
        });
    if !open || close {
        state.conflict = None;
        return;
    }
    state.conflict = Some(w);
    if refresh {
        // With a dialog open for viewing, the dialog looks for its data itself.
        if state.dialog_held_by().is_some() {
            state.dialog_refresh = true;
        } else {
            state.refresh_shared();
        }
    }
}

/// The holders (PRJ-056): a row is chosen by a click, Ctrl adds one, and the E-mail
/// heading chooses the column: all of them. True when the table's menu asks to write.
fn holders_table(ui: &mut egui::Ui, i: &crate::i18n::I18n, w: &mut ConflictWindow) -> bool {
    let mut send = false;
    let all: BTreeSet<usize> = (0..w.conflict.holders.len()).collect();
    egui::Grid::new("conflict_holders")
        .striped(true)
        .show(ui, |ui| {
            for h in ["Sign-in name", "Name", "Phone"] {
                ui.strong(i.tr(h));
            }
            if ui
                .add(egui::Button::new(egui::RichText::new(i.tr("E-mail")).strong()).frame(false))
                .on_hover_text(i.tr("Select the column: every user listed"))
                .clicked()
            {
                w.selected = all.clone();
            }
            ui.strong(i.tr("Computer name"));
            ui.end_row();
            for (k, h) in w.conflict.holders.clone().iter().enumerate() {
                for v in [&h.sign_in, &h.name, &h.phone, &h.email, &h.computer] {
                    // Nothing to click or copy; a button without a name says nothing.
                    if v.is_empty() {
                        ui.label("");
                        continue;
                    }
                    let r = ui.selectable_label(w.selected.contains(&k), v);
                    if r.clicked() {
                        if !ui.input(|i| i.modifiers.command) {
                            w.selected.clear();
                            w.selected.insert(k);
                        } else if !w.selected.remove(&k) {
                            w.selected.insert(k);
                        }
                    }
                    if r.secondary_clicked() && !w.selected.contains(&k) {
                        w.selected = BTreeSet::from([k]);
                    }
                    r.context_menu(|ui| {
                        if ui.button(i.tr("Copy")).clicked() {
                            ui.ctx().copy_text(v.clone());
                            ui.close();
                        }
                        if ui.button(i.tr("Select all")).clicked() {
                            w.selected = all.clone();
                            ui.close();
                        }
                        if ui
                            .add_enabled(
                                conflict_mail(&w.chosen()).is_some(),
                                egui::Button::new(i.tr("Send e-mail message")),
                            )
                            .clicked()
                        {
                            send = true;
                            ui.close();
                        }
                    });
                }
                ui.end_row();
            }
        });
    send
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

    use crate::actions::tests::{Checked, other_user, test_state};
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

    /// Two users of one project on one page, which A has open.
    fn anna_and_bert(tmp: &std::path::Path) -> (Checked, AppState, ObjectId) {
        let mut a = test_state(&tmp.join("a"));
        a.settings
            .set("user.identity.name", Value::Text("Anna".into()))
            .unwrap();
        a.create_project(tmp, "P").unwrap();
        let ty = seized_core::PageType::SchematicMultiLine;
        let page = a.create_page("1", ty, "", "A1", "").unwrap();
        let path = a.project.as_ref().unwrap().path.clone();
        let mut b = other_user(&tmp.join("b"));
        b.open_project(&path, OpenMode::Default).unwrap();
        (a, b, page)
    }

    #[test]
    fn several_users_describe_different_identifiers() {
        // PRJ-054: the first user manages the identifiers, the second edits descriptions,
        // one user at an identifier at a time.
        let tmp = tempfile::tempdir().unwrap();
        let (mut a, mut b, _) = anna_and_bert(tmp.path());
        a.open_identifier_editor().unwrap();
        b.open_identifier_editor().unwrap();
        assert_eq!(a.identifier_editor.as_ref().unwrap().managed_by, None);
        let by = b.identifier_editor.as_ref().unwrap().managed_by.clone();
        assert!(by.unwrap().contains("Anna"));
        assert!(b.conflict.is_none(), "the window opens instead");
        let doc = &a.session().unwrap().doc;
        let id = doc
            .of_class(seized_core::identifier_db::CLASS)
            .next()
            .unwrap()
            .id;
        a.lock_objects(&[id]).unwrap();
        b.refresh_shared();
        assert!(b.held_by_others(&[id]));
        assert!(b.lock_objects(&[id]).is_err());
    }

    #[test]
    fn a_layout_space_is_one_users_as_a_whole() {
        // PRJ-054: changes in a layout space are one user's while it is open.
        let tmp = tempfile::tempdir().unwrap();
        let (mut a, mut b, _) = anna_and_bert(tmp.path());
        let space = a.new_layout_space().unwrap();
        a.refresh_shared();
        b.refresh_shared();
        b.open_layout_space(space).unwrap();
        assert!(b.status.contains("Anna"), "{}", b.status);
        let rename = |s: &mut AppState| {
            let mut item = seized_core::object::Object::new("layout_item");
            item.parent = Some(space);
            s.project
                .as_mut()
                .unwrap()
                .session
                .commit("x", vec![Change::Insert(item)])
        };
        assert!(matches!(rename(&mut b), Err(CommitError::Conflict(_))));
        a.view3d.close();
        a.refresh_shared();
        b.refresh_shared();
        rename(&mut b).unwrap();
    }
}
