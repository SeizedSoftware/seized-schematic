//! The change-of-standard wizard (T7.38, T7.39, ADR-0115; spec TRN-031…038): steps
//! Project, Rotation/flipping, Master data, Symbols, Structure and Numbering; Finish writes
//! the converted copy, opens it and remembers the assignments used for later runs.

use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::action::ActionRegistry;
use seized_core::standard_change::{
    self as sc, MasterKind, Options, Rotation, Row, Scheme, Status, StoredMaster,
};
use seized_core::symbol::SymbolLibrary;
use seized_core::value::Value;
use seized_store::project_file::OpenMode;
use seized_store::symbol_store;

use crate::state::AppState;

/// The wizard's steps (TRN-031), in order.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Step {
    #[default]
    Project,
    Rotation,
    MasterData,
    Symbols,
    Structure,
    Numbering,
}

impl Step {
    const ALL: [Step; 6] = [
        Step::Project,
        Step::Rotation,
        Step::MasterData,
        Step::Symbols,
        Step::Structure,
        Step::Numbering,
    ];

    fn label(self) -> &'static str {
        match self {
            Step::Project => "Project",
            Step::Rotation => "Rotation/flipping",
            Step::MasterData => "Master data",
            Step::Symbols => "Symbols",
            Step::Structure => "Structure",
            Step::Numbering => "Numbering",
        }
    }
}

/// A row of the Symbols step (TRN-036): a library the project uses, what it converts to.
#[derive(Debug, Clone, PartialEq)]
pub struct LibraryRow {
    pub source: String,
    /// The schemes offered for it (stored and delivered ones, and those made in this run).
    pub offered: Vec<Scheme>,
    /// The scheme chosen from `offered`; none substitutes `target` as a whole, or keeps
    /// the library when `target` is empty.
    pub chosen: Option<usize>,
    pub target: String,
}

impl LibraryRow {
    /// The scheme this row converts by, if any.
    pub fn scheme(&self) -> Option<Scheme> {
        if let Some(s) = self.chosen.and_then(|k| self.offered.get(k)) {
            return Some(s.clone());
        }
        let target = self.target.trim();
        (!target.is_empty() && target != self.source).then(|| Scheme {
            name: String::new(),
            source_library: self.source.clone(),
            target_library: target.to_string(),
            individual: false,
            rows: Vec::new(),
        })
    }
}

/// The assignment scheme editor (TRN-036), on a row of the Symbols step.
#[derive(Debug, Clone, PartialEq)]
pub struct Editor {
    pub row: usize,
    pub scheme: Scheme,
    /// The two libraries, read from the symbol libraries folder, for checking rows.
    pub libraries: Option<(SymbolLibrary, SymbolLibrary)>,
    pub statuses: Vec<Status>,
    pub selected: Option<usize>,
    pub error: Option<String>,
}

impl Editor {
    /// Rechecks every row against the libraries (TRN-035).
    pub fn recheck(&mut self) {
        self.statuses = match &self.libraries {
            Some((a, b)) => self
                .scheme
                .rows
                .iter()
                .map(|r| sc::check(r, a, b))
                .collect(),
            None => vec![Status::MissingSymbol; self.scheme.rows.len()],
        };
    }
}

/// The wizard's data.
#[derive(Debug, Clone, PartialEq)]
pub struct Wizard {
    pub step: Step,
    pub source: PathBuf,
    pub target_name: String,
    pub target_dir: String,
    pub source_properties: bool,
    pub basic_project: String,
    pub rotation: Rotation,
    /// What the project uses (TRN-034), with the new name typed (empty: copied unchanged).
    pub master: Vec<(MasterKind, String, String)>,
    pub libraries: Vec<LibraryRow>,
    pub editor: Option<Editor>,
    /// The target's page structure scheme (TRN-037); empty keeps the source's.
    pub page_scheme: String,
    /// Renumber the target's devices with the online numbering formats (TRN-038).
    pub renumber: bool,
    pub error: Option<String>,
}

/// The stored assignments dialog (TRN-038).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StoredDialog {
    pub master: Vec<StoredMaster>,
    pub schemes: Vec<Scheme>,
}

impl AppState {
    fn stored_master(&self) -> Vec<StoredMaster> {
        sc::stored_master(&self.settings.text(sc::STORED_MASTER_SETTING))
    }

    fn stored_schemes(&self) -> Vec<Scheme> {
        sc::stored_schemes(&self.settings.text(sc::STORED_SCHEMES_SETTING))
    }

    /// Opens the wizard on the open project (TRN-031: a project must be open), starting
    /// from the stored assignments (TRN-038).
    pub fn open_standard_change(&mut self) -> Result<(), String> {
        let p = self.project.as_ref().ok_or("no project is open")?;
        // TRN-036: the delivered IEC-to-NFPA scheme's libraries are there to choose.
        symbol_store::install_delivered(&self.symbols_dir)?;
        let source = p.path.clone();
        let name = seized_store::project_file::project_name(p);
        let doc = &p.session.doc;
        let frame = self
            .settings
            .text(seized_core::plot_frame::STANDARD_FRAME_SETTING);
        let mut master: Vec<(MasterKind, String, String)> = sc::master_data(doc, &frame)
            .into_iter()
            .map(|(k, n)| (k, n, String::new()))
            .collect();
        sc::prefill(&mut master, &self.stored_master());
        let stored = self.stored_schemes();
        let libraries = seized_core::project_symbols::libraries(doc)
            .into_iter()
            .map(|l| {
                let offered = sc::offered(&stored, &l.name);
                LibraryRow {
                    chosen: None,
                    target: String::new(),
                    offered,
                    source: l.name,
                }
            })
            .collect();
        self.standard_change = Some(Wizard {
            step: Step::Project,
            source,
            target_name: format!("{name}_converted"),
            target_dir: self.projects_dir.display().to_string(),
            source_properties: true,
            basic_project: String::new(),
            rotation: Rotation::None,
            master,
            libraries,
            editor: None,
            page_scheme: String::new(),
            renumber: false,
            error: None,
        });
        Ok(())
    }

    /// The libraries in the symbol libraries folder and the delivered ones.
    pub fn available_symbol_libraries(&self) -> Vec<String> {
        symbol_store::available(&self.symbols_dir)
    }

    fn load_symbol_library(&self, name: &str) -> Result<SymbolLibrary, String> {
        symbol_store::load_named(&self.symbols_dir, name)
    }

    /// The scheme editor on row `row` (TRN-036): its chosen scheme, or a new one to the
    /// row's target library.
    pub fn open_scheme_editor(&self, w: &Wizard, row: usize) -> Result<Editor, String> {
        let r = w.libraries.get(row).ok_or("no such library row")?;
        let scheme = match r.chosen.and_then(|k| r.offered.get(k)) {
            Some(s) => s.clone(),
            None => Scheme {
                name: format!("{} to {}", r.source, r.target.trim()),
                source_library: r.source.clone(),
                target_library: r.target.trim().to_string(),
                individual: true,
                rows: Vec::new(),
            },
        };
        let mut e = Editor {
            row,
            scheme,
            libraries: None,
            statuses: Vec::new(),
            selected: None,
            error: None,
        };
        self.load_editor_libraries(&mut e);
        Ok(e)
    }

    /// Reads the editor's two libraries (Extras › Select source and target symbol library).
    pub fn load_editor_libraries(&self, e: &mut Editor) {
        e.libraries = None;
        e.error = None;
        match (
            self.load_symbol_library(&e.scheme.source_library),
            self.load_symbol_library(&e.scheme.target_library),
        ) {
            (Ok(a), Ok(b)) => e.libraries = Some((a, b)),
            (Err(x), _) | (_, Err(x)) => e.error = Some(x),
        }
        e.recheck();
    }

    /// Save then OK (TRN-036): the scheme is offered on its row, and chosen.
    pub fn save_scheme(w: &mut Wizard, e: &Editor) -> Result<(), String> {
        if e.scheme.name.trim().is_empty() {
            return Err("Enter the scheme's name".into());
        }
        let r = w.libraries.get_mut(e.row).ok_or("no such library row")?;
        let k = match r.offered.iter().position(|s| s.name == e.scheme.name) {
            Some(k) => {
                r.offered[k] = e.scheme.clone();
                k
            }
            None => {
                r.offered.push(e.scheme.clone());
                r.offered.len() - 1
            }
        };
        r.chosen = Some(k);
        r.target.clone_from(&e.scheme.target_library);
        Ok(())
    }

    /// Finish (TRN-031): the converted copy written and opened; the source is only read.
    /// The assignments used are remembered (TRN-038) and, when asked, the target's devices
    /// renumbered.
    pub fn finish_standard_change(&mut self, w: &Wizard) -> Result<PathBuf, String> {
        let name = w.target_name.trim();
        if name.is_empty() {
            return Err("Enter the target project's name".into());
        }
        if !w.source_properties && w.basic_project.trim().is_empty() {
            return Err("Choose the basic project the project properties come from".into());
        }
        let schemes: Vec<Scheme> = w.libraries.iter().filter_map(LibraryRow::scheme).collect();
        let mut libraries = Vec::new();
        for s in &schemes {
            for l in [&s.source_library, &s.target_library] {
                if !libraries.iter().any(|x: &SymbolLibrary| &x.name == l) {
                    libraries.push(self.load_symbol_library(l)?);
                }
            }
        }
        let page_scheme = if w.page_scheme.is_empty() {
            None
        } else {
            let s = self
                .page_schemes
                .get(&w.page_scheme)
                .ok_or_else(|| format!("No page structure scheme {}", w.page_scheme))?;
            Some(crate::state::page_scheme_of(s)?.to_text())
        };
        let options = Options {
            source_properties: w.source_properties,
            rotation: w.rotation,
            replacements: w.master.clone(),
            schemes: schemes.clone(),
            libraries,
            page_scheme,
        };
        let basic =
            (!w.basic_project.trim().is_empty()).then(|| PathBuf::from(w.basic_project.trim()));
        let target = seized_store::basic_project::change_standard(
            &w.source,
            Path::new(w.target_dir.trim()),
            name,
            basic.as_deref(),
            &options,
            self.env.as_ref(),
        )
        .map_err(|e| e.to_string())?;
        let path = target.path.clone();
        drop(target);
        // TRN-038: what this run used is offered in every later one.
        let mut master = self.stored_master();
        let today = seized_core::datetime::iso_date(self.env.now());
        sc::remember_master(&mut master, &w.master, &today);
        let mut stored = self.stored_schemes();
        sc::remember_schemes(
            &mut stored,
            &schemes
                .iter()
                .filter(|s| s.individual)
                .cloned()
                .collect::<Vec<_>>(),
        );
        self.set_user_assignments(&master, &stored)?;
        self.open_project_confirmed(&path, OpenMode::Default)?;
        if w.renumber {
            let mut d = self.device_numbering_dialog(Vec::new())?;
            d.entire_project = true;
            self.numbering_rows(&mut d)?;
            let proposals = self.numbering_preview(&d)?;
            self.apply_device_numbering(&d, &proposals)?;
        }
        self.status = format!("Converted to {}", path.display());
        Ok(path)
    }

    fn set_user_assignments(
        &mut self,
        master: &[StoredMaster],
        schemes: &[Scheme],
    ) -> Result<(), String> {
        for (key, text) in [
            (sc::STORED_MASTER_SETTING, sc::write_stored(master)),
            (sc::STORED_SCHEMES_SETTING, sc::write_stored(schemes)),
        ] {
            if text != self.settings.text(key) {
                self.set_setting(key, Value::Text(text))?;
            }
        }
        Ok(())
    }

    /// The stored assignments dialog (TRN-038).
    pub fn open_stored_assignments(&mut self) {
        self.stored_assignments = Some(StoredDialog {
            master: self.stored_master(),
            schemes: self.stored_schemes(),
        });
    }

    /// Deletes stored rows (TRN-038): gone for every later run, in every project.
    pub fn apply_stored_assignments(&mut self, d: &StoredDialog) -> Result<(), String> {
        self.set_user_assignments(&d.master, &d.schemes)
    }
}

/// The scheme editor's window (TRN-036); true when it closes.
fn editor_ui(state: &AppState, ui: &mut egui::Ui, w: &mut Wizard) -> bool {
    let i = state.i18n.clone();
    let Some(e) = w.editor.as_mut() else {
        return true;
    };
    let mut changed = false;
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Scheme"));
        ui.text_edit_singleline(&mut e.scheme.name)
            .labelled_by(l.id);
    });
    let available = state.available_symbol_libraries();
    let mut reload = false;
    egui::Grid::new("std_scheme_libs")
        .num_columns(2)
        .show(ui, |ui| {
            for (label, lib, salt) in [
                ("Source library", &mut e.scheme.source_library, "src"),
                ("Target library", &mut e.scheme.target_library, "tgt"),
            ] {
                ui.label(i.tr(label));
                egui::ComboBox::from_id_salt(("std_scheme_lib", salt))
                    .selected_text(lib.as_str())
                    .show_ui(ui, |ui| {
                        for a in &available {
                            reload |= ui.selectable_value(lib, a.clone(), a).changed();
                        }
                    });
                ui.end_row();
            }
        });
    if reload {
        state.load_editor_libraries(e);
    }
    ui.horizontal(|ui| {
        ui.menu_button(i.tr("Extras"), |ui| {
            if let Some((a, b)) = &e.libraries {
                if ui
                    .button(i.tr("Enter source symbols automatically"))
                    .clicked()
                {
                    sc::auto_fill(&mut e.scheme.rows, a);
                    changed = true;
                }
                if ui.button(i.tr("Suggest matching target symbols")).clicked() {
                    sc::suggest(&mut e.scheme.rows, a, b);
                    changed = true;
                }
            }
        });
        if ui.button(i.tr("New")).clicked() {
            e.scheme.rows.push(Row::default());
            changed = true;
        }
        if ui
            .add_enabled(e.selected.is_some(), egui::Button::new(i.tr("Delete")))
            .clicked()
            && let Some(k) = e.selected.take()
            && k < e.scheme.rows.len()
        {
            e.scheme.rows.remove(k);
            changed = true;
        }
    });
    egui::ScrollArea::vertical()
        .max_height(320.0)
        .show(ui, |ui| {
            egui::Grid::new("std_scheme_rows")
                .striped(true)
                .num_columns(6)
                .show(ui, |ui| {
                    for h in [
                        "",
                        "Source symbol",
                        "Variant",
                        "Target symbol",
                        "Variant",
                        "Status",
                    ] {
                        ui.strong(i.tr(h));
                    }
                    ui.end_row();
                    for (k, r) in e.scheme.rows.iter_mut().enumerate() {
                        if ui.radio(e.selected == Some(k), "").clicked() {
                            e.selected = Some(k);
                        }
                        changed |= ui.add(egui::DragValue::new(&mut r.source)).changed();
                        changed |= ui
                            .add(
                                egui::TextEdit::singleline(&mut r.source_variant)
                                    .desired_width(30.0),
                            )
                            .changed();
                        let mut t = r.target.unwrap_or(0);
                        if ui.add(egui::DragValue::new(&mut t)).changed() {
                            r.target = (t > 0).then_some(t);
                            changed = true;
                        }
                        changed |= ui
                            .add(
                                egui::TextEdit::singleline(&mut r.target_variant)
                                    .desired_width(30.0),
                            )
                            .changed();
                        let s = e.statuses.get(k).copied().unwrap_or(Status::NoTarget);
                        if s == Status::Ok {
                            ui.label(i.tr(s.label()));
                        } else {
                            ui.colored_label(ui.visuals().warn_fg_color, i.tr(s.label()));
                        }
                        ui.end_row();
                    }
                });
        });
    if changed {
        e.recheck();
    }
    if let Some(x) = &e.error {
        ui.colored_label(ui.visuals().error_fg_color, x);
    }
    let mut close = false;
    ui.horizontal(|ui| {
        if ui.button(i.tr("OK")).clicked() {
            let e = w.editor.clone().expect("open");
            match AppState::save_scheme(w, &e) {
                Ok(()) => close = true,
                Err(x) => w.editor.as_mut().expect("open").error = Some(x),
            }
        }
        close |= ui.button(i.tr("Cancel")).clicked();
    });
    close
}

/// The wizard's window.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    stored_window(state, ctx);
    let Some(mut w) = state.standard_change.take() else {
        return;
    };
    let i = state.i18n.clone();
    if w.editor.is_some() {
        let mut open = true;
        egui::Window::new(i.tr("Symbol assignment scheme"))
            .collapsible(false)
            .show(ctx, |ui| open = !editor_ui(state, ui, &mut w));
        if !open {
            w.editor = None;
        }
        state.standard_change = Some(w);
        return;
    }
    let (mut finish, mut cancel, mut edit) = (false, false, None);
    egui::Window::new(i.tr("Change of standard"))
        .collapsible(false)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                for s in Step::ALL {
                    ui.selectable_value(&mut w.step, s, i.tr(s.label()));
                }
            });
            ui.separator();
            match w.step {
                Step::Project => {
                    egui::Grid::new("std_project").num_columns(2).show(ui, |ui| {
                        ui.label(i.tr("Source project"));
                        ui.label(w.source.display().to_string());
                        ui.end_row();
                        let l = ui.label(i.tr("Target project"));
                        ui.text_edit_singleline(&mut w.target_name).labelled_by(l.id);
                        ui.end_row();
                        let l = ui.label(i.tr("Storage location"));
                        ui.text_edit_singleline(&mut w.target_dir).labelled_by(l.id);
                        ui.end_row();
                    });
                    ui.checkbox(
                        &mut w.source_properties,
                        i.tr("Apply project properties from the source project"),
                    );
                }
                Step::Rotation => {
                    ui.horizontal(|ui| {
                        let l = ui.label(i.tr("Basic project"));
                        ui.text_edit_singleline(&mut w.basic_project).labelled_by(l.id);
                    });
                    for r in Rotation::ALL {
                        ui.radio_value(&mut w.rotation, r, i.tr(r.label()));
                    }
                    ui.label(i.tr(
                        "Graphics, panel layout, fluid power, P&I diagram and report pages are never rotated",
                    ));
                }
                Step::MasterData => {
                    egui::Grid::new("std_master").striped(true).num_columns(3).show(ui, |ui| {
                        for h in ["Name", "Type", "New name"] {
                            ui.strong(i.tr(h));
                        }
                        ui.end_row();
                        for (k, (kind, name, new)) in w.master.iter_mut().enumerate() {
                            ui.label(name.as_str());
                            ui.label(i.tr(kind.label()));
                            ui.add(egui::TextEdit::singleline(new).id_salt(("std_new", k)));
                            ui.end_row();
                        }
                    });
                }
                Step::Symbols => {
                    let available = state.available_symbol_libraries();
                    egui::Grid::new("std_symbols").striped(true).num_columns(4).show(ui, |ui| {
                        for h in ["Source library", "Target library", "Scheme", ""] {
                            ui.strong(i.tr(h));
                        }
                        ui.end_row();
                        for (k, r) in w.libraries.iter_mut().enumerate() {
                            ui.label(r.source.as_str());
                            egui::ComboBox::from_id_salt(("std_target", k))
                                .selected_text(r.target.as_str())
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut r.target, String::new(), "—");
                                    for a in available.iter().filter(|a| **a != r.source) {
                                        ui.selectable_value(&mut r.target, a.clone(), a);
                                    }
                                });
                            let none = i.tr("Whole library").to_string();
                            let text = r
                                .chosen
                                .and_then(|c| r.offered.get(c))
                                .map_or(none.clone(), |s| s.name.clone());
                            let mut chosen = r.chosen;
                            egui::ComboBox::from_id_salt(("std_scheme", k))
                                .selected_text(text)
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut chosen, None, none);
                                    for (c, s) in r.offered.iter().enumerate() {
                                        ui.selectable_value(&mut chosen, Some(c), &s.name);
                                    }
                                });
                            if chosen != r.chosen {
                                r.chosen = chosen;
                                if let Some(s) = chosen.and_then(|c| r.offered.get(c)) {
                                    r.target.clone_from(&s.target_library);
                                }
                            }
                            if ui.button(i.tr("Scheme…")).clicked() {
                                edit = Some(k);
                            }
                            ui.end_row();
                        }
                    });
                }
                Step::Structure => {
                    ui.horizontal(|ui| {
                        let l = ui.label(i.tr("Page structure"));
                        let keep = i.tr("As in the source project").to_string();
                        let text = if w.page_scheme.is_empty() {
                            keep.clone()
                        } else {
                            w.page_scheme.clone()
                        };
                        egui::ComboBox::from_id_salt("std_page_scheme")
                            .selected_text(text)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut w.page_scheme, String::new(), keep);
                                for n in state.page_schemes.names() {
                                    ui.selectable_value(&mut w.page_scheme, n.to_string(), n);
                                }
                            })
                            .response
                            .labelled_by(l.id);
                    });
                }
                Step::Numbering => {
                    ui.checkbox(&mut w.renumber, i.tr("Renumber devices"));
                    ui.label(i.tr(
                        "Devices are numbered with the online numbering formats of the device numbering settings",
                    ));
                }
            }
            if let Some(e) = &w.error {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            ui.horizontal(|ui| {
                let at = Step::ALL.iter().position(|s| *s == w.step).unwrap_or(0);
                if ui
                    .add_enabled(at + 1 < Step::ALL.len(), egui::Button::new(i.tr("Next")))
                    .clicked()
                {
                    w.step = Step::ALL[at + 1];
                }
                finish = ui.button(i.tr("Finish")).clicked();
                cancel = ui.button(i.tr("Cancel")).clicked();
            });
        });
    if let Some(k) = edit {
        match state.open_scheme_editor(&w, k) {
            Ok(e) => w.editor = Some(e),
            Err(e) => w.error = Some(e),
        }
    }
    if finish {
        match state.finish_standard_change(&w) {
            Ok(_) => return,
            Err(e) => w.error = Some(e),
        }
    }
    if !cancel {
        state.standard_change = Some(w);
    }
}

/// The stored assignments window (TRN-038): rows deleted here are gone for every project.
fn stored_window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.stored_assignments.take() else {
        return;
    };
    let i = state.i18n.clone();
    let (mut ok, mut cancel) = (false, false);
    egui::Window::new(i.tr("Stored assignments"))
        .collapsible(false)
        .show(ctx, |ui| {
            ui.strong(i.tr("Master data"));
            let mut delete = None;
            egui::Grid::new("std_stored_master")
                .striped(true)
                .num_columns(5)
                .show(ui, |ui| {
                    for h in ["Name", "Type", "Date", "New name", ""] {
                        ui.strong(i.tr(h));
                    }
                    ui.end_row();
                    for (k, s) in d.master.iter().enumerate() {
                        ui.label(s.name.as_str());
                        ui.label(i.tr(s.kind.label()));
                        ui.label(s.date.as_str());
                        ui.label(s.new_name.as_str());
                        if ui.button(i.tr("Delete")).clicked() {
                            delete = Some(k);
                        }
                        ui.end_row();
                    }
                });
            if let Some(k) = delete {
                d.master.remove(k);
            }
            ui.separator();
            ui.strong(i.tr("Symbol assignment schemes"));
            let mut delete = None;
            egui::Grid::new("std_stored_schemes")
                .striped(true)
                .num_columns(4)
                .show(ui, |ui| {
                    for h in ["Source library", "Target library", "Scheme", ""] {
                        ui.strong(i.tr(h));
                    }
                    ui.end_row();
                    for (k, s) in d.schemes.iter().enumerate() {
                        ui.label(s.source_library.as_str());
                        ui.label(s.target_library.as_str());
                        ui.label(s.name.as_str());
                        if ui.button(i.tr("Delete")).clicked() {
                            delete = Some(k);
                        }
                        ui.end_row();
                    }
                });
            if let Some(k) = delete {
                d.schemes.remove(k);
            }
            ui.horizontal(|ui| {
                ok = ui.button(i.tr("OK")).clicked();
                cancel = ui.button(i.tr("Cancel")).clicked();
            });
        });
    if ok {
        if let Err(e) = state.apply_stored_assignments(&d) {
            state.report_error(e);
        }
        return;
    }
    if !cancel {
        state.stored_assignments = Some(d);
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    r.register(
        seized_core::action::ActionDef::new(
            "project.change_standard",
            "Change of standard…",
            "Make a converted copy of the project for another standard: properties, rotation, plot frames, forms, symbols, structure and numbering",
        )
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, _| s.open_standard_change().map_err(crate::actions::fail),
    );
    r.enabled_when("project.change_standard", AppState::has_project);
    r.register(
        seized_core::action::ActionDef::new(
            "settings.change_standard_assignments",
            "Stored change-of-standard assignments…",
            "The master data assignments and symbol schemes the change of standard reuses; deleted rows are gone for every project",
        )
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, _| {
            s.open_stored_assignments();
            Ok(())
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    #[test]
    fn the_wizard_converts_a_copy_and_opens_it() {
        // TRN-031 through the app: Finish opens a new project, the source still there.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let source = s.project.as_ref().unwrap().path.clone();
        s.open_standard_change().unwrap();
        let mut w = s.standard_change.clone().unwrap();
        w.target_dir = tmp.path().display().to_string();
        w.target_name = "P_NFPA".into();
        w.rotation = Rotation::Ccw90;
        let path = s.finish_standard_change(&w).unwrap();
        assert!(path.is_file());
        assert!(source.is_file());
        assert_eq!(s.project.as_ref().unwrap().path, path);
        // Without the source's properties, a basic project is needed.
        let mut w2 = w.clone();
        w2.source_properties = false;
        w2.target_name = "P2".into();
        assert!(s.finish_standard_change(&w2).is_err());
    }

    #[test]
    fn a_deleted_stored_assignment_no_longer_appears() {
        // TRN-038: a run's replacement is offered in the next run until deleted.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let source = s.project.as_ref().unwrap().path.clone();
        s.open_standard_change().unwrap();
        let mut w = s.standard_change.clone().unwrap();
        assert!(!w.master.is_empty(), "the project's plot frame is listed");
        w.master[0].2 = "NFPA_frame".into();
        w.target_dir = tmp.path().display().to_string();
        w.target_name = "P_1".into();
        s.finish_standard_change(&w).unwrap();
        s.open_project_confirmed(&source, OpenMode::Default)
            .unwrap();
        s.open_standard_change().unwrap();
        let again = s.standard_change.clone().unwrap();
        assert_eq!(again.master[0].2, "NFPA_frame", "stored and prefilled");
        s.open_stored_assignments();
        let mut d = s.stored_assignments.clone().unwrap();
        assert_eq!(d.master.len(), 1);
        d.master.clear();
        s.apply_stored_assignments(&d).unwrap();
        s.open_standard_change().unwrap();
        let after = s.standard_change.clone().unwrap();
        assert!(
            after.master[0].2.is_empty(),
            "the deleted assignment is gone"
        );
    }

    #[test]
    fn an_iec_project_converts_to_nfpa_symbols() {
        // TRN-036 through the app: the delivered IEC-to-NFPA scheme is offered for the
        // starter library and converts its components.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        symbol_store::install_delivered(&s.symbols_dir).unwrap();
        let lib = seized_core::symbol_starter::library();
        let p = s.project.as_mut().unwrap();
        if !seized_core::project_symbols::libraries(&p.session.doc)
            .iter()
            .any(|l| l.name == lib.name)
        {
            let (_, changes) =
                seized_core::project_symbols::add(&p.session.doc, p.root, &lib).unwrap();
            p.session
                .commit_edit(
                    "Add library",
                    seized_core::command::Edit {
                        user: changes,
                        system: Vec::new(),
                    },
                )
                .unwrap();
        }
        s.open_standard_change().unwrap();
        let mut w = s.standard_change.clone().unwrap();
        let row = w
            .libraries
            .iter()
            .position(|r| r.source == seized_core::symbol_starter::NAME)
            .unwrap();
        let k = w.libraries[row]
            .offered
            .iter()
            .position(|x| x.target_library == seized_core::symbol_starter::NFPA_NAME)
            .expect("the delivered scheme is offered");
        w.libraries[row].chosen = Some(k);
        w.target_dir = tmp.path().display().to_string();
        w.target_name = "P_NFPA".into();
        s.finish_standard_change(&w).unwrap();
        let doc = &s.project.as_ref().unwrap().session.doc;
        assert!(
            seized_core::project_symbols::libraries(doc)
                .iter()
                .any(|l| l.name == seized_core::symbol_starter::NFPA_NAME)
        );
        // The used scheme is stored for later runs (TRN-038).
        assert!(
            s.stored_schemes()
                .iter()
                .any(|x| x.target_library == seized_core::symbol_starter::NFPA_NAME)
        );
    }
}
