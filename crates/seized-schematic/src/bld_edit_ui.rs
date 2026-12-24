//! The working section of the project generator's authoring area (spec BLD-004…022): the
//! library's settings and versions, and the variables, macros, elements, layout space and
//! script of a typical, edited in place. Every change is stored when it is made. The
//! sections edit a copy of the typical with the functions of `seized_core::bld_*`; what
//! reaches beyond the typical (a variable renamed in its containers, a file to choose) is a
//! [`Request`] run after drawing.

use std::collections::BTreeSet;

use eframe::egui;
use seized_core::bld::{Library, Typical, TypicalKind, Unit, duplicate_rows, move_rows};
use seized_core::bld_groups;
use seized_core::bld_layout as layout;
use seized_core::bld_refs::{self, Place, Use};
use seized_core::bld_rules::{self, Binding, Direction, Position, Status, Structure};
use seized_core::bld_typicals::{self, Instancing, MacroKind};
use seized_core::bld_vars::{self, VarType, Variable};
use seized_core::identifier::Block;

use crate::bld_area_ui::{Nav, Request};
use crate::bld_formula_ui::{self as formula, Readable};
use crate::i18n::I18n;
use crate::state::AppState;

/// What the working section remembers between frames, for one typical.
#[derive(Debug, Clone, Default)]
pub struct EditUi {
    vars: Picked,
    macros: Picked,
    elements: Picked,
    /// The macros' structure identifiers as one table (BLD-012).
    structure_view: bool,
    parameter: String,
    language: String,
    pub(crate) ask: Option<Ask>,
}

impl EditUi {
    /// Nothing is chosen in the lists any more: their rows changed.
    pub(crate) fn forget_rows(&mut self) {
        for p in [&mut self.vars, &mut self.macros, &mut self.elements] {
            p.rows.clear();
        }
    }
}

/// The rows chosen in a list, and the position its Move takes.
#[derive(Debug, Clone, Default)]
struct Picked {
    rows: BTreeSet<usize>,
    to: String,
    /// The name New gives.
    name: String,
}

impl Picked {
    fn list(&self) -> Vec<usize> {
        self.rows.iter().copied().collect()
    }

    /// The one row whose details are shown.
    fn one(&self, len: usize) -> Option<usize> {
        match (self.rows.len(), self.rows.first()) {
            (1, Some(k)) if *k < len => Some(*k),
            _ => None,
        }
    }

    /// A row's name: a click chooses it alone, Ctrl and a click adds or removes it.
    fn row(&mut self, ui: &mut egui::Ui, k: usize, text: impl Into<egui::WidgetText>) {
        let r = ui.selectable_label(self.rows.contains(&k), text.into());
        if r.clicked() {
            if ui.input(|x| x.modifiers.command) {
                if !self.rows.remove(&k) {
                    self.rows.insert(k);
                }
            } else {
                self.rows = BTreeSet::from([k]);
            }
        }
    }
}

/// A question or choice shown over the generator window.
#[derive(Debug, Clone)]
pub(crate) enum Ask {
    /// Something is deleted once confirmed; the lines say what else is concerned.
    Delete {
        what: Doomed,
        lines: Vec<String>,
        /// What is typed to confirm it: a library's exact name (BLD-003).
        typed: String,
    },
    /// A macro to add, or to put in place of one.
    Macro {
        choice: Box<crate::macro_choice_ui::MacroChoice>,
        replace: Option<usize>,
    },
    Elements {
        find: String,
        picked: Vec<String>,
    },
    /// The function definitions of a mounting rail.
    Rail {
        rail: String,
        find: String,
        picked: Vec<String>,
    },
    /// A text to read: where something is used, a script's source.
    Show {
        title: String,
        text: String,
    },
}

impl Ask {
    fn window_id(&self) -> &'static str {
        match self {
            Ask::Delete { .. } => "generator_delete",
            Ask::Macro { .. } => "generator_macro_choice",
            Ask::Elements { .. } => "generator_add_elements",
            Ask::Rail { .. } => "generator_rail",
            Ask::Show { .. } => "generator_show",
        }
    }

    pub(crate) fn delete(what: Doomed, lines: Vec<String>) -> Ask {
        Ask::Delete {
            what,
            lines,
            typed: String::new(),
        }
    }
}

/// What [`Ask::Delete`] deletes.
#[derive(Debug, Clone)]
pub(crate) enum Doomed {
    /// The library or typical selected.
    Selected(Nav, String),
    Version(u32),
    Variables(Vec<usize>),
    Macros(Vec<usize>),
    Elements(Vec<usize>),
    LayoutMacro,
    Parameter(String),
}

/// What the sections draw with.
struct Cx<'a> {
    i: &'a I18n,
    lib: &'a Library,
    lang: &'a str,
    edit: &'a mut EditUi,
    request: &'a mut Request,
}

impl Cx<'_> {
    fn tr(&self, s: &str) -> String {
        self.i.tr(s).to_string()
    }

    /// Has `f` run after drawing.
    fn ask(&mut self, f: impl FnOnce(&mut AppState) -> Result<(), String> + 'static) {
        *self.request = Some(Box::new(f));
    }

    fn delete(&mut self, what: Doomed, lines: Vec<String>) {
        self.edit.ask = Some(Ask::delete(what, lines));
    }

    fn show(&mut self, title: String, text: String) {
        self.edit.ask = Some(Ask::Show { title, text });
    }
}

/// Whether something of the copy was changed, or why it could not be.
type Edited = Result<bool, String>;

/// A button that works on chosen rows only.
fn button(ui: &mut egui::Ui, i: &I18n, on: bool, name: &str) -> bool {
    ui.add_enabled(on, egui::Button::new(i.tr(name))).clicked()
}

/// The field and button that move the chosen rows; the position (from 1) once pressed.
fn mover(ui: &mut egui::Ui, i: &I18n, p: &mut Picked) -> Result<Option<usize>, String> {
    let l = ui.label(i.tr("Position"));
    ui.add(egui::TextEdit::singleline(&mut p.to).desired_width(30.0))
        .labelled_by(l.id);
    if !button(ui, i, !p.rows.is_empty(), "Move") {
        return Ok(None);
    }
    let to = p.to.trim();
    to.parse()
        .map(Some)
        .map_err(|_| "Give the position to move to".into())
}

/// The selected object, edited; what was changed is stored.
pub(crate) fn working_section(
    state: &mut AppState,
    ui: &mut egui::Ui,
    lib: &Library,
    typical: Option<&str>,
    request: &mut Request,
) -> Result<(), String> {
    let i = state.i18n.clone();
    let lang = state.generator_lang();
    let mut edit = state
        .generator
        .as_mut()
        .map(|g| std::mem::take(&mut g.edit))
        .unwrap_or_default();
    let mut cx = Cx {
        i: &i,
        lib,
        lang: &lang,
        edit: &mut edit,
        request,
    };
    let done = match typical {
        None => library_section(ui, &mut cx),
        Some(name) => match lib.editing.typicals.iter().find(|t| t.name == name) {
            Some(t) => typical_section(state, ui, &mut cx, t),
            None => Ok(()),
        },
    };
    if let Some(g) = state.generator.as_mut() {
        g.edit = edit;
    }
    done
}

fn typical_section(
    state: &mut AppState,
    ui: &mut egui::Ui,
    cx: &mut Cx<'_>,
    stored: &Typical,
) -> Result<(), String> {
    let mut t = stored.clone();
    ui.strong(&t.name);
    let mut changed = names(ui, cx, &mut t)?;
    changed |= variables(ui, cx, &mut t)?;
    changed |= match t.kind {
        TypicalKind::Macro => macros(state, ui, cx, &mut t)?,
        TypicalKind::Group | TypicalKind::Configurator => elements(ui, cx, &mut t)?,
        TypicalKind::LayoutSpace => layout_space(ui, cx, &mut t),
        TypicalKind::Script => script(state, ui, cx, &mut t)?,
    };
    if changed {
        state.authoring_store(&stored.name, t)?;
    }
    Ok(())
}

/// A language's display name, or none when `text` is empty.
fn set_display(display: &mut std::collections::BTreeMap<String, String>, lang: &str, text: &str) {
    match text.trim() {
        "" => drop(display.remove(lang)),
        t => drop(display.insert(lang.to_string(), t.to_string())),
    }
}

/// One row per language of the library with the display name in it (BLD-008).
fn display_rows(
    ui: &mut egui::Ui,
    cx: &Cx<'_>,
    display: &mut std::collections::BTreeMap<String, String>,
) -> bool {
    let mut changed = false;
    for l in &cx.lib.settings.languages {
        let label = ui.label(format!(
            "{} {}",
            cx.tr("Display name"),
            crate::dictionary_ui::language_label(cx.i, l)
        ));
        let mut text = display.get(l).cloned().unwrap_or_default();
        if crate::widgets::kept_line(ui, ("display", l), &label, &mut text) {
            set_display(display, l, &text);
            changed = true;
        }
        ui.end_row();
    }
    changed
}

fn names(ui: &mut egui::Ui, cx: &mut Cx<'_>, t: &mut Typical) -> Edited {
    let title = cx.tr("Display names");
    let mut changed = false;
    egui::CollapsingHeader::new(title)
        .id_salt("generator_names")
        .show(ui, |ui| {
            egui::Grid::new("generator_names_grid")
                .num_columns(2)
                .show(ui, |ui| changed = display_rows(ui, cx, &mut t.display));
            if ui
                .button(cx.tr("Fill from the dictionary"))
                .on_hover_text(cx.tr(
                    "Translates the missing display names of the typical and its variables with the current dictionary",
                ))
                .clicked()
            {
                let name = t.name.clone();
                cx.ask(move |s| s.authoring_translate(&name));
            }
        });
    Ok(changed)
}

// Variables (BLD-019…022).

fn use_line(i: &I18n, u: &Use) -> String {
    let place = match &u.place {
        Place::Variable(v) => format!("{} {v}", i.tr("Variable")),
        Place::Macro(k) => format!("{} {}", i.tr("Macro"), k + 1),
        Place::Element(k) => format!("{} {}", i.tr("Element"), k + 1),
        Place::Layout => i.tr("Layout space").to_string(),
        Place::Script => i.tr("Script").to_string(),
    };
    format!("{}: {place}", u.typical)
}

fn variables(ui: &mut egui::Ui, cx: &mut Cx<'_>, t: &mut Typical) -> Edited {
    ui.separator();
    ui.strong(cx.tr("Variables"));
    if t.kind == TypicalKind::Script {
        ui.weak(cx.tr("The questionnaire asks these only once a Typical Group imports them."));
    }
    let mut changed = false;
    egui::Grid::new("generator_variables")
        .num_columns(4)
        .striped(true)
        .show(ui, |ui| {
            for (k, v) in t.variables.iter().enumerate() {
                cx.edit.vars.row(ui, k, &v.name);
                ui.label(v.display.get(cx.lang).map_or("", String::as_str));
                ui.label(cx.i.tr(v.ty.label()));
                ui.label(if v.mandatory {
                    cx.tr("Mandatory")
                } else {
                    String::new()
                });
                ui.end_row();
            }
        });
    ui.horizontal_wrapped(|ui| -> Result<(), String> {
        let l = ui.label(cx.tr("Variable"));
        ui.add(egui::TextEdit::singleline(&mut cx.edit.vars.name).desired_width(120.0))
            .labelled_by(l.id);
        if ui.button(cx.tr("New variable")).clicked() {
            let at = bld_vars::create(&mut t.variables, &cx.edit.vars.name)?;
            cx.edit.vars.rows = BTreeSet::from([at]);
            cx.edit.vars.name.clear();
            changed = true;
        }
        let picked = cx.edit.vars.list();
        let any = !picked.is_empty();
        if button(ui, cx.i, any, "Delete variables") {
            let names = picked.iter().filter_map(|k| t.variables.get(*k));
            let mut lines = Vec::new();
            for v in names {
                lines.push(v.name.clone());
                let used = bld_refs::usage(&cx.lib.editing, &t.name, &v.name);
                lines.extend(
                    used.iter()
                        .map(|u| format!("  {} {}", cx.tr("used by"), use_line(cx.i, u))),
                );
            }
            cx.delete(Doomed::Variables(picked.clone()), lines);
        }
        if button(ui, cx.i, any, "Usage of the variables") {
            let mut text = String::new();
            for v in picked.iter().filter_map(|k| t.variables.get(*k)) {
                text.push_str(&format!("{}\n", v.name));
                let used = bld_refs::usage(&cx.lib.editing, &t.name, &v.name);
                if used.is_empty() {
                    text.push_str(&format!("  {}\n", cx.tr("not used")));
                }
                for u in &used {
                    text.push_str(&format!("  {}\n", use_line(cx.i, u)));
                }
            }
            cx.show(cx.tr("Usage"), text);
        }
        if let Some(to) = mover(ui, cx.i, &mut cx.edit.vars)? {
            move_rows(&mut t.variables, &picked, to)?;
            cx.edit.vars.rows.clear();
            changed = true;
        }
        Ok(())
    })
    .inner?;
    if let Some(k) = cx.edit.vars.one(t.variables.len()) {
        changed |= ui.group(|ui| variable(ui, cx, t, k)).inner?;
    }
    Ok(changed)
}

/// The details of variable `k`.
fn variable(ui: &mut egui::Ui, cx: &mut Cx<'_>, t: &mut Typical, k: usize) -> Edited {
    let mut v = t.variables[k].clone();
    let earlier = t.variables[..k].to_vec();
    let read = Readable {
        vars: &earlier,
        built_in: false,
        lang: cx.lang,
    };
    let mut changed = false;
    egui::Grid::new(("generator_variable", &t.name, k))
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(cx.tr("Variable name"));
            let mut name = v.name.clone();
            if crate::widgets::kept_line(ui, "name", &l, &mut name) {
                let (typical, old) = (t.name.clone(), v.name.clone());
                cx.ask(move |s| s.authoring_rename_variable(&typical, &old, &name));
            }
            ui.end_row();
            changed |= display_rows(ui, cx, &mut v.display);
            let l = ui.label(cx.tr("Data type"));
            egui::ComboBox::from_id_salt("generator_type")
                .selected_text(cx.tr(v.ty.label()))
                .show_ui(ui, |ui| {
                    for ty in VarType::ALL {
                        let label = cx.tr(ty.label());
                        changed |= ui.selectable_value(&mut v.ty, ty, label).changed();
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
            ui.label("");
            changed |= ui.checkbox(&mut v.mandatory, cx.tr("Mandatory")).changed();
            ui.end_row();
            let l = ui
                .label(cx.tr("Selection values"))
                .on_hover_text(cx.tr("One per line; without any the value is typed freely"));
            let mut lines = v.selection.join("\n");
            if crate::widgets::kept(ui, "selection", &mut lines, |ui, text| {
                ui.add(crate::widgets::multiline(text).desired_rows(3))
                    .labelled_by(l.id)
            }) {
                v.selection = lines
                    .lines()
                    .map(|x| x.trim().to_string())
                    .filter(|x| !x.is_empty())
                    .collect();
                changed = true;
            }
            ui.end_row();
            let name = cx.tr("Default value");
            changed |= formula::row(ui, cx.i, &name, &mut v.default, read);
            ui.end_row();
            let name = cx.tr("Visible when");
            changed |= formula::row(ui, cx.i, &name, &mut v.visibility, read);
            ui.end_row();
            if let Some(m) = &v.macro_variable {
                ui.label(cx.tr("Macro variable"));
                ui.label(m);
                ui.end_row();
            }
        });
    if changed {
        bld_vars::edit(&mut t.variables, k, v)?;
    }
    Ok(changed)
}

// Rules shared by macros, elements, layout spaces and scripts.

fn all_vars<'a>(vars: &'a [Variable], lang: &'a str) -> Readable<'a> {
    Readable {
        vars,
        built_in: true,
        lang,
    }
}

/// The status of something (BLD-010): `always`, or by a formula. Two cells per row.
fn status(
    ui: &mut egui::Ui,
    cx: &Cx<'_>,
    s: &mut Status,
    always: &str,
    read: Readable<'_>,
) -> bool {
    let mut changed = false;
    let l = ui.label(cx.tr("Status"));
    let mut by_formula = matches!(s, Status::Dependent(_));
    let names = [cx.tr(always), cx.tr("Depends on a formula")];
    egui::ComboBox::from_id_salt("generator_status")
        .selected_text(&names[usize::from(by_formula)])
        .show_ui(ui, |ui| {
            for (k, n) in names.iter().enumerate() {
                changed |= ui.selectable_value(&mut by_formula, k == 1, n).changed();
            }
        })
        .response
        .labelled_by(l.id);
    ui.end_row();
    if changed {
        *s = if by_formula {
            Status::Dependent("=true".into())
        } else {
            Status::Always
        };
    }
    if let Status::Dependent(text) = s {
        let name = cx.tr("Generated when");
        changed |= formula::row(ui, cx.i, &name, text, read);
        ui.end_row();
    }
    changed
}

/// What a variable gets (BLD-013, BLD-016): nothing, a fixed value, a variable or a formula.
/// Two cells.
fn binding(
    ui: &mut egui::Ui,
    cx: &Cx<'_>,
    name: &str,
    b: &mut Option<Binding>,
    none: Option<&str>,
    read: Readable<'_>,
) -> bool {
    const KINDS: [&str; 4] = ["", "Fixed value", "Variable", "Formula"];
    let mut changed = false;
    let l = ui.label(name);
    let kind = match b {
        None => 0,
        Some(Binding::Fixed(_)) => 1,
        Some(Binding::Variable(_)) => 2,
        Some(Binding::Formula(_)) => 3,
    };
    let title = |k: usize| match (k, none) {
        (0, n) => cx.tr(n.unwrap_or_default()),
        (k, _) => cx.tr(KINDS[k]),
    };
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt(("generator_binding", name))
            .selected_text(title(kind))
            .show_ui(ui, |ui| {
                for k in usize::from(none.is_none())..KINDS.len() {
                    if ui.selectable_label(kind == k, title(k)).clicked() && k != kind {
                        let first = read.vars.first().map(|v| v.name.clone());
                        *b = match k {
                            0 => None,
                            1 => Some(Binding::Fixed(String::new())),
                            2 => Some(Binding::Variable(first.unwrap_or_default())),
                            _ => Some(Binding::Formula("=".into())),
                        };
                        changed = true;
                    }
                }
            })
            .response
            .labelled_by(l.id);
        match b {
            None => {}
            Some(Binding::Fixed(text)) => {
                changed |= crate::widgets::kept_line(ui, ("fixed", name), &l, text);
            }
            Some(Binding::Formula(text)) => {
                changed |= ui
                    .vertical(|ui| formula::field(ui, cx.i, &l, name, text, read))
                    .inner;
            }
            Some(Binding::Variable(n)) => {
                egui::ComboBox::from_id_salt(("generator_binding_to", name))
                    .selected_text(n.as_str())
                    .show_ui(ui, |ui| {
                        for v in read.vars {
                            changed |= ui.selectable_value(n, v.name.clone(), &v.name).changed();
                        }
                    })
                    .response
                    .labelled_by(l.id);
            }
        }
    });
    changed
}

// Macros (BLD-009…013).

/// The structure identifiers the library offers (BLD-004): all page ones unless it chose.
pub(crate) fn offered_blocks(settings: &seized_core::bld::Settings) -> Vec<Block> {
    seized_core::identifier::PAGE_BLOCKS
        .into_iter()
        .filter(|b| {
            let chosen = &settings.structure;
            chosen.is_empty() || chosen.iter().any(|k| k == b.key())
        })
        .collect()
}

fn macros(state: &mut AppState, ui: &mut egui::Ui, cx: &mut Cx<'_>, t: &mut Typical) -> Edited {
    ui.separator();
    ui.horizontal(|ui| {
        ui.strong(cx.tr("Macros"));
        ui.toggle_value(&mut cx.edit.structure_view, cx.i.tr("Structure view"));
    });
    let mut changed = false;
    let blocks = offered_blocks(&cx.lib.settings);
    let structure_view = cx.edit.structure_view;
    egui::Grid::new("generator_macros")
        .striped(true)
        .show(ui, |ui| {
            if structure_view {
                ui.strong(cx.tr("Macro"));
                for b in &blocks {
                    ui.strong(cx.tr(b.label()));
                }
                ui.end_row();
            }
            for (k, m) in t.macros.iter().enumerate() {
                let name = format!("{}. {} {}", k + 1, m.source.file, m.source.variant);
                cx.edit.macros.row(ui, k, name);
                if structure_view {
                    for b in &blocks {
                        ui.label(structure_cell(cx, &m.structure, k, *b));
                    }
                } else {
                    ui.label(match &m.status {
                        Status::Always => cx.tr("Always generated"),
                        Status::Dependent(f) => seized_core::bld_formula::single_line(f),
                    });
                }
                ui.end_row();
            }
        });
    ui.horizontal_wrapped(|ui| -> Result<(), String> {
        if ui.button(cx.tr("Add macro…")).clicked() {
            cx.ask(|s| s.authoring_ask_macro(None));
        }
        let picked = cx.edit.macros.list();
        let any = !picked.is_empty();
        let one = cx.edit.macros.one(t.macros.len());
        if button(ui, cx.i, one.is_some(), "Replace macro…") {
            cx.ask(move |s| s.authoring_ask_macro(one));
        }
        if button(ui, cx.i, any, "Duplicate macros") {
            duplicate_rows(&mut t.macros, &picked);
            changed = true;
        }
        if button(ui, cx.i, any, "Delete macros") {
            let files = picked.iter().filter_map(|k| t.macros.get(*k));
            let lines = files.map(|m| m.source.file.clone()).collect();
            cx.delete(Doomed::Macros(picked.clone()), lines);
        }
        if button(ui, cx.i, one.is_some(), "Usage of the macro")
            && let Some(m) = one.map(|k| &t.macros[k])
        {
            let used = bld_typicals::macro_usage(&cx.lib.editing, &m.source.file);
            cx.show(cx.tr("Usage"), used.join("\n"));
        }
        if let Some(to) = mover(ui, cx.i, &mut cx.edit.macros)? {
            move_rows(&mut t.macros, &picked, to)?;
            bld_rules::first_stands_alone(t);
            cx.edit.macros.rows.clear();
            changed = true;
        }
        Ok(())
    })
    .inner?;
    if let Some(k) = cx.edit.macros.one(t.macros.len()) {
        changed |= ui.group(|ui| macro_rules_of(state, ui, cx, t, k)).inner?;
    }
    Ok(changed)
}

/// What the structure view says of macro `k`'s identifier `b` (BLD-012).
fn structure_cell(cx: &Cx<'_>, s: &Structure, k: usize, b: Block) -> String {
    match s {
        Structure::FromMacro => cx.tr("From the macro"),
        Structure::Values(v) => match v.get(b.key()).map(|x| x.trim()) {
            Some("") | None if k == 0 => String::new(),
            Some("") => cx.tr("inherited"),
            None => String::new(),
            Some(x) => seized_core::bld_formula::single_line(x),
        },
    }
}

/// The rules of macro `k`: status, position, structure, ladder number, macro variables.
fn macro_rules_of(
    state: &mut AppState,
    ui: &mut egui::Ui,
    cx: &mut Cx<'_>,
    t: &mut Typical,
    k: usize,
) -> Edited {
    let mut m = t.macros[k].clone();
    let vars = t.variables.clone();
    let read = all_vars(&vars, cx.lang);
    let mut changed = false;
    let mut failed = Ok(());
    let path = state.macros_dir.join(&m.source.file);
    ui.horizontal_top(|ui| {
        if let Some(texture) = state.macro_preview(ui.ctx(), &path, m.source.variant) {
            ui.add(egui::Image::from_texture((
                texture,
                egui::vec2(168.0, 119.0),
            )));
        }
        ui.vertical(|ui| {
            ui.label(&m.source.file);
            variant(state, ui, cx, &path, m.source.variant, k);
            for p in &m.source.placeholders {
                ui.weak(format!("{}: {}", p.name, p.variables.join(", ")));
            }
        });
    });
    egui::Grid::new(("generator_macro", &t.name, k))
        .num_columns(2)
        .show(ui, |ui| {
            changed |= status(ui, cx, &mut m.status, "Always generated", read);
            if m.source.kind != MacroKind::Page {
                let mut p = m.position.clone();
                if position(ui, cx, &mut p, k == 0, read) {
                    failed = bld_rules::set_position(t, k, p.clone());
                    m.position = p;
                    changed = true;
                }
            }
            let mut s = m.structure.clone();
            if structure(ui, cx, &mut s, read) {
                m.structure = s;
                changed = true;
            }
            if cx.lib.settings.ladder_logic && m.source.kind == MacroKind::Window {
                let name = cx.tr("Ladder number");
                changed |= formula::row(ui, cx.i, &name, &mut m.ladder, read);
                ui.end_row();
            }
        });
    failed?;
    let asked = m.source.variables();
    let mut generate = Vec::new();
    if !asked.is_empty() {
        ui.strong(cx.tr("Macro variables"));
        egui::Grid::new(("generator_macro_variables", &t.name, k))
            .num_columns(3)
            .show(ui, |ui| {
                for var in &asked {
                    let mut b = m.bindings.get(var).cloned();
                    if binding(ui, cx, var, &mut b, Some("As in the macro"), read) {
                        match b {
                            Some(b) => drop(m.bindings.insert(var.clone(), b)),
                            None => drop(m.bindings.remove(var)),
                        }
                        changed = true;
                    }
                    // A variable already asked for needs no second one.
                    let offers = bld_rules::offers_generation(&m, var)
                        && !matches!(m.bindings.get(var), Some(Binding::Variable(_)));
                    if offers && ui.button(cx.tr("Generate variable")).clicked() {
                        generate.push(var.clone());
                    }
                    ui.end_row();
                }
            });
        let open: Vec<String> = asked
            .iter()
            .filter(|v| !m.bindings.contains_key(*v))
            .cloned()
            .collect();
        if open.len() > 1 && ui.button(cx.tr("Generate all variables")).clicked() {
            generate = open;
        }
    }
    if changed {
        t.macros[k] = m;
    }
    for var in generate {
        bld_rules::generate_variable(t, k, &var)?;
        changed = true;
    }
    Ok(changed)
}

/// The variant a macro is used in, of those its file has.
fn variant(
    state: &mut AppState,
    ui: &mut egui::Ui,
    cx: &mut Cx<'_>,
    path: &std::path::Path,
    letter: char,
    at: usize,
) {
    let entry = state.macro_entries().iter().find(|e| e.path == path);
    let Some(variants) = entry.map(|e| e.variants.clone()).filter(|v| v.len() > 1) else {
        ui.label(format!("{} {letter}", cx.tr("Variant")));
        return;
    };
    ui.horizontal(|ui| {
        let l = ui.label(cx.tr("Variant"));
        egui::ComboBox::from_id_salt("generator_variant")
            .selected_text(letter.to_string())
            .show_ui(ui, |ui| {
                for (v, description) in variants {
                    let label = format!("{v} {description}");
                    if ui.selectable_label(v == letter, label).clicked() && v != letter {
                        let path = path.to_path_buf();
                        cx.ask(move |s| s.authoring_put_macro(&path, v, Some(at)));
                    }
                }
            })
            .response
            .labelled_by(l.id);
    });
}

fn position(
    ui: &mut egui::Ui,
    cx: &Cx<'_>,
    p: &mut Position,
    first: bool,
    read: Readable<'_>,
) -> bool {
    let mut changed = false;
    let l = ui.label(cx.tr("Position"));
    let kind = match p {
        Position::FromMacro => 0,
        Position::Absolute { .. } => 1,
        Position::Sequential { .. } => 2,
    };
    let names = ["From the macro", "Absolute", "Beside the macro before it"];
    egui::ComboBox::from_id_salt("generator_position")
        .selected_text(cx.tr(names[kind]))
        .show_ui(ui, |ui| {
            // The first macro has nothing to stand beside.
            for (k, n) in names.iter().enumerate().take(if first { 2 } else { 3 }) {
                if ui.selectable_label(k == kind, cx.tr(n)).clicked() && k != kind {
                    *p = match k {
                        0 => Position::FromMacro,
                        1 => Position::Absolute {
                            x: "0".into(),
                            y: "0".into(),
                        },
                        _ => Position::Sequential {
                            direction: Direction::Right,
                            spacing: "0".into(),
                        },
                    };
                    changed = true;
                }
            }
        })
        .response
        .labelled_by(l.id);
    ui.end_row();
    match p {
        Position::FromMacro => {}
        Position::Absolute { x, y } => {
            for (name, text) in [("X (mm)", x), ("Y (mm)", y)] {
                changed |= formula::row(ui, cx.i, &cx.tr(name), text, read);
                ui.end_row();
            }
        }
        Position::Sequential { direction, spacing } => {
            let l = ui.label(cx.tr("Direction"));
            egui::ComboBox::from_id_salt("generator_direction")
                .selected_text(cx.tr(direction.label()))
                .show_ui(ui, |ui| {
                    for d in Direction::ALL {
                        let name = cx.tr(d.label());
                        changed |= ui.selectable_value(direction, d, name).changed();
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
            changed |= formula::row(ui, cx.i, &cx.tr("Spacing (mm)"), spacing, read);
            ui.end_row();
        }
    }
    changed
}

fn structure(ui: &mut egui::Ui, cx: &Cx<'_>, s: &mut Structure, read: Readable<'_>) -> bool {
    let mut changed = false;
    let mut own = matches!(s, Structure::Values(_));
    ui.label(cx.tr("Structure identifiers"));
    if ui
        .checkbox(&mut own, cx.tr("Own values instead of the macro's"))
        .changed()
    {
        *s = if own {
            Structure::Values(Default::default())
        } else {
            Structure::FromMacro
        };
        changed = true;
    }
    ui.end_row();
    if let Structure::Values(values) = s {
        for b in offered_blocks(&cx.lib.settings) {
            let mut on = values.contains_key(b.key());
            let mut text = values.get(b.key()).cloned().unwrap_or_default();
            let tick = ui.checkbox(&mut on, cx.tr(b.label())).on_hover_text(
                cx.tr("Ticked without a value, it is inherited from the macro before"),
            );
            if tick.changed() {
                if on {
                    values.insert(b.key().to_string(), String::new());
                } else {
                    values.remove(b.key());
                }
                changed = true;
            }
            if on {
                let name = cx.tr(b.label());
                let edited = ui
                    .vertical(|ui| formula::field(ui, cx.i, &tick, &name, &mut text, read))
                    .inner;
                if edited {
                    values.insert(b.key().to_string(), text);
                    changed = true;
                }
            }
            ui.end_row();
        }
    }
    changed
}

// Elements of groups and configurators (BLD-016…018, BLD-022).

fn elements(ui: &mut egui::Ui, cx: &mut Cx<'_>, t: &mut Typical) -> Edited {
    ui.separator();
    ui.strong(cx.tr("Elements"));
    let mut changed = false;
    egui::Grid::new("generator_elements")
        .num_columns(3)
        .striped(true)
        .show(ui, |ui| {
            for (k, e) in t.elements.iter().enumerate() {
                cx.edit
                    .elements
                    .row(ui, k, format!("{}. {}", k + 1, e.typical));
                ui.label(match &e.status {
                    Status::Always => cx.tr("Always generated"),
                    Status::Dependent(f) => seized_core::bld_formula::single_line(f),
                });
                ui.label(match e.instances {
                    Instancing::Off => String::new(),
                    Instancing::Unlimited => cx.tr("Any number of instances"),
                    Instancing::Max(n) => format!("{} {n}", cx.tr("Instances up to")),
                });
                ui.end_row();
            }
        });
    ui.horizontal_wrapped(|ui| -> Result<(), String> {
        if ui.button(cx.tr("Add elements…")).clicked() {
            cx.edit.ask = Some(Ask::Elements {
                find: String::new(),
                picked: Vec::new(),
            });
        }
        let picked = cx.edit.elements.list();
        let any = !picked.is_empty();
        if t.kind == TypicalKind::Group && button(ui, cx.i, any, "Duplicate elements") {
            duplicate_rows(&mut t.elements, &picked);
            changed = true;
        }
        if button(ui, cx.i, any, "Remove elements") {
            let names = picked.iter().filter_map(|k| t.elements.get(*k));
            let lines = names.map(|e| e.typical.clone()).collect();
            cx.delete(Doomed::Elements(picked.clone()), lines);
        }
        if t.kind == TypicalKind::Configurator
            && ui
                .button(cx.tr("Export template…"))
                .on_hover_text(cx.tr(
                    "Writes a configuration file with every variable of the chosen elements (all without a choice), to be filled in and imported",
                ))
                .clicked()
        {
            let names = picked.iter().filter_map(|k| t.elements.get(*k));
            let picked: Vec<String> = names.map(|e| e.typical.clone()).collect();
            let name = t.name.clone();
            cx.ask(move |s| s.authoring_export_template(&name, &picked));
        }
        if let Some(to) = mover(ui, cx.i, &mut cx.edit.elements)? {
            move_rows(&mut t.elements, &picked, to)?;
            cx.edit.elements.rows.clear();
            changed = true;
        }
        Ok(())
    })
    .inner?;
    if let Some(k) = cx.edit.elements.one(t.elements.len()) {
        changed |= ui.group(|ui| element(ui, cx, t, k)).inner;
    }
    Ok(changed)
}

/// The rules of element `k`.
fn element(ui: &mut egui::Ui, cx: &mut Cx<'_>, t: &mut Typical, k: usize) -> bool {
    let read = all_vars(&t.variables, cx.lang);
    let e = &mut t.elements[k];
    let Some(held) = cx.lib.editing.typicals.iter().find(|x| x.name == e.typical) else {
        return false;
    };
    let mut changed = false;
    egui::Grid::new(("generator_element", &t.name, k))
        .num_columns(2)
        .show(ui, |ui| {
            changed |= status(ui, cx, &mut e.status, "Always generated", read);
            if matches!(held.kind, TypicalKind::Macro | TypicalKind::Group) {
                changed |= instancing(ui, cx, &mut e.instances);
            }
            for v in &held.variables {
                // A variable with a fixed default is decided already.
                if !v.asked() {
                    continue;
                }
                let name = v.display.get(cx.lang).unwrap_or(&v.name);
                let mut b = e.values.get(&v.name).cloned();
                if binding(ui, cx, name, &mut b, Some("Asked for"), read) {
                    match b {
                        Some(b) => drop(e.values.insert(v.name.clone(), b)),
                        None => drop(e.values.remove(&v.name)),
                    }
                    changed = true;
                }
                ui.end_row();
            }
        });
    if t.kind == TypicalKind::Group {
        let open = bld_groups::open_variables(&cx.lib.editing, e).is_ok_and(|v| !v.is_empty());
        if ui
            .add_enabled(open, egui::Button::new(cx.tr("Import variables into the group")))
            .on_hover_text(cx.tr(
                "Makes the element's open variables variables of the group, so that the questionnaire asks them where the group is used",
            ))
            .clicked()
        {
            let name = t.name.clone();
            cx.ask(move |s| {
                s.authoring_edit(|l| bld_groups::import_variables(&mut l.editing, &name, k).map(drop))
            });
        }
    }
    changed
}

fn instancing(ui: &mut egui::Ui, cx: &Cx<'_>, x: &mut Instancing) -> bool {
    let mut changed = false;
    let l = ui.label(cx.tr("Instances"));
    ui.horizontal(|ui| {
        let kind = match x {
            Instancing::Off => 0,
            Instancing::Unlimited => 1,
            Instancing::Max(_) => 2,
        };
        let names = ["One", "Any number", "Up to a number"];
        egui::ComboBox::from_id_salt("generator_instances")
            .selected_text(cx.tr(names[kind]))
            .show_ui(ui, |ui| {
                for (k, n) in names.iter().enumerate() {
                    if ui.selectable_label(k == kind, cx.tr(n)).clicked() && k != kind {
                        *x = [Instancing::Off, Instancing::Unlimited, Instancing::Max(2)][k];
                        changed = true;
                    }
                }
            })
            .response
            .labelled_by(l.id);
        if let Instancing::Max(n) = x {
            changed |= ui
                .add(egui::DragValue::new(n).range(1..=999))
                .labelled_by(l.id)
                .changed();
        }
    });
    ui.end_row();
    changed
}

// Layout spaces (BLD-014).

fn layout_space(ui: &mut egui::Ui, cx: &mut Cx<'_>, t: &mut Typical) -> bool {
    ui.separator();
    ui.strong(cx.tr("Layout space"));
    ui.horizontal(|ui| {
        let some = t.layout.is_some();
        let name = if some {
            "Replace the 3D layout macro…"
        } else {
            "Add the 3D layout macro…"
        };
        if ui.button(cx.tr(name)).clicked() {
            cx.ask(|s| s.authoring_ask_macro(None));
        }
        if button(ui, cx.i, some, "Delete the 3D layout macro") {
            let file = t.layout.as_ref().map(|l| l.source.file.clone());
            cx.delete(Doomed::LayoutMacro, file.into_iter().collect());
        }
    });
    let vars = t.variables.clone();
    let read = all_vars(&vars, cx.lang);
    let Some(l) = &mut t.layout else {
        ui.weak(cx.tr(
            "Choose a 3D macro with one enclosure or mounting panel and at least one mounting rail.",
        ));
        return false;
    };
    let mut changed = false;
    egui::Grid::new("generator_layout")
        .num_columns(2)
        .show(ui, |ui| {
            ui.label(cx.tr("3D layout macro"));
            ui.label(format!("{} {}", l.source.file, l.source.variant));
            ui.end_row();
            changed |= status(ui, cx, &mut l.status, "Always generated", read);
            for (name, text) in [
                ("Name of the layout space", &mut l.name),
                ("Description", &mut l.description),
                ("First device on a horizontal rail (mm)", &mut l.x_offset),
                ("First device on a vertical rail (mm)", &mut l.y_offset),
                ("Spacing between device tags (mm)", &mut l.spacing),
            ] {
                changed |= formula::row(ui, cx.i, &cx.tr(name), text, read);
                ui.end_row();
            }
            ui.label("");
            changed |= ui
                .checkbox(
                    &mut l.clearance,
                    cx.tr("Keep the parts' mounting clearances"),
                )
                .changed();
            ui.end_row();
            for r in &l.rails {
                ui.label(format!("{} {}", cx.tr("Mounting rail"), r.rail));
                wrapping_cell(ui, |ui| {
                    let button = ui.small_button("…");
                    let name = format!("{} {}", cx.tr("Function definitions of rail"), r.rail);
                    if crate::widgets::name_control(button, &name).clicked() {
                        cx.edit.ask = Some(Ask::Rail {
                            rail: r.rail.clone(),
                            find: String::new(),
                            picked: r.definitions.clone(),
                        });
                    }
                    ui.label(if r.definitions.is_empty() {
                        cx.tr("Nothing assigned")
                    } else {
                        r.definitions.join(", ")
                    });
                });
                ui.end_row();
            }
        });
    changed
}

/// A cell of a grid whose content goes on in further lines: a wrapping row put into the cell
/// itself is counted as one line high, and the next row covers the others.
fn wrapping_cell(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)) {
    ui.vertical(|ui| ui.horizontal_wrapped(content));
}

// Scripts (BLD-015).

fn script(state: &mut AppState, ui: &mut egui::Ui, cx: &mut Cx<'_>, t: &mut Typical) -> Edited {
    ui.separator();
    ui.strong(cx.tr("Script"));
    ui.horizontal(|ui| {
        let name = if t.script.is_some() {
            "Replace the script…"
        } else {
            "Add the script…"
        };
        if ui.button(cx.tr(name)).clicked() {
            let typical = t.name.clone();
            cx.ask(move |s| s.authoring_choose_script(&typical));
        }
        if let Some(s) = &t.script
            && ui.button(cx.tr("Show the source")).clicked()
        {
            let path = state.macros_dir.join(&s.file);
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| format!("{}: {e}", path.display()));
            cx.show(s.file.clone(), text);
        }
    });
    let vars = t.variables.clone();
    let read = all_vars(&vars, cx.lang);
    if t.script.is_none() {
        ui.weak(cx.tr("Choose a script whose start function takes ProjectName."));
        return Ok(false);
    }
    let mut changed = false;
    let mut rename = None;
    let Some(s) = &mut t.script else {
        return Ok(false);
    };
    egui::Grid::new("generator_script")
        .num_columns(3)
        .show(ui, |ui| {
            ui.label(cx.tr("File"));
            ui.label(&s.file);
            ui.end_row();
            changed |= status(ui, cx, &mut s.status, "Always run", read);
            for p in &mut s.parameters {
                let mut value = Some(p.value.clone());
                let name = format!("{} {}", cx.tr("Parameter"), p.name);
                if binding(ui, cx, &name, &mut value, None, read)
                    && let Some(v) = value
                {
                    p.value = v;
                    changed = true;
                }
                ui.horizontal(|ui| {
                    let name = format!("{} {}", cx.tr("Rename parameter"), p.name);
                    if ui.small_button(name).clicked() {
                        rename = Some(p.name.clone());
                    }
                    let name = format!("{} {}", cx.tr("Delete parameter"), p.name);
                    if ui.small_button(name).clicked() {
                        cx.delete(Doomed::Parameter(p.name.clone()), vec![p.name.clone()]);
                    }
                });
                ui.end_row();
            }
        });
    let typical = t.name.clone();
    // The functions of `bld_layout` work on a library's content.
    let mut c = seized_core::bld::Content {
        typicals: vec![std::mem::replace(
            t,
            Typical::new(TypicalKind::Script, &typical),
        )],
    };
    let new = cx.edit.parameter.trim().to_string();
    let made = ui
        .horizontal(|ui| {
            let l = ui.label(cx.tr("Parameter name"));
            ui.text_edit_singleline(&mut cx.edit.parameter)
                .labelled_by(l.id);
            if ui.button(cx.tr("New parameter")).clicked() {
                return layout::add_parameter(
                    &mut c,
                    &typical,
                    &new,
                    Binding::Fixed(String::new()),
                )
                .map(|()| true);
            }
            match rename {
                // The field's text is the new name.
                Some(old) => layout::rename_parameter(&mut c, &typical, &old, &new).map(|()| true),
                None => Ok(false),
            }
        })
        .inner;
    *t = c.typicals.remove(0);
    if made? {
        cx.edit.parameter.clear();
        changed = true;
    }
    Ok(changed)
}

// The library (BLD-003…007).

fn library_section(ui: &mut egui::Ui, cx: &mut Cx<'_>) -> Result<(), String> {
    let lib = cx.lib;
    ui.strong(&lib.name);
    let mut settings = lib.settings.clone();
    let mut changed = false;
    egui::Grid::new("generator_library")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui
                .label(cx.tr("Description"))
                .on_hover_text(cx.tr("Shown to those who choose the library"));
            let mut text = lib.description.clone();
            if crate::widgets::kept(ui, "description", &mut text, |ui, t| {
                ui.add(crate::widgets::multiline(t).desired_rows(2))
                    .labelled_by(l.id)
            }) {
                cx.ask(move |s| {
                    s.authoring_edit(|l| {
                        l.description = text;
                        Ok(())
                    })
                });
            }
            ui.end_row();
            ui.label(cx.tr("Measuring unit"));
            ui.horizontal(|ui| {
                for (u, name) in [(Unit::Metric, "Metric"), (Unit::Inch, "Inch")] {
                    changed |= ui
                        .radio_value(&mut settings.unit, u, cx.tr(name))
                        .changed();
                }
            });
            ui.end_row();
            ui.label("");
            changed |= ui
                .checkbox(&mut settings.ladder_logic, cx.tr("Ladder logic"))
                .on_hover_text(cx.tr(
                    "Window macros can be given the numbered line of the page's plot frame they stand on",
                ))
                .changed();
            ui.end_row();
            ui.label(cx.tr("Structure identifiers"));
            wrapping_cell(ui, |ui| {
                let offered = offered_blocks(&lib.settings);
                for b in seized_core::identifier::PAGE_BLOCKS {
                    let mut on = offered.contains(&b);
                    if ui.checkbox(&mut on, cx.tr(b.label())).changed() {
                        let kept = seized_core::identifier::PAGE_BLOCKS
                            .into_iter()
                            .filter(|x| if *x == b { on } else { offered.contains(x) });
                        settings.structure = kept.map(|x| x.key().to_string()).collect();
                        changed = true;
                    }
                }
            });
            ui.end_row();
            ui.label(cx.tr("Languages"));
            wrapping_cell(ui, |ui| {
                let mut gone = None;
                for l in &settings.languages {
                    let label = crate::dictionary_ui::language_label(cx.i, l);
                    if ui
                        .button(format!("{label} ×"))
                        .on_hover_text(cx.tr("Removes the language with its display names"))
                        .clicked()
                    {
                        gone = Some(l.clone());
                    }
                }
                if let Some(g) = gone {
                    settings.languages.retain(|l| *l != g);
                    changed = true;
                }
            });
            ui.end_row();
        });
    if let Some(l) = crate::dictionary_ui::add_language_ui(
        ui,
        cx.i,
        "generator_language",
        &settings.languages,
        &mut cx.edit.language,
    ) {
        settings.languages.push(l);
        changed = true;
    }
    if changed {
        cx.ask(move |s| s.authoring_edit(|l| l.set_settings(settings)));
    }
    ui.separator();
    ui.strong(cx.tr("Versions"));
    if lib.versions.is_empty() {
        ui.weak(cx.tr("Publish the library to let others generate from it."));
    }
    for v in lib.versions.iter().rev() {
        let n = v.number;
        ui.horizontal(|ui| {
            ui.label(format!(
                "{} {n} ({})",
                cx.tr("Version"),
                cx.tr(if v.published {
                    "published"
                } else {
                    "unpublished"
                })
            ));
            let on = v.published;
            let name = if on {
                "Withdraw version"
            } else {
                "Publish again"
            };
            if ui.button(format!("{} {n}", cx.tr(name))).clicked() {
                cx.ask(move |s| s.authoring_edit(|l| l.set_published(n, !on)));
            }
            if !on
                && ui
                    .button(format!("{} {n}", cx.tr("Delete version")))
                    .clicked()
            {
                let line = format!("{} {n}", cx.tr("Version"));
                cx.delete(Doomed::Version(n), vec![line]);
            }
            if ui
                .button(format!("{} {n}…", cx.tr("Export version")))
                .clicked()
            {
                cx.ask(move |s| s.authoring_export(seized_store::bld_store::Export::Version(n)));
            }
        });
    }
    ui.separator();
    ui.horizontal_wrapped(|ui| {
        use seized_store::bld_store::Export;
        if ui.button(cx.tr("Export without versions…")).clicked() {
            cx.ask(|s| s.authoring_export(Export::Editing));
        }
        if ui.button(cx.tr("Export with all versions…")).clicked() {
            cx.ask(|s| s.authoring_export(Export::AllVersions));
        }
        if ui
            .button(cx.tr("Synchronize macros"))
            .on_hover_text(cx.tr("Takes over what changed in the macro folder"))
            .clicked()
        {
            cx.ask(|s| s.authoring_sync());
        }
    });
    Ok(())
}

// The questions over the window.

/// Shows the open question, if any, and does what it was answered.
pub(crate) fn ask_window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut ask) = state.generator.as_mut().and_then(|g| g.edit.ask.take()) else {
        return;
    };
    let i = state.i18n.clone();
    let id = ask.window_id();
    let (title, ok) = match &ask {
        Ask::Delete { .. } => (i.tr("Delete").to_string(), "Delete"),
        Ask::Macro { .. } => (i.tr("Choose a macro").to_string(), "OK"),
        Ask::Elements { .. } => (i.tr("Add elements").to_string(), "Add"),
        Ask::Rail { rail, .. } => (
            format!("{} {rail}", i.tr("Function definitions of rail")),
            "OK",
        ),
        Ask::Show { title, .. } => (title.clone(), ""),
    };
    crate::help::name_dialog(ctx, egui::Id::unique(id), id);
    let mut answer = None;
    egui::Window::new(title)
        .id(egui::Id::unique(id))
        .collapsible(false)
        .resizable(false)
        .default_pos(ctx.content_rect().center())
        .pivot(egui::Align2::CENTER_CENTER)
        .show(ctx, |ui| {
            answer = match &mut ask {
                Ask::Macro { choice, .. } => {
                    crate::macro_choice_ui::choice_ui(state, ui, &i, choice, ok)
                }
                Ask::Show { text, .. } => {
                    egui::ScrollArea::both().max_height(400.0).show(ui, |ui| {
                        ui.monospace(text.as_str());
                    });
                    ui.button(i.tr("Close")).clicked().then_some(false)
                }
                Ask::Delete { what, lines, typed } => {
                    delete_question(ui, &i, what, lines, typed);
                    crate::app::ok_cancel(ui, &i, ok)
                }
                Ask::Elements { find, picked } => {
                    let offered = state.authoring_addable().unwrap_or_default();
                    choose_elements(ui, &i, find, picked, &offered);
                    crate::app::ok_cancel(ui, &i, ok)
                }
                Ask::Rail { find, picked, .. } => {
                    let lib = state.offered_definitions();
                    choose_definitions(ui, &i, find, picked, &lib);
                    crate::app::ok_cancel(ui, &i, ok)
                }
            };
        });
    let result = match answer {
        None => {
            if let Some(g) = state.generator.as_mut() {
                g.edit.ask = Some(ask);
            }
            return;
        }
        Some(false) => return,
        Some(true) => state.authoring_answer(ask),
    };
    if let Err(e) = result {
        state.generator_message(e);
    }
}

fn delete_question(
    ui: &mut egui::Ui,
    i: &I18n,
    what: &Doomed,
    lines: &[String],
    typed: &mut String,
) {
    ui.label(i.tr(match what {
        Doomed::Selected(Nav::Libraries, _) => {
            "Delete the library with all its versions? This cannot be undone."
        }
        Doomed::Selected(..) => "Delete it and remove it where it is used?",
        Doomed::Version(_) => "Delete the version? This cannot be undone.",
        Doomed::Elements(_) => "Remove these elements?",
        Doomed::Variables(_) => "Delete these variables? Rules that read them will fail.",
        Doomed::Macros(_) | Doomed::LayoutMacro => "Remove these macros with their rules?",
        Doomed::Parameter(_) => "Delete the parameter?",
    }));
    egui::ScrollArea::vertical()
        .max_height(200.0)
        .show(ui, |ui| {
            for l in lines {
                ui.label(l);
            }
        });
    if matches!(what, Doomed::Selected(Nav::Libraries, _)) {
        let l = ui.label(i.tr("Type its name to confirm"));
        ui.text_edit_singleline(typed).labelled_by(l.id);
    }
}

/// The typicals that can be added, by name and kind, those holding the search text.
fn choose_elements(
    ui: &mut egui::Ui,
    i: &I18n,
    find: &mut String,
    picked: &mut Vec<String>,
    offered: &[(String, TypicalKind)],
) {
    let l = ui.label(i.tr("Find"));
    ui.text_edit_singleline(find).labelled_by(l.id);
    let needle = find.trim().to_lowercase();
    egui::ScrollArea::vertical()
        .max_height(280.0)
        .min_scrolled_height(280.0)
        .show(ui, |ui| {
            ui.set_width(360.0);
            for (name, kind) in offered {
                if !name.to_lowercase().contains(&needle) {
                    continue;
                }
                let mut on = picked.contains(name);
                let kind = Nav::Kind(*kind).label();
                if ui
                    .checkbox(&mut on, format!("{name} ({})", i.tr(kind)))
                    .changed()
                {
                    picked.retain(|p| p != name);
                    if on {
                        picked.push(name.clone());
                    }
                }
            }
            if offered.is_empty() {
                ui.weak(i.tr("Nothing here"));
            }
        });
}

/// The function definitions with their categories, each with a tick (BLD-014): a category
/// takes everything below it. They are placed in the order they were ticked.
fn choose_definitions(
    ui: &mut egui::Ui,
    i: &I18n,
    find: &mut String,
    picked: &mut Vec<String>,
    lib: &seized_core::function_definitions::Library,
) {
    use seized_core::function_definitions::{Library, Node};
    fn tick(ui: &mut egui::Ui, name: &str, key: &str, picked: &mut Vec<String>) {
        let mut on = picked.iter().any(|p| p == key);
        if ui.checkbox(&mut on, name).changed() {
            picked.retain(|p| p != key);
            if on {
                picked.push(key.to_string());
            }
        }
    }
    fn holds(lib: &Library, n: &Node, needle: &str) -> bool {
        n.name.to_lowercase().contains(needle)
            || n.definitions
                .iter()
                .any(|d| lib.definitions[*d].name().to_lowercase().contains(needle))
            || n.children.iter().any(|c| holds(lib, c, needle))
    }
    fn node(
        ui: &mut egui::Ui,
        lib: &Library,
        n: &Node,
        path: &str,
        needle: &str,
        picked: &mut Vec<String>,
    ) {
        if !holds(lib, n, needle) {
            return;
        }
        let key = if path.is_empty() {
            n.key.clone()
        } else {
            format!("{path}/{}", n.key)
        };
        let id = ui.make_persistent_id((&key, !needle.is_empty()));
        egui::containers::collapsing_header::CollapsingState::load_with_default_open(
            ui.ctx(),
            id,
            !needle.is_empty(),
        )
        .show_header(ui, |ui| tick(ui, &n.name, &key, picked))
        .body(|ui| {
            for c in &n.children {
                node(ui, lib, c, &key, needle, picked);
            }
            for d in &n.definitions {
                let d = &lib.definitions[*d];
                if d.name().to_lowercase().contains(needle)
                    || n.name.to_lowercase().contains(needle)
                {
                    tick(ui, d.name(), &d.key, picked);
                }
            }
        });
    }
    let l = ui.label(i.tr("Find"));
    ui.text_edit_singleline(find).labelled_by(l.id);
    let needle = find.trim().to_lowercase();
    egui::ScrollArea::vertical()
        .max_height(320.0)
        .min_scrolled_height(320.0)
        .show(ui, |ui| {
            ui.set_width(420.0);
            for n in &lib.disciplines {
                node(ui, lib, n, "", &needle, picked);
            }
        });
    ui.label(i.tr("Placed on the rail in this order:"));
    ui.add(egui::Label::new(picked.join(", ")).wrap());
}
