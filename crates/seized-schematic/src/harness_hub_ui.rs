//! The integration hub (T10.10, T14.23, ADR-0157; spec HWS-041, HWS-043, HWS-047): what the
//! electrical project says against the open 3D document, placing it one click after another,
//! and the actions that put right what differs. The window holds the tree
//! (`harness_hub_tree_ui`), the filters (`harness_hub_filter_ui`), Manage sources
//! (`harness_hub_sources_ui`) and the export (`harness_hub_export_ui`).

use std::collections::{BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use eframe::egui;
use seized_core::command::Change;
use seized_core::harness_hub::{self as hh, Filter, Item, Kind, Source};
use seized_core::harness_hub_place::{self as hpl, Given, Need, Placer};
use seized_core::harness_hub_views as hv;
use seized_core::harness_library::ItemType;
use seized_core::harness_schematic_export as hse;
use seized_core::object::ObjectId;
use seized_core::value::Value;

use crate::harness_hub_sources_ui::{self as hsu, Read, Reading, Sources};
use crate::harness_hub_tree_ui::Tree;
use crate::harness_library_ui::Ask;
use crate::i18n::I18n;
use crate::state::AppState;

/// The loaded source.
#[derive(Debug, Clone, PartialEq)]
pub struct Hub {
    pub source: Rc<Source>,
    pub filter: Filter,
    /// The folder of a source project, which holds the models its layout spaces show.
    pub folder: Option<PathBuf>,
}

/// The items of the hub as last worked out: again when the project or the source changed.
#[derive(Debug, Clone)]
struct Listed {
    revision: u64,
    document: ObjectId,
    source: Rc<Source>,
    filter: Filter,
    items: Rc<Vec<Item>>,
}

/// Items being placed one after another.
#[derive(Debug, Clone)]
pub struct Placing {
    /// The keys still to be placed, the one waiting for clicks first.
    queue: VecDeque<String>,
    /// What was clicked for it.
    given: Given,
    need: Need,
    /// The labels already asked for: one that was passed over is not asked for again.
    asked: BTreeSet<String>,
    /// The part the user chose for an item whose own is missing.
    instead: Option<(String, String)>,
}

/// The hub window's own state.
#[derive(Default)]
pub struct HubWindow {
    /// Manage sources while open.
    pub sources: Option<Sources>,
    /// The source being read.
    pub reading: Option<Reading>,
    pub placing: Option<Placing>,
    pub message: Option<String>,
    pub tree: Tree,
    /// HWS-042: the filter editor while open, and the filter last active.
    pub editor: Option<crate::harness_hub_filter_ui::Editor>,
    pub last_filter: String,
    /// HWS-049: the export while open.
    pub export: Option<crate::harness_hub_export_ui::Export>,
    /// HDOC-071: the property tags.
    pub tags: crate::harness_hub_tags_ui::Tags,
    /// The item whose part is missing: the part chosen in the part navigator takes its place.
    wanted: Option<String>,
    listed: Option<Listed>,
}

impl HubWindow {
    /// Refresh (HWS-041): the items are worked out again.
    pub(crate) fn refresh(&mut self) {
        self.listed = None;
    }

    fn items(
        &mut self,
        hub: Option<&Hub>,
        doc: &seized_core::object::Document,
        document: ObjectId,
    ) -> Rc<Vec<Item>> {
        let Some(hub) = hub else {
            return Rc::default();
        };
        let revision = doc.revision();
        if let Some(l) = self.listed.as_ref().filter(|l| {
            l.revision == revision
                && l.document == document
                && Rc::ptr_eq(&l.source, &hub.source)
                && l.filter == hub.filter
        }) {
            return l.items.clone();
        }
        let items = Rc::new(hh::items(&hub.source, &hub.filter, doc, document));
        self.listed = Some(Listed {
            revision,
            document,
            source: hub.source.clone(),
            filter: hub.filter.clone(),
            items: items.clone(),
        });
        items
    }
}

impl AppState {
    pub(crate) fn hub_root(&self) -> Result<ObjectId, String> {
        self.project_doc()?
            .of_class(seized_core::props::class::PROJECT)
            .next()
            .map(|o| o.id)
            .ok_or_else(|| "No project".into())
    }

    /// The path of the hub's source, empty without one.
    pub(crate) fn hub_path(&self) -> String {
        let text = || {
            let root = self.project_doc().ok()?.get(self.hub_root().ok()?)?;
            Some(root.text(hh::SOURCE_KEY).to_string())
        };
        text().unwrap_or_default()
    }

    /// Takes `read` as the hub's source with `filter`, and keeps both on the project.
    pub fn use_hub_source(&mut self, read: Read, filter: Filter) -> Result<(), String> {
        if !self.is_harness_project() {
            return Err("Open a harness project first".into());
        }
        let root = self.hub_root()?;
        let kind = if read.folder.is_some() {
            "project"
        } else {
            "file"
        };
        let changes = [
            (hh::SOURCE_KEY, read.path.display().to_string()),
            (hh::SOURCE_KIND_KEY, kind.into()),
            (hh::FILTER_KEY, filter.to_text()),
        ]
        .map(|(k, v)| Change::set(root, k, Value::Text(v)));
        self.harness_project_commit("Import project", changes.to_vec())?;
        self.set_hub(read, filter)
    }

    fn set_hub(&mut self, read: Read, filter: Filter) -> Result<(), String> {
        // HWS-046: library parts already named with a full device tag of the source count as
        // placed from it.
        if let Some(document) = self.open_harness_document_id() {
            let cs = hse::adopt(self.project_doc()?, document, &read.source);
            if !cs.is_empty() {
                self.harness_project_commit("Adopt placed parts", cs)?;
            }
        }
        self.harness_hub = Some(Hub {
            source: Rc::new(read.source),
            filter,
            folder: read.folder,
        });
        Ok(())
    }

    /// Update (HWS-041): reloads the stored source.
    pub fn update_harness_hub(&mut self) -> Result<(), String> {
        let path = self.hub_path();
        if path.is_empty() {
            return Err("No source is loaded".into());
        }
        let read = self.read_hub_source(Path::new(&path))?;
        self.updated_hub(read)
    }

    /// The end of Update: `read` in the place of what was loaded.
    pub(crate) fn updated_hub(&mut self, read: Read) -> Result<(), String> {
        let root = self.hub_root()?;
        let text = self.project_doc()?.get(root).ok_or("No project")?;
        let filter = Filter::from_text(text.text(hh::FILTER_KEY));
        self.set_hub(read, filter)
    }

    /// Disconnect (HWS-041): forgets the source.
    pub fn disconnect_harness_hub(&mut self) -> Result<(), String> {
        let root = self.hub_root()?;
        let changes = [hh::SOURCE_KEY, hh::SOURCE_KIND_KEY, hh::FILTER_KEY]
            .map(|k| Change::SetProp {
                id: root,
                key: k.into(),
                slot: 0,
                value: None,
            })
            .to_vec();
        self.harness_project_commit("Disconnect", changes)?;
        self.harness_hub = None;
        Ok(())
    }

    /// The hub's items against the open 3D document.
    pub fn harness_hub_items(&self) -> Vec<Item> {
        let (Some(hub), Some(document), Ok(doc)) = (
            self.harness_hub.as_ref(),
            self.open_harness_document_id(),
            self.project_doc(),
        ) else {
            return Vec::new();
        };
        hh::items(&hub.source, &hub.filter, doc, document)
    }

    /// Exclude or Include (HWS-043) hub items `keys`.
    pub fn set_hub_excluded(&mut self, keys: &[String], on: bool) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let c = hv::set_excluded(self.project_doc()?, document, keys, on);
        self.harness_project_commit(if on { "Exclude" } else { "Include" }, vec![c])
    }

    /// Mark for deletion or Unmark (HWS-043) the hub items `keys` that are not placed.
    pub fn set_hub_marked(&mut self, keys: &[String], on: bool) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let items = self.harness_hub_items();
        let chosen: Vec<&Item> = items.iter().filter(|i| keys.contains(&i.key)).collect();
        let c = hv::set_marked(self.project_doc()?, document, &chosen, on)?;
        self.harness_project_commit(if on { "Mark for deletion" } else { "Unmark" }, vec![c])
    }

    /// The place setting (HWS-043) of hub items `keys`, those that can have it.
    pub fn set_hub_setting(&mut self, keys: &[String], s: hpl::Setting) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let items = self.harness_hub_items();
        let doc = self.project_doc()?;
        let can: Vec<String> = items
            .iter()
            .filter(|i| keys.contains(&i.key) && hpl::choices(doc, i).contains(&s))
            .map(|i| i.key.clone())
            .collect();
        let c = hpl::set_setting(doc, document, &can, s);
        self.harness_project_commit("Place setting", vec![c])
    }

    /// An item action (HWS-043) on the hub items `keys`, one step for Undo.
    pub fn hub_item_action(&mut self, keys: &[String], a: hv::Action) -> Result<(), String> {
        if a == hv::Action::Place {
            return self.hub_place(keys, false);
        }
        let document = self.required_harness_document()?;
        let hub = self.harness_hub.clone().ok_or("No source is loaded")?;
        let doc = self.project_doc()?;
        let library = self.library_doc().ok();
        let mut p = Placer::new(doc, document, &hub.source, &hub.filter, library);
        let mut errors = Vec::new();
        let mut open = None;
        for key in keys {
            let r = match a {
                hv::Action::Place => Ok(()),
                hv::Action::Replace => {
                    // HWS-043: without the source's part, the navigator offers another one.
                    let there = p.missing(key).is_none();
                    let r = p.replace(key);
                    if r.is_err() && !there {
                        open = p.object(key);
                    }
                    r
                }
                hv::Action::Reposition => p.reposition(key),
                hv::Action::Reconnect => p.reconnect(key),
                hv::Action::Delete => p.delete(key),
                hv::Action::PutRight(m) => p.put_right(key, m),
            };
            errors.extend(r.err());
        }
        let cs = p.changes();
        if !cs.is_empty() {
            self.harness_project_commit_system(a.label(), cs)?;
        }
        if let Some(id) = open {
            self.open_harness_navigator()?;
            self.selection3d = vec![id];
            errors.push("Choose a part in the part navigator and use Replace there".into());
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors.join("\n"))
        }
    }

    /// Place (HWS-043) hub items `keys`, or with `all` Place all: with everything under them,
    /// and for a cable its devices. What needs a place waits for clicks in the 3D view.
    pub fn hub_place(&mut self, keys: &[String], all: bool) -> Result<(), String> {
        let document = self.required_harness_document()?;
        if self.harness_hub.is_none() {
            return Err("No source is loaded".into());
        }
        let items = self.harness_hub_items();
        let marks = hv::Marks::of(self.project_doc()?, document, &items);
        let queue: VecDeque<String> = if all {
            hpl::place_all(&items, keys)
        } else {
            keys.to_vec()
        }
        .into_iter()
        .filter(|k| !marks.leave_out(k))
        .collect();
        if queue.is_empty() {
            return Err("There is nothing to place here".into());
        }
        // A part chosen for an item whose own is missing is for that item alone.
        let wanted = self
            .harness_hub_window
            .as_mut()
            .and_then(|w| w.wanted.take());
        let instead = wanted
            .filter(|w| !all && keys == std::slice::from_ref(w))
            .and_then(|_| self.harness_navigator.as_ref()?.chosen.clone());
        self.harness_clicks_anew();
        self.harness_hub_window
            .get_or_insert_with(Default::default)
            .placing = Some(Placing {
            queue,
            given: Given::default(),
            need: Need::Nothing,
            asked: BTreeSet::new(),
            instead,
        });
        self.run_hub_placing()
    }

    /// Places the items waiting as far as they need nothing more from the user, all in one
    /// step for Undo; then Auto place connections (HWS-047), and the labels of the wires and
    /// cables placed one by one (HWS-048).
    fn run_hub_placing(&mut self) -> Result<(), String> {
        let Some(mut now) = self
            .harness_hub_window
            .as_mut()
            .and_then(|w| w.placing.take())
        else {
            return Ok(());
        };
        let document = self.required_harness_document()?;
        let hub = self.harness_hub.clone().ok_or("No source is loaded")?;
        let doc = self.project_doc()?;
        let library = self.library_doc().ok();
        let mut p = Placer::new(doc, document, &hub.source, &hub.filter, library);
        p.instead = now.instead.clone();
        let auto = hh::auto_place_on(doc, document);
        let mut errors = Vec::new();
        let mut missing = None;
        loop {
            let mut waits = false;
            while let Some(key) = now.queue.front().cloned() {
                if !p.is_placed(&key) {
                    match p.need(&key) {
                        Err(e) => errors.push(e),
                        Ok(need) => {
                            if now.instead.is_none()
                                && let Some((n, _)) = p.missing(&key)
                            {
                                errors.push(format!(
                                    "{key}: part {n} is not in the project or the library"
                                ));
                                missing.get_or_insert(key);
                                now.queue.pop_front();
                                continue;
                            }
                            let enough = match need {
                                Need::Nothing => true,
                                Need::Points(n) => now.given.at.len() >= n,
                                Need::Path(_) => now.given.on.is_some(),
                            };
                            if !enough {
                                now.need = need;
                                waits = true;
                                break;
                            }
                            errors.extend(p.place(&key, &now.given).err());
                        }
                    }
                }
                now.given = Given::default();
                now.queue.pop_front();
            }
            if auto && !p.placed.is_empty() {
                p.auto_place();
            }
            let labels: Vec<String> = p
                .labels()
                .into_iter()
                .filter(|k| !now.queue.contains(k) && now.asked.insert(k.clone()))
                .collect();
            let more = !labels.is_empty();
            now.queue.extend(labels);
            if waits || !more {
                break;
            }
        }
        let placed = std::mem::take(&mut p.placed);
        let cs = p.changes();
        if !cs.is_empty() {
            self.harness_project_commit_system("Place from hub", cs)?;
        }
        if !placed.is_empty() {
            self.selection3d = placed;
        }
        if missing.is_some() {
            self.open_harness_navigator()?;
            errors.push("Choose a part in the part navigator and place the item again".into());
        }
        if let Some(w) = &mut self.harness_hub_window {
            w.placing = (!now.queue.is_empty()).then_some(now);
            w.wanted = missing;
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors.join("\n"))
        }
    }

    /// "New harness project from schematic" (HWS-047, HWS-050): the harness project with one
    /// variant and its workspace, the hub loaded from `source` with every harness.
    pub fn new_harness_project_from_schematic(
        &mut self,
        location: &Path,
        name: &str,
        source: &Path,
    ) -> Result<PathBuf, String> {
        // Read first: a source that does not load leaves no project behind.
        let read = self.read_hub_source(source)?;
        let folder = self.create_harness_project(
            location,
            name,
            &["Variant 1".to_string()],
            None,
            seized_core::harness_project::Flavour::Harness,
        )?;
        self.use_hub_source(read, hsu::everything())?;
        Ok(folder)
    }

    /// Takes the 3D view's click for the hub item being placed. `true` when taken.
    pub fn take_hub_place_click(&mut self) -> bool {
        if self.open_harness_document_id().is_none() {
            return false;
        }
        let Some(need) = self
            .harness_hub_window
            .as_ref()
            .and_then(|w| w.placing.as_ref())
            .map(|p| p.need)
        else {
            return false;
        };
        let Some(c) = self.view3d.clicked.take() else {
            return false;
        };
        let r = self
            .hub_given(need, &c)
            .and_then(|()| self.run_hub_placing());
        if let Some(w) = &mut self.harness_hub_window {
            w.message = r.err();
        }
        true
    }

    /// Adds what click `c` gives to what the item being placed needs.
    fn hub_given(&mut self, need: Need, c: &crate::viewport3d::Click) -> Result<(), String> {
        use crate::harness_points_ui::on_path;
        use seized_core::harness_merge::Spot;
        let given = match need {
            Need::Path(owner) => {
                let reach = self.view3d.reach();
                let under = self.harness_objects_under(c);
                let doc = self.project_doc()?;
                let on = under
                    .into_iter()
                    .filter(|id| owner.is_none_or(|o| o == *id))
                    .find_map(|id| match on_path(doc, id, c, reach)? {
                        Spot::Path { path, at } => Some((path, [at.x, at.y, at.z])),
                        Spot::Part { .. } => None,
                    })
                    .ok_or("Click on the path it goes on")?;
                Given {
                    at: Vec::new(),
                    on: Some(on),
                }
            }
            _ => {
                let aim = self
                    .harness_aim(c, None)
                    .ok_or("Nothing there to place on")?;
                Given::point(aim.placed(0.0))
            }
        };
        self.give_hub(given);
        Ok(())
    }

    fn give_hub(&mut self, given: Given) {
        if let Some(p) = self
            .harness_hub_window
            .as_mut()
            .and_then(|w| w.placing.as_mut())
        {
            p.given.at.extend(given.at);
            p.given.on = given.on.or(p.given.on);
        }
    }

    /// Ends placing from the hub. `true` when something waited.
    pub(crate) fn end_hub_placing(&mut self) -> bool {
        self.harness_hub_window
            .as_mut()
            .is_some_and(|w| w.placing.take().is_some())
    }
}

/// The type of a hub item, as the lists name it.
pub(crate) fn type_label(doc: &seized_core::object::Document, it: &Item) -> &'static str {
    match &it.kind {
        Kind::Strip(_) => "Terminal strip",
        _ => it.item_type(doc).map_or("", ItemType::label),
    }
}

/// The hub window (HWS-041) and those it opens.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut w) = state.harness_hub_window.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let mut ask: Option<Ask> = None;
    let read = hsu::progress(state, ctx, &i, &mut w);
    egui::Window::new(i.tr("Integration hub"))
        .id(egui::Id::unique("harness_hub"))
        .open(&mut open)
        .default_size([720.0, 520.0])
        .show(ctx, |ui| body(state, ui, &i, &mut w, &mut ask));
    hsu::window(state, ctx, &i, &mut w, &mut ask);
    crate::harness_hub_filter_ui::window(state, ctx, &i, &mut w, &mut ask);
    crate::harness_hub_export_ui::window(state, ctx, &i, &mut w, &mut ask);
    if !open {
        return;
    }
    state.harness_hub_window = Some(w);
    let r = match (read, ask) {
        (Some(r), _) => Some(r.and_then(|r| state.updated_hub(r))),
        (None, Some(a)) => Some(a(state)),
        (None, None) => None,
    };
    if let (Some(r), Some(w)) = (r, &mut state.harness_hub_window) {
        w.message = r.err();
    }
}

fn body(state: &AppState, ui: &mut egui::Ui, i: &I18n, w: &mut HubWindow, ask: &mut Option<Ask>) {
    project_section(state, ui, i, w, ask);
    if let Some(p) = &w.placing
        && let Some(key) = p.queue.front()
    {
        ui.horizontal(|ui| {
            let what = match p.need {
                Need::Path(_) => "Click on the path in the 3D view for",
                _ => "Click in the 3D view to place",
            };
            ui.label(format!("{} {key}", i.tr(what)));
            if ui.button(i.tr("Skip")).clicked() {
                *ask = Some(Box::new(|s: &mut AppState| {
                    if let Some(p) = s
                        .harness_hub_window
                        .as_mut()
                        .and_then(|w| w.placing.as_mut())
                    {
                        p.queue.pop_front();
                        p.given = Given::default();
                    }
                    s.run_hub_placing()
                }));
            }
            if ui.button(i.tr("Stop")).clicked() {
                *ask = Some(Box::new(|s: &mut AppState| {
                    s.end_hub_placing();
                    Ok(())
                }));
            }
        });
    }
    if let Some(m) = &w.message {
        ui.colored_label(ui.visuals().warn_fg_color, m);
    }
    ui.separator();
    let (Ok(doc), Some(document)) = (state.project_doc(), state.open_harness_document_id()) else {
        ui.label(i.tr("Open a workspace or workdesk to place parts"));
        return;
    };
    let items = w.items(state.harness_hub.as_ref(), doc, document);
    crate::harness_hub_filter_ui::bar(ui, i, (doc, document), w, ask);
    crate::harness_hub_tags_ui::settings(state, ui, i, &mut w.tags, ask);
    crate::harness_hub_tree_ui::tree(state, ui, i, (doc, document), &items, w, ask);
}

/// The Project section (HWS-041): Update, the source, Import project or Manage sources, and
/// the export.
fn project_section(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    w: &mut HubWindow,
    ask: &mut Option<Ask>,
) {
    let path = state.hub_path();
    let loaded = !path.is_empty();
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(loaded, egui::Button::new(i.tr("Update")))
            .clicked()
        {
            w.reading = Some(Reading::update(Path::new(&path)));
        }
        if loaded {
            ui.menu_button(i.tr("Manage sources"), |ui| {
                if ui.button(i.tr("Choose what is shown…")).clicked() {
                    w.sources = Some(Sources::again(state, &path));
                    w.reading = Some(Reading::choose(Path::new(&path)));
                    ui.close();
                }
                if ui.button(i.tr("Disconnect")).clicked() {
                    *ask = Some(Box::new(|s: &mut AppState| s.disconnect_harness_hub()));
                    ui.close();
                }
            });
        } else if ui.button(i.tr("Import project")).clicked() {
            w.sources = Some(Sources::default());
        }
        if ui.button(i.tr("Export to schematic")).clicked() {
            match state.harness_export_draft(false) {
                Ok(d) => w.export = Some(d),
                Err(e) => w.message = Some(e),
            }
        }
        let shown = if loaded { &path } else { i.tr("No source") };
        ui.add(egui::Label::new(shown).truncate())
            .on_hover_text(shown);
    });
}

/// Registers the hub's actions.
pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError, Param, RESULT};
    const FROM: &[Param] = &[
        Param::required("Location", "The folder the project folder is created in"),
        Param::required("Name", "The project's name and folder"),
        Param::required("From", "The schematic project or harness exchange file"),
    ];
    r.register(
        ActionDef::new(
            "harness.hub",
            "Integration hub",
            "Show the schematic data of the harness project and place it",
        ),
        |s: &mut AppState, _| {
            if !s.is_harness_project() {
                return Err(ActionError::Failed("Open a harness project first".into()));
            }
            // A stored source loads with the panel.
            if s.harness_hub.is_none() {
                let _ = s.update_harness_hub();
            }
            s.harness_hub_window.get_or_insert_with(Default::default);
            Ok(())
        },
    );
    r.register(
        ActionDef::new(
            "harness.project_from_schematic",
            "New harness project from schematic",
            "Create a harness project with the schematic's harness data in its hub",
        )
        .params(FROM),
        |s: &mut AppState, ctx| {
            let get = |k: &str| ctx.get(k).unwrap_or("").to_string();
            let (location, name, from) = (get("Location"), get("Name"), get("From"));
            if from.is_empty() {
                return Err(ActionError::Failed("From names no schematic".into()));
            }
            let folder = s
                .new_harness_project_from_schematic(Path::new(&location), &name, Path::new(&from))
                .map_err(ActionError::Failed)?;
            ctx.set(RESULT, folder.display().to_string());
            Ok(())
        },
    );
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use seized_core::harness_exchange as hx;
    use seized_core::harness_hub::State;
    use seized_core::harness_navigator::At;

    impl AppState {
        /// Import project: loads `path` as the hub's source with `filter`.
        pub(crate) fn load_harness_hub(
            &mut self,
            path: &Path,
            filter: Filter,
        ) -> Result<(), String> {
            let read = self.read_hub_source(path)?;
            self.use_hub_source(read, filter)
        }

        /// Place on hub item `key`, and a click at `at`: what was placed.
        pub(crate) fn place_from_hub(&mut self, key: &str, at: At) -> Result<ObjectId, String> {
            self.hub_place(&[key.to_string()], false)?;
            self.give_hub(Given::point(at));
            self.run_hub_placing()?;
            Ok(self.selection3d[0])
        }
    }
    use crate::actions::tests::test_state;
    use seized_core::harness_exchange::{FileConnection, FileEnd, FileFunction};
    use seized_core::harness_project as hpj;

    fn source() -> hx::File {
        let plug = |dt: &str| FileFunction {
            dt: dt.into(),
            wire_harness_name: "H1".into(),
            classification: ["electrical_engineering", "plugs", "general"].map(String::from),
            points: vec!["1".into(), "2".into(), "3".into()],
            ..FileFunction::default()
        };
        let conn = |p: &str| FileConnection {
            source: FileEnd::new("=A-X1", p),
            target: FileEnd::new("=A-X2", p),
            wire_harness_name: "H1".into(),
            ..FileConnection::default()
        };
        hx::File {
            source: "Machine".into(),
            functions: vec![plug("=A-X1"), plug("=A-X2")],
            connections: vec![conn("1"), conn("2"), conn("3")],
            ..hx::File::default()
        }
    }

    #[test]
    fn a_changed_source_part_shows_replace_and_replace_resolves_it() {
        // T10.58 AC.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let lib = s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        s.create_harness_project(
            &tmp.path().join("work"),
            "Car",
            &["A".to_string()],
            Some(&lib.display().to_string()),
            hpj::Flavour::Harness,
        )
        .unwrap();
        crate::harness_place_ui::tests::library_connector(&mut s, "C-1");
        crate::harness_place_ui::tests::library_connector(&mut s, "C-2");
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        let mut file = source();
        file.functions.truncate(1);
        file.connections.clear();
        file.functions[0].part = "C-1".into();
        let path = tmp.path().join("h.json");
        std::fs::write(&path, file.write()).unwrap();
        let all = Filter {
            all: true,
            unassigned: true,
            ..Filter::default()
        };
        s.load_harness_hub(&path, all).unwrap();
        s.place_from_hub("=A-X1", At::Free([0.0; 3])).unwrap();
        assert_eq!(s.harness_hub_items()[0].state, State::Placed);
        // The source's part changes; after Update the item offers Replace.
        file.functions[0].part = "C-2".into();
        std::fs::write(&path, file.write()).unwrap();
        s.update_harness_hub().unwrap();
        let it = s.harness_hub_items()[0].clone();
        assert_eq!(it.state, State::PartMismatch);
        assert_eq!(hv::actions(&it), [hv::Action::Replace]);
        let marks = hv::Marks::default();
        assert_eq!(hv::style(&marks, &it).colour, hv::Colour::Yellow);
        let key = [it.key.clone()];
        s.hub_item_action(&key, hv::Action::Replace).unwrap();
        assert_eq!(s.harness_hub_items()[0].state, State::Placed);
        // A filter on harness H1 shows it; one on H2 does not.
        let f = |h: &str| hv::HubFilter {
            name: h.into(),
            conditions: vec![hv::Condition::new(
                hv::Join::And,
                hv::Criterion::WireHarness,
                hv::Operator::Is,
                h,
            )],
        };
        s.set_hub_filters(&[f("H1"), f("H2")]).unwrap();
        s.activate_hub_filter("H2").unwrap();
        let doc = s.project_doc().unwrap();
        let active = hv::active(doc, ws).unwrap();
        assert!(!active.admits(doc, &s.harness_hub_items()[0]));
        s.set_hub_excluded(&key, true).unwrap();
        let marks = hv::Marks::of(s.project_doc().unwrap(), ws, &s.harness_hub_items());
        assert!(marks.leave_out(&it.key));
    }

    #[test]
    fn an_exchange_file_needs_the_harness_module_only() {
        // HWS-044 AC as amended by D3: nothing is asked for and no other module is needed.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let policy = s.config.root.join("modules.toml");
        std::fs::create_dir_all(&s.config.root).unwrap();
        let import = |s: &mut AppState, name: &str| {
            let file = tmp.path().join("h1.json");
            std::fs::write(&file, source().write()).unwrap();
            let mut c = seized_core::action::ActionContext::new();
            c.set("Location", tmp.path().display().to_string());
            c.set("Name", name);
            c.set("From", file.display().to_string());
            s.run_action(None, "harness.project_from_schematic", &mut c)
        };
        std::fs::write(&policy, "enabled = [\"harness\"]").unwrap();
        s.begin_seats(&Default::default());
        import(&mut s, "Car").unwrap();
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        assert_eq!(s.harness_hub_items().len(), 5);
        assert!(s.seats.tool.is_none() && s.dialog.is_none());
        std::fs::write(&policy, "enabled = [\"panel3d\"]").unwrap();
        s.begin_seats(&Default::default());
        let e = import(&mut s, "Bus").unwrap_err();
        assert!(e.to_string().contains("Wire harness design"), "{e}");
    }

    #[test]
    fn a_project_from_an_exchange_file_places_plugs_and_wires() {
        // T10.10 AC: the hub lists H1; placing both plugs places three wires; a change to
        // the source shows after Update.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let file = tmp.path().join("h1.json");
        std::fs::write(&file, source().write()).unwrap();
        let folder = s
            .new_harness_project_from_schematic(&tmp.path().join("work"), "Car", &file)
            .unwrap();
        assert!(folder.is_dir());
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        let items = s.harness_hub_items();
        assert!(items.iter().all(|i| i.harness == "H1"));
        assert_eq!(items.len(), 5);
        s.place_from_hub("=A-X1", At::Free([0.0; 3])).unwrap();
        s.place_from_hub("=A-X2", At::Free([200.0, 0.0, 0.0]))
            .unwrap();
        let items = s.harness_hub_items();
        assert_eq!(
            items.iter().filter(|i| i.state == State::Placed).count(),
            5,
            "{items:?}"
        );
        // A connection removed from the schematic shows after Update.
        let mut changed = source();
        changed.connections.pop();
        std::fs::write(&file, changed.write()).unwrap();
        assert_eq!(
            s.harness_hub_items()
                .iter()
                .filter(|i| i.state == State::DeletedInSource)
                .count(),
            0
        );
        s.update_harness_hub().unwrap();
        assert_eq!(
            s.harness_hub_items()
                .iter()
                .filter(|i| i.state == State::DeletedInSource)
                .count(),
            1
        );
        // Disconnect forgets it.
        s.disconnect_harness_hub().unwrap();
        assert!(s.harness_hub_items().is_empty());
        assert!(s.update_harness_hub().is_err());
    }

    #[test]
    fn placed_hub_parts_export_back_to_the_schematic_with_lengths() {
        // T10.59 AC: what came from the hub is preselected; the export writes it with the
        // wires' lengths, and the file reads back as a hub source.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let file = tmp.path().join("h1.json");
        std::fs::write(&file, source().write()).unwrap();
        s.new_harness_project_from_schematic(&tmp.path().join("work"), "Car", &file)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        s.place_from_hub("=A-X1", At::Free([0.0; 3])).unwrap();
        s.place_from_hub("=A-X2", At::Free([200.0, 0.0, 0.0]))
            .unwrap();
        // The plugs are rapid prototypes (the source names no stored part): offered only
        // when asked.
        // Harness H1 goes with them.
        assert_eq!(s.harness_export_draft(false).unwrap().selected.len(), 4);
        let d = s.harness_export_draft(true).unwrap();
        assert_eq!(d.selected.len(), 6);
        let out = tmp.path().join("back.json");
        assert_eq!(s.export_harness_to_schematic(&out, &d).unwrap().len(), 1);
        let back = s.read_hub_source(&out).unwrap().source;
        assert_eq!((back.functions.len(), back.connections.len()), (2, 3));
        assert!(back.connections.iter().all(|c| {
            c.properties
                .get(seized_core::connection_data::LENGTH_KEY)
                .is_some_and(|l| l.parse::<f64>().is_ok_and(|l| l > 0.0))
        }));
    }

    #[test]
    fn a_schematic_project_is_read_directly() {
        // T10.10 AC: a schematic project with harness H1 (two plugs, three connections)
        // gives a harness project whose hub lists H1.
        const PLUG: &str = "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general";
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "Machine").unwrap();
        let c = s.completion();
        let p = s.project.as_mut().unwrap();
        for dt in ["X1", "X2"] {
            let tag = vec![(seized_core::identifier::Block::Device, dt.to_string())];
            let (_, mut ch) =
                seized_core::function::create(&p.session.doc, p.root, PLUG, &tag, &c).unwrap();
            if let Some(seized_core::command::Change::Insert(o)) = ch.first_mut() {
                for (n, d) in ["1", "2"].iter().enumerate() {
                    o.props.insert_raw(
                        seized_core::symbol::POINT_DESIGNATION,
                        n as u16 + 1,
                        Value::Text((*d).into()),
                    );
                }
                o.props.insert_raw(
                    seized_core::harness::Kind::Harness.name_key(),
                    0,
                    Value::Text("H1".into()),
                );
            }
            p.session.commit("plug", ch).unwrap();
        }
        let schematic = p.path.clone();
        // Three connections of H1, imported through the harness synchronisation (T7.22).
        let conn = |a: &str, b: &str| FileConnection {
            source: FileEnd::new("-X1", a),
            target: FileEnd::new("-X2", b),
            wire_harness_name: "H1".into(),
            ..FileConnection::default()
        };
        let wires = tmp.path().join("wires.json");
        // The plugs come along unchanged, so the synchronisation leaves them as they are.
        let plug = |dt: &str| FileFunction {
            dt: dt.into(),
            wire_harness_name: "H1".into(),
            ..FileFunction::default()
        };
        let f = hx::File {
            functions: vec![plug("-X1"), plug("-X2")],
            connections: vec![conn("1", "1"), conn("2", "2"), conn("1", "2")],
            ..hx::File::default()
        };
        std::fs::write(&wires, f.write()).unwrap();
        assert_eq!(s.open_harness_import(&wires).unwrap(), 5);
        s.apply_harness_sync().unwrap();
        let read = s.read_hub_source(&schematic).unwrap().source;
        assert_eq!(read.functions.len(), 2, "{read:?}");
        assert_eq!(read.connections.len(), 3);
        assert_eq!(
            read.functions[0].file.points,
            vec!["1".to_string(), "2".to_string()]
        );
        s.new_harness_project_from_schematic(&tmp.path().join("work"), "Car", &schematic)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        let items = s.harness_hub_items();
        assert_eq!(items.len(), 5);
        assert!(items.iter().all(|i| i.harness == "H1"));
    }

    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    type Shown = Harness<'static, crate::actions::tests::Checked>;

    /// A harness project in `dir` with its workspace open and the hub's window over it.
    fn hub(dir: &Path) -> Shown {
        let mut s = test_state(dir);
        s.create_harness_project(
            &dir.join("work"),
            "Car",
            &["A".to_string()],
            None,
            hpj::Flavour::Harness,
        )
        .unwrap();
        let doc = s.project_doc().unwrap();
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        s.harness_hub_window = Some(HubWindow::default());
        let mut h = Harness::builder()
            .with_size([1600.0, 1100.0])
            .build_ui_state(
                |ui: &mut egui::Ui, s: &mut crate::actions::tests::Checked| window(s, ui.ctx()),
                s,
            );
        h.run_steps(4);
        h
    }

    fn press(h: &mut Shown, label: &str) {
        h.get_by_label(label).click();
        h.run_steps(8);
    }

    fn fill(h: &mut Shown, label: &str, text: &str) {
        h.get_by_label(label).focus();
        h.run_steps(2);
        h.get_by_label(label).type_text(text);
        h.run_steps(4);
    }

    /// Import project with file `path`, as the user goes through it.
    fn import(h: &mut Shown, path: &Path) {
        press(h, "Import project");
        fill(h, "Project or exchange file", &path.display().to_string());
        press(h, "Use rapid prototype parts");
        press(h, "Continue");
        press(h, "All wire harnesses and cable units");
        press(h, "Finish");
    }

    /// A click in the 3D view at `x`, 0.
    fn click(h: &mut Shown, x: f64) -> bool {
        use seized_geom::view3d::v3;
        let s = h.state_mut();
        s.view3d.clicked = Some(crate::viewport3d::Click {
            origin: v3(x, 0.0, 100.0),
            dir: v3(0.0, 0.0, -1.0),
            ctrl: false,
            alt: false,
            shift: false,
            screen: egui::Pos2::ZERO,
        });
        let taken = s.take_hub_place_click();
        h.run_steps(2);
        taken
    }

    #[test]
    fn a_harness_is_imported_and_placed_with_two_clicks_in_the_view() {
        // HWS-041, HWS-043, HWS-047.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = hub(tmp.path());
        let file = tmp.path().join("h1.json");
        std::fs::write(&file, source().write()).unwrap();
        import(&mut h, &file);
        assert!(h.query_by_label("=A-X1").is_some());
        // Under the harness, one Place all places everything.
        press(&mut h, "Structured");
        h.get_all_by_label("Place all").next().unwrap().click();
        h.run_steps(4);
        assert!(h.state_mut().hub_placing());
        assert!(click(&mut h, 0.0));
        assert!(h.state_mut().hub_placing(), "the other plug waits");
        assert!(click(&mut h, 200.0));
        let items = h.state_mut().harness_hub_items();
        assert!(items.iter().all(|i| i.state == State::Placed), "{items:?}");
        assert!(!h.state_mut().hub_placing());
        // The second click was one step for Undo: a plug and three wires.
        h.state_mut().undo(1).unwrap();
        let placed = |s: &AppState| {
            s.harness_hub_items()
                .iter()
                .filter(|i| i.object.is_some())
                .count()
        };
        assert_eq!(placed(h.state()), 1);
        // The source's change shows after Update.
        let mut more = source();
        more.functions[1].dt = "=A-X9".into();
        std::fs::write(&file, more.write()).unwrap();
        press(&mut h, "Update");
        h.run_steps(8);
        assert!(h.query_by_label("=A-X9").is_some());
    }

    #[test]
    fn a_filter_is_made_in_the_editor_switched_off_and_deleted() {
        // HWS-042.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = hub(tmp.path());
        let file = tmp.path().join("h1.json");
        let mut f = source();
        f.functions[1].wire_harness_name.clear();
        f.connections.clear();
        std::fs::write(&file, f.write()).unwrap();
        press(&mut h, "Import project");
        fill(
            &mut h,
            "Project or exchange file",
            &file.display().to_string(),
        );
        press(&mut h, "Continue");
        press(&mut h, "All wire harnesses and cable units");
        press(
            &mut h,
            "Include objects not assigned to a wire harness or cable unit",
        );
        press(&mut h, "Finish");
        assert!(h.query_by_label("=A-X2").is_some());
        press(&mut h, "Filter editor");
        press(&mut h, "Add condition");
        press(&mut h, "Use without saving");
        assert!(h.query_by_label("=A-X2").is_none(), "in no harness");
        assert!(h.query_by_label("=A-X1").is_some());
        fill(&mut h, "Name", "In a harness");
        press(&mut h, "Save");
        let active = |h: &Shown| {
            let s = h.state();
            let d = s.open_harness_document_id().unwrap();
            hv::active(s.project_doc().unwrap(), d).map(|f| f.name)
        };
        assert_eq!(active(&h).as_deref(), Some("In a harness"));
        press(&mut h, "Filter");
        assert_eq!(active(&h), None);
        assert!(h.query_by_label("=A-X2").is_some());
        press(&mut h, "Filter");
        assert_eq!(active(&h).as_deref(), Some("In a harness"));
        press(&mut h, "Delete");
        assert_eq!(active(&h), None);
        let names = hv::filters(h.state().project_doc().unwrap());
        assert!(names.iter().all(|f| f.name != "In a harness"));
    }

    #[test]
    fn the_export_writes_what_is_ticked_and_keeps_the_choice() {
        // HWS-049 acceptance: exported with A selected and B not, A ends with the flag on, B
        // off.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = hub(tmp.path());
        let file = tmp.path().join("h1.json");
        std::fs::write(&file, source().write()).unwrap();
        import(&mut h, &file);
        let s = h.state_mut();
        s.place_from_hub("=A-X1", At::Free([0.0; 3])).unwrap();
        s.place_from_hub("=A-X2", At::Free([200.0, 0.0, 0.0]))
            .unwrap();
        press(&mut h, "Export to schematic");
        press(&mut h, "Export rapid prototype parts");
        let ticked = |h: &Shown| {
            let w = h.state().harness_hub_window.as_ref().unwrap();
            w.export.as_ref().unwrap().selected.len()
        };
        assert_eq!(ticked(&h), 6);
        let boxes = h
            .get_all_by_role_and_label(egui::accesskit::Role::CheckBox, "=A-X2")
            .next()
            .unwrap();
        boxes.click();
        h.run_steps(4);
        assert_eq!(ticked(&h), 5);
        press(&mut h, "Continue");
        let out = tmp.path().join("back.json");
        fill(&mut h, "Exchange file", &out.display().to_string());
        press(&mut h, "Export");
        assert!(h.query_by_label("Close").is_some(), "the results show");
        let back = hx::File::read(&std::fs::read_to_string(&out).unwrap()).unwrap();
        assert_eq!(back.functions.len(), 1);
        assert!(back.connections.is_empty(), "each needs both plugs");
        let doc = h.state().project_doc().unwrap();
        let flag = |name: &str| {
            let o = doc
                .iter()
                .find(|o| hh::source_key(o) == name)
                .expect("placed");
            hse::exported(doc, o)
        };
        assert!(flag("=A-X1"));
        assert!(!flag("=A-X2"));
    }
}
