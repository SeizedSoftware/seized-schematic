//! The list view of the project-data navigators (CON-020, CON-039, TRM-028, TRM-043,
//! CAB-029, PLC-015, FUN-013): the navigator's own columns, then the property columns the
//! user configures (UI-034: Configure representation), sortable by any column, with the
//! table's remembered layout. The first column carries the navigator's row (selection, menu,
//! dragging); the others show values.

use eframe::egui;
use seized_core::object::ObjectId;

use crate::i18n::I18n;
use crate::nav_commands::ListMode;
use crate::state::AppState;

/// The column configuration window: the extra property columns of one list.
#[derive(Debug, Clone, PartialEq)]
pub struct ColumnsDialog {
    /// The table's memory id.
    pub table: String,
    /// The class whose properties are offered.
    pub class: String,
    pub keys: Vec<String>,
}

/// What a list asks of its navigator once drawn.
#[derive(Debug, Default)]
pub struct ListOut {
    memory: Option<crate::table::TableMemory>,
    sort: Option<crate::table::Sort>,
    configure: bool,
    /// The rows in the order they are listed.
    pub shown: Vec<ObjectId>,
}

/// One navigator list: its table id, the class of its rows, its own column titles.
pub struct List<'a> {
    pub id: &'a str,
    pub class: &'a str,
    pub titles: &'a [&'a str],
}

/// A cell of a list: the navigator's own column, or a configured property's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cell<'a> {
    Own(usize),
    Property(&'a str),
}

/// A cell typed in place: the text once it is entered (Enter, or leaving the field) and
/// differs from `text`; Escape leaves it as it was.
pub fn typed_cell(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    text: &str,
) -> Option<String> {
    let id = ui.make_persistent_id(id_salt);
    let mut typed = ui
        .data(|d| d.get_temp::<String>(id))
        .unwrap_or_else(|| text.to_string());
    let r = ui.add(
        egui::TextEdit::singleline(&mut typed)
            .id(id.with("field"))
            .desired_width(f32::INFINITY)
            .frame(egui::Frame::NONE),
    );
    if r.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, typed));
        return None;
    }
    if r.lost_focus() {
        ui.data_mut(|d| d.remove::<String>(id));
        let kept = !ui.input(|inp| inp.key_pressed(egui::Key::Escape));
        return (kept && typed != text).then_some(typed);
    }
    None
}

impl List<'_> {
    /// Draws `rows` (in the navigator's order; the list's sorting applies on top).
    /// `own(id, column)` gives the texts of the navigator's columns, column 0 included (it
    /// sorts by it); `first(ui, id, text)` draws the first cell.
    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &self,
        state: &AppState,
        ui: &mut egui::Ui,
        i: &I18n,
        mode: &ListMode,
        rows: &[ObjectId],
        own: impl Fn(ObjectId, usize) -> String,
        first: impl FnMut(&mut egui::Ui, ObjectId, String),
    ) -> ListOut {
        self.show_about(state, ui, i, mode, rows, |id| vec![id], own, first)
    }

    /// [`List::show`] for rows standing for several objects, as `about(id)` names them: a
    /// configured column takes the first one's value, and a row is marked for any of them.
    #[allow(clippy::too_many_arguments)]
    pub fn show_about(
        &self,
        state: &AppState,
        ui: &mut egui::Ui,
        i: &I18n,
        mode: &ListMode,
        rows: &[ObjectId],
        about: impl Fn(ObjectId) -> Vec<ObjectId>,
        own: impl Fn(ObjectId, usize) -> String,
        mut first: impl FnMut(&mut egui::Ui, ObjectId, String),
    ) -> ListOut {
        self.show_cells(
            state,
            ui,
            i,
            mode,
            rows,
            about,
            own,
            |ui, id, cell, text| {
                if cell == Cell::Own(0) {
                    first(ui, id, text);
                } else {
                    ui.label(text);
                }
            },
        )
    }

    /// [`List::show_about`] with every cell drawn by `cell(ui, id, cell, text)`.
    #[allow(clippy::too_many_arguments)]
    pub fn show_cells(
        &self,
        state: &AppState,
        ui: &mut egui::Ui,
        i: &I18n,
        mode: &ListMode,
        rows: &[ObjectId],
        about: impl Fn(ObjectId) -> Vec<ObjectId>,
        own: impl Fn(ObjectId, usize) -> String,
        mut cell: impl FnMut(&mut egui::Ui, ObjectId, Cell<'_>, String),
    ) -> ListOut {
        let mut memory = state.table_memory(self.id);
        let extra = memory.extra.clone();
        let (Some(s), Some(ctx)) = (state.session(), state.derived()) else {
            return ListOut::default();
        };
        let mut titles: Vec<String> = self.titles.iter().map(|t| i.tr(t).to_string()).collect();
        titles.extend(extra.iter().map(|k| {
            s.registry
                .get(self.class, k)
                .map_or_else(|| k.clone(), |d| i.tr(&d.name).to_string())
        }));
        let n_own = self.titles.len();
        let about: Vec<Vec<ObjectId>> = rows.iter().map(|id| about(*id)).collect();
        let cells: Vec<Vec<String>> = rows
            .iter()
            .zip(&about)
            .map(|(id, about)| {
                let mut row: Vec<String> = (0..n_own).map(|c| own(*id, c)).collect();
                row.extend(extra.iter().map(|k| {
                    let text = about
                        .iter()
                        .filter_map(|id| s.doc.get(*id))
                        .find_map(|o| seized_core::derived::value(&ctx, o, k, 0))
                        .map(|v| v.display(&ctx.display))
                        .unwrap_or_default();
                    // UI-047: block properties and cross-references as the macro project
                    // sets.
                    seized_core::macro_box::shown(&state.settings, &s.registry, k, text)
                }));
                row
            })
            .collect();
        let order = order(&cells, mode.sort);
        // RPT-007: rows a check message is about are marked.
        let faulty = state.faulty_devices();
        let tip = i.tr("Check message").to_string();
        let out = crate::table::show(
            ui,
            i,
            self.id,
            &titles,
            mode.sort,
            &mut memory,
            order.len(),
            None,
            crate::table::Features {
                configurable: true,
                keyboard: false,
                ..Default::default()
            },
            |ui, r, c| {
                let row = order[r];
                let text = cells[row][c].clone();
                if c == 0 {
                    let revision = about[row]
                        .iter()
                        .find_map(|id| revision_tip(&s.doc, i, *id));
                    let fault = about[row].iter().any(|id| faulty.contains(id));
                    if fault || revision.is_some() {
                        ui.horizontal(|ui| {
                            if fault {
                                crate::icons::badge(ui, crate::icons::ui::FAULT, &tip);
                            }
                            if let Some(r) = &revision {
                                crate::icons::badge(ui, crate::icons::ui::REVISION, r);
                            }
                            cell(ui, rows[row], Cell::Own(0), text);
                        });
                    } else {
                        cell(ui, rows[row], Cell::Own(0), text);
                    }
                } else {
                    let at = match c.checked_sub(n_own) {
                        Some(k) => Cell::Property(&extra[k]),
                        None => Cell::Own(c),
                    };
                    cell(ui, rows[row], at, text);
                }
            },
        );
        ListOut {
            memory: out.memory_changed.then_some(memory),
            sort: out.sort_changed,
            configure: out.configure,
            shown: order.iter().map(|k| rows[*k]).collect(),
        }
    }
}

/// The display order of rows with these cell texts under `sort`: natural order of the
/// column's texts, the rows' own order among equal ones.
pub fn order(cells: &[Vec<String>], sort: crate::table::Sort) -> Vec<usize> {
    let mut order: Vec<usize> = (0..cells.len()).collect();
    if let Some((c, descending)) = sort {
        let key = |r: usize| {
            seized_core::page::NaturalKey::new(cells[r].get(c).map_or("", String::as_str))
        };
        order.sort_by(|a, b| key(*a).cmp(&key(*b)));
        if descending {
            order.reverse();
        }
    }
    order
}

impl ListOut {
    /// Stores what the list changed: its layout, the navigator's sorting (`mode`), and opens
    /// the column configuration.
    pub fn apply(
        self,
        state: &mut AppState,
        list: &List<'_>,
        mode: fn(&mut AppState) -> &mut ListMode,
    ) {
        if let Some(m) = self.memory {
            state.set_table_memory(list.id, m);
        }
        if let Some(s) = self.sort {
            mode(state).sort = s;
        }
        if self.configure {
            state.nav_columns = Some(ColumnsDialog {
                table: list.id.to_string(),
                class: list.class.to_string(),
                keys: state.table_memory(list.id).extra,
            });
        }
    }
}

/// The column configuration window, while open.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.nav_columns.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut candidates: Vec<(String, String)> = state.session().map_or_else(Vec::new, |s| {
        s.registry
            .listed(&d.class)
            .map(|p| (p.key.clone(), p.name.clone()))
            .collect()
    });
    candidates.sort_by(|a, b| a.1.cmp(&b.1));
    let mut open = true;
    let mut answer = None;
    egui::Window::new(i.tr("Configure representation"))
        .open(&mut open)
        .collapsible(false)
        .show(ctx, |ui| {
            ui.label(i.tr("Property columns after the navigator's own"));
            crate::widgets::KeyList {
                id_salt: "nav_columns",
                candidates: &candidates,
                fixed: &[],
                editable: true,
            }
            .show(ui, &i, &mut d.keys);
            answer = crate::app::ok_cancel(ui, &i, "OK");
        });
    match answer {
        Some(true) => {
            let mut m = state.table_memory(&d.table);
            m.extra = d.keys;
            // The column count changed: the dragged order no longer fits.
            m.order.clear();
            state.set_table_memory(&d.table, m);
        }
        Some(false) => {}
        None if open => state.nav_columns = Some(d),
        None => {}
    }
}

/// The tooltip of the revision marker badge of object `id`, when it carries a marker
/// (PDAT-034, PDAT-047, CON-039, TRM-028: navigator rows of marked objects are marked).
pub fn revision_tip(doc: &seized_core::object::Document, i: &I18n, id: ObjectId) -> Option<String> {
    use seized_core::format::Choice;
    doc.get(id)
        .and_then(seized_core::revision::marker)
        .map(|m| format!("{}: {}", i.tr("Revision marker"), i.tr(m.name())))
}

/// Draws the revision marker badge of object `id`, when it carries a marker.
pub fn revision_badge(
    ui: &mut egui::Ui,
    doc: &seized_core::object::Document,
    i: &I18n,
    id: ObjectId,
) {
    if let Some(tip) = revision_tip(doc, i, id) {
        crate::icons::badge(ui, crate::icons::ui::REVISION, &tip);
    }
}
