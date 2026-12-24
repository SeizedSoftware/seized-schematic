//! Choosing the 3D items of a model view (P3D-057): the 3D object selection for its basic
//! items, and Show/hide 3D objects for what it leaves out. Both list the items as a tree and
//! as a table, with the filter and the representation of the layout space navigator.

use std::collections::{BTreeSet, HashSet};

use eframe::egui;
use seized_core::model_view::{self as mv, Kind, Settings};
use seized_core::object::{Document, Object, ObjectId};
use seized_core::{logic3d, placement3d as p3};

use crate::filter_ui::NavList;
use crate::i18n::I18n;
use crate::state::AppState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    /// The rows selected are the view's basic items.
    Basic,
    /// The rows ticked are shown in the view.
    Visibility,
}

/// Either dialog.
#[derive(Debug, Clone, PartialEq)]
pub struct Objects {
    pub purpose: Purpose,
    /// The view the items are for: its layout space and, for the visibility, basic items.
    settings: Settings,
    pub selected: BTreeSet<ObjectId>,
    pub hidden: BTreeSet<ObjectId>,
    list: bool,
    find: String,
    closed: HashSet<ObjectId>,
}

struct Row {
    id: ObjectId,
    depth: usize,
    parent: bool,
    name: String,
    device: String,
    part: String,
    legend: String,
}

impl Objects {
    pub fn new(purpose: Purpose, settings: &Settings) -> Objects {
        Objects {
            purpose,
            selected: match purpose {
                Purpose::Basic => settings.items.iter().copied().collect(),
                Purpose::Visibility => BTreeSet::new(),
            },
            hidden: settings.hidden.iter().copied().collect(),
            settings: settings.clone(),
            list: false,
            find: String::new(),
            closed: HashSet::new(),
        }
    }

    /// What can be chosen: every item of the layout space, with its mounting surfaces but in
    /// a copper unfold (P3D-050); or the items the view can show.
    fn objects<'a>(&self, doc: &'a Document) -> Vec<&'a Object> {
        if self.purpose == Purpose::Visibility {
            return mv::selectable(doc, &self.settings);
        }
        let items = p3::items_in(doc, self.settings.space);
        if Kind::of(&self.settings) == Kind::CopperUnfold {
            return items;
        }
        items
            .into_iter()
            .flat_map(|o| {
                let surfaces = logic3d::of_item(doc, o.id)
                    .into_iter()
                    .filter(|l| logic3d::kind(l) == Some(logic3d::Kind::MountingSurface));
                std::iter::once(o).chain(surfaces)
            })
            .collect()
    }

    fn rows(&self, state: &AppState, doc: &Document) -> Vec<Row> {
        let objects = self.objects(doc);
        let ids: HashSet<ObjectId> = objects.iter().map(|o| o.id).collect();
        // Up to the nearest one listed.
        let above = |o: &Object| {
            let mut at = o.parent;
            while let Some(p) = at.filter(|p| !ids.contains(p)) {
                at = doc.get(p).and_then(|x| x.parent);
            }
            at
        };
        let parents: HashSet<ObjectId> = objects.iter().filter_map(|o| above(o)).collect();
        let c = state.completion();
        let find = self.find.trim().to_lowercase();
        let filtered = !find.is_empty() || state.nav_filtered(NavList::LayoutSpaces);
        let passes = |o: &Object, name: &str, device: &str| {
            (find.is_empty()
                || name.to_lowercase().contains(&find)
                || device.to_lowercase().contains(&find))
                && (!state.nav_filtered(NavList::LayoutSpaces)
                    || state.nav_passes(NavList::LayoutSpaces, o))
        };
        objects
            .into_iter()
            .filter_map(|o| {
                let name = state.item_name_3d(o.id);
                let device = seized_core::device_tag::shown(doc, o, &c);
                if !passes(o, &name, &device) {
                    return None;
                }
                let mut depth = 0;
                let mut at = above(o);
                while let Some(p) = at {
                    // What a closed row holds is not listed, unless it was searched for.
                    if !filtered && !self.list && self.closed.contains(&p) {
                        return None;
                    }
                    depth += 1;
                    at = doc.get(p).and_then(above);
                }
                let part = p3::part_of(doc, o)
                    .map(|p| p.text(seized_core::parts::NUMBER_KEY).to_string())
                    .unwrap_or_default();
                let legend = seized_core::report_panel::legend_item(o)
                    .map(|n| n.to_string())
                    .unwrap_or_default();
                Some(Row {
                    id: o.id,
                    depth: if filtered { 0 } else { depth },
                    parent: parents.contains(&o.id) && !filtered,
                    name,
                    device,
                    part,
                    legend,
                })
            })
            .collect()
    }

    /// The rows `ids` with everything mounted on them.
    fn with_below(&self, doc: &Document, ids: &BTreeSet<ObjectId>) -> Vec<ObjectId> {
        self.objects(doc)
            .into_iter()
            .filter(|o| {
                let mut at = Some(*o);
                while let Some(x) = at {
                    if ids.contains(&x.id) {
                        return true;
                    }
                    at = x.parent.and_then(|p| doc.get(p));
                }
                false
            })
            .map(|o| o.id)
            .collect()
    }

    fn show(&mut self, ids: &[ObjectId], on: bool) {
        for id in ids {
            if on {
                self.hidden.remove(id);
            } else {
                self.hidden.insert(*id);
            }
        }
    }

    /// The basic items chosen, in the layout space's order.
    pub fn basic(&self, doc: &Document) -> Vec<ObjectId> {
        self.objects(doc)
            .into_iter()
            .map(|o| o.id)
            .filter(|id| self.selected.contains(id))
            .collect()
    }
}

/// What a row or the pop-up menu asks for.
enum Ask {
    Select(ObjectId, bool),
    Show(ObjectId, bool),
    Fold(ObjectId),
    SelectAll,
    Toggle,
    All(bool),
    FitColumns,
}

fn menu(ui: &mut egui::Ui, i: &I18n, d: &Objects, ask: &mut Option<Ask>) {
    let mut item = |ui: &mut egui::Ui, on: bool, label: &str, a: Ask| {
        if ui
            .add_enabled(on, egui::Button::new(i.tr(label)))
            .clicked()
        {
            *ask = Some(a);
            ui.close();
        }
    };
    item(ui, true, "Select all", Ask::SelectAll);
    if d.list {
        item(ui, true, "Adjust column width", Ask::FitColumns);
    }
    if d.purpose == Purpose::Visibility {
        ui.separator();
        item(ui, !d.selected.is_empty(), "Toggle", Ask::Toggle);
        item(ui, true, "Hide all", Ask::All(false));
        item(ui, true, "Show all", Ask::All(true));
    }
}

/// The dialog's contents; whether OK or Cancel was chosen.
pub fn ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut Objects) -> Option<bool> {
    crate::filter_ui::nav_selector(state, ui, NavList::LayoutSpaces);
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Find"));
        ui.add(egui::TextEdit::singleline(&mut d.find).desired_width(160.0))
            .labelled_by(l.id);
        crate::layout_space_ui::representation_menu(state, ui, i);
    });
    let mut ask = None;
    ui.horizontal(|ui| {
        ui.selectable_value(&mut d.list, false, i.tr("Tree"));
        ui.selectable_value(&mut d.list, true, i.tr("List"));
        ui.add_space(12.0);
        if d.purpose == Purpose::Visibility {
            for (label, on) in [("Hide all", false), ("Show all", true)] {
                if ui.button(i.tr(label)).clicked() {
                    ask = Some(Ask::All(on));
                }
            }
        }
    });
    let mut answer = None;
    egui::Panel::bottom(ui.scope_id().with("answer")).show(ui, |ui| {
        if d.purpose == Purpose::Basic {
            ui.weak(match d.selected.len() {
                0 => i.tr("Nothing selected: the whole layout space").to_string(),
                n => format!("{}: {n}", i.tr("Selected")),
            });
        }
        answer = crate::app::ok_cancel(ui, i, "OK");
    });
    let rows = match state.session() {
        Some(s) => d.rows(state, &s.doc),
        None => return Some(false),
    };
    if d.list {
        list(state, ui, i, d, &rows, &mut ask);
    } else {
        tree(ui, i, d, &rows, &mut ask);
    }
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return Some(false);
    };
    match ask {
        Some(Ask::Select(id, add)) => {
            if !add {
                let only = d.selected.len() == 1 && d.selected.contains(&id);
                d.selected.clear();
                // A second click takes the choice back.
                if only {
                    return answer;
                }
            }
            if !d.selected.remove(&id) {
                d.selected.insert(id);
            }
        }
        // In the tree a tick stands for the structural level: the item with all below it.
        Some(Ask::Show(id, on)) if !d.list => {
            let ids = d.with_below(doc, &[id].into());
            d.show(&ids, on);
        }
        Some(Ask::Show(id, on)) => d.show(&[id], on),
        Some(Ask::Fold(id)) => {
            if !d.closed.remove(&id) {
                d.closed.insert(id);
            }
        }
        Some(Ask::SelectAll) => d.selected = rows.iter().map(|r| r.id).collect(),
        Some(Ask::Toggle) => {
            let ids = d.with_below(doc, &d.selected);
            let on = ids.iter().any(|id| d.hidden.contains(id));
            d.show(&ids, on);
        }
        Some(Ask::All(on)) => {
            let ids: Vec<ObjectId> = rows.iter().map(|r| r.id).collect();
            let ids = if d.list {
                ids
            } else {
                d.with_below(doc, &ids.into_iter().collect())
            };
            d.show(&ids, on);
        }
        Some(Ask::FitColumns) => {
            let mut m = state.table_memory(TABLE);
            m.widths.clear();
            state.set_table_memory(TABLE, m);
        }
        None => {}
    }
    answer
}

const TABLE: &str = "model_view_objects";

fn tree(ui: &mut egui::Ui, i: &I18n, d: &Objects, rows: &[Row], ask: &mut Option<Ask>) {
    let height = ui.text_style_height(&egui::TextStyle::Button) + 4.0;
    egui::ScrollArea::both()
        .id_salt("mv_object_tree")
        .auto_shrink([false, false])
        .show_rows(ui, height, rows.len(), |ui, range| {
            for r in &rows[range] {
                ui.horizontal(|ui| {
                    ui.add_space(16.0 * r.depth as f32);
                    if r.parent {
                        let open = !d.closed.contains(&r.id);
                        let b = ui.small_button(if open { "-" } else { "+" });
                        let name = format!("{} {}", i.tr("Expand"), r.name);
                        if crate::widgets::name_control(b, &name).clicked() {
                            *ask = Some(Ask::Fold(r.id));
                        }
                    } else {
                        ui.add_space(18.0);
                    }
                    if d.purpose == Purpose::Visibility {
                        tick(ui, i, d, r, ask);
                    }
                    row_label(ui, i, d, r, &r.name, ask);
                });
            }
        });
}

fn tick(ui: &mut egui::Ui, i: &I18n, d: &Objects, r: &Row, ask: &mut Option<Ask>) {
    let mut on = !d.hidden.contains(&r.id);
    let b = ui.add(egui::Checkbox::without_text(&mut on));
    let name = format!("{} {}", i.tr("Show"), r.name);
    if crate::widgets::name_control(b, &name).changed() {
        *ask = Some(Ask::Show(r.id, on));
    }
}

fn row_label(
    ui: &mut egui::Ui,
    i: &I18n,
    d: &Objects,
    r: &Row,
    text: &str,
    ask: &mut Option<Ask>,
) {
    let b = ui.selectable_label(d.selected.contains(&r.id), text);
    if b.clicked() {
        *ask = Some(Ask::Select(r.id, ui.input(|x| x.modifiers.command)));
    }
    if b.secondary_clicked() && !d.selected.contains(&r.id) {
        *ask = Some(Ask::Select(r.id, false));
    }
    b.context_menu(|ui| menu(ui, i, d, ask));
}

fn list(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &Objects,
    rows: &[Row],
    ask: &mut Option<Ask>,
) {
    let visibility = d.purpose == Purpose::Visibility;
    let mut titles = vec!["Designation", "Name"];
    if visibility {
        titles.insert(0, "Visible");
        titles.extend(["Part number", "Legend item"]);
    }
    let titles: Vec<String> = titles.into_iter().map(|t| i.tr(t).to_string()).collect();
    let mut memory = state.table_memory(TABLE);
    let out = crate::table::show(
        ui,
        i,
        TABLE,
        &titles,
        None,
        &mut memory,
        rows.len(),
        None,
        crate::table::Features::default(),
        |ui, r, c| {
            let row = &rows[r];
            match (visibility, c) {
                (true, 0) => tick(ui, i, d, row, ask),
                (true, 1) | (false, 0) => row_label(ui, i, d, row, &row.name, ask),
                (true, 2) | (false, 1) => {
                    ui.label(&row.device);
                }
                (_, 3) => {
                    ui.label(&row.part);
                }
                _ => {
                    ui.label(&row.legend);
                }
            }
        },
    );
    if out.memory_changed {
        state.set_table_memory(TABLE, memory);
    }
}
