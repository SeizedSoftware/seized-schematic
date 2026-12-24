//! The tree of the integration hub (spec HWS-041, HWS-043): the items in a table whose columns
//! can be moved and hidden, with the actions their states offer, the property tags and how
//! each is placed, a menu, and the keyboard.

use std::collections::BTreeSet;

use eframe::egui;
use seized_core::harness_hub::{Item, Kind, State};
use seized_core::harness_hub_place::{self as hpl, Setting};
use seized_core::harness_hub_tags as ht;
use seized_core::harness_hub_views::{
    self as hv, Action, Arrange, Colour, Heading, Row, View, What,
};
use seized_core::object::{Document, ObjectId};

use crate::harness_hub_ui::HubWindow;
use crate::harness_library_ui::Ask;
use crate::i18n::I18n;
use crate::state::AppState;

const TABLE: &str = "harness_hub";
const TITLES: [&str; 5] = [
    "Hierarchy action",
    "Item action",
    "Items",
    "Property tags",
    "Place setting",
];
/// The column that stays (HWS-043).
const ITEMS: usize = 2;
const INDENT: f32 = 14.0;

/// How a tree of hub items is folded and what of it is selected.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Tree {
    pub arrange: Arrange,
    /// The rows selected, by their ids.
    pub selected: BTreeSet<String>,
    /// Where a Shift range starts.
    from: Option<String>,
}

impl Tree {
    /// Row `at` of `rows` clicked: with Ctrl it joins or leaves the selection, with Shift
    /// everything from the row clicked before is selected.
    pub fn click(&mut self, rows: &[Row], at: usize, held: egui::Modifiers) {
        let id = &rows[at].id;
        let from = self
            .from
            .as_ref()
            .and_then(|f| rows.iter().position(|r| r.id == *f));
        if let (true, Some(from)) = (held.shift, from) {
            self.selected = rows[from.min(at)..=from.max(at)]
                .iter()
                .map(|r| r.id.clone())
                .collect();
            return;
        }
        self.from = Some(id.clone());
        if !held.command {
            self.selected = BTreeSet::from([id.clone()]);
        } else if !self.selected.remove(id) {
            self.selected.insert(id.clone());
        }
    }

    pub fn toggle(&mut self, id: &str) {
        if !self.arrange.closed.remove(id) {
            self.arrange.closed.insert(id.to_string());
        }
    }

    pub fn expand_all(&mut self) {
        self.arrange.closed.clear();
    }

    /// Folds every row of `all`, the rows as nothing were folded.
    pub fn collapse_all(&mut self, all: &[Row]) {
        self.arrange.closed = all
            .iter()
            .filter(|r| !r.below.is_empty())
            .map(|r| r.id.clone())
            .collect();
    }

    /// `+` and `-` for what is selected, `*` and `/` for everything, typed over `rect`.
    pub fn keys(&mut self, ui: &egui::Ui, rect: egui::Rect, all: &dyn Fn(&Arrange) -> Vec<Row>) {
        let over = ui
            .input(|i| i.pointer.hover_pos())
            .is_some_and(|p| rect.contains(p));
        if !over || ui.ctx().egui_wants_keyboard_input() {
            return;
        }
        let typed: Vec<String> = ui.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Text(t) => Some(t.clone()),
                    _ => None,
                })
                .collect()
        });
        for t in typed {
            match t.as_str() {
                "+" => self.arrange.closed.retain(|id| !self.selected.contains(id)),
                "-" => self.arrange.closed.extend(self.selected.iter().cloned()),
                "*" => self.expand_all(),
                "/" => {
                    let rows = all(&self.unfolded());
                    self.collapse_all(&rows);
                }
                _ => {}
            }
        }
    }

    /// The arrangement with nothing folded.
    pub fn unfolded(&self) -> Arrange {
        Arrange {
            closed: BTreeSet::new(),
            ..self.arrange.clone()
        }
    }

    /// The space before row `r` and its fold button.
    pub fn indent(&mut self, ui: &mut egui::Ui, r: &Row, holds: bool) {
        ui.add_space(INDENT * r.depth as f32);
        if !holds {
            ui.add_space(INDENT);
            return;
        }
        let closed = self.arrange.closed.contains(&r.id);
        let sign = if closed { "+" } else { "−" };
        if ui
            .add_sized([INDENT, 0.0], egui::Button::new(sign).small().frame(false))
            .clicked()
        {
            self.toggle(&r.id);
        }
    }
}

/// A heading's text.
pub fn heading(i: &I18n, h: &Heading) -> String {
    match h {
        Heading::Category(c) => i.tr(c.label()).to_string(),
        Heading::WireHarness(n) | Heading::CableUnit(n) => n.clone(),
        Heading::Unassigned => i.tr("Not assigned").to_string(),
    }
}

/// The texts of the choices of views, and Flatten substructures or Group under source.
fn views(ui: &mut egui::Ui, i: &I18n, v: &mut View) {
    for (to, label) in [
        (View::Category, "Category"),
        (View::Structured { flat: false }, "Structured"),
        (View::List { grouped: false }, "List"),
    ] {
        let on = std::mem::discriminant(v) == std::mem::discriminant(&to);
        if ui.radio(on, i.tr(label)).clicked() && !on {
            *v = to;
        }
    }
    match v {
        View::Category => {}
        View::Structured { flat } => {
            ui.checkbox(flat, i.tr("Flatten substructures"));
        }
        View::List { grouped } => {
            ui.checkbox(grouped, i.tr("Group under source"));
        }
    }
}

/// A line of the table: a row, or a pin under the item before it.
enum Line {
    Row(usize),
    Pin(String, usize),
}

/// What a line's cells are drawn with.
struct Cells<'a> {
    i: &'a I18n,
    doc: &'a Document,
    document: ObjectId,
    items: &'a [Item],
    rows: &'a [Row],
    marks: &'a hv::Marks,
}

impl Cells<'_> {
    /// The items an action on row `r` is for: those selected when the row is, else its own; for
    /// a heading those below it.
    fn targets(&self, selected: &BTreeSet<String>, r: &Row) -> Vec<usize> {
        let of = |r: &Row| match r.what {
            What::Item(k) => vec![k],
            What::Heading(_) => r.below.clone(),
        };
        if !selected.contains(&r.id) {
            return of(r);
        }
        let mut seen = BTreeSet::new();
        self.rows
            .iter()
            .filter(|r| selected.contains(&r.id))
            .flat_map(of)
            .filter(|k| seen.insert(*k))
            .collect()
    }

    fn keys(&self, ks: &[usize]) -> Vec<String> {
        ks.iter().map(|k| self.items[*k].key.clone()).collect()
    }

    /// Whether Place all on row `r` has something to place.
    fn open_below(&self, r: &Row) -> bool {
        !r.below.is_empty()
            && r.below.iter().any(|k| {
                let it = &self.items[*k];
                it.object.is_none()
                    && matches!(it.state, State::Ready | State::PrerequisiteMissing)
                    && !self.marks.leave_out(&it.key)
            })
    }

    fn place_all(&self, ui: &mut egui::Ui, r: &Row, ask: &mut Option<Ask>) {
        if !self.open_below(r) || !ui.small_button(self.i.tr("Place all")).clicked() {
            return;
        }
        let keys = match r.what {
            What::Item(k) => vec![self.items[k].key.clone()],
            What::Heading(_) => self.keys(&r.below),
        };
        *ask = Some(Box::new(move |s: &mut AppState| s.hub_place(&keys, true)));
    }

    fn actions(&self, ui: &mut egui::Ui, it: &Item, ask: &mut Option<Ask>) {
        let out = self.marks.leave_out(&it.key);
        for a in hv::actions(it) {
            if a == Action::Place && out {
                continue;
            }
            if ui.small_button(self.i.tr(a.label())).clicked() {
                let keys = vec![it.key.clone()];
                *ask = Some(Box::new(move |s: &mut AppState| {
                    s.hub_item_action(&keys, a)
                }));
            }
        }
    }

    /// The name of row `r`, styled by its state (HWS-043).
    fn text(&self, ui: &mut egui::Ui, r: &Row) -> egui::RichText {
        let it = match &r.what {
            What::Heading(h) => return egui::RichText::new(heading(self.i, h)).strong(),
            What::Item(k) => &self.items[*k],
        };
        let st = hv::style(self.marks, it);
        if st.warning {
            ui.colored_label(ui.visuals().warn_fg_color, "⚠");
        }
        // Added objects carry a blue plus (HWS-041).
        if it.state == State::Added {
            ui.colored_label(ui.visuals().hyperlink_color, "+");
        }
        let mut text = egui::RichText::new(&it.label);
        text = match st.colour {
            Colour::Default => text,
            Colour::Grey => text.weak(),
            Colour::Red => text.color(ui.visuals().error_fg_color),
            Colour::Yellow => text.color(ui.visuals().warn_fg_color),
        };
        if st.strike {
            text = text.strikethrough();
        }
        if st.italic { text.italics() } else { text }
    }

    fn setting(
        &self,
        ui: &mut egui::Ui,
        selected: &BTreeSet<String>,
        r: &Row,
        it: &Item,
        ask: &mut Option<Ask>,
    ) {
        let choices = hpl::choices(self.doc, it);
        let Some(now) = hpl::setting(self.doc, self.document, it) else {
            return;
        };
        let mut to: Option<Setting> = None;
        ui.add_enabled_ui(choices.len() > 1, |ui| {
            egui::ComboBox::from_id_salt(("hub_setting", &it.key))
                .width(ui.available_width() - 8.0)
                .selected_text(self.i.tr(now.label()))
                .show_ui(ui, |ui| {
                    for s in choices {
                        if ui
                            .selectable_label(s == now, self.i.tr(s.label()))
                            .clicked()
                        {
                            to = Some(s);
                        }
                    }
                })
                .response
                .on_hover_text(self.i.tr("How it is placed the next time"));
        });
        if let Some(s) = to {
            let keys = self.keys(&self.targets(selected, r));
            *ask = Some(Box::new(move |st: &mut AppState| {
                st.set_hub_setting(&keys, s)
            }));
        }
    }

    /// The menu of row `r` (HWS-043).
    fn menu(&self, ui: &mut egui::Ui, w: &mut HubWindow, r: &Row, ask: &mut Option<Ask>) {
        let i = self.i;
        let ks = self.targets(&w.tree.selected, r);
        let keys = self.keys(&ks);
        let placed: Vec<ObjectId> = ks.iter().filter_map(|k| self.items[*k].object).collect();
        let open: Vec<String> = ks
            .iter()
            .filter(|k| self.items[**k].object.is_none())
            .filter(|k| !matches!(self.items[**k].kind, Kind::Object(_)))
            .map(|k| self.items[*k].key.clone())
            .collect();
        let mut button = |ui: &mut egui::Ui, on: bool, label: &str, a: Ask| {
            if ui.add_enabled(on, egui::Button::new(i.tr(label))).clicked() {
                *ask = Some(a);
                ui.close();
            }
        };
        let to = keys.clone();
        button(
            ui,
            !open.is_empty(),
            "Place",
            Box::new(move |s: &mut AppState| s.hub_place(&to, false)),
        );
        let ids = placed.clone();
        button(
            ui,
            !placed.is_empty(),
            "Synchronize selection",
            Box::new(move |s: &mut AppState| {
                s.selection3d = ids;
                Ok(())
            }),
        );
        let ids = placed.clone();
        button(
            ui,
            !placed.is_empty(),
            "Zoom to",
            Box::new(move |s: &mut AppState| s.zoom_to_harness(&ids)),
        );
        ui.separator();
        let excluded = keys.iter().all(|k| self.marks.excluded.contains(k));
        let to = keys.clone();
        button(
            ui,
            !keys.is_empty(),
            if excluded { "Include" } else { "Exclude" },
            Box::new(move |s: &mut AppState| s.set_hub_excluded(&to, !excluded)),
        );
        let marked = open.iter().all(|k| self.marks.marked.contains(k));
        let some = !open.is_empty();
        button(
            ui,
            some,
            if marked && some {
                "Unmark"
            } else {
                "Mark for deletion"
            },
            Box::new(move |s: &mut AppState| s.set_hub_marked(&open, !marked)),
        );
        ui.separator();
        if ui.button(i.tr("Expand all")).clicked() {
            w.tree.expand_all();
            ui.close();
        }
        if ui.button(i.tr("Collapse all")).clicked() {
            let rows = hv::rows(self.doc, self.items, None, &w.tree.unfolded());
            w.tree.collapse_all(&rows);
            ui.close();
        }
        if ui.button(i.tr("Copy text")).clicked() {
            let text: Vec<&str> = ks.iter().map(|k| self.items[*k].label.as_str()).collect();
            ui.ctx().copy_text(text.join("\n"));
            ui.close();
        }
    }
}

/// The tree with its tool row (HWS-041, HWS-043).
pub fn tree(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    (doc, document): (&Document, ObjectId),
    items: &[Item],
    w: &mut HubWindow,
    ask: &mut Option<Ask>,
) {
    let filter = hv::active(doc, document);
    let all = |a: &Arrange| hv::rows(doc, items, filter.as_ref(), a);
    ui.horizontal_wrapped(|ui| {
        views(ui, i, &mut w.tree.arrange.view);
        ui.separator();
        if ui.button(i.tr("Expand all")).clicked() {
            w.tree.expand_all();
        }
        if ui.button(i.tr("Collapse all")).clicked() {
            let rows = all(&w.tree.unfolded());
            w.tree.collapse_all(&rows);
        }
    });
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Find")).id;
        ui.add(crate::widgets::text_field(&mut w.tree.arrange.text, 160.0))
            .labelled_by(l);
        ui.toggle_value(&mut w.tree.arrange.descending, i.tr("Z to A"));
    });
    let rows = all(&w.tree.arrange);
    let only = state
        .settings
        .bool(seized_core::harness_project_prefs::ACCESSORY_PINS_SETTING);
    let mut lines = Vec::new();
    for (k, r) in rows.iter().enumerate() {
        lines.push(Line::Row(k));
        let What::Item(n) = r.what else { continue };
        if w.tree.arrange.closed.contains(&r.id) {
            continue;
        }
        for p in ht::pins(doc, document, &items[n], only) {
            let text = format!(":{} {}", p.name, p.accessories.join(", "));
            lines.push(Line::Pin(text, r.depth + 1));
        }
    }
    let marks = hv::Marks::of(doc, document, items);
    let cells = Cells {
        i,
        doc,
        document,
        items,
        rows: &rows,
        marks: &marks,
    };
    let scheme = crate::harness_hub_tags_ui::scheme(state, &w.tags);
    let titles = TITLES.map(|t| i.tr(t).to_string());
    let mut memory = state.table_memory(TABLE);
    let sort = Some((ITEMS, w.tree.arrange.descending));
    let selected = lines
        .iter()
        .position(|l| matches!(l, Line::Row(k) if w.tree.selected.contains(&rows[*k].id)));
    let area = ui.available_rect_before_wrap();
    let out = crate::table::show(
        ui,
        i,
        TABLE,
        &titles,
        sort,
        &mut memory,
        lines.len(),
        selected,
        crate::table::Features {
            keyboard: true,
            hideable: (0..TITLES.len()).filter(|k| *k != ITEMS).collect(),
            ..Default::default()
        },
        |ui, line, column| {
            let r = match &lines[line] {
                Line::Row(k) => &rows[*k],
                Line::Pin(text, depth) => {
                    if column == ITEMS {
                        ui.add_space(INDENT * (*depth + 1) as f32);
                        ui.weak(text);
                    }
                    return;
                }
            };
            let it = match r.what {
                What::Item(k) => Some(&items[k]),
                What::Heading(_) => None,
            };
            match (column, it) {
                (0, _) => cells.place_all(ui, r, ask),
                (1, Some(it)) => cells.actions(ui, it, ask),
                (ITEMS, _) => name(ui, &cells, w, &rows, line_row(&lines[line]), ask),
                (3, Some(it)) => crate::harness_hub_tags_ui::item_tags(
                    state,
                    ui,
                    i,
                    (doc, document),
                    scheme.as_ref(),
                    it,
                ),
                (4, Some(it)) => cells.setting(ui, &w.tree.selected, r, it, ask),
                _ => {}
            }
        },
    );
    if let Some(Line::Row(k)) = out.cursor_row.and_then(|l| lines.get(l)) {
        w.tree.click(&rows, *k, egui::Modifiers::NONE);
    }
    if out.sort_changed.is_some() {
        w.tree.arrange.descending ^= true;
    }
    if out.memory_changed && ask.is_none() {
        *ask = Some(Box::new(move |s: &mut AppState| {
            s.set_table_memory(TABLE, memory);
            Ok(())
        }));
    }
    w.tree.keys(ui, area, &all);
}

fn line_row(l: &Line) -> usize {
    match l {
        Line::Row(k) => *k,
        Line::Pin(..) => 0,
    }
}

/// The Items cell of row `at`.
fn name(
    ui: &mut egui::Ui,
    cells: &Cells<'_>,
    w: &mut HubWindow,
    rows: &[Row],
    at: usize,
    ask: &mut Option<Ask>,
) {
    let r = &rows[at];
    w.tree.indent(ui, r, !r.below.is_empty());
    let text = cells.text(ui, r);
    let mut resp = ui.selectable_label(w.tree.selected.contains(&r.id), text);
    if let What::Item(k) = r.what {
        let it = &cells.items[k];
        resp = resp.on_hover_text(format!(
            "{} · {}",
            cells.i.tr(crate::harness_hub_ui::type_label(cells.doc, it)),
            cells.i.tr(it.state.label())
        ));
    }
    if resp.clicked() {
        let held = ui.input(|i| i.modifiers);
        w.tree.click(rows, at, held);
    }
    resp.context_menu(|ui| cells.menu(ui, w, r, ask));
}
