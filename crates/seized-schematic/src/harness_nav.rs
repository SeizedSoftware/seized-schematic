//! The wire harness navigator (T7.21, ADR-0111, ADR-0266; spec CAB-070, CAB-071, CAB-075):
//! wire harnesses and cable units with their parts and components as a tree or a list, new
//! definitions, renaming with the components, deleting and placing definitions, and the
//! Wire harness / Cable unit tab of a definition.

use std::collections::BTreeMap;

use eframe::egui;
use seized_core::action::ActionRegistry;
use seized_core::command::Change;
use seized_core::format::Choice;
use seized_core::function::{self, Function};
use seized_core::harness::{self, Harness, Kind};
use seized_core::object::{Object, ObjectId};
use seized_core::value::Value;

use crate::i18n::I18n;
use crate::state::AppState;

/// The New definition dialog (CAB-075).
#[derive(Debug, Clone, PartialEq)]
pub struct NewDefinition {
    pub kind: Kind,
    pub name: String,
    pub dt: String,
}

/// The Rename dialog (CAB-075).
#[derive(Debug, Clone, PartialEq)]
pub struct Rename {
    pub kind: Kind,
    pub old: String,
    pub new: String,
}

/// The navigator's state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HarnessNav {
    pub selected: Vec<ObjectId>,
    /// Tree or list, with the list's preselection and sorting.
    pub mode: crate::nav_commands::ListMode,
    /// The quick input.
    pub find: String,
    pub new: Option<NewDefinition>,
    pub rename: Option<Rename>,
    /// Definitions asked to be deleted, awaiting the prompt's answer.
    pub delete: Option<Vec<ObjectId>>,
    /// The Synchronize wire harness data dialog (CAB-073).
    pub sync: Option<crate::harness_sync_ui::SyncDialog>,
    /// The export dialog (CAB-074).
    pub export: Option<crate::harness_sync_ui::ExportDialog>,
}

/// The descriptive mounting site of a definition (CAB-075).
const MOUNTING_SITE_KEY: &str = "mounting_site_describing";

/// The Wire harness / Cable unit tab's own fields (CAB-075); the definition's DT, function
/// text and technical characteristics are on the main tab.
#[derive(Debug, Clone, PartialEq)]
pub struct HarnessEdit {
    pub kind: Kind,
    pub name: String,
    pub engraving_text: String,
    pub mounting_site: String,
}

impl HarnessEdit {
    pub fn of(state: &AppState, o: &Object) -> Option<HarnessEdit> {
        let text = |key: &str| {
            o.get(key)
                .map(|v| v.display(&state.display_format()))
                .unwrap_or_default()
        };
        harness::definition_kind(o).map(|kind| HarnessEdit {
            kind,
            name: o.text(kind.name_key()).to_string(),
            engraving_text: text(seized_core::cable::ENGRAVING_KEY),
            mounting_site: text(MOUNTING_SITE_KEY),
        })
    }

    /// The changes the tab makes to definition `o`.
    pub fn changes(&self, state: &AppState, o: &Object) -> Result<Vec<Change>, String> {
        let before = HarnessEdit::of(state, o);
        let mut out = Vec::new();
        if o.text(self.kind.name_key()) != self.name.trim() {
            out.push(Change::set(
                o.id,
                self.kind.name_key(),
                Value::Text(self.name.trim().to_string()),
            ));
        }
        for (key, text, was) in [
            (
                seized_core::cable::ENGRAVING_KEY,
                &self.engraving_text,
                before.as_ref().map(|b| &b.engraving_text),
            ),
            (
                MOUNTING_SITE_KEY,
                &self.mounting_site,
                before.as_ref().map(|b| &b.mounting_site),
            ),
        ] {
            if was == Some(text) {
                continue;
            }
            let def = seized_core::props::PropertyRegistry::shared()
                .get(function::CLASS, key)
                .ok_or("unknown property")?;
            out.push(Change::SetProp {
                id: o.id,
                key: key.into(),
                slot: 0,
                value: seized_core::props::parse_typed(
                    def,
                    text,
                    o.get(key),
                    &state.display_format(),
                )?,
            });
        }
        Ok(out)
    }
}

impl AppState {
    pub(crate) fn harness_step(&mut self, label: &str, changes: Vec<Change>) -> Result<(), String> {
        if changes.is_empty() {
            return Ok(());
        }
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let label = self.i18n.tr(label).to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session.commit(&label, changes).map_err(|e| e.to_string())
    }

    /// CAB-075 New: an unplaced definition.
    pub fn new_harness_definition(&mut self, d: &NewDefinition) -> Result<ObjectId, String> {
        if d.name.trim().is_empty() {
            return Err("Enter the name".into());
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        let (id, changes) =
            harness::new_definition(doc, d.kind, &d.name, &d.dt, &self.completion())?;
        self.harness_step("New wire harness definition", changes)?;
        Ok(id)
    }

    /// CAB-075 Rename: the harness or unit and its components.
    pub fn rename_harness(&mut self, r: &Rename) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = harness::rename(doc, r.kind, &r.old, &r.new)?;
        self.harness_step("Rename wire harness", changes)
    }

    /// CAB-075 Delete: definitions with their placements.
    pub fn delete_harness_definitions(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes: Vec<_> = definitions_of(doc, ids)
            .into_iter()
            .map(Change::Remove)
            .collect();
        self.harness_step("Delete wire harness definition", changes)
    }

    /// The texts property `key` has on other functions, for its history list (CAB-075).
    fn texts_in_use(&self, key: &str) -> Vec<String> {
        let fmt = self.display_format();
        let used: std::collections::BTreeSet<String> = self
            .session()
            .into_iter()
            .flat_map(|s| s.doc.of_class(function::CLASS))
            .filter_map(|o| o.get(key))
            .map(|v| v.display(&fmt))
            .filter(|t| !t.is_empty())
            .collect();
        used.into_iter().collect()
    }

    /// The harnesses and cable units with what the filter and the quick input leave of them:
    /// a harness whose name matches keeps all, one with nothing left is not shown.
    fn harness_rows(&self) -> Vec<Harness> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        let find = self.harness_nav.find.to_lowercase();
        harness::harnesses(doc)
            .into_iter()
            .filter_map(|mut h| {
                let named = find.is_empty() || h.name.to_lowercase().contains(&find);
                let shown = |id: &ObjectId| {
                    doc.get(*id).is_some_and(|o| {
                        self.nav_passes(crate::filter_ui::NavList::Harness, o)
                            && (named || self.harness_row_text(*id).to_lowercase().contains(&find))
                    })
                };
                h.definitions.retain(shown);
                h.components.retain(shown);
                (!h.definitions.is_empty() || !h.components.is_empty()).then_some(h)
            })
            .collect()
    }

    /// Definition `id` by kind and name, as the export dialog lists its sources.
    pub fn harness_label(&self, id: ObjectId) -> String {
        self.session()
            .and_then(|s| {
                let o = s.doc.get(id)?;
                let kind = harness::definition_kind(o)?;
                let kind_name = self.i18n.tr(kind.name());
                Some(format!("{kind_name}: {}", o.text(kind.name_key())))
            })
            .unwrap_or_default()
    }

    /// How a row names `id`: a function by its DT, a connection by its ends with an arrow
    /// between, a part by its number.
    fn harness_row_text(&self, id: ObjectId) -> String {
        use seized_core::part_reference as pr;
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return String::new();
        };
        let Some(o) = doc.get(id) else {
            return String::new();
        };
        let c = self.completion();
        if o.class == pr::CLASS {
            return o.text(pr::NUMBER_KEY).to_string();
        }
        let Some(k) = seized_core::connection::ConnectionRef::of(o) else {
            return seized_core::device_tag::shown(doc, o, &c);
        };
        let end = |e: Option<seized_core::connection::End>| {
            e.and_then(|e| doc.get(e.function))
                .map(|f| seized_core::device_tag::shown(doc, f, &c))
                .unwrap_or_default()
        };
        format!("{} – {}", end(k.source()), end(k.target()))
    }
}

/// The wire harness and cable unit definitions among `ids`.
pub fn definitions_of(doc: &seized_core::object::Document, ids: &[ObjectId]) -> Vec<ObjectId> {
    ids.iter()
        .copied()
        .filter(|id| {
            doc.get(*id)
                .is_some_and(|o| harness::definition_kind(o).is_some())
        })
        .collect()
}

/// A text field with a drop-down of the values in use.
fn field_with_history(
    ui: &mut egui::Ui,
    label: &str,
    id: &'static str,
    text: &mut String,
    used: Vec<String>,
) {
    let l = ui.label(label);
    ui.horizontal(|ui| {
        ui.text_edit_singleline(text).labelled_by(l.id);
        egui::ComboBox::from_id_salt(id)
            .selected_text("")
            .width(20.0)
            .show_ui(ui, |ui| {
                for n in used {
                    if ui.selectable_label(false, &n).clicked() {
                        *text = n;
                    }
                }
            });
    });
    ui.end_row();
}

/// CAB-075: the Wire harness / Cable unit tab: the name, the engraving text and the mounting
/// site, each offered from the values in use.
pub fn harness_tab(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut crate::component_ui::ComponentDialog,
) {
    let Some(h) = d.harness.as_mut() else {
        return;
    };
    let names: Vec<String> = state
        .session()
        .map(|s| {
            harness::harnesses(&s.doc)
                .into_iter()
                .filter(|x| x.kind == h.kind && !x.name.is_empty())
                .map(|x| x.name)
                .collect()
        })
        .unwrap_or_default();
    egui::Grid::new("harness_tab")
        .num_columns(2)
        .show(ui, |ui| {
            field_with_history(
                ui,
                i.tr(name_label(h.kind)),
                "harness_names",
                &mut h.name,
                names,
            );
            field_with_history(
                ui,
                i.tr("Engraving text"),
                "harness_engravings",
                &mut h.engraving_text,
                state.texts_in_use(seized_core::cable::ENGRAVING_KEY),
            );
            field_with_history(
                ui,
                i.tr("Mounting site (describing)"),
                "harness_mounting_sites",
                &mut h.mounting_site,
                state.texts_in_use(MOUNTING_SITE_KEY),
            );
        });
}

fn name_label(k: Kind) -> &'static str {
    match k {
        Kind::Harness => "Wire harness name",
        Kind::CableUnit => "Cable unit name",
    }
}

/// What a click asks for.
enum Ask {
    Import,
    Export,
    Select(ObjectId, bool),
    New(Kind),
    Rename(Kind, String),
    Delete(Vec<ObjectId>),
    Place(Vec<ObjectId>),
    GoTo(ObjectId),
    Properties(ObjectId, bool),
    Common(crate::nav_commands::Common),
}

/// The list's own columns (CAB-075), then the configured ones.
const LIST: crate::nav_list::List<'static> = crate::nav_list::List {
    id: "harness_nav_list",
    class: function::CLASS,
    titles: &["Name", "Wire harness / cable unit", "Category", "Page"],
};

fn view(s: &mut AppState) -> (&mut crate::nav_commands::ListMode, &mut Vec<ObjectId>) {
    (&mut s.harness_nav.mode, &mut s.harness_nav.selected)
}

/// The navigator panel (CAB-075).
pub fn show(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    if state.session().is_none() {
        ui.label(i.tr("No project is open."));
        return;
    }
    let mut ask: Option<Ask> = None;
    ui.horizontal_wrapped(|ui| {
        for k in Kind::ALL {
            if ui
                .button(format!("{} {}…", i.tr("New"), i.tr(k.name())))
                .clicked()
            {
                ask = Some(Ask::New(*k));
            }
        }
        if ui.button(i.tr("Import…")).clicked() {
            ask = Some(Ask::Import);
        }
        if ui.button(i.tr("Export…")).clicked() {
            ask = Some(Ask::Export);
        }
    });
    crate::filter_ui::nav_selector(state, ui, crate::filter_ui::NavList::Harness);
    ui.horizontal(|ui| {
        state.harness_nav.mode.bar(ui, &i);
        let l = ui.label(i.tr("Find"));
        ui.text_edit_singleline(&mut state.harness_nav.find)
            .labelled_by(l.id);
    });
    let before = state.harness_nav.selected.clone();
    let rows = state.harness_rows();
    if state.harness_nav.mode.list {
        list(state, ui, &i, &rows, &mut ask);
    } else {
        tree(state, ui, &i, &rows, &mut ask);
    }
    if let Some(ask) = ask
        && let Err(e) = state.run_harness_ask(ask)
    {
        state.status = e;
    }
    // UI-040: the graphical preview shows what a navigator selected last.
    if state.harness_nav.selected != before {
        state.preview_ids = state.harness_nav.selected.clone();
    }
}

/// A row of tree or list: the object's text, marked when unplaced or revised, with its menu.
fn row(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    id: ObjectId,
    text: String,
    ask: &mut Option<Ask>,
) {
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return;
    };
    let Some(o) = doc.get(id) else { return };
    let nav = &state.harness_nav;
    // A part's row stands for the function holding it.
    let part = o.class == seized_core::part_reference::CLASS;
    let id = if part { o.parent.unwrap_or(id) } else { id };
    let placed = o.class != function::CLASS || Function(o).is_placed(doc);
    ui.horizontal(|ui| {
        if !placed {
            crate::icons::badge(ui, crate::icons::ui::UNPLACED, i.tr("Unplaced"));
        }
        // The list marks revised rows itself.
        if !part && !nav.mode.list {
            crate::nav_list::revision_badge(ui, doc, i, id);
        }
        let selected = !part && nav.selected.contains(&id);
        let text = if text.is_empty() { "–".into() } else { text };
        let r = ui.selectable_label(selected, text);
        if r.clicked() {
            *ask = Some(Ask::Select(id, ui.input(|x| x.modifiers.command)));
        }
        if r.double_clicked() {
            *ask = Some(if placed {
                Ask::GoTo(id)
            } else {
                Ask::Properties(id, false)
            });
        }
        r.context_menu(|ui| {
            let these = if nav.selected.contains(&id) {
                nav.selected.clone()
            } else {
                vec![id]
            };
            row_menu(state, ui, i, id, these, ask);
        });
    });
}

fn row_menu(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    id: ObjectId,
    these: Vec<ObjectId>,
    ask: &mut Option<Ask>,
) {
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return;
    };
    let mut item = |ui: &mut egui::Ui, label: &str, a: Ask| {
        if ui.button(i.tr(label)).clicked() {
            *ask = Some(a);
            ui.close();
        }
    };
    item(ui, "Properties", Ask::Properties(id, false));
    item(ui, "Properties (global)", Ask::Properties(id, true));
    item(ui, "Go to (graphic)", Ask::GoTo(id));
    let functions = these
        .iter()
        .all(|id| doc.get(*id).is_some_and(|o| o.class == function::CLASS));
    if functions {
        item(ui, "Place", Ask::Place(these.clone()));
    }
    let definitions = definitions_of(doc, &these);
    if !definitions.is_empty() {
        item(ui, "Delete", Ask::Delete(definitions));
    }
    let rows = if functions {
        crate::nav_commands::Rows::Functions
    } else {
        crate::nav_commands::Rows::Other
    };
    if let Some(c) = crate::nav_commands::menu(ui, i, &these, rows, Some(&state.harness_nav.mode)) {
        *ask = Some(Ask::Common(c));
    }
}

/// CAB-075: the project when several are open, harnesses and cable units, then the assembly
/// part, the components by category and the parts without a function.
fn tree(state: &AppState, ui: &mut egui::Ui, i: &I18n, rows: &[Harness], ask: &mut Option<Ask>) {
    egui::ScrollArea::vertical().show(ui, |ui| {
        if rows.is_empty() {
            ui.weak(i.tr("No wire harnesses yet."));
        }
        let mut harnesses = |ui: &mut egui::Ui| {
            for h in rows {
                harness_node(state, ui, i, h, ask);
            }
        };
        match state.project.as_ref().filter(|_| !state.others.is_empty()) {
            Some(p) => {
                egui::CollapsingHeader::new(p.name())
                    .id_salt("harness_project")
                    .default_open(true)
                    .show(ui, harnesses);
            }
            None => harnesses(ui),
        }
    });
}

fn harness_node(state: &AppState, ui: &mut egui::Ui, i: &I18n, h: &Harness, ask: &mut Option<Ask>) {
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return;
    };
    let contents = harness::contents(doc, h);
    let title = format!("{}: {}", i.tr(h.kind.name()), h.name);
    let r = egui::CollapsingHeader::new(title)
        .id_salt(("harness", h.kind.code(), &h.name))
        .default_open(true)
        .show(ui, |ui| {
            for id in h.definitions.iter().chain(&contents.assembly) {
                row(state, ui, i, *id, state.harness_row_text(*id), ask);
            }
            for (category, ids) in &contents.categories {
                egui::CollapsingHeader::new(i.tr(category))
                    .id_salt(("harness_category", category))
                    .show(ui, |ui| {
                        for id in ids {
                            component(state, ui, i, *id, ask);
                        }
                    });
            }
            if !contents.others.is_empty() {
                ui.collapsing(i.tr("Other wire harness components"), |ui| {
                    for id in &contents.others {
                        row(state, ui, i, *id, state.harness_row_text(*id), ask);
                    }
                });
            }
        });
    r.header_response.context_menu(|ui| {
        if ui.button(i.tr("Rename…")).clicked() {
            *ask = Some(Ask::Rename(h.kind, h.name.clone()));
            ui.close();
        }
    });
}

/// A component, with its accessories and its source and target parts below it.
fn component(state: &AppState, ui: &mut egui::Ui, i: &I18n, id: ObjectId, ask: &mut Option<Ask>) {
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return;
    };
    row(state, ui, i, id, state.harness_row_text(id), ask);
    let mut levels: BTreeMap<&str, Vec<ObjectId>> = BTreeMap::new();
    for (level, r) in harness::accessories(doc, id) {
        levels.entry(level).or_default().push(r);
    }
    for (level, parts) in levels {
        egui::CollapsingHeader::new(i.tr(level))
            .id_salt(("harness_level", id, level))
            .show(ui, |ui| {
                for r in parts {
                    row(state, ui, i, r, state.harness_row_text(r), ask);
                }
            });
    }
}

fn list(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    rows: &[Harness],
    ask: &mut Option<Ask>,
) {
    let mode = state.harness_nav.mode.clone();
    let of: BTreeMap<ObjectId, &Harness> = rows
        .iter()
        .flat_map(|h| {
            h.definitions
                .iter()
                .chain(&h.components)
                .map(move |id| (*id, h))
        })
        .filter(|(id, _)| mode.shows(*id))
        .collect();
    let ids: Vec<ObjectId> = rows
        .iter()
        .flat_map(|h| h.definitions.iter().chain(&h.components))
        .copied()
        .filter(|id| of.contains_key(id))
        .collect();
    let s: &AppState = state;
    let own = |id: ObjectId, column: usize| {
        let Some(doc) = s.session().map(|s| &s.doc) else {
            return String::new();
        };
        let (Some(o), Some(h)) = (doc.get(id), of.get(&id)) else {
            return String::new();
        };
        match column {
            0 => s.harness_row_text(id),
            1 => format!("{}: {}", i.tr(h.kind.name()), h.name),
            2 => i.tr(&harness::category(o)).to_string(),
            _ => o
                .parent
                .and_then(|p| doc.get(p))
                .filter(|p| p.class == seized_core::props::class::PAGE)
                .map(|p| seized_core::page::PageRef(p).full_name(&s.page_structure))
                .unwrap_or_default(),
        }
    };
    let out = LIST.show(s, ui, i, &mode, &ids, own, |ui, id, text| {
        row(s, ui, i, id, text, ask)
    });
    out.apply(state, &LIST, |s| &mut s.harness_nav.mode);
}

impl AppState {
    fn run_harness_ask(&mut self, ask: Ask) -> Result<(), String> {
        match ask {
            Ask::Import => {
                if let Some(f) = self
                    .picker
                    .open_file(&self.projects_dir, crate::picker::FileKind::HarnessExchange)
                {
                    self.open_harness_import(&f)?;
                }
            }
            Ask::Export => self.open_harness_export(),
            Ask::Select(id, add) => {
                let sel = &mut self.harness_nav.selected;
                if !add {
                    *sel = vec![id];
                } else if sel.contains(&id) {
                    sel.retain(|x| *x != id);
                } else {
                    sel.push(id);
                }
            }
            Ask::New(kind) => {
                self.harness_nav.new = Some(NewDefinition {
                    kind,
                    name: String::new(),
                    dt: String::new(),
                });
            }
            Ask::Rename(kind, old) => {
                self.harness_nav.rename = Some(Rename {
                    kind,
                    new: old.clone(),
                    old,
                });
            }
            Ask::Delete(ids) => self.harness_nav.delete = Some(ids),
            Ask::Place(ids) => self.place_functions(ids)?,
            Ask::GoTo(id) => self.go_to_function(id)?,
            Ask::Properties(id, global) => self.open_properties(id, global),
            Ask::Common(c) => crate::nav_commands::run(self, c, Some(view)),
        }
        Ok(())
    }
}

/// The New, Rename and Delete windows (CAB-075).
pub fn windows(state: &mut AppState, ctx: &egui::Context) {
    let i = state.i18n.clone();
    if let Some(mut d) = state.harness_nav.new.take() {
        let (mut ok, mut cancel) = (false, false);
        egui::Window::new(format!("{} {}", i.tr("New"), i.tr(d.kind.name())))
            .id(egui::Id::unique("harness_new_window"))
            .collapsible(false)
            .show(ctx, |ui| {
                egui::Grid::new("harness_new")
                    .num_columns(2)
                    .show(ui, |ui| {
                        let l = ui.label(i.tr(name_label(d.kind)));
                        ui.text_edit_singleline(&mut d.name).labelled_by(l.id);
                        ui.end_row();
                        let l = ui.label(i.tr("Displayed DT"));
                        ui.text_edit_singleline(&mut d.dt).labelled_by(l.id);
                        ui.end_row();
                    });
                ui.horizontal(|ui| {
                    ok = ui.button(i.tr("OK")).clicked();
                    cancel = ui.button(i.tr("Cancel")).clicked();
                });
            });
        if ok {
            match state.new_harness_definition(&d) {
                Ok(id) => state.harness_nav.selected = vec![id],
                Err(e) => {
                    state.status = e;
                    state.harness_nav.new = Some(d);
                }
            }
        } else if !cancel {
            state.harness_nav.new = Some(d);
        }
    }
    if let Some(mut r) = state.harness_nav.rename.take() {
        let (mut ok, mut cancel) = (false, false);
        egui::Window::new(i.tr("Rename"))
            .collapsible(false)
            .show(ctx, |ui| {
                let l = ui.label(i.tr(name_label(r.kind)));
                ui.text_edit_singleline(&mut r.new).labelled_by(l.id);
                ui.horizontal(|ui| {
                    ok = ui.button(i.tr("OK")).clicked();
                    cancel = ui.button(i.tr("Cancel")).clicked();
                });
            });
        if ok {
            if let Err(e) = state.rename_harness(&r) {
                state.status = e;
                state.harness_nav.rename = Some(r);
            }
        } else if !cancel {
            state.harness_nav.rename = Some(r);
        }
    }
    if let Some(ids) = state.harness_nav.delete.take() {
        let (mut yes, mut no) = (false, false);
        egui::Window::new(i.tr("Delete"))
            .collapsible(false)
            .show(ctx, |ui| {
                ui.label(i.tr("Delete the definition and its placement?"));
                ui.horizontal(|ui| {
                    yes = ui.button(i.tr("Yes")).clicked();
                    no = ui.button(i.tr("No")).clicked();
                });
            });
        if yes {
            if let Err(e) = state.delete_harness_definitions(&ids) {
                state.status = e;
            }
        } else if !no {
            state.harness_nav.delete = Some(ids);
        }
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    r.register(
        seized_core::action::ActionDef::new(
            "data.harness_navigator",
            "Wire harnesses",
            "Open the wire harness navigator: wire harnesses and cable units with their parts and components",
        ),
        |s: &mut AppState, _| {
            crate::dock::toggle_panel(&mut s.dock, &mut s.flyouts, crate::dock::Tab::Harnesses);
            Ok(())
        },
    );
    r.enabled_when("data.harness_navigator", AppState::has_project);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    #[test]
    fn a_new_definition_placed_and_renamed_from_the_navigator() {
        // CAB-071 acceptance: a placed definition appears in the navigator; CAB-075: renamed
        // with its components.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.element_selection.page = Some(page);
        let id = s
            .new_harness_definition(&NewDefinition {
                kind: Kind::Harness,
                name: "H1".into(),
                dt: "WH1".into(),
            })
            .unwrap();
        // Drawn as a box between two clicks (ADR-0266).
        s.place_functions(vec![id]).unwrap();
        assert!(matches!(
            s.tools.active,
            crate::tools::Tool::PlaceBox {
                kind: crate::tools::BoxKind::Harness(Kind::Harness),
                existing: Some(x),
                ..
            } if x == id
        ));
        let shape = seized_geom::Shape::Rectangle {
            corner: seized_geom::pt(20.0, 20.0),
            width: 30.0,
            height: 8.0,
            angle: 0.0,
        };
        s.place_existing_box(page, id, shape).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(doc.get(id).unwrap().parent, Some(page));
        let all = harness::harnesses(doc);
        assert_eq!((all.len(), all[0].name.as_str()), (1, "H1"));
        s.rename_harness(&Rename {
            kind: Kind::Harness,
            old: "H1".into(),
            new: "H2".into(),
        })
        .unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(harness::harnesses(doc)[0].name, "H2");
        s.delete_harness_definitions(&[id]).unwrap();
        assert!(s.session().unwrap().doc.get(id).is_none());
    }
}
