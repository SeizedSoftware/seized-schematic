//! The pipings navigator (PRE-058, ADR-0114): substances, piping names, states and the piping
//! definition points placed for them, as a tree or a list.

use std::cell::RefCell;
use std::collections::BTreeMap;

use eframe::egui;
use seized_core::action::ActionRegistry;
use seized_core::command::Change;
use seized_core::object::{Document, Object, ObjectId};
use seized_core::piping;

use crate::i18n::I18n;
use crate::nav_commands::{Common, ListMode};
use crate::state::{AppState, Dialog};

/// The navigator's selection, view and find field.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PipingsNav {
    pub selected: Vec<ObjectId>,
    pub mode: ListMode,
    pub find: String,
    /// Where a selection with Shift starts.
    anchor: Option<ObjectId>,
}

/// The list's own columns (PRE-058); others are configured.
const LIST: crate::nav_list::List<'static> = crate::nav_list::List {
    id: "pipings_nav_list",
    class: piping::CLASS,
    titles: &["Piping name", "Substance", "State", "Placement"],
};

impl AppState {
    /// Delete in the pipings navigator (PRE-058): definition points `ids` go; the update takes
    /// their data off the connections.
    pub fn delete_piping_points(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let label = self.i18n.tr("Delete piping").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        let changes = ids
            .iter()
            .filter(|id| p.session.doc.get(**id).is_some_and(piping::is))
            .map(|id| Change::Remove(*id))
            .collect();
        p.session
            .commit(&label, changes)
            .map_err(|e| e.to_string())?;
        self.pipings_nav.selected.retain(|id| !ids.contains(id));
        self.update_pipings(&label)
    }

    /// Opens the page of piping definition point `id` with it selected (Go to (graphic)).
    pub fn go_to_piping_point(&mut self, id: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = doc.get(id).ok_or("the point no longer exists")?;
        let page = o.parent.ok_or("the point is not placed")?;
        let at = seized_core::component::insertion_point(o);
        self.open_page(page);
        self.element_selection.page = Some(page);
        self.element_selection.ids = [id].into_iter().collect();
        if let Some(at) = at {
            self.jump_to(page, at, false)?;
        }
        Ok(())
    }

    /// Update piping (PRE-058): the points `ids` take their planning objects' data again, the
    /// connections of their pipings what the points say, the functions on them their pipe
    /// class.
    pub fn update_piping(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is write-protected or open read-only".into());
        }
        let label = self.i18n.tr("Update piping").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        let doc = &p.session.doc;
        let mut planned: Vec<ObjectId> = ids
            .iter()
            .filter_map(|id| ObjectId::parse(doc.get(*id)?.text(piping::PLANNING_OBJECT_KEY)))
            .collect();
        planned.sort();
        planned.dedup();
        let changes: Vec<Change> = planned
            .into_iter()
            .filter_map(|id| doc.get(id))
            .flat_map(|seg| seized_core::planning_update::piping_data(doc, seg))
            .collect();
        if !changes.is_empty() {
            p.session
                .commit(&label, changes)
                .map_err(|e| e.to_string())?;
        }
        self.update_pipings(&label)?;
        let p = self.project.as_mut().ok_or("no project is open")?;
        let changes = piping::to_functions(&p.session.doc, ids);
        if !changes.is_empty() {
            p.session
                .commit(&label, changes)
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// Clears the revision markers of `ids`.
    fn clear_piping_markers(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let label = self.i18n.tr("Delete revision markers").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        let changes = seized_core::revision::clear_object_markers(&p.session.doc, ids);
        p.session
            .commit_system(&label, changes)
            .map_err(|e| e.to_string())
    }
}

/// What a click in the pipings navigator asks for.
enum Ask {
    Properties(ObjectId),
    GoTo(ObjectId),
    Route(ObjectId),
    /// Place further points with this one's data.
    Place(ObjectId),
    Update(Vec<ObjectId>),
    Delete(Vec<ObjectId>),
    DeleteMarkers(Vec<ObjectId>),
    Common(Common),
}

/// The menu of a definition point, or of a heading standing for the points `these`.
fn menu(
    ui: &mut egui::Ui,
    i: &I18n,
    doc: &Document,
    these: &[ObjectId],
    edit: bool,
    mode: &ListMode,
    ask: &RefCell<Option<Ask>>,
) {
    let Some(first) = these.first().copied() else {
        return;
    };
    let entry = |ui: &mut egui::Ui, on: bool, label: &str, what: Ask| {
        if ui.add_enabled(on, egui::Button::new(i.tr(label))).clicked() {
            ask.replace(Some(what));
            ui.close();
        }
    };
    if these.len() == 1 {
        entry(ui, true, "Properties", Ask::Properties(first));
    }
    entry(ui, true, "Go to (graphic)", Ask::GoTo(first));
    entry(ui, edit, "Place", Ask::Place(first));
    entry(ui, edit, "Edit piping route", Ask::Route(first));
    entry(ui, edit, "Update piping", Ask::Update(these.to_vec()));
    entry(ui, edit, "Delete…", Ask::Delete(these.to_vec()));
    let marked: Vec<ObjectId> = these
        .iter()
        .copied()
        .filter(|id| crate::nav_list::revision_tip(doc, i, *id).is_some())
        .collect();
    if !marked.is_empty() {
        entry(
            ui,
            edit,
            "Delete revision markers",
            Ask::DeleteMarkers(marked),
        );
    }
    if let Some(c) =
        crate::nav_commands::menu(ui, i, these, crate::nav_commands::Rows::Other, Some(mode))
    {
        ask.replace(Some(Ask::Common(c)));
    }
}

/// The navigator.
pub fn show(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    ui.heading(i.tr("Pipings"));
    if state.session().is_none() {
        ui.weak(i.tr("No project open."));
        return;
    }
    let before = state.pipings_nav.selected.clone();
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Find"));
        ui.text_edit_singleline(&mut state.pipings_nav.find)
            .labelled_by(l.id);
    });
    crate::filter_ui::nav_selector(state, ui, crate::filter_ui::NavList::Pipings);
    ui.horizontal(|ui| state.pipings_nav.mode.bar(ui, &i));
    let mode = state.pipings_nav.mode.clone();
    let edit = state.can_edit();
    let mut selected = state.pipings_nav.selected.clone();
    let mut anchor = state.pipings_nav.anchor;
    let ask: RefCell<Option<Ask>> = RefCell::default();
    let mut list_out = None;
    {
        let doc = &state.session().expect("checked above").doc;
        let find = state.pipings_nav.find.to_lowercase();
        let passes = |o: &Object| {
            let found = piping::DATA_KEYS
                .iter()
                .any(|k| o.text(k).to_lowercase().contains(&find));
            found && state.nav_passes(crate::filter_ui::NavList::Pipings, o)
        };
        let mut tree: BTreeMap<_, Vec<ObjectId>> = piping::tree(doc);
        for points in tree.values_mut() {
            points.retain(|id| doc.get(*id).is_some_and(passes));
        }
        tree.retain(|_, points| !points.is_empty());
        let all: Vec<ObjectId> = tree.values().flatten().copied().collect();
        let place = |id: ObjectId| {
            let x = seized_core::interruption::XrefSettings::default();
            doc.get(id).map_or_else(String::new, |o| {
                seized_core::interruption::location(doc, o, &state.page_structure, &x)
            })
        };
        let named = |v: &str| {
            if v.is_empty() {
                i.tr("(none)").to_string()
            } else {
                v.to_string()
            }
        };
        // One row standing for `ids`; `text` names it.
        let mut row = |ui: &mut egui::Ui, id: ObjectId, text: String| {
            let r = ui.selectable_label(selected.contains(&id), text);
            if r.clicked() {
                let keys = ui.input(|k| k.modifiers);
                crate::nav_commands::select(&mut selected, &mut anchor, id, keys, &all);
            }
            if r.double_clicked() {
                ask.replace(Some(Ask::GoTo(id)));
            }
            let these = if selected.contains(&id) {
                selected.clone()
            } else {
                vec![id]
            };
            r.context_menu(|ui| menu(ui, &i, doc, &these, edit, &mode, &ask));
        };
        if tree.is_empty() {
            ui.weak(i.tr("No piping definition points"));
        } else if mode.list {
            let rows: Vec<ObjectId> = all.iter().copied().filter(|id| mode.shows(*id)).collect();
            let own = |id: ObjectId, c: usize| {
                let key = match c {
                    0 => piping::NAME_KEY,
                    1 => piping::SUBSTANCE_KEY,
                    2 => piping::STATE_KEY,
                    _ => return place(id),
                };
                doc.get(id).map_or_else(String::new, |o| o.text(key).into())
            };
            list_out = Some(LIST.show(state, ui, &i, &mode, &rows, own, |ui, id, text| {
                row(ui, id, named(&text));
            }));
        } else {
            egui::ScrollArea::vertical().show(ui, |ui| {
                /// By piping name: its states with their points.
                type Names<'a> = BTreeMap<&'a str, Vec<(&'a str, &'a Vec<ObjectId>)>>;
                let mut by_substance: BTreeMap<&str, Names> = BTreeMap::new();
                for ((substance, name, state_), points) in &tree {
                    by_substance
                        .entry(substance)
                        .or_default()
                        .entry(name)
                        .or_default()
                        .push((state_, points));
                }
                for (substance, names) in &by_substance {
                    egui::CollapsingHeader::new(named(substance))
                        .id_salt(("piping_substance", *substance))
                        .default_open(true)
                        .show(ui, |ui| {
                            for (name, states) in names {
                                let points: Vec<ObjectId> =
                                    states.iter().flat_map(|(_, p)| (*p).clone()).collect();
                                let r = egui::CollapsingHeader::new(named(name))
                                    .id_salt(("piping_name", *substance, *name))
                                    .default_open(true)
                                    .show(ui, |ui| {
                                        for (state_, points) in states {
                                            let mut points_ui = |ui: &mut egui::Ui| {
                                                for id in points.iter() {
                                                    ui.horizontal(|ui| {
                                                        crate::nav_list::revision_badge(
                                                            ui, doc, &i, *id,
                                                        );
                                                        row(ui, *id, place(*id));
                                                    });
                                                }
                                            };
                                            if state_.is_empty() {
                                                points_ui(ui);
                                            } else {
                                                egui::CollapsingHeader::new(*state_)
                                                    .id_salt((
                                                        "piping_state",
                                                        *substance,
                                                        *name,
                                                        *state_,
                                                    ))
                                                    .default_open(true)
                                                    .show(ui, points_ui);
                                            }
                                        }
                                    });
                                r.header_response.context_menu(|ui| {
                                    menu(ui, &i, doc, &points, edit, &mode, &ask);
                                });
                            }
                        });
                }
            });
        }
    }
    state.pipings_nav.selected = selected;
    state.pipings_nav.anchor = anchor;
    // UI-040: the graphical preview shows what the navigator selected last.
    if state.pipings_nav.selected != before {
        state.preview_ids = state.pipings_nav.selected.clone();
    }
    if let Some(out) = list_out {
        out.apply(state, &LIST, |s| &mut s.pipings_nav.mode);
    }
    let r = match ask.into_inner() {
        Some(Ask::Properties(id)) => {
            state.open_piping_point(id);
            Ok(())
        }
        Some(Ask::GoTo(id)) => state.go_to_piping_point(id),
        Some(Ask::Route(id)) => state.start_piping_route(id),
        Some(Ask::Place(id)) => {
            state.start_tool(crate::tools::Tool::PlacePipingPoint { object: Some(id) });
            Ok(())
        }
        Some(Ask::Update(ids)) => state.update_piping(&ids),
        Some(Ask::Delete(ids)) => {
            state.dialog = Some(Dialog::ConfirmDeletePiping { ids });
            Ok(())
        }
        Some(Ask::DeleteMarkers(ids)) => state.clear_piping_markers(&ids),
        Some(Ask::Common(c)) => {
            crate::nav_commands::run(
                state,
                c,
                Some(|s| (&mut s.pipings_nav.mode, &mut s.pipings_nav.selected)),
            );
            Ok(())
        }
        None => Ok(()),
    };
    if let Err(e) = r {
        state.status = e;
    }
}

/// The prompt before definition points go (PRE-058); true when it closes.
pub fn delete_dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    ids: &[ObjectId],
) -> bool {
    ui.label(
        i.tr("Delete {n} piping definition points from their pages?")
            .replace("{n}", &ids.len().to_string()),
    );
    match crate::app::ok_cancel(ui, i, "Delete") {
        Some(true) => {
            if let Err(e) = state.delete_piping_points(ids) {
                state.report_error(e);
            }
            true
        }
        Some(false) => true,
        None => false,
    }
}

/// Offers the regeneration a changed connection logic needs (PRE-042). True when answered.
pub fn regenerate_dialog_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n) -> bool {
    ui.label(i.tr(
        "The connections of the project follow the changed logic only once they are regenerated.",
    ));
    match crate::app::ok_cancel(ui, i, "Regenerate") {
        Some(true) => {
            if let Err(e) = state.update_connections(true) {
                state.report_error(e);
            }
            true
        }
        Some(false) => true,
        None => false,
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    use seized_core::action::ActionDef;
    r.register(
        ActionDef::new(
            "data.pipings_navigator",
            "Pipings",
            "Open the pipings navigator: substances, pipings, states and their definition points",
        ),
        |s: &mut AppState, _| {
            crate::dock::toggle_panel(&mut s.dock, &mut s.flyouts, crate::dock::Tab::Pipings);
            Ok(())
        },
    );
    r.enabled_when("data.pipings_navigator", AppState::has_project);
}
