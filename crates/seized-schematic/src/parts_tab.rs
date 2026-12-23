//! The Parts tab of a main function (T5.7, ADR-0065; spec DEV-044, FUN-035, FUN-043, FUN-044,
//! FUN-049…051): the parts of the device as rows, chosen in the part chooser, with their
//! quantity and reference data, and the values the first part gives the function, asked
//! about where they differ. The rows are the dialog's until OK.

use eframe::egui;
use seized_core::command::{Change, Edit};
use seized_core::format::Choice as _;
use seized_core::function::Function;
use seized_core::object::ObjectId;
use seized_core::part_reference::{self as pr, Resolution, Row, Transfer};
use seized_core::parts::{self, Part};
use seized_core::value::Value;

use crate::i18n::I18n;
use crate::parts_editor::PartsEditor;
use crate::state::AppState;

/// FUN-050: conflicts are resolved by taking the part's values, without asking.
const APPLY_SETTING: &str = "user.parts.apply_part_data";

/// What the right side of the tab shows (FUN-051).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Category {
    /// The stored part's data, read-only.
    #[default]
    PartsData,
    /// The row's editable reference data.
    ReferenceData,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PartsTab {
    pub rows: Vec<Row>,
    /// The row chosen; `rows.len()` is the empty row below the last (FUN-035: choosing there
    /// adds, on a filled row it overwrites).
    pub selected: usize,
    pub category: Category,
    /// The part chooser, open (FUN-049).
    pub chooser: Option<PartsEditor>,
    /// What the first part gives the function, with how each conflict is resolved
    /// (FUN-043, FUN-050).
    pub transfers: Vec<(Transfer, Resolution)>,
    /// The rows were edited: OK stores them.
    pub changed: bool,
    /// An ERP/PDM number typed to find a part, and its number slot (PART-012).
    pub erp: (u16, String),
    /// Device selection opened from the tab (FUN-051), and the part it chose: OK applies
    /// its templates with the rows (FUN-037).
    pub device: Option<crate::device_selection_ui::DeviceSelection>,
    pub fit: Option<seized_core::device_selection::Fit>,
    pub error: Option<String>,
}

impl AppState {
    /// The Parts tab of function `id`; none for a function that takes no parts (FUN-001).
    pub fn parts_tab(&self, id: ObjectId) -> Option<PartsTab> {
        let doc = &self.session()?.doc;
        let o = doc.get(id)?;
        if !Function(o).takes_parts() {
            return None;
        }
        let mut rows = pr::rows(doc, id);
        // CAB-050: a routing path's subset is its routing length.
        if seized_core::topology::is_path(o)
            && let Some(length) = self.path_subset(o)
        {
            for r in &mut rows {
                r.data.insert(pr::SUBSET_KEY.into(), Value::Dec(length));
            }
        }
        Some(PartsTab {
            selected: rows.len(),
            rows,
            ..Default::default()
        })
    }

    /// The routing length of path `o` in the project's length unit, as its part references
    /// show it (CAB-050).
    fn path_subset(&self, o: &seized_core::object::Object) -> Option<f64> {
        use seized_core::connection_data::LengthUnit;
        let mm = seized_core::topology::length(&self.session()?.doc, o)?;
        let unit = seized_core::cable::project_length_unit(&self.settings);
        Some(LengthUnit::Mm.convert(mm, unit, unit))
    }

    /// Takes the "subset / length" out of the `rows` of path `o`: one entered there becomes
    /// the manual routing length, which the rows follow (CAB-050).
    fn take_path_subset(
        &self,
        o: &seized_core::object::Object,
        rows: &mut [Row],
    ) -> Option<Change> {
        use seized_core::connection_data::LengthUnit;
        let shown = self.path_subset(o);
        let unit = seized_core::cable::project_length_unit(&self.settings);
        let mut entered = None;
        for r in rows {
            let own = LengthUnit::from_code(
                r.data
                    .remove(pr::SUBSET_UNIT_KEY)
                    .and_then(|v| v.as_int())
                    .unwrap_or(0),
            );
            let typed = r.data.remove(pr::SUBSET_KEY).and_then(|v| v.as_dec());
            if let Some(v) = typed.filter(|v| Some(*v) != shown) {
                entered = Some(own.convert(v, LengthUnit::Mm, unit));
            }
        }
        Some(Change::set(
            o.id,
            seized_core::topology::LENGTH_KEY,
            Value::Dec(entered?),
        ))
    }

    /// `f` of part variant `number` (`variant`) as the project or, failing that, the central
    /// database holds it, with the document it lies in.
    fn with_part<R>(
        &mut self,
        number: &str,
        variant: &str,
        f: impl FnOnce(&seized_core::object::Document, &seized_core::object::Object) -> R,
    ) -> Option<R> {
        let held = self
            .session()
            .is_some_and(|s| pr::stored(&s.doc, number, variant).is_some());
        if !held {
            self.parts_database().ok()?;
        }
        let doc = if held {
            &self.session()?.doc
        } else {
            &self.parts.as_ref()?.session.doc
        };
        let p = if held {
            pr::stored(doc, number, variant)?
        } else {
            parts::find(doc, number, variant)?
        };
        Some(f(doc, p))
    }

    /// The parts chosen in the chooser go to the tab (FUN-035): on the empty row they are
    /// added; on a filled row the first replaces it and the others follow it. A new first
    /// row recomputes what it gives the function.
    pub fn choose_parts(&mut self, function: ObjectId, tab: &mut PartsTab, chosen: &[ObjectId]) {
        let Some(db) = &self.parts else { return };
        let picked: Vec<Row> = chosen
            .iter()
            .filter_map(|id| db.session.doc.get(*id))
            .filter(|o| o.class == parts::CLASS)
            .map(|o| {
                let mut r = Row::new(Part(o).number(), Part(o).variant());
                r.source = db.name();
                r
            })
            .collect();
        if picked.is_empty() {
            return;
        }
        let first_before = tab
            .rows
            .first()
            .map(|r| (r.number.clone(), r.variant.clone()));
        let at = tab.selected.min(tab.rows.len());
        let n = picked.len();
        if at < tab.rows.len() {
            // FUN-044: the reference data of the row replaced stays only where it differs.
            let mut first = picked[0].clone();
            first.data = std::mem::take(&mut tab.rows[at].data);
            tab.rows[at] = first;
            for (k, r) in picked.into_iter().skip(1).enumerate() {
                tab.rows.insert(at + 1 + k, r);
            }
        } else {
            tab.rows.extend(picked);
        }
        tab.rows.truncate(pr::MAX_ROWS);
        tab.selected = (at + n).min(tab.rows.len());
        tab.changed = true;
        if let Some(doc) = self.session().map(|s| &s.doc) {
            for r in &mut tab.rows {
                pr::drop_identical(doc, r);
            }
        }
        let first_now = tab
            .rows
            .first()
            .map(|r| (r.number.clone(), r.variant.clone()));
        if first_now != first_before {
            self.refresh_transfers(function, tab);
        }
    }

    /// What the first row's part gives the function (FUN-043), conflicts overwritten
    /// unless the user chooses otherwise.
    fn refresh_transfers(&mut self, function: ObjectId, tab: &mut PartsTab) {
        tab.transfers.clear();
        let Some(first) = tab.rows.first().cloned() else {
            return;
        };
        let Some(f) = self.session().and_then(|s| s.doc.get(function)).cloned() else {
            return;
        };
        tab.transfers = self
            .with_part(&first.number, &first.variant, |doc, p| {
                pr::transfers(doc, &f, p)
            })
            .unwrap_or_default()
            .into_iter()
            .map(|t| (t, Resolution::default()))
            .collect();
    }

    /// The changes OK makes for the tab (ADR-0065): the project's copies of the parts it
    /// lacks, the rows, and the first part's data at the function.
    pub fn parts_changes(&mut self, function: ObjectId, tab: &PartsTab) -> Result<Edit, String> {
        if !tab.changed {
            return Ok(Edit::default());
        }
        let wanted: Vec<(String, String)> = tab
            .rows
            .iter()
            .map(|r| parts::identity(&r.number, &r.variant))
            .collect::<Result<_, _>>()?;
        let mut out = self.store_missing_parts(&wanted)?;
        let project = &self.session().ok_or("no project is open")?.doc;
        let mut rows = tab.rows.clone();
        if let Some(o) = project
            .get(function)
            .filter(|o| seized_core::topology::is_path(o))
        {
            out.extend(self.take_path_subset(o, &mut rows));
        }
        out.extend(pr::set_rows(project, function, &rows)?);
        // FUN-037: the device selection's templates and new functions.
        if let Some(fit) = &tab.fit {
            let mut edit = self.device_changes(function, fit)?;
            out.append(&mut edit.user);
            edit.user = out;
            return Ok(edit);
        }
        let resolutions: Vec<(String, Resolution)> = tab
            .transfers
            .iter()
            .map(|(t, r)| (t.function_key.clone(), *r))
            .collect();
        let transfers: Vec<Transfer> = tab.transfers.iter().map(|(t, _)| t.clone()).collect();
        out.extend(pr::apply_transfers(function, &transfers, |t| {
            resolutions
                .iter()
                .find(|(k, _)| *k == t.function_key)
                .map_or(Resolution::Overwrite, |(_, r)| *r)
        }));
        Ok(Edit {
            user: out,
            ..Edit::default()
        })
    }
}

/// The Parts tab (FUN-051).
pub fn tab_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    function: ObjectId,
    tab: &mut PartsTab,
) {
    let protected = state
        .session()
        .and_then(|s| s.doc.get(function))
        .is_some_and(seized_core::protection::device);
    if protected {
        ui.colored_label(
            ui.visuals().warn_fg_color,
            i.tr("The device is protected: its parts cannot change."),
        );
    }
    ui.add_enabled_ui(!protected, |ui| rows_ui(state, ui, i, function, tab));
    ui.separator();
    ui.horizontal(|ui| {
        ui.selectable_value(&mut tab.category, Category::PartsData, i.tr("Parts data"));
        ui.selectable_value(
            &mut tab.category,
            Category::ReferenceData,
            i.tr("Part reference data"),
        );
    });
    if let Some(row) = tab.rows.get(tab.selected).cloned() {
        match tab.category {
            Category::PartsData => parts_data(state, ui, i, &row),
            Category::ReferenceData => {
                if let Some(r) = tab.rows.get_mut(tab.selected) {
                    reference_data(state, ui, i, r, &mut tab.changed);
                }
            }
        }
    }
    let fmt = state.display_format();
    conflicts(state, ui, i, tab, &fmt);
    if let Some(e) = &tab.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    chooser(state, ui.ctx(), i, function, tab);
    device_selection(state, ui.ctx(), i, function, tab);
}

/// Device selection from the tab (FUN-051): its part goes to the rows; OK in the dialog
/// applies it.
fn device_selection(
    state: &mut AppState,
    ctx: &egui::Context,
    i: &I18n,
    function: ObjectId,
    tab: &mut PartsTab,
) {
    let Some(mut d) = tab.device.take() else {
        return;
    };
    let mut keep = true;
    egui::Window::new(i.tr("Device selection"))
        .id(egui::Id::unique("parts_tab_device_selection"))
        .default_width(760.0)
        .show(ctx, |ui| {
            match crate::device_selection_ui::selection_ui(state, ui, i, &mut d) {
                crate::device_selection_ui::Answer::Open => {}
                crate::device_selection_ui::Answer::Cancelled => keep = false,
                crate::device_selection_ui::Answer::Chosen(fit) => {
                    if let Some(rows) =
                        state.rows_with_device_part(function, &fit, &tab.rows, &d.accessories)
                    {
                        tab.rows = rows;
                        tab.selected = tab.rows.len();
                        tab.changed = true;
                        // FUN-037: the part's data overwrite without a question.
                        tab.transfers.clear();
                        tab.fit = Some(fit);
                    }
                    keep = false;
                }
            }
        });
    if keep {
        tab.device = Some(d);
    }
}

fn rows_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    function: ObjectId,
    tab: &mut PartsTab,
) {
    let mut open_chooser = false;
    let mut action: Option<(usize, i32)> = None;
    egui::Grid::new("parts_tab_rows")
        .striped(true)
        .show(ui, |ui| {
            ui.strong("#");
            ui.strong(i.tr("Part number"));
            ui.strong(i.tr("Variant"));
            ui.strong(i.tr("Quantity"));
            ui.end_row();
            let count = tab.rows.len();
            for k in 0..=count {
                let selected = tab.selected == k;
                if ui
                    .selectable_label(selected, format!("{}", k + 1))
                    .clicked()
                {
                    tab.selected = k;
                }
                ui.horizontal(|ui| {
                    let shown = tab
                        .rows
                        .get(k)
                        .map_or("", |r| r.number.as_str())
                        .to_string();
                    ui.label(shown);
                    if ui
                        .small_button("…")
                        .on_hover_text(i.tr("Choose parts"))
                        .clicked()
                    {
                        tab.selected = k;
                        open_chooser = true;
                    }
                });
                match tab.rows.get_mut(k) {
                    Some(r) => {
                        ui.label(&r.variant);
                        let l = ui.add(egui::DragValue::new(&mut r.count).range(1..=999_999));
                        if l.changed() {
                            tab.changed = true;
                        }
                        ui.horizontal(|ui| {
                            if ui
                                .add_enabled(k > 0, egui::Button::new(i.tr("Up")).small())
                                .clicked()
                            {
                                action = Some((k, -1));
                            }
                            if ui
                                .add_enabled(k + 1 < count, egui::Button::new(i.tr("Down")).small())
                                .clicked()
                            {
                                action = Some((k, 1));
                            }
                            if ui.small_button(i.tr("Delete")).clicked() {
                                action = Some((k, 0));
                            }
                        });
                    }
                    None => {
                        ui.label("");
                        ui.label("");
                    }
                }
                ui.end_row();
            }
        });
    if let Some((k, dir)) = action {
        let first_before = tab.rows.first().cloned();
        match dir {
            // FUN-044: the part stays stored in the project; its reference data goes.
            0 => {
                tab.rows.remove(k);
            }
            -1 => tab.rows.swap(k, k - 1),
            _ => tab.rows.swap(k, k + 1),
        }
        tab.selected = tab.selected.min(tab.rows.len());
        tab.changed = true;
        if tab.rows.first() != first_before.as_ref() {
            state.refresh_transfers(function, tab);
        }
    }
    // FUN-051: device selection for this device, from the tab.
    if ui
        .button(i.tr("Device selection…"))
        .on_hover_text(i.tr("Choose parts for the device by its functions"))
        .clicked()
    {
        match state.device_selection_for(function, Vec::new()) {
            Ok(d) => tab.device = Some(d),
            Err(e) => tab.error = Some(e),
        }
    }
    // PART-012: a part found by its ERP/PDM number goes to the selected row.
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("ERP/PDM number"));
        ui.add(egui::DragValue::new(&mut tab.erp.0).range(1..=parts::ERP_SLOTS))
            .labelled_by(l.id);
        let r = ui
            .add(egui::TextEdit::singleline(&mut tab.erp.1).desired_width(160.0))
            .labelled_by(l.id);
        if r.lost_focus() && ui.input(|inp| inp.key_pressed(egui::Key::Enter)) {
            let found = state.parts_database().ok().and_then(|db| {
                parts::by_erp(&db.session.doc, tab.erp.0.max(1), &tab.erp.1).map(|o| o.id)
            });
            match found {
                Some(id) => {
                    state.choose_parts(function, tab, &[id]);
                    tab.erp.1.clear();
                    tab.error = None;
                }
                None => {
                    tab.error = Some(format!(
                        "{} {}",
                        i.tr("No part has the ERP/PDM number"),
                        tab.erp.1.trim()
                    ));
                }
            }
        }
    });
    // PART-034: the portal beside the selection, when signed in, shown and modifiable.
    if state.part_selection_portal_icon()
        && ui.button(i.tr("Parts catalog portal")).clicked()
        && let Err(e) = state.open_portal_search("")
    {
        tab.error = Some(e);
    }
    if open_chooser {
        // FUN-049: the parts editor's views, read-only unless modification is allowed.
        let modify = state.settings.bool("user.parts.modify_during_selection");
        match state.parts_database() {
            Ok(_) => {
                tab.chooser = Some(PartsEditor {
                    read_only: !modify,
                    choosing: true,
                    prop_tree: true,
                    ..Default::default()
                })
            }
            Err(e) => tab.error = Some(e),
        }
    }
}

/// The stored part's filled properties, read-only (FUN-051: parts data).
fn parts_data(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, row: &Row) {
    let fmt = state.display_format();
    let Some(values) = state.with_part(&row.number, &row.variant, |_, p| {
        p.props
            .iter()
            .map(|(k, _, v)| (k.to_string(), v.display(&fmt)))
            .collect::<Vec<_>>()
    }) else {
        ui.weak(i.tr("The part is in neither the project nor the parts database."));
        return;
    };
    let reg = seized_core::props::PropertyRegistry::shared();
    egui::ScrollArea::vertical()
        .id_salt("parts_tab_data")
        .vscroll(crate::multi_user_ui::scrolls(ui))
        .max_height(200.0)
        .show(ui, |ui| {
            egui::Grid::new("parts_tab_data_grid")
                .striped(true)
                .show(ui, |ui| {
                    for (k, v) in &values {
                        let name = reg
                            .get(parts::CLASS, k)
                            .map_or(k.as_str(), |d| d.name.as_str());
                        ui.label(i.tr(name));
                        ui.label(v);
                        ui.end_row();
                    }
                });
        });
}

/// The row's reference data (FUN-044): the part's values unless typed over; typed ones
/// differing from the part's are highlighted; an emptied field shows the part's again.
fn reference_data(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    row: &mut Row,
    changed: &mut bool,
) {
    let fmt = state.display_format();
    let Some(project) = state.session().map(|s| &s.doc) else {
        return;
    };
    let reg = seized_core::props::PropertyRegistry::shared();
    let mut defs: Vec<&seized_core::props::PropertyDef> = reg
        .listed(pr::CLASS)
        .filter(|d| {
            !matches!(
                d.key.as_str(),
                pr::NUMBER_KEY | pr::VARIANT_KEY | pr::COUNT_KEY | pr::SOURCE_KEY
            ) && d.value_type.is_typed()
        })
        .collect();
    defs.sort_by(|a, b| a.name.cmp(&b.name));
    let highlight = egui::Color32::from_rgb(255, 230, 120);
    egui::ScrollArea::vertical()
        .id_salt("parts_tab_reference")
        .vscroll(crate::multi_user_ui::scrolls(ui))
        .max_height(200.0)
        .show(ui, |ui| {
            egui::Grid::new("parts_tab_reference_grid")
                .striped(true)
                .show(ui, |ui| {
                    for d in defs {
                        let (value, differs) = pr::shown(project, row, &d.key);
                        let l = ui.label(i.tr(&d.name));
                        let mut text = crate::property_panel::edit_text(value.as_ref(), &fmt);
                        let mut edit = egui::TextEdit::singleline(&mut text);
                        if differs {
                            edit = edit
                                .background_color(highlight)
                                .text_color(egui::Color32::BLACK);
                        }
                        let r = ui.add(edit).labelled_by(l.id);
                        if r.changed() {
                            *changed = true;
                            match seized_core::props::parse_value(
                                d,
                                &text,
                                value.as_ref(),
                                &fmt.lang,
                            ) {
                                Ok(Some(v)) => {
                                    row.data.insert(d.key.clone(), v);
                                }
                                // Cleared: the part's value comes back.
                                Ok(None) => {
                                    row.data.remove(&d.key);
                                }
                                Err(_) => {}
                            }
                        }
                        ui.end_row();
                    }
                });
        });
}

/// The conflicts of the first part's data with the function's (FUN-050): property, option,
/// part value and function value.
fn conflicts(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    tab: &mut PartsTab,
    fmt: &seized_core::value::DisplayFormat,
) {
    // "Do not show again": the part's values are taken without asking.
    if !tab.transfers.iter().any(|(t, _)| t.conflicts()) || state.settings.bool(APPLY_SETTING) {
        return;
    }
    ui.separator();
    ui.strong(i.tr("The part's data differs from the function's"));
    let reg = seized_core::props::PropertyRegistry::shared();
    egui::Grid::new("parts_tab_conflicts")
        .striped(true)
        .show(ui, |ui| {
            ui.strong(i.tr("Property"));
            ui.strong(i.tr("Option"));
            ui.strong(i.tr("Part value"));
            ui.strong(i.tr("Function value"));
            ui.end_row();
            for (n, (t, r)) in tab.transfers.iter_mut().enumerate() {
                if !t.conflicts() {
                    continue;
                }
                let name = reg
                    .get(seized_core::function::CLASS, &t.function_key)
                    .map_or(t.function_key.as_str(), |d| d.name.as_str());
                ui.label(i.tr(name)).on_hover_text(&t.part_key);
                let label = |r: Resolution| match r {
                    Resolution::Retain => "Retain",
                    Resolution::Overwrite => "Overwrite",
                    Resolution::Attach => "Attach",
                };
                egui::ComboBox::from_id_salt(("parts_conflict", n))
                    .selected_text(i.tr(label(*r)))
                    .show_ui(ui, |ui| {
                        for x in [
                            Resolution::Retain,
                            Resolution::Overwrite,
                            Resolution::Attach,
                        ] {
                            ui.selectable_value(r, x, i.tr(label(x)));
                        }
                    });
                ui.label(t.value.display(fmt));
                ui.label(
                    t.current
                        .as_ref()
                        .map(|v| v.display(fmt))
                        .unwrap_or_default(),
                );
                ui.end_row();
            }
        });
    let mut never = false;
    if ui
        .checkbox(&mut never, i.tr("Do not show again"))
        .on_hover_text(i.tr("Take the new part's values from now on"))
        .changed()
        && never
    {
        for (_, r) in &mut tab.transfers {
            *r = Resolution::Overwrite;
        }
        tab.error = state
            .set_setting(APPLY_SETTING, seized_core::value::Value::Bool(true))
            .err();
    }
}

/// The part chooser (FUN-049): the parts editor's views; OK returns its selection.
fn chooser(
    state: &mut AppState,
    ctx: &egui::Context,
    i: &I18n,
    function: ObjectId,
    tab: &mut PartsTab,
) {
    let Some(mut ed) = tab.chooser.take() else {
        return;
    };
    let mut keep = true;
    let mut chosen = None;
    let title = format!("{} - {}", i.tr("Part selection"), state.parts_title(&ed));
    egui::Window::new(title)
        .id(egui::Id::unique("part_selection"))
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
        state.choose_parts(function, tab, &ids);
    }
    // UI-040: the graphical preview shows the parts selected in the chooser.
    state.part_preview = if keep {
        state.parts_edited(&ed)
    } else {
        Vec::new()
    };
    if keep {
        tab.chooser = Some(ed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::value::Value;

    #[test]
    fn choosing_parts_fills_rows_and_ok_stores_them() {
        // DEV-044 acceptance: two parts chosen on the empty row give two rows of quantity 1;
        // FUN-035: on a filled row the choice overwrites it. OK stores the rows, the
        // project's copies and the coil voltage (FUN-043).
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let db = s.parts.as_mut().unwrap();
        let root = db.root;
        let mut ids = Vec::new();
        for n in ["SIE.3RT", "SIE.AUX", "SIE.OTHER"] {
            let (id, c) = parts::new_part(&db.session.doc, root, n, "").unwrap();
            db.session.commit("p", vec![c]).unwrap();
            ids.push(id);
        }
        db.session
            .commit(
                "v",
                vec![Change::set(
                    ids[0],
                    "part.coil_voltage",
                    Value::Quantity(
                        seized_core::units::Quantity::parse(
                            seized_core::units::UnitGroup::Voltage,
                            "24 V",
                            None,
                        )
                        .unwrap(),
                    ),
                )],
            )
            .unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let k1 = s
            .place_symbol(
                page,
                seized_geom::Point::new(100.0, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        let mut tab = s.parts_tab(k1).expect("a main function");
        s.choose_parts(k1, &mut tab, &ids[..2]);
        assert_eq!(tab.rows.len(), 2);
        assert!(tab.rows.iter().all(|r| r.count == 1));
        assert_eq!(tab.transfers.len(), 1, "the coil voltage");
        tab.selected = 1;
        s.choose_parts(k1, &mut tab, &ids[2..]);
        assert_eq!(tab.rows.len(), 2, "overwritten");
        assert_eq!(tab.rows[1].number, "SIE.OTHER");
        // OK in the function's dialog stores them with its other edits, one undo step.
        s.open_component(k1);
        let Some(crate::state::Dialog::Component(mut d)) = s.dialog.take() else {
            panic!("the function's dialog")
        };
        assert!(d.parts.is_some(), "a main function has the Parts tab");
        d.parts = Some(tab);
        assert!(s.apply_component(&d).unwrap());
        let doc = &s.session().unwrap().doc;
        assert_eq!(pr::rows(doc, k1).len(), 2);
        assert!(pr::stored(doc, "SIE.3RT", "").is_some());
        assert!(doc.get(k1).unwrap().get("coil_voltage").is_some());
        s.undo(1).unwrap();
        assert!(
            pr::rows(&s.session().unwrap().doc, k1).is_empty(),
            "undone together"
        );
    }
}
