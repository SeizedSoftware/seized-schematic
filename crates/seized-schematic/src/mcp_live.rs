//! Live context for agents (MCP-009, ADR-0206): what the user has selected and open as
//! resources, subscriptions to resources told when user or agent changes touch them, and the
//! change feed since a position.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use seized_core::object::ObjectId;
use serde_json::{Value as J, json};

use crate::mcp_read::{OBJECT_URI, PAGE_URI, PROJECT_URI};
use crate::mcp_tools::offered_to_agents;
use crate::state::AppState;

/// What the user has selected on the open page.
pub const SELECTION_URI: &str = "seized://selection";
/// The page the user is looking at and the pages open in the editor.
pub const VIEW_URI: &str = "seized://view";
/// The project tree resource of T13.1.
const TREE_URI: &str = "seized://project/tree";

/// The notifications one session waits for at most; older ones are dropped, the agent rereads.
const OUTBOX_LIMIT: usize = 1000;

/// One session's subscriptions and what it was last told about.
#[derive(Debug, Clone, Default)]
pub struct Subscriber {
    pub uris: BTreeSet<String>,
    /// The project's change feed position it has been told up to.
    seen: u64,
    project: Option<PathBuf>,
    selection: J,
    view: J,
    /// What lay on each subscribed page when it was last told about: a deleted object no longer
    /// says which page it was on.
    contents: BTreeMap<ObjectId, BTreeSet<ObjectId>>,
    /// The tools it could list when it was last told about them (MCP-003); none before it
    /// initialised.
    tools: Option<u64>,
    /// Notifications not yet delivered.
    pub outbox: Vec<J>,
}

fn updated(uri: &str) -> J {
    json!({"jsonrpc": "2.0", "method": "notifications/resources/updated", "params": {"uri": uri}})
}

/// The page a page resource is of.
fn page_of_uri(uri: &str) -> Option<ObjectId> {
    ObjectId::parse(uri.strip_prefix(PAGE_URI)?)
}

impl AppState {
    /// Session `session` has initialised: from now on it is told when the tools change.
    pub fn mcp_session_begins(&mut self, session: &str) {
        let tools = self.tools_stamp();
        self.mcp_subscribers
            .entry(session.to_string())
            .or_default()
            .tools = Some(tools);
    }

    /// What identifies the tools offered now.
    fn tools_stamp(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for d in self.actions.defs().filter(|d| offered_to_agents(d)) {
            (d.id, d.label, d.description, d.params.len()).hash(&mut h);
        }
        h.finish()
    }

    /// The objects on page `page`.
    fn page_contents(&self, page: ObjectId) -> BTreeSet<ObjectId> {
        self.session()
            .filter(|s| s.doc.get(page).is_some())
            .map(|s| s.doc.subtree(page).into_iter().collect())
            .unwrap_or_default()
    }

    /// What the user has selected (MCP-009): the page and the selected elements with their
    /// class and device tag.
    pub fn selection_resource(&self) -> J {
        let Some(s) = self.session() else {
            return json!({"page": null, "objects": []});
        };
        let c = self.completion();
        let objects: Vec<J> = self
            .element_selection
            .ids
            .iter()
            .filter_map(|id| s.doc.get(*id))
            .map(|o| {
                let mut j = json!({"id": o.id.0.to_string(), "class": o.class});
                if o.class == seized_core::function::CLASS {
                    j["device_tag"] = json!(seized_core::device_tag::shown(&s.doc, o, &c));
                    j["terminal"] = json!(seized_core::terminal::is_terminal(o));
                }
                j
            })
            .collect();
        json!({
            "page": self.element_selection.page.map(|p| p.0.to_string()),
            "objects": objects,
        })
    }

    /// What the user is looking at (MCP-009): the current page with its zoom and the part of it
    /// in view, the pages open in tabs, and the layout space of the 3D view with its camera.
    pub fn view_resource(&self) -> J {
        let name = |id: ObjectId| {
            self.session()
                .and_then(|s| s.doc.get(id))
                .map(|p| seized_core::page::PageRef(p).name().to_string())
        };
        // Whole tenths: scrolling by a hair is no news.
        let tenth = |v: f64| (v * 10.0).round() / 10.0;
        let page = self.selected_page.map(|p| {
            let mut j = json!({"id": p.0.to_string(), "name": name(p)});
            let v = self.canvas.visible_mm();
            if v.is_positive() {
                j["visible_mm"] =
                    json!([v.min.x, v.min.y, v.max.x, v.max.y].map(|c| tenth(f64::from(c))));
                j["zoom"] =
                    json!({"value": tenth(f64::from(self.canvas.zoom)), "unit": "points/mm"});
            }
            j
        });
        let space = self
            .view3d
            .layout_space
            .filter(|_| self.view3d.size_px.0 > 0)
            .map(|s| {
                let c = &self.view3d.camera;
                json!({
                    "id": s.0.to_string(),
                    "camera": {
                        "target_mm": ([c.target.x, c.target.y, c.target.z].map(tenth)),
                        "azimuth": tenth(c.view.azimuth),
                        "elevation": tenth(c.view.elevation),
                        "mm_per_pixel": c.scale,
                    },
                })
            });
        json!({
            "page": page,
            "layout_space": space,
            "open_pages": self.open_pages().into_iter().map(|p| json!({"id": p.0.to_string(), "name": name(p)})).collect::<Vec<_>>(),
        })
    }

    fn feed_position(&self) -> u64 {
        self.session().map_or(0, |s| s.feed.position())
    }

    /// Subscribes session `session` to resource `uri` (MCP-009): it is told whenever the
    /// resource may have changed.
    pub fn subscribe(&mut self, session: &str, uri: &str) -> Result<(), String> {
        let readable = matches!(uri, SELECTION_URI | VIEW_URI | TREE_URI)
            || matches!(self.read_model_resource(uri), Some(Ok(_)));
        if !readable {
            return Err(format!("There is no resource {uri} to subscribe to"));
        }
        let (seen, project, selection, view) = (
            self.feed_position(),
            self.project_path().ok(),
            self.selection_resource(),
            self.view_resource(),
        );
        let on_page = page_of_uri(uri).map(|p| (p, self.page_contents(p)));
        let sub = self.mcp_subscribers.entry(session.to_string()).or_default();
        sub.contents.extend(on_page);
        if sub.uris.is_empty() {
            sub.seen = seen;
            sub.project = project;
            sub.selection = selection;
            sub.view = view;
        }
        sub.uris.insert(uri.to_string());
        Ok(())
    }

    pub fn unsubscribe(&mut self, session: &str, uri: &str) {
        if let Some(s) = self.mcp_subscribers.get_mut(session) {
            s.uris.remove(uri);
            if let Some(p) = page_of_uri(uri) {
                s.contents.remove(&p);
            }
        }
    }

    /// The resources changes to objects `ids` may have changed: the objects', their pages',
    /// the project summary, and the tree when pages came or went. An object that is gone or has
    /// moved also touches the pages it was on, as `before` remembers them.
    fn touched_uris(
        &self,
        ids: &[ObjectId],
        before: &BTreeMap<ObjectId, BTreeSet<ObjectId>>,
    ) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        let Some(s) = self.session() else {
            return out;
        };
        if ids.is_empty() {
            return out;
        }
        out.insert(PROJECT_URI.to_string());
        let page_class = seized_core::props::class::PAGE;
        for id in ids {
            out.insert(format!("{OBJECT_URI}{}", id.0));
            for (page, _) in before.iter().filter(|(_, on)| on.contains(id)) {
                out.insert(format!("{PAGE_URI}{}", page.0));
            }
            match s.doc.get(*id) {
                Some(o) if o.class == page_class => {
                    out.insert(format!("{PAGE_URI}{}", id.0));
                    out.insert(TREE_URI.to_string());
                }
                Some(o) => {
                    if let Some(p) = seized_core::find::page_of(&s.doc, o) {
                        out.insert(format!("{PAGE_URI}{}", p.0));
                    }
                }
                // Gone: the tree, as it may have been a page.
                None => {
                    out.insert(TREE_URI.to_string());
                }
            }
        }
        out
    }

    /// Queues the notifications every subscriber is owed since it was last told (MCP-009):
    /// the project's changes by the user, agents and other users alike, the selection and the
    /// view. Run once a frame and after each stdio message.
    pub fn publish_mcp_changes(&mut self) {
        if self.mcp_subscribers.is_empty() {
            return;
        }
        let (now, project, selection, view) = (
            self.feed_position(),
            self.project_path().ok(),
            self.selection_resource(),
            self.view_resource(),
        );
        let tools = self.tools_stamp();
        let sessions: Vec<String> = self.mcp_subscribers.keys().cloned().collect();
        for session in sessions {
            let sub = &self.mcp_subscribers[&session];
            let mut uris: BTreeSet<String> = if sub.project != project {
                // Another project: everything may be different.
                sub.uris.clone()
            } else if sub.seen == now {
                BTreeSet::new()
            } else {
                let changed = self.session().and_then(|s| s.feed.changed_since(sub.seen));
                match changed {
                    Some(ids) => self.touched_uris(&ids, &sub.contents),
                    None => sub.uris.clone(),
                }
            };
            if sub.selection != selection {
                uris.insert(SELECTION_URI.to_string());
            }
            if sub.view != view {
                uris.insert(VIEW_URI.to_string());
            }
            let told: Vec<J> = sub
                .uris
                .iter()
                .filter(|u| uris.contains(*u))
                .map(|u| updated(u))
                .collect();
            let contents: Vec<(ObjectId, BTreeSet<ObjectId>)> = told
                .iter()
                .filter_map(|n| page_of_uri(n["params"]["uri"].as_str()?))
                .map(|p| (p, self.page_contents(p)))
                .collect();
            let sub = self.mcp_subscribers.get_mut(&session).expect("listed");
            sub.seen = now;
            sub.project = project.clone();
            sub.selection = selection.clone();
            sub.view = view.clone();
            sub.contents.extend(contents);
            sub.outbox.extend(told);
            if sub.tools.is_some_and(|t| t != tools) {
                sub.tools = Some(tools);
                sub.outbox
                    .push(json!({"jsonrpc": "2.0", "method": "notifications/tools/list_changed"}));
            }
            if sub.outbox.len() > OUTBOX_LIMIT {
                let drop = sub.outbox.len() - OUTBOX_LIMIT;
                sub.outbox.drain(..drop);
            }
        }
    }

    /// Queues notification `n` for session `session` (progress, ADR-0207).
    pub fn notify(&mut self, session: &str, n: J) {
        let sub = self.mcp_subscribers.entry(session.to_string()).or_default();
        sub.outbox.push(n);
        if sub.outbox.len() > OUTBOX_LIMIT {
            sub.outbox.remove(0);
        }
    }

    /// The notifications session `session` is owed, taken.
    pub fn take_notifications(&mut self, session: &str) -> Vec<J> {
        self.mcp_subscribers
            .get_mut(session)
            .map(|s| std::mem::take(&mut s.outbox))
            .unwrap_or_default()
    }

    /// The change feed (MCP-009): the objects changed since feed position `from`, or since
    /// checkpoint `checkpoint`, with the position now to ask from next time.
    pub fn changes_since(&self, client: &str, args: &J) -> Result<J, String> {
        let s = self.session().ok_or("No project is open")?;
        let now = s.feed.position();
        let ids = if let Some(cp) = args.get("checkpoint").and_then(J::as_str) {
            self.states_since_checkpoint(client, cp)?.ids
        } else {
            let from = args.get("position").and_then(J::as_u64).unwrap_or(0);
            s.feed.changed_since(from).ok_or_else(|| {
                format!(
                    "Position {from} is too old: read the resources again and continue from {now}"
                )
            })?
        };
        let c = self.completion();
        let objects: Vec<J> = ids
            .iter()
            .map(|id| match s.doc.get(*id) {
                Some(o) => {
                    let mut j = json!({"id": id.0.to_string(), "class": o.class, "exists": true,
                        "page": seized_core::find::page_of(&s.doc, o).map(|p| p.0.to_string())});
                    if o.class == seized_core::function::CLASS {
                        j["device_tag"] = json!(seized_core::device_tag::shown(&s.doc, o, &c));
                    }
                    j
                }
                None => json!({"id": id.0.to_string(), "exists": false}),
            })
            .collect();
        Ok(json!({"position": now, "changed": objects}))
    }
}

pub fn changes_input() -> J {
    json!({
        "type": "object",
        "properties": {
            "position": {"type": "integer", "minimum": 0, "description": "A feed position a previous answer gave; 0 for everything kept"},
            "checkpoint": {"type": "string", "description": "Instead: everything since this checkpoint"}
        }
    })
}

/// The subscriptions of every session, by session id.
pub type Subscribers = BTreeMap<String, Subscriber>;
