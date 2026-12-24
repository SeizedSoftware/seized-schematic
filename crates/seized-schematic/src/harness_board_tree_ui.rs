//! The tree of a nailboard or cable drawing (T14.24, ADR-0285; spec HDOC-004, HDOC-010,
//! HDOC-037, HDOC-041, HDOC-048): the environment's grids and a row per object, with the
//! quick actions, the filter, selection of several rows with Ctrl, Shift or a rubber band,
//! the context menu, and the object under the mouse highlighted on the page.

use std::collections::BTreeSet;

use eframe::egui;
use seized_core::command::Change;
use seized_core::harness_board::{self as hb, Group, Row};
use seized_core::harness_board_layers as bl;
use seized_core::harness_board_looks as looks;
use seized_core::harness_doc as hd;
use seized_core::harness_visibility as vis;
use seized_core::object::{Document, Object, ObjectId};
use seized_core::table_filter::Filter;
use seized_core::value::Value;

use crate::harness_library_ui::Ask;
use crate::i18n::I18n;
use crate::state::AppState;

/// A built-in object of the drawing (HDOC-010), chosen in the tree only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Environment {
    /// The grid over the whole page.
    Global,
    /// The rays round a point while its segment turns.
    Rotation,
    /// The circles of a gap while a segment is shrunk.
    Gaps,
}

impl Environment {
    /// Those of a drawing: a cable drawing has the global grid alone.
    pub fn of(cable: bool) -> &'static [Environment] {
        use Environment::*;
        if cable {
            &[Global]
        } else {
            &[Global, Rotation, Gaps]
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Environment::Global => "Global grid",
            Environment::Rotation => "Local rotation grid",
            Environment::Gaps => "Local gap grid",
        }
    }
}

/// The tree's node of the environment.
const ENVIRONMENT: &str = "Environment";

/// What the tree keeps between frames.
#[derive(Debug, Clone, Default)]
pub struct TreeView {
    /// The groups folded away.
    pub collapsed: BTreeSet<String>,
    /// Without the quick actions, only the states that are on show.
    pub without_quick_actions: bool,
    pub filter: Option<Filter>,
    pub show_filter: bool,
    /// The grid chosen, while no element is selected.
    pub environment: Option<Environment>,
    /// Where Shift selects from: a place among the rows shown.
    anchor: Option<usize>,
    /// The rubber band being drawn over the rows.
    band: Option<egui::Rect>,
    /// The elements of the row under the mouse, highlighted on the page.
    pub pointed: Vec<ObjectId>,
    /// The global search (HPRJ-031).
    pub search: crate::harness_search_ui::Search,
}

impl AppState {
    /// The elements a rest of the mouse on `element` of `page` highlights: on a harness
    /// drawing those of the same object, and what a wire is routed in with Show whole path.
    pub(crate) fn drawn_along(&self, page: ObjectId, element: ObjectId) -> BTreeSet<ObjectId> {
        if !self.settings.bool(vis::HOVER_SETTING) || self.board_of_page(page).is_none() {
            return BTreeSet::new();
        }
        let whole = self.settings.bool(vis::WHOLE_PATH_SETTING);
        self.project_doc()
            .map(|d| looks::along(d, page, element, whole))
            .unwrap_or_default()
    }

    /// What element `id` of a harness drawing stands for: a wire's ends and length, a part's
    /// number and pins (HDOC-037).
    pub(crate) fn source_tooltip(&self, id: ObjectId) -> Option<String> {
        if !self.settings.bool(vis::HOVER_SETTING) {
            return None;
        }
        let doc = self.project_doc().ok()?;
        let source = doc.get(hb::source_of(doc.get(id)?)?)?;
        [hd::PLACEMENT_CLASS, hd::PATH_CLASS]
            .contains(&source.class.as_str())
            .then(|| vis::tooltip(doc, source))
    }

    /// Highlight permanently (HDOC-037) `elements` in project colour `color`.
    pub fn highlight_board(
        &mut self,
        elements: &[ObjectId],
        color: Option<&str>,
    ) -> Result<(), String> {
        let changes = looks::highlight(self.project_doc()?, elements, color);
        self.harness_project_commit("Highlight permanently", changes)
    }

    /// Hide (HDOC-037): the selected elements of harness drawing page `page`, by H.
    pub(crate) fn hide_selected_on_board(&mut self, page: ObjectId) -> Result<(), String> {
        let ids: Vec<ObjectId> = self.selected_elements(page).iter().map(|e| e.id).collect();
        self.set_board_state(&ids, hd::HIDDEN_KEY, true)
    }
}

/// The columns the tree's filter knows.
const COLUMNS: [&str; 5] = ["Name", "Type", "Part number", "Layer", "Length"];

/// Row `r` of group `group` as the filter reads it.
fn cells(doc: &Document, i: &I18n, group: &str, r: &Row) -> Vec<String> {
    let source = r.source.and_then(|s| doc.get(s));
    let element = r.elements.first().and_then(|e| doc.get(*e));
    let length = source
        .filter(|o| o.class == hd::PATH_CLASS)
        .map(|o| format!("{:.1}", seized_core::harness_routing::length(doc, o)))
        .unwrap_or_default();
    vec![
        r.label.clone(),
        i.tr(group).to_string(),
        source
            .map(|o| o.text(hd::PART_KEY).to_string())
            .unwrap_or_default(),
        element
            .and_then(|e| bl::layer_of(doc, e))
            .map(|l| l.text(hd::NAME_KEY).to_string())
            .unwrap_or_default(),
        length,
    ]
}

/// `groups` with the rows the filter lets through; a group without one is left out.
fn filtered(doc: &Document, i: &I18n, groups: Vec<Group>, filter: Option<&Filter>) -> Vec<Group> {
    let Some(f) = filter else { return groups };
    let header: Vec<String> = COLUMNS.iter().map(|c| i.tr(c).to_string()).collect();
    groups
        .into_iter()
        .filter_map(|g| {
            let rows: Vec<Row> = g
                .rows
                .into_iter()
                .filter(|r| f.passes(&header, &cells(doc, i, g.label, r)))
                .collect();
            (!rows.is_empty()).then_some(Group {
                label: g.label,
                rows,
            })
        })
        .collect()
}

/// What one frame of the tree reads.
struct Shown<'a> {
    doc: &'a Document,
    i: &'a I18n,
    board: ObjectId,
    selected: &'a indexmap::IndexSet<ObjectId>,
    /// The project's highlight colours.
    colors: Vec<(String, [u8; 3])>,
    /// Whether the row under the mouse is highlighted on the page.
    hover: bool,
}

/// The tree of drawing `board` with its filter.
pub fn section(
    ui: &mut egui::Ui,
    state: &AppState,
    doc: &Document,
    board: &Object,
    tv: &mut TreeView,
    asks: &mut Vec<Ask>,
) {
    let i = &state.i18n;
    let selected = &state.element_selection.ids;
    if !selected.is_empty() {
        tv.environment = None;
    }
    let mut all = hb::tree(doc, board);
    // HDOC-072: rows named by the project's templates sort by those names.
    let names = seized_core::harness_project_prefs::TreeNames::new(
        doc,
        board,
        &state.settings,
        state.display_format(),
    );
    for g in &mut all {
        for r in &mut g.rows {
            if let Some(o) = r
                .source
                .and_then(|s| doc.get(s))
                .filter(|o| o.class == hd::PLACEMENT_CLASS || o.class == hd::PATH_CLASS)
            {
                r.label = names.of(o);
            }
        }
        g.rows.sort_by(|a, b| a.label.cmp(&b.label));
    }
    ui.horizontal(|ui| {
        ui.toggle_value(&mut tv.show_filter, i.tr("Filter"));
        let mut quick = !tv.without_quick_actions;
        ui.checkbox(&mut quick, i.tr("Quick actions"));
        tv.without_quick_actions = !quick;
    });
    if tv.show_filter {
        let columns: Vec<crate::table_filter_ui::Column> = COLUMNS
            .iter()
            .map(|c| (i.tr(c).to_string(), Some(*c == "Length")))
            .collect();
        let mut error = None;
        crate::table_filter_ui::builder(
            ui,
            i,
            egui::Id::unique("harness_board_tree_filter"),
            &columns,
            &mut tv.filter,
            &mut error,
        );
        if let Some(e) = error {
            asks.push(Box::new(move |_: &mut AppState| Err(e)));
        }
    }
    crate::harness_board_visibility_ui::switches(state, ui, i, board.id, asks);
    egui::CollapsingHeader::new(i.tr("Search"))
        .id_salt("harness_board_search")
        .show(ui, |ui| {
            use crate::harness_board_visibility_ui::search;
            search(state, ui, i, board.id, &mut tv.search, asks);
        });
    let filter = tv.filter.as_ref().filter(|_| tv.show_filter);
    let groups = filtered(doc, i, all, filter);
    keys(ui, &groups, selected, &mut tv.collapsed);
    let v = Shown {
        doc,
        i,
        board: board.id,
        selected,
        colors: vis::colors(doc),
        hover: state
            .settings
            .bool(seized_core::harness_visibility::TREE_SETTING),
    };
    tv.pointed.clear();
    let cable = seized_core::harness_nailboard::is_cable_drawing(board);
    egui::ScrollArea::vertical()
        .max_height(420.0)
        // Its bar at the window's edge, whatever the rows are wide.
        .auto_shrink([false, true])
        .show(ui, |ui| rows(ui, &v, cable, &groups, tv, asks));
}

/// HDOC-004: + and - act on the group of the selection, * and / on all.
fn keys(
    ui: &egui::Ui,
    groups: &[Group],
    selected: &indexmap::IndexSet<ObjectId>,
    collapsed: &mut BTreeSet<String>,
) {
    // Typed into a field, they are text.
    if ui.memory(|m| m.focused().is_some()) {
        return;
    }
    let (plus, minus, star, slash) = ui.input(|k| {
        (
            k.key_pressed(egui::Key::Plus),
            k.key_pressed(egui::Key::Minus),
            k.events
                .iter()
                .any(|e| matches!(e, egui::Event::Text(t) if t == "*")),
            k.key_pressed(egui::Key::Slash),
        )
    });
    let of_selection = groups.iter().find(|g| {
        g.rows
            .iter()
            .any(|r| r.elements.iter().any(|e| selected.contains(e)))
    });
    if let Some(g) = of_selection {
        if plus {
            collapsed.remove(g.label);
        }
        if minus {
            collapsed.insert(g.label.to_string());
        }
    }
    if star {
        collapsed.clear();
    }
    if slash {
        collapse_all(groups, collapsed);
    }
}

fn collapse_all(groups: &[Group], collapsed: &mut BTreeSet<String>) {
    collapsed.insert(ENVIRONMENT.to_string());
    collapsed.extend(groups.iter().map(|g| g.label.to_string()));
}

/// A group's heading; whether its rows show.
fn heading(ui: &mut egui::Ui, i: &I18n, label: &str, n: usize, tv: &mut TreeView) -> bool {
    let shut = tv.collapsed.contains(label);
    let mark = if shut { "+" } else { "-" };
    let head = format!("{mark} {} ({n})", i.tr(label));
    if ui.selectable_label(false, head).clicked() {
        if shut {
            tv.collapsed.remove(label);
        } else {
            tv.collapsed.insert(label.to_string());
        }
    }
    !shut
}

fn rows(
    ui: &mut egui::Ui,
    v: &Shown<'_>,
    cable: bool,
    groups: &[Group],
    tv: &mut TreeView,
    asks: &mut Vec<Ask>,
) {
    // Below the rows, which take clicks only: a drag begun on one draws the rubber band.
    let back = ui.interact(
        ui.clip_rect(),
        ui.scope_id().with("harness_board_tree_band"),
        egui::Sense::drag(),
    );
    let grids = Environment::of(cable);
    if heading(ui, v.i, ENVIRONMENT, grids.len(), tv) {
        for g in grids {
            ui.horizontal(|ui| {
                ui.add_space(14.0);
                let on = tv.environment == Some(*g);
                if ui.selectable_label(on, v.i.tr(g.label())).clicked() {
                    tv.environment = Some(*g);
                    let board = v.board;
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.select_board_elements(board, &[])
                    }));
                }
            });
        }
    }
    let mut shown: Vec<(egui::Rect, &Row)> = Vec::new();
    for g in groups {
        if !heading(ui, v.i, g.label, g.rows.len(), tv) {
            continue;
        }
        for r in &g.rows {
            let rect = row(ui, v, g, r, (&shown, groups), tv, asks);
            shown.push((rect, r));
        }
    }
    band(ui, v, &back, &shown, tv, asks);
}

/// The rubber band over the rows (HDOC-004): those it touches are selected when it ends,
/// with Ctrl added to the selection.
fn band(
    ui: &egui::Ui,
    v: &Shown<'_>,
    back: &egui::Response,
    shown: &[(egui::Rect, &Row)],
    tv: &mut TreeView,
    asks: &mut Vec<Ask>,
) {
    if back.dragged()
        && let (Some(a), Some(b)) = (
            ui.input(|k| k.pointer.press_origin()),
            back.interact_pointer_pos(),
        )
    {
        tv.band = Some(egui::Rect::from_two_pos(a, b));
    }
    let Some(r) = tv.band else { return };
    if !back.drag_stopped() {
        if back.dragged() {
            let c = ui.visuals().selection.stroke.color;
            ui.painter().rect(
                r,
                0.0,
                c.gamma_multiply(0.15),
                egui::Stroke::new(1.0, c),
                egui::StrokeKind::Inside,
            );
        } else {
            tv.band = None;
        }
        return;
    }
    tv.band = None;
    let mut es: Vec<ObjectId> = if ui.input(|k| k.modifiers.command) {
        v.selected.iter().copied().collect()
    } else {
        Vec::new()
    };
    es.extend(
        shown
            .iter()
            .filter(|(at, _)| at.intersects(r))
            .flat_map(|(_, row)| row.elements.iter().copied()),
    );
    let board = v.board;
    asks.push(Box::new(move |s: &mut AppState| {
        s.select_board_elements(board, &es)
    }));
}

/// One row: its quick actions, its name and its context menu. `above` are the rows shown
/// before it and all groups.
fn row(
    ui: &mut egui::Ui,
    v: &Shown<'_>,
    g: &Group,
    r: &Row,
    above: (&[(egui::Rect, &Row)], &[Group]),
    tv: &mut TreeView,
    asks: &mut Vec<Ask>,
) -> egui::Rect {
    let (doc, i, board) = (v.doc, v.i, v.board);
    let hidden = hb::all(doc, &r.elements, hd::HIDDEN_KEY);
    let selected = r.elements.iter().any(|e| v.selected.contains(e));
    let line = ui.horizontal(|ui| {
        ui.add_space(14.0);
        let label = if r.label.is_empty() {
            i.tr(g.label).to_string()
        } else if r.source.is_none() {
            // A drawn object without a name goes by its kind.
            i.tr(&r.label).to_string()
        } else {
            r.label.clone()
        };
        let mut text = egui::RichText::new(label);
        if hidden {
            text = text.color(ui.visuals().weak_text_color());
        }
        let name = ui.selectable_label(selected, text);
        if name.clicked() {
            click(ui, v, r, above.0, tv, asks);
        }
        quick_actions(ui, v, r, tv.without_quick_actions, asks);
        name
    });
    let at = line.response.rect;
    if v.hover && ui.rect_contains_pointer(at) {
        tv.pointed.clone_from(&r.elements);
    }
    // On the name, not on the whole line: sensed over the line it would take the clicks meant
    // for the name and the quick actions.
    line.inner.context_menu(|ui| {
        // A right click on a row outside the selection means that row.
        let es: Vec<ObjectId> = if selected {
            v.selected.iter().copied().collect()
        } else {
            r.elements.clone()
        };
        menu(ui, i, board, &v.colors, &es, asks);
        if ui.button(i.tr("Expand all")).clicked() {
            tv.collapsed.clear();
            ui.close();
        }
        if ui.button(i.tr("Collapse all")).clicked() {
            collapse_all(above.1, &mut tv.collapsed);
            ui.close();
        }
        if let Some(src) = r.source.filter(|s| *s != board)
            && ui.button(i.tr("Go to source")).clicked()
        {
            asks.push(Box::new(move |s: &mut AppState| s.board_go_to_source(src)));
            ui.close();
        }
    });
    at
}

/// A click on row `r`: it alone, with Ctrl it added or taken off, with Shift everything
/// from the row clicked before.
fn click(
    ui: &egui::Ui,
    v: &Shown<'_>,
    r: &Row,
    above: &[(egui::Rect, &Row)],
    tv: &mut TreeView,
    asks: &mut Vec<Ask>,
) {
    let (ctrl, shift) = ui.input(|k| (k.modifiers.command, k.modifiers.shift));
    let here = above.len();
    let mut es: Vec<ObjectId> = Vec::new();
    if ctrl || shift {
        es.extend(v.selected.iter().copied());
    }
    match tv.anchor.filter(|_| shift) {
        Some(from) if from <= here => {
            es.extend(
                above[from.min(here)..]
                    .iter()
                    .flat_map(|(_, r)| r.elements.iter().copied()),
            );
            es.extend(r.elements.iter().copied());
        }
        _ if ctrl && r.elements.iter().any(|e| es.contains(e)) => {
            es.retain(|e| !r.elements.contains(e));
        }
        _ => es.extend(r.elements.iter().copied()),
    }
    if !shift {
        tv.anchor = Some(here);
    }
    let board = v.board;
    asks.push(Box::new(move |s: &mut AppState| {
        s.select_board_elements(board, &es)
    }));
}

/// The state icons of a row: shown always when on, else under the mouse.
fn quick_actions(
    ui: &mut egui::Ui,
    v: &Shown<'_>,
    r: &Row,
    only_states: bool,
    asks: &mut Vec<Ask>,
) {
    if only_states {
        return;
    }
    let hovered = ui.rect_contains_pointer(ui.max_rect());
    for (key, on, off) in [
        (hd::HIDDEN_KEY, "Show", "Hide"),
        (hd::UNSELECTABLE_KEY, "Selectable", "Not selectable"),
        (hd::HIGHLIGHTED_KEY, "Remove highlight", "Highlight"),
    ] {
        let active = hb::all(v.doc, &r.elements, key);
        if (active || hovered)
            && ui
                .small_button(v.i.tr(if active { on } else { off }))
                .clicked()
        {
            let es = r.elements.clone();
            asks.push(Box::new(move |s: &mut AppState| {
                s.set_board_state(&es, key, !active)
            }));
        }
    }
}

/// A command of the context menu.
fn item(
    ui: &mut egui::Ui,
    i: &I18n,
    label: &str,
    asks: &mut Vec<Ask>,
    f: impl FnOnce(&mut AppState) -> Result<(), String> + 'static,
) {
    if ui.button(i.tr(label)).clicked() {
        asks.push(Box::new(f));
        ui.close();
    }
}

/// The menu of the found elements `es` of drawing `board` (HPRJ-031).
pub(crate) fn element_menu(
    state: &AppState,
    ui: &mut egui::Ui,
    board: ObjectId,
    es: &[ObjectId],
    asks: &mut Vec<Ask>,
) {
    let colors = state.project_doc().map(vis::colors).unwrap_or_default();
    menu(ui, &state.i18n, board, &colors, es, asks);
}

/// The commands on elements `es` (HDOC-004).
fn menu(
    ui: &mut egui::Ui,
    i: &I18n,
    board: ObjectId,
    colors: &[(String, [u8; 3])],
    es: &[ObjectId],
    asks: &mut Vec<Ask>,
) {
    let of = || es.to_vec();
    let ids = of();
    item(ui, i, "Zoom to", asks, move |s| {
        s.zoom_to_board_elements(board, &ids)
    });
    let ids = of();
    item(ui, i, "Delete", asks, move |s| {
        s.select_board_elements(board, &ids)?;
        s.delete_elements()
    });
    for (label, on) in [("Show", false), ("Hide", true)] {
        let ids = of();
        item(ui, i, label, asks, move |s| {
            s.set_board_state(&ids, hd::HIDDEN_KEY, on)
        });
    }
    item(ui, i, "Hide all but selected", asks, move |s| {
        s.board_hide_all_but_selected(board)
    });
    item(ui, i, "Show all", asks, move |s| {
        s.board_clear_state(board, hd::HIDDEN_KEY)
    });
    ui.menu_button(i.tr("Highlight permanently"), |ui| {
        if let Some(c) = color_items(ui, i, colors, None) {
            let ids = of();
            asks.push(Box::new(move |s: &mut AppState| {
                s.highlight_board(&ids, c.as_deref())
            }));
            ui.close();
        }
    });
    let ids = of();
    item(ui, i, "Remove permanent highlight", asks, move |s| {
        s.set_board_state(&ids, hd::HIGHLIGHTED_KEY, false)
    });
    item(ui, i, "Remove all permanent highlights", asks, move |s| {
        s.board_clear_state(board, hd::HIGHLIGHTED_KEY)
    });
}

/// The default highlight colour and the project's, each with a sample; the one clicked.
/// `chosen` is marked: the empty name is the default.
pub(crate) fn color_items(
    ui: &mut egui::Ui,
    i: &I18n,
    colors: &[(String, [u8; 3])],
    chosen: Option<&str>,
) -> Option<Option<String>> {
    let mut out = None;
    if ui
        .selectable_label(chosen == Some(""), i.tr("Default"))
        .clicked()
    {
        out = Some(None);
    }
    for (name, [r, g, b]) in colors {
        ui.horizontal(|ui| {
            sample(ui, egui::Color32::from_rgb(*r, *g, *b));
            if ui.selectable_label(chosen == Some(name), name).clicked() {
                out = Some(Some(name.clone()));
            }
        });
    }
    out
}

/// A small square of colour `c`.
pub(crate) fn sample(ui: &mut egui::Ui, c: egui::Color32) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
    ui.painter().rect_filled(r, 2.0, c);
}

/// The settings of the grid chosen in the tree (HDOC-010).
pub fn environment(
    ui: &mut egui::Ui,
    o: &Object,
    i: &I18n,
    grid: Environment,
    asks: &mut Vec<Ask>,
) {
    let board = o.id;
    ui.strong(i.tr(grid.label()));
    let mut set = |key: &'static str, value: Value| {
        asks.push(Box::new(move |s: &mut AppState| {
            s.board_layers("Environment", |_| Ok(vec![Change::set(board, key, value)]))
        }));
    };
    let mut number = |ui: &mut egui::Ui, key: &'static str, label: &str, suffix: &str| {
        ui.horizontal(|ui| {
            let l = ui.label(i.tr(label));
            let mut v = bl::environment(o, key);
            let whole = key == bl::GAP_SEGMENTS_KEY;
            let field = egui::DragValue::new(&mut v)
                .range(if whole { 1.0..=1000.0 } else { 0.0..=10_000.0 })
                .max_decimals(if whole { 0 } else { 2 })
                .suffix(suffix);
            if ui.add(field).labelled_by(l.id).changed() {
                let value = if whole {
                    Value::Int(v.round() as i64)
                } else {
                    Value::Dec(v)
                };
                set(key, value);
            }
        });
    };
    match grid {
        Environment::Global => {
            let mut on = bl::global_grid(o);
            if ui.checkbox(&mut on, i.tr("Show global grid")).changed() {
                set(bl::GLOBAL_GRID_KEY, Value::Bool(on));
            }
            ui.weak(i.tr("While it is shown, points snap to it with Snap to grid on"));
        }
        Environment::Rotation => {
            number(ui, bl::ROTATION_STEP_KEY, "Segment", " °");
            ui.weak(i.tr("Shown while a segment is moved"));
        }
        Environment::Gaps => {
            number(ui, bl::GAP_DISTANCE_KEY, "Distance", " mm");
            number(ui, bl::GAP_PERCENT_KEY, "Distance by length", " %");
            number(ui, bl::GAP_SEGMENTS_KEY, "Segmentation", "");
            number(ui, bl::GAP_ANGLE_KEY, "Rays", " °");
            ui.weak(i.tr("Shown while a segment is shrunk"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::Checked;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn the_window_s_tree_chooses_rows_and_grids_and_the_selection_is_moved_by_buttons() {
        // HDOC-004, HDOC-007, HDOC-010, HDOC-042.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, board) = crate::harness_nailboard_ui::tests::with_nailboard(tmp.path());
        let page = s.board_page(board).unwrap();
        let mut two = Vec::new();
        for (x, name) in [(0.0, "Left"), (100.0, "Right")] {
            let (id, c) = seized_core::graphics::new_element(
                page,
                seized_geom::Shape::Line {
                    a: seized_geom::pt(x, 0.0),
                    b: seized_geom::pt(x + 10.0, 0.0),
                },
            );
            s.project
                .as_mut()
                .unwrap()
                .session
                .commit("line", vec![c])
                .unwrap();
            s.name_board_element(id, name).unwrap();
            two.push(id);
        }
        let filter = |text: &str| seized_core::table_filter::parse(text).unwrap();
        s.board_tree.show_filter = true;
        s.board_tree.filter = filter("Type LIKE Drawn*");
        let mut h = Harness::builder()
            .with_size([700.0, 1400.0])
            .build_ui_state(
                |ui: &mut egui::Ui, s: &mut Checked| crate::harness_board_ui::window(s, ui.ctx()),
                s,
            );
        h.run();
        let click = |h: &mut Harness<'_, Checked>, l: &str| {
            h.get_by_label(l).click();
            h.run();
        };
        click(&mut h, "Global grid");
        click(&mut h, "Show global grid");
        assert_eq!(h.state().board_grid(page), Some(true));
        // A row, and with Ctrl another one; the filter leaves only what it names.
        click(&mut h, "Left");
        assert!(h.state().board_tree.environment.is_none());
        h.get_by_label("Right")
            .click_modifiers(egui::Modifiers::COMMAND);
        h.run();
        let ids: BTreeSet<ObjectId> = h.state().element_selection.ids.iter().copied().collect();
        assert_eq!(ids, two.iter().copied().collect());
        h.state_mut().board_tree.filter = filter("Name LIKE Le*");
        h.run();
        assert!(h.query_by_label("Right").is_none());
        // Moved by the step, about nothing else changed.
        click(&mut h, "Position");
        click(&mut h, "Move right");
        let at = |h: &Harness<'_, Checked>, e: ObjectId| {
            let doc = h.state().project_doc().unwrap();
            let shape = seized_core::graphics::shape_of(doc.get(e).unwrap());
            shape.unwrap().bounds().min.x
        };
        assert_eq!((at(&h, two[0]), at(&h, two[1])), (10.0, 110.0));
        // Hidden, a row leaves the selection.
        h.state_mut()
            .set_board_state(&two, hd::HIDDEN_KEY, true)
            .unwrap();
        h.run();
        assert!(h.state().element_selection.ids.is_empty());
    }
}
