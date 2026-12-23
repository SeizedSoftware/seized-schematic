//! The device list dialog (T5.10; spec FUN-022…024, FUN-036, FUN-005): the project's
//! planned parts with what they allow and what is used, edited in place; New, Add part,
//! Delete, Insert device, Export, Import and Go to (graphic).

use std::path::Path;

use seized_core::device_list as dl;
use seized_core::object::ObjectId;
use seized_core::part_reference as pr;
use seized_core::value::Value;

use crate::filter_ui::NavList;
use crate::i18n::I18n;
use crate::parts_editor::PartsEditor;
use crate::property_panel::GridDoc;
use crate::state::AppState;

/// The device list dialog (FUN-023).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DeviceListDialog {
    pub selected: Option<ObjectId>,
    /// The column sorted by, and descending (FUN-023: sortable by header); none keeps the
    /// default order by system part and device description.
    pub sort: Option<(usize, bool)>,
    /// Add part: the part chooser, open (FUN-036).
    pub chooser: Option<PartsEditor>,
    pub error: Option<String>,
    pub message: Option<String>,
}

/// Adding a part to a device that has parts (FUN-027): extend or replace them.
#[derive(Debug, Clone, PartialEq)]
pub struct AddPart {
    pub function: ObjectId,
    pub part: (String, String),
}

/// The format of an exported or imported list (FUN-023).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Format {
    Xml,
    Csv,
    Text,
}

impl Format {
    /// The format AUTO-031's FORMAT names: XML, CSV or TXT.
    pub(crate) fn from_key(key: &str) -> Option<Format> {
        match key.to_ascii_uppercase().as_str() {
            "XML" => Some(Format::Xml),
            "CSV" => Some(Format::Csv),
            "TXT" | "TEXT" => Some(Format::Text),
            _ => None,
        }
    }

    /// The format of `file` by its extension.
    fn of(file: &Path) -> Format {
        let ext = file
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        match ext.as_str() {
            "xml" => Format::Xml,
            "csv" => Format::Csv,
            _ => Format::Text,
        }
    }
}

/// The list's table, for its remembered layout and columns (UI-031, UI-034).
const TABLE: &str = "device_list";
/// The columns of the part number and the variant in [`COLUMNS`].
const NUMBER_COLUMN: usize = 1;
const VARIANT_COLUMN: usize = 9;

/// Entry `o`'s value of `key`: derived (FUN-024) or its own.
fn value(
    doc: &seized_core::object::Document,
    o: &seized_core::object::Object,
    key: &str,
) -> Option<Value> {
    dl::derived(doc, o, key, 0).or_else(|| o.get(key).cloned())
}

/// Entry `o` as the list's filter tests it (FUN-023): with its derived values.
pub fn tested(
    doc: &seized_core::object::Document,
    o: &seized_core::object::Object,
) -> seized_core::object::Object {
    let mut out = o.clone();
    for key in COLUMNS
        .iter()
        .map(|(k, _)| *k)
        .chain(dl::FROM_PART.iter().map(|(k, _)| *k))
    {
        if let Some(v) = dl::derived(doc, o, key, 0) {
            out.props.insert_raw(key, 0, v);
        }
    }
    out
}

/// The user setting breaking assemblies down during part selection (PART-002, FUN-022).
const BREAK_UP_SETTING: &str = "user.parts.break_up_assemblies";

/// The list's columns (FUN-023), key and heading.
const COLUMNS: [(&str, &str); 11] = [
    (dl::SPARE_KEY, "Spare quantity"),
    (dl::NUMBER_KEY, "Part number"),
    (dl::SYSTEM_PART_KEY, "System part"),
    (dl::DESCRIPTION_KEY, "Device description"),
    (dl::ALLOWED_KEY, "Number allowed"),
    (dl::TOTAL_KEY, "Total allowed"),
    (dl::USED_KEY, "Used quantity"),
    ("type_number", "Type number"),
    ("order_number", "Order number"),
    (dl::VARIANT_KEY, "Variant"),
    ("manufacturer", "Manufacturer"),
];

impl AppState {
    /// The main function of `f`'s device; `f` itself without one.
    pub fn device_main(&self, f: ObjectId) -> ObjectId {
        let c = self.completion();
        self.session()
            .and_then(|s| {
                seized_core::function::device_of(&s.doc, f, &c)
                    .into_iter()
                    .find(|m| {
                        s.doc
                            .get(*m)
                            .is_some_and(|o| seized_core::function::Function(o).is_main())
                    })
            })
            .unwrap_or(f)
    }

    /// Part `number` (`variant`) at main function `main` (FUN-027, FUN-016): after its
    /// parts, or in their place with `replace`; the part stored in the project. One step.
    pub fn add_part_to_device(
        &mut self,
        main: ObjectId,
        number: &str,
        variant: &str,
        replace: bool,
    ) -> Result<(), String> {
        use seized_core::part_reference as pr;
        let mut changes = self.store_missing_parts(&[(number.into(), variant.into())])?;
        let project = &self.session().ok_or("no project is open")?.doc;
        let mut rows = if replace {
            Vec::new()
        } else {
            pr::rows(project, main)
        };
        if !rows
            .iter()
            .any(|r| r.number == number && r.variant == variant)
        {
            rows.push(pr::Row::new(number, variant));
        }
        changes.extend(pr::set_rows(project, main, &rows)?);
        self.device_list_step("Add part", changes)?;
        // PART-037: a part of several fluid trades asks which one applies.
        self.ask_trade_for_part(main, number, variant);
        Ok(())
    }

    pub(crate) fn project_root(&self) -> Result<ObjectId, String> {
        Ok(self.project.as_ref().ok_or("no project is open")?.root)
    }

    fn device_list_step(
        &mut self,
        label: &str,
        changes: Vec<seized_core::command::Change>,
    ) -> Result<(), String> {
        if changes.is_empty() {
            return Ok(());
        }
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session.commit(label, changes).map_err(|e| e.to_string())
    }

    /// Every entry of the device list deleted, as one step (AUTO-031); how many.
    pub fn delete_device_list(&mut self) -> Result<usize, String> {
        let changes: Vec<seized_core::command::Change> =
            dl::entries(&self.session().ok_or("no project is open")?.doc)
                .iter()
                .map(|e| seized_core::command::Change::Remove(e.id))
                .collect();
        let n = changes.len();
        self.device_list_step("Delete device list", changes)?;
        Ok(n)
    }

    /// Add part (FUN-036): each chosen part an entry allowed once, at the end.
    pub fn add_to_device_list(
        &mut self,
        parts: &[(String, String)],
    ) -> Result<Vec<ObjectId>, String> {
        let root = self.project_root()?;
        // FUN-022: part selection breaks assemblies down as the parts setting says.
        let break_up = self.settings.bool(BREAK_UP_SETTING);
        let mut wanted: Vec<(String, String, i64)> = Vec::new();
        for (n, v) in parts {
            let inner = match (&self.parts, break_up) {
                (Some(db), true) => dl::assembly_parts(&db.session.doc, n, v),
                _ => Vec::new(),
            };
            if inner.is_empty() {
                wanted.push((n.clone(), v.clone(), 1));
            } else {
                wanted.extend(inner);
            }
        }
        let mut ids = Vec::new();
        let changes = wanted
            .iter()
            .map(|(n, v, allowed)| {
                let (id, c) = dl::new_entry(root, n, v, *allowed);
                ids.push(id);
                c
            })
            .collect();
        self.device_list_step("Add part", changes)?;
        Ok(ids)
    }

    /// Breaks the assembly of entry `entry` down into its parts (FUN-022), from the
    /// project's copy of the part, else the parts database's. Returns how many entries
    /// replace it.
    pub fn break_down_device_list_entry(&mut self, entry: ObjectId) -> Result<usize, String> {
        let o = self
            .session()
            .and_then(|s| s.doc.get(entry))
            .ok_or("The entry is gone")?
            .clone();
        let (number, variant) = (o.text(dl::NUMBER_KEY), o.text(dl::VARIANT_KEY));
        let project = &self.session().ok_or("no project is open")?.doc;
        let changes = if pr::stored(project, number, variant).is_some() {
            dl::break_down(project, &o)?
        } else {
            let db = self.parts_database()?;
            dl::break_down(&db.session.doc, &o)?
        };
        let n = changes.len() - 1;
        self.device_list_step("Break down assembly", changes)?;
        Ok(n)
    }

    /// Insert device from entry `entry` (FUN-005, FUN-024): the part's device inserted, its
    /// main function taking the entry's trade and subtrade.
    pub fn insert_device_from_list(&mut self, entry: ObjectId) -> Result<(), String> {
        let o = self
            .session()
            .and_then(|s| s.doc.get(entry))
            .ok_or("The entry is gone")?
            .clone();
        self.insert_device(o.text(dl::NUMBER_KEY), o.text(dl::VARIANT_KEY))?;
        let Some(main) = (match &self.tools.active {
            crate::tools::Tool::PlaceSymbol { existing, .. } => existing.first().copied(),
            _ => None,
        }) else {
            return Ok(());
        };
        let mut changes = Vec::new();
        if let Some(t) = o.get(dl::TRADE_KEY) {
            changes.push(seized_core::command::Change::set(main, "trade", t.clone()));
        }
        let sub = o.text(dl::SUBTRADE_KEY);
        if !sub.is_empty() {
            changes.push(seized_core::command::Change::SetProp {
                id: main,
                key: "subtrade_of_part_reference".into(),
                slot: 1,
                value: Some(Value::MlText(seized_core::value::MlText::single(
                    seized_core::value::Lang::new(""),
                    sub,
                ))),
            });
        }
        self.device_list_step("Trade", changes)
    }

    /// Export (FUN-023): every entry, as XML, CSV or tab-separated text; without
    /// `format`, by the file's extension.
    pub(crate) fn export_device_list(
        &self,
        file: &Path,
        format: Option<Format>,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let text = match format.unwrap_or_else(|| Format::of(file)) {
            Format::Xml => seized_store::device_list_xml::to_xml(&dl::exported(doc)),
            Format::Csv => dl::export(doc, ';'),
            Format::Text => dl::export(doc, '\t'),
        };
        std::fs::write(file, text).map_err(|e| format!("{}: {e}", file.display()))
    }

    /// Import (FUN-023): part number, number allowed and device description appended;
    /// without `format`, by the file's extension.
    pub(crate) fn import_device_list(
        &mut self,
        file: &Path,
        format: Option<Format>,
    ) -> Result<usize, String> {
        let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
        let rows: Vec<Vec<String>> = match format.unwrap_or_else(|| Format::of(file)) {
            Format::Xml => seized_store::device_list_xml::from_xml(&text)?,
            Format::Csv => seized_core::csv::parse(&text),
            Format::Text => text
                .lines()
                .map(|l| l.split('\t').map(str::to_string).collect())
                .collect(),
        };
        let changes = dl::import(self.project_root()?, &rows);
        let n = changes.len();
        self.device_list_step("Import device list", changes)?;
        Ok(n)
    }

    /// Go to (graphic) (FUN-023): the first placed function using the entry's part.
    pub fn go_to_device_list_part(&mut self, entry: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let number = doc
            .get(entry)
            .ok_or("The entry is gone")?
            .text(dl::NUMBER_KEY)
            .to_string();
        let f = doc
            .of_class(seized_core::part_reference::CLASS)
            .filter(|r| r.text(seized_core::part_reference::NUMBER_KEY) == number)
            .filter_map(|r| r.parent)
            .find(|f| {
                doc.get(*f)
                    .is_some_and(|o| seized_core::function::Function(o).is_placed(doc))
            })
            .ok_or_else(|| format!("No placed device uses {number}"))?;
        self.go_to_function(f)
    }
}

/// The list's rows (FUN-023): each entry with its cells and whether it uses more than
/// allowed; with several projects open, every one's entries, its name the first cell.
fn list_rows(
    state: &AppState,
    extra: &[String],
    fmt: &seized_core::value::DisplayFormat,
) -> Vec<(ObjectId, Vec<String>, bool)> {
    let several = !state.others.is_empty();
    let filter = state.nav_filters[&NavList::DeviceList].filter().cloned();
    let mut rows = Vec::new();
    for project in state.open_projects() {
        let doc = &project.session.doc;
        let name = project.name();
        // FUN-023: the filter, as in the navigators.
        for o in dl::entries(doc).into_iter().filter(|o| {
            filter
                .as_ref()
                .is_none_or(|f| f.matches(&tested(doc, o), fmt))
        }) {
            let cells = several
                .then(|| name.clone())
                .into_iter()
                .chain(
                    COLUMNS
                        .iter()
                        .map(|(k, _)| *k)
                        .chain(extra.iter().map(String::as_str))
                        .map(|k| value(doc, o, k).map(|v| v.display(fmt)).unwrap_or_default()),
                )
                .collect();
            let negative = matches!(
                dl::derived(doc, o, dl::SPARE_KEY, 0),
                Some(Value::Int(n)) if n < 0
            );
            rows.push((o.id, cells, negative));
        }
    }
    rows
}

/// The dialog; true when it closes.
pub fn dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut DeviceListDialog,
) -> bool {
    let fmt = state.display_format();
    let Some(s) = state.session() else {
        return true;
    };
    // UI-034: the property columns the user added after the list's own.
    let mut memory = state.table_memory(TABLE);
    let extra = memory.extra.clone();
    // FUN-023: with several projects open, each one's entries, its name first.
    let several = !state.others.is_empty();
    let first = usize::from(several);
    let mut titles: Vec<String> = several
        .then(|| i.tr("Project").to_string())
        .into_iter()
        .chain(COLUMNS.iter().map(|(_, h)| i.tr(h).to_string()))
        .collect();
    titles.extend(extra.iter().map(|k| {
        s.registry
            .get(dl::CLASS, k)
            .map_or_else(|| k.clone(), |p| i.tr(&p.name).to_string())
    }));
    let rows = list_rows(state, &extra, &fmt);
    let doc = &s.doc;
    let cells: Vec<Vec<String>> = rows.iter().map(|r| r.1.clone()).collect();
    let order = crate::nav_list::order(&cells, d.sort);
    if d.selected
        .is_some_and(|s| !rows.iter().any(|(id, _, _)| *id == s))
    {
        d.selected = None;
    }
    // The commands change the current project: another's entry is only shown.
    let sel_current = d.selected.filter(|id| doc.get(*id).is_some());
    let mut result: Result<(), String> = Ok(());
    ui.horizontal_wrapped(|ui| {
        if ui.button(i.tr("New")).clicked() {
            result = state
                .add_to_device_list(&[(String::new(), String::new())])
                .map(|ids| d.selected = ids.first().copied());
        }
        if ui.button(i.tr("Add part…")).clicked() {
            match state.parts_database() {
                Ok(_) => {
                    d.chooser = Some(PartsEditor {
                        read_only: true,
                        choosing: true,
                        prop_tree: true,
                        ..Default::default()
                    })
                }
                Err(e) => result = Err(e),
            }
        }
        let sel = sel_current;
        if ui
            .add_enabled(sel.is_some(), egui::Button::new(i.tr("Delete")))
            .clicked()
            && let Some(id) = sel
        {
            result =
                state.device_list_step("Delete", vec![seized_core::command::Change::Remove(id)]);
        }
        // FUN-022: an assembly gives way to its parts.
        if ui
            .add_enabled(
                sel.is_some(),
                egui::Button::new(i.tr("Break down assembly")),
            )
            .clicked()
            && let Some(id) = sel
        {
            result = state.break_down_device_list_entry(id).map(|n| {
                d.selected = None;
                d.message = Some(format!("{n} {}", i.tr("entries replace the assembly")));
            });
        }
        // FUN-005, FUN-027: Insert device from the list.
        if ui
            .add_enabled(sel.is_some(), egui::Button::new(i.tr("Insert device")))
            .clicked()
            && let Some(id) = sel
        {
            result = state.insert_device_from_list(id);
        }
        // FUN-016: Assign: the entry's part goes to the devices of the components clicked.
        if ui
            .add_enabled(sel.is_some(), egui::Button::new(i.tr("Assign")))
            .clicked()
            && let Some(id) = sel
            && let Some(o) = state.session().and_then(|s| s.doc.get(id))
        {
            let part = (
                o.text(dl::NUMBER_KEY).to_string(),
                o.text(dl::VARIANT_KEY).to_string(),
            );
            state.start_tool(crate::tools::Tool::AssignPart { part });
        }
        if ui
            .add_enabled(sel.is_some(), egui::Button::new(i.tr("Go to (graphic)")))
            .clicked()
            && let Some(id) = sel
        {
            result = state.go_to_device_list_part(id);
        }
        // FUN-023: the placed functions using the entry's part into the search results.
        if ui
            .add_enabled(
                sel.is_some(),
                egui::Button::new(i.tr("Insert into search results")),
            )
            .clicked()
            && let Some(id) = sel
        {
            let users: Vec<ObjectId> = state.session().map_or_else(Vec::new, |s| {
                let n = s.doc.get(id).map(|o| o.text(dl::NUMBER_KEY).to_string());
                s.doc
                    .of_class(seized_core::part_reference::CLASS)
                    .filter(|r| {
                        Some(r.text(seized_core::part_reference::NUMBER_KEY)) == n.as_deref()
                    })
                    .filter_map(|r| r.parent)
                    .collect()
            });
            result = state
                .insert_into_results(&users)
                .map(|n| d.message = Some(format!("{n} {}", i.tr("object(s) inserted"))));
        }
        if ui.button(i.tr("Export…")).clicked()
            && let Some(f) = state.picker.save_file(
                &state.projects_dir,
                "device_list.csv",
                crate::picker::FileKind::DeviceList,
            )
        {
            result = state.export_device_list(&f, None);
        }
        if ui.button(i.tr("Import…")).clicked()
            && let Some(f) = state
                .picker
                .open_file(&state.projects_dir, crate::picker::FileKind::DeviceList)
        {
            result = state
                .import_device_list(&f, None)
                .map(|n| d.message = Some(format!("{n} {}", i.tr("entries imported"))));
        }
    });
    if let Err(e) = result {
        d.error = Some(e);
    }
    crate::filter_ui::nav_selector(state, ui, NavList::DeviceList);
    let selected_row = d
        .selected
        .and_then(|s| order.iter().position(|r| rows[*r].0 == s));
    let mut clicked: Option<ObjectId> = None;
    // The table takes the height it is given; the entry's properties stay below it.
    let height = ui.available_height().min(300.0);
    let out = ui
        .allocate_ui(egui::vec2(ui.available_width(), height), |ui| {
            crate::table::show(
                ui,
                i,
                TABLE,
                &titles,
                d.sort,
                &mut memory,
                order.len(),
                selected_row,
                crate::table::Features {
                    configurable: true,
                    keyboard: false,
                },
                |ui, r, c| {
                    let (id, cells, negative) = &rows[order[r]];
                    // FUN-023: rows using more than allowed are flagged.
                    let text = if c == first && *negative {
                        egui::RichText::new(format!("! {}", cells[c]))
                            .color(ui.visuals().error_fg_color)
                    } else {
                        egui::RichText::new(cells[c].as_str())
                    };
                    let resp = ui
                        .selectable_label(d.selected == Some(*id), text)
                        .interact(egui::Sense::drag());
                    // FUN-027: dragged onto a page the entry's device is inserted, with Ctrl+Shift
                    // its part assigned.
                    if c == first + NUMBER_COLUMN {
                        crate::device_insert_ui::drag_part(
                            ui,
                            &resp,
                            &cells[c],
                            &cells[first + VARIANT_COLUMN],
                        );
                    }
                    if resp.clicked() {
                        clicked = Some(*id);
                    }
                },
            )
        })
        .inner;
    if let Some(id) = clicked {
        d.selected = Some(id);
    }
    // FUN-022, UI-040: the graphical preview shows the selected entry's part, its image and
    // the macro it places.
    state.part_preview = d
        .selected
        .and_then(|id| {
            let o = state.session()?.doc.get(id)?;
            let db = state.parts.as_ref()?;
            seized_core::parts::find(
                &db.session.doc,
                o.text(dl::NUMBER_KEY),
                o.text(dl::VARIANT_KEY),
            )
            .map(|p| p.id)
        })
        .into_iter()
        .collect();
    if let Some(sort) = out.sort_changed {
        d.sort = sort;
    }
    if out.memory_changed {
        state.set_table_memory(TABLE, memory);
    }
    if out.configure {
        state.nav_columns = Some(crate::nav_list::ColumnsDialog {
            table: TABLE.to_string(),
            class: dl::CLASS.to_string(),
            keys: extra,
        });
    }
    // The selected entry's properties (FUN-024): read-only ones derived; of the current
    // project's entries only.
    if let Some(id) = d
        .selected
        .filter(|id| state.session().is_some_and(|s| s.doc.get(*id).is_some()))
    {
        ui.separator();
        let objs = [id];
        let rows = crate::property_panel::rows_for(
            state,
            GridDoc::Project,
            dl::CLASS,
            &objs,
            crate::property_panel::Mode::All,
        );
        let edit = crate::property_panel::property_grid(
            state,
            GridDoc::Project,
            ui,
            "device_list_entry",
            dl::CLASS,
            &objs,
            &rows,
            "",
        );
        if let Some(e) = edit {
            crate::property_panel::apply_edit(state, GridDoc::Project, e, &fmt);
        }
        if let Some(m) = state.prop_ui.message.take() {
            d.error = Some(m);
        }
    }
    chooser(state, ui.ctx(), i, d);
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    if let Some(m) = &d.message {
        ui.label(m);
    }
    ui.button(i.tr("Close")).clicked()
}

/// Add part's chooser (FUN-036): OK appends the chosen parts.
fn chooser(state: &mut AppState, ctx: &egui::Context, i: &I18n, d: &mut DeviceListDialog) {
    let Some(mut ed) = d.chooser.take() else {
        return;
    };
    let mut keep = true;
    let mut chosen = None;
    egui::Window::new(i.tr("Part selection"))
        .id(egui::Id::unique("device_list_chooser"))
        .default_size([520.0, 520.0])
        .show(ctx, |ui| {
            crate::parts_editor::toolbar(state, ui, i, &mut ed);
            ui.separator();
            crate::parts_editor::navigation(state, ui, i, &mut ed);
            ui.separator();
            match crate::parts_editor::chooser_ok_cancel(ui, i, &mut ed) {
                Some(true) => {
                    chosen = Some(state.parts_chosen(&ed));
                    keep = false;
                }
                Some(false) => keep = false,
                None => {}
            }
        });
    if let Some(ids) = chosen {
        let parts: Vec<(String, String)> = state.parts.as_ref().map_or_else(Vec::new, |db| {
            ids.iter()
                .filter_map(|id| db.session.doc.get(*id))
                .map(|o| {
                    let p = seized_core::parts::Part(o);
                    (p.number().to_string(), p.variant().to_string())
                })
                .collect()
        });
        if let Err(e) = state.add_to_device_list(&parts) {
            d.error = Some(e);
        }
    }
    if keep {
        d.chooser = Some(ed);
    }
}

/// The Add part question (FUN-027); true when it closes.
pub fn add_part_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &AddPart) -> bool {
    ui.label(format!(
        "{} {}",
        i.tr("The device has parts already. Add part"),
        d.part.0
    ));
    // None: still open; Some(None): cancelled; Some(Some(replace)): answered.
    let mut answer: Option<Option<bool>> = None;
    ui.horizontal(|ui| {
        if ui.button(i.tr("Extend")).clicked() {
            answer = Some(Some(false));
        }
        if ui.button(i.tr("Replace")).clicked() {
            answer = Some(Some(true));
        }
        if ui.button(i.tr("Cancel")).clicked() {
            answer = Some(None);
        }
    });
    match answer {
        Some(Some(replace)) => {
            if let Err(e) = state.add_part_to_device(d.function, &d.part.0, &d.part.1, replace) {
                state.status = e;
            }
            true
        }
        Some(None) => true,
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    #[test]
    fn parts_are_added_exported_imported_and_monitored() {
        // FUN-036: Add part appends monitored entries; FUN-023: export and import append the
        // three fields; FUN-022: the spare quantity follows the use.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let ids = s
            .add_to_device_list(&[("K".into(), String::new())])
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let o = doc.get(ids[0]).unwrap();
        assert_eq!(o.get(dl::ALLOWED_KEY), Some(&Value::Int(1)));
        assert_eq!(dl::derived(doc, o, dl::SPARE_KEY, 0), Some(Value::Int(1)));
        let file = tmp.path().join("list.csv");
        s.export_device_list(&file, None).unwrap();
        assert_eq!(s.import_device_list(&file, None).unwrap(), 1);
        assert_eq!(dl::entries(&s.session().unwrap().doc).len(), 2);
        let txt = tmp.path().join("list.txt");
        s.export_device_list(&txt, None).unwrap();
        assert_eq!(s.import_device_list(&txt, None).unwrap(), 2);
        let xml = tmp.path().join("list.xml");
        s.export_device_list(&xml, None).unwrap();
        assert!(
            std::fs::read_to_string(&xml)
                .unwrap()
                .contains("<device_list>")
        );
        assert_eq!(s.import_device_list(&xml, None).unwrap(), 4);

        assert!(
            s.go_to_device_list_part(ids[0]).is_err(),
            "nothing placed yet"
        );
        // FUN-016, FUN-027: Assign adds the part to the clicked component's device; a
        // device with parts asks, then extends or replaces.
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let db = s.parts.as_mut().unwrap();
        for n in ["K", "L"] {
            let (_, c) = seized_core::parts::new_part(&db.session.doc, db.root, n, "").unwrap();
            db.session.commit("p", vec![c]).unwrap();
        }
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let at = seized_geom::Point::new(100.0, 200.0);
        let coil = s
            .place_symbol(
                page,
                at,
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        s.start_tool(crate::tools::Tool::AssignPart {
            part: ("K".into(), String::new()),
        });
        s.pick_with(page, at, 2.0, false).unwrap();
        let rows = |s: &AppState| {
            seized_core::part_reference::rows(&s.session().unwrap().doc, coil)
                .iter()
                .map(|r| r.number.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(rows(&s), ["K"]);
        assert!(s.go_to_device_list_part(ids[0]).is_ok(), "now placed");
        s.start_tool(crate::tools::Tool::AssignPart {
            part: ("L".into(), String::new()),
        });
        s.pick_with(page, at, 2.0, false).unwrap();
        let Some(crate::state::Dialog::AddPart(ask)) = s.dialog.take() else {
            panic!("asks extend or replace")
        };
        s.add_part_to_device(ask.function, "L", "", false).unwrap();
        assert_eq!(rows(&s), ["K", "L"]);
        s.add_part_to_device(ask.function, "L", "", true).unwrap();
        assert_eq!(rows(&s), ["L"]);
        // FUN-024: inserting from the list copies the entry's trade to the main function.
        let def = {
            let doc = &s.session().unwrap().doc;
            let lib = seized_core::function_definitions::library();
            seized_core::project_symbols::libraries(doc)
                .into_iter()
                .flat_map(|l| seized_core::project_symbols::symbols(doc, l.id).unwrap_or_default())
                .filter_map(|sym| sym.function.clone())
                .find(|d| lib.get(d).is_some_and(|x| x.main && !x.general))
                .unwrap()
        };
        let db = s.parts.as_mut().unwrap();
        let k = seized_core::parts::find(&db.session.doc, "K", "")
            .unwrap()
            .id;
        let (_, c) = seized_core::function_template::add(&db.session.doc, k, &def).unwrap();
        db.session.commit("t", vec![c]).unwrap();
        s.set_property(&[ids[0]], dl::TRADE_KEY, 0, Some(Value::Int(3)))
            .unwrap();
        s.insert_device_from_list(ids[0]).unwrap();
        let main = match &s.tools.active {
            crate::tools::Tool::PlaceSymbol { existing, .. } => existing[0],
            _ => panic!("placing the device"),
        };
        assert_eq!(
            s.session().unwrap().doc.get(main).unwrap().get("trade"),
            Some(&Value::Int(3))
        );
        // AUTO-031 acceptance: exported as XML, deleted and imported, the list is back.
        use seized_core::action::{ActionContext, Channel};
        let before = dl::exported(&s.session().unwrap().doc);
        let out = tmp.path().join("list.data");
        let file = out.to_str().unwrap();
        for c in [
            vec![("TYPE", "EXPORT"), ("EXPORTFILE", file)],
            vec![("TYPE", "DELETE")],
        ] {
            let mut c = ActionContext::from_iter(
                c.into_iter().map(|(k, v)| (k.to_string(), v.to_string())),
            );
            s.run_action(Some(Channel::CommandLine), "devicelist", &mut c)
                .unwrap();
        }
        assert!(dl::entries(&s.session().unwrap().doc).is_empty());
        let mut c =
            ActionContext::from([("TYPE", "IMPORT"), ("IMPORTFILE", file), ("FORMAT", "XML")]);
        s.run_action(Some(Channel::CommandLine), "devicelist", &mut c)
            .unwrap();
        assert_eq!(dl::exported(&s.session().unwrap().doc), before);
    }
}

#[cfg(test)]
mod part_definition_tests {
    use crate::actions::tests::test_state;
    use seized_core::value::Value;

    #[test]
    fn a_part_definition_point_holds_parts_of_no_device() {
        // FUN-048 acceptance: a point with a structure identifier lists its parts under that
        // identifier in the parts list; it is no device of the navigator.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let db = s.parts.as_mut().unwrap();
        let (_, c) = seized_core::parts::new_part(&db.session.doc, db.root, "PLATE", "").unwrap();
        db.session.commit("p", vec![c]).unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let point = s
            .place_symbol(
                page,
                seized_geom::Point::new(100.0, 100.0),
                seized_core::symbol_starter::NAME,
                seized_core::symbol_starter::PART_DEFINITION_POINT,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        s.set_property(
            &[point],
            seized_core::identifier::Block::LocationDesignation.key(),
            0,
            Some(Value::Text("CAB1".into())),
        )
        .unwrap();
        s.set_property(
            &[point],
            seized_core::identifier::Block::Device.key(),
            0,
            Some(Value::Text("PD1".into())),
        )
        .unwrap();
        s.add_part_to_device(point, "PLATE", "", false).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            seized_core::part_reference::rows(doc, point)[0].number,
            "PLATE"
        );
        let c = s.completion();
        assert!(
            seized_core::function::devices(doc, &c)
                .iter()
                .all(|d| !d.functions.contains(&point)),
            "no device"
        );
        let items = seized_core::report::parts_list(
            doc,
            &c,
            &seized_core::report::BreakUp::NONE,
            &Default::default(),
            &Default::default(),
        );
        let item = items
            .iter()
            .find(|i| {
                i.record.objects["device"]
                    .first()
                    .is_some_and(|o| o.id == point)
            })
            .expect("in the parts list");
        assert!(item.identifiers.contains(&(
            seized_core::identifier::Block::LocationDesignation,
            "CAB1".to_string()
        )));
    }

    #[test]
    fn several_open_projects_list_their_entries_with_a_project_column() {
        // FUN-023: the project name column only when several projects are open.
        use super::*;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "A").unwrap();
        s.add_to_device_list(&[("PA".into(), String::new())])
            .unwrap();
        let fmt = s.display_format();
        let one = list_rows(&s, &[], &fmt);
        assert_eq!(one.len(), 1);
        assert_eq!(one[0].1[NUMBER_COLUMN], "PA");
        s.create_project(tmp.path(), "B").unwrap();
        s.add_to_device_list(&[("PB".into(), String::new())])
            .unwrap();
        let both = list_rows(&s, &[], &fmt);
        let cells: Vec<(&str, &str)> = both
            .iter()
            .map(|r| (r.1[0].as_str(), r.1[1 + NUMBER_COLUMN].as_str()))
            .collect();
        assert_eq!(cells, [("B", "PB"), ("A", "PA")]);
    }

    #[test]
    fn assemblies_break_down_and_the_list_filters() {
        // FUN-022: part selection breaks assemblies down by the parts setting; an
        // assembly's entry breaks down on request. FUN-023: the list's filter.
        use super::*;
        use seized_core::command::Change;
        use seized_core::filter::{Criterion, Filter, Operator, Row};
        use seized_core::format::Choice;
        use seized_core::part_structure::{POS_PART_KEY, POS_QUANTITY_KEY, POSITIONS};
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let db = s.parts.as_mut().unwrap();
        let mut ids = Vec::new();
        for n in ["ASM", "A", "B"] {
            let (p, c) = seized_core::parts::new_part(&db.session.doc, db.root, n, "").unwrap();
            db.session.commit("p", vec![c]).unwrap();
            ids.push(p);
        }
        db.session
            .commit(
                "kind",
                vec![Change::set(
                    ids[0],
                    seized_core::parts::RECORD_TYPE_KEY,
                    Value::Int(seized_core::parts::RecordType::Assembly.code()),
                )],
            )
            .unwrap();
        for (n, q) in [("A", 2), ("B", 1)] {
            let (_, c) = POSITIONS.add(
                &db.session.doc,
                ids[0],
                &[
                    (POS_PART_KEY, Value::Text(n.into())),
                    (POS_QUANTITY_KEY, Value::Int(q)),
                ],
            );
            db.session.commit("pos", vec![c]).unwrap();
        }
        let numbers = |s: &AppState| -> Vec<String> {
            dl::entries(&s.session().unwrap().doc)
                .iter()
                .map(|o| o.text(dl::NUMBER_KEY).to_string())
                .collect()
        };
        let asm = s
            .add_to_device_list(&[("ASM".into(), String::new())])
            .unwrap();
        assert_eq!(numbers(&s), ["ASM"]);
        assert_eq!(s.break_down_device_list_entry(asm[0]).unwrap(), 2);
        assert_eq!(numbers(&s), ["A", "B"]);
        s.settings.set(BREAK_UP_SETTING, Value::Bool(true)).unwrap();
        s.add_to_device_list(&[("ASM".into(), String::new())])
            .unwrap();
        assert_eq!(numbers(&s), ["A", "B", "A", "B"]);
        // The filter tests the entries with their derived values.
        s.nav_filters.get_mut(&NavList::DeviceList).unwrap().active = Some((
            "x".into(),
            Filter {
                rows: vec![Row::Criterion(Criterion::new(
                    dl::NUMBER_KEY,
                    Operator::Equal,
                    "B",
                ))],
            },
        ));
        let doc = &s.session().unwrap().doc;
        let f = s.nav_filters[&NavList::DeviceList].filter().unwrap();
        let fmt = s.display_format();
        let passing = dl::entries(doc)
            .into_iter()
            .filter(|o| f.matches(&tested(doc, o), &fmt))
            .count();
        assert_eq!(passing, 2);
        assert!(
            tested(doc, dl::entries(doc)[0])
                .get(dl::SPARE_KEY)
                .is_some()
        );
    }
}
