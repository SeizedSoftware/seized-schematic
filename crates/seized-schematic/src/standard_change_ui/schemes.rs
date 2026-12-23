//! The assignment scheme editor (TRN-035, TRN-036): which symbol of the target library
//! replaces which of the source library, checked while it is edited.

use std::collections::BTreeSet;

use seized_core::standard_change::Row;
use seized_core::symbol::{Symbol, VariantName};

use super::*;
use crate::picker::FileKind;

/// The editor, on the scheme of a row of the Symbols step.
#[derive(Debug, Clone, PartialEq)]
pub struct Editor {
    pub scheme: Scheme,
    /// The two libraries; none while one cannot be read.
    pub libraries: Option<(SymbolLibrary, SymbolLibrary)>,
    /// The symbols and variants of the source library the project uses.
    pub used: BTreeSet<(u32, VariantName)>,
    pub statuses: Vec<Status>,
    pub selected: Option<usize>,
    pub picking: Option<Picking>,
    pub error: Option<String>,
}

/// A symbol being picked for a row: its source or its target symbol.
#[derive(Debug, Clone, PartialEq)]
pub struct Picking {
    pub row: usize,
    pub target: bool,
    pub find: String,
    pub selected: Option<u32>,
}

impl Editor {
    /// Rechecks every row against the libraries (TRN-035).
    pub fn recheck(&mut self, rotation: Rotation) {
        self.statuses = match &self.libraries {
            Some((a, b)) => self
                .scheme
                .rows
                .iter()
                .map(|r| sc::check(r, a, b, Some(rotation)))
                .collect(),
            None => vec![Status::MissingSymbol; self.scheme.rows.len()],
        };
    }

    /// Enters the symbol picked: the source one in the variant the project uses, the target
    /// one in the variant that fits.
    pub fn take_symbol(&mut self, p: &Picking, number: u32, rotation: Rotation) {
        let Some(r) = self.scheme.rows.get_mut(p.row) else {
            return;
        };
        if !p.target {
            r.source = number;
            if let Some((_, v)) = self.used.iter().find(|(n, _)| *n == number) {
                r.source_variant = v.label().into();
            }
            return;
        }
        r.target = Some(number);
        let Some((a, b)) = &self.libraries else {
            return;
        };
        let variants = b.symbols.get(&number).map(|s| s.variants.keys());
        let fits = variants.into_iter().flatten().find(|v| {
            let row = Row {
                target_variant: v.label().into(),
                ..r.clone()
            };
            sc::check(&row, a, b, Some(rotation)) == Status::Ok
        });
        if let Some(v) = fits {
            r.target_variant = v.label().into();
        }
    }
}

impl AppState {
    /// The editor on row `row` of the Symbols step (TRN-036): its chosen scheme, or a new
    /// one for the pair.
    pub fn open_scheme_editor(&self, w: &Wizard, row: usize) -> Editor {
        let r = &w.libraries[row];
        let scheme = r
            .scheme()
            .cloned()
            .unwrap_or_else(|| empty(&r.source, &r.target));
        let mut e = Editor {
            scheme,
            libraries: None,
            used: BTreeSet::new(),
            statuses: Vec::new(),
            selected: None,
            picking: None,
            error: None,
        };
        self.load_editor_libraries(w, &mut e);
        e
    }

    /// Reads the libraries of the editor's scheme.
    pub fn load_editor_libraries(&self, w: &Wizard, e: &mut Editor) {
        e.libraries = None;
        e.error = None;
        e.used = self
            .session()
            .map(|s| seized_core::project_symbols::usage(&s.doc, &e.scheme.source_library).0)
            .unwrap_or_default();
        match (
            self.source_library(&e.scheme.source_library),
            self.target_library(w, &e.scheme.target_library),
        ) {
            (Ok(a), Ok(b)) => e.libraries = Some((a, b)),
            (Err(x), _) | (_, Err(x)) => e.error = Some(x),
        }
        e.recheck(w.rotation);
    }

    /// Imports a scheme file into the editor; one of the delivered ones, or an exported one.
    fn import_assignment_scheme(&self, w: &Wizard, e: &mut Editor) -> Result<(), String> {
        let Some(file) = self
            .picker
            .open_file(&self.assignment_schemes_dir(), FileKind::Scheme)
        else {
            return Ok(());
        };
        let io = |x: String| format!("{}: {x}", file.display());
        let text = std::fs::read_to_string(&file).map_err(|x| io(x.to_string()))?;
        let scheme = Scheme::from_toml(&text).map_err(io)?;
        // Another source library would leave the row being edited without its scheme.
        if !w
            .master
            .iter()
            .any(|r| r.kind == MasterKind::SymbolLibrary && r.name == scheme.source_library)
        {
            return Err(io(format!(
                "the project does not use library {}",
                scheme.source_library
            )));
        }
        e.scheme = scheme;
        e.selected = None;
        self.load_editor_libraries(w, e);
        Ok(())
    }

    fn export_assignment_scheme(&self, e: &Editor) -> Result<(), String> {
        let s = &e.scheme;
        let name = format!("{} to {}.toml", s.source_library, s.target_library);
        if let Some(file) = self
            .picker
            .save_file(&self.projects_dir, &name, FileKind::Scheme)
        {
            std::fs::write(&file, s.to_toml()).map_err(|x| format!("{}: {x}", file.display()))?;
        }
        Ok(())
    }
}

fn empty(source: &str, target: &str) -> Scheme {
    Scheme {
        name: format!("{source} to {target}"),
        source_library: source.to_string(),
        target_library: target.to_string(),
        individual: true,
        rows: Vec::new(),
    }
}

const COLUMNS: [&str; 9] = [
    "Source symbol",
    "Number",
    "Variant",
    "Description",
    "Target symbol",
    "Target number",
    "Target variant",
    "Target description",
    "Status",
];

/// What the table's menus and buttons ask for.
enum Ask {
    New(usize),
    Copy(usize),
    Delete(usize),
    Pick(usize, bool),
}

pub(super) fn window(state: &mut AppState, ctx: &egui::Context, i: &I18n, w: &mut Wizard) {
    let Some(mut e) = w.editor.take() else {
        return;
    };
    let mut answer = None;
    egui::Window::new(i.tr("Symbol assignment scheme"))
        .collapsible(false)
        .default_size([1000.0, 600.0])
        .show(ctx, |ui| {
            egui::Panel::bottom("std_scheme_buttons")
                .resizable(false)
                .show(ui, |ui| {
                    ui.add_space(4.0);
                    if let Some(x) = &e.error {
                        ui.colored_label(ui.visuals().error_fg_color, i.tr(x));
                    }
                    let faults = e.statuses.iter().filter(|s| **s != Status::Ok).count();
                    ui.label(format!(
                        "{}: {}   {}: {faults}",
                        i.tr("Assignments"),
                        e.statuses.len(),
                        i.tr("not OK"),
                    ));
                    answer = crate::app::ok_cancel(ui, i, "OK");
                });
            egui::CentralPanel::no_frame().show(ui, |ui| editor_ui(state, ui, i, w, &mut e));
        });
    picker_window(ctx, i, w.rotation, &mut e);
    match answer {
        Some(true) if e.scheme.name.trim().is_empty() => {
            e.error = Some("Enter the scheme's name".into());
        }
        Some(true) => {
            w.take_scheme(&e.scheme);
            state.check_libraries(w);
            return;
        }
        Some(false) => return,
        None => {}
    }
    w.editor = Some(e);
}

fn editor_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, w: &mut Wizard, e: &mut Editor) {
    let mut reload = scheme_bar(state, ui, i, w, e);
    reload |= library_bar(state, ui, i, w, e);
    if reload {
        e.selected = None;
        state.load_editor_libraries(w, e);
    }
    let mut ask = None;
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.menu_button(i.tr("Extras"), |ui| {
            let ready = e.libraries.is_some();
            if ui
                .add_enabled(
                    ready,
                    egui::Button::new(i.tr("Enter source symbols automatically")),
                )
                .clicked()
                && let Some((a, _)) = &e.libraries
            {
                sc::auto_fill(&mut e.scheme.rows, a);
                changed = true;
                ui.close();
            }
            if ui
                .add_enabled(
                    ready,
                    egui::Button::new(i.tr("Suggest matching target symbols")),
                )
                .clicked()
                && let Some((a, b)) = &e.libraries
            {
                sc::suggest(&mut e.scheme.rows, a, b, w.rotation);
                changed = true;
                ui.close();
            }
        });
        let selected = e.selected.filter(|k| *k < e.scheme.rows.len());
        if ui
            .button(i.tr("New row"))
            .on_hover_text(i.tr("An empty row; pick its symbols with …"))
            .clicked()
        {
            ask = Some(Ask::New(selected.map_or(e.scheme.rows.len(), |k| k + 1)));
        }
        if ui
            .add_enabled(selected.is_some(), egui::Button::new(i.tr("Delete row")))
            .clicked()
            && let Some(k) = selected
        {
            ask = Some(Ask::Delete(k));
        }
    });
    let symbol = |e: &Editor, target: bool, number: u32| -> Option<Symbol> {
        let (a, b) = e.libraries.as_ref()?;
        let lib = if target { b } else { a };
        lib.symbols.get(&number).cloned()
    };
    let text = |k: usize, c: usize| {
        let r = &e.scheme.rows[k];
        let of = |target: bool, f: fn(&Symbol) -> &str| {
            let number = if target { r.target } else { Some(r.source) };
            number
                .and_then(|n| {
                    let (a, b) = e.libraries.as_ref()?;
                    (if target { b } else { a }).symbols.get(&n)
                })
                .map(|s| f(s).to_string())
                .unwrap_or_default()
        };
        match c {
            0 => of(false, |s| &s.name),
            1 => format!("{:06}", r.source),
            2 => r.source_variant.clone(),
            3 => of(false, |s| &s.description),
            4 => of(true, |s| &s.name),
            5 => format!("{:06}", r.target.unwrap_or(0)),
            6 => r.target_variant.clone(),
            7 => of(true, |s| &s.description),
            _ => e
                .statuses
                .get(k)
                .map(|s| i.tr(s.label()).to_string())
                .unwrap_or_default(),
        }
    };
    let order = sorted(ui, "std_scheme_rows", e.scheme.rows.len(), text);
    let selected = e.selected;
    let mut select = None;
    let mut edited: Option<(usize, Row)> = None;
    let shown = &*e;
    table(
        state,
        ui,
        i,
        "std_scheme_rows",
        &COLUMNS,
        &order,
        selected,
        |ui, k, c| {
            let mut r = shown.scheme.rows[k].clone();
            let target = c >= 4;
            let response = match c {
                0 | 4 => {
                    if ui
                        .small_button("…")
                        .on_hover_text(i.tr("Pick a symbol"))
                        .clicked()
                    {
                        ask = Some(Ask::Pick(k, target));
                    }
                    ui.selectable_label(selected == Some(k), text(k, c))
                }
                1 => ui.add(egui::DragValue::new(&mut r.source).range(0..=999_999)),
                5 => {
                    let mut t = r.target.unwrap_or(0);
                    let response = ui.add(egui::DragValue::new(&mut t).range(0..=999_999));
                    r.target = (t > 0).then_some(t);
                    response
                }
                2 | 6 => {
                    let number = if target { r.target } else { Some(r.source) };
                    let mut all: Vec<VariantName> = number
                        .and_then(|n| symbol(shown, target, n))
                        .map(|s| s.variants.keys().copied().collect())
                        .unwrap_or_default();
                    // TRN-036: the source variants the project uses, when it uses any.
                    let used = |v: &VariantName| shown.used.contains(&(r.source, *v));
                    if !target && all.iter().any(used) {
                        all.retain(used);
                    }
                    let v = if target {
                        &mut r.target_variant
                    } else {
                        &mut r.source_variant
                    };
                    let combo = egui::ComboBox::from_id_salt(("std_variant", k, target))
                        .width(40.0)
                        .selected_text(v.as_str())
                        .show_ui(ui, |ui| {
                            for x in all {
                                ui.selectable_value(v, x.label().to_string(), x.label());
                            }
                        })
                        .response;
                    let (column, row) = (i.tr(COLUMNS[c]), (k + 1).to_string());
                    super::steps::named(&combo, egui::Role::ComboBox, column, &row);
                    combo
                }
                3 | 7 => ui.selectable_label(selected == Some(k), text(k, c)),
                _ => {
                    super::steps::status(
                        ui,
                        i,
                        shown.statuses.get(k).copied().unwrap_or(Status::NoTarget),
                    );
                    return;
                }
            };
            if matches!(c, 1 | 5) {
                super::steps::named(
                    &response,
                    egui::Role::SpinButton,
                    i.tr(COLUMNS[c]),
                    &(k + 1).to_string(),
                );
            }
            if response.clicked() {
                select = Some(k);
            }
            if r != shown.scheme.rows[k] {
                edited = Some((k, r));
            }
            response.context_menu(|ui| {
                for (label, what) in [
                    ("New row", Ask::New(k + 1)),
                    ("Copy row", Ask::Copy(k)),
                    ("Delete row", Ask::Delete(k)),
                    ("Pick the source symbol", Ask::Pick(k, false)),
                    ("Pick the target symbol", Ask::Pick(k, true)),
                ] {
                    if ui.button(i.tr(label)).clicked() {
                        ask = Some(what);
                        ui.close();
                    }
                }
            });
        },
    );
    if let Some((k, r)) = edited {
        e.scheme.rows[k] = r;
        changed = true;
    }
    if select.is_some() {
        e.selected = select;
    }
    match ask {
        Some(Ask::New(at)) => {
            let variant = VariantName::A.label().to_string();
            e.scheme.rows.insert(
                at,
                Row {
                    source_variant: variant.clone(),
                    target_variant: variant,
                    ..Row::default()
                },
            );
            e.selected = Some(at);
            changed = true;
        }
        Some(Ask::Copy(k)) => {
            let row = e.scheme.rows[k].clone();
            e.scheme.rows.insert(k + 1, row);
            e.selected = Some(k + 1);
            changed = true;
        }
        Some(Ask::Delete(k)) => {
            e.scheme.rows.remove(k);
            e.selected = None;
            changed = true;
        }
        Some(Ask::Pick(row, target)) => {
            let r = &e.scheme.rows[row];
            e.picking = Some(Picking {
                row,
                target,
                find: String::new(),
                selected: if target { r.target } else { Some(r.source) },
            });
        }
        None => {}
    }
    if changed {
        e.recheck(w.rotation);
    }
}

/// The scheme selector with its toolbar; true when another scheme is shown.
fn scheme_bar(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    w: &mut Wizard,
    e: &mut Editor,
) -> bool {
    let mut other = None;
    let mut result = Ok(());
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Scheme"));
        ui.text_edit_singleline(&mut e.scheme.name)
            .labelled_by(l.id);
        let offered = sc::offered(
            &w.schemes,
            &e.scheme.source_library,
            &e.scheme.target_library,
        );
        ui.menu_button("⏷", |ui| {
            for s in offered {
                if ui.button(&s.name).clicked() {
                    other = Some(s);
                    ui.close();
                }
            }
        })
        .response
        .on_hover_text(i.tr("Schemes of these two libraries"));
        if ui
            .button(i.tr("New scheme"))
            .on_hover_text(i.tr("An empty scheme of these two libraries"))
            .clicked()
        {
            other = Some(empty(&e.scheme.source_library, &e.scheme.target_library));
        }
        if ui.button(i.tr("Import…")).clicked() {
            result = state.import_assignment_scheme(w, e);
        }
        if ui.button(i.tr("Export…")).clicked() {
            result = state.export_assignment_scheme(e);
        }
    });
    if let Err(x) = result {
        e.error = Some(x);
    }
    let Some(s) = other else { return false };
    e.scheme = s;
    true
}

/// "Select source and target symbol library" (TRN-036): the libraries assigned individually,
/// and those to convert to; true when one changed.
fn library_bar(state: &AppState, ui: &mut egui::Ui, i: &I18n, w: &Wizard, e: &mut Editor) -> bool {
    let sources: Vec<String> = w.libraries.iter().map(|r| r.source.clone()).collect();
    let mut targets = state.available_symbol_libraries();
    for f in &w.files {
        if let Data::Library(l) = &f.data
            && !targets.contains(&l.name)
        {
            targets.push(l.name.clone());
        }
    }
    let mut changed = false;
    ui.horizontal(|ui| {
        for (label, lib, names, salt) in [
            (
                "Source library",
                &mut e.scheme.source_library,
                sources,
                "src",
            ),
            (
                "Target library",
                &mut e.scheme.target_library,
                targets,
                "tgt",
            ),
        ] {
            let l = ui.label(i.tr(label));
            egui::ComboBox::from_id_salt(("std_scheme_lib", salt))
                .selected_text(lib.as_str())
                .show_ui(ui, |ui| {
                    for n in names {
                        changed |= ui.selectable_value(lib, n.clone(), n).changed();
                    }
                })
                .response
                .labelled_by(l.id);
        }
    });
    changed
}

/// The library picker of a row's symbol, with the symbol's drawing and properties.
fn picker_window(ctx: &egui::Context, i: &I18n, rotation: Rotation, e: &mut Editor) {
    let Some(mut p) = e.picking.take() else {
        return;
    };
    let Some((a, b)) = &e.libraries else { return };
    let lib = if p.target { b } else { a };
    let (mut answer, mut chosen) = (None, false);
    egui::Window::new(i.tr("Pick a symbol"))
        .collapsible(false)
        .resizable(false)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.strong(lib.name.as_str());
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Find"));
                ui.text_edit_singleline(&mut p.find).labelled_by(l.id);
            });
            let find = p.find.to_lowercase();
            ui.horizontal_top(|ui| {
                egui::ScrollArea::vertical()
                    .id_salt("std_pick_list")
                    .max_height(360.0)
                    .show(ui, |ui| {
                        ui.set_width(320.0);
                        ui.vertical(|ui| {
                            for s in lib.symbols.values() {
                                let line = format!("{} {} {}", s.number, s.name, s.description);
                                if !line.to_lowercase().contains(&find) {
                                    continue;
                                }
                                let r = ui.selectable_label(p.selected == Some(s.number), line);
                                if r.clicked() || r.double_clicked() {
                                    p.selected = Some(s.number);
                                }
                                chosen |= r.double_clicked();
                            }
                        });
                    });
                ui.vertical(|ui| {
                    ui.set_width(300.0);
                    let Some(s) = p.selected.and_then(|n| lib.symbols.get(&n)) else {
                        ui.weak(i.tr("Select a symbol."));
                        return;
                    };
                    symbol_properties(ui, i, s);
                });
            });
            answer = crate::app::ok_cancel(ui, i, "OK");
        });
    match (answer, p.selected) {
        (Some(false), _) => {}
        _ if answer == Some(true) || chosen => {
            if let Some(number) = p.selected {
                e.take_symbol(&p, number, rotation);
                e.recheck(rotation);
            }
        }
        _ => e.picking = Some(p),
    }
}

/// A symbol's name, function definition, connection points and variants.
fn symbol_properties(ui: &mut egui::Ui, i: &I18n, s: &Symbol) {
    ui.strong(format!("{} {}", s.number, s.name));
    ui.label(&s.description);
    let function = s
        .function
        .as_deref()
        .and_then(|k| seized_core::function_definitions::library().get(k))
        .map_or_else(
            || i.tr("Without function definition").to_string(),
            |d| {
                d.path
                    .iter()
                    .map(|x| i.tr(x))
                    .collect::<Vec<_>>()
                    .join(" › ")
            },
        );
    ui.label(format!("{}: {function}", i.tr("Function definition")));
    ui.label(format!(
        "{}: {}",
        i.tr("Connection points"),
        s.point_count()
    ));
    egui::Grid::new("std_pick_variants")
        .num_columns(4)
        .show(ui, |ui| {
            for (k, (name, v)) in s.variants.iter().enumerate() {
                ui.vertical(|ui| {
                    crate::symbol_select_ui::preview(ui, v);
                    ui.small(name.label());
                });
                if k % 4 == 3 {
                    ui.end_row();
                }
            }
        });
}
