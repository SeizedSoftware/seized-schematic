//! The hose line configurator in the app (T7.14, ADR-0109; spec FLU-041, FLU-045…047): the
//! Configure hose lines table, the Edit hose line dialog for one or many rows, and the
//! manufacturer and fitting selection dialogs. Closing with OK writes the rows back.

use std::collections::BTreeSet;

use eframe::egui;
use seized_core::action::{ActionError, ActionRegistry};
use seized_core::hose::{self, Field, PressureUnit, Row, Scheme};

use crate::picker::FileKind;
use crate::state::AppState;

/// What a selection dialog picks for the edit dialog (FLU-047).
#[derive(Debug, Clone, PartialEq)]
pub enum Pick {
    Manufacturer,
    /// The left fitting (`left`) or the right one, from `series`, showing `page`.
    Fitting {
        left: bool,
        series: String,
        page: usize,
    },
}

/// The Edit hose line dialog (FLU-046) over rows `rows` of the table.
#[derive(Debug, Clone, PartialEq)]
pub struct Edit {
    pub rows: Vec<usize>,
    /// The values shown at opening: the first row's.
    pub before: Row,
    pub draft: Row,
    /// Fields in which the rows differ, shown as "<<...>>" until set.
    pub mixed: Vec<Field>,
    pub length_text: String,
    pub pick: Option<Pick>,
}

/// The Configure hose lines dialog (FLU-045): a copy of the rows, written back on OK.
#[derive(Debug, Clone, PartialEq)]
pub struct HoseConfig {
    pub scheme_name: String,
    pub scheme: Scheme,
    pub rows: Vec<Row>,
    pub selected: BTreeSet<usize>,
    /// The line copied, when exactly one was (FLU-045: paste technical data).
    pub copied: Option<Row>,
    pub edit: Option<Edit>,
    pub error: Option<String>,
}

impl HoseConfig {
    /// The rows selected, in table order.
    fn chosen(&self) -> Vec<usize> {
        self.selected.iter().copied().collect()
    }

    /// FLU-045 New: a row with the scheme's next temporary DT, selected.
    pub fn new_row(&mut self) {
        let dt = hose::new_dt(&self.rows, &self.scheme);
        self.rows.push(Row {
            full_dt: dt,
            ..Default::default()
        });
        self.selected = BTreeSet::from([self.rows.len() - 1]);
    }

    /// FLU-045 Copy: the selected lines as text for the clipboard; one line is also kept
    /// for pasting its technical data.
    pub fn copy(&mut self) -> String {
        let rows = self.chosen();
        self.copied = (rows.len() == 1).then(|| self.rows[rows[0]].clone());
        rows.iter()
            .map(|k| row_cells(&self.rows[*k], &self.scheme).join("\t"))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// FLU-045 Paste technical data: the copied line's data on the selected rows, their
    /// full DTs kept.
    pub fn paste_technical(&mut self) -> Result<(), String> {
        let from = self
            .copied
            .clone()
            .ok_or("Copy exactly one hose line first")?;
        for k in self.chosen() {
            self.rows[k].paste_technical(&from);
        }
        Ok(())
    }

    /// FLU-045 Delete: the selected rows, without asking.
    pub fn delete(&mut self) {
        let chosen = self.selected.clone();
        let mut k = 0;
        self.rows.retain(|_| {
            let keep = !chosen.contains(&k);
            k += 1;
            keep
        });
        self.selected.clear();
    }

    /// FLU-046: the edit dialog over the selected rows.
    pub fn open_edit(&mut self) -> Result<(), String> {
        let rows = self.chosen();
        let first = rows.first().ok_or("Select a hose line")?;
        let all: Vec<&Row> = rows.iter().map(|k| &self.rows[*k]).collect();
        let before = self.rows[*first].clone();
        self.edit = Some(Edit {
            mixed: hose::differing(&all),
            length_text: before.length.map(|l| l.to_string()).unwrap_or_default(),
            draft: before.clone(),
            before,
            rows,
            pick: None,
        });
        Ok(())
    }

    /// OK of the edit dialog: what was changed set on each of its rows.
    pub fn apply_edit(&mut self) -> Result<(), String> {
        let mut e = self.edit.take().ok_or("No hose line is edited")?;
        if e.length_text.trim().is_empty() {
            e.draft.length = None;
        } else {
            e.draft.length = Some(
                hose::parse_length(&e.length_text, &self.scheme)
                    .ok_or_else(|| format!("{} is not a length", e.length_text))?,
            );
        }
        for k in &e.rows {
            if let Some(r) = self.rows.get_mut(*k) {
                hose::apply_edits(&e.before, &e.draft, r);
            }
        }
        Ok(())
    }
}

/// The table's cells of `row` (FLU-045).
pub fn row_cells(row: &Row, scheme: &Scheme) -> Vec<String> {
    let n = |v: Option<f64>| v.map(|v| v.to_string()).unwrap_or_default();
    vec![
        row.full_dt.clone(),
        n(row.pressure),
        n(row.diameter),
        row.hose_type.clone(),
        n(row.length),
        row.manufacturer.clone(),
        row.date
            .map(|(y, m)| format!("{m:02} / {y}"))
            .unwrap_or_default(),
        row.left.clone(),
        row.right.clone(),
        n(row.torsion),
        hose::identification(row),
        hose::type_code(row, scheme).unwrap_or_default(),
    ]
}

/// The Extras menu of the configurator (FLU-045).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Extra {
    Import,
    Export,
    Settings,
}

const COLUMNS: [&str; 12] = [
    "Full DT",
    "Working pressure",
    "Nominal diameter",
    "Hose type",
    "Hose line length",
    "Manufacturer",
    "Manufacturing date",
    "Fitting left",
    "Fitting right",
    "Torsion angle",
    "Identification",
    "Type code",
];

impl AppState {
    /// FLU-042, FLU-045: the configurator over the selected hose lines with a DT, else
    /// every hose line of the project.
    pub fn open_hose_config(&mut self) -> Result<usize, String> {
        let s = self.session().ok_or("no project is open")?;
        let doc = &s.doc;
        let mut ids: Vec<_> = self
            .element_selection
            .ids
            .iter()
            .copied()
            .filter(|id| doc.get(*id).is_some_and(hose::is_hose_line))
            .collect();
        if ids.is_empty() {
            ids = doc
                .of_class(seized_core::function::CLASS)
                .filter(|o| hose::is_hose_line(o))
                .map(|o| o.id)
                .collect();
        }
        let rows = hose::read(doc, &ids, &self.completion());
        let (scheme_name, scheme) = hose::scheme(&self.settings);
        let n = rows.len();
        self.hose = Some(HoseConfig {
            scheme_name,
            scheme,
            rows,
            selected: BTreeSet::new(),
            copied: None,
            edit: None,
            error: None,
        });
        Ok(n)
    }

    /// FLU-045 Update: the selected rows' length and pressure read again from their hose
    /// lines, after they were changed in the schematic.
    pub fn update_hose_rows(&mut self) -> Result<(), String> {
        let c = self.completion();
        let mut h = self.hose.take().ok_or("The configurator is not open")?;
        if let Some(s) = self.session() {
            for k in h.selected.clone() {
                let Some(id) = h.rows.get(k).and_then(|r| r.function) else {
                    continue;
                };
                if let Some(fresh) = hose::read(&s.doc, &[id], &c).into_iter().next() {
                    let r = &mut h.rows[k];
                    r.length = fresh.length;
                    r.pressure = fresh.pressure;
                }
            }
        }
        self.hose = Some(h);
        Ok(())
    }

    /// OK of the configurator (FLU-041, FLU-043): the rows written back in one step.
    pub fn close_hose_config(&mut self) -> Result<Vec<String>, String> {
        let h = self.hose.clone().ok_or("The configurator is not open")?;
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        let (changes, missed) = hose::write_back(doc, &h.rows, &h.scheme, &self.completion())?;
        if !changes.is_empty() {
            let label = self.i18n.tr("Configure hose lines").to_string();
            let p = self.project.as_mut().ok_or("no project is open")?;
            p.session
                .commit(&label, changes)
                .map_err(|e| e.to_string())?;
        }
        self.hose = None;
        Ok(missed)
    }
}

impl AppState {
    /// FLU-042: the configurator's rows to `file`, tab-separated Unicode text.
    pub fn export_hose_rows(&self, file: &std::path::Path) -> Result<usize, String> {
        let h = self.hose.as_ref().ok_or("The configurator is not open")?;
        let table = hose::to_table(&h.rows, &h.scheme);
        let bytes = crate::external_edit_ui::encode(
            seized_core::external_edit::FileType::UnicodeText,
            &table,
        );
        std::fs::write(file, bytes).map_err(|e| format!("{}: {e}", file.display()))?;
        Ok(h.rows.len())
    }

    /// FLU-042: rows read from `file` merged into the configurator's, by full DT.
    pub fn import_hose_rows(&mut self, file: &std::path::Path) -> Result<usize, String> {
        let bytes = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
        let table = crate::external_edit_ui::decode(file, &bytes)?;
        let h = self.hose.as_mut().ok_or("The configurator is not open")?;
        let rows = hose::from_table(&table, &h.scheme)?;
        let n = rows.len();
        hose::merge_imported(&mut h.rows, rows);
        Ok(n)
    }

    /// FLU-048: the settings dialog over the schemes, the current one selected.
    pub fn open_hose_settings(&mut self) {
        let (current, _) = hose::scheme(&self.settings);
        self.hose_settings = Some(HoseSettings {
            schemes: hose::schemes(&self.settings),
            current,
            tab: SettingsTab::General,
            new_name: String::new(),
            format: None,
            error: None,
        });
    }

    /// OK of the settings (FLU-048): every scheme valid, stored with the current one; an
    /// open configurator takes the current scheme.
    pub fn save_hose_settings(&mut self) -> Result<(), String> {
        let d = self
            .hose_settings
            .clone()
            .ok_or("The settings are not open")?;
        for (name, s) in &d.schemes {
            hose::validate(&s.value).map_err(|e| format!("{name}: {e}"))?;
        }
        self.set_setting(
            hose::SCHEMES_SETTING,
            seized_core::value::Value::Text(seized_core::numbering::write_schemes(&d.schemes)),
        )?;
        self.set_setting(
            hose::CURRENT_SETTING,
            seized_core::value::Value::Text(d.current.clone()),
        )?;
        if let Some(h) = self.hose.as_mut()
            && let Some(s) = d.schemes.get(&d.current)
        {
            h.scheme_name.clone_from(&d.current);
            h.scheme = s.value.clone();
        }
        self.hose_settings = None;
        Ok(())
    }
}

/// The tabs of the configurator settings (FLU-048).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    General,
    Diameters,
    Manufacturers,
    Fittings,
    Groups,
    Assignments,
    Free,
}

/// The Type code format dialog (FLU-049): the element selected in the format.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FormatEdit {
    pub selected: Option<usize>,
    /// The separator text or free property name of an element being added.
    pub text: String,
}

/// The configurator settings dialog (FLU-048).
#[derive(Debug, Clone, PartialEq)]
pub struct HoseSettings {
    pub schemes: seized_core::numbering::Schemes<Scheme>,
    pub current: String,
    pub tab: SettingsTab,
    pub new_name: String,
    pub format: Option<FormatEdit>,
    pub error: Option<String>,
}

impl HoseSettings {
    fn scheme(&mut self) -> &mut Scheme {
        let name = self.current.clone();
        &mut self
            .schemes
            .entry(name)
            .or_insert_with(|| seized_core::numbering::Scheme {
                description: String::new(),
                value: Scheme::din_20066(),
            })
            .value
    }

    /// FLU-049: adds element `kind` to the format, a separator or free property with
    /// `text`.
    pub fn add_element(&mut self, kind: hose::ElementKind, text: &str) -> Result<(), String> {
        use hose::ElementKind as E;
        if matches!(kind, E::Separator | E::Free) && text.is_empty() {
            return Err("Enter the separator, or choose the free property".into());
        }
        if kind == E::Free && !self.scheme().free.iter().any(|f| f.name == text) {
            return Err(format!("There is no free property {text}"));
        }
        self.scheme().format.push(hose::Element {
            kind,
            text: text.into(),
        });
        Ok(())
    }

    /// FLU-049: moves format element `k` by `by` places.
    pub fn move_element(&mut self, k: usize, up: bool) {
        let f = &mut self.scheme().format;
        let j = if up { k.checked_sub(1) } else { Some(k + 1) };
        if let Some(j) = j.filter(|j| *j < f.len())
            && k < f.len()
        {
            f.swap(k, j);
        }
    }

    /// FLU-048: a new scheme `name`, a copy of the current one.
    pub fn new_scheme(&mut self, name: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() || self.schemes.contains_key(name) {
            return Err(format!("Enter a new scheme name; {name} exists"));
        }
        let copy = self.scheme().clone();
        self.schemes.insert(
            name.to_string(),
            seized_core::numbering::Scheme {
                description: String::new(),
                value: copy,
            },
        );
        self.current = name.to_string();
        Ok(())
    }

    /// FLU-048: adds hose group `number`, rejected when it exists.
    pub fn add_group(&mut self, number: u32) -> Result<(), String> {
        if self.scheme().groups.iter().any(|g| g.number == number) {
            return Err(format!("Hose group number {number} exists already"));
        }
        self.scheme().groups.push(hose::HoseGroup {
            number,
            types: Vec::new(),
        });
        Ok(())
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    r.register(
        seized_core::action::ActionDef::new(
            "data.configure_hose_lines",
            "Configure hose lines",
            "Configure the selected hose lines, or all, after DIN 20066: identification and type code",
        )
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| {
            let n = s.open_hose_config().map_err(ActionError::Failed)?;
            c.set("Read", n.to_string());
            Ok(())
        },
    );
    r.enabled_when("data.configure_hose_lines", |s| s.can_edit());
}

/// The configurator windows (FLU-045…047).
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut h) = state.hose.take() else {
        return;
    };
    let i = state.i18n.clone();
    let (mut ok, mut cancel, mut update) = (false, false, false);
    let mut extra: Option<Extra> = None;
    let mut open = true;
    egui::Window::new(i.tr("Configure hose lines"))
        .open(&mut open)
        .default_width(900.0)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(format!("{}: {}", i.tr("Scheme"), h.scheme_name));
                if ui.button(i.tr("Select all")).clicked() {
                    h.selected = (0..h.rows.len()).collect();
                }
                if ui.button(i.tr("Edit…")).clicked()
                    && let Err(e) = h.open_edit()
                {
                    h.error = Some(e);
                }
                if ui.button(i.tr("New")).clicked() {
                    h.new_row();
                }
                if ui.button(i.tr("Copy")).clicked() {
                    let text = h.copy();
                    ui.ctx().copy_text(text);
                }
                if ui
                    .add_enabled(
                        h.copied.is_some(),
                        egui::Button::new(i.tr("Paste technical data")),
                    )
                    .clicked()
                    && let Err(e) = h.paste_technical()
                {
                    h.error = Some(e);
                }
                update = ui.button(i.tr("Update")).clicked();
                if ui.button(i.tr("Delete")).clicked() {
                    h.delete();
                }
                ui.menu_button(i.tr("Extras"), |ui| {
                    if ui.button(i.tr("Import…")).clicked() {
                        extra = Some(Extra::Import);
                        ui.close();
                    }
                    if ui.button(i.tr("Export…")).clicked() {
                        extra = Some(Extra::Export);
                        ui.close();
                    }
                    if ui.button(i.tr("Settings…")).clicked() {
                        extra = Some(Extra::Settings);
                        ui.close();
                    }
                });
            });
            egui::ScrollArea::both().max_height(360.0).show(ui, |ui| {
                egui::Grid::new("hose_rows").striped(true).show(ui, |ui| {
                    for c in COLUMNS {
                        ui.strong(i.tr(c));
                    }
                    ui.end_row();
                    let mut clicked: Option<(usize, bool, bool, bool)> = None;
                    for (k, row) in h.rows.iter().enumerate() {
                        let cells = row_cells(row, &h.scheme);
                        let on = h.selected.contains(&k);
                        let r = ui.selectable_label(on, &cells[0]);
                        for c in &cells[1..] {
                            ui.label(c);
                        }
                        ui.end_row();
                        if r.clicked() || r.double_clicked() {
                            let add = ui.input(|inp| inp.modifiers.command);
                            clicked = Some((k, on, add, r.double_clicked()));
                        }
                    }
                    match clicked {
                        Some((k, _, _, true)) => {
                            h.selected = BTreeSet::from([k]);
                            if let Err(e) = h.open_edit() {
                                h.error = Some(e);
                            }
                        }
                        Some((k, on, add, false)) => {
                            if !add {
                                h.selected.clear();
                            }
                            if on && add {
                                h.selected.remove(&k);
                            } else {
                                h.selected.insert(k);
                            }
                        }
                        None => {}
                    }
                });
            });
            if let Some(e) = &h.error {
                ui.colored_label(egui::Color32::RED, e);
            }
            ui.horizontal(|ui| {
                ok = ui.button(i.tr("OK")).clicked();
                cancel = ui.button(i.tr("Cancel")).clicked();
            });
        });
    edit_window(&mut h, &i, ctx);
    if !open || cancel {
        return;
    }
    state.hose = Some(h);
    if update && let Err(e) = state.update_hose_rows() {
        state.status = e;
    }
    let done = match extra {
        Some(Extra::Export) => state
            .picker
            .save_file(&state.projects_dir, "hose_lines.txt", FileKind::HoseLines)
            .map(|f| {
                state
                    .export_hose_rows(&f)
                    .map(|n| format!("{} {n}", i.tr("Hose lines exported:")))
            }),
        Some(Extra::Import) => state
            .picker
            .open_file(&state.projects_dir, FileKind::HoseLines)
            .map(|f| {
                state
                    .import_hose_rows(&f)
                    .map(|n| format!("{} {n}", i.tr("Hose lines imported:")))
            }),
        Some(Extra::Settings) => {
            state.open_hose_settings();
            None
        }
        None => None,
    };
    match done {
        Some(Ok(msg)) => state.status = msg,
        Some(Err(e)) => {
            if let Some(h) = state.hose.as_mut() {
                h.error = Some(e);
            }
        }
        None => {}
    }
    if ok {
        match state.close_hose_config() {
            Ok(missed) if !missed.is_empty() => {
                state.status = format!(
                    "{}: {}",
                    i.tr("No hose line has the full DT"),
                    missed.join(", ")
                );
            }
            Ok(_) => {}
            Err(e) => {
                if let Some(h) = state.hose.as_mut() {
                    h.error = Some(e);
                }
            }
        }
    }
}

const MIXED: &str = "<<...>>";

fn number_combo(
    ui: &mut egui::Ui,
    id: &str,
    value: &mut Option<f64>,
    choices: &[f64],
    mixed: bool,
    unit: &str,
) {
    let shown = match value {
        Some(v) if !mixed => format!("{v} {unit}"),
        _ if mixed => MIXED.to_string(),
        _ => String::new(),
    };
    egui::ComboBox::from_id_salt(id)
        .selected_text(shown)
        .show_ui(ui, |ui| {
            for c in choices {
                ui.selectable_value(value, Some(*c), format!("{c} {unit}"));
            }
        });
}

/// The Edit hose line window (FLU-046) and its selection dialogs (FLU-047).
fn edit_window(h: &mut HoseConfig, i: &crate::i18n::I18n, ctx: &egui::Context) {
    let Some(mut e) = h.edit.take() else {
        return;
    };
    let scheme = h.scheme.clone();
    let (mut ok, mut cancel) = (false, false);
    let is_mixed = |e: &Edit, f: Field| e.mixed.contains(&f) && hose_field_untouched(e, f);
    egui::Window::new(i.tr("Edit hose line"))
        .collapsible(false)
        .show(ctx, |ui| {
            egui::Grid::new("hose_edit").num_columns(2).show(ui, |ui| {
                ui.strong(i.tr("Hose group"));
                ui.end_row();
                ui.label(i.tr("Working pressure"));
                let m = is_mixed(&e, Field::Pressure);
                number_combo(
                    ui,
                    "hose_p",
                    &mut e.draft.pressure,
                    &scheme.pressures(),
                    m,
                    "bar",
                );
                ui.end_row();
                ui.label(i.tr("Nominal diameter"));
                let m = is_mixed(&e, Field::Diameter);
                number_combo(
                    ui,
                    "hose_dn",
                    &mut e.draft.diameter,
                    &scheme.diameters,
                    m,
                    "mm",
                );
                ui.end_row();
                ui.label(i.tr("Hose type"));
                let types: Vec<String> = match (e.draft.pressure, e.draft.diameter) {
                    (Some(p), Some(dn)) => scheme
                        .hose_types(p, dn)
                        .into_iter()
                        .map(|t| t.hose_type.clone())
                        .collect(),
                    _ => Vec::new(),
                };
                if e.draft.hose_type.is_empty()
                    && let Some(first) = types.first()
                {
                    e.draft.hose_type = first.clone();
                }
                let shown = if is_mixed(&e, Field::HoseType) {
                    MIXED.to_string()
                } else {
                    e.draft.hose_type.clone()
                };
                egui::ComboBox::from_id_salt("hose_type")
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        for t in &types {
                            ui.selectable_value(&mut e.draft.hose_type, t.clone(), t);
                        }
                    });
                ui.end_row();
                ui.label(i.tr("Hose line length"));
                let hint = if is_mixed(&e, Field::Length) {
                    MIXED
                } else {
                    ""
                };
                ui.add(egui::TextEdit::singleline(&mut e.length_text).hint_text(hint));
                ui.end_row();
                ui.strong(i.tr("Further specifications"));
                ui.end_row();
                ui.label(i.tr("Manufacturer"));
                let shown = if is_mixed(&e, Field::Manufacturer) {
                    MIXED.to_string()
                } else {
                    e.draft.manufacturer.clone()
                };
                if ui.button(format!("{shown} …")).clicked() {
                    e.pick = Some(Pick::Manufacturer);
                }
                ui.end_row();
                ui.label(i.tr("Manufacturing date"));
                ui.horizontal(|ui| {
                    let (mut y, mut m) = e.draft.date.unwrap_or((2026, 1));
                    let before = (y, m);
                    ui.add(egui::DragValue::new(&mut m).range(1..=12));
                    ui.label("/");
                    ui.add(egui::DragValue::new(&mut y).range(1950..=2100));
                    if (y, m) != before
                        || e.draft.date.is_none() && ui.button(i.tr("Set")).clicked()
                    {
                        e.draft.date = Some((y, m));
                    }
                });
                ui.end_row();
                ui.label(i.tr("Pressure indication"));
                ui.horizontal(|ui| {
                    ui.radio_value(&mut e.draft.pressure_unit, PressureUnit::Bar, "bar");
                    ui.radio_value(&mut e.draft.pressure_unit, PressureUnit::MPa, "MPa");
                });
                ui.end_row();
                ui.label(i.tr("Identification"));
                ui.label(hose::identification(&e.draft));
                ui.end_row();
                for (left, field, label) in [
                    (true, Field::Left, "Fitting left"),
                    (false, Field::Right, "Fitting right"),
                ] {
                    ui.label(i.tr(label));
                    let value = if left { &e.draft.left } else { &e.draft.right };
                    let shown = if is_mixed(&e, field) {
                        MIXED.to_string()
                    } else {
                        value.clone()
                    };
                    if ui.button(format!("{shown} …")).clicked() {
                        e.pick = Some(Pick::Fitting {
                            left,
                            series: scheme
                                .series()
                                .first()
                                .map(|s| s.to_string())
                                .unwrap_or_default(),
                            page: 0,
                        });
                    }
                    ui.end_row();
                }
                ui.label(i.tr("Torsion angle"));
                let mut t = e.draft.torsion.map(|v| v.to_string()).unwrap_or_default();
                if ui.text_edit_singleline(&mut t).changed() {
                    e.draft.torsion = t.trim().parse().ok();
                }
                ui.end_row();
                ui.label(i.tr("Type code"));
                let mut preview = e.draft.clone();
                preview.length = hose::parse_length(&e.length_text, &scheme);
                ui.label(hose::type_code(&preview, &scheme).unwrap_or_default());
                ui.end_row();
            });
            ui.horizontal(|ui| {
                ok = ui.button(i.tr("OK")).clicked();
                cancel = ui.button(i.tr("Cancel")).clicked();
            });
        });
    pick_window(&mut e, &scheme, i, ctx);
    if cancel {
        return;
    }
    h.edit = Some(e);
    if ok && let Err(err) = h.apply_edit() {
        h.error = Some(err);
    }
}

/// Whether field `f` still shows the opening value (a mixed field shows "<<...>>").
fn hose_field_untouched(e: &Edit, f: Field) -> bool {
    !hose::differing(&[&e.before, &e.draft]).contains(&f)
}

/// The manufacturer and fitting selection windows (FLU-047).
fn pick_window(e: &mut Edit, scheme: &Scheme, i: &crate::i18n::I18n, ctx: &egui::Context) {
    let Some(pick) = e.pick.clone() else {
        return;
    };
    let mut close = false;
    match pick {
        Pick::Manufacturer => {
            egui::Window::new(i.tr("Select manufacturer"))
                .collapsible(false)
                .show(ctx, |ui| {
                    egui::Grid::new("hose_mfr").striped(true).show(ui, |ui| {
                        ui.strong(i.tr("Short name"));
                        ui.strong(i.tr("Name"));
                        ui.end_row();
                        for m in &scheme.manufacturers {
                            if ui.selectable_label(false, &m.short).double_clicked() {
                                e.draft.manufacturer.clone_from(&m.short);
                                close = true;
                            }
                            ui.label(&m.long);
                            ui.end_row();
                        }
                    });
                    close |= ui.button(i.tr("Cancel")).clicked();
                });
        }
        Pick::Fitting {
            left,
            mut series,
            mut page,
        } => {
            let (shown, pages) = scheme.fittings_page(&series, page);
            let mut chosen: Option<String> = None;
            egui::Window::new(i.tr("Select fitting"))
                .collapsible(false)
                .show(ctx, |ui| {
                    egui::ComboBox::from_label(i.tr("Series"))
                        .selected_text(series.clone())
                        .show_ui(ui, |ui| {
                            for s in scheme.series() {
                                if ui.selectable_value(&mut series, s.to_string(), s).changed() {
                                    page = 0;
                                }
                            }
                        });
                    egui::Grid::new("hose_fittings").show(ui, |ui| {
                        for pair in shown.chunks(2) {
                            for f in pair {
                                let image = std::path::Path::new(&f.image);
                                let text = if !f.image.is_empty() && image.exists() {
                                    format!("{}\n({})", f.construction_type, f.image)
                                } else {
                                    f.construction_type.clone()
                                };
                                let b = ui.add_sized([120.0, 48.0], egui::Button::new(text));
                                if b.double_clicked()
                                    || b.clicked() && ui.input(|inp| inp.key_down(egui::Key::Enter))
                                {
                                    chosen = Some(f.construction_type.clone());
                                }
                            }
                            ui.end_row();
                        }
                    });
                    ui.horizontal(|ui| {
                        let prev = ui
                            .add_enabled(page > 0, egui::Button::new(i.tr("Previous page")))
                            .clicked()
                            || ui.input(|inp| inp.key_pressed(egui::Key::PageUp));
                        if prev {
                            page = page.saturating_sub(1);
                        }
                        ui.label(format!("{} {} / {}", i.tr("Page"), page + 1, pages));
                        let next = ui
                            .add_enabled(page + 1 < pages, egui::Button::new(i.tr("Next page")))
                            .clicked()
                            || ui.input(|inp| inp.key_pressed(egui::Key::PageDown));
                        if next && page + 1 < pages {
                            page += 1;
                        }
                    });
                    close |= ui.button(i.tr("Cancel")).clicked();
                });
            if let Some(t) = chosen {
                if left {
                    e.draft.left = t;
                } else {
                    e.draft.right = t;
                }
                close = true;
            }
            if !close {
                e.pick = Some(Pick::Fitting { left, series, page });
            }
        }
    }
    if close {
        e.pick = None;
    }
}

/// Text fields of a list row with a delete button; true when it is deleted.
fn text_row(ui: &mut egui::Ui, fields: &mut [&mut String], i: &crate::i18n::I18n) -> bool {
    for f in fields.iter_mut() {
        ui.add(egui::TextEdit::singleline(*f).desired_width(110.0));
    }
    ui.button(i.tr("Delete")).clicked()
}

/// The configurator settings window (FLU-048) and its type code format dialog (FLU-049).
pub fn settings_window(state: &mut AppState, ctx: &egui::Context) {
    use hose::ElementKind as E;
    let Some(mut d) = state.hose_settings.take() else {
        return;
    };
    let i = state.i18n.clone();
    let (mut ok, mut cancel) = (false, false);
    egui::Window::new(i.tr("Hose line configurator"))
        .default_width(560.0)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                egui::ComboBox::from_label(i.tr("Scheme"))
                    .selected_text(d.current.clone())
                    .show_ui(ui, |ui| {
                        for name in d.schemes.keys().cloned().collect::<Vec<_>>() {
                            ui.selectable_value(&mut d.current, name.clone(), name);
                        }
                    });
                ui.text_edit_singleline(&mut d.new_name);
                if ui.button(i.tr("New")).clicked() {
                    let name = d.new_name.clone();
                    if let Err(e) = d.new_scheme(&name) {
                        d.error = Some(e);
                    }
                }
                if ui
                    .add_enabled(
                        d.current != hose::DEFAULT_SCHEME,
                        egui::Button::new(i.tr("Delete")),
                    )
                    .clicked()
                {
                    d.schemes.remove(&d.current);
                    d.current = hose::DEFAULT_SCHEME.into();
                }
            });
            ui.horizontal(|ui| {
                for (t, label) in [
                    (SettingsTab::General, "General"),
                    (SettingsTab::Diameters, "Nominal diameter"),
                    (SettingsTab::Manufacturers, "Manufacturer"),
                    (SettingsTab::Fittings, "Fittings"),
                    (SettingsTab::Groups, "Hose groups"),
                    (SettingsTab::Assignments, "Hose assignments"),
                    (SettingsTab::Free, "Further properties"),
                ] {
                    ui.selectable_value(&mut d.tab, t, i.tr(label));
                }
            });
            ui.separator();
            let tab = d.tab;
            let mut group_to_add: Option<u32> = None;
            let mut open_format = false;
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .show(ui, |ui| {
                    let sc = d.scheme();
                    match tab {
                        SettingsTab::General => {
                            egui::Grid::new("hose_general")
                                .num_columns(2)
                                .show(ui, |ui| {
                                    ui.label(i.tr("Prefix"));
                                    ui.text_edit_singleline(&mut sc.prefix);
                                    ui.end_row();
                                    ui.label(i.tr("Part template"));
                                    ui.text_edit_singleline(&mut sc.part_template);
                                    ui.end_row();
                                    ui.label(i.tr("Measuring unit for hose line length"));
                                    egui::ComboBox::from_id_salt("hose_unit")
                                        .selected_text(sc.length_unit.clone())
                                        .show_ui(ui, |ui| {
                                            for u in seized_core::cable::LENGTH_UNITS {
                                                ui.selectable_value(
                                                    &mut sc.length_unit,
                                                    u.to_string(),
                                                    u,
                                                );
                                            }
                                        });
                                    ui.end_row();
                                    ui.label(i.tr("Format type code"));
                                    ui.horizontal(|ui| {
                                        ui.monospace(hose::preview(sc));
                                        open_format = ui.button("…").clicked();
                                    });
                                    ui.end_row();
                                });
                        }
                        SettingsTab::Diameters => {
                            let mut gone = None;
                            for (k, dn) in sc.diameters.iter_mut().enumerate() {
                                ui.horizontal(|ui| {
                                    ui.add(egui::DragValue::new(dn).range(0.0..=1000.0));
                                    if ui.button(i.tr("Delete")).clicked() {
                                        gone = Some(k);
                                    }
                                });
                            }
                            if let Some(k) = gone {
                                sc.diameters.remove(k);
                            }
                            if ui.button(i.tr("Add")).clicked() {
                                sc.diameters
                                    .push(sc.diameters.last().copied().unwrap_or(0.0) + 1.0);
                            }
                        }
                        SettingsTab::Manufacturers => {
                            let mut gone = None;
                            egui::Grid::new("hose_mfrs").show(ui, |ui| {
                                ui.strong(i.tr("Short name"));
                                ui.strong(i.tr("Name"));
                                ui.end_row();
                                for (k, m) in sc.manufacturers.iter_mut().enumerate() {
                                    if text_row(ui, &mut [&mut m.short, &mut m.long], &i) {
                                        gone = Some(k);
                                    }
                                    ui.end_row();
                                }
                            });
                            if let Some(k) = gone {
                                sc.manufacturers.remove(k);
                            }
                            if ui.button(i.tr("Add")).clicked() {
                                sc.manufacturers.push(hose::Manufacturer::default());
                            }
                        }
                        SettingsTab::Fittings => {
                            let mut gone = None;
                            egui::Grid::new("hose_fit").show(ui, |ui| {
                                for h in
                                    ["Construction type", "Series", "Part number", "Image file"]
                                {
                                    ui.strong(i.tr(h));
                                }
                                ui.end_row();
                                for (k, f) in sc.fittings.iter_mut().enumerate() {
                                    if text_row(
                                        ui,
                                        &mut [
                                            &mut f.construction_type,
                                            &mut f.series,
                                            &mut f.part,
                                            &mut f.image,
                                        ],
                                        &i,
                                    ) {
                                        gone = Some(k);
                                    }
                                    ui.end_row();
                                }
                            });
                            if let Some(k) = gone {
                                sc.fittings.remove(k);
                            }
                            if ui.button(i.tr("Add")).clicked() {
                                sc.fittings.push(hose::Fitting::default());
                            }
                        }
                        SettingsTab::Groups => {
                            let mut gone = None;
                            for (k, g) in sc.groups.iter_mut().enumerate() {
                                ui.horizontal(|ui| {
                                    ui.strong(format!("{} {}", i.tr("Hose group"), g.number));
                                    if ui.button(i.tr("Delete")).clicked() {
                                        gone = Some(k);
                                    }
                                });
                                let mut type_gone = None;
                                egui::Grid::new(("hose_group", g.number)).show(ui, |ui| {
                                    for (j, t) in g.types.iter_mut().enumerate() {
                                        if text_row(
                                            ui,
                                            &mut [&mut t.hose_type, &mut t.standard, &mut t.part],
                                            &i,
                                        ) {
                                            type_gone = Some(j);
                                        }
                                        ui.end_row();
                                    }
                                });
                                if let Some(j) = type_gone {
                                    g.types.remove(j);
                                }
                                if ui.button(i.tr("Add hose type")).clicked() {
                                    g.types.push(hose::HoseType::default());
                                }
                            }
                            if let Some(k) = gone {
                                sc.groups.remove(k);
                            }
                            if ui.button(i.tr("Add hose group")).clicked() {
                                group_to_add =
                                    Some(sc.groups.iter().map(|g| g.number).max().unwrap_or(0) + 1);
                            }
                        }
                        SettingsTab::Assignments => {
                            let mut gone = None;
                            for (k, a) in sc.assignments.iter_mut().enumerate() {
                                ui.horizontal(|ui| {
                                    ui.add(egui::DragValue::new(&mut a.pressure).suffix(" bar"));
                                    if ui.button(i.tr("Delete")).clicked() {
                                        gone = Some(k);
                                    }
                                });
                                let mut range_gone = None;
                                for (j, r) in a.groups.iter_mut().enumerate() {
                                    ui.horizontal(|ui| {
                                        ui.label(i.tr("Hose group"));
                                        ui.add(egui::DragValue::new(&mut r.group));
                                        ui.label(i.tr("Nominal diameter"));
                                        ui.add(egui::DragValue::new(&mut r.min));
                                        ui.label("-");
                                        ui.add(egui::DragValue::new(&mut r.max));
                                        if ui.button(i.tr("Delete")).clicked() {
                                            range_gone = Some(j);
                                        }
                                    });
                                }
                                if let Some(j) = range_gone {
                                    a.groups.remove(j);
                                }
                                if ui.button(i.tr("Add hose group")).clicked() {
                                    a.groups.push(hose::GroupRange::default());
                                }
                                ui.separator();
                            }
                            if let Some(k) = gone {
                                sc.assignments.remove(k);
                            }
                            if ui.button(i.tr("Add working pressure")).clicked() {
                                sc.assignments.push(hose::Assignment::default());
                            }
                        }
                        SettingsTab::Free => {
                            let mut gone = None;
                            for (k, f) in sc.free.iter_mut().enumerate() {
                                ui.horizontal(|ui| {
                                    ui.text_edit_singleline(&mut f.name);
                                    let mut values = f.values.join("; ");
                                    if ui.text_edit_singleline(&mut values).changed() {
                                        f.values = values
                                            .split(';')
                                            .map(|v| v.trim().to_string())
                                            .filter(|v| !v.is_empty())
                                            .collect();
                                    }
                                    if ui.button(i.tr("Delete")).clicked() {
                                        gone = Some(k);
                                    }
                                });
                            }
                            if let Some(k) = gone {
                                sc.free.remove(k);
                            }
                            if sc.free.len() < hose::MAX_FREE && ui.button(i.tr("Add")).clicked() {
                                sc.free.push(hose::FreeProperty::default());
                            }
                        }
                    }
                });
            if open_format {
                d.format = Some(FormatEdit::default());
            }
            if let Some(n) = group_to_add
                && let Err(e) = d.add_group(n)
            {
                d.error = Some(e);
            }
            if let Some(e) = &d.error {
                ui.colored_label(egui::Color32::RED, e);
            }
            ui.horizontal(|ui| {
                ok = ui.button(i.tr("OK")).clicked();
                cancel = ui.button(i.tr("Cancel")).clicked();
            });
        });
    // FLU-049: the format dialog.
    if let Some(mut f) = d.format.take() {
        let mut close = false;
        let mut add: Option<E> = None;
        let mut moved: Option<(usize, bool)> = None;
        let mut deleted: Option<usize> = None;
        let free: Vec<String> = d.scheme().free.iter().map(|p| p.name.clone()).collect();
        let format = d.scheme().format.clone();
        let preview = hose::preview(d.scheme());
        egui::Window::new(i.tr("Format type code"))
            .collapsible(false)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.strong(i.tr("Available format elements"));
                        for (kind, label) in [
                            (E::Diameter, "Nominal diameter"),
                            (E::HoseType, "Hose type"),
                            (E::Length, "Hose line length"),
                            (E::PartGroup1, "Part group 1"),
                            (E::PartGroup2, "Part group 2"),
                            (E::TorsionAngle, "Torsion angle"),
                            (E::Separator, "Separator"),
                            (E::Free, "Free property"),
                        ] {
                            if ui.button(format!("{} >", i.tr(label))).clicked() {
                                add = Some(kind);
                            }
                        }
                        ui.horizontal(|ui| {
                            ui.label(i.tr("Separator / free property"));
                            egui::ComboBox::from_id_salt("hose_free")
                                .selected_text(f.text.clone())
                                .show_ui(ui, |ui| {
                                    for n in &free {
                                        ui.selectable_value(&mut f.text, n.clone(), n);
                                    }
                                });
                            ui.add(egui::TextEdit::singleline(&mut f.text).desired_width(60.0));
                        });
                    });
                    ui.vertical(|ui| {
                        ui.strong(i.tr("Selected format elements"));
                        for (k, e) in format.iter().enumerate() {
                            let text = match e.kind {
                                E::Separator => format!("\"{}\"", e.text),
                                E::Free => e.text.clone(),
                                kind => format!("{kind:?}"),
                            };
                            if ui.selectable_label(f.selected == Some(k), text).clicked() {
                                f.selected = Some(k);
                            }
                        }
                        ui.horizontal(|ui| {
                            if let Some(k) = f.selected {
                                if ui.button(i.tr("Move up")).clicked() {
                                    moved = Some((k, true));
                                }
                                if ui.button(i.tr("Move down")).clicked() {
                                    moved = Some((k, false));
                                }
                                if ui.button(i.tr("Delete")).clicked() {
                                    deleted = Some(k);
                                }
                            }
                        });
                    });
                });
                ui.label(format!("{}: {preview}", i.tr("Preview")));
                close = ui.button(i.tr("OK")).clicked();
            });
        if let Some(kind) = add {
            let text = f.text.clone();
            if let Err(e) = d.add_element(kind, &text) {
                d.error = Some(e);
            }
        }
        if let Some((k, up)) = moved {
            d.move_element(k, up);
            f.selected = Some(if up { k.saturating_sub(1) } else { k + 1 });
        }
        if let Some(k) = deleted {
            d.scheme().format.remove(k);
            f.selected = None;
        }
        if !close {
            d.format = Some(f);
        }
    }
    if cancel {
        return;
    }
    state.hose_settings = Some(d);
    if ok
        && let Err(e) = state.save_hose_settings()
        && let Some(d) = state.hose_settings.as_mut()
    {
        d.error = Some(e);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    #[test]
    fn three_hose_lines_are_configured_and_written_back() {
        // FLU-041 acceptance through the app: read, block-edit, paste, close.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::FluidSchematic, "", "", "")
            .unwrap();
        let key = seized_core::cable::ConduitKind::HoseLine.definition_key();
        let mut ids = Vec::new();
        for dt in ["H1", "H2", "H3"] {
            let doc = &s.session().unwrap().doc;
            let (id, ch) = seized_core::function::create(
                doc,
                page,
                &key,
                &[(seized_core::identifier::Block::Device, dt.into())],
                &s.completion(),
            )
            .unwrap();
            s.project.as_mut().unwrap().session.commit("h", ch).unwrap();
            ids.push(id);
        }
        assert_eq!(s.open_hose_config().unwrap(), 3);
        let h = s.hose.as_mut().unwrap();
        // Configure the first line.
        h.selected = BTreeSet::from([0]);
        h.open_edit().unwrap();
        let e = h.edit.as_mut().unwrap();
        e.draft.pressure = Some(140.0);
        e.draft.diameter = Some(10.0);
        e.draft.hose_type = "2SN".into();
        e.length_text = "800".into();
        e.draft.manufacturer = "MFR1".into();
        e.draft.date = Some((2016, 8));
        e.draft.left = "N".into();
        e.draft.right = "N90".into();
        e.draft.torsion = Some(90.0);
        h.apply_edit().unwrap();
        // Copy it, paste its technical data onto the others.
        h.copy();
        h.selected = BTreeSet::from([1, 2]);
        h.paste_technical().unwrap();
        assert_eq!(
            h.rows[1].full_dt, "-H2",
            "only the full DT remains different"
        );
        assert_eq!(h.rows[1].hose_type, "2SN");
        // Block-edit the length of two lines.
        h.open_edit().unwrap();
        h.edit.as_mut().unwrap().length_text = "1 m".into();
        h.apply_edit().unwrap();
        assert_eq!(h.rows[2].length, Some(1000.0));
        assert_eq!(h.rows[2].manufacturer, "MFR1", "unchanged fields kept");
        assert!(s.close_hose_config().unwrap().is_empty());
        assert!(s.hose.is_none());
        let doc = &s.session().unwrap().doc;
        let parts = |id| {
            seized_core::part_reference::rows(doc, id)
                .into_iter()
                .map(|r| r.number)
                .collect::<Vec<_>>()
        };
        assert_eq!(parts(ids[0]), ["N", "N90", "2SN", "2SN/10NN90/800/90"]);
        assert_eq!(parts(ids[2])[3], "2SN/10NN90/1000/90");
        assert_eq!(
            doc.get(ids[1]).unwrap().text(hose::IDENTIFICATION_KEY),
            "MFR1 / 140 bar / 1608"
        );
    }

    #[test]
    fn exported_rows_edited_and_reimported_write_back_by_full_dt() {
        // FLU-042 acceptance: export, edit in a spreadsheet, re-import shows the edits;
        // FLU-043: an imported row reaches the hose line of its full DT with four part rows.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::FluidSchematic, "", "", "")
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let (id, ch) = seized_core::function::create(
            doc,
            page,
            &seized_core::cable::ConduitKind::HoseLine.definition_key(),
            &[(seized_core::identifier::Block::Device, "H1".into())],
            &s.completion(),
        )
        .unwrap();
        s.project.as_mut().unwrap().session.commit("h", ch).unwrap();
        s.open_hose_config().unwrap();
        let file = tmp.path().join("hoses.txt");
        assert_eq!(s.export_hose_rows(&file).unwrap(), 1);
        // A spreadsheet edit: data typed into the row, as the design department would.
        let bytes = std::fs::read(&file).unwrap();
        let mut table = crate::external_edit_ui::decode(&file, &bytes).unwrap();
        for (col, v) in [
            (1, "140"),
            (2, "10"),
            (3, "2SN"),
            (4, "800"),
            (5, "MFR1"),
            (6, "08/2016"),
            (8, "N"),
            (9, "N90"),
            (10, "90"),
        ] {
            table[1][col] = v.into();
        }
        std::fs::write(
            &file,
            crate::external_edit_ui::encode(
                seized_core::external_edit::FileType::UnicodeText,
                &table,
            ),
        )
        .unwrap();
        // A fresh configurator over nothing: the rows come from the file alone.
        s.hose.as_mut().unwrap().rows.clear();
        assert_eq!(s.import_hose_rows(&file).unwrap(), 1);
        let h = s.hose.as_ref().unwrap();
        assert_eq!(h.rows[0].function, None);
        assert_eq!(h.rows[0].length, Some(800.0));
        assert!(s.close_hose_config().unwrap().is_empty());
        let doc = &s.session().unwrap().doc;
        let parts: Vec<String> = seized_core::part_reference::rows(doc, id)
            .into_iter()
            .map(|r| r.number)
            .collect();
        assert_eq!(parts, ["N", "N90", "2SN", "2SN/10NN90/800/90"]);
    }

    #[test]
    fn settings_reject_a_duplicate_group_and_show_the_format() {
        // FLU-048 acceptance: a duplicate group number is rejected; FLU-049 acceptance: the
        // preview shows an added separator and free property.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.open_hose_settings();
        let d = s.hose_settings.as_mut().unwrap();
        d.new_scheme("Mine").unwrap();
        assert_eq!(
            d.add_group(2).unwrap_err(),
            "Hose group number 2 exists already"
        );
        d.add_group(9).unwrap();
        d.scheme().free.push(hose::FreeProperty {
            name: "Protection".into(),
            values: vec!["SG".into()],
        });
        d.add_element(hose::ElementKind::Separator, "-").unwrap();
        assert!(d.add_element(hose::ElementKind::Free, "Nope").is_err());
        d.add_element(hose::ElementKind::Free, "Protection")
            .unwrap();
        assert!(hose::preview(d.scheme()).ends_with("-<Protection>"));
        s.save_hose_settings().unwrap();
        let (name, scheme) = hose::scheme(&s.settings);
        assert_eq!(name, "Mine");
        assert!(scheme.groups.iter().any(|g| g.number == 9));
        // A scheme with a duplicate typed in another way does not save.
        s.open_hose_settings();
        let d = s.hose_settings.as_mut().unwrap();
        d.scheme().groups.push(hose::HoseGroup {
            number: 9,
            types: Vec::new(),
        });
        assert!(
            s.save_hose_settings()
                .unwrap_err()
                .contains("exists already")
        );
    }
}
