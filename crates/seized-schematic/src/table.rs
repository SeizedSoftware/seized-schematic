//! Tables with the interaction users expect from the engineering tools this program follows
//! (T0.14; spec UI-031, UI-032 table display).
//!
//! - Double-click a header: ascending, descending, then the original order again.
//! - Drag a header separator to resize; double-click it to fit the column (egui_extras).
//!   Ctrl+click headers to select columns: resizing one of them resizes them all.
//! - Pop-up menu (right-click a header): Freeze panes (rows above the selected row stay while the rest scrolls),
//!   Unfreeze panes, Adjust column width, Column width automatic, Font size 100% (only when
//!   changed), Customize row (height, bold).
//! - Ctrl + mouse wheel scales the font.
//!
//! Widths, row height, bold, font size and frozen rows are kept per table in the user settings
//! ("dialog memory", `user.tables`), so they survive restarts and move with settings exports.
//! The caller owns the data: it draws cells and sorts rows by the [`Sort`] the table reports.

use std::collections::BTreeMap;

use eframe::egui::{self, RichText};
use egui_extras::{Column, TableBuilder};
use serde::{Deserialize, Serialize};

use crate::i18n::I18n;

/// Sorting chosen by double-clicking headers; `None` is the original order.
pub type Sort = Option<(usize, bool)>;

/// Next state of a header double-click: ascending, descending, original.
pub fn next_sort(sort: Sort, column: usize) -> Sort {
    match sort {
        Some((c, false)) if c == column => Some((column, true)),
        Some((c, true)) if c == column => None,
        _ => Some((column, false)),
    }
}

/// What a table remembers between sessions (UI-031).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TableMemory {
    /// Column widths as last arranged (empty: fit the content).
    pub widths: Vec<f32>,
    /// Columns share the available width and follow resizing.
    pub auto_width: bool,
    pub font_scale: f32,
    /// Row height in points; `None` follows the font.
    pub row_height: Option<f32>,
    pub bold: bool,
    /// Rows at the top that do not scroll.
    pub frozen_rows: usize,
    /// Columns in display order, as dragged by their headers (UI-031); empty or stale:
    /// the caller's order. Widths are kept per column, not per position.
    pub order: Vec<usize>,
    /// Columns the user hid, for tables that allow it (HWS-043).
    pub hidden: std::collections::BTreeSet<usize>,
    /// Property columns the user added after the caller's own (UI-034: Configure
    /// representation), as property keys.
    pub extra: Vec<String>,
    /// The cell last edited, display row and column (UI-031): the cursor goes back to it
    /// when the table is shown again.
    pub last_cell: Option<(usize, usize)>,
    /// The sort the user chose, for tables whose callers keep it per user (ECU-020).
    pub sort: Sort,
    /// Filter texts by column heading, for tables with a filter row (ECU-022).
    pub filters: BTreeMap<String, String>,
}

impl TableMemory {
    /// The columns shown of `n`, in display order.
    fn shown(&self, n: usize, features: &Features) -> Vec<usize> {
        let mut order = self.display_order(n);
        order.retain(|k| !(features.hideable.contains(k) && self.hidden.contains(k)));
        order
    }

    /// The display order of `n` columns.
    fn display_order(&self, n: usize) -> Vec<usize> {
        let mut sorted = self.order.clone();
        sorted.sort_unstable();
        if sorted == (0..n).collect::<Vec<_>>() {
            self.order.clone()
        } else {
            (0..n).collect()
        }
    }
}

/// What a table offers besides the common interaction.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Features {
    /// "Configure representation" in the pop-up menu (UI-034).
    pub configurable: bool,
    /// A cell cursor driven by the keyboard (UI-027): arrows move it, Enter moves down;
    /// the caller edits the cursor's cell on F2 (see [`cursor`]). Active once a cell was
    /// clicked or [`activate`] was called.
    pub keyboard: bool,
    /// The least and the greatest width of each column, for tables whose callers limit them
    /// (ECU-021); empty: no limits.
    pub limits: Vec<(f32, f32)>,
    /// The columns that can be hidden, by dragging their header off the headers or in the
    /// pop-up menu (HWS-043).
    pub hideable: Vec<usize>,
    /// How far the rows are scrolled, for a table that scrolls with another beside it
    /// (ECU-020), and whether its own scroll bar is hidden.
    pub offset: Option<f32>,
    pub no_scroll_bar: bool,
}

/// A header being dragged to another place (UI-031).
#[derive(Debug, Clone, PartialEq)]
struct HeaderDrag {
    table: String,
    /// Display position it was dragged from.
    from: usize,
}

impl Default for TableMemory {
    fn default() -> Self {
        Self {
            widths: Vec::new(),
            auto_width: false,
            font_scale: 1.0,
            row_height: None,
            bold: false,
            frozen_rows: 0,
            order: Vec::new(),
            hidden: Default::default(),
            extra: Vec::new(),
            last_cell: None,
            sort: None,
            filters: BTreeMap::new(),
        }
    }
}

/// All tables' memory, stored as TOML in `user.tables`.
pub fn parse_memory(text: &str) -> BTreeMap<String, TableMemory> {
    toml::from_str(text).unwrap_or_default()
}

pub fn memory_text(all: &BTreeMap<String, TableMemory>) -> String {
    toml::to_string(all).expect("table memory serializes")
}

/// UI state of a table between frames that is not remembered across sessions; kept in egui's
/// memory under the table's id.
#[derive(Debug, Clone, Default, PartialEq)]
struct TableUi {
    /// Open "Customize row" dialog: height and bold being edited.
    customize_row: Option<(f32, bool)>,
    /// Fit every column to its content on the next frame.
    fit_columns: bool,
    /// Store the widths measured in the next frame (after a fit).
    save_next: bool,
    /// The user is resizing columns: their widths changed while a button was down.
    resizing: bool,
    /// Widths of the previous frame.
    last_widths: Vec<f32>,
    /// Keyboard cell cursor: display row and column (the caller's index).
    cursor: Option<(usize, usize)>,
    /// The keyboard drives this table.
    active: bool,
    /// The cursor row last reported to the caller.
    reported_row: Option<usize>,
    /// The last edited cell was looked up (once a table is shown).
    restored: bool,
    /// Columns selected by Ctrl-clicking their headers (caller's indices): resizing one
    /// resizes them all (UI-031).
    selected_columns: std::collections::BTreeSet<usize>,
    /// Lay the columns out again with the remembered widths on the next frame.
    apply_widths: bool,
    /// Rows that fit in the table, for Page Up and Page Down.
    page: usize,
}

fn state_id(id: &str) -> egui::Id {
    egui::Id::unique(("table_ui", id))
}

/// A change asked for from outside the table; applied when it is next drawn (a change made
/// while it is being drawn would be overwritten when it stores its state).
#[derive(Debug, Clone, Copy, PartialEq)]
enum Request {
    /// Take the keyboard, the cursor on this row.
    Activate(usize),
    /// Move the cursor down one row.
    Down,
}

fn request(ctx: &egui::Context, id: &str, r: Request) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(("table_request", id)), r));
}

/// Gives table `id` the keyboard, its cursor on display row `row` (keeping the column).
pub fn activate(ctx: &egui::Context, id: &str, row: usize) {
    request(ctx, id, Request::Activate(row));
}

/// Moves table `id`'s cursor down one row, as Enter does after an edit (UI-027); the cell
/// left is remembered as the last edited one (UI-031).
pub fn cursor_down(ctx: &egui::Context, id: &str) {
    request(ctx, id, Request::Down);
}

/// The cell under table `id`'s cursor (display row, column) while it has the keyboard.
pub fn cursor(ctx: &egui::Context, id: &str) -> Option<(usize, usize)> {
    ctx.data(|d| d.get_temp::<TableUi>(state_id(id)))
        .filter(|s| s.active)
        .and_then(|s| s.cursor)
}

/// What the table reports back to its caller this frame.
#[derive(Debug, Default)]
pub struct TableOutput {
    /// A header was double-clicked: the new sort.
    pub sort_changed: Option<Sort>,
    /// The memory changed and should be stored.
    pub memory_changed: bool,
    /// "Configure representation" was chosen (UI-034).
    pub configure: bool,
    /// The keyboard moved the cursor to this display row.
    pub cursor_row: Option<usize>,
    /// How far the rows are scrolled.
    pub offset: f32,
}

/// Fits the column widths of `memory` to `texts` (one list of cell texts per column, its
/// heading first) by the configurator's sizing preferences (ECA-021): with `OnOpen` once, when
/// no widths are kept yet; with `OnRefresh` whenever the texts change. Columns wider than
/// `preferred` are shrunk to it and regain the room the table has left. Whether it changed
/// the widths.
pub fn fit_to_content(
    ui: &egui::Ui,
    id: &str,
    memory: &mut TableMemory,
    texts: &[Vec<String>],
    sizing: seized_core::config_prefs::ColumnSizing,
    preferred: f32,
) -> bool {
    use seized_core::config_prefs::ColumnSizing;
    if memory.auto_width {
        return false;
    }
    let hash = {
        use std::hash::{Hash, Hasher};
        let mut h = std::hash::DefaultHasher::new();
        texts.hash(&mut h);
        h.finish()
    };
    let seen_id = egui::Id::unique(("table_fitted", id));
    let seen: Option<u64> = ui.data(|d| d.get_temp(seen_id));
    let due = match sizing {
        ColumnSizing::Off => false,
        ColumnSizing::OnOpen => memory.widths.is_empty() && seen.is_none(),
        ColumnSizing::OnRefresh => seen != Some(hash),
    };
    if !due {
        return false;
    }
    ui.data_mut(|d| d.insert_temp(seen_id, hash));
    let font = egui::TextStyle::Body.resolve(ui.style());
    let pad = 2.0 * ui.spacing().button_padding.x + ui.spacing().item_spacing.x;
    let content: Vec<f32> = texts
        .iter()
        .map(|column| {
            column
                .iter()
                .map(|t| {
                    ui.painter()
                        .layout_no_wrap(t.clone(), font.clone(), egui::Color32::WHITE)
                        .size()
                        .x
                })
                .fold(0.0, f32::max)
                + pad
        })
        .collect();
    memory.widths =
        seized_core::config_prefs::fit_columns(&content, preferred, ui.available_width());
    true
}

/// Fonts scale between half and three times their size.
const FONT_SCALE: std::ops::RangeInclusive<f32> = 0.5..=3.0;

/// Draws a table: `titles` are the column headers, `rows` the number of rows in display
/// order, `selected` the selected row (for Freeze panes), and `cell` draws one cell
/// `(row, column)`. Frozen rows are the first `memory.frozen_rows` display rows. Columns
/// are always the caller's indices, whatever order the user dragged them into.
#[allow(clippy::too_many_arguments)]
pub fn show(
    ui: &mut egui::Ui,
    i: &I18n,
    id: &str,
    titles: &[String],
    sort: Sort,
    memory: &mut TableMemory,
    rows: usize,
    selected: Option<usize>,
    features: Features,
    mut cell: impl FnMut(&mut egui::Ui, usize, usize),
) -> TableOutput {
    let mut out = TableOutput::default();
    let state_id = state_id(id);
    let mut state: TableUi = ui.data(|d| d.get_temp(state_id)).unwrap_or_default();
    let state = &mut state;
    let order = memory.shown(titles.len(), &features);
    let request_id = egui::Id::unique(("table_request", id));
    let pending = ui.data_mut(|d| {
        let r = d.get_temp::<Request>(request_id);
        d.remove::<Request>(request_id);
        r
    });
    match pending {
        Some(Request::Activate(row)) => {
            state.active = true;
            state.cursor = Some((row, state.cursor.map_or(usize::MAX, |(_, c)| c)));
        }
        Some(Request::Down) => {
            if let Some((r, c)) = state.cursor {
                state.cursor = Some((r + 1, c));
                if memory.last_cell != Some((r, c)) {
                    memory.last_cell = Some((r, c));
                    out.memory_changed = true;
                }
            }
        }
        None => {}
    }
    // UI-031: shown again, the table has the keyboard on the cell last edited (a click
    // elsewhere takes it away, as ever).
    let mut restored = None;
    if features.keyboard
        && !std::mem::replace(&mut state.restored, true)
        && state.cursor.is_none()
        && let Some((r, c)) = memory.last_cell.filter(|_| rows > 0)
    {
        let r = r.min(rows - 1);
        state.cursor = Some((r, c));
        state.active = true;
        restored = Some(r);
    }
    let scroll_to = if features.keyboard {
        keyboard(ui, state, &order, rows, selected, &mut out).or(restored)
    } else {
        None
    };
    // Ctrl + mouse wheel scales the font (UI-031). egui reports Ctrl+wheel as a zoom gesture
    // (also pinch), not as scrolling, so the table does not scroll meanwhile.
    if ui.ui_contains_pointer() {
        let zoom = ui.input(|inp| inp.zoom_delta());
        if (zoom - 1.0).abs() > f32::EPSILON {
            let scale = (memory.font_scale * zoom).clamp(*FONT_SCALE.start(), *FONT_SCALE.end());
            if (scale - memory.font_scale).abs() > f32::EPSILON {
                memory.font_scale = scale;
                out.memory_changed = true;
            }
        }
    }
    let scale = memory.font_scale;
    ui.scope(|ui| {
        if (scale - 1.0).abs() > f32::EPSILON {
            for font in ui.style_mut().text_styles.values_mut() {
                font.size *= scale;
            }
        }
        if memory.bold {
            ui.visuals_mut().override_text_color = Some(ui.visuals().strong_text_color());
        }
        let text_h = ui.text_style_height(&egui::TextStyle::Body);
        let row_h = memory
            .row_height
            .unwrap_or(text_h + 2.0 * ui.spacing().button_padding.y)
            .max(text_h);
        let frozen = memory.frozen_rows.min(rows);
        let n = titles.len();
        let column = |k: usize, mem: &TableMemory, fit: bool| -> Column {
            let (min, max) = features.limits.get(k).copied().unwrap_or((30.0, f32::INFINITY));
            if mem.auto_width {
                Column::remainder()
                    .range(min.max(40.0).min(max)..=max)
                    .resizable(true)
                    .clip(true)
            } else {
                let c = match mem.widths.get(k) {
                    Some(w) if !fit => Column::initial(*w),
                    _ => Column::auto(),
                };
                c.range(min..=max).resizable(true).clip(true)
            }
        };
        // One table, so automatic widths measure the real cells. Frozen rows are drawn in
        // the sticky header, under the titles: they share the columns and never scroll.
        let fit = std::mem::take(&mut state.fit_columns);
        let save_now = std::mem::take(&mut state.save_next);
        let spacing = ui.spacing().item_spacing.y;
        let header_h = row_h + frozen as f32 * (row_h + spacing);
        let (pointer_down, released) =
            ui.input(|inp| (inp.pointer.any_down(), inp.pointer.any_released()));
        let mut table = TableBuilder::new(ui)
            .id_salt(id)
            .striped(true)
            .auto_shrink([false, false])
            .cell_layout(egui::Layout::left_to_right(egui::Align::Center));
        for &k in &order {
            table = table.column(column(k, memory, fit));
        }
        if fit || std::mem::take(&mut state.apply_widths) {
            table.reset();
        }
        if let Some(r) = scroll_to {
            table = table.scroll_to_row(r, None);
        }
        if let Some(y) = features.offset {
            table = table.vertical_scroll_offset(y);
        }
        if features.no_scroll_bar {
            table = table.scroll_bar_visibility(
                egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
            );
        }
        let mut clicked_cell = None;
        let cursor = state.cursor.filter(|_| state.active && features.keyboard);
        let mut widths = Vec::new();
        let mut moved: Option<(usize, usize)> = None;
        let mut hide: Option<usize> = None;
        let scrolled = table
            .header(header_h, |mut header| {
                for (d, &k) in order.iter().enumerate() {
                    let title = &titles[k];
                    let arrow = match sort {
                        Some((c, false)) if c == k => " ⏶",
                        Some((c, true)) if c == k => " ⏷",
                        _ => "",
                    };
                    header.col(|ui| {
                        ui.vertical(|ui| {
                            // Behind the label: the highlight of a selected column.
                            let highlight = ui.painter().add(egui::Shape::Noop);
                            // The label senses the clicks (the cell itself only senses hover)
                            // and drags: a header dropped on another takes its place.
                            let resp = ui
                                .add_sized(
                                    egui::vec2(ui.available_width(), row_h),
                                    egui::Label::new(
                                        RichText::new(format!("{title}{arrow}")).strong(),
                                    )
                                    .sense(egui::Sense::click_and_drag())
                                    .selectable(false),
                                )
                                .on_hover_text(
                                    i.tr("Double-click to sort; drag to move the column; Ctrl+click to select columns resized together"),
                                );
                            if resp.double_clicked() {
                                out.sort_changed = Some(next_sort(sort, k));
                            } else if resp.clicked() {
                                // Ctrl+click selects columns to resize together (UI-031);
                                // a plain click clears that selection.
                                if ui.input(|inp| inp.modifiers.command) {
                                    if !state.selected_columns.remove(&k) {
                                        state.selected_columns.insert(k);
                                    }
                                } else {
                                    state.selected_columns.clear();
                                }
                            }
                            if state.selected_columns.contains(&k) {
                                ui.painter().set(
                                    highlight,
                                    egui::Shape::rect_filled(
                                        resp.rect,
                                        2.0,
                                        ui.visuals().selection.bg_fill,
                                    ),
                                );
                            }
                            if resp.drag_started() {
                                resp.dnd_set_drag_payload(HeaderDrag {
                                    table: id.to_string(),
                                    from: d,
                                });
                            }
                            // Let go below or above the headers, the column goes.
                            if features.hideable.contains(&k)
                                && resp.drag_stopped()
                                && ui
                                    .input(|inp| inp.pointer.interact_pos())
                                    .is_some_and(|p| !resp.rect.y_range().expand(row_h).contains(p.y))
                            {
                                hide = Some(k);
                            }
                            if let Some(p) = crate::widgets::dropped::<HeaderDrag>(&resp)
                                && p.table == id
                                && p.from != d
                            {
                                moved = Some((p.from, d));
                            }
                            // The table's own menu is on the header; rows keep their menus.
                            resp.context_menu(|ui| {
                                table_menu(ui, i, memory, state, selected, (titles, &features), &mut out)
                            });
                            for r in 0..frozen {
                                ui.allocate_ui_with_layout(
                                    egui::vec2(ui.available_width(), row_h),
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| cell(ui, r, k),
                                );
                            }
                        });
                    });
                }
            })
            .body(|body| {
                // Widths in display order; kept per column.
                let shown = body.widths();
                // A hidden column keeps the width it had.
                widths = (0..n)
                    .map(|k| memory.widths.get(k).copied().unwrap_or(100.0))
                    .collect();
                for (d, &k) in order.iter().enumerate() {
                    widths[k] = shown.get(d).copied().unwrap_or_default();
                }
                body.rows(row_h, rows - frozen, |mut row| {
                    let r = row.index() + frozen;
                    for &k in &order {
                        row.col(|ui| {
                            cell(ui, r, k);
                            let rect = ui.max_rect();
                            if ui.input(|inp| inp.pointer.primary_pressed())
                                && ui.rect_contains_pointer(rect)
                            {
                                clicked_cell = Some((r, k));
                            }
                            if cursor == Some((r, k)) {
                                ui.painter().rect_stroke(
                                    rect,
                                    2.0,
                                    ui.visuals().selection.stroke,
                                    egui::StrokeKind::Inside,
                                );
                            }
                        });
                    }
                });
            });
        state.page = (scrolled.inner_rect.height() / (row_h + spacing)) as usize;
        out.offset = scrolled.state.unclamped_offset().y;
        if features.keyboard && ui.input(|inp| inp.pointer.primary_pressed()) {
            // A click on a cell gives the table the keyboard; one elsewhere takes it away.
            state.active = clicked_cell.is_some();
            if let Some((r, _)) = clicked_cell {
                // The click selected its row itself (perhaps with Ctrl or Shift).
                state.cursor = clicked_cell;
                state.reported_row = Some(r);
            }
        }
        if let Some((from, to)) = moved {
            // Among all the columns, the hidden ones too.
            let mut all = memory.display_order(n);
            let place = |all: &[usize], k: usize| all.iter().position(|x| *x == k);
            if let (Some(a), Some(b)) = (place(&all, order[from]), place(&all, order[to])) {
                let k = all.remove(a);
                all.insert(b, k);
                memory.order = all;
                out.memory_changed = true;
            }
        }
        if let Some(k) = hide {
            memory.hidden.insert(k);
            out.memory_changed = true;
        }
        // Only widths the user arranged are remembered: a drag of a header separator
        // (or its double-click) or "Adjust column width". Widths the table measured by itself
        // are not; remembered there, the narrow widths of a still empty table would stick.
        if !state.last_widths.is_empty()
            && widths != state.last_widths
            && (pointer_down || released)
        {
            state.resizing = true;
        }
        let user_done = state.resizing && !pointer_down;
        if user_done && !memory.auto_width {
            widths = resize_together(&widths, &memory.widths, &state.selected_columns);
            state.apply_widths = widths != state.last_widths;
        }
        if !memory.auto_width && (user_done || save_now) && widths != memory.widths {
            memory.widths = widths.clone();
            out.memory_changed = true;
        }
        if !pointer_down {
            state.resizing = false;
        }
        state.save_next = fit;
        state.last_widths = widths;
    });
    customize_row_window(ui.ctx(), i, id, memory, state, &mut out);
    let state = state.clone();
    ui.data_mut(|d| d.insert_temp(state_id, state));
    out
}

/// The widths after a resize (UI-031): when the column resized is one of several
/// `selected`, the others take its new width. `before` are the widths before the resize.
fn resize_together(
    widths: &[f32],
    before: &[f32],
    selected: &std::collections::BTreeSet<usize>,
) -> Vec<f32> {
    let mut out = widths.to_vec();
    let changed = selected
        .iter()
        .filter_map(|&k| {
            let (now, was) = (*widths.get(k)?, *before.get(k)?);
            ((now - was).abs() > 0.5).then_some((k, (now - was).abs()))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(k, _)| k);
    if selected.len() > 1
        && let Some(c) = changed
    {
        for &k in selected {
            if let Some(w) = out.get_mut(k) {
                *w = widths[c];
            }
        }
    }
    out
}

/// The cell cursor's keys (UI-027), when the table has the keyboard and no field or pop-up
/// does. Returns the row to scroll to.
fn keyboard(
    ui: &egui::Ui,
    state: &mut TableUi,
    order: &[usize],
    rows: usize,
    selected: Option<usize>,
    out: &mut TableOutput,
) -> Option<usize> {
    let busy = ui.ctx().memory(|m| m.focused().is_some()) || egui::Popup::is_any_open(ui.ctx());
    if !state.active || busy || rows == 0 || order.is_empty() {
        return None;
    }
    let (row, col) = state.cursor.unwrap_or((selected.unwrap_or(0), order[0]));
    // A column the table no longer has (or none yet): the first.
    let pos = order.iter().position(|k| *k == col).unwrap_or(0);
    let (mut row, mut pos) = (row.min(rows - 1), pos);
    let key = |k| {
        ui.ctx()
            .input_mut(|inp| inp.consume_key(egui::Modifiers::NONE, k))
    };
    use egui::Key;
    let moved_row = if key(Key::ArrowDown) || key(Key::Enter) {
        row = (row + 1).min(rows - 1);
        true
    } else if key(Key::ArrowUp) {
        row = row.saturating_sub(1);
        true
    } else if key(Key::PageDown) {
        row = (row + state.page.max(1)).min(rows - 1);
        true
    } else if key(Key::PageUp) {
        row = row.saturating_sub(state.page.max(1));
        true
    } else {
        false
    };
    if key(Key::ArrowRight) {
        pos = (pos + 1).min(order.len() - 1);
    } else if key(Key::ArrowLeft) {
        pos = pos.saturating_sub(1);
    }
    state.cursor = Some((row, order[pos]));
    // Also a move made from outside (Enter after an edit, see `cursor_down`).
    if state.reported_row != Some(row) {
        state.reported_row = Some(row);
        out.cursor_row = Some(row);
        return Some(row);
    }
    moved_row.then_some(row)
}

/// The table pop-up menu (UI-032, table display).
fn table_menu(
    ui: &mut egui::Ui,
    i: &I18n,
    memory: &mut TableMemory,
    state: &mut TableUi,
    selected: Option<usize>,
    (titles, features): (&[String], &Features),
    out: &mut TableOutput,
) {
    let freeze_at = selected.filter(|r| *r > 0);
    if ui
        .add_enabled(freeze_at.is_some(), egui::Button::new(i.tr("Freeze panes")))
        .on_disabled_hover_text(i.tr("Select a row below the rows to keep in place"))
        .clicked()
        && let Some(r) = freeze_at
    {
        memory.frozen_rows = r;
        out.memory_changed = true;
        ui.close();
    }
    if ui
        .add_enabled(
            memory.frozen_rows > 0,
            egui::Button::new(i.tr("Unfreeze panes")),
        )
        .clicked()
    {
        memory.frozen_rows = 0;
        out.memory_changed = true;
        ui.close();
    }
    ui.separator();
    if ui.button(i.tr("Adjust column width")).clicked() {
        memory.auto_width = false;
        state.fit_columns = true;
        out.memory_changed = true;
        ui.close();
    }
    let mut auto = memory.auto_width;
    if ui
        .checkbox(&mut auto, i.tr("Column width automatic"))
        .clicked()
    {
        // Switching it off brings back the last arranged widths (kept in `widths`).
        memory.auto_width = auto;
        out.memory_changed = true;
        ui.close();
    }
    if (memory.font_scale - 1.0).abs() > f32::EPSILON && ui.button(i.tr("Font size 100%")).clicked()
    {
        memory.font_scale = 1.0;
        out.memory_changed = true;
        ui.close();
    }
    if ui.button(i.tr("Customize row…")).clicked() {
        let h = memory.row_height.unwrap_or(20.0);
        state.customize_row = Some((h, memory.bold));
        ui.close();
    }
    if features.hideable.is_empty() {
        if !memory.order.is_empty() && ui.button(i.tr("Original column order")).clicked() {
            memory.order.clear();
            out.memory_changed = true;
            ui.close();
        }
    } else {
        ui.menu_button(i.tr("Customize columns"), |ui| {
            for &k in &features.hideable {
                let mut on = !memory.hidden.contains(&k);
                if ui.checkbox(&mut on, &titles[k]).changed() {
                    if on {
                        memory.hidden.remove(&k);
                    } else {
                        memory.hidden.insert(k);
                    }
                    out.memory_changed = true;
                }
            }
        });
        if ui.button(i.tr("Reset columns")).clicked() {
            memory.order.clear();
            memory.hidden.clear();
            memory.widths.clear();
            state.fit_columns = true;
            out.memory_changed = true;
            ui.close();
        }
    }
    if features.configurable {
        ui.separator();
        if ui.button(i.tr("Configure representation…")).clicked() {
            out.configure = true;
            ui.close();
        }
    }
}

/// "Customize row": row height and bold (UI-031).
fn customize_row_window(
    ctx: &egui::Context,
    i: &I18n,
    id: &str,
    memory: &mut TableMemory,
    state: &mut TableUi,
    out: &mut TableOutput,
) {
    let Some((mut h, mut bold)) = state.customize_row else {
        return;
    };
    let mut keep = true;
    let id = egui::Id::unique((id, "customize_row"));
    crate::help::name_dialog(ctx, id, "customize_row");
    egui::Window::new(i.tr("Customize row"))
        .id(id)
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Row height"));
                ui.add(
                    egui::DragValue::new(&mut h)
                        .range(12.0..=120.0)
                        .suffix(" pt"),
                )
                .labelled_by(l.id);
            });
            ui.checkbox(&mut bold, i.tr("Bold"));
            ui.horizontal(|ui| {
                if ui.button(i.tr("OK")).clicked() {
                    memory.row_height = Some(h);
                    memory.bold = bold;
                    out.memory_changed = true;
                    keep = false;
                }
                if ui.button(i.tr("Cancel")).clicked() {
                    keep = false;
                }
            });
        });
    state.customize_row = keep.then_some((h, bold));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_fit_their_content_as_the_preferences_say() {
        // ECA-021: off never, on open once, on refresh when the content changes.
        use seized_core::config_prefs::ColumnSizing;
        #[derive(Default)]
        struct T {
            memory: TableMemory,
            texts: Vec<Vec<String>>,
            sizing: Option<ColumnSizing>,
            fitted: usize,
        }
        let long = "a very long cell text that needs much more room than the rest".to_string();
        let mut h = egui_kittest::Harness::builder()
            .with_size(egui::vec2(300.0, 200.0))
            .build_ui_state(
                |ui, t: &mut T| {
                    if let Some(sizing) = t.sizing
                        && fit_to_content(ui, "t", &mut t.memory, &t.texts, sizing, 100.0)
                    {
                        t.fitted += 1;
                    }
                },
                T {
                    texts: vec![vec!["A".into(), long.clone()], vec!["B".into(), "x".into()]],
                    sizing: Some(ColumnSizing::Off),
                    ..T::default()
                },
            );
        h.run();
        assert_eq!(h.state().fitted, 0);
        h.state_mut().sizing = Some(ColumnSizing::OnOpen);
        h.run();
        let w = h.state().memory.widths.clone();
        assert_eq!(h.state().fitted, 1, "once");
        assert_eq!(w.len(), 2);
        // The long column was shrunk to 100 and regained room, short of its content.
        assert!(w[0] > 100.0 && w[0] <= 300.0, "{w:?}");
        h.state_mut().texts[1][1] = "changed".into();
        h.run();
        assert_eq!(h.state().fitted, 1, "on open: not again");
        h.state_mut().sizing = Some(ColumnSizing::OnRefresh);
        h.run();
        assert_eq!(h.state().fitted, 2, "the content changed since");
        h.run();
        assert_eq!(h.state().fitted, 2, "unchanged: not again");
    }

    #[test]
    fn header_double_clicks_cycle_ascending_descending_original() {
        let s = next_sort(None, 1);
        assert_eq!(s, Some((1, false)));
        let s = next_sort(s, 1);
        assert_eq!(s, Some((1, true)));
        assert_eq!(next_sort(s, 1), None, "third double-click: original order");
        assert_eq!(
            next_sort(Some((0, true)), 2),
            Some((2, false)),
            "another column starts ascending"
        );
    }

    #[test]
    fn selected_columns_are_resized_together() {
        // UI-031: dragging one of several selected columns' separator resizes them all.
        let sel = std::collections::BTreeSet::from([0, 2]);
        let before = [100.0, 80.0, 60.0];
        assert_eq!(
            resize_together(&[150.0, 80.0, 60.0], &before, &sel),
            [150.0, 80.0, 150.0]
        );
        // A column outside the selection resizes alone.
        assert_eq!(
            resize_together(&[100.0, 120.0, 60.0], &before, &sel),
            [100.0, 120.0, 60.0]
        );
        let one = std::collections::BTreeSet::from([0]);
        assert_eq!(
            resize_together(&[150.0, 80.0, 60.0], &before, &one),
            [150.0, 80.0, 60.0]
        );
    }

    #[test]
    fn memory_round_trips_and_tolerates_old_text() {
        let mut all = BTreeMap::new();
        all.insert(
            "nav_list".to_string(),
            TableMemory {
                widths: vec![120.0, 200.0],
                frozen_rows: 2,
                font_scale: 1.5,
                ..Default::default()
            },
        );
        assert_eq!(parse_memory(&memory_text(&all)), all);
        assert!(parse_memory("not toml [").is_empty());
        let partial = parse_memory("[t]\nbold = true\n");
        assert_eq!(partial["t"].font_scale, 1.0, "missing fields take defaults");
    }
}
