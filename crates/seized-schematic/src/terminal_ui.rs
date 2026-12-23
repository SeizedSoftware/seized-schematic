//! Terminals in the component dialog (T4.14, ADR-0039; spec TRM-025…027): the Terminal tab,
//! the Terminal strip definition tab and the Connections tab. The first two edit the
//! dialog's property table, so the values are written as every other property is.

use eframe::egui;
use seized_core::function;
use seized_core::function_definitions::ReportRole;
use seized_core::jumper as j;
use seized_core::point_logic::{Field, FormPosition, PointKind, Potential};
use seized_core::terminal as t;

use crate::component_ui::ComponentDialog;
use crate::i18n::I18n;
use crate::state::AppState;

/// What the dialog's function is, by its definition.
pub fn role(d: &ComponentDialog) -> Option<ReportRole> {
    seized_core::function_definitions::library()
        .get(&d.definition)
        .map(|def| def.report)
}

/// The table's text for `key`, empty when it has none.
pub(crate) fn get(d: &ComponentDialog, key: &str) -> String {
    d.table
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.clone())
        .unwrap_or_default()
}

/// Sets the table's text for `key`, adding the row when missing.
pub(crate) fn set(d: &mut ComponentDialog, key: &str, value: String) {
    match d.table.iter_mut().find(|(k, _)| k == key) {
        Some((_, v)) => *v = value,
        None => d.table.push((key.to_string(), value)),
    }
}

fn flag(d: &ComponentDialog, key: &str, default: bool) -> bool {
    match get(d, key).as_str() {
        "" => default,
        v => matches!(v, "true" | "yes" | "1"),
    }
}

pub(crate) fn checkbox(
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut ComponentDialog,
    key: &str,
    label: &str,
    default: bool,
) {
    let mut on = flag(d, key, default);
    if ui.checkbox(&mut on, i.tr(label)).changed() {
        set(d, key, on.to_string());
    }
}

pub(crate) fn text(ui: &mut egui::Ui, i: &I18n, d: &mut ComponentDialog, key: &str, label: &str) {
    let l = ui.label(i.tr(label));
    let mut v = get(d, key);
    // Sized, not a desired width: in a grid the cell's width comes from the frame before,
    // which would keep the field as narrow as it first was.
    let size = egui::vec2(120.0, ui.spacing().interact_size.y);
    if ui
        .add_sized(size, egui::TextEdit::singleline(&mut v))
        .labelled_by(l.id)
        .changed()
    {
        set(d, key, v);
    }
}

/// What a single-line terminal stands for (FLU-005).
const STANDS_FOR: [&str; 2] = ["A terminal", "The terminal strip"];

/// The Terminal tab (TRM-026): designation, level, main terminal, category, "allow same
/// designations", device position and sort code.
pub fn terminal_tab(ui: &mut egui::Ui, i: &I18n, d: &mut ComponentDialog) {
    egui::Grid::new("terminal_tab")
        .num_columns(2)
        .show(ui, |ui| {
            // FLU-005: a single-line terminal has a terminal's full designation, or its
            // strip's only.
            if d.representation == function::Representation::SingleLine {
                let l = ui.label(i.tr("Stands for"));
                let mut strip = d.strip_only;
                egui::ComboBox::from_id_salt("terminal_stands_for")
                    .selected_text(i.tr(STANDS_FOR[usize::from(strip)]))
                    .show_ui(ui, |ui| {
                        for (v, name) in [false, true].into_iter().zip(STANDS_FOR) {
                            ui.selectable_value(&mut strip, v, i.tr(name));
                        }
                    })
                    .response
                    .labelled_by(l.id);
                if strip != d.strip_only {
                    d.strip_only = strip;
                    if strip {
                        set(d, t::DESIGNATION_KEY, String::new());
                        let (dt, _) = t::split_designation(&d.displayed);
                        d.displayed = dt.to_string();
                    }
                }
                ui.end_row();
            }
            if !d.strip_only {
                text(ui, i, d, t::DESIGNATION_KEY, "Designation");
                ui.end_row();
            }
            // TRM-021: a manual connected PLC address stops the search for one.
            text(
                ui,
                i,
                d,
                seized_core::plc_symbolic::CONNECTED_KEY,
                "Connected PLC address",
            );
            ui.end_row();
            let l = ui.label(i.tr("Level"));
            let mut level: i64 = get(d, t::LEVEL_KEY).parse().unwrap_or(0);
            if ui
                .add(egui::DragValue::new(&mut level).range(0..=99))
                .labelled_by(l.id)
                .on_hover_text(
                    i.tr("0: a simple terminal; a multi-level terminal's level, 1 the lowest"),
                )
                .changed()
            {
                set(d, t::LEVEL_KEY, level.to_string());
            }
            ui.end_row();
            ui.label("");
            checkbox(ui, i, d, function::MAIN_TERMINAL_KEY, "Main terminal", true);
            ui.end_row();
            let l = ui.label(i.tr("Terminal category"));
            let mut category: usize = get(d, t::CATEGORY_KEY).parse().unwrap_or(0);
            let before = category;
            egui::ComboBox::from_id_salt("terminal_category")
                .selected_text(i.tr(t::CATEGORIES.get(category).copied().unwrap_or("Undefined")))
                .show_ui(ui, |ui| {
                    for (k, c) in t::CATEGORIES.iter().enumerate() {
                        ui.selectable_value(&mut category, k, i.tr(c));
                    }
                })
                .response
                .labelled_by(l.id);
            if category != before {
                set(d, t::CATEGORY_KEY, category.to_string());
            }
            ui.end_row();
            ui.label("");
            checkbox(
                ui,
                i,
                d,
                t::ALLOW_SAME_KEY,
                "Allow same designations",
                false,
            );
            ui.end_row();
            text(ui, i, d, t::POSITION_KEY, "Terminal device position");
            ui.end_row();
            text(ui, i, d, t::SORT_KEY, "Sort code");
            ui.end_row();
            jumper_rows(ui, i, d);
        });
    ui.weak(i.tr("\"X1:5\" typed as the displayed DT is DT X1 with designation 5"));
}

/// The jumper rows of the Terminal data tab: the saddle jumper option (TRM-011), the
/// switching jumpers per side, the switching lock and "terminal opened" (TRM-014).
fn jumper_rows(ui: &mut egui::Ui, i: &I18n, d: &mut ComponentDialog) {
    let l = ui.label(i.tr("Saddle jumper"));
    let mut option: i64 = get(d, j::OPTION_KEY).parse().unwrap_or(0);
    let before = option;
    egui::ComboBox::from_id_salt("saddle_option")
        .selected_text(
            i.tr(j::SaddleOption::ALL
                .iter()
                .find(|o| o.code() == option)
                .map_or("Automatic", |o| o.label())),
        )
        .show_ui(ui, |ui| {
            for o in j::SaddleOption::ALL {
                ui.selectable_value(&mut option, o.code(), i.tr(o.label()));
            }
        })
        .response
        .labelled_by(l.id);
    if option != before {
        set(d, j::OPTION_KEY, option.to_string());
    }
    ui.end_row();
    for (key, label) in [
        (j::SWITCHING_EXTERNAL_KEY, "Switching jumper (external)"),
        (j::SWITCHING_INTERNAL_KEY, "Switching jumper (internal)"),
    ] {
        ui.label(i.tr(label));
        let mut closed = get(d, key) == "1";
        let was = closed;
        ui.horizontal(|ui| {
            ui.radio_value(&mut closed, false, i.tr("Open"));
            ui.radio_value(&mut closed, true, i.tr("Closed"));
        });
        if closed != was {
            set(d, key, if closed { "1" } else { "0" }.into());
        }
        ui.end_row();
    }
    ui.label("");
    checkbox(ui, i, d, j::SWITCHING_LOCK_KEY, "Switching lock", false);
    ui.end_row();
    ui.label("");
    checkbox(ui, i, d, j::OPENED_KEY, "Terminal opened", false);
    ui.end_row();
    // TRM-017: a distributed terminal and its index.
    ui.label("");
    checkbox(
        ui,
        i,
        d,
        seized_core::distributed::FLAG_KEY,
        "Distributed terminal",
        false,
    );
    ui.end_row();
    text(
        ui,
        i,
        d,
        seized_core::distributed::INDEX_KEY,
        "Distributed terminal index",
    );
    ui.end_row();
}

/// The Terminal strip definition tab (TRM-025): the strip's settings and its output flags.
pub fn strip_tab(ui: &mut egui::Ui, i: &I18n, d: &mut ComponentDialog) {
    checkbox(ui, i, d, t::NO_MAIN_KEY, "Do not use main terminals", false);
    checkbox(
        ui,
        i,
        d,
        t::MULTI_SAME_KEY,
        "Allow same designations within multi-level terminals",
        false,
    );
    ui.separator();
    for (key, label) in [
        (
            "no_output_to_terminal_plug_diagram",
            "No output to terminal diagram",
        ),
        (
            "no_output_to_terminal_connection_pin_connection_diagram",
            "No output to terminal connection diagram",
        ),
        (
            "no_output_to_terminal_strip_plug_overview",
            "No output to terminal strip overview",
        ),
        (
            "no_output_to_terminal_line_up_diagram",
            "No output to terminal line-up diagram",
        ),
    ] {
        checkbox(ui, i, d, key, label, false);
    }
}

/// The Connections tab of terminals and pins (TRM-027): per conductor point its number of
/// targets, potential type, whether it is a cable connection point and its form position;
/// "Reset connection
/// properties" takes the definition's.
pub fn connections_tab(
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut ComponentDialog,
    defaults: &[seized_core::point_logic::PointLogic],
    targets: &[Vec<(String, bool)>],
) {
    // TRM-027: jumper targets can be left out of the Target column.
    let hide_id = egui::Id::unique("hide_jumper_targets");
    let mut hide = ui.data(|m| m.get_temp::<bool>(hide_id).unwrap_or(false));
    if ui
        .checkbox(&mut hide, i.tr("Hide jumper destinations"))
        .changed()
    {
        ui.data_mut(|m| m.insert_temp(hide_id, hide));
    }
    egui::Grid::new("terminal_connections")
        .num_columns(6)
        .striped(true)
        .show(ui, |ui| {
            for h in [
                "Connection point",
                "Number of targets",
                "Potential type",
                "Cable connection point",
                "Form position",
                "Target",
            ] {
                ui.strong(i.tr(h));
            }
            ui.end_row();
            let designations: Vec<String> = d.designations.lines().map(str::to_string).collect();
            for (k, logic) in d.logic.iter_mut().enumerate() {
                if !matches!(logic.kind, PointKind::Conductor | PointKind::Undefined) {
                    continue;
                }
                let name = designations
                    .get(k)
                    .filter(|x| !x.is_empty())
                    .cloned()
                    .unwrap_or_else(|| (k + 1).to_string());
                let l = ui.label(name);
                ui.add(egui::DragValue::new(&mut logic.targets).range(0..=t::MAX_TARGETS as u16))
                    .labelled_by(l.id);
                egui::ComboBox::from_id_salt(("terminal_potential", k))
                    .selected_text(potential_name(logic.potential))
                    .show_ui(ui, |ui| {
                        for p in Potential::ALL {
                            ui.selectable_value(&mut logic.potential, *p, potential_name(*p));
                        }
                    })
                    .response
                    .labelled_by(l.id);
                ui.checkbox(&mut logic.cable, "").labelled_by(l.id);
                egui::ComboBox::from_id_salt(("terminal_form_position", k))
                    .selected_text(i.tr(&logic.text(Field::FormPosition)))
                    .show_ui(ui, |ui| {
                        for p in FormPosition::ALL {
                            let name = seized_core::point_logic::PointLogic {
                                form_position: *p,
                                ..Default::default()
                            }
                            .text(Field::FormPosition);
                            ui.selectable_value(&mut logic.form_position, *p, i.tr(&name));
                        }
                    })
                    .response
                    .labelled_by(l.id);
                let shown: Vec<&str> = targets
                    .get(k)
                    .into_iter()
                    .flatten()
                    .filter(|(_, jumper)| !(hide && *jumper))
                    .map(|(t, _)| t.as_str())
                    .collect();
                ui.label(shown.join(", "));
                ui.end_row();
            }
        });
    if ui.button(i.tr("Reset connection properties")).clicked() {
        for (have, default) in d.logic.iter_mut().zip(defaults) {
            have.targets = default.targets;
            have.potential = default.potential;
            have.cable = default.cable;
            have.form_position = default.form_position;
        }
    }
}

fn potential_name(p: Potential) -> String {
    match p {
        Potential::Undefined => "Undefined".into(),
        Potential::Plus => "+".into(),
        Potential::Minus => "-".into(),
        other => format!("{other:?}"),
    }
}

impl AppState {
    /// While a terminal symbol is being placed on `page` at `at` (TRM-022): the strip it
    /// joins, or its new strip's identifier with "?" (-X?) when no terminal lies in the DT
    /// search direction.
    pub fn terminal_hint(
        &self,
        page: seized_core::object::ObjectId,
        at: seized_geom::Point,
    ) -> Option<String> {
        let crate::tools::Tool::PlaceSymbol {
            library, number, ..
        } = &self.tools.active
        else {
            return None;
        };
        let doc = &self.session()?.doc;
        let symbol = seized_core::component::symbol(doc, library, *number)?;
        let definition = symbol.function.as_deref()?;
        let def = seized_core::function_definitions::library().get(definition)?;
        // TRM-022, TRM-039: terminals join strips, pins plugs.
        if !matches!(def.report, ReportRole::Terminal | ReportRole::Pin) {
            return None;
        }
        let c = self.completion();
        let along = t::strip_along(doc, page, at, definition);
        // Shift inverts the choice: a strip of its own, or the last terminal's strip.
        let along = match (self.shift_held, along) {
            (false, a) => a.map(|o| seized_core::device_tag::shown(doc, o, &c)),
            (true, Some(_)) => None,
            (true, None) => self
                .last_strip
                .as_ref()
                .map(|b| seized_core::device_tag::full(b, &c.syntax)),
        };
        match along {
            Some(dt) => Some(format!("{} {dt}", self.i18n.tr("Joins"))),
            None => {
                let letters: String = symbol
                    .name
                    .chars()
                    .take_while(|ch| ch.is_alphabetic())
                    .collect();
                let identifier = c.online.identifier(definition, &letters).to_string();
                Some(format!("-{identifier}?"))
            }
        }
    }
}

/// The level count of "Generate multi-level terminals" (TRM-007).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MultiLevelDialog {
    pub levels: usize,
}

impl AppState {
    /// The terminals selected in the editor, else in the terminal strips navigator, else in
    /// the device navigator.
    pub fn selected_terminals(&self) -> Vec<seized_core::object::ObjectId> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        let pick = |ids: &mut dyn Iterator<Item = &seized_core::object::ObjectId>| {
            ids.filter(|id| s.doc.get(**id).is_some_and(t::is_terminal))
                .copied()
                .collect::<Vec<_>>()
        };
        [
            pick(&mut self.element_selection.ids.iter()),
            pick(&mut self.strip_nav.selected.iter()),
            pick(&mut self.device_nav.selected.iter()),
        ]
        .into_iter()
        .find(|v| !v.is_empty())
        .unwrap_or_default()
    }

    /// Generates multi-level terminals from the selected terminals, strip by strip
    /// (TRM-007): all of a strip's into one with no `levels`, else `levels` at a time.
    pub fn generate_multi_level(
        &mut self,
        selected: &[seized_core::object::ObjectId],
        levels: Option<usize>,
    ) -> Result<(), String> {
        if selected.len() < 2 {
            return Err("Select at least two terminals".into());
        }
        let c = self.completion();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut changes = Vec::new();
        for strip in t::strips(doc, &c) {
            let mine: Vec<_> = strip
                .terminals
                .iter()
                .filter(|id| selected.contains(id))
                .copied()
                .collect();
            if mine.len() >= 2 {
                changes.extend(t::generate_multi_level(doc, &strip, &mine, levels)?);
            }
        }
        if changes.is_empty() {
            return Err("Select at least two terminals of one strip".into());
        }
        self.commit_connections("Generate multi-level terminals", changes)
    }

    /// Disconnects the selected terminals from their multi-level terminals (TRM-007).
    pub fn disconnect_multi_level(
        &mut self,
        selected: &[seized_core::object::ObjectId],
    ) -> Result<(), String> {
        let c = self.completion();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes: Vec<_> = t::strips(doc, &c)
            .iter()
            .flat_map(|strip| t::disconnect_multi_level(doc, strip, selected))
            .collect();
        if changes.is_empty() {
            return Err("Select terminals of multi-level terminals".into());
        }
        self.commit_connections("Disconnect multi-level terminals", changes)
    }
}

/// The level count dialog; true when it closes.
pub fn multi_level_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut MultiLevelDialog,
) -> bool {
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Number of levels"));
        ui.add(egui::DragValue::new(&mut d.levels).range(2..=9))
            .labelled_by(l.id);
    });
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.generate_multi_level(&state.selected_terminals(), Some(d.levels))
        {
            Ok(()) => true,
            Err(e) => {
                state.status = i.tr(&e).to_string();
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

impl AppState {
    /// Per connection point of function `id` its targets (the other ends of its
    /// connections), each with whether the connection is a jumper (TRM-027).
    pub fn point_targets(&self, id: seized_core::object::ObjectId) -> Vec<Vec<(String, bool)>> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        let Some(o) = s.doc.get(id) else {
            return Vec::new();
        };
        let n = seized_core::function::Function(o).point_count();
        (1..=n)
            .map(|point| {
                let end = seized_core::connection::End {
                    function: id,
                    point,
                };
                seized_core::connection::connections(&s.doc)
                    .filter_map(|c| {
                        let other = if c.source() == Some(end) {
                            c.target()
                        } else if c.target() == Some(end) {
                            c.source()
                        } else {
                            return None;
                        };
                        let jumper =
                            c.0.text(seized_core::connection::DEFINITION_KEY)
                                .contains("jumper");
                        Some((crate::definition_point_ui::end_label(self, other), jumper))
                    })
                    .collect()
            })
            .collect()
    }

    /// A manual saddle jumper over the selected terminals, on one side (TRM-012).
    pub fn manual_saddle_jumper(
        &mut self,
        selected: &[seized_core::object::ObjectId],
        internal: bool,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let index = j::Index::of(doc, &self.completion());
        let changes = j::create_manual(doc, &index, selected, internal)?;
        self.commit_connections("Manual saddle jumper", changes)
    }

    /// Deletes the manual saddle jumpers of one side starting at the selected terminals.
    pub fn delete_manual_saddle_jumpers(
        &mut self,
        selected: &[seized_core::object::ObjectId],
        internal: bool,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = j::delete_manual(doc, selected, internal);
        if changes.is_empty() {
            return Err("The selected terminals start no manual saddle jumpers".into());
        }
        self.commit_connections("Delete manual saddle jumpers", changes)
    }
}

/// "Optimize distributed terminals" (TRM-020): what is kept, and the extent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptimizeDialog {
    pub options: seized_core::distributed::Optimize,
    /// The strips of the selected terminals, else all.
    pub selected_strips: bool,
    /// TRM-020: the part (number, variant) for ordinary, PE/PEN, N and SH terminals; an
    /// empty number gives none.
    pub parts: [(String, String); 4],
}

impl Default for OptimizeDialog {
    fn default() -> Self {
        OptimizeDialog {
            options: Default::default(),
            selected_strips: true,
            parts: Default::default(),
        }
    }
}

impl OptimizeDialog {
    fn chosen_parts(&self) -> seized_core::distributed::Parts {
        let part = |k: usize| {
            let (n, v) = &self.parts[k];
            (!n.trim().is_empty()).then(|| (n.trim().to_string(), v.trim().to_string()))
        };
        seized_core::distributed::Parts {
            ordinary: part(0),
            pe: part(1),
            n: part(2),
            sh: part(3),
        }
    }
}

impl AppState {
    /// Optimizes the distributed terminals of the dialog's extent (TRM-020) in one step.
    pub fn optimize_distributed(&mut self, d: &OptimizeDialog) -> Result<usize, String> {
        let selected = if d.selected_strips {
            self.selected_terminals()
        } else {
            Vec::new()
        };
        let parts = d.chosen_parts();
        let c = self.completion();
        let changes = if parts == Default::default() {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let strips = seized_core::distributed::strips_of(doc, &selected, &c);
            seized_core::distributed::optimize(doc, &strips, d.options, &c)
        } else {
            let central = self.parts_database()?.session.doc.clone();
            let doc = &self.session().ok_or("no project is open")?.doc;
            let strips = seized_core::distributed::strips_of(doc, &selected, &c);
            let (changes, messages) = seized_core::distributed::optimize_with_parts(
                doc, &central, &strips, d.options, &parts, &c,
            )?;
            for m in messages {
                self.report_error(m);
            }
            changes
        };
        let n = changes.len();
        self.commit_connections("Optimize distributed terminals", changes)?;
        Ok(n)
    }
}

/// The optimize dialog; true when it closes.
pub fn optimize_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut OptimizeDialog,
) -> bool {
    let o = &mut d.options;
    ui.checkbox(
        &mut o.keep_designations,
        i.tr("Keep existing terminal designations"),
    );
    ui.checkbox(
        &mut o.keep_point_designations,
        i.tr("Keep existing connection point designations"),
    );
    ui.add_enabled(
        o.keep_designations,
        egui::Checkbox::new(
            &mut o.keep_index,
            i.tr("Keep existing distributed terminal index"),
        ),
    );
    ui.checkbox(
        &mut o.combine,
        i.tr("Allow combining of terminals that are connected to each other"),
    );
    ui.add_enabled(
        o.combine,
        egui::Checkbox::new(&mut o.combine_pe, i.tr("Also PE terminals")),
    );
    // TRM-020: the parts the collected terminal functions take, per kind of terminal.
    egui::Grid::new("optimize_parts")
        .num_columns(3)
        .show(ui, |ui| {
            ui.label("");
            ui.strong(i.tr("Part number"));
            ui.strong(i.tr("Variant"));
            ui.end_row();
            for (k, kind) in [
                "Terminals",
                "PE/PEN terminals",
                "N terminals",
                "SH terminals",
            ]
            .iter()
            .enumerate()
            {
                let l = ui.label(i.tr(kind));
                ui.text_edit_singleline(&mut d.parts[k].0).labelled_by(l.id);
                ui.add(egui::TextEdit::singleline(&mut d.parts[k].1).desired_width(40.0))
                    .labelled_by(l.id);
                ui.end_row();
            }
        });
    ui.horizontal(|ui| {
        ui.radio_value(
            &mut d.selected_strips,
            true,
            i.tr("The strips of the selected terminals"),
        );
        ui.radio_value(&mut d.selected_strips, false, i.tr("All terminal strips"));
    });
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.optimize_distributed(d) {
            Ok(_) => true,
            Err(e) => {
                state.status = i.tr(&e).to_string();
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use crate::state::Dialog;
    use seized_core::symbol::VariantName;
    use seized_geom::pt;

    /// A project with page 1 and `n` terminals placed in a row: strip X1, designations 1…n.
    fn strip(
        s: &mut AppState,
        dir: &std::path::Path,
        n: usize,
    ) -> Vec<seized_core::object::ObjectId> {
        s.create_project(dir, "P").unwrap();
        s.create_page(
            "1",
            seized_core::page::PageType::SchematicMultiLine,
            "",
            "A1",
            "",
        )
        .unwrap();
        let page = s.open_pages()[0];
        (0..n)
            .map(|k| {
                s.place_symbol(
                    page,
                    pt(40.0 + 20.0 * k as f64, 200.0),
                    seized_core::symbol_starter::NAME,
                    23,
                    VariantName::A,
                )
                .unwrap()
            })
            .collect()
    }

    #[test]
    fn the_terminal_tab_and_the_colon_rule() {
        // TRM-026 acceptance: X1:5 typed as the displayed DT gives DT X1 and designation 5;
        // the Terminal tab writes level and main terminal.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let ids = strip(&mut s, tmp.path(), 2);
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            t::designation(doc.get(ids[1]).unwrap()),
            "2",
            "numbered on insertion"
        );
        s.open_component(ids[1]);
        let Some(Dialog::Component(mut d)) = s.dialog.take() else {
            panic!("properties");
        };
        assert_eq!(role(&d), Some(ReportRole::Terminal));
        d.displayed = "-X7:12".into();
        set(&mut d, t::LEVEL_KEY, "2".into());
        set(&mut d, function::MAIN_TERMINAL_KEY, "false".into());
        assert!(s.apply_component(&d).unwrap());
        let o = s.session().unwrap().doc.get(ids[1]).unwrap();
        assert_eq!(o.text(seized_core::identifier::Block::Device.key()), "X7");
        assert_eq!(t::designation(o), "12");
        assert_eq!(t::level(o), 2);
        assert!(!t::is_main(o));
    }

    #[test]
    fn multi_level_terminals_from_the_selection() {
        // TRM-007 acceptance through the commands: four terminals, two levels: two
        // two-level terminals; disconnected again, none.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let ids = strip(&mut s, tmp.path(), 4);
        let page = s.open_pages()[0];
        s.element_selection.page = Some(page);
        s.element_selection.ids = ids.iter().copied().collect();
        assert_eq!(s.selected_terminals().len(), 4);
        s.generate_multi_level(&ids, Some(2)).unwrap();
        let groups = |s: &AppState| {
            let doc = &s.session().unwrap().doc;
            t::strips(doc, &s.completion())
                .iter()
                .map(|x| t::multi_level(doc, x).len())
                .sum::<usize>()
        };
        assert_eq!(groups(&s), 2);
        s.disconnect_multi_level(&ids).unwrap();
        assert_eq!(groups(&s), 0);
    }

    #[test]
    fn the_designations_tab_is_stored() {
        // NUM-023: the Designations tab's formats and options reach online numbering.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let mut d = s.formats_dialog();
        d.protect_terminals = false;
        let terminals = d
            .designations
            .iter_mut()
            .find(|(k, _)| k == "terminals")
            .unwrap();
        terminals
            .1
            .format
            .elements
            .push(seized_core::numbering::Element::Separator { text: "T".into() });
        assert!(s.save_formats(&d).is_err(), "the counter comes last");
        let mut d = s.formats_dialog();
        d.protect_terminals = false;
        d.designations[0].1.enabled = false;
        s.save_formats(&d).unwrap();
        let online = seized_core::numbering::Online::from_settings(&s.settings);
        assert!(!online.protect_terminals);
        assert!(!online.designation_group("terminals").enabled);
        assert!(online.designation_group("pins").enabled);
    }

    #[test]
    fn jumper_settings_and_manual_jumpers_from_the_app() {
        // TRM-011, TRM-014: the Terminal data tab writes the saddle jumper option and a
        // closed switching jumper; TRM-012: a manual saddle jumper over the selection.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let ids = strip(&mut s, tmp.path(), 3);
        s.open_component(ids[0]);
        let Some(Dialog::Component(mut d)) = s.dialog.take() else {
            panic!("properties");
        };
        set(&mut d, j::OPTION_KEY, "3".into());
        set(&mut d, j::SWITCHING_EXTERNAL_KEY, "1".into());
        assert!(s.apply_component(&d).unwrap());
        let o = s.session().unwrap().doc.get(ids[0]).unwrap();
        assert_eq!(j::SaddleOption::of(o), j::SaddleOption::None);
        assert!(j::closed(o, false));
        s.manual_saddle_jumper(&[ids[0], ids[2]], true).unwrap();
        let doc = &s.session().unwrap().doc;
        let index = j::Index::of(doc, &s.completion());
        let m = j::manual(doc, &index);
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].to, Some(ids[2]));
        s.delete_manual_saddle_jumpers(&[ids[0]], true).unwrap();
        let doc = &s.session().unwrap().doc;
        assert!(j::manual(doc, &j::Index::of(doc, &s.completion())).is_empty());
        // TRM-027: the switching jumper shows among terminal 1's targets, as a jumper.
        s.update_connections(true).unwrap();
        let targets = s.point_targets(ids[0]);
        assert!(
            targets.iter().flatten().any(|(_, jumper)| *jumper),
            "{targets:?}"
        );
    }

    #[test]
    fn distributed_terminals_are_placed_and_optimized() {
        // TRM-024: placed in the distributed mode, a terminal is distributed and holds no
        // point designations; TRM-020: optimizing gives the strip's distributed terminals
        // designations and main terminals.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_page(
            "1",
            seized_core::page::PageType::SchematicMultiLine,
            "",
            "A1",
            "",
        )
        .unwrap();
        let page = s.open_pages()[0];
        s.placing_distributed = true;
        let ids: Vec<_> = (0..4)
            .map(|k| {
                s.place_symbol(
                    page,
                    pt(40.0 + 20.0 * k as f64, 200.0),
                    seized_core::symbol_starter::NAME,
                    23,
                    VariantName::A,
                )
                .unwrap()
            })
            .collect();
        let doc = &s.session().unwrap().doc;
        let o = doc.get(ids[0]).unwrap();
        assert!(seized_core::distributed::is_distributed(o));
        assert!(seized_core::distributed::first_designation(o).is_empty());
        s.element_selection.page = Some(page);
        s.element_selection.ids = ids.iter().copied().collect();
        s.optimize_distributed(&OptimizeDialog {
            options: seized_core::distributed::Optimize {
                keep_designations: false,
                keep_point_designations: false,
                keep_index: false,
                ..Default::default()
            },
            selected_strips: true,
            ..Default::default()
        })
        .unwrap();
        let doc = &s.session().unwrap().doc;
        let names: Vec<String> = ids
            .iter()
            .map(|id| t::designation(doc.get(*id).unwrap()).to_string())
            .collect();
        assert_eq!(names, ["1", "1", "2", "2"], "two-point terminals");
        assert!(t::is_main(doc.get(ids[0]).unwrap()));
        assert!(!t::is_main(doc.get(ids[1]).unwrap()));
        // TRM-017: the first refers to the second.
        let refs = seized_core::distributed::references(doc, doc.get(ids[0]).unwrap());
        assert_eq!(refs, [ids[1]]);
    }
}
