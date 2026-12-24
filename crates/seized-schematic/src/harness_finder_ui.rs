//! The component navigator's finder (spec HPRT-011, HPRJ-028): the toolbar, the category tree,
//! the parts list, the side pane and the query, shared by the part navigator, which places
//! parts, and the chooser, which refers to them.

use std::collections::BTreeSet;
use std::path::Path;

use eframe::egui;
use seized_core::harness_category_tree as ct;
use seized_core::harness_library as hl;
use seized_core::harness_library_ops as lo;
use seized_core::harness_navigator::{self as hn, PinType, Query};
use seized_core::harness_part as hp;
use seized_core::harness_part_extras as px;
use seized_core::harness_pins as pn;
use seized_core::harness_project as hpj;
use seized_core::harness_queries::{self as hq, Condition};
use seized_core::object::{Document, Object, ObjectId};
use seized_core::parts;

use crate::harness_library_ui::{Ask, Opening};
use crate::harness_library_view_ui::{caption, user_keys};
use crate::i18n::I18n;
use crate::state::AppState;
use crate::widgets::text_field;

const TABLE: &str = "harness.component_navigator";
/// The parts list's columns; part number and state are always shown.
const COLUMNS: [&str; 7] = [
    parts::NUMBER_KEY,
    parts::VARIANT_KEY,
    hp::STATUS_KEY,
    "part.description",
    "part.harness_designation_1",
    hl::TYPE_KEY,
    parts::MANUFACTURER_KEY,
];
const FIXED: [usize; 2] = [0, 2];

/// The side pane's tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Tab {
    #[default]
    UserDefined,
    Free,
    Documents,
}

/// What the finder keeps while its window is open.
#[derive(Debug, Default)]
pub struct Finder {
    /// The query the list answers.
    pub query: Query,
    /// What is typed and not started yet.
    pub search: String,
    pub pins: String,
    pub conditions: Vec<Condition>,
    /// The part the side pane shows: the one clicked last.
    pub shown: Option<ObjectId>,
    /// The closed nodes of the category tree.
    closed: BTreeSet<String>,
    tab: Tab,
    preview: crate::harness_preview_ui::Cache,
}

/// A part clicked in the list.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Picked {
    pub id: ObjectId,
    /// With a double click: it is the one.
    pub double: bool,
}

/// Which parts a list is for.
pub struct Offer<'a> {
    /// Whether the caller can take the part.
    pub takes: &'a dyn Fn(&Document, &Object) -> bool,
    pub selected: &'a dyn Fn(&Object) -> bool,
}

impl Finder {
    /// Start query (HPRT-011): the list answers what was typed.
    pub fn start(&mut self) {
        self.query.search = self.search.trim().to_string();
        self.query.pins = self.pins.trim().parse().ok();
        self.query.conditions = self.conditions.clone();
    }

    /// Stop active query: every filter goes, the category stays.
    pub fn stop(&mut self) {
        let place = std::mem::take(&mut self.query.place);
        self.query = Query {
            place,
            types: std::mem::take(&mut self.query.types),
            ..Query::default()
        };
        self.search.clear();
        self.pins.clear();
        self.conditions.clear();
    }

    fn active(&self) -> bool {
        let q = &self.query;
        let none = Query {
            place: q.place.clone(),
            types: q.types.clone(),
            ..Query::default()
        };
        *q != none
    }

    /// The parts listed, by part number.
    pub fn found(&self, state: &AppState, offer: &Offer<'_>) -> Vec<ObjectId> {
        let Ok(doc) = state.library_doc() else {
            return Vec::new();
        };
        let mut out = hn::run(doc, &self.query, &state.library_format());
        out.retain(|id| doc.get(*id).is_some_and(|o| (offer.takes)(doc, o)));
        out
    }
}

impl AppState {
    /// The library drop-down (HPRJ-028): the parts of the library with connection file `c`.
    pub fn switch_harness_library(&mut self, c: &Path) -> Result<(), String> {
        match self.open_harness_library(c, "", false, false)? {
            Opening::Opened => Ok(()),
            Opening::Password => Err("It has a password: open it in the library window".into()),
            Opening::Upgrade { .. } => {
                Err("It was written by an older version: open it in the library window".into())
            }
        }
    }
}

/// The finder in the room `ui` has; the part clicked.
pub fn show(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    f: &mut Finder,
    offer: &Offer<'_>,
    asks: &mut Vec<Ask>,
) -> Option<Picked> {
    toolbar(state, ui, i, f, asks);
    if state.library_doc().is_err() {
        ui.label(i.tr("Open the harness library first"));
        return None;
    }
    ui.separator();
    let id = ui.scope_id();
    egui::Panel::bottom(id.with("query")).show(ui, |ui| query(state, ui, i, f));
    egui::Panel::left(id.with("tree"))
        .default_size(150.0)
        .show(ui, |ui| tree(state, ui, i, f, offer));
    egui::Panel::right(id.with("side"))
        .default_size(180.0)
        .show(ui, |ui| side(state, ui, i, f, asks));
    egui::CentralPanel::default()
        .show(ui, |ui| list(state, ui, i, f, offer, asks))
        .inner
}

fn toolbar(state: &AppState, ui: &mut egui::Ui, i: &I18n, f: &mut Finder, asks: &mut Vec<Ask>) {
    ui.horizontal_wrapped(|ui| {
        libraries(state, ui, i, asks);
        let Ok(doc) = state.library_doc() else { return };
        if ui
            .button(i.tr("Update"))
            .on_hover_text(i.tr("Shows what others changed in the library"))
            .clicked()
        {
            asks.push(Box::new(|s: &mut AppState| {
                s.refresh_harness_library();
                Ok(())
            }));
        }
        let l = ui.label(i.tr("Search"));
        let r = ui
            .add(text_field(&mut f.search, 140.0))
            .labelled_by(l.id)
            .on_hover_text(i.tr("Part number, description or designation"));
        let entered = r.lost_focus() && ui.input(|k| k.key_pressed(egui::Key::Enter));
        if ui.button("🔍").on_hover_text(i.tr("Search")).clicked() || entered {
            f.start();
        }
        let none = i.tr("(none)");
        egui::ComboBox::from_id_salt("harness_finder_tag")
            .selected_text(if f.query.tag.is_empty() {
                i.tr("Tag").to_string()
            } else {
                f.query.tag.clone()
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut f.query.tag, String::new(), none);
                for t in hq::tags(doc) {
                    ui.selectable_value(&mut f.query.tag, t.clone(), t);
                }
            })
            .response
            .accessible_name(i.tr("Tag"));
        if ui
            .add_enabled(f.active(), egui::Button::new(i.tr("Stop active query")))
            .on_hover_text(i.tr("Ends the query and every filter"))
            .clicked()
        {
            f.stop();
        }
    });
}

/// The libraries attached to the project, the open one chosen.
fn libraries(state: &AppState, ui: &mut egui::Ui, i: &I18n, asks: &mut Vec<Ask>) {
    let Ok(project) = state.project_doc() else {
        return;
    };
    let all = hpj::libraries(project);
    if all.is_empty() {
        return;
    }
    let open = state.harness_library.as_ref();
    let mut to = None;
    egui::ComboBox::from_id_salt("harness_finder_library")
        .selected_text(open.map_or("", |l| l.name.as_str()))
        .show_ui(ui, |ui| {
            for c in &all {
                let on = open.is_some_and(|l| l.connection.as_path() == Path::new(c));
                if ui
                    .selectable_label(on, crate::harness_project_ui::lib_name(c))
                    .clicked()
                    && !on
                {
                    to = Some(c.clone());
                }
            }
        })
        .response
        .accessible_name(i.tr("Library"));
    if let Some(c) = to {
        asks.push(Box::new(move |s: &mut AppState| {
            s.switch_harness_library(Path::new(&c))
        }));
    }
}

/// The categories, arranged as the category tree setting says; only those with parts the
/// caller takes.
fn tree(state: &AppState, ui: &mut egui::Ui, i: &I18n, f: &mut Finder, offer: &Offer<'_>) {
    let Ok(doc) = state.library_doc() else { return };
    let cats = hl::categories(doc);
    let taken: Vec<&Object> = doc
        .of_class(parts::CLASS)
        .filter(|o| (offer.takes)(doc, o))
        .collect();
    let mut nodes = ct::nodes(doc, &cats, &ct::levels(&state.settings));
    nodes.retain(|n| taken.iter().any(|o| ct::holds(&n.place, o)));
    egui::ScrollArea::both()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if ui
                .selectable_label(f.query.place.is_empty(), i.tr("All categories"))
                .clicked()
            {
                f.query.place.clear();
            }
            let seen: Vec<ct::Node> = ct::open_nodes(&f.closed, &nodes)
                .into_iter()
                .cloned()
                .collect();
            for n in seen {
                let key = n.key();
                ui.horizontal(|ui| {
                    ui.add_space(n.depth as f32 * 12.0);
                    let closed = f.closed.contains(&key);
                    if n.parent {
                        if ui
                            .small_button(if closed { "+" } else { "−" })
                            .on_hover_text(i.tr("Expand or collapse"))
                            .clicked()
                            && !f.closed.remove(&key)
                        {
                            f.closed.insert(key);
                        }
                    } else {
                        ui.add_space(18.0);
                    }
                    if ui
                        .selectable_label(f.query.place == n.place, i.tr(&n.name))
                        .clicked()
                    {
                        f.query.place = n.place;
                    }
                });
            }
        });
}

/// The parts found.
fn list(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    f: &mut Finder,
    offer: &Offer<'_>,
    asks: &mut Vec<Ask>,
) -> Option<Picked> {
    let Ok(doc) = state.library_doc() else {
        return None;
    };
    let fmt = state.library_format();
    let text = |o: &Object, column: usize| match COLUMNS[column] {
        hl::TYPE_KEY => hl::item_type(o).map_or(String::new(), |t| i.tr(t.label()).to_string()),
        hp::STATUS_KEY => i.tr(hp::status(o).label()).to_string(),
        k => lo::cell(o, k, &fmt),
    };
    let mut memory = state.table_memory(TABLE);
    let mut found: Vec<&Object> = f
        .found(state, offer)
        .into_iter()
        .filter_map(|id| doc.get(id))
        .collect();
    if let Some((column, down)) = memory.sort {
        found.sort_by_cached_key(|o| seized_core::harness_doc::natural(&text(o, column)));
        if down {
            found.reverse();
        }
    }
    ui.label(format!("{} {}", found.len(), i.tr("parts")));
    if found.is_empty() {
        ui.weak(i.tr("The library has no part to choose here."));
    }
    let titles: Vec<String> = COLUMNS
        .iter()
        .map(|k| match *k {
            hl::TYPE_KEY => i.tr("Type").to_string(),
            k => caption(state, k),
        })
        .collect();
    let mut picked = None;
    let sort = memory.sort;
    let out = crate::table::show(
        ui,
        i,
        TABLE,
        &titles,
        sort,
        &mut memory,
        found.len(),
        found.iter().position(|o| (offer.selected)(o)),
        crate::table::Features {
            keyboard: true,
            hideable: (0..COLUMNS.len()).filter(|k| !FIXED.contains(k)).collect(),
            ..Default::default()
        },
        |ui, row, column| {
            let o = found[row];
            // HLIB-023: red without its mandatory harness data.
            let missing = if column == 0 {
                hp::check_part(doc, o)
            } else {
                Vec::new()
            };
            let value = text(o, column);
            let empty = value.is_empty();
            let mut shown = egui::RichText::new(value);
            if !missing.is_empty() {
                shown = shown.color(ui.visuals().error_fg_color);
            }
            let mut r = ui.selectable_label((offer.selected)(o), shown);
            if empty {
                r = r.accessible_name(titles[column].as_str());
            }
            let double = r.double_clicked();
            if r.clicked() || double {
                picked = Some(Picked { id: o.id, double });
            }
            if !missing.is_empty() {
                r.on_hover_text(missing.join("\n"));
            }
        },
    );
    if let Some(o) = out.cursor_row.and_then(|k| found.get(k)) {
        picked = Some(Picked {
            id: o.id,
            double: false,
        });
    }
    if let Some(p) = picked {
        f.shown = Some(p.id);
    }
    if let Some(s) = out.sort_changed {
        memory.sort = s;
    }
    if out.memory_changed || out.sort_changed.is_some() {
        asks.push(Box::new(move |s: &mut AppState| {
            s.set_table_memory(TABLE, memory);
            Ok(())
        }));
    }
    picked
}

/// The preview of the part clicked, its user-defined and free properties and its documents.
fn side(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, f: &mut Finder, asks: &mut Vec<Ask>) {
    let there = |s: &AppState, id: &ObjectId| s.library_doc().is_ok_and(|d| d.get(*id).is_some());
    let Some(id) = f.shown.filter(|id| there(state, id)) else {
        ui.weak(i.tr("No part selected"));
        return;
    };
    crate::harness_preview_ui::show(state, ui, &mut f.preview, id, 170.0);
    ui.horizontal_wrapped(|ui| {
        for (t, label) in [
            (Tab::UserDefined, "User-defined properties"),
            (Tab::Free, "Free properties"),
            (Tab::Documents, "Documents"),
        ] {
            ui.selectable_value(&mut f.tab, t, i.tr(label));
        }
    });
    let Ok(doc) = state.library_doc() else { return };
    let Some(o) = doc.get(id) else { return };
    let rows: Vec<(String, String)> = match f.tab {
        Tab::UserDefined => {
            let fmt = state.library_format();
            user_keys(doc)
                .into_iter()
                .filter(|k| o.get(k).is_some())
                .map(|k| (caption(state, &k), lo::cell(o, &k, &fmt)))
                .collect()
        }
        Tab::Free => px::free_properties(o)
            .into_iter()
            .map(|p| (p.name, p.value))
            .collect(),
        Tab::Documents => {
            egui::ScrollArea::vertical().show(ui, |ui| {
                for d in px::documents(doc, id) {
                    let d_id = d.id;
                    if ui
                        .selectable_label(false, crate::harness_part_extras_ui::document_name(d))
                        .on_hover_text(i.tr("Double-click opens the document"))
                        .double_clicked()
                    {
                        asks.push(Box::new(move |s: &mut AppState| s.open_part_document(d_id)));
                    }
                }
            });
            return;
        }
    };
    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::Grid::new("harness_finder_properties")
            .striped(true)
            .show(ui, |ui| {
                for (name, value) in rows {
                    ui.label(name);
                    ui.label(value);
                    ui.end_row();
                }
            });
    });
}

/// The query pane: number of pins, the type buttons, the conditions.
fn query(state: &AppState, ui: &mut egui::Ui, i: &I18n, f: &mut Finder) {
    egui::CollapsingHeader::new(i.tr("Query"))
        .id_salt("harness_finder_query")
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                let l = ui.label(i.tr("No. of pins"));
                let r = ui.add(text_field(&mut f.pins, 40.0)).labelled_by(l.id);
                if r.lost_focus() && ui.input(|k| k.key_pressed(egui::Key::Enter)) {
                    f.start();
                }
                ui.separator();
                for t in pn::CONNECTABLE_TYPES {
                    toggle(ui, i.tr(t), &mut f.query.hidden_connectable, t.to_string());
                }
                ui.separator();
                for (t, label) in [
                    (PinType::Single, "Single pins"),
                    (PinType::Grouped, "Grouped pins"),
                    (PinType::RibbonGrouped, "Ribbon grouped pins"),
                ] {
                    toggle(ui, i.tr(label), &mut f.query.hidden_pins, t);
                }
            });
            crate::harness_query_ui::conditions(
                state,
                ui,
                i,
                "harness_finder_conditions",
                &mut f.conditions,
            );
            if ui.button(i.tr("Start query")).clicked() {
                f.start();
            }
        });
}

/// A button that shows or hides the parts of `what`; all are shown at first.
fn toggle<T: Ord>(ui: &mut egui::Ui, label: &str, hidden: &mut BTreeSet<T>, what: T) {
    let mut on = !hidden.contains(&what);
    if ui.toggle_value(&mut on, label).changed() {
        if on {
            hidden.remove(&what);
        } else {
            hidden.insert(what);
        }
    }
}
