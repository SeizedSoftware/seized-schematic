//! The tables of form pages (T11.45, ADR-0177; spec ECU-019 to ECU-022): the static grid of
//! cells and the data table with its sorting, filters, selection, clipboard and fixed columns.

use super::*;
use std::borrow::Cow;

/// The horizontal alignment `align` names (left, center or centre, right).
fn align_of(align: Option<&str>) -> egui::Align {
    match align.map(|a| a.trim().to_ascii_lowercase()).as_deref() {
        Some("center" | "centre") => egui::Align::Center,
        Some("right") => egui::Align::Max,
        _ => egui::Align::Min,
    }
}

/// The settings of each of a table's `columns` columns (ECU-019): a `col` over its
/// `colGroup`, spans repeated.
fn column_specs(t: &cfm::Table, columns: usize) -> Vec<cfm::ColSpec> {
    let mut out = Vec::new();
    for g in &t.colgroups {
        if g.cols.is_empty() {
            for _ in 0..g.spec.span.max(1) {
                out.push(g.spec.clone());
            }
        } else {
            for c in &g.cols {
                let merged = cfm::ColSpec {
                    span: 1,
                    width: c.width.clone().or_else(|| g.spec.width.clone()),
                    align: c.align.clone().or_else(|| g.spec.align.clone()),
                    valign: c.valign.clone().or_else(|| g.spec.valign.clone()),
                    bcolor: c.bcolor.clone().or_else(|| g.spec.bcolor.clone()),
                    readonly: c.readonly.clone().or_else(|| g.spec.readonly.clone()),
                };
                for _ in 0..c.span.max(1) {
                    out.push(merged.clone());
                }
            }
        }
    }
    out.resize(columns.max(out.len()), cfm::ColSpec::default());
    out.truncate(columns);
    out
}

/// A cell of a table with what it is drawn for: its component, the class its page is from and
/// the variables bound around it.
struct Cell<'c> {
    td: Cow<'c, cfm::Td>,
    this: ObjectId,
    class: Option<ObjectId>,
    vars: BTreeMap<String, Datum>,
    /// Whether the include it came with is read-only.
    ro: bool,
}

impl Cell<'_> {
    /// Runs `with` on the page as this cell sees it.
    fn within<R>(&self, p: &mut Page, with: impl FnOnce(&mut Page) -> R) -> R {
        let outer = (
            p.this,
            p.class,
            std::mem::replace(&mut p.vars, self.vars.clone()),
        );
        (p.this, p.class) = (self.this, self.class);
        let r = with(p);
        (p.this, p.class, p.vars) = outer;
        r
    }
}

/// The cells of a table in the order they fill it (ECU-019, ECU-027): a loop emits its cells
/// once per item, an include those of another page for that page's component.
fn flatten_cells<'c>(
    p: &mut Page,
    cells: &'c [cfm::Cells],
    ro: bool,
    out: &mut Vec<Cell<'c>>,
) -> Result<(), String> {
    for c in cells {
        match c {
            cfm::Cells::Td(td) => out.push(Cell {
                td: Cow::Borrowed(td),
                this: p.this,
                class: p.class,
                vars: p.vars.clone(),
                ro,
            }),
            cfm::Cells::Loop {
                receiver,
                variable,
                cells,
            } => {
                for item in p.scope().list(receiver)? {
                    let outer = p.vars.clone();
                    if let Some(name) = variable {
                        p.vars.insert(name.clone(), item);
                    }
                    let r = flatten_cells(p, cells, ro, out);
                    p.vars = outer;
                    r?;
                }
            }
            cfm::Cells::Include {
                reference,
                receiver,
                readonly,
                visible,
            } => {
                if !cfm::flag(&p.scope(), visible, true)? {
                    continue;
                }
                let ro = cfm::readonly(&p.scope(), readonly.as_deref(), ro)?;
                let (target, form) = included(p, reference, receiver)?;
                let cells = cfm::page_cells(&form.children);
                let outer = (p.this, p.class, p.depth);
                (p.this, p.class) = (target, form.class);
                p.depth += 1;
                let mut own = Vec::new();
                let r = cfm::readonly(&p.scope(), form.readonly.as_deref(), ro)
                    .and_then(|ro| flatten_cells(p, &cells, ro, &mut own));
                (p.this, p.class, p.depth) = outer;
                r?;
                out.extend(own.into_iter().map(|c| Cell {
                    td: Cow::Owned(c.td.into_owned()),
                    ..c
                }));
            }
        }
    }
    Ok(())
}

/// How a static table's cells are drawn.
#[derive(Clone, Copy)]
struct CellLook {
    padding: f32,
    border: f32,
    border_color: egui::Color32,
    /// The table's read-only state, which cells and columns may override.
    ro: bool,
}

/// One cell of a static table in `rect`; its height.
fn draw_cell(
    ui: &mut egui::Ui,
    p: &mut Page,
    td: &cfm::Td,
    spec: &cfm::ColSpec,
    look: &CellLook,
    rect: egui::Rect,
    path: &str,
) -> Result<f32, String> {
    if !cfm::flag(&p.scope(), &td.visible, true)? {
        return Ok(0.0);
    }
    let ro = cfm::readonly(
        &p.scope(),
        td.readonly.as_deref().or(spec.readonly.as_deref()),
        look.ro,
    )?;
    // A row is as high as its highest cell, which is known once all are drawn: the last
    // frame's heights place the content and fill the cell.
    let memory = egui::Id::unique(("config_form_cell", p.this, p.key, path));
    let (cell, content) = ui
        .data(|d| d.get_temp::<(f32, f32)>(memory))
        .unwrap_or((rect.height(), 0.0));
    let full =
        egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), cell.max(rect.height())));
    let spare = if content > 0.0 {
        (full.height() - content - 2.0 * look.padding).max(0.0)
    } else {
        0.0
    };
    let shift = match td
        .valign
        .as_deref()
        .or(spec.valign.as_deref())
        .map(|a| a.trim().to_ascii_lowercase())
        .as_deref()
    {
        Some("top") => 0.0,
        Some("bottom") => spare,
        _ => spare / 2.0,
    };
    if let Some(bc) = td.bcolor.as_deref().or(spec.bcolor.as_deref()) {
        ui.painter().rect_filled(full, 0.0, color32(bc)?);
    }
    if look.border > 0.0 {
        ui.painter().rect_stroke(
            full,
            0.0,
            egui::Stroke::new(look.border, look.border_color),
            egui::StrokeKind::Inside,
        );
    }
    let align = align_of(td.align.as_deref().or(spec.align.as_deref()));
    let child = ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(egui::Rect::from_min_max(
                full.min + egui::vec2(look.padding, look.padding + shift),
                full.max - egui::Vec2::splat(look.padding),
            ))
            .layout(egui::Layout::top_down(align)),
        |ui| elements(ui, p, &td.children, ro, path),
    );
    let content = child.response.rect.height();
    ui.data_mut(|d| d.insert_temp(memory, (cell, content)));
    Ok(content + 2.0 * look.padding)
}

/// A static table (ECU-019): cells flowing left to right and down over `columns` columns,
/// merged by their spans, sized by the columns' widths (pixels, percentages, shares) and
/// aligned by the cell, else its column.
pub(super) fn static_table(
    ui: &mut egui::Ui,
    p: &mut Page,
    t: &cfm::Table,
    ro: bool,
    path: &str,
) -> Result<(), String> {
    let columns = cfm::text_attr(&p.scope(), &t.columns)?
        .trim()
        .parse::<usize>()
        .map_err(|_| format!("{} is no number of columns", t.columns))?
        .max(1);
    let mut cells = Vec::new();
    flatten_cells(p, &t.cells, false, &mut cells)?;
    let mut spans = Vec::new();
    for c in &cells {
        let (cs, rs) = c.within(p, |p| {
            (
                number_attr(&p.scope(), c.td.colspan.as_deref()),
                number_attr(&p.scope(), c.td.rowspan.as_deref()),
            )
        });
        spans.push((
            cs?.unwrap_or(1.0).max(1.0) as usize,
            rs?.unwrap_or(1.0).max(1.0) as usize,
        ));
    }
    let places = cfm::grid(columns, &spans);
    let specs = column_specs(t, columns);
    let available = ui.available_width();
    let total = match t.width.as_deref().map(str::trim) {
        Some(w) if w.ends_with('%') => {
            available * w.trim_end_matches('%').parse::<f32>().unwrap_or(100.0) / 100.0
        }
        Some(w) => w.parse::<f32>().unwrap_or(available),
        None => available,
    };
    let spacing = number_attr(&p.scope(), t.cell_spacing.as_deref())?.unwrap_or(2.0);
    let look = CellLook {
        padding: number_attr(&p.scope(), t.cell_padding.as_deref())?.unwrap_or(2.0),
        border: number_attr(&p.scope(), t.border.as_deref())?.unwrap_or(0.0),
        border_color: match t.bocolor.as_deref() {
            Some(c) => color32(c)?,
            None => ui.visuals().widgets.noninteractive.bg_stroke.color,
        },
        ro,
    };
    let widths = cfm::column_widths(
        (total - spacing * (columns as f32 + 1.0)).max(0.0),
        &specs.iter().map(|s| s.width.clone()).collect::<Vec<_>>(),
    );
    // The table stands in the enclosing element as `align` says.
    let shift = match align_of(t.align.as_deref()) {
        egui::Align::Center => ((available - total) / 2.0).max(0.0),
        egui::Align::Max => (available - total).max(0.0),
        egui::Align::Min => 0.0,
    };
    let start = ui.cursor().min;
    let origin = start + egui::vec2(shift, 0.0);
    let x_of = |c: usize| origin.x + spacing * (c as f32 + 1.0) + widths[..c].iter().sum::<f32>();
    let span_width = |c: usize, n: usize| {
        widths[c..(c + n).min(columns)].iter().sum::<f32>() + spacing * (n as f32 - 1.0)
    };
    let rows = places
        .iter()
        .zip(&spans)
        .map(|((r, _), (_, rs))| r + rs)
        .max()
        .unwrap_or(0);
    let mut heights = vec![0.0f32; rows];
    let mut tops = vec![0.0f32; rows + 1];
    tops[0] = origin.y + spacing;
    let draw = |ui: &mut egui::Ui, p: &mut Page, k: usize, rect: egui::Rect| {
        let row = t.rows.get(places[k].0).and_then(|r| r.readonly.as_deref());
        let look = CellLook {
            ro: cfm::readonly(&p.scope(), row, look.ro)? || cells[k].ro,
            ..look
        };
        cells[k].within(p, |p| {
            draw_cell(
                ui,
                p,
                &cells[k].td,
                &specs[places[k].1],
                &look,
                rect,
                &format!("{path}.td{k}"),
            )
        })
    };
    // Cells are drawn row by row once their row's top is known; a cell spanning rows is
    // drawn when the last of them is, over all of them.
    let settle = |ui: &egui::Ui, p: &Page, k: usize, height: f32| {
        let memory = egui::Id::unique((
            "config_form_cell",
            p.this,
            p.key,
            format!("{path}.td{k}").as_str(),
        ));
        ui.data_mut(|d| {
            if let Some((cell, content)) = d.get_temp::<(f32, f32)>(memory)
                && (cell - height).abs() > 0.5
            {
                d.insert_temp(memory, (height, content));
                return true;
            }
            false
        })
    };
    let mut unsettled = false;
    for r in 0..rows {
        let top = tops[r];
        let mut h = t.rows.get(r).and_then(|s| s.height).unwrap_or(0.0);
        let fixed = h;
        for k in 0..places.len() {
            let ((cr, c), (cs, rs)) = (places[k], spans[k]);
            if cr == r && rs == 1 {
                let rect = egui::Rect::from_min_size(
                    egui::pos2(x_of(c), top),
                    egui::vec2(span_width(c, cs), fixed.max(ui.spacing().interact_size.y)),
                );
                h = h.max(draw(ui, p, k, rect)?);
            }
        }
        heights[r] = h.max(ui.spacing().interact_size.y);
        tops[r + 1] = top + heights[r] + spacing;
        for k in 0..places.len() {
            if places[k].0 == r && spans[k].1 == 1 {
                unsettled |= settle(ui, p, k, heights[r]);
            }
        }
        for k in 0..places.len() {
            let ((cr, c), (cs, rs)) = (places[k], spans[k]);
            if rs > 1 && cr + rs - 1 == r {
                let rect = egui::Rect::from_min_max(
                    egui::pos2(x_of(c), tops[cr]),
                    egui::pos2(x_of(c) + span_width(c, cs), tops[r] + heights[r]),
                );
                draw(ui, p, k, rect)?;
                unsettled |= settle(ui, p, k, rect.height());
            }
        }
    }
    if unsettled {
        ui.ctx().request_repaint();
    }
    let rect = egui::Rect::from_min_max(start, egui::pos2(origin.x + total, tops[rows]));
    ui.allocate_rect(rect, egui::Sense::hover());
    Ok(())
}

/// The text a data table's cell shows, for sorting, filtering and copying (ECU-020): its
/// label's text or its input's value.
fn cell_text(p: &Page, column: &cfm::DataColumn) -> String {
    match cell_element(p, column) {
        Err(e) => e,
        Ok(e) => element_text(p, e),
    }
}

/// The element a data table's cell shows for the row bound in `p` (ECU-028: a switch's
/// case).
fn cell_element<'e>(p: &Page, column: &'e cfm::DataColumn) -> Result<Option<&'e Element>, String> {
    match column.children.first() {
        Some(Element::Switch(sw)) => cfm::switch_case(&p.scope(), sw),
        other => Ok(other),
    }
}

/// What a label or input in a cell shows.
fn element_text(p: &Page, e: Option<&Element>) -> String {
    match e {
        Some(Element::Label { text, .. }) => cfm::text(&p.scope(), text).unwrap_or_default(),
        Some(Element::Input {
            receiver,
            key,
            write,
            ..
        }) => field(p, receiver, key.as_deref(), write.as_deref())
            .and_then(|f| f.read(p.doc))
            .map(|d| seized_core::config_discipline::text_of(p.doc, &d))
            .unwrap_or_default(),
        _ => String::new(),
    }
}

/// The variables a data table's row is built with: the page's and the row variable.
fn row_vars(p: &Page, t: &cfm::PureTable, item: &Datum) -> BTreeMap<String, Datum> {
    let mut v = p.vars.clone();
    if let Some(name) = &t.variable {
        v.insert(name.clone(), item.clone());
    }
    v
}

/// The value a selection receiver stores (ECU-021): a collection of the selected values for
/// a collection parameter, else the first.
fn selection_datum(p: &Page, receiver: &str, values: Vec<Datum>) -> Result<Ask, String> {
    let (component, name) = cf::receiver(p.doc, p.this, &p.vars, receiver)?;
    let ty = p
        .doc
        .get(component)
        .and_then(|o| cc::class_named(p.doc, o.text(cc::OF_KEY)))
        .and_then(|cl| {
            cc::parameters(p.doc, cl)
                .into_iter()
                .find(|q| seized_core::config_model::name(q) == name)
        })
        .map(|q| cc::param_type(p.doc, q))
        .unwrap_or_default();
    let d = match ty.as_str() {
        "List" => Datum::List(values),
        "Set" => Datum::Set(values),
        "Bag" => Datum::Bag(values),
        _ => values.into_iter().next().unwrap_or(Datum::Null),
    };
    Ok(Box::new(move |s: &mut AppState| {
        s.write_form_datum(component, &name, &d)
    }))
}

/// What separates the values of a filter that holds several (ECU-022: `style="multi"`).
const FILTER_SEPARATOR: char = '\u{1f}';

/// The filter row of a data table (ECU-022): the user's filters over the predefined ones, one
/// per shown column with whether it tells cases apart. Whether the user changed one.
fn filter_row(
    ui: &mut egui::Ui,
    p: &Page,
    t: &cfm::PureTable,
    layout: &str,
    shown: &[usize],
    texts: &[Vec<String>],
    memory: &mut crate::table::TableMemory,
) -> (Vec<(String, bool)>, bool) {
    let mut filters: Vec<(String, bool)> = Vec::new();
    let mut memory_changed = false;
    ui.horizontal(|ui| {
        for (pos, &k) in shown.iter().enumerate() {
            let c = &t.columns[k];
            let predefined = t.filters.get(k).cloned().unwrap_or_default();
            let mut text = memory
                .filters
                .get(&c.heading)
                .cloned()
                .unwrap_or_else(|| predefined.filter.clone());
            let heading = c.heading.clone();
            let changed = if predefined.combo {
                let mut values: Vec<&String> = texts.iter().map(|r| &r[k]).collect();
                values.sort_by(|a, b| cf::natural_cmp(a, b));
                values.dedup();
                let mut changed = false;
                let r = egui::ComboBox::from_id_salt(("config_form_filter", layout, pos))
                    .selected_text(text.replace(FILTER_SEPARATOR, ", "))
                    .close_behavior(if predefined.multi {
                        egui::PopupCloseBehavior::CloseOnClickOutside
                    } else {
                        egui::PopupCloseBehavior::CloseOnClick
                    })
                    .show_ui(ui, |ui| {
                        if !predefined.multi {
                            changed |= ui.selectable_value(&mut text, String::new(), "").changed();
                            for v in values {
                                changed |= ui.selectable_value(&mut text, v.clone(), v).changed();
                            }
                            return;
                        }
                        let mut chosen: Vec<String> = text
                            .split(FILTER_SEPARATOR)
                            .filter(|v| !v.is_empty())
                            .map(str::to_string)
                            .collect();
                        if ui.button(p.i.tr("All")).clicked() {
                            chosen.clear();
                            changed = true;
                        }
                        for v in values.into_iter().filter(|v| !v.is_empty()) {
                            let mut on = chosen.contains(v);
                            if ui.checkbox(&mut on, v).changed() {
                                changed = true;
                                if on {
                                    chosen.push(v.clone());
                                } else {
                                    chosen.retain(|c| c != v);
                                }
                            }
                        }
                        text = chosen.join(&FILTER_SEPARATOR.to_string());
                    });
                r.response.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::Role::ComboBox,
                        true,
                        format!("Filter {heading}"),
                    )
                });
                changed
            } else {
                let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(90.0));
                r.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::Role::TextInput,
                        true,
                        format!("Filter {heading}"),
                    )
                });
                r.changed()
            };
            if changed {
                memory.filters.insert(heading, text.clone());
                memory_changed = true;
            }
            filters.push((text, predefined.case_sensitive));
        }
    });
    (filters, memory_changed)
}

/// Whether a cell's text passes filter `filter` of column filter `kind`: one of a list's
/// chosen values, or the pattern.
fn passes(kind: Option<&cfm::ColumnFilter>, filter: &str, case: bool, text: &str) -> bool {
    filter.is_empty()
        || if kind.is_some_and(|k| k.combo) && !filter.contains(['*', '?']) {
            filter.split(FILTER_SEPARATOR).any(|v| v == text)
        } else {
            cfm::filter_matches(filter, text, case)
        }
}

/// A part of a data table's columns that scrolls sideways on its own (ECU-020).
struct Pane {
    /// Its table's id, which its widths are remembered under.
    id: String,
    /// Its columns, as positions among those shown.
    columns: std::ops::Range<usize>,
}

/// The panes of a table showing `shown` columns: those kept at the left, the ones that
/// scroll, those kept at the right.
fn panes(t: &cfm::PureTable, layout: &str, shown: usize) -> Vec<Pane> {
    let left = t.freeze_left.min(shown);
    let right = t.freeze_right.min(shown - left);
    [
        ("#left", 0..left),
        ("", left..shown - right),
        ("#right", shown - right..shown),
    ]
    .into_iter()
    .filter(|(_, c)| !c.is_empty())
    .map(|(suffix, columns)| Pane {
        id: format!("{layout}{suffix}"),
        columns,
    })
    .collect()
}

/// The width of a pane whose columns' widths `m` holds.
fn pane_width(m: &crate::table::TableMemory, spacing: f32) -> f32 {
    m.widths.iter().map(|w| w + spacing).sum::<f32>() + 4.0
}

/// The width column `c` starts with, given the texts it shows, its heading first.
fn starting_width(ui: &egui::Ui, c: &cfm::DataColumn, texts: &[String]) -> f32 {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let content = texts
        .iter()
        .map(|t| {
            ui.painter()
                .layout_no_wrap(t.clone(), font.clone(), egui::Color32::WHITE)
                .size()
                .x
        })
        .fold(0.0, f32::max);
    let pad = 2.0 * ui.spacing().button_padding.x + ui.spacing().item_spacing.x;
    c.width.of((content + pad).max(40.0), look::character(ui).x)
}

/// The least and the greatest width the user may give column `c`.
fn width_limits(ui: &egui::Ui, c: &cfm::DataColumn) -> (f32, f32) {
    let unit = look::character(ui).x;
    let max = c.width.max.map_or(f32::INFINITY, |l| l.px(unit));
    let min = c.width.min.map_or(30.0, |l| l.px(unit)).min(max);
    (min, max)
}

/// A data table (ECU-020 to ECU-022): one row per item of its receiver's list, columns as
/// their `visible` says, filtered by the filter row, sorted by a header double-click, cells
/// or rows selected by click, Ctrl+click and Shift+click, copied with Ctrl+C and pasted with
/// Ctrl+V; selections stored in the columns' selection receivers. Sort, filters and widths
/// are kept per user.
pub(super) fn data_table(
    ui: &mut egui::Ui,
    p: &mut Page,
    t: &cfm::PureTable,
    ro: bool,
    path: &str,
) -> Result<(), String> {
    let layout = format!(
        "form:{:?}:{:x}:{}",
        p.class,
        p.key,
        if t.id.is_empty() { path } else { &t.id }
    );
    let items = p.scope().list(&t.receiver)?;
    // The columns shown, and every cell's text.
    let mut shown = Vec::new();
    for (k, c) in t.columns.iter().enumerate() {
        if cfm::flag(&p.scope(), &c.visible, true)? {
            shown.push(k);
        }
    }
    let mut texts: Vec<Vec<String>> = Vec::new();
    for item in &items {
        let row = row_vars(p, t, item);
        let outer = std::mem::replace(&mut p.vars, row);
        texts.push(t.columns.iter().map(|c| cell_text(p, c)).collect());
        p.vars = outer;
    }
    let mut memory = p.memories.get(&layout).cloned().unwrap_or_default();
    let mut memory_changed = false;
    let (filters, filtered) = filter_row(ui, p, t, &layout, &shown, &texts, &mut memory);
    memory_changed |= filtered;
    // The rows that pass every filter, in the chosen order.
    let mut order: Vec<usize> = (0..items.len())
        .filter(|&r| {
            shown
                .iter()
                .zip(&filters)
                .all(|(&k, (f, case))| passes(t.filters.get(k), f, *case, &texts[r][k]))
        })
        .collect();
    let sort = memory.sort;
    if let Some((col, descending)) = sort
        && let Some(&k) = shown.get(col)
    {
        order.sort_by(|a, b| cf::natural_cmp(&texts[*a][k], &texts[*b][k]));
        if descending {
            order.reverse();
        }
    }
    let titles: Vec<String> = shown
        .iter()
        .map(|&k| t.columns[k].heading.replace("\\n", "\n"))
        .collect();
    // ECA-021: the columns fitted to their content as the preferences say.
    let columns: Vec<Vec<String>> = shown
        .iter()
        .zip(&titles)
        .map(|(&k, title)| {
            std::iter::once(title.clone())
                .chain(texts.iter().map(|row| row[k].clone()))
                .collect()
        })
        .collect();
    let panes = panes(t, &layout, shown.len());
    let fixed = panes.len() > 1;
    // Widths the page gives go before the preferences' fitting.
    let given = shown.iter().any(|k| t.columns[*k].width.is_set());
    if !fixed
        && !given
        && crate::table::fit_to_content(ui, &layout, &mut memory, &columns, p.sizing, p.preferred)
    {
        memory_changed = true;
    }
    let (mut sel, mut anchor) = p.selected.get(&layout).cloned().unwrap_or_default();
    let before = sel.clone();
    let row_h = ui.spacing().interact_size.y + 4.0;
    let height = match cfm::shown_rows(t, order.len()) {
        Some(n) => row_h * (n as f32 + 1.5),
        None => ui.available_height().clamp(row_h * 4.0, 320.0),
    };
    let height = t.height.of(height, p.room.y);
    let width = t.width.of(ui.available_width(), p.room.x);
    let in_order = |sel: &[(usize, usize)]| {
        let mut v = sel.to_vec();
        v.sort_by_key(|(r, c)| (order.iter().position(|o| o == r).unwrap_or(usize::MAX), *c));
        v
    };
    // Clipboard (ECU-020), while this table has a selection and the pointer is over it. The
    // table takes the events before its cells are drawn, so that a focused cell input does
    // not paste the text a second time.
    let area = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(width, height));
    let events: Vec<egui::Event> = if !sel.is_empty() && ui.rect_contains_pointer(area) {
        ui.input_mut(|i| {
            let (mine, rest) = std::mem::take(&mut i.events)
                .into_iter()
                .partition(|e| matches!(e, egui::Event::Copy | egui::Event::Paste(_)));
            i.events = rest;
            mine
        })
    } else {
        Vec::new()
    };
    for e in events {
        match e {
            egui::Event::Copy => {
                let text = in_order(&sel)
                    .iter()
                    .map(|(r, c)| {
                        if t.cell_selection {
                            texts[*r][*c].clone()
                        } else {
                            shown
                                .iter()
                                .map(|k| texts[*r][*k].clone())
                                .collect::<Vec<_>>()
                                .join("\t")
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                ui.ctx().copy_text(text);
            }
            egui::Event::Paste(text) if t.cell_selection => {
                let values: Vec<String> =
                    cfm::clipboard_cells(&text).into_iter().flatten().collect();
                let targets = in_order(&sel);
                for (n, value) in cfm::paste_plan(&values, targets.len()) {
                    let (item, k) = targets[n];
                    let row = row_vars(p, t, &items[item]);
                    let outer = std::mem::replace(&mut p.vars, row);
                    let f = match cell_element(p, &t.columns[k]) {
                        Ok(Some(Element::Input {
                            receiver,
                            key,
                            write,
                            ..
                        })) => Some(field(p, receiver, key.as_deref(), write.as_deref())),
                        Ok(_) => None,
                        Err(e) => Some(Err(e)),
                    };
                    p.vars = outer;
                    if let Some(f) = f {
                        p.asks.push(f?.writer(Datum::Str(value), true));
                    }
                }
            }
            _ => {}
        }
    }
    let mut clicked: Option<(usize, usize, egui::Modifiers)> = None;
    let i = p.i;
    // How far the rows are scrolled is shared by the panes: the one the user scrolls takes the
    // others with it.
    let scroll = egui::Id::unique(("config_form_scroll", &layout));
    let offset: f32 = ui.data(|d| d.get_temp(scroll)).unwrap_or_default();
    let mut scrolled = offset;
    let kept_memories: Vec<Option<crate::table::TableMemory>> = panes
        .iter()
        .map(|pane| p.memories.get(&pane.id).cloned())
        .collect();
    let mut cell = |ui: &mut egui::Ui, r: usize, d: usize| {
        let item = order[r];
        let k = shown[d];
        let rect = ui.max_rect();
        if sel
            .iter()
            .any(|(si, sc)| *si == item && (!t.cell_selection || *sc == k))
        {
            ui.painter()
                .rect_filled(rect, 0.0, ui.visuals().selection.bg_fill);
        }
        let row = row_vars(p, t, &items[item]);
        let outer = std::mem::replace(&mut p.vars, row);
        let c = &t.columns[k];
        match cell_element(p, c) {
            Err(e) => error(ui, &e),
            Ok(Some(Element::Label { .. }) | None) => {
                let r = ui.add(
                    egui::Label::new(texts[item][k].as_str())
                        .sense(egui::Sense::click())
                        .selectable(false),
                );
                if let Err(e) = show_tooltip(p, &r, c.tooltip.as_ref()) {
                    error(ui, &e);
                }
                if r.clicked() {
                    clicked = Some((item, k, ui.input(|i| i.modifiers)));
                }
                // ECU-034: a column's doubleclick command, with the row bound.
                if r.double_clicked()
                    && let Some(e) = &c.double_click
                {
                    let (this, e, vars) = (p.this, e.clone(), p.vars.clone());
                    p.asks.push(Box::new(move |s: &mut AppState| {
                        s.run_form_events(this, &[e], &vars)
                    }));
                }
            }
            Ok(Some(e)) => {
                let shown = cfm::readonly(&p.scope(), c.readonly.as_deref(), ro).and_then(|cro| {
                    let r = ui.scope(|ui| element(ui, p, e, cro, &format!("{path}.r{item}c{k}")));
                    r.inner?;
                    show_tooltip(p, &r.response, c.tooltip.as_ref())
                });
                if let Err(e) = shown {
                    error(ui, &e);
                }
                if ui.input(|i| i.pointer.primary_pressed()) && ui.rect_contains_pointer(rect) {
                    clicked = Some((item, k, ui.input(|i| i.modifiers)));
                }
            }
        }
        p.vars = outer;
    };
    let spacing = ui.spacing().item_spacing.x;
    let mut remembered: Vec<(String, crate::table::TableMemory)> = Vec::new();
    // Each pane stands beside the one before it and draws its header over its rows.
    let below = egui::Layout::top_down(egui::Align::Min);
    ui.allocate_ui_with_layout(
        egui::vec2(width, height),
        egui::Layout::left_to_right(egui::Align::Min),
        |ui| {
            let mut kept = 0.0;
            let mut memories: Vec<crate::table::TableMemory> = Vec::new();
            for (pane, own) in panes.iter().zip(kept_memories) {
                // The panes share the table's sort, filters, font and row height; the widths
                // and their order are each pane's own.
                let mut m = memory.clone();
                if pane.id != layout {
                    let own = own.unwrap_or_default();
                    m.widths = own.widths;
                    m.order = own.order;
                }
                let columns_of = &columns[pane.columns.clone()];
                if m.widths.len() != columns_of.len() && (fixed || given) {
                    m.widths = shown[pane.columns.clone()]
                        .iter()
                        .zip(columns_of)
                        .map(|(k, texts)| starting_width(ui, &t.columns[*k], texts))
                        .collect();
                }
                if pane.id != layout {
                    kept += pane_width(&m, spacing);
                }
                memories.push(m);
            }
            let last = panes.len().saturating_sub(1);
            for (n, (pane, m)) in panes.iter().zip(&mut memories).enumerate() {
                let start = pane.columns.start;
                let features = crate::table::Features {
                    limits: shown[pane.columns.clone()]
                        .iter()
                        .map(|k| width_limits(ui, &t.columns[*k]))
                        .collect(),
                    offset: fixed.then_some(offset),
                    no_scroll_bar: n < last,
                    ..Default::default()
                };
                let pane_sort = sort
                    .filter(|(c, _)| pane.columns.contains(c))
                    .map(|(c, d)| (c - start, d));
                let all = pane_width(m, spacing);
                // As many of the columns that scroll as `columnsMax` says at once.
                let some = t.columns_max.map_or(all, |n| {
                    m.widths.iter().take(n).map(|w| w + spacing).sum::<f32>()
                });
                let mut draw = |ui: &mut egui::Ui| {
                    crate::table::show(
                        ui,
                        i,
                        &pane.id,
                        &titles[pane.columns.clone()],
                        pane_sort,
                        m,
                        order.len(),
                        None,
                        features.clone(),
                        |ui, r, d| cell(ui, r, d + start),
                    )
                };
                let out = if !fixed {
                    ui.with_layout(below, |ui| draw(ui)).inner
                } else if pane.id != layout {
                    ui.allocate_ui_with_layout(egui::vec2(all, height), below, |ui| {
                        ui.set_min_size(egui::vec2(all, height));
                        draw(ui)
                    })
                    .inner
                } else {
                    // The columns between the fixed ones, as far as there is room, the rest by
                    // scrolling sideways.
                    let room = (width - kept).max(60.0);
                    let w = some.min(room);
                    ui.allocate_ui_with_layout(egui::vec2(w, height), below, |ui| {
                        egui::ScrollArea::horizontal()
                            .id_salt(("config_form_columns", &layout))
                            .max_width(w)
                            .show(ui, |ui| {
                                ui.set_width(all);
                                draw(ui)
                            })
                            .inner
                    })
                    .inner
                };
                if let Some(s) = out.sort_changed {
                    memory.sort = s.map(|(c, d)| (c + start, d));
                    memory_changed = true;
                }
                if (out.offset - offset).abs() > 0.5 {
                    scrolled = out.offset;
                }
                if out.memory_changed {
                    remembered.push((pane.id.clone(), m.clone()));
                }
            }
        },
    );
    if scrolled != offset {
        ui.data_mut(|d| d.insert_temp(scroll, scrolled));
        ui.ctx().request_repaint();
    }
    for (id, m) in remembered {
        if id != layout {
            p.memories.insert(id.clone(), m.clone());
            let (id, m) = (id.clone(), m.clone());
            p.asks.push(Box::new(move |s: &mut AppState| {
                s.set_table_memory(&id, m);
                Ok(())
            }));
        }
        // What the panes share, and the widths of the table's own.
        let (sort, filters) = (memory.sort, memory.filters.clone());
        let (widths, columns) = if id == layout {
            (m.widths.clone(), m.order.clone())
        } else {
            (memory.widths.clone(), memory.order.clone())
        };
        memory = crate::table::TableMemory {
            sort,
            filters,
            widths,
            order: columns,
            ..m
        };
        memory_changed = true;
    }
    // ECU-020: a click selects, Ctrl+click adds or removes, Shift+click selects a range.
    if let Some((item, k, m)) = clicked {
        let k = if t.cell_selection { k } else { 0 };
        let pos = |x: usize| order.iter().position(|o| *o == x).unwrap_or(0);
        match anchor {
            Some((ai, ak)) if m.shift => {
                let (a, b) = (pos(ai).min(pos(item)), pos(ai).max(pos(item)));
                let (c0, c1) = (ak.min(k), ak.max(k));
                sel = order[a..=b]
                    .iter()
                    .flat_map(|r| (c0..=c1).map(move |c| (*r, c)))
                    .collect();
            }
            _ if m.command => {
                match sel.iter().position(|x| *x == (item, k)) {
                    Some(at) => {
                        sel.remove(at);
                    }
                    None => sel.push((item, k)),
                }
                anchor = Some((item, k));
            }
            _ => {
                sel = vec![(item, k)];
                anchor = Some((item, k));
            }
        }
    }
    // ECU-021: what each column's selection receiver stores.
    if sel != before {
        let mut rows: Vec<usize> = in_order(&sel).iter().map(|(r, _)| *r).collect();
        rows.dedup();
        for (k, c) in t.columns.iter().enumerate() {
            let Some(receiver) = &c.selection_receiver else {
                continue;
            };
            let mut values = Vec::new();
            for &r in &rows {
                if t.cell_selection && !sel.contains(&(r, k)) {
                    continue;
                }
                let row = row_vars(p, t, &items[r]);
                let outer = std::mem::replace(&mut p.vars, row);
                let v = match &c.selection_value {
                    Some(f) => p.scope().eval(f),
                    None => Ok(Datum::Str(texts[r][k].clone())),
                };
                p.vars = outer;
                values.push(v?);
            }
            let ask = selection_datum(p, receiver, values)?;
            p.asks.push(ask);
        }
    }
    p.selected.insert(layout.clone(), (sel, anchor));
    if memory_changed {
        p.memories.insert(layout.clone(), memory.clone());
        p.asks.push(Box::new(move |s: &mut AppState| {
            s.set_table_memory(&layout, memory);
            Ok(())
        }));
    }
    Ok(())
}
