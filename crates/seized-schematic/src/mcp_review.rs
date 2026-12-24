//! Checkpoints and review (MCP-011, ADR-0203, ADR-0300): named points an agent can diff
//! against and revert to, the user's review of the agents' steps since one, step by step
//! accepted or rejected, and undo and redo limited to an agent's own steps.
//!
//! A checkpoint is a place in the undo history and a copy of the project's database beside
//! it. While the history reaches back to it the steps since are known; once the project was
//! closed, or the steps were undone or dropped, the copy says what has changed.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use seized_core::command::{Change, States, Transaction, apply_raw, inverse, restoring, touched};
use seized_core::object::{Document, ObjectId};
use serde::{Deserialize, Serialize};
use serde_json::{Value as J, json};

use crate::state::AppState;

/// The folder of the saved checkpoints in the project's data folder.
const FOLDER: &str = "checkpoints";

/// A named point in the project's life (MCP-011).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Checkpoint {
    pub name: String,
    /// The agent that set it.
    pub client: String,
    /// When, in seconds since 1970.
    pub at: i64,
    /// The step it follows (`History::top_seq` when it was set); none for one set before the
    /// project was opened: the undo history begins after it.
    #[serde(skip)]
    pub seq: Option<u64>,
    /// The project it belongs to.
    #[serde(skip)]
    pub project: PathBuf,
    /// The copy of the project's database as it was; none where it could not be written.
    #[serde(skip)]
    pub copy: Option<PathBuf>,
}

impl Checkpoint {
    /// Writes it into `folder` with a copy of `db`.
    fn save(&mut self, folder: &Path, db: &Path) -> Result<(), String> {
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        // Named by themselves, so that two programs sharing the project keep each other's.
        let file = folder.join(ObjectId::new().0.to_string());
        let copy = file.with_extension("db");
        let text = serde_json::to_string(self).map_err(|e| e.to_string())?;
        seized_store::ProjectDb::open(db, true)
            .and_then(|s| s.copy_to(&copy))
            .map_err(|e| e.to_string())?;
        std::fs::write(file.with_extension("json"), text).map_err(|e| e.to_string())?;
        self.copy = Some(copy);
        Ok(())
    }

    /// The checkpoints saved in `folder`, oldest first; a file that does not read is no
    /// checkpoint.
    fn saved(folder: &Path, project: &Path) -> Vec<Checkpoint> {
        let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
        let mut v: Vec<Checkpoint> = files
            .map(|f| f.path())
            .filter(|f| f.extension().is_some_and(|e| e == "json"))
            .filter_map(|f| {
                let c: Checkpoint = serde_json::from_slice(&std::fs::read(&f).ok()?).ok()?;
                Some(Checkpoint {
                    project: project.to_path_buf(),
                    copy: Some(f.with_extension("db")),
                    ..c
                })
            })
            .collect();
        // Several can be set in one second; their files' names are ids that grow with time.
        v.sort_by(|a, b| (a.at, &a.copy).cmp(&(b.at, &b.copy)));
        v
    }

    /// Removes its files.
    fn forget(&self) {
        if let Some(copy) = &self.copy {
            let _ = std::fs::remove_file(copy);
            let _ = std::fs::remove_file(copy.with_extension("json"));
        }
    }

    /// Whether step `t` came after it.
    fn before(&self, t: &Transaction) -> bool {
        t.seq() > self.seq.unwrap_or(0)
    }

    /// How `doc` differs from its copy.
    fn compared(&self, doc: &Document) -> Result<States, String> {
        let copy = self
            .copy
            .as_ref()
            .ok_or_else(|| format!("Checkpoint {} was not saved with the project", self.name))?;
        // A copy from before the project was upgraded is upgraded too: what the upgrade
        // changed is no agent's work.
        let then = seized_store::ProjectDb::schema_version_at(copy)
            .and_then(|v| match v < seized_store::SCHEMA_VERSION {
                true => seized_store::ProjectDb::open(copy, false),
                false => seized_store::ProjectDb::open_as_is(copy),
            })
            .and_then(|s| s.load())
            .map_err(|e| format!("Checkpoint {}: {e}", self.name))?;
        let ids: BTreeSet<ObjectId> = then.iter().chain(doc.iter()).map(|o| o.id).collect();
        let mut st = States {
            ids: Vec::new(),
            then: Vec::new(),
            now: Vec::new(),
        };
        for id in ids {
            let (t, n) = (then.get(id), doc.get(id));
            if t != n {
                st.ids.push(id);
                st.then.push(t.cloned());
                st.now.push(n.cloned());
            }
        }
        Ok(st)
    }
}

/// What the user decided about a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Accepted,
    /// Taken back by this step: once that is undone the step is there to be reviewed again.
    /// None where later steps had changed all of it, so that nothing was left to take back.
    Rejected(Option<u64>),
}

/// The user's review of the agents' steps after a checkpoint.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Review {
    /// The agent whose checkpoint it starts from.
    pub client: String,
    pub checkpoint: String,
}

/// One agent step awaiting review.
#[derive(Debug, Clone, PartialEq)]
pub struct ReviewRow {
    pub seq: u64,
    pub label: String,
    pub objects: usize,
}

/// The label prefix of agents' steps (ADR-0196).
const AGENT: &str = "Agent ";

/// The label prefix of a rejected step's reversal.
const REJECT: &str = "Reject: ";

/// The agent step `label` is of, if any.
fn agent_of(label: &str) -> Option<&str> {
    Some(label.strip_prefix(AGENT)?.split_once(':')?.0)
}

/// Whether step `label` is one of agent `client`'s.
fn own(label: &str, client: &str) -> bool {
    agent_of(label) == Some(client)
}

/// Whether `t` can be applied to `doc`: not when it changes, or builds on, an object that is
/// not there, makes one that is, or removes one from under what lies on it. Removing what is gone already is
/// no obstacle.
fn applies(doc: &Document, t: &Transaction) -> bool {
    let mut made: HashSet<ObjectId> = HashSet::new();
    let mut gone: HashSet<ObjectId> = HashSet::new();
    let mut fits = true;
    for c in &t.redo {
        let there =
            |id: &ObjectId| made.contains(id) || (doc.get(*id).is_some() && !gone.contains(id));
        fits &= match c {
            Change::Insert(o) => o.parent.as_ref().is_none_or(there) && !there(&o.id),
            Change::SetProp { id, .. } => there(id),
            Change::SetParent { id, parent } => there(id) && parent.as_ref().is_none_or(there),
            Change::Remove(_) => true,
        };
        match c {
            Change::Insert(o) => {
                gone.remove(&o.id);
                made.insert(o.id);
            }
            Change::Remove(id) => {
                made.remove(id);
                gone.insert(*id);
            }
            _ => {}
        }
    }
    fits && gone.iter().all(|id| {
        doc.children(*id).all(|o| {
            gone.contains(&o.id)
                || t.redo
                    .iter()
                    .any(|c| matches!(c, Change::SetParent { id, .. } if *id == o.id))
        })
    })
}

impl AppState {
    pub(crate) fn project_path(&self) -> Result<PathBuf, String> {
        Ok(self
            .project
            .as_ref()
            .ok_or("No project is open")?
            .path
            .clone())
    }

    /// Reads the checkpoints saved with the project just opened; the steps decided about were
    /// those of its undo history before.
    pub(crate) fn load_checkpoints(&mut self) {
        let Some((path, folder)) = self
            .project
            .as_ref()
            .and_then(|p| Some((p.path.clone(), p.db_path().parent()?.join(FOLDER))))
        else {
            return;
        };
        self.checkpoints.retain(|c| c.project != path);
        self.agent_decisions.retain(|(p, _), _| *p != path);
        self.checkpoints.extend(Checkpoint::saved(&folder, &path));
    }

    /// Sets agent `client`'s checkpoint `name` at the step the project stands at, replacing its
    /// own of that name (MCP-013: every agent has its checkpoints).
    pub fn set_checkpoint(&mut self, client: &str, name: &str) -> Result<J, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Name the checkpoint".into());
        }
        let p = self.project.as_ref().ok_or("No project is open")?;
        let seq = p.session.history.top_seq();
        let mut c = Checkpoint {
            name: name.to_string(),
            client: client.to_string(),
            at: self.env.now(),
            seq: Some(seq),
            project: p.path.clone(),
            copy: None,
        };
        let db = p.db_path();
        // A project opened read-only takes no files: the checkpoint lasts while it is open.
        let saved = match db.parent() {
            Some(data) if !p.is_read_only() => {
                c.save(&data.join(FOLDER), &db)?;
                true
            }
            _ => false,
        };
        if self.checkpoint(client, name).is_ok() {
            self.delete_checkpoint(client, name)?;
        }
        self.checkpoints.push(c);
        Ok(json!({"name": name, "step": seq, "saved": saved}))
    }

    /// Deletes agent `client`'s checkpoint `name`; the project stays as it is.
    pub fn delete_checkpoint(&mut self, client: &str, name: &str) -> Result<J, String> {
        self.checkpoint(client, name)?.forget();
        let project = self.project_path()?;
        self.checkpoints
            .retain(|c| !(c.name == name && c.client == client && c.project == project));
        Ok(json!({"deleted": name}))
    }

    /// Agent `client`'s checkpoint `name` in the open project.
    pub fn checkpoint(&self, client: &str, name: &str) -> Result<&Checkpoint, String> {
        let project = self.project_path()?;
        self.checkpoints
            .iter()
            .find(|c| c.name == name && c.client == client && c.project == project)
            .ok_or_else(|| format!("There is no checkpoint {name} of {client} in this project"))
    }

    /// The open project's checkpoints of every agent, oldest first.
    pub fn project_checkpoints(&self) -> impl DoubleEndedIterator<Item = &Checkpoint> {
        let project = self.project.as_ref().map(|p| &p.path);
        self.checkpoints
            .iter()
            .filter(move |c| Some(&c.project) == project)
    }

    /// Agent `client`'s checkpoints in the open project with the steps after each, oldest
    /// first.
    pub fn checkpoint_list(&self, client: &str) -> J {
        let list: Vec<J> = self
            .project_checkpoints()
            .filter(|c| c.client == client)
            .map(|c| {
                json!({
                    "name": c.name,
                    "client": c.client,
                    "set_at": seized_core::datetime::iso(c.at),
                    "steps_after": self.steps_after(c).map(|s| s.len()),
                    "saved": c.copy.is_some(),
                })
            })
            .collect();
        json!({"checkpoints": list})
    }

    /// Every step made since `c`, oldest first; none where the undo history does not know
    /// them all.
    fn steps_after(&self, c: &Checkpoint) -> Option<&[Transaction]> {
        self.session()?.history.steps_after(c.seq?)
    }

    /// The steps since `c` that can still be undone, oldest first.
    fn steps_left(&self, c: &Checkpoint) -> Vec<&Transaction> {
        self.session()
            .map(|s| {
                s.history
                    .undo_steps()
                    .rev()
                    .filter(|t| c.before(t))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The objects changed since checkpoint `name`, then and now.
    pub(crate) fn states_since_checkpoint(
        &self,
        client: &str,
        name: &str,
    ) -> Result<States, String> {
        let cp = self.checkpoint(client, name)?;
        let s = self.session().ok_or("No project is open")?;
        match cp.seq.and_then(|seq| s.states_since(seq)) {
            Some(st) => Ok(st),
            None => cp.compared(&s.doc),
        }
    }

    /// What changed since checkpoint `name` (MCP-011): the steps and the object-level diff.
    pub fn checkpoint_diff(&self, client: &str, name: &str) -> Result<J, String> {
        let st = self.states_since_checkpoint(client, name)?;
        let cp = self.checkpoint(client, name)?;
        let labels = |v: Vec<&Transaction>| v.iter().map(|t| t.label.clone()).collect::<Vec<_>>();
        Ok(json!({
            "checkpoint": name,
            "steps": labels(self.steps_left(cp)),
            "all_steps_known": self.steps_after(cp).is_some(),
            "diff": crate::mcp_edit::diff(&st.ids, &st.then, &st.now),
        }))
    }

    /// What reverting to checkpoint `name` would take back of work that is not an agent's, so
    /// that the user is asked first (ADR-0197); none where it is agents' steps alone.
    pub fn revert_takes_back(&self, client: &str, name: &str) -> Option<String> {
        let cp = self.checkpoint(client, name).ok()?;
        let Some(steps) = self.steps_after(cp) else {
            let n = self.states_since_checkpoint(client, name).ok()?.ids.len();
            let at = self.display_format().date_time.date_time(cp.at);
            return (n > 0).then(|| format!("every change since {at}: {n} objects"));
        };
        let n = steps
            .iter()
            // Rejections of agents' steps are the review's, not work to keep.
            .filter(|t| agent_of(&t.label).is_none() && !t.label.starts_with(REJECT))
            .count();
        (n > 0).then(|| format!("{n} of your own steps"))
    }

    /// Takes the project back to checkpoint `name` as one new step, which can be undone.
    pub fn revert_to_checkpoint(&mut self, client: &str, name: &str) -> Result<J, String> {
        let cp = self.checkpoint(client, name)?;
        let steps = self.steps_after(cp);
        let (n, back) = match steps {
            Some(steps) => (Some(steps.len()), inverse(steps.iter())),
            None => (
                None,
                restoring(&self.states_since_checkpoint(client, name)?),
            ),
        };
        let objects: BTreeSet<ObjectId> = back.iter().map(Change::target).collect();
        let p = self.project.as_mut().ok_or("No project is open")?;
        if !back.is_empty() {
            p.session
                .commit_system(&format!("Revert to checkpoint {name}"), back)
                .map_err(|e| e.to_string())?;
        }
        self.fix_selection();
        Ok(json!({"reverted_steps": n, "objects": objects.len()}))
    }

    /// The open project's newest checkpoint, if any: its agent and name.
    pub fn latest_checkpoint(&self) -> Option<(String, String)> {
        self.project_checkpoints()
            .next_back()
            .map(|c| (c.client.clone(), c.name.clone()))
    }

    /// Opens the review of the agents' steps after agent `client`'s checkpoint `name`.
    pub fn open_review(&mut self, client: &str, name: &str) -> Result<(), String> {
        self.checkpoint(client, name)?;
        self.agent_review = Some(Review {
            client: client.to_string(),
            checkpoint: name.to_string(),
        });
        Ok(())
    }

    /// What was decided about step `seq` of the open project.
    pub fn decision(&self, seq: u64) -> Option<Decision> {
        let p = self.project.as_ref()?;
        let d = *self.agent_decisions.get(&(p.path.clone(), seq))?;
        match d {
            Decision::Rejected(Some(by)) if p.session.history.step(by).is_none() => None,
            d => Some(d),
        }
    }

    /// The agents' steps under review not yet decided, oldest first.
    pub fn review_rows(&self) -> Vec<ReviewRow> {
        let Some(r) = &self.agent_review else {
            return Vec::new();
        };
        let Ok(cp) = self.checkpoint(&r.client, &r.checkpoint) else {
            return Vec::new();
        };
        self.steps_left(cp)
            .into_iter()
            .filter(|t| agent_of(&t.label).is_some() && self.decision(t.seq()).is_none())
            .map(|t| ReviewRow {
                seq: t.seq(),
                label: t.label.clone(),
                objects: t
                    .redo
                    .iter()
                    .map(Change::target)
                    .collect::<BTreeSet<_>>()
                    .len(),
            })
            .collect()
    }

    /// The agents' steps since agent `client`'s checkpoint `name` with what the user decided
    /// about each.
    pub fn review_status(&self, client: &str, name: &str) -> Result<J, String> {
        let cp = self.checkpoint(client, name)?;
        let steps: Vec<J> = self
            .steps_left(cp)
            .into_iter()
            .filter(|t| agent_of(&t.label).is_some())
            .map(|t| {
                json!({"step": t.seq(), "label": t.label, "decision": match self.decision(t.seq()) {
                    None => "pending",
                    Some(Decision::Accepted) => "accepted",
                    Some(Decision::Rejected(_)) => "rejected",
                }})
            })
            .collect();
        Ok(json!({"checkpoint": name, "steps": steps}))
    }

    /// Notes what the user decided about step `seq` and tells its agent.
    fn decide(&mut self, seq: u64, label: &str, d: Decision) {
        let Ok(path) = self.project_path() else {
            return;
        };
        self.agent_decisions.insert((path, seq), d);
        let Some(client) = agent_of(label) else {
            return;
        };
        let decision = if d == Decision::Accepted {
            "accepted"
        } else {
            "rejected"
        };
        let n = json!({"jsonrpc": "2.0", "method": "notifications/message", "params": {
            "level": "notice", "logger": "review",
            "data": {"step": seq, "label": label, "decision": decision},
        }});
        let sessions: Vec<String> = self
            .mcp
            .iter()
            .flat_map(|m| &m.sessions)
            .filter(|(_, s)| s.client == client)
            .map(|(id, _)| id.clone())
            .collect();
        for s in sessions {
            self.notify(&s, n.clone());
        }
    }

    /// Accepts step `seq`: it stays and leaves the review.
    pub fn accept_step(&mut self, seq: u64) {
        let label = self
            .session()
            .and_then(|s| s.history.step(seq))
            .map(|t| t.label.clone());
        if let Some(label) = label {
            self.decide(seq, &label, Decision::Accepted);
        }
    }

    /// Rejects the steps `seqs` as one new step: the project becomes what the steps since the
    /// oldest of them would have made of it without them, so what later steps set stays.
    /// Agents' steps that cannot be without them go along; refused when one of the user's, or
    /// one accepted, cannot. Answers the labels of the steps that went along.
    pub fn reject_steps(&mut self, seqs: &[u64]) -> Result<Vec<String>, String> {
        let s = self.session().ok_or("No project is open")?;
        let known: BTreeMap<u64, Decision> = s
            .history
            .undo_steps()
            .filter_map(|t| Some((t.seq(), self.decision(t.seq())?)))
            .collect();
        let was_rejected = |seq| matches!(known.get(&seq), Some(Decision::Rejected(_)));
        // Steps rejected before are left out together with the step that took them back, so
        // the steps gone through start at the oldest of them all.
        let from = seqs
            .iter()
            .copied()
            .chain(known.keys().copied().filter(|q| was_rejected(*q)))
            .min()
            .ok_or("There is nothing to reject")?;
        let steps: Vec<&Transaction> = s
            .history
            .undo_steps()
            .rev()
            .filter(|t| t.seq() >= from)
            .collect();
        let mut out: BTreeSet<u64> = BTreeSet::new();
        for (seq, d) in &known {
            if let Decision::Rejected(by) = d {
                out.insert(*seq);
                out.extend(by);
            }
        }
        let mut rejected: BTreeMap<u64, &str> = BTreeMap::new();
        for seq in seqs {
            let t = steps
                .iter()
                .find(|t| t.seq() == *seq)
                .ok_or("The step is no longer in the undo history")?;
            if !was_rejected(*seq) {
                rejected.insert(*seq, &t.label);
            }
        }
        // What the steps started from, and from there once with all of them and once without
        // the rejected. Comparing those two leaves other users' work since alone.
        let mut then = s.doc.clone();
        apply_raw(&mut then, inverse(steps.iter().copied()));
        let ids = touched(steps.iter().copied());
        let mut with = Document::new();
        for o in ids.iter().filter_map(|id| then.get(*id)) {
            with.insert(o.clone());
        }
        for t in &steps {
            apply_raw(&mut with, t.redo.clone());
        }
        let first = seqs.iter().find_map(|q| rejected.get(q)).copied();
        for t in &steps {
            if out.contains(&t.seq()) || rejected.contains_key(&t.seq()) {
                continue;
            }
            if applies(&then, t) {
                apply_raw(&mut then, t.redo.clone());
            } else if agent_of(&t.label).is_some() && !known.contains_key(&t.seq()) {
                rejected.insert(t.seq(), &t.label);
            } else {
                return Err(format!(
                    "{} builds on {}; undo that first",
                    t.label,
                    first.unwrap_or_default()
                ));
            }
        }
        let back = restoring(&States {
            then: ids.iter().map(|id| then.get(*id).cloned()).collect(),
            now: ids.iter().map(|id| with.get(*id).cloned()).collect(),
            ids,
        });
        let label = match (rejected.len(), first) {
            (1, Some(first)) => format!("{REJECT}{first}"),
            (n, _) => format!("{REJECT}{n} steps of agents"),
        };
        let rejected: Vec<(u64, String)> = rejected
            .into_iter()
            .map(|(seq, label)| (seq, label.to_string()))
            .collect();
        let p = self.project.as_mut().ok_or("No project is open")?;
        let mark = p.session.history.mark();
        if !back.is_empty() {
            p.session
                .commit_system(&label, back)
                .map_err(|e| e.to_string())?;
        }
        let history = &p.session.history;
        let by = (history.mark() > mark).then(|| history.top_seq());
        let mut along = Vec::new();
        for (seq, label) in rejected {
            self.decide(seq, &label, Decision::Rejected(by));
            if !seqs.contains(&seq) {
                along.push(label);
            }
        }
        self.fix_selection();
        Ok(along)
    }

    /// Undoes the last step if it is agent `client`'s own (MCP-011).
    pub fn undo_own_step(&mut self, client: &str) -> Result<J, String> {
        let p = self.project.as_mut().ok_or("No project is open")?;
        let top = p
            .session
            .history
            .undo_labels()
            .next()
            .unwrap_or("")
            .to_string();
        if !own(&top, client) {
            return Err(format!("The last step is not this agent's: {top}"));
        }
        p.session.undo().map_err(|e| e.to_string())?;
        self.fix_selection();
        Ok(json!({"undone": top}))
    }

    /// Redoes the last undone step if it is agent `client`'s own (MCP-011).
    pub fn redo_own_step(&mut self, client: &str) -> Result<J, String> {
        let p = self.project.as_mut().ok_or("No project is open")?;
        let top = p
            .session
            .history
            .redo_labels()
            .next()
            .unwrap_or("")
            .to_string();
        if !own(&top, client) {
            return Err(format!("The next step to redo is not this agent's: {top}"));
        }
        p.session.redo().map_err(|e| e.to_string())?;
        self.fix_selection();
        Ok(json!({"redone": top}))
    }
}

/// The review window (MCP-011): the agents' steps after a checkpoint, each or all accepted
/// or rejected; rejecting takes them back as a step of its own.
pub fn review_window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut review) = state.agent_review.clone() else {
        return;
    };
    let i = state.i18n.clone();
    let rows = state.review_rows();
    let choices: Vec<Review> = state
        .project_checkpoints()
        .rev()
        .map(|c| Review {
            client: c.client.clone(),
            checkpoint: c.name.clone(),
        })
        .collect();
    let named = |r: &Review| format!("{} ({})", r.checkpoint, r.client);
    let mut open = true;
    let mut accept: Vec<u64> = Vec::new();
    let mut reject: Vec<u64> = Vec::new();
    egui::Window::new(i.tr("Review agent changes"))
        .open(&mut open)
        .collapsible(false)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Since checkpoint"));
                egui::ComboBox::from_id_salt("review_checkpoint")
                    .selected_text(named(&review))
                    .show_ui(ui, |ui| {
                        for c in &choices {
                            ui.selectable_value(&mut review, c.clone(), named(c));
                        }
                    })
                    .response
                    .labelled_by(l.id);
            });
            if rows.is_empty() {
                ui.label(i.tr("No agent changes to review"));
                return;
            }
            egui::ScrollArea::vertical().max_height(400.0).show(ui, |ui| {
                egui::Grid::new("agent_review")
                    .striped(true)
                    .show(ui, |ui| {
                        for r in &rows {
                            ui.label(&r.label);
                            ui.label(format!("{} {}", r.objects, i.tr("objects")));
                            if ui.button(i.tr("Accept")).clicked() {
                                accept.push(r.seq);
                            }
                            if ui
                                .button(i.tr("Reject"))
                                .on_hover_text(i.tr(
                                    "Takes the step back, and with it the agents' later steps that build on it",
                                ))
                                .clicked()
                            {
                                reject.push(r.seq);
                            }
                            ui.end_row();
                        }
                    });
            });
            ui.horizontal(|ui| {
                if ui.button(i.tr("Accept all")).clicked() {
                    accept.extend(rows.iter().map(|r| r.seq));
                }
                if ui.button(i.tr("Reject all")).clicked() {
                    reject.extend(rows.iter().map(|r| r.seq));
                }
            });
        });
    for seq in accept {
        state.accept_step(seq);
    }
    if !reject.is_empty() {
        match state.reject_steps(&reject) {
            Ok(along) if along.is_empty() => {}
            Ok(along) => {
                state.status = format!("{}: {}", i.tr("Also rejected"), along.join(", "));
            }
            Err(e) => state.report_error(e),
        }
    }
    state.agent_review = open.then_some(review);
}

#[cfg(test)]
mod tests {
    use super::{Checkpoint, own};

    #[test]
    fn own_steps_are_named_after_their_agent() {
        assert!(own("Agent writer: page.add_text", "writer"));
        assert!(!own("Agent writer2: page.add_text", "writer"));
        assert!(!own("Add text", "writer"));
    }

    #[test]
    fn checkpoints_of_the_same_second_come_back_in_the_order_they_were_set() {
        // MCP-011: the review offers the latest checkpoint, also after the project was closed.
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("project.db");
        seized_store::ProjectDb::create(&db).unwrap();
        let folder = tmp.path().join("checkpoints");
        let names: Vec<String> = (0..12).map(|k| k.to_string()).collect();
        for name in &names {
            let mut c = Checkpoint {
                name: name.clone(),
                client: "writer".into(),
                at: 1_000,
                seq: None,
                project: tmp.path().into(),
                copy: None,
            };
            c.save(&folder, &db).unwrap();
        }
        let saved = Checkpoint::saved(&folder, tmp.path());
        let saved: Vec<String> = saved.into_iter().map(|c| c.name).collect();
        assert_eq!(saved, names);
    }
}
