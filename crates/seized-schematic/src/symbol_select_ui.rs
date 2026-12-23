//! The symbol selection dialog for placing (T3.5; spec DEV-026, DEV-023): the project's
//! libraries with their symbols listed by preceding sign and name, a direct-entry field
//! that jumps to the first match, and a preview of every variant of the highlighted symbol.
//! Symbols locked against new placement are not offered.

use crate::i18n::I18n;
use crate::state::AppState;
use eframe::egui;
use seized_core::project_symbols;
use seized_core::symbol::{Symbol, SymbolLibrary, Variant, VariantName};
use seized_geom::Point;

/// The dialog's state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SymbolDialog {
    /// Typed text: the first symbol whose listed name starts with it is selected.
    pub entry: String,
    /// Library and number of the selected symbol.
    pub selected: Option<(String, u32)>,
    /// The direct entry has had its initial focus.
    pub focused: bool,
    /// Unplaced functions the chosen symbol places (FUN-029); none places new ones.
    pub existing: Vec<seized_core::object::ObjectId>,
    /// The function whose functional placement the chosen symbol draws (GED-089).
    pub functional_for: Option<seized_core::object::ObjectId>,
    /// The component whose symbol the chosen one replaces (DEV-024, FUN-011): the list
    /// offers what fits it, and OK swaps instead of placing.
    pub swap_for: Option<seized_core::object::ObjectId>,
    /// Swap the component (its function definition too), not only the symbol.
    pub swap_component: bool,
    /// Only symbols of the component's function category.
    pub same_category: bool,
    /// Only symbols of this function category, by its key (PRE-052).
    pub category: Option<String>,
    /// Only symbols of PCT loops (PRE-044).
    pub loops: bool,
    /// Only symbols of one representation type (FLU-002); none offers both.
    pub form: Option<Form>,
    /// The symbol was chosen beside its counterpart: it is placed whatever the page's type.
    pub exact: bool,
    /// How the symbols are listed (DEV-026).
    pub view: View,
    /// The list's sort, by a double-clicked header.
    pub sort: crate::table::Sort,
}

/// The representation type a symbol's library draws (ADR-0107).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    MultiLine,
    SingleLine,
}

impl Form {
    fn of(single_line: bool) -> Form {
        if single_line {
            Form::SingleLine
        } else {
            Form::MultiLine
        }
    }

    fn label(self) -> &'static str {
        match self {
            Form::MultiLine => "Multi-line",
            Form::SingleLine => "Single-line",
        }
    }
}

/// How the symbol selection lists symbols (DEV-026): a list with columns, or a tree with
/// libraries above function categories, or function categories above symbols.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum View {
    #[default]
    List,
    ByLibrary,
    ByFunction,
}

/// The list's columns (DEV-026).
const COLUMNS: [&str; 4] = [
    "Name with preceding sign",
    "Description",
    "Symbol library",
    "Function definition",
];

/// The function category and definition names of a row's symbol; empty without one.
fn function_names(r: &Row) -> (String, String) {
    r.symbol
        .function
        .as_deref()
        .and_then(|k| seized_core::function_definitions::library().get(k))
        .map(|d| (d.path[2].clone(), d.path[4].clone()))
        .unwrap_or_default()
}

/// The text of list column `k` for `r`.
fn column(r: &Row, k: usize) -> String {
    match k {
        0 => r.listed(),
        1 => r.symbol.description.clone(),
        2 => r.library.clone(),
        _ => function_names(r).1,
    }
}

/// One row: library, its preceding sign and default variant, and the symbol.
struct Row {
    library: String,
    prefix: String,
    default_variant: Option<VariantName>,
    form: Form,
    symbol: Symbol,
}

impl Row {
    fn listed(&self) -> String {
        SymbolLibrary::listed_name(&self.prefix, &self.symbol)
    }
}

fn all_rows(state: &AppState) -> Vec<Row> {
    let Some(s) = state.session() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for lib in project_symbols::libraries(&s.doc) {
        let form = Form::of(project_symbols::is_single_line(&s.doc, &lib.name));
        for symbol in project_symbols::symbols(&s.doc, lib.id).unwrap_or_default() {
            if symbol.prevent_placement {
                continue;
            }
            out.push(Row {
                library: lib.name.clone(),
                prefix: lib.prefix.clone(),
                default_variant: lib.default_variant,
                form,
                symbol,
            });
        }
    }
    out
}

impl AppState {
    /// Symbol `number` of `library` as the page being edited takes it (FLU-001): its
    /// single-line or multi-line counterpart by the page's type.
    pub(crate) fn symbol_for_open_page(&self, library: &str, number: u32) -> (String, u32) {
        match (self.session(), self.selected_page) {
            (Some(s), Some(page)) => {
                seized_core::component::symbol_for_page(&s.doc, page, library, number)
            }
            _ => (library.to_string(), number),
        }
    }

    /// Swaps the symbol (with `component`, also the function definition) of component `id`
    /// as one step (DEV-024, FUN-011).
    pub fn swap_symbol(
        &mut self,
        id: seized_core::object::ObjectId,
        library: &str,
        number: u32,
        component: bool,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let page = doc
            .get(id)
            .and_then(|o| o.parent)
            .ok_or("the component no longer exists")?;
        let changes = seized_core::component::swap_symbol(doc, id, library, number, component)?;
        let label = self.i18n.tr("Exchange symbol").to_string();
        // The symbol reference is Seized Schematic's to write.
        self.commit_on_page_with(page, label, Vec::new(), changes)
    }

    /// The selected components on the page that have a counterpart symbol of the other
    /// representation type (FLU-002).
    pub fn swappable_components(&self) -> Vec<seized_core::object::ObjectId> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        self.element_selection
            .ids
            .iter()
            .copied()
            .filter(|id| {
                s.doc
                    .get(*id)
                    .and_then(seized_core::component::SymbolRef::of)
                    .is_some_and(|r| {
                        seized_core::project_symbols::counterpart(&s.doc, &r.library, r.number)
                            .is_some()
                    })
            })
            .collect()
    }

    /// Swap representation (FLU-002, ADR-0107): the selected components swap to their
    /// counterpart symbols of the other representation type in one step, keeping DT and
    /// function data.
    pub fn swap_representation(&mut self) -> Result<usize, String> {
        let ids = self.swappable_components();
        if ids.is_empty() {
            return Err("Select components whose symbols have a counterpart of the other representation type".into());
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        let page = doc
            .get(ids[0])
            .and_then(|o| o.parent)
            .ok_or("the component no longer exists")?;
        let mut changes = Vec::new();
        for id in &ids {
            changes.extend(seized_core::component::swap_representation(doc, *id)?);
        }
        let label = self.i18n.tr("Swap representation").to_string();
        // The symbol reference is Seized Schematic's to write.
        self.commit_on_page_with(page, label, Vec::new(), changes)?;
        Ok(ids.len())
    }

    /// The symbol selection for placing unplaced functions `ids` (FUN-029): the first
    /// placeable symbol of their definition is preselected.
    pub fn place_functions_dialog(&self, ids: Vec<seized_core::object::ObjectId>) -> SymbolDialog {
        let selected = ids.first().and_then(|id| self.symbol_for_function(*id));
        SymbolDialog {
            selected,
            existing: ids,
            ..Default::default()
        }
    }
}

impl AppState {
    /// The symbol function `id` is placed with by default (FUN-029, FUN-027): the first of the
    /// project's libraries, in list order, whose definition is the function's.
    pub fn symbol_for_function(&self, id: seized_core::object::ObjectId) -> Option<(String, u32)> {
        let definition = self.session().and_then(|s| s.doc.get(id)).map(|o| {
            seized_core::function::Function(o)
                .definition_key()
                .to_string()
        })?;
        self.symbol_for_definition(&definition)
    }

    /// [`seized_core::project_symbols::showing`] in the open project: library and number.
    pub fn symbol_showing(&self, definition: &str) -> Option<(String, u32)> {
        seized_core::project_symbols::showing(&self.session()?.doc, definition)
            .map(|(library, s)| (library, s.number))
    }

    /// [`seized_core::project_symbols::for_definition`] in the open project.
    pub fn symbol_for_definition(&self, definition: &str) -> Option<(String, u32)> {
        seized_core::project_symbols::for_definition(&self.session()?.doc, definition)
            .map(|(library, s)| (library, s.number))
    }
}

/// Show the dialog; true when it closes. OK starts placing the selected symbol in its
/// default variant.
/// The symbols the dialog offers, in its order (DEV-024, DEV-026): what fits the component
/// when swapping, what the symbol filter passes, sorted as the list is.
fn offered_rows(state: &AppState, d: &SymbolDialog) -> Vec<Row> {
    let mut rows = all_rows(state);
    if let Some((points, variable, category)) = d.swap_for.and_then(|id| {
        let o = state.session()?.doc.get(id)?;
        let f = seized_core::function::Function(o);
        let def = f.definition();
        Some((
            f.point_count(),
            def.is_some_and(|d| d.point_count().is_none()),
            def.map(|d| d.path[2].clone()),
        ))
    }) {
        let lib = seized_core::function_definitions::library();
        rows.retain(|r| {
            (d.swap_component || variable || r.symbol.point_count() <= points)
                && (!d.same_category
                    || r.symbol
                        .function
                        .as_deref()
                        .and_then(|k| lib.get(k))
                        .map(|x| x.path[2].clone())
                        == category)
        });
    }
    if let Some(category) = &d.category {
        rows.retain(|r| {
            r.symbol
                .function
                .as_deref()
                .is_some_and(|k| seized_core::function::category_key(k) == *category)
        });
    }
    if d.loops {
        rows.retain(|r| r.symbol.pct_type.is_some());
    }
    rows.retain(|r| d.form.is_none_or(|f| f == r.form));
    let fmt = state.display_format();
    rows.retain(|r| {
        state.symbol_filter.passes(
            &crate::filter_ui::symbol_object(&r.library, &r.symbol),
            &fmt,
        )
    });
    // The list's order: direct entry finds the first match in it.
    if d.view == View::List
        && let Some((k, descending)) = d.sort
    {
        rows.sort_by(|a, b| {
            let o = column(a, k)
                .to_lowercase()
                .cmp(&column(b, k).to_lowercase());
            if descending { o.reverse() } else { o }
        });
    }
    rows
}

/// The symbols offered, as (library, number), in the dialog's order.
#[cfg(test)]
pub fn offered(state: &AppState, d: &SymbolDialog) -> Vec<(String, u32)> {
    offered_rows(state, d)
        .into_iter()
        .map(|r| (r.library, r.symbol.number))
        .collect()
}

pub fn dialog_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut SymbolDialog) -> bool {
    // DEV-024: when swapping, only symbols that fit the component.
    if d.swap_for.is_some() {
        ui.horizontal(|ui| {
            ui.checkbox(
                &mut d.same_category,
                i.tr("Only symbols of the same function category"),
            );
            ui.checkbox(
                &mut d.swap_component,
                i.tr("Exchange the component (its function too)"),
            );
        });
    }
    // PRE-052: opened while placing, the symbols of that function category.
    if let Some(category) = &d.category {
        let name = seized_core::function_definitions::library()
            .definitions
            .iter()
            .find(|x| seized_core::function::category_key(&x.key) == *category)
            .map(|x| x.path[2].clone())
            .unwrap_or_default();
        let mut only = true;
        ui.checkbox(
            &mut only,
            format!("{} {}", i.tr("Only function category"), i.tr(&name)),
        );
        if !only {
            d.category = None;
        }
    }
    // DEV-026: the symbol filter, how symbols are listed, and the library settings.
    ui.horizontal(|ui| {
        let out = crate::filter_ui::selector(ui, i, "symbols", &mut state.symbol_filter);
        crate::filter_ui::apply_selector(state, crate::filter_ui::FilterTarget::Symbols, out);
        ui.separator();
        for (v, label) in [
            (View::List, "List"),
            (View::ByLibrary, "By library"),
            (View::ByFunction, "By function"),
        ] {
            ui.selectable_value(&mut d.view, v, i.tr(label));
        }
        ui.separator();
        let l = ui.label(i.tr("Representation type"));
        egui::ComboBox::from_id_salt("symbol_form")
            .selected_text(i.tr(d.form.map_or("All", Form::label)))
            .show_ui(ui, |ui| {
                for f in [None, Some(Form::MultiLine), Some(Form::SingleLine)] {
                    ui.selectable_value(&mut d.form, f, i.tr(f.map_or("All", Form::label)));
                }
            })
            .response
            .labelled_by(l.id);
        ui.separator();
        if ui
            .button(i.tr("Symbol libraries…"))
            .on_hover_text(i.tr("Which libraries the project holds, and their preceding signs"))
            .clicked()
        {
            match state.symbol_libraries_dialog() {
                Ok(x) => state.dialog = Some(crate::state::Dialog::SymbolLibraries(x)),
                Err(e) => state.report_error(e),
            }
        }
    });
    let rows = offered_rows(state, d);
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Direct entry"));
        let r = ui.text_edit_singleline(&mut d.entry).labelled_by(l.id);
        if !std::mem::replace(&mut d.focused, true) {
            r.request_focus();
        }
        if r.changed() && !d.entry.is_empty() {
            let typed = d.entry.to_lowercase();
            if let Some(row) = rows
                .iter()
                .find(|r| r.listed().to_lowercase().starts_with(&typed))
            {
                d.selected = Some((row.library.clone(), row.symbol.number));
                d.exact = false;
            }
        }
    });
    let mut chosen = false;
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(300.0);
            if rows.is_empty() {
                ui.weak(i.tr("The project has no symbol libraries."));
            }
            match d.view {
                View::List => list_view(state, ui, i, d, &rows, &mut chosen),
                View::ByLibrary | View::ByFunction => tree_view(ui, i, d, &rows, &mut chosen),
            }
        });
        ui.add_space(12.0);
        ui.vertical(|ui| {
            ui.set_width(340.0);
            let selected = d.selected.as_ref().and_then(|(l, n)| {
                rows.iter()
                    .find(|r| &r.library == l && r.symbol.number == *n)
            });
            match selected {
                Some(r) => {
                    ui.strong(r.listed());
                    ui.label(&r.symbol.description);
                    ui.weak(format!(
                        "{}: {} ({})",
                        i.tr("Symbol library"),
                        r.library,
                        i.tr(r.form.label())
                    ));
                    variants_ui(ui, "symbol_variants", &r.symbol);
                    // FLU-001: the other representation type beside it, taken by a click.
                    if let Some((library, symbol)) = twin(state, r) {
                        ui.separator();
                        let form = match r.form {
                            Form::MultiLine => Form::SingleLine,
                            Form::SingleLine => Form::MultiLine,
                        };
                        if ui
                            .button(format!("{}: {library}", i.tr(form.label())))
                            .on_hover_text(i.tr("Use this one, whatever the page's type"))
                            .clicked()
                        {
                            d.selected = Some((library, symbol.number));
                            d.form = None;
                            d.exact = true;
                        }
                        variants_ui(ui, "symbol_twin_variants", &symbol);
                    }
                }
                None => {
                    ui.weak(i.tr("Select a symbol."));
                }
            }
        });
    });
    let answer = crate::app::ok_cancel(ui, i, "OK");
    let ok = chosen || answer == Some(true);
    if ok {
        let Some((library, number)) = d.selected.clone() else {
            return false;
        };
        if let Some(id) = d.swap_for {
            if let Err(e) = state.swap_symbol(id, &library, number, d.swap_component) {
                state.status = e;
            }
            return true;
        }
        let (library, number) = if d.exact {
            (library, number)
        } else {
            state.symbol_for_open_page(&library, number)
        };
        let variant = all_rows(state)
            .iter()
            .find(|r| r.library == library && r.symbol.number == number)
            .map_or(VariantName::A, |r| {
                r.symbol.default_variant(r.default_variant)
            });
        if let Err(e) = match d.functional_for {
            Some(function) => state.start_place_functional_symbol(
                function,
                seized_core::component::SymbolRef {
                    library,
                    number,
                    variant,
                },
            ),
            None => state.start_placing(library, number, variant, std::mem::take(&mut d.existing)),
        } {
            state.report_error(e);
        }
        return true;
    }
    answer == Some(false)
}

/// One symbol row of a list or tree: a click selects it, a double-click chooses it.
fn row_ui(ui: &mut egui::Ui, d: &mut SymbolDialog, r: &Row, text: String, chosen: &mut bool) {
    let key = (r.library.clone(), r.symbol.number);
    let resp = ui.selectable_label(d.selected.as_ref() == Some(&key), text);
    if resp.clicked() {
        d.selected = Some(key.clone());
        d.exact = false;
    }
    if resp.double_clicked() {
        d.selected = Some(key.clone());
        *chosen = true;
    }
    // The symbol direct entry found comes into view.
    if !d.entry.is_empty() && d.selected.as_ref() == Some(&key) {
        resp.scroll_to_me(None);
    }
}

/// The list with sortable columns (DEV-026).
fn list_view(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut SymbolDialog,
    rows: &[Row],
    chosen: &mut bool,
) {
    const ID: &str = "symbol_selection";
    let titles: Vec<String> = COLUMNS.iter().map(|t| i.tr(t).to_string()).collect();
    let mut memory = state.table_memory(ID);
    let selected = d.selected.as_ref().and_then(|(l, n)| {
        rows.iter()
            .position(|r| &r.library == l && r.symbol.number == *n)
    });
    let mut clicked = None;
    let mut double = None;
    ui.allocate_ui(egui::vec2(ui.available_width(), 360.0), |ui| {
        egui::ScrollArea::horizontal()
            .id_salt("symbol_list_scroll")
            .show(ui, |ui| {
                let out = crate::table::show(
                    ui,
                    i,
                    ID,
                    &titles,
                    d.sort,
                    &mut memory,
                    rows.len(),
                    selected,
                    crate::table::Features::default(),
                    |ui, r, k| {
                        let resp = ui.selectable_label(selected == Some(r), column(&rows[r], k));
                        if resp.clicked() {
                            clicked = Some(r);
                        }
                        if resp.double_clicked() {
                            double = Some(r);
                        }
                        if k == 0 && !d.entry.is_empty() && selected == Some(r) {
                            resp.scroll_to_me(None);
                        }
                    },
                );
                if let Some(sort) = out.sort_changed {
                    d.sort = sort;
                }
                if out.memory_changed {
                    state.set_table_memory(ID, memory.clone());
                }
                if let Some(r) = out.cursor_row {
                    clicked = Some(r);
                }
            });
    });
    if let Some(r) = clicked.or(double) {
        d.selected = Some((rows[r].library.clone(), rows[r].symbol.number));
        d.exact = false;
    }
    if double.is_some() {
        *chosen = true;
    }
}

/// The tree (DEV-026): libraries, then the function categories of their symbols; or the
/// function categories, then their symbols.
fn tree_view(ui: &mut egui::Ui, i: &I18n, d: &mut SymbolDialog, rows: &[Row], chosen: &mut bool) {
    use std::collections::BTreeMap;
    let none = i.tr("Without function definition").to_string();
    let category = |r: &Row| {
        let c = function_names(r).0;
        if c.is_empty() { none.clone() } else { c }
    };
    egui::ScrollArea::vertical()
        .id_salt("symbol_tree")
        .max_height(360.0)
        .auto_shrink([false, false])
        .show(ui, |ui| match d.view {
            View::ByLibrary => {
                let mut by: BTreeMap<&str, BTreeMap<String, Vec<&Row>>> = BTreeMap::new();
                for r in rows {
                    by.entry(r.library.as_str())
                        .or_default()
                        .entry(category(r))
                        .or_default()
                        .push(r);
                }
                for (library, categories) in by {
                    egui::CollapsingHeader::new(library)
                        .default_open(true)
                        .show(ui, |ui| {
                            for (c, members) in categories {
                                egui::CollapsingHeader::new(&c).id_salt((library, &c)).show(
                                    ui,
                                    |ui| {
                                        for r in members {
                                            row_ui(
                                                ui,
                                                d,
                                                r,
                                                format!("{}  {}", r.listed(), r.symbol.description),
                                                chosen,
                                            );
                                        }
                                    },
                                );
                            }
                        });
                }
            }
            _ => {
                let mut by: BTreeMap<String, Vec<&Row>> = BTreeMap::new();
                for r in rows {
                    by.entry(category(r)).or_default().push(r);
                }
                for (c, members) in by {
                    egui::CollapsingHeader::new(&c).show(ui, |ui| {
                        for r in members {
                            row_ui(
                                ui,
                                d,
                                r,
                                format!("{}  {}", r.listed(), r.symbol.description),
                                chosen,
                            );
                        }
                    });
                }
            }
        });
}

/// The counterpart of `r` in the other representation type, with its library.
fn twin(state: &AppState, r: &Row) -> Option<(String, Symbol)> {
    let doc = &state.session()?.doc;
    let (library, number) = project_symbols::counterpart(doc, &r.library, r.symbol.number)?;
    let symbol = project_symbols::find(doc, &library, number)?;
    Some((library, symbol))
}

/// The variants of `symbol`, four a row, so the dialog keeps its width.
fn variants_ui(ui: &mut egui::Ui, id: &str, symbol: &Symbol) {
    egui::Grid::new(id).num_columns(4).show(ui, |ui| {
        for (k, (name, v)) in symbol.variants.iter().enumerate() {
            ui.vertical(|ui| {
                preview(ui, v);
                ui.small(name.label());
            });
            if k % 4 == 3 {
                ui.end_row();
            }
        }
    });
}

/// A small drawing of `v`, fitted into a square.
pub(crate) fn preview(ui: &mut egui::Ui, v: &Variant) {
    let size = 64.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_stroke(
        rect,
        2.0,
        ui.visuals().widgets.noninteractive.bg_stroke,
        egui::StrokeKind::Inside,
    );
    paint_variant(ui, &painter, rect, v);
}

/// Draws `v` fitted into `rect`: its shapes, and its connection points as dots.
pub(crate) fn paint_variant(ui: &egui::Ui, painter: &egui::Painter, rect: egui::Rect, v: &Variant) {
    let size = rect.width().min(rect.height());
    let mut pts: Vec<Point> = v.shapes.iter().flat_map(|s| s.element_points()).collect();
    pts.extend(v.points.iter().map(|p| p.at));
    let Some(first) = pts.first() else {
        return;
    };
    let (mut lo, mut hi) = (*first, *first);
    for p in &pts {
        lo = Point::new(lo.x.min(p.x), lo.y.min(p.y));
        hi = Point::new(hi.x.max(p.x), hi.y.max(p.y));
    }
    let span = (hi.x - lo.x).max(hi.y - lo.y).max(1.0) + 4.0;
    let zoom = size / span as f32;
    let center = Point::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0);
    let to_screen = move |p: Point| {
        rect.center()
            + egui::vec2(
                ((p.x - center.x) as f32) * zoom,
                ((center.y - p.y) as f32) * zoom,
            )
    };
    let images = std::collections::HashMap::new();
    let mut surface = crate::egui_surface::EguiSurface {
        painter,
        zoom,
        to_screen: &to_screen,
        images: &images,
        greeking: 0.0,
    };
    let ink = crate::egui_surface::rgba(ui.visuals().text_color());
    let look = seized_io::paint::Look {
        line: ink,
        fill: ink,
        pattern: ink,
    };
    let format = seized_core::format::Format::default();
    for s in &v.shapes {
        seized_io::paint::element(&mut surface, s, &format, &look);
    }
    for p in &v.points {
        painter.circle_filled(to_screen(p.at), 2.0, ui.visuals().error_fg_color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::filter::{Criterion, Filter, Operator, Row as FilterRow};

    #[test]
    fn a_symbol_filter_and_the_sort_shape_what_is_offered() {
        // DEV-026: a saved symbol filter limits the symbols offered; the list sorts by a
        // column.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let d = SymbolDialog::default();
        let all = offered(&s, &d);
        assert!(all.len() > 10);
        let coils = Filter {
            rows: vec![FilterRow::Criterion(Criterion::new(
                "name",
                Operator::Equal,
                "K",
            ))],
        };
        s.symbol_filter
            .schemes
            .create(
                "Coils",
                "",
                seized_core::scheme::SchemeOrigin::User,
                coils.to_values(),
            )
            .unwrap();
        s.symbol_filter.activate(Some("Coils")).unwrap();
        let only = offered(&s, &d);
        assert_eq!(only.iter().map(|(_, n)| *n).collect::<Vec<_>>(), [1, 2, 3]);
        s.symbol_filter.activate(None).unwrap();
        let by_description = SymbolDialog {
            sort: Some((1, true)),
            ..Default::default()
        };
        let sorted = offered(&s, &by_description);
        assert_eq!(sorted.len(), all.len());
        assert_ne!(sorted, all, "descending by description");
    }
}

#[cfg(test)]
mod single_line_tests {
    use crate::actions::tests::test_state;
    use seized_core::command::Change;
    use seized_core::function::{self, Function, Representation};
    use seized_core::identifier::Block;
    use seized_core::page::PageType;
    use seized_core::symbol::VariantName;
    use seized_core::symbol_starter::{NAME, SINGLE_LINE_NAME};
    use seized_core::value::Value;
    use seized_geom::Point;

    fn symbol_of(s: &crate::state::AppState, id: seized_core::object::ObjectId) -> (String, u32) {
        let o = s.session().unwrap().doc.get(id).unwrap();
        let r = seized_core::component::SymbolRef::of(o).unwrap();
        (r.library, r.number)
    }

    #[test]
    fn single_line_placing_swapping_terminals_cables_and_conductor_counts() {
        // FLU-001…003, FLU-005, FLU-006 acceptance (ADR-0107).
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let sl = s
            .create_page("1", PageType::SchematicSingleLine, "", "", "")
            .unwrap();
        let ml = s
            .create_page("2", PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let doc = &s.session().unwrap().doc;
        assert!(seized_core::project_symbols::is_single_line(
            doc,
            SINGLE_LINE_NAME
        ));
        assert_eq!(
            seized_core::project_symbols::counterpart(doc, NAME, 19),
            Some((SINGLE_LINE_NAME.to_string(), 19))
        );
        assert_eq!(
            seized_core::project_symbols::counterpart(doc, NAME, 1),
            None,
            "a coil has none"
        );
        // FLU-001: navigator functions take the symbol of the page's representation.
        let motor = seized_core::project_symbols::find(doc, NAME, 19)
            .unwrap()
            .function
            .unwrap();
        let root = doc
            .of_class(seized_core::props::class::PROJECT)
            .next()
            .unwrap()
            .id;
        let c = s.completion();
        let mut unplaced = Vec::new();
        for dt in ["M1", "M2"] {
            let doc = &s.session().unwrap().doc;
            let (id, ch) =
                function::create(doc, root, &motor, &[(Block::Device, dt.into())], &c).unwrap();
            s.project.as_mut().unwrap().session.commit("f", ch).unwrap();
            unplaced.push(id);
        }
        s.place_existing(
            sl,
            unplaced[0],
            Point::new(100.0, 180.0),
            NAME,
            19,
            VariantName::A,
        )
        .unwrap();
        assert_eq!(symbol_of(&s, unplaced[0]), (SINGLE_LINE_NAME.into(), 19));
        let rep = |s: &crate::state::AppState, id| {
            Function(s.session().unwrap().doc.get(id).unwrap()).representation()
        };
        assert_eq!(rep(&s, unplaced[0]), Representation::SingleLine);
        s.place_existing(
            ml,
            unplaced[1],
            Point::new(100.0, 180.0),
            SINGLE_LINE_NAME,
            19,
            VariantName::A,
        )
        .unwrap();
        assert_eq!(symbol_of(&s, unplaced[1]), (NAME.into(), 19));
        assert_eq!(rep(&s, unplaced[1]), Representation::MultiLine);
        // FLU-002: the single-line motor swapped to multi-line keeps its DT.
        s.open_page(sl);
        s.element_selection.page = Some(sl);
        s.element_selection.ids = [unplaced[0]].into_iter().collect();
        assert_eq!(s.swap_representation().unwrap(), 1);
        assert_eq!(symbol_of(&s, unplaced[0]), (NAME.into(), 19));
        assert_eq!(rep(&s, unplaced[0]), Representation::MultiLine);
        let o = s.session().unwrap().doc.get(unplaced[0]).unwrap().clone();
        assert_eq!(Function(&o).block(Block::Device), "M1");
        assert_eq!(s.swap_representation().unwrap(), 1, "and back");
        assert_eq!(rep(&s, unplaced[0]), Representation::SingleLine);
        // FLU-003: a breaker above, a definition point on the autoconnect line with "3+PE".
        let q = s
            .place_symbol(
                sl,
                Point::new(100.0, 200.0),
                SINGLE_LINE_NAME,
                16,
                VariantName::A,
            )
            .unwrap();
        assert_eq!(rep(&s, q), Representation::SingleLine);
        s.place_definition_point(sl, Point::new(100.0, 186.0), 2.0, None)
            .unwrap();
        s.dialog = None;
        let doc = &s.session().unwrap().doc;
        let dp = seized_core::definition_point::on_page(doc, sl)
            .next()
            .unwrap()
            .id;
        s.commit_on_page(
            sl,
            "count".into(),
            vec![Change::set(
                dp,
                seized_core::connection_data::NUMBER_OF_FUNCTIONS_KEY,
                Value::Text("3+PE".into()),
            )],
        )
        .unwrap();
        let content = s.page_content(sl).unwrap();
        assert!(
            content
                .items
                .iter()
                .any(|it| it.text.as_ref().is_some_and(|t| t.lines == ["3+PE"])),
            "the conductor count shows at the connection"
        );
        // FLU-005: a single-line terminal takes no parts; its dialog has no Parts tab.
        let x = s
            .place_symbol(
                sl,
                Point::new(200.0, 200.0),
                SINGLE_LINE_NAME,
                23,
                VariantName::A,
            )
            .unwrap();
        assert!(!Function(s.session().unwrap().doc.get(x).unwrap()).takes_parts());
        assert!(s.parts_tab(x).is_none());
        // It stands for a terminal, or for its strip: then it is no terminal of the strip.
        let strips = |s: &crate::state::AppState| {
            seized_core::terminal::strips(&s.session().unwrap().doc, &s.completion())
        };
        let set = |s: &mut crate::state::AppState, designation: &str| {
            let v = Value::Text(designation.into());
            let key = seized_core::terminal::DESIGNATION_KEY;
            s.commit_on_page(sl, "t".into(), vec![Change::set(x, key, v)])
                .unwrap();
        };
        set(&mut s, "5");
        assert_eq!(strips(&s)[0].terminals, [x]);
        set(&mut s, "");
        assert!(strips(&s).is_empty());
        // FLU-001: a symbol is taken by the page's type, from either library.
        s.open_page(sl);
        assert_eq!(
            s.symbol_for_open_page(NAME, 19),
            (SINGLE_LINE_NAME.into(), 19)
        );
        assert_eq!(s.symbol_for_open_page(NAME, 1), (NAME.into(), 1));
        s.open_page(ml);
        assert_eq!(
            s.symbol_for_open_page(SINGLE_LINE_NAME, 19),
            (NAME.into(), 19)
        );
        // FLU-002: the selection lists one representation type.
        let only = super::offered(
            &s,
            &super::SymbolDialog {
                form: Some(super::Form::SingleLine),
                ..Default::default()
            },
        );
        assert!(!only.is_empty() && only.iter().all(|(l, _)| l == SINGLE_LINE_NAME));
        // FLU-006: a cable drawn on the single-line page is single-line.
        let doc = &s.session().unwrap().doc;
        let (w, ch) = seized_core::cable::new_line(
            doc,
            sl,
            Point::new(90.0, 190.0),
            Point::new(110.0, 190.0),
            false,
            &s.completion(),
        )
        .unwrap();
        s.commit_on_page(sl, "cable".into(), ch).unwrap();
        assert_eq!(rep(&s, w), Representation::SingleLine);
        // It says how many conductors it uses, from the connection's "3+PE".
        let ctx = s.derived().unwrap();
        let o = s.session().unwrap().doc.get(w).unwrap();
        assert_eq!(
            seized_core::derived::value(&ctx, o, seized_core::cable::CONDUCTORS_USED_KEY, 0),
            Some(Value::Int(4))
        );
    }
}
