//! The integration hub panel (T10.10, ADR-0157; spec HWS-041, HWS-045, HWS-047): the
//! source (a Seized Schematic project read-only, or a harness exchange file), Update,
//! Manage sources with the data filter, Disconnect, the items by harness with their states,
//! placing from the hub with Auto place connections, and "New harness project from
//! schematic", and the export to the schematic (T10.59; HWS-046, HWS-049): adoption of
//! library parts named with a source device tag on Update, and the selection written to an
//! exchange file with the wires' lengths.

use std::collections::BTreeSet;
use std::path::Path;

use eframe::egui;
use seized_core::harness_exchange as hx;
use seized_core::harness_hub::{self as hh, Filter, Item, Kind, State};
use seized_core::harness_hub_views as hv;
use seized_core::harness_navigator::At;
use seized_core::harness_schematic_export as hse;
use seized_core::object::ObjectId;
use seized_core::value::Value;
use seized_store::project_file::{self, OpenMode};

use crate::state::AppState;

/// The loaded source.
#[derive(Debug, Clone, PartialEq)]
pub struct Hub {
    pub file: hx::File,
    pub filter: Filter,
}

/// The hub window's own state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HubWindow {
    /// The source typed in Manage sources.
    pub source: String,
    pub managing: bool,
    pub filter: Filter,
    /// The item Place armed: the next click in the 3D view places it.
    pub placing: Option<String>,
    pub message: Option<String>,
    /// HWS-043: the view; HWS-042: the filter editor and the filter being edited.
    pub view: hv::View,
    pub editing: bool,
    pub draft: hv::HubFilter,
    /// HWS-049: the export dialog while open.
    pub export: Option<ExportDraft>,
    /// HWS-051: the panel layout import while open.
    pub panel: Option<crate::harness_panel_layout_ui::ImportDraft>,
    /// HDOC-071: the property tags.
    pub tags: crate::harness_hub_tags_ui::Tags,
}

/// The export to schematic dialog (HWS-049).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ExportDraft {
    pub selected: BTreeSet<ObjectId>,
    pub prototypes: bool,
    pub save: bool,
    pub path: String,
}

/// Whether `path` names an exchange file rather than a project.
fn is_file(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("json"))
}

impl AppState {
    /// Reads hub source `path` (ADR-0157): an exchange file as it is, a schematic project
    /// opened read-only and exported in memory.
    pub fn read_hub_source(&self, path: &Path) -> Result<hx::File, String> {
        let mut file = self.whole_hub_source(path)?;
        if !self
            .settings
            .bool(seized_core::harness_project_prefs::UNCONNECTED_PINS_SETTING)
        {
            seized_core::harness_hub_tags::connected_only(&mut file);
        }
        Ok(file)
    }

    fn whole_hub_source(&self, path: &Path) -> Result<hx::File, String> {
        if is_file(path) {
            let text =
                std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
            return hx::File::read(&text);
        }
        let (source, settings) = self.open_source_project(path)?;
        let fmt = seized_core::value::DisplayFormat::from_settings(&settings, self.lang.clone());
        let ctx = seized_core::derived::Context::new(&source.session.doc, &settings, fmt);
        Ok(hx::export(&ctx, &[], true, &source.name()))
    }

    /// Schematic project `path` opened read-only (ADR-0157), with its settings over the
    /// application's.
    pub(crate) fn open_source_project(
        &self,
        path: &Path,
    ) -> Result<(project_file::OpenProject, seized_core::settings::Settings), String> {
        let source = project_file::open(path, OpenMode::ReadOnly, self.env.as_ref())
            .map_err(|e| format!("{}: {e}", path.display()))?;
        let mut settings = self.settings.clone();
        let db =
            seized_store::ProjectDb::open(&source.db_path(), true).map_err(|e| e.to_string())?;
        seized_store::settings_store::load_project_layer(&mut settings, &db);
        Ok((source, settings))
    }

    fn hub_root(&self) -> Result<ObjectId, String> {
        let doc = &self.session().ok_or("No project is open")?.doc;
        doc.of_class(seized_core::props::class::PROJECT)
            .next()
            .map(|o| o.id)
            .ok_or_else(|| "No project".into())
    }

    /// Import project (HWS-041): loads `path` as the hub's source with `filter`, and keeps
    /// both on the project.
    pub fn load_harness_hub(&mut self, path: &Path, filter: Filter) -> Result<(), String> {
        if !self.is_harness_project() {
            return Err("Open a harness project first".into());
        }
        let file = self.read_hub_source(path)?;
        let root = self.hub_root()?;
        let kind = if is_file(path) { "file" } else { "project" };
        let changes = vec![
            seized_core::command::Change::set(
                root,
                hh::SOURCE_KEY,
                Value::Text(path.display().to_string()),
            ),
            seized_core::command::Change::set(root, hh::SOURCE_KIND_KEY, Value::Text(kind.into())),
            seized_core::command::Change::set(root, hh::FILTER_KEY, Value::Text(filter.to_text())),
        ];
        self.harness_project_commit("Import project", changes)?;
        self.adopt_hub_parts(&file)?;
        self.harness_hub = Some(Hub { file, filter });
        Ok(())
    }

    /// Update (HWS-041): reloads the stored source.
    pub fn update_harness_hub(&mut self) -> Result<(), String> {
        let doc = &self.session().ok_or("No project is open")?.doc;
        let root = self.hub_root()?;
        let o = doc.get(root).ok_or("No project")?;
        let source = o.text(hh::SOURCE_KEY).to_string();
        if source.is_empty() {
            return Err("No source is loaded".into());
        }
        let filter = Filter::from_text(o.text(hh::FILTER_KEY));
        let file = self.read_hub_source(Path::new(&source))?;
        self.adopt_hub_parts(&file)?;
        self.harness_hub = Some(Hub { file, filter });
        Ok(())
    }

    /// HWS-046: library parts of the open document already named with a full device tag
    /// of `file` count as placed from it.
    fn adopt_hub_parts(&mut self, file: &hx::File) -> Result<(), String> {
        let Some(document) = self.open_harness_document_id() else {
            return Ok(());
        };
        let cs = hse::adopt(self.project_doc()?, document, file);
        if !cs.is_empty() {
            self.harness_project_commit("Adopt placed parts", cs)?;
        }
        Ok(())
    }

    /// The export dialog's start (HWS-049): the open document's candidates, preselected by
    /// their Export to schematic flag.
    pub fn harness_export_draft(&self, prototypes: bool) -> Result<ExportDraft, String> {
        let doc = self.project_doc()?;
        let document = self
            .open_harness_document_id()
            .ok_or("Open a workspace or workdesk first")?;
        let selected = hse::candidates(doc, document, prototypes)
            .into_iter()
            .filter(|c| doc.get(*c).is_some_and(hse::exported))
            .collect();
        Ok(ExportDraft {
            selected,
            prototypes,
            save: true,
            path: String::new(),
        })
    }

    /// Export to schematic (HWS-049): writes the selection to exchange file `path` and,
    /// with save, the selection into the flags. Returns the functions and connections
    /// written.
    pub fn export_harness_to_schematic(
        &mut self,
        path: &Path,
        d: &ExportDraft,
    ) -> Result<(usize, usize), String> {
        let doc = self.project_doc()?;
        let document = self
            .open_harness_document_id()
            .ok_or("Open a workspace or workdesk first")?;
        let source = self.project.as_ref().map(|p| p.name()).unwrap_or_default();
        let selected: Vec<ObjectId> = d.selected.iter().copied().collect();
        let (file, cs) = hse::export(doc, document, &source, &selected, d.prototypes, d.save);
        std::fs::write(path, file.write()).map_err(|e| format!("{}: {e}", path.display()))?;
        if !cs.is_empty() {
            self.harness_project_commit("Export to schematic", cs)?;
        }
        Ok((file.functions.len(), file.connections.len()))
    }

    /// Disconnect (HWS-041): forgets the source.
    pub fn disconnect_harness_hub(&mut self) -> Result<(), String> {
        let root = self.hub_root()?;
        let changes = [hh::SOURCE_KEY, hh::SOURCE_KIND_KEY, hh::FILTER_KEY]
            .map(|k| seized_core::command::Change::SetProp {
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
        let (Some(hub), Some(document), Some(s)) = (
            self.harness_hub.as_ref(),
            self.open_harness_document_id(),
            self.session(),
        ) else {
            return Vec::new();
        };
        hh::items(&hub.file, &hub.filter, &s.doc, document)
    }

    /// The document's hub filters, `active` the one in use (HWS-042).
    pub fn set_hub_filters(
        &mut self,
        filters: &[hv::HubFilter],
        active: &str,
    ) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let cs = hv::set_filters(document, filters, active)?;
        self.harness_project_commit("Hub filters", cs)
    }

    /// Exclude or Include (HWS-043) hub items `keys`.
    pub fn set_hub_excluded(&mut self, keys: &[String], on: bool) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let c = hv::set_excluded(self.project_doc()?, document, keys, on);
        self.harness_project_commit(if on { "Exclude" } else { "Include" }, vec![c])
    }

    /// Mark for deletion or Unmark (HWS-043) hub item `key`.
    pub fn set_hub_marked(&mut self, key: &str, on: bool) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let items = self.harness_hub_items();
        let it = items.iter().find(|i| i.key == key).ok_or("No such item")?;
        let c = hv::set_marked(self.project_doc()?, document, &[it], on)?;
        self.harness_project_commit(if on { "Mark for deletion" } else { "Unmark" }, vec![c])
    }

    /// An item action (HWS-043) on hub item `key`: Replace (the source's part, stored from
    /// the open library first), Reconnect or Delete.
    pub fn hub_item_action(&mut self, key: &str, a: hv::Action) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let items = self.harness_hub_items();
        let it = items
            .iter()
            .find(|i| i.key == key)
            .ok_or("No such item")?
            .clone();
        let cs = match a {
            hv::Action::Place => return Err("Place it in the 3D view".into()),
            hv::Action::Replace => {
                if let (Kind::Function(f), Ok(library)) = (&it.kind, self.library_doc()) {
                    let stored = seized_core::part_reference::store_parts(
                        self.project_doc()?,
                        library,
                        &[(f.part.clone(), f.variant.clone())],
                    )?;
                    if !stored.is_empty() {
                        self.harness_project_commit("Store part", stored)?;
                    }
                }
                hv::replace(self.project_doc()?, &it)?
            }
            hv::Action::Reconnect => hv::reconnect(self.project_doc()?, document, &it)?,
            hv::Action::Delete => {
                let id = it.object.ok_or("The item is not placed")?;
                seized_core::harness_delete::delete(self.project_doc()?, document, &[id])
            }
        };
        self.harness_project_commit_system(a.label(), cs)
    }

    /// Places hub function `key` at `at` (HWS-047): its library part from the open harness
    /// library, else a rapid prototype when the filter allows; then, with Auto place
    /// connections on, the wires whose ends are both placed.
    pub fn place_from_hub(&mut self, key: &str, at: At) -> Result<ObjectId, String> {
        let document = self.required_harness_document()?;
        let hub = self.harness_hub.as_ref().ok_or("No source is loaded")?;
        let prototypes = hub.filter.prototypes;
        let f = hub
            .file
            .functions
            .iter()
            .find(|f| f.dt == key)
            .cloned()
            .ok_or("The source has no such function")?;
        let t = hh::function_type(&f)
            .ok_or_else(|| format!("{}: its product group has no harness counterpart", f.dt))?;
        let project = &self.session().ok_or("No project is open")?.doc;
        let library_part = self.harness_library.as_ref().and_then(|l| {
            l.db.session
                .doc
                .of_class(seized_core::parts::CLASS)
                .find(|o| {
                    !f.part.is_empty()
                        && seized_core::parts::Part(o).number() == f.part
                        && seized_core::parts::Part(o).variant() == f.variant
                })
                .cloned()
        });
        let (mut changes, part) = match library_part {
            Some(p) => {
                let lib = &self
                    .harness_library
                    .as_ref()
                    .expect("checked")
                    .db
                    .session
                    .doc;
                let cs = seized_core::part_reference::store_parts(
                    project,
                    lib,
                    &[(f.part.clone(), f.variant.clone())],
                )?;
                (cs, p)
            }
            None if prototypes => {
                let cs = hh::prototype(project, &f, t)?;
                let made = cs
                    .iter()
                    .find_map(|c| match c {
                        seized_core::command::Change::Insert(o)
                            if o.class == seized_core::parts::CLASS =>
                        {
                            Some(o.clone())
                        }
                        _ => None,
                    })
                    .or_else(|| {
                        seized_core::part_reference::stored(
                            project,
                            &hh::prototype_number(&f.dt),
                            "",
                        )
                        .cloned()
                    })
                    .ok_or("The rapid prototype could not be made")?;
                (cs, made)
            }
            None => {
                return Err(format!(
                    "{}: the library has no part {}; use rapid prototype parts",
                    f.dt, f.part
                ));
            }
        };
        let (id, placed) = hh::place_function(project, document, &f, &part, at)?;
        changes.extend(placed);
        self.harness_project_commit("Place from hub", changes)?;
        let doc = &self.session().ok_or("No project is open")?.doc;
        if hh::auto_place_on(doc, document) {
            let wires = hh::auto_place(doc, document, &self.harness_hub_items());
            if !wires.is_empty() {
                self.harness_project_commit("Auto place connections", wires)?;
            }
        }
        self.selection3d = vec![id];
        Ok(id)
    }

    /// "New harness project from schematic" (HWS-047, HWS-050): the harness project with one
    /// variant and its workspace, the hub loaded from `source` with every harness.
    pub fn new_harness_project_from_schematic(
        &mut self,
        location: &Path,
        name: &str,
        source: &Path,
    ) -> Result<std::path::PathBuf, String> {
        // Read first: a source that does not load leaves no project behind.
        let file = self.read_hub_source(source)?;
        let folder = self.create_harness_project(
            location,
            name,
            &["Variant 1".to_string()],
            None,
            seized_core::harness_project::Flavour::Harness,
        )?;
        let filter = Filter {
            all: true,
            unassigned: true,
            direct: true,
            prototypes: true,
            ..Filter::default()
        };
        self.load_harness_hub(source, filter)?;
        if let Some(h) = &mut self.harness_hub {
            h.file = file;
        }
        Ok(folder)
    }

    /// Takes the 3D view's click for an armed hub item. `true` when taken.
    pub fn take_hub_place_click(&mut self) -> bool {
        if self.open_harness_document_id().is_none() {
            return false;
        }
        let Some(key) = self
            .harness_hub_window
            .as_ref()
            .and_then(|w| w.placing.clone())
        else {
            return false;
        };
        let Some(c) = self.view3d.clicked.take() else {
            return false;
        };
        let r = match self.harness_aim(&c, None) {
            Some(aim) => self.place_from_hub(&key, aim.placed(0.0)).map(drop),
            None => Err("Nothing there to place on".into()),
        };
        if let Some(w) = &mut self.harness_hub_window {
            w.placing = None;
            w.message = r.err();
        }
        true
    }
}

fn state_text(s: State) -> &'static str {
    s.label()
}

/// The hub window (HWS-041).
/// The filter editor (HWS-042): the filter's name and its conditions, each joined to the
/// ones before by And or Or.
fn filter_editor(ui: &mut egui::Ui, i: &crate::i18n::I18n, f: &mut hv::HubFilter) {
    ui.horizontal(|ui| {
        ui.label(i.tr("Name"));
        ui.text_edit_singleline(&mut f.name);
    });
    let mut gone: Option<usize> = None;
    for (k, c) in f.conditions.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            if k > 0 {
                ui.radio_value(&mut c.join, hv::Join::And, i.tr("And"));
                ui.radio_value(&mut c.join, hv::Join::Or, i.tr("Or"));
            }
            egui::ComboBox::from_id_salt(("hub_criterion", k))
                .selected_text(i.tr(&format!("{:?}", c.criterion)))
                .show_ui(ui, |ui| {
                    for x in [
                        hv::Criterion::State,
                        hv::Criterion::WireHarness,
                        hv::Criterion::CableUnit,
                        hv::Criterion::LayoutSpace,
                        hv::Criterion::Kind,
                    ] {
                        ui.selectable_value(&mut c.criterion, x, i.tr(&format!("{x:?}")));
                    }
                })
                .response
                .accessible_name(i.tr("Criterion"));
            egui::ComboBox::from_id_salt(("hub_operator", k))
                .selected_text(i.tr(&format!("{:?}", c.operator)))
                .show_ui(ui, |ui| {
                    for x in [
                        hv::Operator::Is,
                        hv::Operator::IsNot,
                        hv::Operator::IsBlank,
                        hv::Operator::IsNotBlank,
                    ] {
                        ui.selectable_value(&mut c.operator, x, i.tr(&format!("{x:?}")));
                    }
                })
                .response
                .accessible_name(i.tr("Operator"));
            if matches!(c.operator, hv::Operator::Is | hv::Operator::IsNot) {
                ui.add(egui::TextEdit::singleline(&mut c.value).desired_width(90.0));
            }
            if ui.small_button(i.tr("Remove")).clicked() {
                gone = Some(k);
            }
        });
    }
    if let Some(k) = gone {
        f.conditions.remove(k);
    }
    if ui.small_button(i.tr("Add condition")).clicked() {
        f.conditions.push(hv::Condition {
            join: hv::Join::And,
            criterion: hv::Criterion::WireHarness,
            operator: hv::Operator::IsNotBlank,
            value: String::new(),
        });
    }
}

pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut w) = state.harness_hub_window.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let mut ask: Option<crate::harness_library_ui::Ask> = None;
    let items = state.harness_hub_items();
    let (harnesses, units) = state
        .harness_hub
        .as_ref()
        .map(|h| hh::groups(&h.file))
        .unwrap_or_default();
    let source = state
        .session()
        .and_then(|s| {
            s.doc
                .of_class(seized_core::props::class::PROJECT)
                .next()
                .map(|o| o.text(hh::SOURCE_KEY).to_string())
        })
        .unwrap_or_default();
    egui::Window::new(i.tr("Integration hub"))
        .id(egui::Id::unique("harness_hub"))
        .open(&mut open)
        .default_width(420.0)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(!source.is_empty(), egui::Button::new(i.tr("Update")))
                    .clicked()
                {
                    ask = Some(Box::new(|s: &mut AppState| s.update_harness_hub()));
                }
                ui.label(if source.is_empty() {
                    i.tr("No source").to_string()
                } else {
                    source.clone()
                });
            });
            ui.horizontal(|ui| {
                let label = if source.is_empty() {
                    i.tr("Import project")
                } else {
                    i.tr("Manage sources")
                };
                if ui.button(label).clicked() {
                    w.managing = true;
                    if w.source.is_empty() {
                        w.source = source.clone();
                    }
                    if let Some(h) = &state.harness_hub {
                        w.filter = h.filter.clone();
                    }
                }
                if ui
                    .add_enabled(!source.is_empty(), egui::Button::new(i.tr("Disconnect")))
                    .clicked()
                {
                    ask = Some(Box::new(|s: &mut AppState| s.disconnect_harness_hub()));
                }
            });
            // HWS-049: Export to schematic; HWS-051: Import panel layout.
            ui.horizontal(|ui| {
                if ui.button(i.tr("Export to schematic")).clicked() {
                    match state.harness_export_draft(false) {
                        Ok(d) => w.export = Some(d),
                        Err(e) => w.message = Some(e),
                    }
                }
                if ui.button(i.tr("Import panel layout")).clicked() {
                    match state.panel_import_draft() {
                        Ok(d) => w.panel = Some(d),
                        Err(e) => w.message = Some(e),
                    }
                }
            });
            if let Some(d) = &mut w.panel {
                let mut close = false;
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    crate::harness_panel_layout_ui::import_dialog(ui, &i, d, &mut ask, &mut close);
                });
                if close {
                    w.panel = None;
                }
            }
            if let Some(d) = &mut w.export {
                let mut close = false;
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    export_dialog(ui, state, &i, d, &mut ask, &mut close);
                });
                if close {
                    w.export = None;
                }
            }
            if w.managing {
                // The data filter step (HWS-047).
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(i.tr("Project or exchange file"));
                        ui.text_edit_singleline(&mut w.source);
                    });
                    ui.checkbox(
                        &mut w.filter.all,
                        i.tr("All wire harnesses and cable units"),
                    );
                    if !w.filter.all {
                        for h in &harnesses {
                            let mut on = w.filter.harnesses.contains(h);
                            if ui.checkbox(&mut on, h).changed() {
                                if on {
                                    w.filter.harnesses.insert(h.clone());
                                } else {
                                    w.filter.harnesses.remove(h);
                                }
                            }
                        }
                        for u in &units {
                            let mut on = w.filter.units.contains(u);
                            if ui.checkbox(&mut on, u).changed() {
                                if on {
                                    w.filter.units.insert(u.clone());
                                } else {
                                    w.filter.units.remove(u);
                                }
                            }
                        }
                    }
                    for (v, label) in [
                        (
                            &mut w.filter.unassigned,
                            "Include objects not assigned to a wire harness or cable unit",
                        ),
                        (&mut w.filter.direct, "Include direct connections"),
                        (
                            &mut w.filter.existing,
                            "Include existing objects not in project data",
                        ),
                        (&mut w.filter.prototypes, "Use rapid prototype parts"),
                    ] {
                        ui.checkbox(v, i.tr(label));
                    }
                    ui.horizontal(|ui| {
                        if ui.button(i.tr("Finish")).clicked() {
                            let path = w.source.trim().to_string();
                            let filter = w.filter.clone();
                            w.managing = false;
                            ask = Some(Box::new(move |s: &mut AppState| {
                                s.load_harness_hub(Path::new(&path), filter)
                            }));
                        }
                        if ui.button(i.tr("Cancel")).clicked() {
                            w.managing = false;
                        }
                    });
                });
            }
            ui.separator();
            if state.open_harness_document_id().is_none() {
                ui.label(i.tr("Open a workspace or workdesk to place parts"));
            }
            // HWS-042: the active filter; HWS-043: the view.
            let (doc, document) = match (state.project_doc(), state.open_harness_document_id()) {
                (Ok(d), Some(x)) => (d, x),
                _ => return,
            };
            let filters = hv::filters(doc, document);
            let active = hv::active(doc, document);
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("hub_filter")
                    .selected_text(
                        active
                            .as_ref()
                            .map_or(i.tr("Not activated").to_string(), |f| f.name.clone()),
                    )
                    .show_ui(ui, |ui| {
                        let mut pick: Option<String> = None;
                        if ui
                            .selectable_label(active.is_none(), i.tr("Not activated"))
                            .clicked()
                        {
                            pick = Some(String::new());
                        }
                        for f in &filters {
                            if ui
                                .selectable_label(active.as_ref() == Some(f), &f.name)
                                .clicked()
                            {
                                pick = Some(f.name.clone());
                            }
                        }
                        if let Some(name) = pick {
                            let all = filters.clone();
                            ask = Some(Box::new(move |s: &mut AppState| {
                                s.set_hub_filters(&all, &name)
                            }));
                        }
                    })
                    .response
                    .accessible_name(i.tr("Filter"));
                ui.toggle_value(&mut w.editing, i.tr("Filter editor"));
                for (v, label) in [
                    (hv::View::Category, "Category"),
                    (hv::View::Structured, "Structured"),
                    (hv::View::List { grouped: false }, "List"),
                    (hv::View::List { grouped: true }, "List under source"),
                ] {
                    ui.radio_value(&mut w.view, v, i.tr(label));
                }
            });
            if w.editing {
                filter_editor(ui, &i, &mut w.draft);
                if ui.button(i.tr("Save filter")).clicked() {
                    let mut all = filters.clone();
                    let f = w.draft.clone();
                    all.retain(|g| g.name != f.name);
                    let name = f.name.clone();
                    all.push(f);
                    ask = Some(Box::new(move |s: &mut AppState| {
                        s.set_hub_filters(&all, &name)
                    }));
                }
            }
            crate::harness_hub_tags_ui::settings(state, ui, &i, &mut w.tags, &mut ask);
            let scheme = crate::harness_hub_tags_ui::scheme(state, &w.tags);
            let shown: Vec<&Item> = items
                .iter()
                .filter(|it| active.as_ref().is_none_or(|f| f.admits(it)))
                .collect();
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .show(ui, |ui| {
                    for row in hv::rows(&shown, w.view) {
                        match row {
                            hv::Row::Heading(g, _) => {
                                ui.strong(i.tr(&g));
                            }
                            hv::Row::Item(k, depth) => {
                                let it = shown[k];
                                ui.horizontal(|ui| {
                                    ui.add_space(14.0 * depth as f32);
                                    // Added objects carry the plus (HWS-041).
                                    let mark = if it.state == State::Added { "+ " } else { "" };
                                    let st = hv::style(doc, document, it);
                                    let mut text =
                                        egui::RichText::new(format!("{mark}{}", it.label));
                                    text = match st.colour {
                                        hv::Colour::Default => text,
                                        hv::Colour::Grey => text.weak(),
                                        hv::Colour::Red => text.color(ui.visuals().error_fg_color),
                                        hv::Colour::Yellow => {
                                            text.color(ui.visuals().warn_fg_color)
                                        }
                                    };
                                    if st.strike {
                                        text = text.strikethrough();
                                    }
                                    if st.italic {
                                        text = text.italics();
                                    }
                                    if st.warning {
                                        ui.label("⚠");
                                    }
                                    ui.label(text);
                                    ui.weak(i.tr(state_text(it.state)));
                                    crate::harness_hub_tags_ui::item_tags(
                                        state,
                                        ui,
                                        &i,
                                        (doc, document),
                                        scheme.as_ref(),
                                        it,
                                    );
                                    let key = it.key.clone();
                                    match hv::action(it) {
                                        Some(hv::Action::Place)
                                            if matches!(it.kind, Kind::Function(_)) =>
                                        {
                                            if ui.small_button(i.tr("Place")).clicked() {
                                                w.placing = Some(key.clone());
                                            }
                                        }
                                        Some(a)
                                            if a != hv::Action::Place
                                                && ui.small_button(i.tr(a.label())).clicked() =>
                                        {
                                            let k2 = key.clone();
                                            ask = Some(Box::new(move |s: &mut AppState| {
                                                s.hub_item_action(&k2, a)
                                            }));
                                        }
                                        _ => {}
                                    }
                                    let excluded = hv::excluded(doc, document, &key);
                                    let label = if excluded { "Include" } else { "Exclude" };
                                    if ui.small_button(i.tr(label)).clicked() {
                                        let k2 = key.clone();
                                        ask = Some(Box::new(move |s: &mut AppState| {
                                            s.set_hub_excluded(std::slice::from_ref(&k2), !excluded)
                                        }));
                                    }
                                    if it.object.is_none() {
                                        let marked = hv::marked(doc, document, &key);
                                        let label = if marked {
                                            "Unmark"
                                        } else {
                                            "Mark for deletion"
                                        };
                                        if ui.small_button(i.tr(label)).clicked() {
                                            ask = Some(Box::new(move |s: &mut AppState| {
                                                s.set_hub_marked(&key, !marked)
                                            }));
                                        }
                                    }
                                });
                                crate::harness_hub_tags_ui::item_pins(
                                    state,
                                    ui,
                                    (doc, document),
                                    it,
                                    depth,
                                );
                            }
                        }
                    }
                });
            if let Some(k) = &w.placing {
                ui.label(format!("{} {k}", i.tr("Click in the 3D view to place")));
            }
            if let Some(m) = &w.message {
                ui.colored_label(ui.visuals().warn_fg_color, m);
            }
        });
    if !open {
        return;
    }
    state.harness_hub_window = Some(w);
    if let Some(a) = ask {
        let r = a(state);
        if let Some(w) = &mut state.harness_hub_window {
            w.message = r.err();
        }
    }
}

/// The export dialog's body (HWS-049): the candidates with checkboxes, the prototype and
/// save options, the target file and Export.
fn export_dialog(
    ui: &mut egui::Ui,
    state: &AppState,
    i: &crate::i18n::I18n,
    d: &mut ExportDraft,
    ask: &mut Option<crate::harness_library_ui::Ask>,
    close: &mut bool,
) {
    let (Ok(doc), Some(document)) = (state.project_doc(), state.open_harness_document_id()) else {
        *close = true;
        return;
    };
    let mut prototypes = d.prototypes;
    ui.checkbox(&mut prototypes, i.tr("Include rapid prototype parts"));
    if prototypes != d.prototypes {
        d.prototypes = prototypes;
        d.selected
            .retain(|c| hse::candidates(doc, document, prototypes).contains(c));
    }
    egui::ScrollArea::vertical()
        .id_salt("harness_export")
        .max_height(200.0)
        .show(ui, |ui| {
            for c in hse::candidates(doc, document, d.prototypes) {
                let Some(o) = doc.get(c) else { continue };
                let mut on = d.selected.contains(&c);
                let name = match o.text(seized_core::harness_doc::NAME_KEY) {
                    "" => i.tr("(unnamed)").to_string(),
                    n => n.to_string(),
                };
                if ui.checkbox(&mut on, name).changed() {
                    if on {
                        d.selected.insert(c);
                    } else {
                        d.selected.remove(&c);
                    }
                }
            }
        });
    ui.checkbox(
        &mut d.save,
        i.tr("Save the selection as Export to schematic"),
    );
    ui.horizontal(|ui| {
        ui.label(i.tr("Exchange file"));
        ui.text_edit_singleline(&mut d.path);
        if ui.button(i.tr("Browse…")).clicked()
            && let Some(f) = state.picker.save_file(
                &state.projects_dir,
                "harness_export.json",
                crate::picker::FileKind::HarnessExchange,
            )
        {
            d.path = f.display().to_string();
        }
    });
    ui.horizontal(|ui| {
        if ui
            .add_enabled(!d.path.trim().is_empty(), egui::Button::new(i.tr("Export")))
            .clicked()
        {
            let draft = d.clone();
            *ask = Some(Box::new(move |s: &mut AppState| {
                let (f, c) = s.export_harness_to_schematic(Path::new(draft.path.trim()), &draft)?;
                s.status = format!(
                    "{} {f} / {c}",
                    s.i18n.tr("Exported functions / connections:")
                );
                Ok(())
            }));
            *close = true;
        }
        if ui.button(i.tr("Cancel")).clicked() {
            *close = true;
        }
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
            s.harness_hub_window.get_or_insert_with(|| HubWindow {
                filter: Filter {
                    all: true,
                    ..Filter::default()
                },
                ..HubWindow::default()
            });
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
mod tests {
    use super::*;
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
        assert_eq!(hv::action(&it), Some(hv::Action::Replace));
        assert_eq!(
            hv::style(s.project_doc().unwrap(), ws, &it).colour,
            hv::Colour::Yellow
        );
        s.hub_item_action(&it.key, hv::Action::Replace).unwrap();
        assert_eq!(s.harness_hub_items()[0].state, State::Placed);
        // A filter on harness H1 shows it; one on H2 does not.
        let f = |h: &str| hv::HubFilter {
            name: h.into(),
            conditions: vec![hv::Condition {
                join: hv::Join::And,
                criterion: hv::Criterion::WireHarness,
                operator: hv::Operator::Is,
                value: h.into(),
            }],
        };
        s.set_hub_filters(&[f("H1"), f("H2")], "H2").unwrap();
        let doc = s.project_doc().unwrap();
        let active = hv::active(doc, ws).unwrap();
        assert!(!active.admits(&s.harness_hub_items()[0]));
        s.set_hub_excluded(std::slice::from_ref(&it.key), true)
            .unwrap();
        assert!(hv::excluded(s.project_doc().unwrap(), ws, &it.key));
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
        assert_eq!(s.harness_export_draft(false).unwrap().selected.len(), 3);
        let d = s.harness_export_draft(true).unwrap();
        assert_eq!(d.selected.len(), 5);
        let out = tmp.path().join("back.json");
        assert_eq!(s.export_harness_to_schematic(&out, &d).unwrap(), (2, 3));
        let back = s.read_hub_source(&out).unwrap();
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
        let read = s.read_hub_source(&schematic).unwrap();
        assert_eq!(read.functions.len(), 2, "{read:?}");
        assert_eq!(read.connections.len(), 3);
        assert_eq!(
            read.functions[0].points,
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
}
