//! Table editing (T3.18; spec EDT-045…047, ADR-0030): the selected functions, from any pages
//! and unplaced, as rows of a table whose columns a per-user scheme chooses; cells are edited
//! in place, pasted from spreadsheets and copied to them, and every change reaches the
//! functions at once. Connections, interruption points and potential definition points are
//! edited the same way (T4.27), with the columns of their class in the property
//! configuration in use (UI-035), else the properties they have.

use eframe::egui;
use seized_core::identifier::{Block, DEVICE_BLOCKS};
use seized_core::object::ObjectId;
use seized_core::props::Slots;
use seized_core::table_edit::{self, TableScheme};
use seized_core::value::Value;

use crate::i18n::I18n;
use crate::state::AppState;

/// The user setting naming the scheme in use.
pub const SCHEME_SETTING: &str = "user.table_edit.scheme";

/// A column of the table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Col {
    /// The page a function is placed on (read-only).
    Page,
    /// Its function definition (read-only).
    Definition,
    /// The whole DT.
    Dt,
    /// Part `k` of the device identifier split into `of` parts (EDT-046).
    DtPart { k: usize, of: usize },
    /// The whole DT beside its parts (read-only, FLU-022).
    DtPreview,
    /// The property arrangement (DEV-040).
    Arrangement,
    /// A property.
    Prop(String),
}

/// The table editing window (EDT-045).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TableEdit {
    /// The objects shown, in their original order: all of one class.
    pub ids: Vec<ObjectId>,
    /// Their class: functions have the DT and scheme columns.
    pub class: String,
    pub sort: crate::table::Sort,
    /// Selected rows, as indices into `ids`.
    pub selected: Vec<usize>,
    /// The column pasting goes to: the one last edited or clicked.
    pub column: Option<usize>,
    /// The cell being typed into: row (index into `ids`), column, text.
    pub editing: Option<(usize, usize, String)>,
    pub error: Option<String>,
}

/// The table-edit scheme dialog (EDT-047).
#[derive(Debug, Clone, PartialEq)]
pub struct SchemeDialog {
    pub scheme: String,
    /// Name typed for New, Copy and Import.
    pub name: String,
    pub values: TableScheme,
    /// The DT column heading being added.
    pub heading: String,
    /// The indexed property and the index being added as a column (NEWS-010).
    pub indexed: (String, u16),
    pub error: Option<String>,
}

impl AppState {
    /// The scheme in use (EDT-047).
    pub fn table_scheme_name(&self) -> String {
        let name = self.settings.text(SCHEME_SETTING);
        if self.table_schemes.get(&name).is_some() {
            name.to_string()
        } else {
            seized_core::scheme::DEFAULT_SCHEME.to_string()
        }
    }

    pub fn table_scheme(&self) -> TableScheme {
        self.table_schemes
            .get(&self.table_scheme_name())
            .map(|s| TableScheme::from_values(&s.values))
            .unwrap_or_default()
    }

    /// The functions "Edit in table" takes: those selected on the page, else those selected
    /// in the device navigator (FUN-014).
    pub fn table_edit_source(&self) -> Vec<ObjectId> {
        let on_page: Vec<ObjectId> = self
            .element_selection
            .page
            .map(|p| self.selected_elements(p))
            .unwrap_or_default()
            .into_iter()
            .filter(|o| o.class == seized_core::function::CLASS)
            .map(|o| o.id)
            .collect();
        if on_page.is_empty() {
            self.device_nav.selected.clone()
        } else {
            on_page
        }
    }

    /// Opens table editing for functions `ids` (EDT-045), or refreshes it.
    pub fn open_table_edit(&mut self, ids: Vec<ObjectId>) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        // One class per table: the first object's.
        let class = ids
            .iter()
            .find_map(|id| doc.get(*id))
            .map(|o| o.class.clone())
            .ok_or("Select functions to edit in the table")?;
        let ids: Vec<ObjectId> = ids
            .into_iter()
            .filter(|id| doc.get(*id).is_some_and(|o| o.class == class))
            .collect();
        self.table_edit = Some(TableEdit {
            ids,
            class,
            ..Default::default()
        });
        Ok(())
    }

    /// The class the table edits (functions when none is open).
    fn table_class(&self) -> &str {
        self.table_edit
            .as_ref()
            .map_or(seized_core::function::CLASS, |t| t.class.as_str())
    }

    /// The columns the scheme in use makes.
    pub fn table_columns(&self) -> Vec<Col> {
        let class = self.table_class();
        if class != seized_core::function::CLASS {
            // The class's columns in the property configuration, else what the rows have.
            let mut keys = crate::property_panel::scheme_keys(self, class);
            if keys.is_empty() {
                let ids = self
                    .table_edit
                    .as_ref()
                    .map(|t| t.ids.clone())
                    .unwrap_or_default();
                keys = crate::property_panel::rows_for(
                    self,
                    crate::property_panel::GridDoc::Project,
                    class,
                    &ids,
                    crate::property_panel::Mode::Filled,
                )
                .into_iter()
                .filter(|(d, slot)| *slot == 0 && !d.read_only)
                .map(|(d, _)| d.key)
                .collect();
            }
            let mut cols = vec![Col::Page];
            cols.extend(keys.into_iter().map(Col::Prop));
            return cols;
        }
        let scheme = self.table_scheme();
        let mut cols = vec![Col::Page, Col::Definition];
        if scheme.distribute_dt {
            let of = scheme.dt_columns.len();
            cols.extend((0..of).map(|k| Col::DtPart { k, of }));
            cols.push(Col::DtPreview);
        } else {
            cols.push(Col::Dt);
        }
        cols.extend(scheme.columns.iter().map(|k| {
            if k == seized_core::project_arrangements::REF_KEY {
                Col::Arrangement
            } else {
                Col::Prop(k.clone())
            }
        }));
        cols
    }

    /// The heading of `col`.
    pub fn table_title(&self, i: &I18n, col: &Col) -> String {
        match col {
            Col::Page => i.tr("Page").to_string(),
            Col::Definition => i.tr("Function definition").to_string(),
            Col::Dt => i.tr("DT").to_string(),
            Col::DtPreview => i.tr("DT preview").to_string(),
            Col::DtPart { k, .. } => self
                .table_scheme()
                .dt_columns
                .get(*k)
                .map(|h| i.tr(h).to_string())
                .unwrap_or_default(),
            Col::Arrangement => i.tr("Property arrangement").to_string(),
            Col::Prop(column) => {
                let (key, slot) = table_edit::column_key(column);
                let name = seized_core::props::PropertyRegistry::shared()
                    .get(seized_core::function::CLASS, key)
                    .map_or_else(|| key.to_string(), |d| i.tr(&d.name).to_string());
                if slot > 0 {
                    format!("{name} {slot}")
                } else {
                    name
                }
            }
        }
    }

    /// The text of cell `col` of function `id`, and whether it can be edited (EDT-045:
    /// read-only cells are greyed; a DT a function adopts is not editable, EDT-046).
    pub fn table_cell(&self, id: ObjectId, col: &Col) -> (String, bool) {
        let Some(s) = self.session() else {
            return (String::new(), false);
        };
        let Some(o) = s.doc.get(id) else {
            return (String::new(), false);
        };
        let f = seized_core::function::Function(o);
        let can = self.can_edit();
        let dt_editable =
            can && !seized_core::adoption::adopts(&s.doc, o, &self.completion().inheritance);
        match col {
            Col::Page => {
                // A connection lies on the pages it is drawn on.
                let pages = if o.class == seized_core::connection::CLASS {
                    seized_core::connection::ConnectionRef(o).pages()
                } else {
                    o.parent.into_iter().collect()
                };
                let page = pages
                    .into_iter()
                    .filter_map(|p| s.doc.get(p))
                    .filter(|p| p.class == seized_core::props::class::PAGE)
                    .map(|p| seized_core::page::PageRef(p).full_name(&self.page_structure))
                    .collect::<Vec<_>>()
                    .join(", ");
                (page, false)
            }
            Col::Definition => (
                f.definition()
                    .map(|d| d.name().to_string())
                    .unwrap_or_default(),
                false,
            ),
            Col::Dt => (f.device_tag(&self.page_structure.syntax), dt_editable),
            Col::DtPreview => (f.device_tag(&self.page_structure.syntax), false),
            Col::DtPart { k, of } => {
                let parts = table_edit::split(f.block(Block::Device), *of);
                (parts.get(*k).cloned().unwrap_or_default(), dt_editable)
            }
            Col::Arrangement => match table_edit::arrangement_cell(&s.doc, o) {
                Some(t) => (t, can),
                None => (String::new(), false),
            },
            Col::Prop(column) => {
                let (key, slot) = table_edit::column_key(column);
                let def = s.registry.get(&o.class, key);
                let shown = self
                    .derived()
                    .and_then(|ctx| {
                        seized_core::derived::value(&ctx, o, key, slot)
                            .map(|v| v.display(&ctx.display))
                    })
                    .unwrap_or_default();
                let editable = can && def.is_some_and(|d| !d.read_only && d.value_type.is_typed());
                (shown, editable)
            }
        }
    }

    /// Writes cells as one step (EDT-045): `(function, column, text)`. Read-only cells are
    /// passed over; a DT breaking the syntax check opens its dialog and nothing changes
    /// (EDT-045: the same checks as the properties dialog). How many cells changed.
    pub fn apply_table_cells(
        &mut self,
        cells: &[(ObjectId, Col, String)],
    ) -> Result<usize, String> {
        use seized_core::command::Change;
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let syntax = self.page_structure.syntax.clone();
        let check = seized_core::device_tag::SyntaxCheck::from_settings(&self.settings);
        let fmt = self.display_format();
        let s = self.session().ok_or("no project is open")?;
        let mut changes: Vec<Change> = Vec::new();
        let mut violations = Vec::new();
        let set = |changes: &mut Vec<Change>, id: ObjectId, key: &str, value: Option<Value>| {
            let (key, slot) = table_edit::column_key(key);
            changes.push(Change::SetProp {
                id,
                key: key.to_string(),
                slot,
                value,
            });
        };
        let mut n = 0;
        for (id, col, text) in cells {
            if !self.table_cell(*id, col).1 {
                continue;
            }
            let o = s.doc.get(*id).ok_or("the function no longer exists")?;
            match col {
                Col::Page | Col::Definition | Col::DtPreview => {}
                Col::Dt | Col::DtPart { .. } => {
                    let mut blocks = seized_core::device_tag::blocks_of(o);
                    if let Col::DtPart { k, of } = col {
                        let current = seized_core::function::Function(o).block(Block::Device);
                        let mut parts = table_edit::split(current, *of);
                        if let Some(p) = parts.get_mut(*k) {
                            *p = text.trim().to_string();
                        }
                        let id_text = table_edit::join(&parts);
                        blocks.retain(|(b, _)| *b != Block::Device);
                        blocks.push((Block::Device, id_text));
                    } else {
                        blocks = syntax
                            .parse_tag(text.trim(), &DEVICE_BLOCKS)
                            .map_err(|e| e.to_string())?
                            .blocks;
                    }
                    violations.extend(check.check_dt(Some(o), &blocks, &syntax));
                    for b in DEVICE_BLOCKS {
                        let new = blocks
                            .iter()
                            .find(|(x, _)| *x == b)
                            .map(|(_, v)| v.clone())
                            .unwrap_or_default();
                        if o.text(b.key()) != new {
                            let value = (!new.is_empty()).then_some(Value::Text(new));
                            set(&mut changes, *id, b.key(), value);
                        }
                    }
                    n += 1;
                }
                Col::Arrangement => {
                    let c = table_edit::arrangement_changes(&s.doc, o, text)?;
                    n += usize::from(!c.is_empty());
                    changes.extend(c);
                }
                Col::Prop(column) => {
                    let (key, slot) = table_edit::column_key(column);
                    let def = s
                        .registry
                        .get(&o.class, key)
                        .ok_or_else(|| format!("unknown property {key}"))?
                        .clone();
                    let current = o.props.get(key, slot).cloned();
                    let value =
                        seized_core::props::parse_typed(&def, text, current.as_ref(), &fmt)?;
                    if value != current {
                        set(&mut changes, *id, column, value);
                        n += 1;
                    }
                }
            }
        }
        if !self.syntax_gate_with(violations, false) {
            return Err("The DT breaks the syntax check".into());
        }
        if changes.is_empty() {
            return Ok(0);
        }
        let label = self.i18n.tr("Edit in table").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit(&label, changes)
            .map_err(|e| e.to_string())?;
        Ok(n)
    }

    /// Pastes tab-separated `text` (EDT-045: from spreadsheets): one value into the paste
    /// column of every selected row; a block of values from the first selected row and the
    /// paste column on, row by row in display order.
    pub fn paste_table(&mut self, text: &str) -> Result<usize, String> {
        let t = self.table_edit.as_ref().ok_or("the table is not open")?;
        let column = t.column.ok_or("Click a cell of the column to paste into")?;
        let cols = self.table_columns();
        let order = self.table_order();
        let lines: Vec<Vec<&str>> = text
            .trim_end_matches(['\n', '\r'])
            .split('\n')
            .map(|l| l.trim_end_matches('\r').split('\t').collect())
            .collect();
        let t = self.table_edit.as_ref().expect("checked above");
        let mut cells = Vec::new();
        if let [single] = &lines[..]
            && single.len() == 1
        {
            for r in &t.selected {
                if let Some(col) = cols.get(column) {
                    cells.push((t.ids[*r], col.clone(), single[0].to_string()));
                }
            }
        } else {
            let start = order
                .iter()
                .position(|r| t.selected.first() == Some(r))
                .unwrap_or(0);
            for (line, row) in lines.iter().zip(order.iter().skip(start)) {
                for (k, value) in line.iter().enumerate() {
                    if let Some(col) = cols.get(column + k) {
                        cells.push((t.ids[*row], col.clone(), value.to_string()));
                    }
                }
            }
        }
        self.apply_table_cells(&cells)
    }

    /// The selected rows as tab-separated text, in display order (EDT-045: for
    /// spreadsheets); all rows when none is selected.
    pub fn copy_table(&self) -> String {
        let Some(t) = self.table_edit.as_ref() else {
            return String::new();
        };
        let cols = self.table_columns();
        self.table_order()
            .into_iter()
            .filter(|r| t.selected.is_empty() || t.selected.contains(r))
            .map(|r| {
                cols.iter()
                    .map(|c| self.table_cell(t.ids[r], c).0.replace(['\t', '\n'], " "))
                    .collect::<Vec<_>>()
                    .join("\t")
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The rows in display order, as indices into the table's functions; functions that no
    /// longer exist are left out.
    pub fn table_order(&self) -> Vec<usize> {
        let Some(t) = self.table_edit.as_ref() else {
            return Vec::new();
        };
        let doc = self.session().map(|s| &s.doc);
        let mut rows: Vec<usize> = (0..t.ids.len())
            .filter(|r| doc.is_some_and(|d| d.get(t.ids[*r]).is_some()))
            .collect();
        if let Some((c, descending)) = t.sort {
            let cols = self.table_columns();
            if let Some(col) = cols.get(c) {
                let texts: std::collections::HashMap<usize, String> = rows
                    .iter()
                    .map(|r| (*r, self.table_cell(t.ids[*r], col).0))
                    .collect();
                rows.sort_by(|a, b| {
                    seized_core::page::NaturalKey::new(&texts[a])
                        .cmp(&seized_core::page::NaturalKey::new(&texts[b]))
                });
                if descending {
                    rows.reverse();
                }
            }
        }
        rows
    }
}

/// The table editing window, while open.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut t) = state.table_edit.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    egui::Window::new(i.tr("Edit in table"))
        .id(egui::Id::unique("table_edit"))
        .open(&mut open)
        .default_width(760.0)
        .default_height(420.0)
        .show(ctx, |ui| {
            state.table_edit = Some(t.clone());
            toolbar(state, ui, &i);
            if let Some(e) = state.table_edit.as_ref().and_then(|t| t.error.clone()) {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            table(state, ui, &i);
            t = state.table_edit.take().unwrap_or_default();
        });
    // Ctrl+C and Ctrl+V outside a cell copy and paste rows (EDT-045).
    if open && ctx.memory(|m| m.focused().is_none()) {
        let events = ctx.input(|inp| inp.events.clone());
        for e in events {
            state.table_edit = Some(t.clone());
            match e {
                egui::Event::Copy => ctx.copy_text(state.copy_table()),
                egui::Event::Paste(text) => {
                    let result = state.paste_table(&text);
                    if let Some(tt) = state.table_edit.as_mut() {
                        tt.error = result.err();
                    }
                }
                _ => {}
            }
            t = state.table_edit.take().unwrap_or_default();
        }
    }
    if open {
        state.table_edit = Some(t);
    }
}

fn toolbar(state: &mut AppState, ui: &mut egui::Ui, i: &I18n) {
    let functions = state.table_class() == seized_core::function::CLASS;
    ui.horizontal(|ui| {
        if functions {
            scheme_bar(state, ui, i);
        } else {
            ui.weak(i.tr("Columns: the property configuration in use"));
        }
        ui.separator();
        if ui
            .button(i.tr("Refresh"))
            .on_hover_text(i.tr("Show the functions selected now"))
            .clicked()
        {
            let ids = if functions {
                state.table_edit_source()
            } else {
                state
                    .table_edit
                    .as_ref()
                    .map(|t| t.ids.clone())
                    .unwrap_or_default()
            };
            if let Err(e) = state.open_table_edit(ids) {
                state.status = e;
            }
        }
        if ui
            .button(i.tr("Copy"))
            .on_hover_text(i.tr("Copy the selected rows for a spreadsheet"))
            .clicked()
        {
            ui.ctx().copy_text(state.copy_table());
        }
        ui.weak(i.tr("Ctrl+V pastes into the selected rows from the column last clicked"));
    });
}

/// The function table's scheme choice and its configuration (EDT-047).
fn scheme_bar(state: &mut AppState, ui: &mut egui::Ui, i: &I18n) {
    let l = ui.label(i.tr("Scheme"));
    let current = state.table_scheme_name();
    let mut chosen = None;
    egui::ComboBox::from_id_salt("table_edit_scheme")
        .selected_text(&current)
        .show_ui(ui, |ui| {
            for n in state.table_schemes.names() {
                if ui.selectable_label(n == current, n).clicked() {
                    chosen = Some(n.to_string());
                }
            }
        })
        .response
        .labelled_by(l.id);
    if let Some(n) = chosen
        && let Err(e) = state.set_setting(SCHEME_SETTING, Value::Text(n))
    {
        state.status = e;
    }
    if ui.button(i.tr("Configure…")).clicked() {
        let scheme = state.table_scheme_name();
        state.dialog = Some(crate::state::Dialog::TableScheme(Box::new(SchemeDialog {
            values: state.table_scheme(),
            scheme,
            name: String::new(),
            heading: String::new(),
            indexed: (String::new(), 1),
            error: None,
        })));
    }
}

/// What a row's pop-up menu asks for (EDT-045 context actions).
enum RowAsk {
    GoTo(ObjectId),
    Insert(Vec<ObjectId>),
    Properties(Vec<ObjectId>),
    PropertiesGlobal(ObjectId),
}

fn table(state: &mut AppState, ui: &mut egui::Ui, i: &I18n) {
    let cols = state.table_columns();
    let titles: Vec<String> = cols.iter().map(|c| state.table_title(i, c)).collect();
    let order = state.table_order();
    let t = state.table_edit.clone().unwrap_or_default();
    let cells: Vec<Vec<(String, bool)>> = order
        .iter()
        .map(|r| {
            cols.iter()
                .map(|c| state.table_cell(t.ids[*r], c))
                .collect()
        })
        .collect();
    let mut memory = state.table_memory("table_edit");
    let selected_row = order.iter().position(|r| t.selected.first() == Some(r));
    let mut editing = t.editing.clone();
    let mut commit: Option<(usize, usize, String)> = None;
    let mut click: Option<(usize, usize, bool)> = None;
    let mut ask: Option<RowAsk> = None;
    let out = crate::table::show(
        ui,
        i,
        "table_edit",
        &titles,
        t.sort,
        &mut memory,
        order.len(),
        selected_row,
        crate::table::Features {
            configurable: false,
            keyboard: false,
            ..Default::default()
        },
        |ui, display, c| {
            let row = order[display];
            let (shown, editable) = &cells[display][c];
            let id = t.ids[row];
            if c == 0 {
                // The first column selects rows and carries the row's pop-up menu.
                let label = if shown.is_empty() {
                    i.tr("(unplaced)").to_string()
                } else {
                    shown.clone()
                };
                let r = ui.selectable_label(t.selected.contains(&row), label);
                if r.clicked() {
                    click = Some((row, c, ui.input(|inp| inp.modifiers.command)));
                }
                r.context_menu(|ui| {
                    let rows: Vec<ObjectId> = if t.selected.contains(&row) {
                        t.selected.iter().map(|r| t.ids[*r]).collect()
                    } else {
                        vec![id]
                    };
                    for (label, a) in [
                        ("Go to (graphic)", RowAsk::GoTo(id)),
                        ("Insert into search results", RowAsk::Insert(rows.clone())),
                        ("Properties", RowAsk::Properties(rows)),
                        ("Properties (global)", RowAsk::PropertiesGlobal(id)),
                    ] {
                        if ui.button(i.tr(label)).clicked() {
                            ask = Some(a);
                            ui.close();
                        }
                    }
                });
                return;
            }
            if !*editable {
                let r = ui.add(
                    egui::Label::new(egui::RichText::new(shown).weak()).sense(egui::Sense::click()),
                );
                if r.clicked() {
                    click = Some((row, c, false));
                }
                return;
            }
            let mine = matches!(&editing, Some((er, ec, _)) if *er == row && *ec == c);
            let mut text = match &editing {
                Some((_, _, txt)) if mine => txt.clone(),
                _ => shown.clone(),
            };
            let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(f32::INFINITY));
            r.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::Role::TextInput,
                    true,
                    format!("{} {}", titles[c], cells[display][0].0),
                )
            });
            if r.gained_focus() {
                click = Some((row, c, true));
            }
            if r.has_focus() {
                editing = Some((row, c, text));
            } else if mine {
                editing = None;
                if text != *shown {
                    commit = Some((row, c, text));
                }
            }
        },
    );
    if out.memory_changed {
        state.set_table_memory("table_edit", memory);
    }
    let Some(t) = state.table_edit.as_mut() else {
        return;
    };
    t.editing = editing;
    if let Some(s) = out.sort_changed {
        t.sort = s;
    }
    if let Some((row, c, add)) = click {
        t.column = Some(c);
        if c == 0 {
            if add {
                if let Some(k) = t.selected.iter().position(|r| *r == row) {
                    t.selected.remove(k);
                } else {
                    t.selected.push(row);
                }
            } else {
                t.selected = vec![row];
            }
        } else if !add && !t.selected.contains(&row) {
            t.selected = vec![row];
        }
    }
    if let Some((row, c, text)) = commit {
        let id = t.ids[row];
        let result = state.apply_table_cells(&[(id, cols[c].clone(), text)]);
        if let Some(t) = state.table_edit.as_mut() {
            t.error = result.err();
        }
    }
    match ask {
        Some(RowAsk::GoTo(id)) => {
            let result = match state.table_class() {
                c if c == seized_core::function::CLASS => state.go_to_function(id),
                c if c == seized_core::connection::CLASS => state.go_to_connection(id),
                _ => state.go_to_element(id),
            };
            if let Err(e) = result {
                state.status = e;
            }
        }
        Some(RowAsk::Insert(ids)) => {
            if let Err(e) = state.insert_into_results(&ids) {
                state.status = e;
            }
        }
        Some(RowAsk::Properties(ids)) => {
            if let Err(e) = state.edit_properties(ids) {
                state.status = e;
            }
        }
        Some(RowAsk::PropertiesGlobal(id)) => state.open_properties(id, true),
        None => {}
    }
}

/// The scheme dialog (EDT-047): the scheme toolbar, whether the DT is distributed over
/// columns and their headings, and the property columns; true when it closes. OK stores the
/// values in the scheme (unless shipped) and uses it.
pub fn scheme_dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut SchemeDialog,
) -> bool {
    use crate::widgets::{KeyList, SchemeTarget, run_scheme_cmd, scheme_bar};
    use seized_core::scheme::SchemeOrigin;
    if let Some(cmd) = scheme_bar(
        ui,
        i,
        "table_edit_scheme_bar",
        &state.table_schemes,
        &d.scheme,
    ) {
        let current = d.values.to_values();
        let config_root = state.config.root.clone();
        let result = run_scheme_cmd(
            cmd,
            SchemeTarget {
                set: &mut state.table_schemes,
                selected: &d.scheme,
                origin: SchemeOrigin::User,
                config_root: &config_root,
            },
            &mut d.name,
            || current,
            i,
        )
        .and_then(|out| {
            if let Some(n) = out.selected {
                d.values = state
                    .table_schemes
                    .get(&n)
                    .map(|s| TableScheme::from_values(&s.values))
                    .unwrap_or_default();
                d.scheme = n;
            }
            if let Some(m) = out.status {
                state.status = m;
            }
            if out.changed {
                state.save_user_schemes(&state.table_schemes)?;
            }
            Ok(())
        });
        d.error = result.err();
    }
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Name"));
        ui.text_edit_singleline(&mut d.name).labelled_by(l.id);
    });
    ui.separator();
    ui.checkbox(
        &mut d.values.distribute_dt,
        i.tr("Distribute the DT over columns"),
    );
    ui.add_enabled_ui(d.values.distribute_dt, |ui| {
        ui.strong(i.tr("Column headings"));
        let mut remove = None;
        // One column stays: the identifier needs somewhere to go.
        let many = d.values.dt_columns.len() > 1;
        for (k, h) in d.values.dt_columns.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.text_edit_singleline(h)
                    .on_hover_text(i.tr("Column heading"));
                if many
                    && crate::icons::icon_button(ui, crate::icons::ui::REMOVE, i.tr("Remove"))
                        .clicked()
                {
                    remove = Some(k);
                }
            });
        }
        if let Some(k) = remove {
            d.values.dt_columns.remove(k);
        }
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("New heading"));
            ui.text_edit_singleline(&mut d.heading).labelled_by(l.id);
            if ui.button(i.tr("Add")).clicked() && !d.heading.trim().is_empty() {
                d.values.dt_columns.push(d.heading.trim().to_string());
                d.heading.clear();
            }
        });
    });
    ui.separator();
    ui.strong(i.tr("Property columns"));
    // An indexed property is a column per index (NEWS-010), added below.
    let (single, indexed): (Vec<_>, Vec<_>) = seized_core::props::PropertyRegistry::shared()
        .listed(seized_core::function::CLASS)
        .filter(|p| p.value_type.is_typed())
        .partition(|p| p.slots == Slots::Single);
    let mut candidates: Vec<(String, String)> = single
        .into_iter()
        .map(|p| (p.key.clone(), p.name.clone()))
        .collect();
    candidates.push((
        seized_core::project_arrangements::REF_KEY.to_string(),
        "Property arrangement".to_string(),
    ));
    // The indexed columns there are, for their names.
    candidates.extend(d.values.columns.iter().filter_map(|c| {
        let (key, slot) = table_edit::column_key(c);
        let p = indexed.iter().find(|p| slot > 0 && p.key == key)?;
        Some((c.clone(), format!("{} {slot}", i.tr(&p.name))))
    }));
    candidates.sort_by(|a, b| a.1.cmp(&b.1));
    KeyList {
        id_salt: "table_edit_columns",
        candidates: &candidates,
        fixed: &[],
        editable: true,
    }
    .show(ui, i, &mut d.values.columns);
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Add indexed property"));
        let mut indexed = indexed;
        indexed.sort_by(|a, b| a.name.cmp(&b.name));
        let chosen = indexed.iter().find(|p| p.key == d.indexed.0);
        egui::ComboBox::from_id_salt("table_edit_indexed")
            .selected_text(chosen.map_or("…", |p| i.tr(&p.name)))
            .height(320.0)
            .show_ui(ui, |ui| {
                for p in &indexed {
                    ui.selectable_value(&mut d.indexed.0, p.key.clone(), i.tr(&p.name))
                        .on_hover_text(&p.key);
                }
            })
            .response
            .labelled_by(l.id);
        let last = match chosen.map(|p| p.slots) {
            Some(Slots::Fixed(n)) => n.min(table_edit::INDEXED_COLUMNS),
            _ => table_edit::INDEXED_COLUMNS,
        };
        let l = ui.label(i.tr("Index"));
        ui.add(egui::DragValue::new(&mut d.indexed.1).range(1..=last))
            .labelled_by(l.id);
        let column = table_edit::indexed_column(&d.indexed.0, d.indexed.1);
        let new = chosen.is_some() && !d.values.columns.contains(&column);
        if ui
            .add_enabled(new, egui::Button::new(i.tr("Add column")))
            .clicked()
        {
            d.values.columns.push(column);
        }
    });
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            let shipped = state
                .table_schemes
                .get(&d.scheme)
                .is_none_or(|s| s.origin.read_only());
            if shipped {
                d.error = Some(
                    i.tr("The Default scheme cannot be changed: enter a name and click New.")
                        .to_string(),
                );
                return false;
            }
            let result = state
                .table_schemes
                .save(&d.scheme, d.values.to_values())
                .map_err(|e| e.to_string())
                .and_then(|_| state.save_user_schemes(&state.table_schemes))
                .and_then(|_| state.set_setting(SCHEME_SETTING, Value::Text(d.scheme.clone())));
            match result {
                Ok(()) => true,
                Err(e) => {
                    d.error = Some(e);
                    false
                }
            }
        }
        Some(false) => true,
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::PageType;
    use seized_geom::pt;

    /// Three coils K1…K3 on page "1"; their ids.
    fn three_coils(s: &mut AppState) -> Vec<ObjectId> {
        let page = s
            .create_page("1", PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let mut ids = Vec::new();
        for (n, x) in [(1, 100.0), (2, 200.0), (3, 300.0)] {
            let id = s
                .place_symbol(
                    page,
                    pt(x, 200.0),
                    "IEC_Symbol",
                    1,
                    seized_core::symbol::VariantName::A,
                )
                .unwrap();
            s.set_property(
                &[id],
                Block::Device.key(),
                0,
                Some(Value::Text(format!("K{n}"))),
            )
            .unwrap();
            ids.push(id);
        }
        ids
    }

    #[test]
    fn connections_are_edited_in_a_table_of_their_own() {
        // EDT-045, CON-039: an unplaced connection edited in the table; its properties are
        // the columns, and a mixed selection keeps the first object's class.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let coils = three_coils(&mut s);
        let c = s
            .new_connection(&crate::connection_nav::NewDialog::default())
            .unwrap();
        let key = seized_core::connection_data::DESIGNATION_KEY;
        s.set_property(&[c], key, 0, Some(Value::Text("W1".into())))
            .unwrap();
        s.open_table_edit(vec![c, coils[0]]).unwrap();
        let t = s.table_edit.clone().unwrap();
        assert_eq!(t.class, seized_core::connection::CLASS);
        assert_eq!(t.ids, vec![c]);
        let col = Col::Prop(key.into());
        assert!(s.table_columns().contains(&col), "{:?}", s.table_columns());
        assert_eq!(s.table_cell(c, &col), ("W1".into(), true));
        assert_eq!(s.apply_table_cells(&[(c, col.clone(), "W7".into())]), Ok(1));
        assert_eq!(s.table_cell(c, &col).0, "W7");
        assert!(!s.table_columns().contains(&Col::Dt));
    }

    fn column(s: &AppState, col: &Col) -> usize {
        s.table_columns().iter().position(|c| c == col).unwrap()
    }

    #[test]
    fn pasting_one_value_fills_the_selected_rows() {
        // EDT-045 acceptance: "24-240V" pasted into a column of the coil rows reaches every
        // coil at once, as one step. (The acceptance names technical characteristics, which
        // the property model makes a quantity; a text column stands in, ADR-0030.)
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let ids = three_coils(&mut s);
        s.open_table_edit(ids.clone()).unwrap();
        let tech = Col::Prop("engraving_text".into());
        let k = column(&s, &tech);
        let t = s.table_edit.as_mut().unwrap();
        t.selected = vec![0, 1, 2];
        t.column = Some(k);
        assert_eq!(s.paste_table("24-240V\n").unwrap(), 3);
        for id in &ids {
            assert_eq!(s.table_cell(*id, &tech).0, "24-240V");
        }
        assert!(s.session().unwrap().history.can_undo());
        // A block of values goes row by row from the first selected row.
        let t = s.table_edit.as_mut().unwrap();
        t.selected = vec![1];
        s.paste_table("12V\n48V").unwrap();
        let cells: Vec<String> = ids.iter().map(|id| s.table_cell(*id, &tech).0).collect();
        assert_eq!(cells, ["24-240V", "12V", "48V"]);
        // Copying gives the rows as tab-separated lines.
        s.table_edit.as_mut().unwrap().selected = vec![2];
        assert!(s.copy_table().ends_with("\t48V"), "{}", s.copy_table());
        // Read-only columns are passed over.
        assert!(!s.table_cell(ids[0], &Col::Page).1);
        assert!(!s.table_cell(ids[0], &Col::Definition).1);
    }

    #[test]
    fn the_device_identifier_is_edited_in_parts() {
        // EDT-046: "1V2" under three headings shows 1, V, 2; editing a part rewrites the
        // identifier. EDT-047: the scheme says so.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let ids = three_coils(&mut s);
        s.set_property(
            &[ids[0]],
            Block::Device.key(),
            0,
            Some(Value::Text("1V2".into())),
        )
        .unwrap();
        let scheme = TableScheme {
            distribute_dt: true,
            dt_columns: vec!["Circuit".into(), "Code".into(), "Item".into()],
            columns: vec![],
        };
        s.table_schemes
            .create(
                "Split",
                "",
                seized_core::scheme::SchemeOrigin::User,
                scheme.to_values(),
            )
            .unwrap();
        s.set_setting(SCHEME_SETTING, Value::Text("Split".into()))
            .unwrap();
        s.open_table_edit(ids.clone()).unwrap();
        let parts: Vec<Col> = (0..3).map(|k| Col::DtPart { k, of: 3 }).collect();
        let shown: Vec<String> = parts.iter().map(|c| s.table_cell(ids[0], c).0).collect();
        assert_eq!(shown, ["1", "V", "2"]);
        s.apply_table_cells(&[(ids[0], parts[2].clone(), "5".into())])
            .unwrap();
        let o = s.session().unwrap().doc.get(ids[0]).unwrap();
        assert_eq!(o.text(Block::Device.key()), "1V5");
    }

    #[test]
    fn supplementary_field_150_is_a_column_that_displays_and_edits() {
        // NEWS-010 AC.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let ids = three_coils(&mut s);
        let column = table_edit::indexed_column(table_edit::SUPPLEMENTARY_KEY, 150);
        let scheme = TableScheme {
            distribute_dt: false,
            dt_columns: vec![],
            columns: vec![column.clone()],
        };
        s.table_schemes
            .create(
                "Supplementary",
                "",
                seized_core::scheme::SchemeOrigin::User,
                scheme.to_values(),
            )
            .unwrap();
        s.set_setting(SCHEME_SETTING, Value::Text("Supplementary".into()))
            .unwrap();
        s.open_table_edit(ids.clone()).unwrap();
        let col = Col::Prop(column);
        assert!(s.table_columns().contains(&col));
        assert!(s.table_title(&s.i18n.clone(), &col).ends_with("150"));
        assert!(s.table_cell(ids[0], &col).1, "editable");
        s.apply_table_cells(&[(ids[0], col.clone(), "Note".into())])
            .unwrap();
        assert_eq!(s.table_cell(ids[0], &col).0, "Note");
        let o = s.session().unwrap().doc.get(ids[0]).unwrap();
        assert!(o.props.get(table_edit::SUPPLEMENTARY_KEY, 150).is_some());
        assert!(o.props.get(table_edit::SUPPLEMENTARY_KEY, 0).is_none());
    }

    #[test]
    fn a_dt_breaking_the_syntax_check_is_refused() {
        // EDT-045: the DT column goes through the checks of the properties dialog.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let ids = three_coils(&mut s);
        s.set_setting("project.dt_check.devices.enabled", Value::Bool(true))
            .unwrap();
        s.set_setting(
            "project.dt_check.devices.charset",
            Value::Text("upper".into()),
        )
        .unwrap();
        s.open_table_edit(ids.clone()).unwrap();
        assert!(
            s.apply_table_cells(&[(ids[0], Col::Dt, "-k9".into())])
                .is_err()
        );
        assert!(s.syntax_error.is_some(), "the syntax check dialog opens");
        let o = s.session().unwrap().doc.get(ids[0]).unwrap();
        assert_eq!(o.text(Block::Device.key()), "K1", "unchanged");
        s.syntax_error = None;
        s.apply_table_cells(&[(ids[0], Col::Dt, "-K9".into())])
            .unwrap();
        assert_eq!(s.table_cell(ids[0], &Col::Dt).0, "-K9");
    }

    #[test]
    fn each_user_keeps_their_own_schemes() {
        // EDT-047 acceptance: two users keep different schemes.
        let tmp = tempfile::tempdir().unwrap();
        // As at start-up: the user's schemes load with the workspaces.
        let state_of = |user: &str| {
            let mut s = AppState::with_env(
                Box::new(seized_store::project_file::FixedEnv {
                    user: user.into(),
                    host: "box".into(),
                }),
                tmp.path().to_path_buf(),
            );
            s.load_workspaces();
            s
        };
        let mut a = state_of("anna");
        a.table_schemes
            .create(
                "Anna's",
                "",
                seized_core::scheme::SchemeOrigin::User,
                TableScheme::default().to_values(),
            )
            .unwrap();
        a.save_user_schemes(&a.table_schemes).unwrap();
        assert!(state_of("anna").table_schemes.get("Anna's").is_some());
        assert!(state_of("ben").table_schemes.get("Anna's").is_none());
    }

    #[test]
    fn the_arrangement_column_takes_known_names_only() {
        // DEV-040: the property arrangement as a column of function tables.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let ids = three_coils(&mut s);
        s.open_table_edit(ids.clone()).unwrap();
        assert_eq!(s.table_cell(ids[0], &Col::Arrangement).0, "");
        assert!(
            s.apply_table_cells(&[(ids[0], Col::Arrangement, "Nonexistent".into())])
                .is_err()
        );
        s.apply_table_cells(&[(
            ids[0],
            Col::Arrangement,
            seized_core::symbol::DEFAULT_SETTING.into(),
        )])
        .unwrap();
        assert_eq!(
            s.table_cell(ids[0], &Col::Arrangement).0,
            seized_core::symbol::DEFAULT_SETTING
        );
    }
}
