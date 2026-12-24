//! The connected agents as the user sees them (MCP-001, MCP-002, MCP-010): who they are, what
//! they may do, and where each of them works; the user goes there, follows one, or ends its
//! session.

use seized_core::object::ObjectId;
use serde_json::Value as J;

use crate::mcp::{Caller, LastCall};
use crate::state::AppState;

/// The objects tool arguments `args` name, by the arguments that hold ids.
fn named_objects(args: &J) -> Vec<ObjectId> {
    let id = |v: &J| v.as_str().and_then(ObjectId::parse);
    let mut out: Vec<ObjectId> = ["id", "object"]
        .iter()
        .filter_map(|k| id(&args[*k]))
        .collect();
    out.extend(args["ids"].as_array().into_iter().flatten().filter_map(id));
    out
}

impl AppState {
    /// Notes where agent `caller` works (MCP-002): the page and the objects its call to `tool`
    /// with `args` changed in undo step `step`, or named when it only read. The user's window
    /// goes along when they follow it.
    pub(crate) fn note_focus(&mut self, caller: &Caller, tool: &str, args: &J, step: Option<u64>) {
        let Some(s) = self.session() else { return };
        let objects = if step.is_some() {
            s.history.last_changed()
        } else {
            named_objects(args)
        };
        let is_page = |id: &ObjectId| {
            s.doc
                .get(*id)
                .is_some_and(|o| o.class == seized_core::props::class::PAGE)
        };
        let page = args["page"]
            .as_str()
            .and_then(ObjectId::parse)
            .filter(|p| is_page(p))
            .or_else(|| {
                objects
                    .iter()
                    .filter_map(|id| s.doc.get(*id))
                    .find_map(|o| match is_page(&o.id) {
                        true => Some(o.id),
                        false => seized_core::find::page_of(&s.doc, o),
                    })
            });
        let Some(session) = self
            .mcp
            .as_mut()
            .and_then(|m| m.sessions.get_mut(&caller.session))
        else {
            return;
        };
        // A call that touches no page leaves the focus where it was.
        let (page, objects) = match (page, &session.last) {
            (None, Some(last)) => (last.page, last.objects.clone()),
            _ => (page, objects),
        };
        session.last = Some(LastCall {
            tool: tool.to_string(),
            at: std::time::Instant::now(),
            page,
            objects,
        });
        if session.follow
            && let Some(page) = page.filter(|p| self.selected_page != Some(*p))
        {
            self.open_page(page);
        }
    }

    /// Ends agent session `id`: it must connect again.
    pub fn end_mcp_session(&mut self, id: &str) {
        if self
            .mcp_running
            .as_ref()
            .is_some_and(|r| r.caller.session == id)
        {
            self.end_batch(Err("cancelled: the user ended the session".into()));
        }
        if let Some(m) = self.mcp.as_mut() {
            m.end_session(id);
        }
        self.mcp_subscribers.remove(id);
    }
}

/// How long ago `at` was, in the largest unit that fits.
fn ago(at: std::time::Instant) -> String {
    match at.elapsed().as_secs() {
        s @ 0..60 => format!("{s} s"),
        s @ 60..3600 => format!("{} min", s / 60),
        s => format!("{} h", s / 3600),
    }
}

/// The window of the connected agents, opened from the status bar.
pub fn sessions_window(state: &mut AppState, ctx: &egui::Context) {
    if !state.mcp_sessions_open {
        return;
    }
    let i = state.i18n.clone();
    let rows: Vec<(String, crate::mcp::McpSession)> = state
        .mcp
        .as_ref()
        .map(|m| {
            m.sessions
                .iter()
                .map(|(id, s)| (id.clone(), s.clone()))
                .collect()
        })
        .unwrap_or_default();
    let (mut open, mut show, mut end, mut follow) = (true, None, None, None);
    egui::Window::new(i.tr("Connected agents"))
        .open(&mut open)
        .collapsible(false)
        .show(ctx, |ui| {
            if rows.is_empty() {
                ui.label(i.tr("No agent is connected"));
                return;
            }
            egui::Grid::new("agent_sessions")
                .striped(true)
                .num_columns(7)
                .show(ui, |ui| {
                    for head in ["Client", "Program", "Profile", "Last call", "Page"] {
                        ui.strong(i.tr(head));
                    }
                    ui.end_row();
                    for (id, s) in &rows {
                        ui.label(&s.client);
                        ui.label(&s.client_info);
                        ui.label(s.profile.key());
                        let last = s.last.as_ref();
                        ui.label(
                            last.map_or(String::new(), |l| format!("{} ({})", l.tool, ago(l.at))),
                        );
                        let page = last.and_then(|l| l.page);
                        match page.and_then(|p| state.page_title(p)) {
                            Some(title) => {
                                if ui
                                    .link(title)
                                    .on_hover_text(i.tr("Show what the agent worked on last"))
                                    .clicked()
                                {
                                    show = last.cloned();
                                }
                            }
                            None => {
                                ui.label("");
                            }
                        }
                        let mut on = s.follow;
                        if ui
                            .checkbox(&mut on, i.tr("Follow"))
                            .on_hover_text(i.tr("Open the pages this agent works on"))
                            .changed()
                        {
                            follow = Some((id.clone(), on));
                        }
                        if ui.button(i.tr("End session")).clicked() {
                            end = Some(id.clone());
                        }
                        ui.end_row();
                    }
                });
        });
    if let Some((id, on)) = follow
        && let Some(s) = state.mcp.as_mut().and_then(|m| m.sessions.get_mut(&id))
    {
        s.follow = on;
    }
    if let Some(l) = show
        && let Some(page) = l.page
        && let Err(e) = state.show_to_user(page, l.objects, None)
    {
        state.status = e;
    }
    if let Some(id) = end {
        state.end_mcp_session(&id);
    }
    state.mcp_sessions_open = open;
}
