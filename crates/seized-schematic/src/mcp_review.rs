//! Checkpoints and review (MCP-011, ADR-0203): named points in the undo history an agent
//! can diff against and revert to, the user's review of the agents' steps since one, step
//! by step accepted or rejected, and undo and redo limited to an agent's own steps.

use std::collections::BTreeMap;
use std::path::PathBuf;

use seized_core::command::{States, inverse};
use seized_core::object::ObjectId;
use serde_json::{Value as J, json};

use crate::state::AppState;

/// A named point in the undo history (MCP-011): the step the project stood at.
#[derive(Debug, Clone)]
pub struct Checkpoint {
    pub name: String,
    /// The agent that set it.
    pub client: String,
    /// The step it follows (`History::top_seq` when it was set).
    pub seq: u64,
    /// The project it belongs to.
    pub project: PathBuf,
}

/// The user's review of the agents' steps after a checkpoint: what was decided so far.
#[derive(Debug, Clone, Default)]
pub struct Review {
    /// The agent whose checkpoint it starts from.
    pub client: String,
    pub checkpoint: String,
    /// Step → accepted (true) or rejected (false).
    pub decided: BTreeMap<u64, bool>,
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

/// Whether step `label` is one of agent `client`'s.
fn own(label: &str, client: &str) -> bool {
    label
        .strip_prefix(AGENT)
        .and_then(|r| r.strip_prefix(client))
        .is_some_and(|r| r.starts_with(':'))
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

    /// Sets agent `client`'s checkpoint `name` at the step the project stands at, replacing its
    /// own of that name (MCP-013: every agent has its checkpoints).
    pub fn set_checkpoint(&mut self, client: &str, name: &str) -> Result<J, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Name the checkpoint".into());
        }
        let seq = self
            .session()
            .ok_or("No project is open")?
            .history
            .top_seq();
        let project = self.project_path()?;
        self.checkpoints
            .retain(|c| !(c.name == name && c.client == client && c.project == project));
        self.checkpoints.push(Checkpoint {
            name: name.to_string(),
            client: client.to_string(),
            seq,
            project,
        });
        Ok(json!({"name": name, "step": seq}))
    }

    /// Agent `client`'s checkpoint `name` in the open project.
    pub fn checkpoint(&self, client: &str, name: &str) -> Result<&Checkpoint, String> {
        let project = self.project_path()?;
        self.checkpoints
            .iter()
            .find(|c| c.name == name && c.client == client && c.project == project)
            .ok_or_else(|| format!("There is no checkpoint {name} of {client} in this project"))
    }

    /// Agent `client`'s checkpoints in the open project with the steps after each, oldest
    /// first.
    pub fn checkpoint_list(&self, client: &str) -> J {
        let project = self.project_path().ok();
        let history = self.session().map(|s| &s.history);
        let list: Vec<J> = self
            .checkpoints
            .iter()
            .filter(|c| Some(&c.project) == project.as_ref() && c.client == client)
            .map(|c| {
                let after = history.and_then(|h| h.steps_after(c.seq)).map(<[_]>::len);
                json!({"name": c.name, "client": c.client, "steps_after": after})
            })
            .collect();
        json!({"checkpoints": list})
    }

    /// The objects changed since checkpoint `name`, then and now.
    pub(crate) fn states_since_checkpoint(
        &self,
        client: &str,
        name: &str,
    ) -> Result<States, String> {
        let cp = self.checkpoint(client, name)?;
        self.session()
            .ok_or("No project is open")?
            .states_since(cp.seq)
            .ok_or_else(|| {
                format!(
                    "Checkpoint {name} is no longer in the undo history (undone past, or too old)"
                )
            })
    }

    /// The labels of the steps after checkpoint `name`, oldest first.
    fn steps_since(&self, client: &str, name: &str) -> Result<Vec<String>, String> {
        let cp = self.checkpoint(client, name)?;
        let steps = self
            .session()
            .ok_or("No project is open")?
            .history
            .steps_after(cp.seq)
            .ok_or_else(|| format!("Checkpoint {name} is no longer in the undo history"))?;
        Ok(steps.iter().map(|t| t.label.clone()).collect())
    }

    /// What changed since checkpoint `name` (MCP-011): the steps and the object-level diff.
    pub fn checkpoint_diff(&self, client: &str, name: &str) -> Result<J, String> {
        let st = self.states_since_checkpoint(client, name)?;
        Ok(json!({
            "checkpoint": name,
            "steps": self.steps_since(client, name)?,
            "diff": crate::mcp_edit::diff(&st.ids, &st.then, &st.now),
        }))
    }

    /// The steps after checkpoint `name` that are not an agent's: a revert would take back
    /// the user's own work, so the user is asked first (ADR-0197).
    pub fn user_steps_since(&self, client: &str, name: &str) -> usize {
        self.steps_since(client, name)
            // Rejections of agents' steps are the review's, not work to keep.
            .map(|l| {
                l.iter()
                    .filter(|l| !l.starts_with(AGENT) && !l.starts_with(REJECT))
                    .count()
            })
            .unwrap_or(0)
    }

    /// Takes the project back to checkpoint `name` as one new step, which can be undone.
    pub fn revert_to_checkpoint(&mut self, client: &str, name: &str) -> Result<J, String> {
        let seq = self.checkpoint(client, name)?.seq;
        let p = self.project.as_mut().ok_or("No project is open")?;
        let steps = p
            .session
            .history
            .steps_after(seq)
            .ok_or_else(|| format!("Checkpoint {name} is no longer in the undo history"))?;
        let n = steps.len();
        let back = inverse(steps.iter());
        if !back.is_empty() {
            p.session
                .commit(&format!("Revert to checkpoint {name}"), back)
                .map_err(|e| e.to_string())?;
        }
        Ok(json!({"reverted_steps": n}))
    }

    /// The open project's newest checkpoint, if any: its agent and name.
    pub fn latest_checkpoint(&self) -> Option<(String, String)> {
        let project = self.project_path().ok()?;
        self.checkpoints
            .iter()
            .rev()
            .find(|c| c.project == project)
            .map(|c| (c.client.clone(), c.name.clone()))
    }

    /// Opens the review of the agents' steps after agent `client`'s checkpoint `name`.
    pub fn open_review(&mut self, client: &str, name: &str) -> Result<(), String> {
        self.checkpoint(client, name)?;
        self.agent_review = Some(Review {
            client: client.to_string(),
            checkpoint: name.to_string(),
            decided: BTreeMap::new(),
        });
        Ok(())
    }

    /// The agents' steps under review not yet decided, oldest first.
    pub fn review_rows(&self) -> Vec<ReviewRow> {
        let Some(r) = &self.agent_review else {
            return Vec::new();
        };
        let (Ok(cp), Some(s)) = (self.checkpoint(&r.client, &r.checkpoint), self.session()) else {
            return Vec::new();
        };
        s.history
            .steps_after(cp.seq)
            .unwrap_or_default()
            .iter()
            .filter(|t| t.label.starts_with(AGENT) && !r.decided.contains_key(&t.seq()))
            .map(|t| ReviewRow {
                seq: t.seq(),
                label: t.label.clone(),
                objects: inverse(std::iter::once(t))
                    .iter()
                    .map(seized_core::command::Change::target)
                    .collect::<std::collections::BTreeSet<_>>()
                    .len(),
            })
            .collect()
    }

    /// Accepts step `seq`: it stays and leaves the review.
    pub fn accept_step(&mut self, seq: u64) {
        if let Some(r) = self.agent_review.as_mut() {
            r.decided.insert(seq, true);
        }
    }

    /// Rejects step `seq`: its changes are taken back as a new step. Refused when a later
    /// step changed the same objects, which taking it back would undo in part.
    pub fn reject_step(&mut self, seq: u64) -> Result<(), String> {
        let p = self.project.as_mut().ok_or("No project is open")?;
        let h = &p.session.history;
        let step = h
            .step(seq)
            .ok_or("The step is no longer in the undo history")?;
        let mine: std::collections::BTreeSet<ObjectId> =
            step.redo.iter().map(|c| c.target()).collect();
        let after = h.steps_after(seq).unwrap_or_default();
        if let Some(later) = after
            .iter()
            .find(|t| t.redo.iter().any(|c| mine.contains(&c.target())))
        {
            return Err(format!(
                "{} changed the same objects later; reject or undo that first",
                later.label
            ));
        }
        let label = format!("{REJECT}{}", step.label);
        let back = inverse(std::iter::once(step));
        p.session.commit(&label, back).map_err(|e| e.to_string())?;
        if let Some(r) = self.agent_review.as_mut() {
            r.decided.insert(seq, false);
        }
        self.fix_selection();
        Ok(())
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

/// The review window (MCP-011): the agents' steps after the checkpoint, each accepted or
/// rejected; rejecting takes it back as a step of its own.
pub fn review_window(state: &mut AppState, ctx: &egui::Context) {
    let Some(name) = state
        .agent_review
        .as_ref()
        .map(|r| format!("{} ({})", r.checkpoint, r.client))
    else {
        return;
    };
    let i = state.i18n.clone();
    let rows = state.review_rows();
    let mut open = true;
    let mut action: Option<(u64, bool)> = None;
    let mut all = false;
    egui::Window::new(i.tr("Review agent changes"))
        .open(&mut open)
        .collapsible(false)
        .show(ctx, |ui| {
            ui.label(format!("{}: {name}", i.tr("Since checkpoint")));
            if rows.is_empty() {
                ui.label(i.tr("No agent changes to review"));
            }
            egui::Grid::new("agent_review")
                .striped(true)
                .show(ui, |ui| {
                    for r in &rows {
                        ui.label(&r.label);
                        ui.label(format!("{} {}", r.objects, i.tr("objects")));
                        if ui.button(i.tr("Accept")).clicked() {
                            action = Some((r.seq, true));
                        }
                        if ui.button(i.tr("Reject")).clicked() {
                            action = Some((r.seq, false));
                        }
                        ui.end_row();
                    }
                });
            if !rows.is_empty() && ui.button(i.tr("Accept all")).clicked() {
                all = true;
            }
        });
    if all {
        for r in &rows {
            state.accept_step(r.seq);
        }
    }
    match action {
        Some((seq, true)) => state.accept_step(seq),
        Some((seq, false)) => {
            if let Err(e) = state.reject_step(seq) {
                state.status = e;
            }
        }
        None => {}
    }
    if !open {
        state.agent_review = None;
    }
}

#[cfg(test)]
mod tests {
    use super::own;

    #[test]
    fn own_steps_are_named_after_their_agent() {
        assert!(own("Agent writer: page.add_text", "writer"));
        assert!(!own("Agent writer2: page.add_text", "writer"));
        assert!(!own("Add text", "writer"));
    }
}
