//! Reading the integration hub's source and choosing what of it is shown (ADR-0157; spec
//! HWS-041, HWS-047, HWS-051): an exchange file as it is, or an electrical project opened
//! read-only; step by step under a progress bar, then the data filter with the wire harnesses
//! and cable units beside the layout spaces.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::harness_exchange as hx;
use seized_core::harness_hub::{Filter, Source};
use seized_core::harness_panel_layout as pl;
use seized_core::settings::Settings;
use seized_store::project_file::{self, OpenMode};

use crate::harness_hub_ui::HubWindow;
use crate::harness_library_ui::Ask;
use crate::harness_panel_layout_ui::ImportDraft;
use crate::i18n::I18n;
use crate::state::AppState;

/// A source as read.
#[derive(Debug, Clone)]
pub struct Read {
    pub path: PathBuf,
    pub source: Source,
    /// The folder of a project; none for an exchange file.
    pub folder: Option<PathBuf>,
}

/// Reads a source one step after another, so that the progress bar moves between them.
struct Reader {
    path: PathBuf,
    step: usize,
    project: Option<(project_file::OpenProject, Settings)>,
    file: hx::File,
}

impl Reader {
    const STEPS: usize = 3;

    fn new(path: &Path) -> Reader {
        Reader {
            path: path.to_path_buf(),
            step: 0,
            project: None,
            file: hx::File::default(),
        }
    }

    /// Takes the next step; the source once all are done.
    fn step(&mut self, state: &AppState) -> Result<Option<Read>, String> {
        let at = |e: &dyn std::fmt::Display| format!("{}: {e}", self.path.display());
        self.step += 1;
        match (self.step, &self.project) {
            (1, _) if is_file(&self.path) => {
                let text = std::fs::read_to_string(&self.path).map_err(|e| at(&e))?;
                self.file = hx::File::read(&text)?;
                self.step = Reader::STEPS;
                Ok(Some(self.done(state, Vec::new())))
            }
            (1, _) => {
                self.project = Some(state.open_electrical_project(&self.path)?);
                Ok(None)
            }
            (2, Some((project, settings))) => {
                let format =
                    seized_core::value::DisplayFormat::from_settings(settings, state.lang.clone());
                let ctx =
                    seized_core::derived::Context::new(&project.session.doc, settings, format);
                self.file = hx::export(&ctx, &[], true, &project.name());
                Ok(None)
            }
            (_, Some((project, settings))) => {
                let structure = seized_core::page::PageStructure::from_settings(settings)?;
                let c = seized_core::device_tag::Completion::new(structure.syntax, settings);
                let layout = pl::read(&project.session.doc, &c);
                Ok(Some(self.done(state, layout)))
            }
            (_, None) => Err(at(&"cannot be read")),
        }
    }

    fn done(&mut self, state: &AppState, layout: Vec<pl::SourceSpace>) -> Read {
        let mut source = Source::new(std::mem::take(&mut self.file), layout);
        if !state
            .settings
            .bool(seized_core::harness_project_prefs::UNCONNECTED_PINS_SETTING)
        {
            seized_core::harness_hub_tags::connected_only(&mut source);
        }
        Read {
            path: self.path.clone(),
            source,
            folder: self.project.take().map(|(p, _)| p.path.clone()),
        }
    }
}

/// Whether `path` names an exchange file rather than a project.
fn is_file(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("json"))
}

/// The data filter that leaves nothing of the source out.
pub fn everything() -> Filter {
    Filter {
        all: true,
        unassigned: true,
        direct: true,
        prototypes: true,
        single_line: true,
        ..Filter::default()
    }
}

/// A source being read under the progress bar.
pub struct Reading {
    reader: Reader,
    /// For Manage sources, which shows it; else it takes the place of the loaded one.
    choose: bool,
    /// The bar was on the screen: the next step may hold everything up.
    shown: bool,
}

impl Reading {
    /// Update (HWS-041).
    pub fn update(path: &Path) -> Reading {
        Reading {
            reader: Reader::new(path),
            choose: false,
            shown: false,
        }
    }

    /// For the data filter of Manage sources.
    pub fn choose(path: &Path) -> Reading {
        Reading {
            choose: true,
            ..Reading::update(path)
        }
    }
}

/// Which of the data filter's tabs shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Tab {
    #[default]
    Groups,
    Spaces,
}

/// Import project and Manage sources (HWS-041, HWS-047).
#[derive(Default)]
pub struct Sources {
    path: String,
    filter: Filter,
    /// A loaded source keeps its path: another one takes Disconnect first.
    fixed: bool,
    tab: Tab,
    /// The source once read, and the import of its layout spaces.
    read: Option<(Read, ImportDraft)>,
    message: Option<String>,
}

impl Sources {
    /// Manage sources for the loaded source `path`.
    pub fn again(state: &AppState, path: &str) -> Sources {
        Sources {
            path: path.to_string(),
            filter: state
                .harness_hub
                .as_ref()
                .map(|h| h.filter.clone())
                .unwrap_or_default(),
            fixed: true,
            ..Sources::default()
        }
    }
}

impl AppState {
    /// Electrical project `path` opened read-only (ADR-0157), with its settings over the
    /// application's.
    pub(crate) fn open_electrical_project(
        &self,
        path: &Path,
    ) -> Result<(project_file::OpenProject, Settings), String> {
        let at = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
        let opened =
            project_file::open(path, OpenMode::ReadOnly, self.env.as_ref()).map_err(|e| at(&e))?;
        let mut settings = self.settings.clone();
        let db = seized_store::ProjectDb::open(&opened.db_path(), true).map_err(|e| at(&e))?;
        seized_store::settings_store::load_project_layer(&mut settings, &db);
        Ok((opened, settings))
    }

    /// Reads hub source `path` (ADR-0157).
    pub fn read_hub_source(&self, path: &Path) -> Result<Read, String> {
        let mut r = Reader::new(path);
        loop {
            if let Some(read) = r.step(self)? {
                return Ok(read);
            }
        }
    }

    /// Finish (HWS-047, HWS-051): the source with the data filter, then the chosen layout
    /// spaces into the open document.
    fn finish_hub_sources(
        &mut self,
        read: Read,
        filter: Filter,
        spaces: Option<ImportDraft>,
    ) -> Result<(), String> {
        self.use_hub_source(read, filter)?;
        let Some(d) = spaces else {
            return Ok(());
        };
        let sum = self.import_panel_layout(&d)?;
        self.status = format!(
            "{} {} / {}",
            self.i18n.tr("Panel layout: added / removed"),
            sum.added,
            sum.removed
        );
        if sum.unplaced.is_empty() {
            return Ok(());
        }
        Err(format!(
            "{} {}",
            self.i18n
                .tr("Not in the project's parts or the library, not placed:"),
            sum.unplaced.join(", ")
        ))
    }
}

/// The progress bar of the source being read (HWS-041); what was read for Update.
pub fn progress(
    state: &AppState,
    ctx: &egui::Context,
    i: &I18n,
    w: &mut HubWindow,
) -> Option<Result<Read, String>> {
    let r = w.reading.as_mut()?;
    egui::Modal::new(egui::Id::unique("harness_hub_progress")).show(ctx, |ui| {
        ui.label(i.tr("Reading the source"));
        let share = r.reader.step as f32 / Reader::STEPS as f32;
        ui.add(egui::ProgressBar::new(share).show_percentage());
    });
    ctx.request_repaint();
    if !std::mem::replace(&mut r.shown, true) {
        return None;
    }
    let out = match r.reader.step(state) {
        Ok(None) => return None,
        Ok(Some(read)) => Ok(read),
        Err(e) => Err(e),
    };
    let choose = r.choose;
    w.reading = None;
    if !choose {
        return Some(out);
    }
    if let Some(s) = &mut w.sources {
        match out {
            Ok(read) => {
                let d = ImportDraft::new(state, &read.source.layout);
                s.read = Some((read, d));
                s.message = None;
            }
            Err(e) => s.message = Some(e),
        }
    }
    None
}

/// Import project and Manage sources (HWS-041, HWS-047): the source and how it is read, then
/// the data filter.
pub fn window(
    state: &AppState,
    ctx: &egui::Context,
    i: &I18n,
    w: &mut HubWindow,
    ask: &mut Option<Ask>,
) {
    let Some(s) = &mut w.sources else { return };
    let mut open = true;
    let mut close = false;
    let mut read = None;
    let title = if s.fixed {
        "Manage sources"
    } else {
        "Import project"
    };
    egui::Window::new(i.tr(title))
        .id(egui::Id::unique("harness_hub_sources"))
        .open(&mut open)
        .default_width(460.0)
        .show(ctx, |ui| {
            if s.read.is_none() {
                properties(state, ui, i, s);
            } else {
                data_filter(ui, i, s);
            }
            if let Some(m) = &s.message {
                ui.colored_label(ui.visuals().warn_fg_color, m);
            }
            ui.separator();
            ui.horizontal(|ui| {
                match &s.read {
                    None => {
                        let some = !s.path.trim().is_empty();
                        if ui
                            .add_enabled(some, egui::Button::new(i.tr("Continue")))
                            .clicked()
                        {
                            read = Some(Reading::choose(Path::new(s.path.trim())));
                        }
                    }
                    Some((r, d)) => {
                        if ui.button(i.tr("Back")).clicked() {
                            s.read = None;
                        } else if ui.button(i.tr("Finish")).clicked() {
                            let (r, d) = (r.clone(), d.clone());
                            let filter = s.filter.clone();
                            let spaces = d.any().then_some(d);
                            *ask = Some(Box::new(move |s: &mut AppState| {
                                s.finish_hub_sources(r, filter, spaces)
                            }));
                            close = true;
                        }
                    }
                }
                if ui.button(i.tr("Cancel")).clicked() {
                    close = true;
                }
            });
        });
    if let Some(r) = read {
        w.reading = Some(r);
    }
    if close || !open {
        w.sources = None;
    }
}

/// The first page: the source and how its devices are taken.
fn properties(state: &AppState, ui: &mut egui::Ui, i: &I18n, s: &mut Sources) {
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Project or exchange file")).id;
        ui.add_enabled(!s.fixed, crate::widgets::text_field(&mut s.path, 260.0))
            .labelled_by(l);
        if ui
            .add_enabled(!s.fixed, egui::Button::new(i.tr("Browse…")))
            .clicked()
            && let Some(f) = state
                .picker
                .open_file(&state.projects_dir, crate::picker::FileKind::HubSource)
        {
            s.path = f.display().to_string();
        }
    });
    if s.fixed {
        ui.weak(i.tr("Another project or file is imported after Disconnect"));
    }
    ui.checkbox(&mut s.filter.prototypes, i.tr("Use rapid prototype parts"))
        .on_hover_text(i.tr("For what the source names no part of, or one the library lacks"));
    ui.checkbox(
        &mut s.filter.single_line,
        i.tr("Include single-line devices"),
    );
}

/// The second page: the wire harnesses and cable units, and the layout spaces.
fn data_filter(ui: &mut egui::Ui, i: &I18n, s: &mut Sources) {
    let Some((read, spaces)) = &mut s.read else {
        return;
    };
    ui.horizontal(|ui| {
        ui.selectable_value(
            &mut s.tab,
            Tab::Groups,
            i.tr("Wire harnesses and cable units"),
        );
        // HWS-051: an exchange file carries no layout.
        ui.add_enabled_ui(read.folder.is_some(), |ui| {
            ui.selectable_value(&mut s.tab, Tab::Spaces, i.tr("Layout spaces"))
                .on_disabled_hover_text(i.tr("An exchange file has no layout spaces"));
        });
    });
    ui.separator();
    if s.tab == Tab::Spaces && read.folder.is_some() {
        crate::harness_panel_layout_ui::import_options(ui, i, spaces);
        return;
    }
    let f = &mut s.filter;
    ui.checkbox(&mut f.all, i.tr("All wire harnesses and cable units"));
    if !f.all {
        let (harnesses, units) = read.source.group_names();
        egui::ScrollArea::vertical()
            .max_height(200.0)
            .show(ui, |ui| {
                for (names, title, chosen) in [
                    (harnesses, "Wire harnesses", &mut f.harnesses),
                    (units, "Cable units", &mut f.units),
                ] {
                    if names.is_empty() {
                        continue;
                    }
                    ui.strong(i.tr(title));
                    for n in names {
                        member(ui, chosen, &n, &n);
                    }
                }
            });
    }
    for (v, label) in [
        (
            &mut f.unassigned,
            "Include objects not assigned to a wire harness or cable unit",
        ),
        (&mut f.direct, "Include direct connections"),
        (
            &mut f.existing,
            "Include existing objects not in project data",
        ),
    ] {
        ui.checkbox(v, i.tr(label));
    }
}

/// A checkbox labelled `label` for whether `set` holds `key`.
pub(crate) fn member(ui: &mut egui::Ui, set: &mut BTreeSet<String>, key: &str, label: &str) {
    let mut on = set.contains(key);
    if ui.checkbox(&mut on, label).changed() {
        if on {
            set.insert(key.to_string());
        } else {
            set.remove(key);
        }
    }
}
