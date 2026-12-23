//! The data tabs of a segment's properties (T7.27, T14.22; ADR-0113, ADR-0277; spec
//! PRE-013…016): planned PLC addresses with their symbolic addresses, documents and pages,
//! the macro with the values of its placeholder objects, and function templates. All of
//! them change the dialog's draft.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::command::Change;
use seized_core::function_template as ft;
use seized_core::macros::Kind;
use seized_core::object::{Object, ObjectId};
use seized_core::page::PageRef;
use seized_core::planning as pl;
use seized_core::planning_macro::{self as pm, Offered, Planned, Values};
use seized_core::plc_list::Row as AddressRow;
use seized_core::props::PropertyRegistry;
use seized_core::segment_template as st;
use seized_core::value::{Lang, MlText, Value};
use seized_store::macro_file;

use crate::i18n::I18n;
use crate::segment_dialog_ui::{Choosing, Marked, Over, Pick, SegmentDialog};
use crate::state::AppState;

/// A click on row `id` of a table marks it, with Ctrl and Shift several.
fn mark(ui: &egui::Ui, r: &egui::Response, marked: &mut Marked, id: ObjectId, order: &[ObjectId]) {
    if r.clicked() {
        let keys = ui.input(|inp| inp.modifiers);
        crate::nav_commands::select(&mut marked.ids, &mut marked.anchor, id, keys, order);
    }
}

fn button(ui: &mut egui::Ui, i: &I18n, enabled: bool, label: &str) -> bool {
    ui.add_enabled(enabled, egui::Button::new(i.tr(label)))
        .clicked()
}

// PLC addresses (PRE-013).

/// The columns of the PLC tab after the row number: heading, and property for those typed.
const PLC_COLUMNS: [(&str, &str); 12] = [
    ("Direction", pl::DIRECTION_KEY),
    ("Data type", pl::DATA_TYPE_KEY),
    ("Counter", pl::COUNTER_KEY),
    ("Configuration project", pl::CONFIGURATION_PROJECT_KEY),
    ("PLC station ID", pl::STATION_KEY),
    ("CPU", pl::CPU_KEY),
    (
        "Symbolic address (single component)",
        pl::SYMBOLIC_COMPONENT_KEY,
    ),
    ("Symbolic address (pre-planning)", ""),
    ("PLC address", pl::ADDRESS_KEY),
    ("Symbolic address (automatic)", pl::SYMBOLIC_KEY),
    ("Function text", pl::FUNCTION_TEXT_KEY),
    ("Macro ID", pl::MACRO_ID_KEY),
];

pub fn plc(state: &AppState, ui: &mut egui::Ui, i: &I18n, d: &mut SegmentDialog) {
    let order: Vec<ObjectId> = pl::plc_rows(d.draft.doc(), d.id)
        .iter()
        .map(|r| r.id)
        .collect();
    d.plc.ids.retain(|x| order.contains(x));
    let marked = d.plc.ids.clone();
    let last = marked.last().copied();
    let mut changes = Ok(Vec::new());
    ui.horizontal(|ui| {
        if button(ui, i, true, "New") {
            let like = last.or(order.last().copied());
            changes = pl::new_plc_row(d.draft.doc(), d.id, like).map(|(id, c)| {
                d.plc.ids = vec![id];
                vec![c]
            });
        }
        if button(ui, i, !marked.is_empty(), "Delete") {
            changes = Ok(pl::delete_plc_rows(d.draft.doc(), &marked));
        }
        let one = last.filter(|_| marked.len() == 1);
        let at = one.and_then(|x| order.iter().position(|r| *r == x));
        if button(ui, i, at.is_some_and(|n| n > 0), "Up") {
            changes = Ok(one
                .map(|x| pl::shift_plc_row(d.draft.doc(), x, true))
                .unwrap_or_default());
        }
        if button(ui, i, at.is_some_and(|n| n + 1 < order.len()), "Down") {
            changes = Ok(one
                .map(|x| pl::shift_plc_row(d.draft.doc(), x, false))
                .unwrap_or_default());
        }
        let tip = "Take the rows out of the table; their addresses stay as free ones in the \
                   assignment list";
        if ui
            .add_enabled(!marked.is_empty(), egui::Button::new(i.tr("Return")))
            .on_hover_text(i.tr(tip))
            .clicked()
            && let Some(root) = state.project.as_ref().map(|p| p.root)
        {
            changes = Ok(pl::return_plc_rows(d.draft.doc(), root, &marked));
        }
        if button(ui, i, one.is_some(), "Select for use…")
            && let Some(row) = one
        {
            d.over = Some(Over::List(Choosing::Address(row), Pick::default()));
        }
    });
    match changes {
        Ok(c) => d.draft.apply(c),
        Err(e) => d.error = Some(e),
    }
    let fmt = state.display_format();
    let registry = PropertyRegistry::shared();
    let rows: Vec<Object> = pl::plc_rows(d.draft.doc(), d.id)
        .into_iter()
        .cloned()
        .collect();
    egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
        egui::Grid::new("segment_plc")
            .striped(true)
            .num_columns(PLC_COLUMNS.len() + 1)
            .show(ui, |ui| {
                ui.strong(i.tr("Row"));
                for (h, _) in PLC_COLUMNS {
                    ui.strong(i.tr(h));
                }
                ui.end_row();
                for (n, r) in rows.iter().enumerate() {
                    let on = d.plc.ids.contains(&r.id);
                    let l = ui.selectable_label(on, (n + 1).to_string());
                    mark(ui, &l, &mut d.plc, r.id, &order);
                    for (h, key) in PLC_COLUMNS {
                        let Some(def) = registry.get(pl::PLC_CLASS, key) else {
                            ui.label(pl::symbolic_address(d.draft.doc(), r));
                            continue;
                        };
                        // Counters are inputs; they tell the input kinds apart.
                        let input = r.get(pl::DIRECTION_KEY).and_then(Value::as_int)
                            == Some(pl::DIRECTION_INPUT);
                        let mut v = r.get(key).cloned();
                        let name = format!("{} {}", i.tr(h), n + 1);
                        let changed = ui
                            .add_enabled_ui(key != pl::COUNTER_KEY || input, |ui| {
                                let name = hidden_label(ui, &name);
                                // The grid would squeeze the field to its title's width.
                                if key != pl::COUNTER_KEY {
                                    ui.set_min_width(110.0);
                                }
                                let salt = ("segment_plc", r.id, key);
                                crate::value_field::show(ui, i, &fmt, salt, name, def, &mut v)
                            })
                            .inner;
                        if changed {
                            set_plc(d, r.id, key, v);
                        }
                    }
                    ui.end_row();
                }
            });
    });
}

/// A label only assistive technology and tests see, for a table's field.
fn hidden_label(ui: &mut egui::Ui, text: &str) -> egui::Id {
    let r = ui.allocate_response(egui::Vec2::ZERO, egui::Sense::hover());
    crate::widgets::name_control(r, text).id
}

/// Gives PLC row `row` property `key`. The automatic symbolic address follows the
/// pre-planning one until another is chosen (PRE-013).
pub fn set_plc(d: &mut SegmentDialog, row: ObjectId, key: &str, value: Option<Value>) {
    let of = |d: &SegmentDialog| {
        let doc = d.draft.doc();
        doc.get(row).map(|r| {
            (
                pl::symbolic_address(doc, r),
                r.text(pl::SYMBOLIC_KEY).to_string(),
            )
        })
    };
    let Some((before, automatic)) = of(d) else {
        return;
    };
    let set = |key: &str, value: Option<Value>| Change::SetProp {
        id: row,
        key: key.into(),
        slot: 0,
        value: value.filter(|v| !matches!(v, Value::Text(t) if t.is_empty())),
    };
    d.draft.apply([set(key, value)]);
    if key == pl::SYMBOLIC_COMPONENT_KEY
        && (automatic.is_empty() || automatic == before)
        && let Some((now, _)) = of(d)
    {
        d.draft
            .apply([set(pl::SYMBOLIC_KEY, Some(Value::Text(now)))]);
    }
}

/// The columns of "Select for use" (PRE-013).
pub const ADDRESS_COLUMNS: [&str; 5] = [
    "PLC address",
    "Symbolic address",
    "Data type",
    "CPU",
    "Function text",
];

/// The PLC addresses of the project a planned row can use, each by an object holding it.
pub fn addresses(state: &AppState) -> Vec<(ObjectId, AddressRow)> {
    state
        .assignment_rows()
        .into_iter()
        .filter(|r| !r.planned)
        .filter_map(|r| Some((r.points.first().copied().or(r.free)?, r)))
        .collect()
}

pub fn address_cells(r: &AddressRow) -> Vec<String> {
    vec![
        r.address.clone(),
        r.symbolic.clone(),
        r.data_type.clone(),
        r.cpu.clone(),
        r.function_text.clone(),
    ]
}

/// Fills planned row `row` from the PLC address `r` (PRE-013).
pub fn use_address(d: &mut SegmentDialog, row: ObjectId, r: &AddressRow, lang: &Lang) {
    use seized_core::plc_list::Direction;
    let direction = match r.direction {
        Direction::Input => pl::DIRECTION_INPUT,
        Direction::Output => pl::DIRECTION_OUTPUT,
        Direction::Undefined => 0,
    };
    let text = |t: &str| (!t.is_empty()).then(|| Value::Text(t.to_string()));
    let words = (!r.function_text.is_empty())
        .then(|| Value::MlText(MlText::single(lang.clone(), &r.function_text)));
    let set = |key: &str, value: Option<Value>| Change::SetProp {
        id: row,
        key: key.into(),
        slot: 0,
        value,
    };
    d.draft.apply([
        set(pl::DIRECTION_KEY, Some(Value::Int(direction))),
        set(pl::DATA_TYPE_KEY, text(&r.data_type)),
        set(pl::CPU_KEY, text(&r.cpu)),
        set(pl::ADDRESS_KEY, text(&r.address)),
        set(pl::SYMBOLIC_KEY, text(&r.symbolic)),
        set(pl::FUNCTION_TEXT_KEY, words),
    ]);
}

// Documents and pages (PRE-014).

pub const PAGE_COLUMNS: [&str; 3] = ["Full page name", "Page type", "Page description"];

pub fn page_cells(state: &AppState, p: PageRef<'_>) -> Vec<String> {
    vec![
        p.full_name(&state.page_structure),
        state.i18n.tr(p.page_type().label()).to_string(),
        p.0.get("page_description")
            .and_then(Value::as_ml)
            .and_then(|m| m.get(&state.lang, &state.lang))
            .unwrap_or_default()
            .to_string(),
    ]
}

pub fn documents(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut SegmentDialog) {
    let Some(o) = d.segment() else { return };
    let before = pl::documents(o);
    let mut docs = before.clone();
    let mut remove = None;
    let mut open = None;
    ui.strong(i.tr("Documents"));
    egui::ScrollArea::vertical()
        .id_salt("segment_documents")
        .max_height(160.0)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            egui::Grid::new("segment_documents")
                .num_columns(3)
                .striped(true)
                .show(ui, |ui| {
                    for h in ["File / hyperlink", "Designation", ""] {
                        ui.strong(i.tr(h));
                    }
                    ui.end_row();
                    for (n, x) in docs.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            let l = hidden_label(ui, &format!("{} {}", i.tr("File"), n + 1));
                            ui.add(egui::TextEdit::singleline(&mut x.file).desired_width(260.0))
                                .labelled_by(l);
                            let vars = state.project_path_vars();
                            crate::widgets::path_variable_menu(ui, i, &vars, &mut x.file);
                            if ui
                                .small_button("…")
                                .on_hover_text(i.tr("Choose a file"))
                                .clicked()
                                && let Some(f) = state.picker.open_file(
                                    &state.projects_dir,
                                    crate::picker::FileKind::Document,
                                )
                            {
                                if x.designation.is_empty() {
                                    x.designation = f
                                        .file_stem()
                                        .map(|s| s.to_string_lossy().into_owned())
                                        .unwrap_or_default();
                                }
                                x.file = f.to_string_lossy().into_owned();
                            }
                        });
                        let l = hidden_label(ui, &format!("{} {}", i.tr("Designation"), n + 1));
                        ui.text_edit_singleline(&mut x.designation).labelled_by(l);
                        ui.horizontal(|ui| {
                            if button(ui, i, !x.file.is_empty(), "Open document") {
                                open = Some(x.file.clone());
                            }
                            if button(ui, i, true, "Delete") {
                                remove = Some(n);
                            }
                        });
                        ui.end_row();
                    }
                });
        });
    if let Some(n) = remove {
        docs.remove(n);
    }
    if ui.button(i.tr("New document")).clicked() {
        docs.push(pl::Document_::default());
    }
    if docs != before {
        d.draft.apply([pl::set_documents(d.id, &docs)]);
    }
    if let Some(file) = open
        && !state.open_document(&file)
    {
        d.error = Some(format!("{}: {file}", i.tr("The document cannot be opened")));
    }
    ui.separator();
    ui.strong(i.tr("Pages"));
    pages(state, ui, i, d);
}

fn pages(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut SegmentDialog) {
    let doc = d.draft.doc();
    let order: Vec<ObjectId> = d.segment().map(|o| pl::pages(doc, o)).unwrap_or_default();
    let rows: Vec<(ObjectId, Vec<String>)> = order
        .iter()
        .filter_map(|id| Some((*id, page_cells(state, PageRef(doc.get(*id)?)))))
        .collect();
    d.pages.ids.retain(|x| order.contains(x));
    ui.horizontal(|ui| {
        if ui.button(i.tr("Assign pages…")).clicked() {
            d.over = Some(Over::List(Choosing::Pages, Pick::default()));
        }
        if button(ui, i, !d.pages.ids.is_empty(), "Remove") {
            let rest: Vec<ObjectId> = order
                .iter()
                .copied()
                .filter(|x| !d.pages.ids.contains(x))
                .collect();
            d.draft.apply([pl::set_pages(d.id, &rest)]);
        }
    });
    let mut open = None;
    egui::ScrollArea::vertical()
        .id_salt("segment_pages")
        .auto_shrink(false)
        .show(ui, |ui| {
            egui::Grid::new("segment_pages")
                .num_columns(4)
                .striped(true)
                .show(ui, |ui| {
                    ui.strong(i.tr("Row"));
                    for h in PAGE_COLUMNS {
                        ui.strong(i.tr(h));
                    }
                    ui.end_row();
                    for (n, (id, cells)) in rows.iter().enumerate() {
                        ui.label((n + 1).to_string());
                        let on = d.pages.ids.contains(id);
                        let r = ui.selectable_label(on, &cells[0]);
                        mark(ui, &r, &mut d.pages, *id, &order);
                        r.context_menu(|ui| {
                            for (label, window) in [("Open", false), ("Open in new window", true)] {
                                if ui.button(i.tr(label)).clicked() {
                                    open = Some((*id, window));
                                    ui.close();
                                }
                            }
                        });
                        for c in &cells[1..] {
                            ui.label(c);
                        }
                        ui.end_row();
                    }
                });
        });
    match open {
        Some((id, false)) => state.open_page(id),
        Some((id, true)) => {
            crate::navigator::select_pages(state, &[id]);
            let action = "page.open_in_window".to_string();
            state.pending_action = Some((action, Default::default()));
        }
        None => {}
    }
}

// The macro (PRE-015).

/// A macro as the tab shows it, read once per macro and variant.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MacroData {
    /// What was read: the macro's name and variant.
    of: (String, String),
    /// The variants, each with its description.
    variants: Vec<(char, String)>,
    offered: Vec<Offered>,
    /// The planned values were taken from the changed macro when the tab opened.
    refreshed: bool,
    error: Option<String>,
}

impl MacroData {
    pub(crate) fn read(path: Option<PathBuf>, name: &str, variant: &str) -> MacroData {
        let mut data = MacroData {
            of: (name.to_string(), variant.to_string()),
            ..Default::default()
        };
        if name.is_empty() {
            return data;
        }
        let result = path
            .ok_or("The macro file is missing".to_string())
            .and_then(|p| {
                let doc = macro_file::read(&p)?;
                data.variants = seized_core::macros::variants(&doc)
                    .into_iter()
                    .map(|v| (v.letter, v.description))
                    .collect();
                // The variant's placeholder objects alone; without one, those of all.
                let letters = data
                    .variants
                    .iter()
                    .map(|(l, _)| *l)
                    .filter(|l| variant.is_empty() || variant.starts_with(*l));
                let objects: Vec<Object> = letters
                    .filter_map(|l| seized_core::macros::load_variant(&doc, l))
                    .flat_map(|l| l.objects)
                    .collect();
                data.offered = pm::offered(&objects);
                Ok(())
            });
        data.error = result.err();
        data
    }

    /// The placeholder objects read, or why there are none.
    pub(crate) fn into_offered(self) -> Result<Vec<Offered>, String> {
        self.error.map_or(Ok(self.offered), Err)
    }

    /// The planned values `text` with those of changed value sets taken again; none when
    /// nothing changed.
    pub(crate) fn refreshed_values(self, text: &str) -> Result<Option<String>, String> {
        if let Some(e) = self.error {
            return Err(e);
        }
        let mut planned = serde_json::from_str(text).unwrap_or_default();
        Ok((pm::refresh(&mut planned, &self.offered) > 0).then(|| pm::planned_text(&planned)))
    }
}

impl AppState {
    /// The file of the macro `name` as segments and templates name it: a path, or a path or
    /// name in the macro folder.
    pub fn macro_path(&self, name: &str) -> Option<PathBuf> {
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        [
            PathBuf::from(name),
            self.macros_dir.join(name),
            macro_file::path_of(&self.macros_dir, name, Kind::Window),
            macro_file::path_of(&self.macros_dir, name, Kind::Page),
        ]
        .into_iter()
        .find(|p| p.is_file())
    }

    /// How a segment names the macro file `path`: inside the macro folder by its place
    /// there, so projects work on other computers.
    pub fn macro_name(&self, path: &Path) -> String {
        path.strip_prefix(&self.macros_dir)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/")
    }

    /// The macro of the first part of segment `o` that has one, with its variant
    /// (PRE-015: used where the segment names none).
    pub fn segment_part_macro(
        &self,
        doc: &seized_core::object::Document,
        o: &Object,
    ) -> Option<(String, String)> {
        pl::parts(doc, o)
            .iter()
            .filter_map(|(n, v)| seized_core::parts::find(doc, n, v))
            .find_map(|p| self.macro_of_part(p))
            .map(|(file, letter)| {
                let letter = letter.map(String::from).unwrap_or_default();
                (self.macro_name(&file), letter)
            })
    }
}

pub fn macro_tab(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut SegmentDialog) {
    let doc = d.draft.doc();
    let Some(o) = d.segment() else { return };
    let own = o.text(pl::MACRO_KEY).to_string();
    let variant = o.text(pl::VARIANT_KEY).to_string();
    // A macro from the segment template stays; its variant may change.
    let from_template = st::segment_template(doc, o)
        .is_some_and(|t| st::values(t).contains_key(pl::MACRO_KEY))
        && !own.is_empty();
    let from_part = own
        .is_empty()
        .then(|| state.segment_part_macro(doc, o))
        .flatten();
    let (name, variant) = match &from_part {
        Some((n, v)) if variant.is_empty() => (n.clone(), v.clone()),
        Some((n, _)) => (n.clone(), variant),
        None => (own.clone(), variant),
    };
    if d.macro_data
        .as_ref()
        .is_none_or(|m| m.of != (name.clone(), variant.clone()))
    {
        let first = d.macro_data.is_none();
        let mut data = MacroData::read(state.macro_path(&name), &name, &variant);
        // Values taken from a value set changed since follow it by themselves until the
        // macro is placed; afterwards the user decides.
        if first && data.error.is_none() && pl::linked_functions(d.draft.doc(), d.id).is_empty() {
            data.refreshed = refresh(d, &data.offered);
        }
        d.macro_data = Some(data);
    }
    let Some(data) = d.macro_data.clone() else {
        return;
    };
    egui::Grid::new("segment_macro")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Macro"));
            ui.horizontal(|ui| {
                ui.label(&name).labelled_by(l.id);
                if from_part.is_some() {
                    ui.weak(i.tr("(from the part)"));
                }
                let r = ui.add_enabled(!from_template, egui::Button::new("…").small());
                if from_template {
                    r.on_disabled_hover_text(i.tr("The segment template sets the macro"));
                } else if r.on_hover_text(i.tr("Choose a macro")).clicked() {
                    d.over = Some(Over::Macro(
                        pl::MACRO_KEY,
                        Box::new(state.macro_choice(&[Kind::Window, Kind::Page])),
                    ));
                }
                if !own.is_empty()
                    && !from_template
                    && ui.small_button("×").on_hover_text(i.tr("Remove")).clicked()
                {
                    d.set(pl::MACRO_KEY, None);
                    d.set(pl::VARIANT_KEY, None);
                }
            });
            ui.end_row();
            if data.variants.len() > 1 || !variant.is_empty() {
                let l = ui.label(i.tr("Variant"));
                let shown = |(c, text): &(char, String)| format!("{c} {text}").trim().to_string();
                let current = data
                    .variants
                    .iter()
                    .find(|(c, _)| variant.starts_with(*c))
                    .map_or(variant.clone(), shown);
                egui::ComboBox::from_id_salt("segment_macro_variant")
                    .selected_text(current)
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(variant.is_empty(), "").clicked() {
                            d.set(pl::VARIANT_KEY, None);
                        }
                        for v in &data.variants {
                            let on = variant.starts_with(v.0);
                            if ui.selectable_label(on, shown(v)).clicked() {
                                d.set_text(pl::VARIANT_KEY, &v.0.to_string());
                            }
                        }
                    })
                    .response
                    .labelled_by(l.id);
                ui.end_row();
            }
        });
    if let Some(e) = &data.error {
        ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
        return;
    }
    // The information row.
    let planned = d.segment().map(pm::planned).unwrap_or_default();
    if data.refreshed {
        ui.weak(i.tr("The macro has changed: the values of its value sets were taken again."));
    } else if !pm::outdated(&planned, &data.offered).is_empty() {
        ui.horizontal(|ui| {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                i.tr("The macro's value sets have changed since the values were chosen."),
            );
            if ui.button(i.tr("Update values")).clicked() {
                refresh(d, &data.offered);
            }
        });
    }
    ui.separator();
    if data.offered.is_empty() {
        ui.weak(i.tr("The macro holds no placeholder objects."));
        return;
    }
    egui::ScrollArea::vertical()
        .id_salt("segment_values")
        .auto_shrink(false)
        .show(ui, |ui| {
            for p in &data.offered {
                placeholder(state, ui, i, d, p);
            }
        });
}

/// Takes the outdated planned values from the macro again; whether there were any.
fn refresh(d: &mut SegmentDialog, offered: &[Offered]) -> bool {
    let mut planned = d.segment().map(pm::planned).unwrap_or_default();
    let changed = pm::refresh(&mut planned, offered) > 0;
    if changed {
        plan(d, &planned);
    }
    changed
}

fn plan(d: &mut SegmentDialog, planned: &BTreeMap<String, Values>) {
    d.set_text(pm::VALUES_KEY, &pm::planned_text(planned));
}

/// The value of variable `variable` of placeholder object `p` planned at the segment; an
/// empty one plans nothing.
pub fn plan_value(d: &mut SegmentDialog, p: &str, variable: &str, value: Planned) {
    let mut planned = d.segment().map(pm::planned).unwrap_or_default();
    let of = planned.entry(p.to_string()).or_default();
    of.set.clear();
    if value == Planned::Text(String::new()) {
        of.values.remove(variable);
    } else {
        of.values.insert(variable.to_string(), value);
    }
    plan(d, &planned);
}

/// One placeholder object: the value set filling all its variables, and their values.
fn placeholder(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut SegmentDialog,
    p: &Offered,
) {
    let mut planned = d.segment().map(pm::planned).unwrap_or_default();
    let now = planned.get(&p.name).cloned().unwrap_or_default();
    ui.horizontal(|ui| {
        let l = ui.strong(&p.name);
        egui::ComboBox::from_id_salt(("segment_set", &p.name))
            .selected_text(if now.set.is_empty() && !now.values.is_empty() {
                i.tr("user-defined").to_string()
            } else {
                now.set.clone()
            })
            .show_ui(ui, |ui| {
                if ui.selectable_label(now.values.is_empty(), "").clicked() {
                    planned.remove(&p.name);
                    plan(d, &planned);
                }
                for s in &p.sets {
                    if ui.selectable_label(now.set == s.name, &s.name).clicked() {
                        planned.insert(p.name.clone(), Values::of_set(p, s));
                        plan(d, &planned);
                    }
                }
            })
            .response
            .labelled_by(l.id);
    });
    egui::Grid::new(("segment_values", &p.name))
        .num_columns(3)
        .striped(true)
        .show(ui, |ui| {
            for v in &p.variables {
                let l = ui.label(v);
                match now.values.get(v) {
                    Some(Planned::Property { format }) => {
                        let shown = seized_core::block_format::BlockFormat::from_text(format)
                            .map(|f| {
                                crate::format_editor::summary(&f, seized_core::segments::CLASS, i)
                            })
                            .unwrap_or_default();
                        ui.label(shown).labelled_by(l.id);
                    }
                    value => {
                        let mut text = match value {
                            Some(Planned::Text(t)) => t.clone(),
                            _ => String::new(),
                        };
                        let r = ui.text_edit_singleline(&mut text).labelled_by(l.id);
                        if r.changed() {
                            plan_value(d, &p.name, v, Planned::Text(text));
                        }
                    }
                }
                ui.menu_button("…", |ui| {
                    if ui.button(i.tr("Property reference…")).clicked() {
                        let format = match now.values.get(v) {
                            Some(Planned::Property { format }) => format.clone(),
                            _ => String::new(),
                        };
                        let target = crate::format_editor::Target::PlannedValue {
                            segment: d.id,
                            placeholder: p.name.clone(),
                            variable: v.clone(),
                            format,
                        };
                        d.error = state.open_format_editor(target).err();
                        ui.close();
                    }
                    if ui.button(i.tr("Fixed value")).clicked() {
                        plan_value(d, &p.name, v, Planned::Text(String::new()));
                        ui.close();
                    }
                });
                ui.end_row();
            }
        });
    ui.add_space(6.0);
}

// Function templates (PRE-016).

pub fn templates(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut SegmentDialog) {
    let doc = d.draft.doc();
    let Some(o) = d.segment() else { return };
    let rows: Vec<(ObjectId, String, bool)> = pl::templates(doc, o)
        .into_iter()
        .map(|(t, part)| (t.id, ft::label(t, &state.lang), part))
        .collect();
    let own: Vec<ObjectId> = rows.iter().filter(|r| !r.2).map(|r| r.0).collect();
    d.templates.ids.retain(|x| own.contains(x));
    let marked = d.templates.ids.clone();
    let one = marked.first().copied().filter(|_| marked.len() == 1);
    let mut changes = Vec::new();
    ui.horizontal(|ui| {
        if ui
            .button(i.tr("Find…"))
            .on_hover_text(i.tr("Copy the function templates of a part without assigning the part"))
            .clicked()
        {
            match state.part_chooser() {
                Ok(ed) => d.over = Some(Over::Templates(ed)),
                Err(e) => d.error = Some(e),
            }
        }
        if ui
            .button(i.tr("New"))
            .on_hover_text(
                i.tr("A copy of the selected template; without one, choose a definition"),
            )
            .clicked()
        {
            match one {
                Some(t) => {
                    let (id, c) = copy_template(d, t);
                    changes = c;
                    d.templates.ids = vec![id];
                }
                None => d.over = Some(Over::Definition(None, choosing())),
            }
        }
        if button(ui, i, !marked.is_empty(), "Delete") {
            changes = marked.iter().map(|t| Change::Remove(*t)).collect();
        }
        let at = one.and_then(|x| own.iter().position(|r| *r == x));
        for (up, label, on) in [
            (true, "Up", at.is_some_and(|n| n > 0)),
            (false, "Down", at.is_some_and(|n| n + 1 < own.len())),
        ] {
            if button(ui, i, on, label)
                && let Some(t) = one
            {
                changes = ft::shift(d.draft.doc(), t, up);
            }
        }
        if button(ui, i, one.is_some(), "Function definition…") {
            d.over = Some(Over::Definition(one, choosing()));
        }
    });
    d.draft.apply(changes);
    let mains = main_functions(d);
    if mains > 1 {
        ui.colored_label(
            ui.visuals().warn_fg_color,
            i.tr("A planning object holds one main function only."),
        );
    }
    ui.columns(2, |cols| {
        egui::ScrollArea::vertical()
            .id_salt("segment_templates")
            .auto_shrink(false)
            .show(&mut cols[0], |ui| {
                for (n, (id, label, part)) in rows.iter().enumerate() {
                    let text = format!("{}. {label}", n + 1);
                    if *part {
                        ui.weak(format!("{text} {}", i.tr("(from the part)")));
                        continue;
                    }
                    let r = ui.selectable_label(d.templates.ids.contains(id), text);
                    mark(ui, &r, &mut d.templates, *id, &own);
                }
                if rows.is_empty() {
                    ui.weak(i.tr("No function templates"));
                }
            });
        if let Some(t) = d.templates.ids.last().copied() {
            egui::ScrollArea::vertical()
                .id_salt("segment_template")
                .auto_shrink(false)
                .show(&mut cols[1], |ui| template_fields(state, ui, i, d, t));
        }
    });
}

/// The properties of the segment's own template `t`.
fn template_fields(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut SegmentDialog,
    t: ObjectId,
) {
    let fmt = state.display_format();
    let defs = PropertyRegistry::shared()
        .listed(ft::CLASS)
        .filter(|p| !p.read_only && ![ft::DEFINITION_KEY, ft::POSITION_KEY].contains(&&*p.key));
    egui::Grid::new("segment_template")
        .num_columns(2)
        .striped(true)
        .show(ui, |ui| {
            for p in defs {
                let Some(o) = d.draft.doc().get(t) else {
                    return;
                };
                let slots: Vec<u16> = match p.slots {
                    seized_core::props::Slots::Single => vec![0],
                    // The filled ones and the next.
                    _ => {
                        let filled = o.props.iter().filter(|(k, _, _)| *k == p.key);
                        let last = filled.map(|(_, s, _)| s).max().unwrap_or(0);
                        (1..=last + 1).collect()
                    }
                };
                for slot in slots {
                    let mut v = d
                        .draft
                        .doc()
                        .get(t)
                        .and_then(|o| o.props.get(&p.key, slot))
                        .cloned();
                    let l = if slot == 0 {
                        ui.label(i.tr(&p.name))
                    } else {
                        ui.label(format!("{} [{slot}]", i.tr(&p.name)))
                    };
                    let salt = ("segment_template", t, &p.key, slot);
                    if crate::value_field::show(ui, i, &fmt, salt, l.id, p, &mut v) {
                        d.draft.apply([Change::SetProp {
                            id: t,
                            key: p.key.clone(),
                            slot,
                            value: v,
                        }]);
                    }
                    ui.end_row();
                }
            }
        });
}

/// How many templates of the segment stand for a main function (PRE-016: one).
fn main_functions(d: &SegmentDialog) -> usize {
    let lib = seized_core::function_definitions::library();
    let doc = d.draft.doc();
    d.segment().map_or(0, |o| {
        pl::templates(doc, o)
            .iter()
            .filter(|(t, _)| lib.get(t.text(ft::DEFINITION_KEY)).is_some_and(|x| x.main))
            .count()
    })
}

fn choosing() -> Box<crate::function_definitions_ui::DefinitionsDialog> {
    Box::new(crate::function_definitions_ui::DefinitionsDialog {
        choosing: true,
        offer: crate::function_definitions_ui::Offer {
            exact_only: true,
            ..Default::default()
        },
        ..Default::default()
    })
}

/// A copy of the segment's template `t` after the last one.
fn copy_template(d: &SegmentDialog, t: ObjectId) -> (ObjectId, Vec<Change>) {
    let doc = d.draft.doc();
    let mut o = Object::new(ft::CLASS);
    o.parent = Some(d.id);
    for (k, slot, v) in doc.get(t).iter().flat_map(|t| t.props.iter()) {
        o.props.insert_raw(k, slot, v.clone());
    }
    let last = ft::templates(doc, d.id)
        .iter()
        .filter_map(|t| t.get(ft::POSITION_KEY).and_then(Value::as_int))
        .max()
        .unwrap_or(0);
    o.props
        .insert_raw(ft::POSITION_KEY, 0, Value::Int(last + 1));
    (o.id, vec![Change::Insert(o)])
}

/// The function definition `key` for template `of`, or a new template of it.
pub fn set_definition(
    d: &mut SegmentDialog,
    of: Option<ObjectId>,
    key: &str,
) -> Result<(), String> {
    match of {
        Some(t) => {
            let c = Change::set(t, ft::DEFINITION_KEY, Value::Text(key.into()));
            d.draft.apply([c]);
        }
        None => {
            let (id, c) = ft::add(d.draft.doc(), d.id, key)?;
            d.draft.apply([c]);
            d.templates.ids = vec![id];
        }
    }
    Ok(())
}

/// Find (PRE-016): the templates of part `number` copied, the part not assigned.
pub fn find_templates(
    state: &AppState,
    d: &mut SegmentDialog,
    number: &str,
    variant: &str,
) -> Result<(), String> {
    let central = state.parts.as_ref().map(|p| &p.session.doc);
    let source = [Some(d.draft.doc()), central]
        .into_iter()
        .flatten()
        .find_map(|doc| Some((doc, seized_core::parts::find(doc, number, variant)?)));
    let (doc, part) = source.ok_or("The part is in neither the project nor the parts database.")?;
    let next = ft::templates(d.draft.doc(), d.id).len() as i64;
    let changes = pl::copy_templates(doc, d.id, part, next);
    d.draft.apply(changes);
    Ok(())
}
