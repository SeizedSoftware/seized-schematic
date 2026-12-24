//! Wire fabrication machine settings in the application (T8.21, T14.10, ADR-0137, ADR-0241;
//! spec RTE-005, RTE-035…041, RPT-045): the scheme dialog with the tabs of its machine,
//! opened from the company settings and the export dialog, the format element chooser with
//! its preview, the terminations of the connection categories, and the removal list.

use std::path::Path;

use eframe::egui;
use seized_core::format::Choice;
use seized_core::layout_space;
use seized_core::props::class::PROJECT;
use seized_core::wirefab::{self as wf, Charset, DirPart, Machine, Scheme};
use seized_core::wirefab_machine as wm;

use crate::export3d_scheme_ui::{Chosen, property_menu, property_name};
use crate::i18n::I18n;
use crate::parts_editor::PartsEditor;
use crate::picker::FileKind;
use crate::state::AppState;
use crate::widgets::text_field;

/// The settings page that opens these settings.
pub const SETTINGS_PAGE: &str = "Company/Wire fabrication";
/// The settings page with the terminations of the connection categories (RTE-005).
pub const TERMINATIONS_PAGE: &str = "Project/Wire termination processing";

/// The tabs of the scheme dialog (RTE-035).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    General,
    Wires,
    Processing,
    Commands,
    Komax,
    Labeling,
    Settings,
}

impl Tab {
    /// The tabs of `machine` with their titles.
    pub fn of(machine: Machine) -> Vec<(Tab, &'static str)> {
        let mut tabs = vec![(Tab::General, "General")];
        match machine {
            Machine::CadCabel => tabs.push((Tab::Wires, "Wires")),
            Machine::KomaxZeta => tabs.push((Tab::Wires, "Single conductors")),
            _ => {}
        }
        match machine {
            Machine::Generic => {}
            Machine::KomaxZeta => tabs.push((Tab::Komax, "Wire termination processing")),
            _ => tabs.extend([
                (Tab::Processing, "Conductor termination processing"),
                (Tab::Commands, "Machine command"),
            ]),
        }
        if matches!(machine, Machine::RittalWt | Machine::KomaxZeta) {
            tabs.push((Tab::Labeling, "Labeling"));
        }
        tabs.push((Tab::Settings, "Settings"));
        tabs
    }
}

/// Which label text the format element chooser edits (RPT-045).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelTarget {
    /// Rittal WT: source, target, centre.
    Wt(usize),
    /// Komax: the start or end texts, by index.
    Start(usize),
    End(usize),
    Continuous,
    TubeStart(usize),
    TubeEnd(usize),
}

impl LabelTarget {
    /// The elements of the text in `l`.
    pub fn elements(self, l: &mut wm::Labeling) -> Option<&mut Vec<wm::Element>> {
        let end_text = |texts: &mut Vec<wm::EndText>, k: usize| {
            if texts.len() <= k {
                texts.resize_with(k + 1, Default::default);
            }
        };
        match self {
            LabelTarget::Wt(k) => l.wt.get_mut(k),
            LabelTarget::Start(k) => {
                end_text(&mut l.start, k);
                l.start.get_mut(k).map(|t| &mut t.elements)
            }
            LabelTarget::End(k) => {
                end_text(&mut l.end, k);
                l.end.get_mut(k).map(|t| &mut t.elements)
            }
            LabelTarget::Continuous => Some(&mut l.continuous_text),
            LabelTarget::TubeStart(k) => l.tube_start.get_mut(k),
            LabelTarget::TubeEnd(k) => l.tube_end.get_mut(k),
        }
    }
}

/// The scheme dialog (RTE-034, RTE-035).
pub struct MachineDialog {
    pub machine: Machine,
    pub chosen: Chosen<Scheme>,
    pub tab: Tab,
    /// The label text whose format elements are chosen.
    pub target: Option<LabelTarget>,
    /// Literal text for the chooser's text element.
    pub literal: String,
    pub error: Option<String>,
    /// The wire or Komax row a part is being chosen for.
    part_for: Option<(Tab, usize)>,
    chooser: Option<Box<PartsEditor>>,
}

/// What the scheme dialog asks the program for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// The terminations or wires of the routed connections are taken over.
    Update,
    ChoosePart(usize),
    /// The CadCabel spreadsheet of wire types and cable codes.
    ImportWires,
    Folder,
}

/// The removal list dialog (RTE-041).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RemovalDialog {
    pub path: String,
    pub only_deleted: bool,
    pub error: Option<String>,
}

/// The terminations of the connection categories (RTE-005): code and termination a row.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CategoriesDialog {
    pub rows: Vec<(i64, String)>,
    pub error: Option<String>,
}

/// The first thing wrong with the rows of `s`.
fn check(s: &Scheme) -> Result<(), String> {
    let komax = s.komax.iter().flat_map(|r| r.validate());
    let mut wrong = komax.chain(s.wires.iter().flat_map(|w| w.validate()));
    wrong.next().map_or(Ok(()), Err)
}

/// The schemes of `machine`, the shipped one shown.
pub fn schemes_of(state: &AppState, machine: Machine) -> Chosen<Scheme> {
    Chosen::new(state, &machine.group(), Scheme::shipped(machine)).labelled(machine.shipped_name())
}

impl AppState {
    /// What the project's settings say about its wires (RTE-005, RTE-040).
    pub fn wire_rules(&self) -> wf::Rules {
        wf::Rules {
            dual: wm::DualSleeves::from_key(&self.settings.text(wm::DUAL_SLEEVE_SETTING)),
            unit: seized_core::connection_data::project_cross_section_unit(&self.settings),
        }
    }

    /// Opens the scheme dialog of `machine` with scheme `name` (RTE-035).
    pub fn open_machine_dialog(&mut self, machine: Machine, name: &str) {
        let mut chosen = schemes_of(self, machine);
        let error = chosen.select(self, name).err();
        self.wirefab_ui.machine = Some(MachineDialog {
            machine,
            chosen,
            tab: Tab::General,
            target: None,
            literal: String::new(),
            error,
            part_for: None,
            chooser: None,
        });
    }

    /// The terminations a table may name (RTE-036): the program's, the company's own, and
    /// those of the project's terminations by category.
    fn terminations(&self) -> Vec<String> {
        let legacy = wm::Legacy::from_settings(&self.settings);
        let known = seized_core::wiring3d::Termination::ALL.iter();
        let mut all: Vec<String> = known.skip(1).map(|t| t.name().to_string()).collect();
        let own = legacy.own_types.into_iter().map(|(_, t)| t);
        let mapped = legacy.by_category.into_iter().map(|(_, t)| t);
        for t in own.chain(mapped).chain([legacy.default]) {
            if !t.is_empty() && !all.contains(&t) {
                all.push(t);
            }
        }
        all
    }

    /// Update of the open tab (RTE-037, RTE-038): rows for the terminations or wires of the
    /// routed connections that have none.
    pub fn update_machine_rows(&self, d: &mut MachineDialog) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let wires = wf::wires(doc, None, self.wire_rules(), &self.completion());
        let s = &mut d.chosen.values;
        if d.tab == Tab::Komax {
            let ends = wires
                .iter()
                .flat_map(|w| [w.termination_source.clone(), w.termination_target.clone()]);
            let terminations: std::collections::BTreeSet<String> =
                ends.filter(|t| !t.is_empty()).collect();
            let terminations: Vec<String> = terminations.into_iter().collect();
            wm::update_komax_rows(&mut s.komax, &terminations);
        } else {
            wm::update_wire_rows(&mut s.wires, &wires);
        }
        Ok(())
    }

    /// The removal list (RTE-041) written to `path`: the number of lines.
    pub fn export_removal_list(
        &mut self,
        path: &Path,
        only_deleted: bool,
    ) -> Result<usize, String> {
        if path.as_os_str().is_empty() {
            return Err("Choose the target file".into());
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        let current = wf::wires(doc, None, self.wire_rules(), &self.completion());
        let rows = wf::removal_list(doc, &current, only_deleted);
        let path = if path.extension().is_none() {
            path.with_extension("txt")
        } else {
            path.to_path_buf()
        };
        std::fs::write(&path, seized_io::wirefab::removal_list(&rows))
            .map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(rows.len())
    }

    /// Opens the terminations of the connection categories (RTE-005).
    pub fn open_category_terminations(&mut self) {
        let legacy = wm::Legacy::from_settings(&self.settings);
        let row = |(c, t): (String, String)| Some((c.parse().ok()?, t));
        self.wirefab_ui.categories = Some(CategoriesDialog {
            rows: legacy.by_category.into_iter().filter_map(row).collect(),
            error: None,
        });
    }

    /// Stores the terminations of the connection categories (RTE-005).
    pub fn save_category_terminations(&mut self, rows: &[(i64, String)]) -> Result<(), String> {
        let mut seen = std::collections::BTreeSet::new();
        if !rows.iter().all(|(c, _)| seen.insert(*c)) {
            return Err("Each connection category can have one row only".into());
        }
        let used = rows.iter().filter(|(_, t)| !t.trim().is_empty());
        let text: Vec<String> = used.map(|(c, t)| format!("{c}={}", t.trim())).collect();
        let value = seized_core::value::Value::Text(text.join(";"));
        self.set_setting(wm::CATEGORY_TERMINATIONS_SETTING, value)
    }
}

/// Reads the wire types and cable codes of the machine maker's spreadsheet (RTE-038) into
/// the rows of the same colour and cross-section, or adds rows: the first sheet's columns
/// are found by their headings.
pub fn import_wire_types(
    rows: &mut Vec<wm::WireRow>,
    table: &[Vec<String>],
) -> Result<usize, String> {
    let find = |row: &[String], heads: &[&str]| {
        row.iter().position(|c| {
            let c = c.trim().to_lowercase();
            heads.iter().any(|h| c.contains(h))
        })
    };
    let kind = |row: &[String]| find(row, &["wire type", "drahttyp", "leitungstyp"]);
    let code = |row: &[String]| find(row, &["cable code", "kabelcode", "leitungscode"]);
    let head = table
        .iter()
        .position(|r| kind(r).is_some() && code(r).is_some())
        .ok_or("The table has no columns named Wire type and Cable code")?;
    let columns = &table[head];
    let (kind, code) = (kind(columns), code(columns));
    let color = find(columns, &["colour", "color", "farbe"]);
    let section = find(columns, &["cross-section", "cross section", "querschnitt"]);
    let part = find(columns, &["part number", "artikelnummer"]);
    let mut taken = 0;
    for line in &table[head + 1..] {
        let cell = |k: Option<usize>| {
            let text = k.and_then(|k| line.get(k)).map_or("", |t| t.trim());
            text.to_string()
        };
        let read = wm::WireRow {
            part: cell(part),
            color: cell(color),
            cross_section: cell(section),
            wire_type: cell(kind),
            cable_code: cell(code),
            tube_text_size: 2,
            ..Default::default()
        };
        if read.wire_type.is_empty() && read.cable_code.is_empty() {
            continue;
        }
        taken += 1;
        let area = wm::parse_cross_section(&read.cross_section);
        let same = |r: &&mut wm::WireRow| {
            let by_part = !read.part.is_empty() && r.part == read.part;
            let by_data = area.is_some()
                && r.color.eq_ignore_ascii_case(&read.color)
                && wm::parse_cross_section(&r.cross_section) == area;
            by_part || by_data
        };
        let mut matched = false;
        for r in rows.iter_mut().filter(same) {
            r.wire_type.clone_from(&read.wire_type);
            r.cable_code.clone_from(&read.cable_code);
            matched = true;
        }
        if !matched {
            rows.push(read);
        }
    }
    Ok(taken)
}

fn swap<T>(v: &mut [T], k: usize, up: bool) {
    let other = if up { k.checked_sub(1) } else { Some(k + 1) };
    if let Some(o) = other.filter(|o| *o < v.len())
        && k < v.len()
    {
        v.swap(k, o);
    }
}

/// A cell of a table: a text field named `label`.
fn cell(ui: &mut egui::Ui, i: &I18n, label: &str, v: &mut String, width: f32) {
    ui.add(text_field(v, width)).accessible_name(i.tr(label));
}

/// A text cell with the values it may take behind a button.
fn choosing_cell(
    ui: &mut egui::Ui,
    i: &I18n,
    label: &str,
    v: &mut String,
    width: f32,
    values: &[String],
) {
    ui.horizontal(|ui| {
        cell(ui, i, label, v, width);
        ui.menu_button("⏷", |ui| {
            for t in values {
                if ui.button(i.tr(t)).clicked() {
                    v.clone_from(t);
                    ui.close();
                }
            }
        })
        .response
        .on_hover_text(i.tr(label));
    });
}

/// What the buttons at the end of a row do.
enum RowDo {
    Move(usize, bool),
    Delete(usize),
}

fn row_buttons(ui: &mut egui::Ui, i: &I18n, k: usize, todo: &mut Option<RowDo>) {
    ui.horizontal(|ui| {
        for (sign, tip, up) in [("⏶", "Move up", true), ("⏷", "Move down", false)] {
            if ui.small_button(sign).on_hover_text(i.tr(tip)).clicked() {
                *todo = Some(RowDo::Move(k, up));
            }
        }
        if ui.small_button(i.tr("Delete")).clicked() {
            *todo = Some(RowDo::Delete(k));
        }
    });
}

fn run_row<T>(rows: &mut Vec<T>, todo: Option<RowDo>) {
    match todo {
        Some(RowDo::Move(k, up)) => swap(rows, k, up),
        Some(RowDo::Delete(k)) if k < rows.len() => {
            rows.remove(k);
        }
        _ => {}
    }
}

fn heads(ui: &mut egui::Ui, i: &I18n, names: &[&str]) {
    for n in names {
        ui.strong(i.tr(n));
    }
    ui.end_row();
}

/// New and, where the project can fill the table, Update.
fn table_buttons<T: Default>(ui: &mut egui::Ui, i: &I18n, rows: &mut Vec<T>, update: bool) -> bool {
    ui.horizontal(|ui| {
        if ui.button(i.tr("New")).clicked() {
            rows.push(T::default());
        }
        update
            && ui
                .button(i.tr("Update"))
                .on_hover_text(i.tr("Take over what the routed connections have and no row names"))
                .clicked()
    })
    .inner
}

/// The General tab (RTE-035).
fn general_tab(
    ui: &mut egui::Ui,
    i: &I18n,
    vars: &seized_core::settings::PathVars,
    s: &mut Scheme,
) -> Option<Ask> {
    let komax = s.machine == Machine::KomaxZeta;
    let ask = folder_row(
        ui,
        i,
        vars,
        if komax {
            "Output directory"
        } else {
            "File path"
        },
        &mut s.path,
    )
    .then_some(Ask::Folder);
    let fixed = s.machine.fixed_file_name();
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("File name"));
        match fixed {
            Some(name) => ui
                .label(name)
                .on_hover_text(i.tr("The manufacturer fixes this name")),
            None => ui
                .add(text_field(&mut s.file_name, 200.0))
                .labelled_by(l.id),
        };
        if fixed.is_none() {
            ui.label(format!(".{}", s.machine.extension()));
        }
    });
    if s.machine == Machine::Generic {
        ui.horizontal(|ui| {
            ui.label(i.tr("Character set"));
            for (c, name) in [
                (Charset::Ansi, "ANSI (Windows)"),
                (Charset::Ascii, "ASCII (DOS)"),
                (Charset::Unicode, "Unicode"),
            ] {
                ui.radio_value(&mut s.charset, c, i.tr(name));
            }
        });
        if s.charset != Charset::Ansi {
            ui.label(i.tr("The program that reads the file must support this character set; otherwise keep ANSI."));
        }
    }
    if komax {
        ui.separator();
        subdirectories(ui, i, &mut s.subdirectories);
    }
    ask
}

/// A folder typed with path variables, or chosen: whether the choice is asked for.
pub(crate) fn folder_row(
    ui: &mut egui::Ui,
    i: &I18n,
    vars: &seized_core::settings::PathVars,
    label: &str,
    path: &mut String,
) -> bool {
    ui.horizontal(|ui| {
        let l = ui.label(i.tr(label));
        ui.add(text_field(path, 320.0)).labelled_by(l.id);
        crate::widgets::path_variable_menu(ui, i, vars, path);
        ui.button("…")
            .on_hover_text(i.tr("Choose a folder"))
            .clicked()
    })
    .inner
}

/// Komax's subdirectories: none, or the format their names come from (RTE-035).
fn subdirectories(ui: &mut egui::Ui, i: &I18n, parts: &mut Vec<DirPart>) {
    const CLASSES: [&str; 2] = [layout_space::CLASS, PROJECT];
    ui.horizontal(|ui| {
        ui.label(i.tr("Generate subdirectories"));
        if ui.radio(parts.is_empty(), i.tr("None")).clicked() {
            parts.clear();
        }
        if ui
            .radio(!parts.is_empty(), i.tr("From properties"))
            .clicked()
            && parts.is_empty()
        {
            parts.push(DirPart::Property(layout_space::NAME_KEY.into()));
        }
    });
    if parts.is_empty() {
        return;
    }
    let mut todo = None;
    egui::Grid::new("komax_subdirectories").show(ui, |ui| {
        for (k, p) in parts.iter_mut().enumerate() {
            match p {
                DirPart::Property(key) => {
                    ui.label(property_name(i, &CLASSES, key));
                }
                DirPart::Text(t) => cell(ui, i, "Text", t, 160.0),
                DirPart::Separator => {
                    ui.label(i.tr("Directory separator"));
                }
            }
            row_buttons(ui, i, k, &mut todo);
            ui.end_row();
        }
    });
    run_row(parts, todo);
    ui.horizontal(|ui| {
        if let Some(key) = property_menu(ui, i, i.tr("Add property"), &CLASSES) {
            parts.push(DirPart::Property(key));
        }
        if ui.button(i.tr("Add text")).clicked() {
            parts.push(DirPart::Text(" ".into()));
        }
        if ui.button(i.tr("Add directory separator")).clicked() {
            parts.push(DirPart::Separator);
        }
    });
    let shown: String = parts
        .iter()
        .map(|p| match p {
            DirPart::Property(key) => format!("<{}>", property_name(i, &CLASSES, key)),
            DirPart::Text(t) => t.clone(),
            DirPart::Separator => "/".into(),
        })
        .collect();
    ui.label(format!("{}: {shown}", i.tr("Preview")));
}

/// Conductor termination processing (RTE-036).
fn processing_tab(ui: &mut egui::Ui, i: &I18n, s: &mut Scheme, terminations: &[String]) {
    let mut named: Vec<String> = s.commands.iter().map(|c| c.processing.clone()).collect();
    named.retain(|n| !n.trim().is_empty());
    named.dedup();
    let mut todo = None;
    egui::Grid::new("wirefab_processing")
        .striped(true)
        .show(ui, |ui| {
            const HEADS: [&str; 3] = [
                "Wire termination processing",
                "Conductor termination processing single",
                "Conductor termination processing twin",
            ];
            heads(ui, i, &HEADS);
            for (k, r) in s.processing.iter_mut().enumerate() {
                choosing_cell(ui, i, HEADS[0], &mut r.termination, 150.0, terminations);
                choosing_cell(ui, i, HEADS[1], &mut r.single, 150.0, &named);
                choosing_cell(ui, i, HEADS[2], &mut r.twin, 150.0, &named);
                row_buttons(ui, i, k, &mut todo);
                ui.end_row();
            }
        });
    run_row(&mut s.processing, todo);
    table_buttons(ui, i, &mut s.processing, false);
}

/// Machine commands (RTE-036).
fn commands_tab(ui: &mut egui::Ui, i: &I18n, s: &mut Scheme) {
    let mut todo = None;
    egui::Grid::new("wirefab_commands")
        .striped(true)
        .show(ui, |ui| {
            const HEADS: [&str; 3] = [
                "Conductor termination processing",
                "To cross-section",
                "Machine command",
            ];
            heads(ui, i, &HEADS);
            for (k, r) in s.commands.iter_mut().enumerate() {
                cell(ui, i, HEADS[0], &mut r.processing, 180.0);
                ui.add(
                    egui::DragValue::new(&mut r.to_cross_section)
                        .range(0.0..=500.0)
                        .suffix(" mm²"),
                );
                cell(ui, i, HEADS[2], &mut r.command, 260.0);
                row_buttons(ui, i, k, &mut todo);
                ui.end_row();
            }
        });
    run_row(&mut s.commands, todo);
    table_buttons(ui, i, &mut s.commands, false);
}

/// Komax wire termination processing (RTE-037).
fn komax_tab(ui: &mut egui::Ui, i: &I18n, s: &mut Scheme, terminations: &[String]) -> Option<Ask> {
    use wm::KomaxCommand as C;
    let mut ask = None;
    let mut todo = None;
    egui::Grid::new("komax_rows").striped(true).show(ui, |ui| {
        const HEADS: [&str; 10] = [
            "Wire termination processing",
            "Part number",
            "Machine command",
            "To connection cross-section",
            "TerminalKey",
            "Stripping length",
            "Pull-off length",
            "Compaction length",
            "Tinning length",
            "Twist",
        ];
        heads(ui, i, &HEADS);
        for (k, r) in s.komax.iter_mut().enumerate() {
            choosing_cell(ui, i, HEADS[0], &mut r.termination, 130.0, terminations);
            ui.horizontal(|ui| {
                cell(ui, i, HEADS[1], &mut r.part, 110.0);
                if ui
                    .button("…")
                    .on_hover_text(i.tr("Part selection"))
                    .clicked()
                {
                    ask = Some(Ask::ChoosePart(k));
                }
            });
            crate::widgets::choice(ui, ("komax_command", k), i.tr(r.command.label()), |ui| {
                for c in C::ALL {
                    ui.selectable_value(&mut r.command, c, i.tr(c.label()));
                }
            });
            let command = r.command;
            cell(ui, i, HEADS[3], &mut r.to_cross_section, 60.0);
            for (n, v, of) in [
                (4, &mut r.terminal_key, C::Crimp),
                (5, &mut r.stripping, C::Strip),
                (6, &mut r.pulloff, C::Strip),
                (7, &mut r.compaction, C::Compact),
                (8, &mut r.tinning, C::Tin),
            ] {
                ui.add_enabled(command == of, text_field(v, 60.0))
                    .accessible_name(i.tr(HEADS[n]));
            }
            ui.add_enabled(
                matches!(command, C::Crimp | C::Tin),
                egui::Checkbox::without_text(&mut r.twist),
            )
            .on_hover_text(i.tr(HEADS[9]));
            row_buttons(ui, i, k, &mut todo);
            ui.end_row();
        }
    });
    run_row(&mut s.komax, todo);
    if table_buttons(ui, i, &mut s.komax, true) {
        ask = Some(Ask::Update);
    }
    for (k, r) in s.komax.iter().enumerate() {
        for m in r.validate() {
            let text = format!("{} {}: {}", i.tr("Row"), k + 1, i.tr(&m));
            ui.colored_label(ui.visuals().warn_fg_color, text);
        }
    }
    ask
}

/// CadCabel wires and Komax single conductors (RTE-038).
fn wires_tab(ui: &mut egui::Ui, i: &I18n, s: &mut Scheme) -> Option<Ask> {
    let cadcabel = s.machine == Machine::CadCabel;
    let mut ask = None;
    let mut todo = None;
    const OWN: [&str; 3] = ["Part number", "Colour", "Cross-section"];
    const CABEL: [&str; 2] = ["CadCabel wire type", "CadCabel cable code"];
    const KOMAX: [&str; 5] = [
        "WireKey",
        "Labeling FontKey",
        "Marker tube TubeKey",
        "Marker tube layout",
        "Marker tube text size",
    ];
    egui::Grid::new("wirefab_wires")
        .striped(true)
        .show(ui, |ui| {
            let mut names = OWN.to_vec();
            names.extend(if cadcabel { &CABEL[..] } else { &KOMAX[..] });
            heads(ui, i, &names);
            for (k, r) in s.wires.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    cell(ui, i, OWN[0], &mut r.part, 130.0);
                    if ui
                        .button("…")
                        .on_hover_text(i.tr("Part selection"))
                        .clicked()
                    {
                        ask = Some(Ask::ChoosePart(k));
                    }
                });
                cell(ui, i, OWN[1], &mut r.color, 60.0);
                cell(ui, i, OWN[2], &mut r.cross_section, 70.0);
                if cadcabel {
                    cell(ui, i, CABEL[0], &mut r.wire_type, 130.0);
                    cell(ui, i, CABEL[1], &mut r.cable_code, 130.0);
                } else {
                    let keys = [
                        &mut r.wire_key,
                        &mut r.font_key,
                        &mut r.tube_key,
                        &mut r.layout,
                    ];
                    for (name, v) in KOMAX.iter().zip(keys) {
                        cell(ui, i, name, v, 100.0);
                    }
                    ui.add(egui::DragValue::new(&mut r.tube_text_size).range(1..=10));
                }
                row_buttons(ui, i, k, &mut todo);
                ui.end_row();
            }
        });
    run_row(&mut s.wires, todo);
    ui.horizontal(|ui| {
        if table_buttons(ui, i, &mut s.wires, true) {
            ask = Some(Ask::Update);
        }
        if cadcabel
            && ui
                .button(i.tr("Import wire types…"))
                .on_hover_text(
                    i.tr("Read wire types and cable codes from the machine maker's spreadsheet"),
                )
                .clicked()
        {
            ask = Some(Ask::ImportWires);
        }
    });
    for (k, r) in s.wires.iter().enumerate() {
        for m in r.validate() {
            let text = format!("{} {}: {}", i.tr("Row"), k + 1, i.tr(&m));
            ui.colored_label(ui.visuals().warn_fg_color, text);
        }
    }
    ask
}

/// The Labeling tab (RTE-039): the texts, each formatted in the format element chooser.
fn labeling_tab(ui: &mut egui::Ui, i: &I18n, s: &mut Scheme, target: &mut Option<LabelTarget>) {
    let l = &mut s.labeling;
    let mut text = |ui: &mut egui::Ui, l: &mut wm::Labeling, name: &str, t: LabelTarget| {
        ui.label(name);
        let shown = t.elements(l).map_or(String::new(), |e| wm::preview(e));
        ui.add_sized(
            [260.0, ui.spacing().interact_size.y],
            egui::Label::new(shown).truncate(),
        );
        let tip = format!("{}: {name}", i.tr("Format elements"));
        if ui
            .button("…")
            .on_hover_text(&tip)
            .accessible_name(&tip)
            .clicked()
        {
            *target = Some(t);
        }
    };
    if s.machine == Machine::RittalWt {
        egui::Grid::new("wt_labels").show(ui, |ui| {
            for (k, name) in ["Source", "Target", "Center"].into_iter().enumerate() {
                let name = format!("{} {}", i.tr("Print text"), i.tr(name));
                text(ui, l, &name, LabelTarget::Wt(k));
                ui.end_row();
            }
        });
    } else {
        ui.strong(i.tr("Single conductor"));
        ui.checkbox(&mut l.print, i.tr("Print labeling"));
        for texts in [&mut l.start, &mut l.end] {
            texts.resize_with(3, Default::default);
        }
        egui::Grid::new("komax_labels").show(ui, |ui| {
            for (at_end, end) in [(false, "Connection start"), (true, "Connection end")] {
                for k in 0..3 {
                    let name = format!("{}: {} {}", i.tr(end), i.tr("Text"), k + 1);
                    let t = if at_end {
                        LabelTarget::End(k)
                    } else {
                        LabelTarget::Start(k)
                    };
                    text(ui, l, &name, t);
                    let d = ui.label(i.tr("Distance"));
                    let texts = if at_end { &mut l.end } else { &mut l.start };
                    ui.add(text_field(&mut texts[k].distance, 70.0))
                        .labelled_by(d.id);
                    ui.end_row();
                }
            }
        });
        ui.checkbox(&mut l.continuous, i.tr("Print continuous text"));
        egui::Grid::new("komax_continuous").show(ui, |ui| {
            text(ui, l, i.tr("Continuous text"), LabelTarget::Continuous);
            ui.end_row();
            for (name, v) in [
                ("Text spacing", &mut l.spacing),
                ("From connection length", &mut l.from_length),
            ] {
                let n = ui.label(i.tr(name));
                ui.add(text_field(v, 70.0)).labelled_by(n.id);
                ui.end_row();
            }
            ui.label(i.tr("Maximum number of characters"));
            ui.add(egui::DragValue::new(&mut l.max_continuous).range(1..=100));
            ui.end_row();
        });
        ui.separator();
        ui.strong(i.tr("Marker tube"));
        ui.checkbox(&mut l.tubes, i.tr("Print and push on"));
        egui::Grid::new("komax_tubes").show(ui, |ui| {
            for (at_end, end) in [(false, "Connection start"), (true, "Connection end")] {
                for k in 0..2 {
                    let name = format!("{}: {} {}", i.tr(end), i.tr("Text line"), k + 1);
                    let t = if at_end {
                        LabelTarget::TubeEnd(k)
                    } else {
                        LabelTarget::TubeStart(k)
                    };
                    text(ui, l, &name, t);
                    ui.end_row();
                }
            }
            let n = ui.label(i.tr("Hose length"));
            ui.add(text_field(&mut l.hose_length, 70.0))
                .labelled_by(n.id);
            ui.end_row();
        });
        ui.separator();
        ui.strong(i.tr("General"));
        direction_texts(ui, i, &mut s.direction_texts);
        ui.checkbox(&mut l.invert, i.tr("Invert rotation of text"));
    }
    ui.horizontal(|ui| {
        ui.label(i.tr("Maximum number of characters per text"));
        ui.add(egui::DragValue::new(&mut l.max_characters).range(1..=100));
    });
}

/// The texts for the routing directions (RTE-040); empty ones are the program's own.
fn direction_texts(ui: &mut egui::Ui, i: &I18n, texts: &mut [String; 4]) {
    ui.label(i.tr("Routing directions")).on_hover_text(
        i.tr("An empty field takes the program's text in the language chosen for the export"),
    );
    ui.horizontal(|ui| {
        for (name, v) in ["Up", "Down", "Left", "Right"].into_iter().zip(texts) {
            let l = ui.label(i.tr(name));
            ui.add(text_field(v, 90.0)).labelled_by(l.id);
        }
    });
}

/// A limit that may be missing: a checkbox and, when set, the value.
fn limit(ui: &mut egui::Ui, i: &I18n, name: &str, v: &mut Option<f64>, start: f64, unit: &str) {
    let mut on = v.is_some();
    if ui.checkbox(&mut on, i.tr(name)).changed() {
        *v = on.then_some(start);
    }
    match v {
        Some(x) => ui.add(egui::DragValue::new(x).range(0.0..=1e6).suffix(unit)),
        None => ui.label("–"),
    };
    ui.end_row();
}

/// The Settings tab (RTE-040): the machine's limits, texts and the generic list's option.
fn settings_tab(ui: &mut egui::Ui, i: &I18n, s: &mut Scheme) {
    let machine = s.machine;
    let start = machine.limits();
    egui::Grid::new("wirefab_limits").show(ui, |ui| {
        let l = &mut s.limits;
        for (name, v) in [
            ("Minimum connection length", &mut l.min_length),
            ("Maximum connection length", &mut l.max_length),
        ] {
            ui.label(i.tr(name));
            ui.add(egui::DragValue::new(v).range(0.0..=1e7).suffix(" mm"));
            ui.end_row();
        }
        limit(
            ui,
            i,
            "Minimum cross-section",
            &mut l.min_cross_section,
            0.5,
            " mm²",
        );
        let most = start.max_cross_section.unwrap_or(6.0);
        limit(
            ui,
            i,
            "Maximum cross-section",
            &mut l.max_cross_section,
            most,
            " mm²",
        );
        if matches!(machine, Machine::Generic | Machine::CadCabel) {
            let mut wires = l.max_wires_per_bundle.map(f64::from);
            let most = start.max_wires_per_bundle.map_or(32.0, f64::from);
            limit(ui, i, "Maximum wires per bundle", &mut wires, most, "");
            l.max_wires_per_bundle = wires.map(|w| w.round() as u32);
            let total = start.max_total_cross_section.unwrap_or(80.0);
            let v = &mut l.max_total_cross_section;
            limit(ui, i, "Maximum total cross-section", v, total, " mm²");
        }
        if matches!(
            machine,
            Machine::Generic
                | Machine::CadCabel
                | Machine::MetznerTriathlon
                | Machine::SteinhauerPwa
        ) {
            let v = &mut s.continuous_from;
            limit(ui, i, "Continuous text from wire length", v, 500.0, " mm");
        }
    });
    if machine != Machine::KomaxZeta {
        direction_texts(ui, i, &mut s.direction_texts);
    }
    if machine == Machine::Generic {
        ui.checkbox(
            &mut s.keep_awg,
            i.tr("Do not convert connection cross-section into mm²"),
        );
    }
}

/// The format element chooser (RPT-045): available and selected elements and the preview.
fn elements_window(d: &mut MachineDialog, i: &I18n, ctx: &egui::Context) {
    let Some(target) = d.target else { return };
    let mut open = true;
    let mut done = false;
    let literal = &mut d.literal;
    let Some(elements) = target.elements(&mut d.chosen.values.labeling) else {
        d.target = None;
        return;
    };
    egui::Window::new(i.tr("Format elements"))
        .id(egui::Id::unique("wirefab_format"))
        .open(&mut open)
        .show(ctx, |ui| {
            let mut todo = None;
            ui.columns(2, |cols| {
                cols[0].strong(i.tr("Available format elements"));
                for e in wm::Element::AVAILABLE {
                    if cols[0].button(i.tr(&e.label())).clicked() {
                        elements.push(e);
                    }
                }
                cols[0].horizontal(|ui| {
                    cell(ui, i, "Text", literal, 90.0);
                    if ui.button(i.tr("Add text")).clicked() && !literal.is_empty() {
                        elements.push(wm::Element::Text(std::mem::take(literal)));
                    }
                });
                cols[1].strong(i.tr("Selected format elements"));
                for (k, e) in elements.iter().enumerate() {
                    cols[1].horizontal(|ui| {
                        ui.label(i.tr(&e.label()));
                        row_buttons(ui, i, k, &mut todo);
                    });
                }
            });
            run_row(elements, todo);
            ui.label(format!("{}: {}", i.tr("Preview"), wm::preview(elements)));
            done = ui.button(i.tr("Close")).clicked();
        });
    if !open || done {
        d.target = None;
    }
}

/// The scheme dialog and what it opens.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.wirefab_ui.machine.take() else {
        return;
    };
    let i = state.i18n.clone();
    let vars = state.project_path_vars();
    let terminations = state.terminations();
    let mut open = true;
    let mut close = false;
    let mut ask = None;
    egui::Window::new(format!(
        "{}: {}",
        i.tr("Wire fabrication"),
        i.tr(d.machine.label())
    ))
    .id(egui::Id::unique("wirefab_machine"))
    .default_size([820.0, 480.0])
    .open(&mut open)
    .show(ctx, |ui| {
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Machine"));
            let mut machine = d.machine;
            crate::widgets::choice(ui, "wirefab_machine_kind", i.tr(machine.label()), |ui| {
                for m in Machine::ALL {
                    ui.selectable_value(&mut machine, m, i.tr(m.label()));
                }
            })
            .labelled_by(l.id);
            if machine != d.machine {
                d.machine = machine;
                d.chosen = schemes_of(state, machine);
                d.tab = Tab::General;
                d.target = None;
            }
        });
        match d.chosen.bar_checked(ui, &i, state, check) {
            Ok(()) => {}
            Err(e) => d.error = Some(e),
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            for (t, name) in Tab::of(d.machine) {
                if ui.selectable_label(d.tab == t, i.tr(name)).clicked() {
                    d.tab = t;
                    d.error = None;
                }
            }
        });
        ui.separator();
        let s = &mut d.chosen.values;
        // Beside the content, not over the buttons below a wide table.
        ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
        egui::ScrollArea::both().max_height(360.0).show(ui, |ui| {
            ask = match d.tab {
                Tab::General => general_tab(ui, &i, &vars, s),
                Tab::Wires => wires_tab(ui, &i, s),
                Tab::Komax => komax_tab(ui, &i, s, &terminations),
                Tab::Processing => {
                    processing_tab(ui, &i, s, &terminations);
                    None
                }
                Tab::Commands => {
                    commands_tab(ui, &i, s);
                    None
                }
                Tab::Labeling => {
                    labeling_tab(ui, &i, s, &mut d.target);
                    None
                }
                Tab::Settings => {
                    settings_tab(ui, &i, s);
                    None
                }
            };
        });
        if let Some(e) = &d.error {
            ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
        }
        ui.separator();
        close = ui.button(i.tr("Close")).clicked();
    });
    if let Some(a) = ask {
        d.error = state.run_machine_ask(&mut d, a).err();
    }
    let part =
        crate::parts_editor::choose_part(state, ctx, &i, "wirefab_part_chooser", &mut d.chooser);
    if let (Some((number, variant)), Some((tab, k))) = (part, d.part_for) {
        state.take_wire_part(&mut d, tab, k, &number, &variant);
    }
    elements_window(&mut d, &i, ctx);
    if open && !close {
        state.wirefab_ui.machine = Some(d);
    }
}

impl AppState {
    fn run_machine_ask(&mut self, d: &mut MachineDialog, ask: Ask) -> Result<(), String> {
        match ask {
            Ask::Update => self.update_machine_rows(d),
            Ask::ChoosePart(k) => {
                self.parts_database()?;
                d.part_for = Some((d.tab, k));
                d.chooser = Some(Box::new(PartsEditor::chooser()));
                Ok(())
            }
            Ask::ImportWires => {
                let Some(file) = self.picker.open_file(&self.projects_dir, FileKind::Table) else {
                    return Ok(());
                };
                let sheets = seized_io::config_table::read_table(&file, ';')?;
                let table = sheets.first().ok_or("The table is empty")?;
                let n = import_wire_types(&mut d.chosen.values.wires, &table.rows)?;
                self.status = format!("{n} {}", self.i18n.tr("wire types imported"));
                Ok(())
            }
            Ask::Folder => {
                let vars = self.project_path_vars();
                let start = vars.expand_reference(&d.chosen.values.path);
                if let Some(folder) = self.picker.pick_folder(Path::new(&start)) {
                    d.chosen.values.path = folder.display().to_string();
                }
                Ok(())
            }
        }
    }

    /// The part chosen for row `k` of a table (RTE-037, RTE-038): on a wire it fills colour
    /// and cross-section.
    pub(crate) fn take_wire_part(
        &self,
        d: &mut MachineDialog,
        tab: Tab,
        k: usize,
        number: &str,
        variant: &str,
    ) {
        let s = &mut d.chosen.values;
        if tab == Tab::Komax {
            if let Some(r) = s.komax.get_mut(k) {
                r.part = number.into();
            }
            return;
        }
        let docs = [
            self.parts.as_ref().map(|p| &p.session.doc),
            self.session().map(|s| &s.doc),
        ];
        let part = docs.into_iter().flatten().find_map(|doc| {
            seized_core::parts::find(doc, number, variant)
                .or_else(|| seized_core::part_reference::stored(doc, number, variant))
        });
        match (part, s.wires.get_mut(k)) {
            (Some(p), Some(r)) => r.choose_part(p, number),
            (None, Some(r)) => r.part = number.into(),
            _ => {}
        }
    }
}

/// The removal list dialog (RTE-041).
pub fn removal_window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.wirefab_ui.removal.take() else {
        return;
    };
    let i = state.i18n.clone();
    let (mut answer, mut choose) = (None, false);
    egui::Window::new(i.tr("Removal list"))
        .id(egui::Id::unique("wirefab_removal"))
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Target file"));
                ui.add(text_field(&mut d.path, 340.0)).labelled_by(l.id);
                choose = ui
                    .button("…")
                    .on_hover_text(i.tr("Choose the target file"))
                    .clicked();
            });
            ui.checkbox(&mut d.only_deleted, i.tr("Only deleted connections"))
                .on_hover_text(
                    i.tr("Leaves out connections that only changed their length after the export"),
                );
            if let Some(e) = &d.error {
                ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
            }
            answer = crate::app::ok_cancel(ui, &i, "OK");
        });
    if choose {
        let name = i.tr("Removal list");
        let kind = FileKind::TextTable;
        if let Some(f) = state.picker.save_file(&state.projects_dir, name, kind) {
            d.path = f.display().to_string();
        }
    }
    match answer {
        Some(false) => return,
        Some(true) => {
            let path = d.path.trim().to_string();
            match state.export_removal_list(Path::new(&path), d.only_deleted) {
                Ok(n) => {
                    let text = i.tr("connections in the removal list");
                    state.status = format!("{n} {text}");
                    return;
                }
                Err(e) => d.error = Some(e),
            }
        }
        None => {}
    }
    state.wirefab_ui.removal = Some(d);
}

/// The connection categories of the parts database: code and name (RTE-005).
fn categories() -> Vec<(i64, String)> {
    use seized_core::props::{Editor, PropertyRegistry};
    let class = seized_core::part_data::POINT_CLASS;
    match PropertyRegistry::shared()
        .get(class, wm::POINT_CATEGORY_KEY)
        .map(|d| &d.editor)
    {
        Some(Editor::Choice(list)) => list
            .iter()
            .filter_map(|(v, name)| Some((v.as_int()?, name.to_string())))
            .collect(),
        _ => Vec::new(),
    }
}

/// The dialog with the terminations of the connection categories (RTE-005), the categories
/// those of the parts database.
pub fn categories_window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.wirefab_ui.categories.take() else {
        return;
    };
    let i = state.i18n.clone();
    let known = categories();
    let name = |code: i64| {
        let found = known.iter().find(|(c, _)| *c == code);
        found.map_or_else(|| code.to_string(), |(_, n)| i.tr(n).to_string())
    };
    let terminations = state.terminations();
    let mut answer = None;
    egui::Window::new(i.tr("Termination by connection category"))
        .id(egui::Id::unique("wirefab_categories"))
        .default_width(460.0)
        .show(ctx, |ui| {
            let mut todo = None;
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .show(ui, |ui| {
                    egui::Grid::new("category_terminations").show(ui, |ui| {
                        const HEADS: [&str; 2] =
                            ["Connection category", "Wire termination processing"];
                        heads(ui, &i, &HEADS);
                        for (k, (code, t)) in d.rows.iter_mut().enumerate() {
                            crate::widgets::choice(ui, ("category", k), &name(*code), |ui| {
                                for (c, n) in &known {
                                    ui.selectable_value(code, *c, i.tr(n));
                                }
                            });
                            choosing_cell(ui, &i, HEADS[1], t, 170.0, &terminations);
                            row_buttons(ui, &i, k, &mut todo);
                            ui.end_row();
                        }
                    });
                });
            run_row(&mut d.rows, todo);
            if ui.button(i.tr("New")).clicked() {
                let free = known.iter().map(|(c, _)| *c).skip(1);
                let used: Vec<i64> = d.rows.iter().map(|(c, _)| *c).collect();
                let next = free.into_iter().find(|c| !used.contains(c));
                d.rows.push((next.unwrap_or(0), String::new()));
            }
            if let Some(e) = &d.error {
                ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
            }
            answer = crate::app::ok_cancel(ui, &i, "OK");
        });
    match answer {
        Some(false) => return,
        Some(true) => match state.save_category_terminations(&d.rows) {
            Ok(()) => return,
            Err(e) => d.error = Some(e),
        },
        None => {}
    }
    state.wirefab_ui.categories = Some(d);
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::command::Change;

    fn line(cells: &[&str]) -> Vec<String> {
        cells.iter().map(|c| c.to_string()).collect()
    }

    #[test]
    fn wire_types_come_from_the_machine_makers_table() {
        // RTE-038: rows of the same colour and cross-section, whatever its unit, take the
        // codes; wires the scheme lacks come as rows of their own.
        let row = |color: &str, cs: &str| wm::WireRow {
            color: color.into(),
            cross_section: cs.into(),
            ..Default::default()
        };
        let mut rows = vec![row("BK", "1.5"), row("RD", "1.5")];
        let table = [
            line(&["Wires of the machine"]),
            line(&["Farbe", "Querschnitt", "Drahttyp", "Kabelcode"]),
            line(&["bk", "1,5 mm²", "H07V-K", "C-15"]),
            line(&["BU", "2.5", "H07V-K", "C-25"]),
            line(&["", "", "", ""]),
        ];
        assert_eq!(import_wire_types(&mut rows, &table), Ok(2));
        let of = |r: &wm::WireRow| (r.color.clone(), r.cable_code.clone());
        assert_eq!(of(&rows[0]), ("BK".into(), "C-15".into()));
        assert_eq!(of(&rows[1]), ("RD".into(), String::new()));
        assert_eq!(of(&rows[2]), ("BU".into(), "C-25".into()));
        assert!(import_wire_types(&mut rows, &table[..1]).is_err());
    }

    #[test]
    fn rows_come_from_the_routed_wires_and_deleted_ones_are_listed() {
        // RTE-037, RTE-038, RTE-041 through the application.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, _, k) = crate::routing3d_ui::routing_tests::wired(tmp.path());
        s.route_3d(Some(&[k])).unwrap();
        s.open_machine_dialog(Machine::KomaxZeta, "");
        let mut d = s.wirefab_ui.machine.take().unwrap();
        d.tab = Tab::Wires;
        s.update_machine_rows(&mut d).unwrap();
        s.update_machine_rows(&mut d).unwrap();
        assert_eq!(d.chosen.values.wires.len(), 1, "each wire once");
        s.take_wire_part(&mut d, Tab::Wires, 0, "NOWHERE", "");
        assert_eq!(d.chosen.values.wires[0].part, "NOWHERE");
        // RTE-037 AC: a pull-off longer than the stripping cannot be stored.
        d.chosen.values.komax.push(wm::KomaxRow {
            command: wm::KomaxCommand::Strip,
            stripping: "5".into(),
            pulloff: "6".into(),
            ..Default::default()
        });
        assert!(check(&d.chosen.values).unwrap_err().contains("smaller"));
        s.export_wire_fabrication(&crate::wirefab_ui::WireExport {
            machine: Machine::Generic,
            scheme: String::new(),
            directory: Some(tmp.path().join("out")),
            file_name: None,
            reexport: false,
            only: None,
            language: None,
        })
        .unwrap();
        let session = &mut s.project.as_mut().unwrap().session;
        session
            .commit_system("delete", vec![Change::Remove(k)])
            .unwrap();
        let n = s.export_removal_list(&tmp.path().join("removed"), true);
        assert_eq!(n, Ok(1));
        let bytes = std::fs::read(tmp.path().join("removed.txt")).unwrap();
        assert_eq!(&bytes[..2], &[0xFF, 0xFE]);
    }

    #[test]
    fn categories_of_the_parts_database_have_terminations() {
        // RTE-005: chosen by name, stored by code, one row each.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, _, _) = crate::routing3d_ui::routing_tests::wired(tmp.path());
        let screw = categories().into_iter().find(|(_, n)| n == "Screw");
        let screw = screw.expect("the list of the parts database").0;
        s.save_category_terminations(&[(screw, "Crimp".into()), (9, " ".into())])
            .unwrap();
        s.open_category_terminations();
        let rows = &s.wirefab_ui.categories.as_ref().unwrap().rows;
        assert_eq!(*rows, [(screw, "Crimp".to_string())]);
        let twice = [(screw, "Crimp".into()), (screw, "Tin".into())];
        assert!(s.save_category_terminations(&twice).is_err());
    }
}
