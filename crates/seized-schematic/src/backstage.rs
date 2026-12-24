//! Backstage view (File tab): project and application commands on the left, the chosen
//! command's page on the right (T0.11; spec UI-014, UI-006, PRJ-014).
//!
//! Editing inside a project never happens here; that is the main window's job.

use std::path::{Path, PathBuf};

use eframe::egui::{self, RichText};
use seized_core::action::ActionContext;
use seized_core::{APP_NAME, APP_VERSION};
use seized_store::project_file::{OpenMode, project_name};

use crate::app::SeizedSchematicApp;
use crate::state::AppState;

/// The page shown right of the command area.
#[derive(Debug, Clone, PartialEq)]
pub enum Page {
    /// The active project's Properties and Statistics.
    Info(crate::info_page::InfoPage),
    /// Create-project page (PRJ-006).
    New(NewProject),
    /// Recent and pinned projects, a path with Browse, open mode and a preview (PRJ-009).
    Open {
        path: String,
        mode: OpenMode,
        error: Option<String>,
    },
    /// Confirmation before the active project is moved to the trash.
    Delete {
        error: Option<String>,
    },
    /// Saves the active project as a basic project (PRJ-008).
    SaveBasic {
        name: String,
        dir: String,
        error: Option<String>,
    },
    Help,
}

/// Which page an entry of the command area shows (pages are rebuilt fresh when chosen).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PageKind {
    Info,
    New,
    Open,
    Delete,
    SaveBasic,
    Help,
}

/// The Create-project page's fields (PRJ-006).
#[derive(Debug, Clone, PartialEq)]
pub struct NewProject {
    pub dir: String,
    pub name: String,
    /// Basic project to create from; empty creates an empty project.
    pub basic: String,
    pub stamp: StampOptions,
    pub error: Option<String>,
}

/// "Specify creation date" and "Specify creator" of new and copied projects (PRJ-006,
/// PRJ-019): unless specified, the source's values are kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StampOptions {
    pub set_date: bool,
    /// The date as `YYYY-MM-DD` (the operating-system format).
    pub date: String,
    pub set_creator: bool,
    pub creator: String,
}

impl StampOptions {
    /// Off, proposing today and the user's code or sign-in name.
    pub fn new(state: &AppState) -> Self {
        Self {
            set_date: false,
            date: seized_core::datetime::DateTimeFormat::os().date(state.env.now()),
            set_creator: false,
            creator: state.editor(),
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, i: &crate::i18n::I18n) {
        ui.horizontal(|ui| {
            let c = ui.checkbox(&mut self.set_date, i.tr("Specify creation date"));
            ui.add_enabled(
                self.set_date,
                egui::TextEdit::singleline(&mut self.date).desired_width(100.0),
            )
            .labelled_by(c.id)
            .on_hover_text("YYYY-MM-DD");
        });
        ui.horizontal(|ui| {
            let c = ui.checkbox(&mut self.set_creator, i.tr("Specify creator"));
            ui.add_enabled(
                self.set_creator,
                egui::TextEdit::singleline(&mut self.creator),
            )
            .labelled_by(c.id);
        });
    }

    pub fn options(
        &self,
        i: &crate::i18n::I18n,
    ) -> Result<seized_store::basic_project::CreateOptions, String> {
        let created_at =
            if self.set_date {
                let date = seized_core::value::parse_date_utc(&self.date);
                Some(date.ok_or_else(|| {
                    format!("{} \"{}\" (YYYY-MM-DD)", i.tr("Not a date:"), self.date)
                })?)
            } else {
                None
            };
        Ok(seized_store::basic_project::CreateOptions {
            creator: self.set_creator.then(|| self.creator.trim().to_string()),
            created_at,
        })
    }
}

/// One entry of the command area: a page or an action.
#[derive(Debug, Clone, Copy)]
enum Command {
    Page(PageKind),
    Action(&'static str),
}

/// The command area (PRJ-014, as far as implemented; later commands are added here), with
/// each entry's access letter (UI-014) and label.
const COMMANDS: &[(char, &str, Command)] = &[
    ('I', "Information", Command::Page(PageKind::Info)),
    ('N', "New", Command::Page(PageKind::New)),
    ('O', "Open", Command::Page(PageKind::Open)),
    ('B', "Back up", Command::Action("project.backup")),
    ('R', "Restore", Command::Action("project.restore")),
    (
        'T',
        "Create basic project",
        Command::Page(PageKind::SaveBasic),
    ),
    ('Y', "Copy", Command::Action("project.copy")),
    ('D', "Delete", Command::Page(PageKind::Delete)),
    ('C', "Close", Command::Action("project.close")),
    (
        'M',
        "Project management",
        Command::Action("project.management"),
    ),
    ('P', "Print", Command::Action("project.print")),
    ('E', "Export PDF", Command::Action("project.export_pdf")),
    (
        'A',
        "Automated processing",
        Command::Action("tools.automation_run"),
    ),
    ('S', "Settings", Command::Action("settings.open")),
    ('H', "Help", Command::Page(PageKind::Help)),
    ('X', "Exit", Command::Action("app.exit")),
];

/// Actions reachable from the backstage command area, directly or through a page (the
/// find-command field shows "[File]" for them).
pub fn backstage_actions() -> impl Iterator<Item = &'static str> {
    COMMANDS.iter().filter_map(|(_, _, c)| match c {
        Command::Action(id) => Some(*id),
        Command::Page(PageKind::New) => Some("project.new"),
        Command::Page(PageKind::Open) => Some("project.open"),
        Command::Page(PageKind::Delete) => Some("project.delete"),
        Command::Page(PageKind::SaveBasic) => Some("project.save_basic"),
        Command::Page(PageKind::Info | PageKind::Help) => None,
    })
}

/// The labels of the backstage's pages, for the manual's contract test.
#[cfg(test)]
pub fn page_labels() -> impl Iterator<Item = &'static str> {
    COMMANDS.iter().filter_map(|(_, label, c)| match c {
        Command::Page(_) => Some(*label),
        Command::Action(_) => None,
    })
}

/// State of the open backstage view.
#[derive(Debug, Clone, PartialEq)]
pub struct Backstage {
    pub page: Page,
    /// Command-area entry selected with Up/Down.
    pub cursor: usize,
    /// Access letters are shown (opened with Alt+D, UI-014).
    pub letters: bool,
}

impl AppState {
    /// Opens the backstage view: the given page, or Information with a project and Open
    /// without one.
    pub fn open_backstage(&mut self, page: Option<Page>, letters: bool) {
        let page = page.unwrap_or_else(|| {
            if self.has_project() {
                Page::Info(Default::default())
            } else {
                self.open_page_state()
            }
        });
        let cursor = COMMANDS
            .iter()
            .position(|(_, _, c)| matches!(c, Command::Page(k) if *k == kind_of(&page)))
            .unwrap_or(0);
        self.backstage = Some(Backstage {
            page,
            cursor,
            letters,
        });
    }

    /// A fresh Create-project page: the last basic project used, today, the user's name.
    pub fn new_page_state(&self) -> Page {
        Page::New(NewProject {
            dir: self.projects_dir.display().to_string(),
            name: String::new(),
            basic: self
                .recent_basic_projects()
                .first()
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
            stamp: StampOptions::new(self),
            error: None,
        })
    }

    /// A fresh Create-basic-project page: the project's name, the basic projects folder.
    pub fn save_basic_page_state(&self) -> Page {
        Page::SaveBasic {
            name: self.project.as_ref().map(project_name).unwrap_or_default(),
            dir: self.templates_dir.display().to_string(),
            error: None,
        }
    }

    pub fn open_page_state(&self) -> Page {
        Page::Open {
            path: String::new(),
            mode: OpenMode::Default,
            error: None,
        }
    }

    /// Refuses deleting project `doc` when it is a reference project to keep and the user has
    /// no right to delete those (PDAT-041).
    pub(crate) fn check_reference_delete(
        &self,
        doc: &seized_core::object::Document,
    ) -> Result<(), String> {
        if seized_core::revision::is_kept_reference(doc)
            && !self.may(seized_core::rights::DELETE_REFERENCE_PROJECTS)
        {
            return Err("You have no right to delete reference projects".into());
        }
        Ok(())
    }

    /// Closes the active project and moves it to the system trash (PRJ-014 Delete).
    pub fn delete_active_project(&mut self) -> Result<(), String> {
        let path = self
            .project
            .as_ref()
            .map(|p| p.path.clone())
            .ok_or("no project is open")?;
        // ADR-0117: a reference project goes only with the right to delete one (PDAT-041).
        if let Some(s) = self.session() {
            self.check_reference_delete(&s.doc)?;
        }
        self.close_project();
        seized_store::project_file::delete(&path, self.env.as_ref()).map_err(|e| e.to_string())?;
        self.recent.prune_missing();
        self.save_recent();
        self.status = format!("Moved {} to the trash", path.display());
        Ok(())
    }
}

impl Page {
    /// The page's label in the command area.
    pub fn label(&self) -> &'static str {
        COMMANDS
            .iter()
            .find(|(_, _, c)| matches!(c, Command::Page(k) if *k == kind_of(self)))
            .map_or("", |(_, label, _)| label)
    }
}

fn kind_of(page: &Page) -> PageKind {
    match page {
        Page::Info(_) => PageKind::Info,
        Page::New(_) => PageKind::New,
        Page::Open { .. } => PageKind::Open,
        Page::Delete { .. } => PageKind::Delete,
        Page::SaveBasic { .. } => PageKind::SaveBasic,
        Page::Help => PageKind::Help,
    }
}

impl SeizedSchematicApp {
    /// The whole window while the backstage view is open.
    pub(crate) fn backstage(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let Some(mut b) = self.state.backstage.take() else {
            return;
        };
        let mut keep = true;
        let mut chosen: Option<usize> = None;
        let i = self.state.i18n.clone();
        let typing = ctx.memory(|m| m.focused().is_some());
        // Keyboard (UI-014): Escape goes back, Up/Down move, Enter/Space choose, access letters.
        if !typing {
            ctx.input(|inp| {
                if inp.key_pressed(egui::Key::Escape) && self.state.has_project() {
                    keep = false;
                }
                if inp.key_pressed(egui::Key::ArrowDown) {
                    b.cursor = (b.cursor + 1) % COMMANDS.len();
                }
                if inp.key_pressed(egui::Key::ArrowUp) {
                    b.cursor = (b.cursor + COMMANDS.len() - 1) % COMMANDS.len();
                }
                if inp.key_pressed(egui::Key::Enter) || inp.key_pressed(egui::Key::Space) {
                    chosen = Some(b.cursor);
                }
                // Access letters react to key presses without modifiers. Each key event
                // carries the modifiers held when it was pressed, so the D of the Alt+D that
                // opened the view never chooses Delete (its text "d" can arrive a frame later,
                // after Alt is released, which is why text events are not used).
                if b.letters {
                    for e in &inp.events {
                        if let egui::Event::Key {
                            key,
                            pressed: true,
                            repeat: false,
                            modifiers,
                            ..
                        } = e
                            && modifiers.is_none()
                            && let Some(k) = COMMANDS.iter().position(|(l, _, _)| {
                                key.name().eq_ignore_ascii_case(&l.to_string())
                            })
                        {
                            chosen = Some(k);
                        }
                    }
                }
            });
        }
        egui::Panel::left("backstage_commands")
            .resizable(false)
            .exact_size(210.0)
            .show(ui, |ui| {
                ui.add_space(6.0);
                if self.state.has_project()
                    && ui
                        .button(format!("⏴ {}", i.tr("Back")))
                        .on_hover_text(i.tr("Return to the project (Escape)"))
                        .clicked()
                {
                    keep = false;
                }
                ui.add_space(6.0);
                for (k, (letter, label, cmd)) in COMMANDS.iter().enumerate() {
                    if matches!(cmd, Command::Action(id) if self.state.is_revoked(id)) {
                        continue;
                    }
                    let enabled = match cmd {
                        Command::Action(id) => self.state.action_enabled(id),
                        Command::Page(PageKind::Info | PageKind::Delete | PageKind::SaveBasic) => {
                            self.state.has_project()
                        }
                        Command::Page(_) => true,
                    };
                    let current = matches!(cmd, Command::Page(p) if *p == kind_of(&b.page));
                    let text = if b.letters {
                        format!("[{letter}]  {}", i.tr(label))
                    } else {
                        i.tr(label).to_string()
                    };
                    let mut rich = RichText::new(text).size(15.0);
                    if b.cursor == k {
                        rich = rich.underline();
                    }
                    let resp = ui.add_enabled(enabled, egui::Button::selectable(current, rich));
                    let resp = match cmd {
                        Command::Action(id) => resp
                            .on_hover_text(self.state.actions.get(id).map_or("", |d| d.description))
                            .on_disabled_hover_text(i.tr("Not available")),
                        Command::Page(_) => resp,
                    };
                    if resp.clicked() {
                        chosen = Some(k);
                    }
                }
            });
        if let Some(k) = chosen {
            b.cursor = k;
            b.letters = false;
            match COMMANDS[k].2 {
                Command::Page(kind) => {
                    if kind_of(&b.page) != kind && self.page_available(kind) {
                        b.page = match kind {
                            PageKind::Info => Page::Info(Default::default()),
                            PageKind::New => self.state.new_page_state(),
                            PageKind::Open => self.state.open_page_state(),
                            PageKind::Delete => Page::Delete { error: None },
                            PageKind::SaveBasic => self.state.save_basic_page_state(),
                            PageKind::Help => Page::Help,
                        };
                    }
                }
                Command::Action(id) => {
                    if self.state.action_enabled(id) {
                        keep = false;
                        self.run(id, &mut ActionContext::new());
                    }
                }
            }
        }
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                let done = match &mut b.page {
                    Page::Info(info) => {
                        self.info_page(ui, info);
                        false
                    }
                    Page::New(p) => self.new_page(ui, p),
                    Page::SaveBasic { name, dir, error } => {
                        self.save_basic_page(ui, name, dir, error)
                    }
                    Page::Open { path, mode, error } => self.open_page(ui, path, mode, error),
                    Page::Delete { error } => self.delete_page(ui, error),
                    Page::Help => {
                        self.help_page(ui);
                        false
                    }
                };
                if done {
                    keep = false;
                }
            });
        });
        // An action may have opened the backstage again (or another page); keep that.
        if keep && self.state.backstage.is_none() {
            self.state.backstage = Some(b);
        }
    }

    fn page_available(&self, kind: PageKind) -> bool {
        match kind {
            PageKind::Info | PageKind::Delete | PageKind::SaveBasic => self.state.has_project(),
            _ => true,
        }
    }

    /// Create-project page (PRJ-006). Returns true when the project was created.
    fn new_page(&mut self, ui: &mut egui::Ui, p: &mut NewProject) -> bool {
        let i = self.state.i18n.clone();
        ui.heading(i.tr("New project"));
        ui.add_space(8.0);
        let offered = self.state.offered_basic_projects();
        egui::Grid::new("np").num_columns(2).show(ui, |ui| {
            field(ui, i.tr("Project name"), &mut p.name);
            ui.end_row();
            if browse_field(ui, i.tr("Storage location"), &mut p.dir, i.tr("Browse…"))
                && let Some(d) = self.state.picker.pick_folder(&PathBuf::from(&p.dir))
            {
                p.dir = d.display().to_string();
            }
            ui.end_row();
        });
        // Its own row: inside the grid the drop-down made the columns settle over many frames.
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Basic project"));
            ui.add(
                egui::TextEdit::singleline(&mut p.basic)
                    .hint_text(i.tr("(empty project)"))
                    .desired_width(ui.spacing().text_edit_width),
            )
            .labelled_by(l.id);
            // The last basic projects used, most recent first, and the delivered samples.
            egui::ComboBox::from_id_salt("np_recent_basic")
                .selected_text("")
                .width(24.0)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(p.basic.is_empty(), i.tr("(empty project)"))
                        .clicked()
                    {
                        p.basic.clear();
                    }
                    for r in &offered {
                        let text = r.display().to_string();
                        if ui.selectable_label(p.basic == text, &text).clicked() {
                            p.basic = text;
                        }
                    }
                })
                .response
                .on_hover_text(i.tr("Recently used basic projects and the delivered samples"));
            if ui.button(i.tr("Browse…")).clicked()
                && let Some(f) = self.state.picker.open_file(
                    &self.state.templates_dir,
                    crate::picker::FileKind::BasicProject,
                )
            {
                p.basic = f.display().to_string();
            }
        });
        // Creator and date come from the basic project unless specified (PRJ-006); an empty
        // project always gets the user and today.
        let from_basic = !p.basic.trim().is_empty();
        ui.add_enabled_ui(from_basic, |ui| p.stamp.ui(ui, &i));
        show_error(ui, &p.error);
        let create = ui.button(i.tr("Create")).clicked();
        if self.harness_projects(ui) {
            return true;
        }
        if create {
            let dir = PathBuf::from(&p.dir);
            let result = if from_basic {
                p.stamp.options(&i).and_then(|options| {
                    self.state.create_project_from_basic(
                        &dir,
                        p.name.trim(),
                        &PathBuf::from(p.basic.trim()),
                        &options,
                    )
                })
            } else {
                self.state.create_project(&dir, p.name.trim())
            };
            match result {
                Ok(()) => return true,
                Err(e) => p.error = Some(e),
            }
        }
        false
    }

    /// New harness projects (HPRJ-007): the empty one's wizard and the templates of their
    /// folder. Returns true when the wizard was opened.
    fn harness_projects(&mut self, ui: &mut egui::Ui) -> bool {
        use seized_core::harness_prefs::PROJECT_TEMPLATES_DIR_SETTING as FOLDER;
        let i = self.state.i18n.clone();
        ui.add_space(16.0);
        ui.separator();
        ui.strong(i.tr("Harness projects"));
        let mut start: Option<Option<PathBuf>> = None;
        if ui.button(i.tr("New harness project…")).clicked() {
            start = Some(None);
        }
        ui.add_space(6.0);
        ui.label(i.tr("Project templates"));
        let templates = self.state.harness_project_templates();
        if templates.is_empty() {
            ui.weak(i.tr("No templates in this folder"));
        }
        for t in templates {
            let name = t
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            let r = ui
                .selectable_label(false, name)
                .on_hover_text(t.display().to_string());
            r.context_menu(|ui| {
                if ui.button(i.tr("New project from template")).clicked() {
                    start = Some(Some(t.clone()));
                    ui.close();
                }
            });
            if r.double_clicked() {
                start = Some(Some(t.clone()));
            }
        }
        let folder = self.state.harness_dir(FOLDER);
        if ui
            .button(i.tr("Project templates folder…"))
            .on_hover_text(folder.display().to_string())
            .clicked()
            && let Some(d) = self.state.picker.pick_folder(&folder)
        {
            let value = seized_core::value::Value::Text(d.display().to_string());
            if let Err(e) = self.state.set_setting(FOLDER, value) {
                self.state.report_error(e);
            }
        }
        let Some(template) = start else { return false };
        self.state.start_harness_project(template.as_deref());
        true
    }

    /// Create-basic-project page (PRJ-008). Returns true when it was saved.
    fn save_basic_page(
        &mut self,
        ui: &mut egui::Ui,
        name: &mut String,
        dir: &mut String,
        error: &mut Option<String>,
    ) -> bool {
        let i = self.state.i18n.clone();
        ui.heading(i.tr("Create basic project"));
        ui.add_space(8.0);
        ui.label(i.tr(
            "Saves the whole project (pages, project data, settings, stored master data and documents) as a template for new projects.",
        ));
        egui::Grid::new("sb").num_columns(2).show(ui, |ui| {
            field(ui, i.tr("Name"), name);
            ui.end_row();
            if browse_field(ui, i.tr("Folder"), dir, i.tr("Browse…"))
                && let Some(d) = self.state.picker.pick_folder(&PathBuf::from(&*dir))
            {
                *dir = d.display().to_string();
            }
            ui.end_row();
        });
        show_error(ui, error);
        if ui
            .add(egui::Button::new(i.tr("Save basic project")))
            .clicked()
        {
            let file = format!("{}.{}", name.trim(), seized_store::basic_project::BASIC_EXT);
            match self
                .state
                .save_basic_project(&PathBuf::from(&*dir).join(file))
            {
                Ok(()) => return true,
                Err(e) => *error = Some(e),
            }
        }
        false
    }

    /// Title and key properties of the project at `path` for the Open view (PRJ-009).
    fn preview_for(&mut self, path: &str) -> Option<(String, Vec<(String, String)>)> {
        if path.trim().is_empty() {
            return None;
        }
        if self.preview.as_ref().map(|p| p.0.as_str()) != Some(path) {
            let p = std::path::Path::new(path);
            let entry = seized_store::project_file::preview(p).ok().map(|bag| {
                let fmt = self.state.display_format();
                let show = |k: &str| {
                    bag.get(k, 0)
                        .map(|v| v.display(&fmt))
                        .filter(|s| !s.is_empty())
                };
                let i = &self.state.i18n;
                let title = show("project_name").unwrap_or_else(|| {
                    p.file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_default()
                });
                let props = [
                    ("Description", "project_description"),
                    ("Job number", "job_number"),
                    ("Customer", "customer_name"),
                    ("Creator", "creator"),
                    ("Created", "creation_date"),
                ]
                .into_iter()
                .filter_map(|(label, key)| Some((i.tr(label).to_string(), show(key)?)))
                .collect();
                (title, props)
            });
            self.preview = Some((path.to_string(), String::new(), Vec::new()));
            if let Some((title, props)) = entry {
                self.preview = Some((path.to_string(), title, props));
            }
        }
        self.preview
            .as_ref()
            .filter(|p| !p.1.is_empty())
            .map(|p| (p.1.clone(), p.2.clone()))
    }

    /// Returns true when a project was opened (the backstage closes).
    fn open_page(
        &mut self,
        ui: &mut egui::Ui,
        path: &mut String,
        mode: &mut OpenMode,
        error: &mut Option<String>,
    ) -> bool {
        let i = self.state.i18n.clone();
        let fmt = self.state.display_format();
        ui.heading(i.tr("Open project"));
        ui.add_space(8.0);
        let mut open_now: Option<PathBuf> = None;
        let mut pin_toggle: Option<PathBuf> = None;
        let mut delete: Option<PathBuf> = None;
        let pinned = self.state.recent.pinned.clone();
        let recent: Vec<_> = self
            .state
            .recent
            .entries
            .iter()
            .filter(|e| !pinned.contains(&e.path))
            .cloned()
            .collect();
        let rows: Vec<(PathBuf, bool)> = pinned
            .iter()
            .map(|p| (p.clone(), true))
            .chain(recent.iter().map(|e| (e.path.clone(), false)))
            .collect();
        egui::ScrollArea::vertical()
            .id_salt("open_recent")
            .max_height(260.0)
            .show(ui, |ui| {
                if rows.is_empty() {
                    ui.weak(i.tr("No recently used projects."));
                }
                for (p, is_pinned) in &rows {
                    ui.horizontal(|ui| {
                        let pin = if *is_pinned { "Unpin" } else { "Pin" };
                        if ui.small_button(i.tr(pin)).clicked() {
                            pin_toggle = Some(p.clone());
                        }
                        let entry = self.state.recent.entries.iter().find(|e| &e.path == p);
                        let when = entry
                            .filter(|e| e.opened > 0)
                            .map(|e| fmt.date_time.date_time(e.opened))
                            .unwrap_or_default();
                        let mode_tag = match entry.map(|e| e.mode) {
                            Some(OpenMode::Exclusive) => format!(" ({})", i.tr("Exclusive")),
                            Some(OpenMode::ReadOnly) => format!(" ({})", i.tr("Read-only")),
                            _ => String::new(),
                        };
                        let stem = p
                            .file_stem()
                            .map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        let dir = p
                            .parent()
                            .map(|d| d.display().to_string())
                            .unwrap_or_default();
                        let selected = Path::new(path.as_str()) == p.as_path();
                        let resp = ui
                            .selectable_label(
                                selected,
                                format!("{stem}{mode_tag}   {dir}   {when}"),
                            )
                            .on_hover_text(p.display().to_string());
                        if resp.clicked() {
                            *path = p.display().to_string();
                            if let Some(e) = entry {
                                *mode = e.mode;
                            }
                        }
                        if resp.double_clicked() {
                            open_now = Some(p.clone());
                        }
                        // HPRJ-011
                        resp.context_menu(|ui| {
                            if ui.button(i.tr("Open")).clicked() {
                                open_now = Some(p.clone());
                                ui.close();
                            }
                            if ui.button(i.tr("Delete project from history…")).clicked() {
                                delete = Some(p.clone());
                                ui.close();
                            }
                        });
                    });
                }
            });
        if let Some(project) = delete {
            self.state.harness_delete = Some(crate::harness_files_ui::DeleteProject {
                project,
                ..Default::default()
            });
        }
        crate::harness_files_ui::delete_window(&mut self.state, ui.ctx());
        ui.separator();
        if let Some((title, props)) = self.preview_for(path) {
            ui.label(RichText::new(title).strong());
            for (k, v) in props {
                ui.label(format!("{k}: {v}"));
            }
            ui.separator();
        }
        if let Some(p) = pin_toggle
            && let Err(e) = self.state.toggle_pin(&p)
        {
            *error = Some(e);
        }
        egui::Grid::new("op").num_columns(2).show(ui, |ui| {
            if browse_field(ui, i.tr("Project file"), path, i.tr("Browse…"))
                && let Some(p) = self.state.picker.pick_project(&self.state.projects_dir)
            {
                *path = p.display().to_string();
            }
            ui.end_row();
            let combo_label = ui.label(i.tr("Mode"));
            egui::ComboBox::from_id_salt("mode")
                .selected_text(i.tr(mode.label()))
                .show_ui(ui, |ui| {
                    for m in OpenMode::ALL {
                        ui.selectable_value(mode, m, i.tr(m.label()));
                    }
                })
                .response
                .labelled_by(combo_label.id);
            ui.end_row();
        });
        show_error(ui, error);
        if ui.button(i.tr("Open project")).clicked() {
            open_now = Some(PathBuf::from(&*path));
        }
        if let Some(p) = open_now {
            match self.state.open_project(&p, *mode) {
                // A sync-folder warning (SYS-006) leaves the project closed and asks first.
                Ok(()) => return self.state.has_project() || self.state.dialog.is_some(),
                Err(e) => *error = Some(e),
            }
        }
        false
    }

    /// Returns true when the project was deleted.
    fn delete_page(&mut self, ui: &mut egui::Ui, error: &mut Option<String>) -> bool {
        let i = self.state.i18n.clone();
        let Some(p) = &self.state.project else {
            ui.weak(i.tr("No project open."));
            return false;
        };
        ui.heading(i.tr("Delete project"));
        ui.add_space(8.0);
        ui.label(format!(
            "{} \"{}\"",
            i.tr("The project is closed and moved to the trash, together with its data folder:"),
            p.path.display()
        ));
        show_error(ui, error);
        let enabled = !p.is_read_only();
        if ui
            .add_enabled(enabled, egui::Button::new(i.tr("Delete project")))
            .on_disabled_hover_text(i.tr("The project is open read-only"))
            .clicked()
        {
            match self.state.delete_active_project() {
                Ok(()) => {
                    // Without a project the backstage stays, on the Open page.
                    let page = self.state.open_page_state();
                    self.state.open_backstage(Some(page), false);
                    return true;
                }
                Err(e) => *error = Some(e),
            }
        }
        false
    }

    /// Help page (UI-006): contents, support, and product information.
    fn help_page(&mut self, ui: &mut egui::Ui) {
        let i = self.state.i18n.clone();
        ui.heading(i.tr("Help"));
        ui.add_space(8.0);
        ui.label(RichText::new(i.tr("Contents")).strong());
        if ui.link(i.tr("User manual")).clicked() {
            self.state.open_manual(None);
        }
        ui.weak(i.tr("F1 opens the topic of the active dialog or panel."));
        ui.add_space(8.0);
        ui.label(RichText::new(i.tr("Support and updates")).strong());
        if ui
            .link(i.tr("Report a problem or ask a question"))
            .clicked()
        {
            ui.ctx().open_url(egui::OpenUrl::new_tab(ISSUES_URL));
        }
        if ui.link(i.tr("Source code and releases")).clicked() {
            ui.ctx().open_url(egui::OpenUrl::new_tab(REPOSITORY_URL));
        }
        ui.add_space(8.0);
        ui.label(RichText::new(i.tr("Information")).strong());
        let rows = [
            ("Product", format!("{APP_NAME} {APP_VERSION}")),
            (
                "Licensed add-ons",
                i.tr("None (all functions are included)").to_string(),
            ),
            ("License", env!("CARGO_PKG_LICENSE").to_owned()),
            (
                "System",
                format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
            ),
            (
                "Settings folder",
                self.state.config.root.display().to_string(),
            ),
            (
                "Projects folder",
                self.state.projects_dir.display().to_string(),
            ),
        ];
        egui::Grid::new("backstage_help_info")
            .num_columns(2)
            .striped(true)
            .show(ui, |ui| {
                for (label, value) in rows {
                    ui.label(i.tr(label));
                    ui.label(value);
                    ui.end_row();
                }
            });
    }
}

pub(crate) const REPOSITORY_URL: &str = "https://github.com/SeizedSoftware/seized-schematic";
const ISSUES_URL: &str = "https://github.com/SeizedSoftware/seized-schematic/issues";

/// A labelled single-line text field (the label is the field's accessible name).
pub fn field(ui: &mut egui::Ui, label: &str, value: &mut String) {
    let l = ui.label(label);
    ui.text_edit_singleline(value).labelled_by(l.id);
}

/// A path field with its Browse button; true when the button was clicked. Both share the
/// grid's last column: a text field in any other column shrinks to the column's width of
/// the frame before, which starts at 40 points.
fn browse_field(ui: &mut egui::Ui, label: &str, value: &mut String, browse: &str) -> bool {
    let l = ui.label(label);
    ui.horizontal(|ui| {
        ui.text_edit_singleline(value).labelled_by(l.id);
        ui.button(browse).clicked()
    })
    .inner
}

pub fn show_error(ui: &mut egui::Ui, error: &Option<String>) {
    if let Some(e) = error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
}
