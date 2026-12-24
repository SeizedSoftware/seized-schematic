//! Main application window: menu bar, navigators, canvas, properties and status bar.

use std::path::PathBuf;

use eframe::egui::{self, RichText};
use seized_core::action::ActionContext;
use seized_core::identifier::{Block, Syntax};
use seized_core::page::PageStructure;
use seized_core::{APP_NAME, APP_VERSION, PageType};
use seized_store::project_file::OpenMode;

use crate::backstage::{field, show_error};
use crate::cmdline::CommandLine;
use crate::dock::Tab;
use crate::i18n::I18n;
use crate::shortcut;
use crate::state::{AppState, Dialog};

/// Cached Open-view preview: (path, title, labelled properties).
pub(crate) type Preview = (String, String, Vec<(String, String)>);

pub struct SeizedSchematicApp {
    pub state: AppState,
    /// A command clicked this frame in the command bar, run once drawing is done.
    pub(crate) pending_command: Option<seized_core::ribbon::Command>,
    /// The same for a command chosen in the find-command field.
    pub(crate) pending_found: Option<seized_core::ribbon::Command>,
    /// The system-message notice: message count it announces, and since when (egui time).
    toast: Option<(usize, f64)>,
    /// When other users' changes were last taken over (egui time, ADR-0095).
    last_refresh: f64,
    workspace_name: String,
    /// Open-page preview (path, title, properties), cached so the database is read once.
    pub(crate) preview: Option<Preview>,
    /// Last window title sent to the OS.
    window_title: String,
    prop_cfg_name: String,
    /// `/Frame:2`: minimize the window on the first frame (a window cannot start
    /// minimized).
    start_minimized: bool,
    /// `/Frame:0`: hide it again, for eframe shows it with its first frame.
    start_hidden: bool,
    /// The web pages in the window (ECU-036).
    web_pages: crate::web_page::WebPages,
}

/// The window title (PRJ-009): the open project and the program; with `-showlocation`
/// (ECA-056) the workspace and its alias too.
pub(crate) fn window_title(state: &AppState) -> String {
    let mut title = match &state.project {
        Some(p) => format!(
            "{} - {APP_NAME}",
            seized_store::project_file::project_name(p)
        ),
        None => APP_NAME.to_string(),
    };
    // ECC-025: with the configurator, the version, the model (ECA-020: a file by its absolute
    // path, one on a server by its address) and whether it may be changed.
    if let Some(w) = &state.config_workbench {
        title.push_str(&format!(" {APP_VERSION}"));
        let shown = state
            .settings
            .bool(seized_core::config_prefs::MODEL_IN_TITLE_SETTING);
        let file = w.model.as_ref().and_then(|m| m.path.as_ref());
        if let Some(p) = file.filter(|_| shown) {
            let at = match &w.server {
                Some(s) => s.address(),
                None => std::path::absolute(p)
                    .unwrap_or_else(|_| p.clone())
                    .display()
                    .to_string(),
            };
            title.push_str(&format!(" - {at}"));
        }
        if w.model.as_ref().is_some_and(|m| m.session.read_only) {
            title.push_str(&format!(" ({})", state.i18n.tr("Read-only")));
        }
    }
    if let Some(alias) = &state.startup.show_location {
        title.push_str(&format!(" - {}", state.projects_dir.display()));
        if let Some(a) = alias {
            title.push_str(&format!(" ({a})"));
        }
    }
    title
}

impl SeizedSchematicApp {
    /// Real program start: settings, environment check, version migration, session restore,
    /// then what the command line asks for. Needs no window: with `/Auto` the program runs
    /// without one. Also returns whether the command line's action succeeded.
    pub fn boot(cmd: &CommandLine) -> (Self, bool) {
        let mut app = Self::with_state(AppState::new(
            crate::cmdline::environment(cmd),
            &cmd.startup,
        ));
        let s = &mut app.state;
        s.remote_options = cmd.remote.clone();
        s.mouse3d.listen(s.wake.clone());
        // AUTO-009: another company's settings, and settings reset to their defaults.
        if let Some(company) = &cmd.company
            && let Err(e) = s.use_company(company)
        {
            s.report_error(format!("Command line: /Company: {e}"));
        }
        if !cmd.setup.is_empty()
            && let Err(e) = s.setup_settings(&cmd.setup)
        {
            s.report_error(format!("Command line: /Setup: {e}"));
        }
        if !cmd.setup_restore.is_empty()
            && let Err(e) = s.restore_settings(&cmd.setup_restore)
        {
            s.report_error(format!("Command line: /SetupRestore: {e}"));
        }
        if let Some(scheme) = &cmd.paths_scheme
            && let Err(e) = s.use_paths_scheme(scheme)
        {
            s.report_error(format!("Command line: /PathsScheme: {e}"));
        }
        // SYS-018, ECA-017: which modules this start may use, before anything uses one.
        s.begin_seats(&cmd.seats);
        s.startup_checks = crate::session::self_check(&s.config.root, &s.projects_dir);
        // PART-041: no rights database, no start.
        if let Some(c) = s.rights_check() {
            s.startup_checks.push(c);
        }
        let usable = !s.startup_checks.iter().any(|c| c.fatal);
        if usable {
            s.migration = crate::session::check_version(s);
            // MD-007: the first start after a new version brings the shipped master data;
            // not in an automatic run, which asks nothing.
            if !cmd.auto {
                s.check_shipped_master_data();
                s.check_services();
                s.check_updates_at_start();
                s.check_compatibility();
            }
        }
        // AUTO-014: the loaded scripts' start handlers, before the command line's action.
        app.state.fire_event(crate::scripting::STARTUP);
        // API-002: the main frame exists; plugins' GUI initialisation.
        app.state.init_plugins_gui();
        let ok = app.start(cmd, usable);
        (app, ok)
    }

    /// Applies the command line (AUTO-008, AUTO-009): session language, layout, reopening
    /// the last projects, and the action. Returns whether the action (if any) succeeded.
    pub fn start(&mut self, cmd: &CommandLine, usable: bool) -> bool {
        let s = &mut self.state;
        for note in &cmd.notes {
            s.report_error(note.clone());
        }
        if let Some(l) = &cmd.language {
            let code = crate::cmdline::language_code(l);
            if I18n::is_available(&code) {
                s.lang_override = Some(code);
                s.apply_settings();
            } else {
                s.report_error(format!("Command line: language '{l}' is not installed"));
            }
        }
        if cmd.no_load_workspace {
            s.use_default_layout();
        }
        // HLIB-007: a harness library named on the command line opens at start; one with a
        // password asks for it.
        if let Some(lib) = &cmd.library {
            let path = std::path::PathBuf::from(lib);
            match s.open_harness_library(&path, "", false, false) {
                Ok(o) => crate::harness_library_ui::ask_after(s, lib, "", o),
                Err(e) => s.report_error(format!("Command line: /Library: {e}")),
            }
        }
        if cmd.synchronizer_controller
            && let Err(e) = s.open_synchronizer()
        {
            s.report_error(e);
        }
        self.start_minimized = cmd.frame == crate::cmdline::Frame::Minimized;
        self.start_hidden = cmd.frame == crate::cmdline::Frame::Hidden;
        let s = &mut self.state;
        if !usable {
            return cmd.action.is_none();
        }
        if cmd.reopen_last() {
            crate::session::restore(s);
        }
        // HPRJ-011: a project named on the command line opens, with its document.
        if let Some(project) = &cmd.project
            && let Err(e) =
                s.open_from_command_line(std::path::Path::new(project), cmd.document.as_deref())
        {
            s.report_error(format!("Command line: {e}"));
        }
        // CLD-038, MD-004: a cloud parts source and a cloud master data scheme are checked at
        // start.
        s.check_cloud_parts();
        s.check_cloud_master_data();
        // ECU-003, ECA-060: the form page the settings name, alone with the perspective.
        if let Err(e) = s.start_form_ui() {
            s.report_error(format!("Form UI at start: {e}"));
        }
        match &cmd.action {
            Some((id, args)) => {
                match self
                    .state
                    .run_command_line(id, &mut args.clone(), cmd.quiet_dialogs())
                {
                    Ok(()) => true,
                    Err(e) => {
                        // AUTO-008: failures go to the system messages.
                        self.state.report_error(format!("Command line: {id}: {e}"));
                        false
                    }
                }
            }
            None => true,
        }
    }

    pub fn with_state(mut state: AppState) -> Self {
        state.keymap = crate::shortcut::Keymap::from_defs(state.actions.defs());
        state.apply_settings(); // also applies the stored ribbon customization
        state.load_workspaces();
        state.load_recent();
        Self {
            state,
            pending_command: None,
            pending_found: None,
            toast: None,
            last_refresh: 0.0,
            workspace_name: String::new(),
            preview: None,
            window_title: String::new(),
            prop_cfg_name: String::new(),
            start_minimized: false,
            start_hidden: false,
            web_pages: Default::default(),
        }
    }

    /// Number-pages dialog body. Returns `Some(true)` to close, `Some(false)` to keep open.
    fn number_dialog(
        &mut self,
        ui: &mut egui::Ui,
        i: &I18n,
        d: &mut crate::state::NumberDialog,
    ) -> Option<bool> {
        use seized_core::page::{SubpageMode, mark_collisions, plan_renumber};
        let mut result = None;
        match &mut d.preview {
            None => {
                ui.label(format!("{} {}", d.ids.len(), i.tr("page(s) selected")));
                egui::Grid::new("number").num_columns(2).show(ui, |ui| {
                    let l = ui.label(i.tr("Start"));
                    ui.add(egui::DragValue::new(&mut d.opts.start).range(0..=u64::MAX))
                        .labelled_by(l.id);
                    ui.end_row();
                    let l = ui.label(i.tr("Increment"));
                    ui.add_enabled(
                        !d.opts.keep_interval,
                        egui::DragValue::new(&mut d.opts.increment).range(1..=1000),
                    )
                    .labelled_by(l.id);
                    ui.end_row();
                });
                ui.checkbox(&mut d.opts.keep_interval, i.tr("Keep interval"));
                ui.checkbox(&mut d.opts.keep_text, i.tr("Keep text"));
                ui.checkbox(&mut d.opts.per_structure, i.tr("Structure-oriented"));
                crate::connection_numbering_ui::combo(
                    ui,
                    i,
                    "number_subpages",
                    "Subpages",
                    &mut d.opts.subpages,
                    &[
                        (SubpageMode::Retain, "Retain subpages"),
                        (
                            SubpageMode::Consecutive(self.state.subpage_style()),
                            "Number consecutively under each main page",
                        ),
                        (SubpageMode::Drop, "Convert to main pages"),
                    ],
                );
                show_error(ui, &d.error);
                match ok_cancel(ui, i, "OK") {
                    Some(true) => {
                        let rows = plan_renumber(
                            &self.state.session()?.doc,
                            &d.ids,
                            &d.opts,
                            &self.state.page_structure,
                        );
                        if rows.iter().any(|r| r.collision) {
                            d.preview = Some(rows);
                        } else {
                            match self.state.apply_renumber(&rows) {
                                Ok(()) => result = Some(true),
                                Err(e) => d.error = Some(e),
                            }
                        }
                    }
                    Some(false) => result = Some(true),
                    None => {}
                }
            }
            Some(rows) => {
                ui.label(
                    i.tr("Targets marked * would overwrite existing pages. Edit them or cancel."),
                );
                egui::ScrollArea::vertical()
                    .max_height(300.0)
                    .show(ui, |ui| {
                        egui::Grid::new("number_preview")
                            .num_columns(2)
                            .striped(true)
                            .show(ui, |ui| {
                                ui.label(RichText::new(i.tr("Original")).strong());
                                ui.label(RichText::new(i.tr("Target")).strong());
                                ui.end_row();
                                for r in rows.iter_mut() {
                                    let l = ui.label(format!("{}/{}", r.structure, r.old_name));
                                    ui.horizontal(|ui| {
                                        let changed = r.new_name != r.old_name;
                                        let mut edit = egui::TextEdit::singleline(&mut r.new_name)
                                            .desired_width(120.0);
                                        if r.collision {
                                            edit = edit.background_color(
                                                ui.visuals().error_fg_color.gamma_multiply(0.35),
                                            );
                                        } else if changed {
                                            edit = edit.background_color(
                                                ui.visuals().warn_fg_color.gamma_multiply(0.25),
                                            );
                                        }
                                        ui.add(edit).labelled_by(l.id);
                                        if r.collision {
                                            ui.colored_label(ui.visuals().error_fg_color, "*");
                                        }
                                    });
                                    ui.end_row();
                                }
                            });
                    });
                if let Some(s) = self.state.session() {
                    mark_collisions(&s.doc, rows, &self.state.page_structure);
                }
                show_error(ui, &d.error);
                match ok_cancel(ui, i, "OK") {
                    Some(true) => {
                        if rows.iter().any(|r| r.collision) {
                            d.error =
                                Some(i.tr("Resolve the marked collisions first.").to_string());
                        } else {
                            let rows = rows.clone();
                            match self.state.apply_renumber(&rows) {
                                Ok(()) => result = Some(true),
                                Err(e) => d.error = Some(e),
                            }
                        }
                    }
                    Some(false) => result = Some(true),
                    None => {}
                }
            }
        }
        result
    }

    /// Files dropped onto the window (UI-022): a project file opens (PRJ-005) in its
    /// last-used mode; an image dropped onto a page editor goes onto the page (GED-043);
    /// with a project open, any other file becomes an external document page in the
    /// selected page's structure, copied into the documents folder (PAGE-011).
    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .filter(|p| !p.as_os_str().is_empty())
                .collect()
        });
        let ext = seized_store::project_file::PROJECT_EXT;
        let (projects, others): (Vec<PathBuf>, Vec<PathBuf>) = dropped
            .into_iter()
            .partition(|p| p.extension().is_some_and(|e| e == ext));
        // GED-043: an image dropped onto a page editor is inserted where it lands.
        let on_editor = self.state.editor_pointer.take();
        let (images, others): (Vec<PathBuf>, Vec<PathBuf>) = others
            .into_iter()
            .partition(|p| on_editor.is_some() && seized_store::images::is_image(p));
        if let (Some(file), Some(at)) = (images.into_iter().next(), on_editor)
            && self.state.can_edit()
        {
            self.state.ask_copy_image(file, Some(at));
        }
        // MAC-015: page macros dropped each get the structure adaptation dialog in turn.
        let (page_macros, others): (Vec<PathBuf>, Vec<PathBuf>) =
            others.into_iter().partition(|p| {
                seized_core::macros::Kind::of_path(p) == Some(seized_core::macros::Kind::Page)
            });
        if !page_macros.is_empty()
            && let Err(e) = self.state.insert_page_macros(page_macros)
        {
            self.state.status = e;
        }
        // MAC-015: a window or symbol macro dropped onto the editor follows the cursor.
        let (macros, others): (Vec<PathBuf>, Vec<PathBuf>) = others.into_iter().partition(|p| {
            seized_core::macros::Kind::of_path(p)
                .is_some_and(|k| k != seized_core::macros::Kind::Page)
        });
        if let Some(m) = macros.into_iter().next() {
            let first = seized_store::macro_file::variants(&m)
                .ok()
                .and_then(|v| v.first().map(|v| v.letter));
            match first {
                Some(letter) => {
                    if let Err(e) = self.state.insert_macro(&m, letter) {
                        self.state.status = e;
                    }
                }
                None => self.state.status = format!("{} holds no variant", m.display()),
            }
        }
        // MD-056: outline files open in the outline editor.
        let (outlines, others): (Vec<PathBuf>, Vec<PathBuf>) = others.into_iter().partition(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .and_then(seized_core::outline::Kind::from_extension)
                .is_some()
        });
        if !outlines.is_empty()
            && let Err(e) = self.state.open_outlines(&outlines)
        {
            self.state.status = e;
        }
        // MD-025: forms and plot frames dropped onto the project are added to it.
        let (master, others): (Vec<PathBuf>, Vec<PathBuf>) = others.into_iter().partition(|p| {
            p.extension().is_some_and(|e| {
                e == seized_core::form::EXTENSION || e == seized_core::plot_frame::EXTENSION
            })
        });
        if self.state.can_edit() {
            for m in master {
                match self.state.adopt_master_data_file(&m) {
                    Ok(n) => self.state.status = format!("{}: {n}", self.state.i18n.tr("Added")),
                    Err(e) => self.state.status = e,
                }
            }
        }
        if let Some(p) = projects.into_iter().next() {
            let mode = self.state.recent.mode_of(&p).unwrap_or(OpenMode::Default);
            if let Err(e) = self.state.open_project(&p, mode) {
                self.state.status = e;
            }
        } else if !others.is_empty()
            && self.state.can_edit()
            && let Err(e) = self.state.insert_documents(&others)
        {
            self.state.status = e;
        }
    }

    /// Shows the open project in the window title (PRJ-009).
    fn update_window_title(&mut self, ctx: &egui::Context) {
        let title = window_title(&self.state);
        if title != self.window_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.window_title = title;
        }
    }

    /// Runs an action from the program's menus, ribbon or shortcuts; a failure goes to the
    /// status bar and the system messages (API-059). The action and its parameters are
    /// kept for the diagnostics (API-006: which action a button runs).
    pub fn run(&mut self, id: &str, args: &mut ActionContext) {
        self.run_via(None, id, args);
    }

    /// [`Self::run`] through `channel` (a customized ribbon command, ADR-0092): refused when
    /// the action is not offered there.
    pub fn run_via(
        &mut self,
        channel: Option<seized_core::action::Channel>,
        id: &str,
        args: &mut ActionContext,
    ) {
        if id != crate::actions::LAST_ACTION {
            self.state.last_action = Some((id.to_string(), args.clone()));
        }
        let result = self.state.run_action(channel, id, args);
        if let Err(e) = result {
            self.state.report_action_error(e.to_string());
        }
    }

    /// Runs the commands on the pressed buttons of a 3D mouse (HLIB-047). They count while a
    /// field is typed in too: a button types nothing.
    fn handle_device_buttons(&mut self) {
        if self.state.mouse3d.buttons.is_empty()
            || self.state.dialog.is_some()
            || self.state.keys_ui.recording
            || self.state.production_client.is_some()
            || self.state.mcp_running.is_some()
        {
            return;
        }
        let applies = |id: &str| self.state.harness_key_applies(id);
        let keys = self.state.keymap.active(self.state.key_scopes(), applies);
        for n in std::mem::take(&mut self.state.mouse3d.buttons) {
            let button = shortcut::button_name(n);
            if let Some((id, _)) = keys.iter().find(|(_, k)| *k == button)
                && self.state.action_enabled(id)
            {
                self.run(id, &mut ActionContext::new());
            }
        }
    }

    /// Triggers actions whose shortcut was pressed, unless a text field has focus or a
    /// shortcut is being recorded.
    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        // The production client covers the editors and has keys of its own (BLD-044).
        if ctx.memory(|m| m.focused().is_some())
            || self.state.dialog.is_some()
            || self.state.keys_ui.recording
            || self.state.production_client.is_some()
        {
            self.state.key_pending = None;
            return;
        }
        let mut hits = Vec::new();
        // The platform turns Ctrl+X/C/V into clipboard events rather than key presses.
        ctx.input(|i| {
            for e in &i.events {
                match e {
                    egui::Event::Cut => hits.push("edit.cut".to_string()),
                    egui::Event::Copy => hits.push("edit.copy".to_string()),
                    // GED-009: what another program copied, for a paste into the editor.
                    egui::Event::Paste(text) => {
                        self.state.pasted_text = Some(text.clone());
                        hits.push("edit.paste".to_string());
                    }
                    _ => {}
                }
            }
        });
        // HPRJ-003: the keypad's decimal key is the home view's, with Ctrl it sets it. egui
        // knows the key by its character alone, which tells it from the one beside M.
        if self.state.view3d.hovered && self.state.mcp_running.is_none() {
            ctx.input_mut(|i| {
                i.events.retain(|e| match e {
                    egui::Event::Key {
                        key: egui::Key::Period | egui::Key::Comma,
                        physical_key: None,
                        pressed: true,
                        modifiers,
                        ..
                    } => {
                        let id = if modifiers.command {
                            "view3d.set_home"
                        } else {
                            "view3d.home"
                        };
                        hits.push(id.to_string());
                        false
                    }
                    _ => true,
                });
            });
        }
        // ADR-0169: over the 3D view its own bindings shadow the global ones. ADR-0196: no
        // shortcut runs while an agent's batch holds the input.
        let keys = if self.state.mcp_running.is_some() {
            Vec::new()
        } else {
            let applies = |id: &str| self.state.harness_key_applies(id);
            let mut keys = self.state.keymap.active(self.state.key_scopes(), applies);
            // A key is found with Shift or Alt held too, so those that name them go first:
            // Alt+H is not H.
            keys.sort_by_key(|(_, k)| std::cmp::Reverse(k.matches('+').count()));
            keys
        };
        self.key_sequences(ctx, &keys, &mut hits);
        for (id, key) in keys {
            // A command that cannot run leaves its key to the view under the mouse: Del in a
            // 3D window deletes there while the page editor has nothing selected.
            // ADR-0243: nor while the running 3D command has a use of its own for it.
            if let Some(sc) = shortcut::parse(&key)
                && !(self.state.view3d.hovered
                    && (self.state.wiring_uses(sc.logical_key)
                        || self.state.copper_uses(sc.logical_key)))
                // Over a list Insert is its Add button (HPRJ-003).
                && !(sc.logical_key == egui::Key::Insert && crate::widgets::insert_adds(ctx))
                && ctx.input(|i| i.key_pressed(sc.logical_key))
                && self.state.action_enabled(&id)
                && ctx.input_mut(|i| i.consume_shortcut(&sc))
            {
                hits.push(id);
            }
        }
        for id in hits {
            if self.state.action_enabled(&id) {
                self.run(&id, &mut ActionContext::new());
            }
        }
    }

    /// Shortcuts of two keys pressed one after the other (ECU-088: Alt+E then Alt+M). The
    /// first key is taken only when a command behind it can run; the next key press then
    /// belongs to the sequence, whatever it is. Escape or a click ends it.
    fn key_sequences(
        &mut self,
        ctx: &egui::Context,
        keys: &[(String, String)],
        hits: &mut Vec<String>,
    ) {
        if ctx.input(|i| i.pointer.any_pressed()) {
            self.state.key_pending = None;
        }
        // Both keys can come within one frame, so the presses are gone through in order.
        let presses: Vec<(egui::Modifiers, egui::Key, bool)> = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Key {
                        key,
                        pressed: true,
                        repeat,
                        modifiers,
                        ..
                    } if !shortcut::is_modifier(*key) => Some((*modifiers, *key, *repeat)),
                    _ => None,
                })
                .collect()
        });
        for (modifiers, key, repeat) in presses {
            let text = shortcut::canonical(&egui::KeyboardShortcut::new(modifiers, key));
            let used = match self.state.key_pending.take() {
                // The first key held down is no second key.
                Some(first) if repeat && first == text => {
                    self.state.key_pending = Some(first);
                    true
                }
                Some(first) => {
                    let whole = shortcut::sequence(&first, &text);
                    let hit = keys.iter().find(|(_, k)| *k == whole);
                    self.state.status = match hit {
                        Some((id, _)) => {
                            hits.push(id.clone());
                            String::new()
                        }
                        None if key == egui::Key::Escape => String::new(),
                        None => format!("{whole}: {}", self.state.i18n.tr("No command")),
                    };
                    true
                }
                None => {
                    let begins = !repeat
                        && keys.iter().any(|(id, k)| {
                            k.split_once(' ').is_some_and(|(first, _)| first == text)
                                && self.state.action_enabled(id)
                        });
                    if begins {
                        self.state.status =
                            format!("{text}: {}", self.state.i18n.tr("Press the second key…"));
                        self.state.key_pending = Some(text);
                    }
                    begins
                }
            };
            if used {
                ctx.input_mut(|i| {
                    i.events.retain(|e| match e {
                        egui::Event::Key {
                            key: k,
                            pressed: true,
                            modifiers: m,
                            ..
                        } => (*m, *k) != (modifiers, key),
                        // What the key would have typed, into the input box for one.
                        egui::Event::Text(_) => false,
                        _ => true,
                    });
                });
            }
        }
    }

    /// Main window status bar (UI-012): the last status message and, at the right edge, an
    /// icon while there are system messages the user has not seen. Cursor, grid and zoom are
    /// in each editor's own status bar (UI-013).
    fn status_bar(&mut self, ui: &mut egui::Ui) {
        let i = self.state.i18n.clone();
        ui.horizontal(|ui| {
            // While pages are dragged, the status bar says what dropping them does (UI-022).
            ui.label(
                self.state
                    .drag_hint
                    .as_deref()
                    .unwrap_or(&self.state.status),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                crate::cloud_transfer::status(&mut self.state, ui, &i);
                // HLIB-024: how the open library stands with its master data.
                crate::library_sync_ui::status_icon(&mut self.state, ui, &i);
                // MCP-001: the agents' server, its address and the connected sessions.
                if let Some(status) = self.state.mcp_status() {
                    if ui
                        .small_button(i.tr("Stop agents"))
                        .on_hover_text(i.tr("End every agent session (MCP-010)"))
                        .clicked()
                    {
                        self.state.stop_mcp_agents();
                    }
                    if ui
                        .link(status)
                        .on_hover_text(i.tr(
                            "The MCP server agents work on this project through; click for the connected agents",
                        ))
                        .clicked()
                    {
                        self.state.mcp_sessions_open = true;
                    }
                    // MCP-011: review what agents did since their latest checkpoint.
                    if let Some((client, name)) = self.state.latest_checkpoint()
                        && ui
                            .small_button(i.tr("Review agent changes"))
                            .on_hover_text(i.tr(
                                "Accept or reject each agent step since the latest checkpoint (MCP-011)",
                            ))
                            .clicked()
                        && let Err(e) = self.state.open_review(&client, &name)
                    {
                        self.state.status = e;
                    }
                }
                // UI-052: that other programs can control this instance is always to be seen.
                if let Some(address) = self.state.remote.as_ref().map(|r| r.address()) {
                    if ui
                        .small_button(i.tr("Stop remote access"))
                        .on_hover_text(i.tr("Take no calls from other programs until Seized Schematic is started again (UI-052)"))
                        .clicked()
                    {
                        self.state.stop_remote();
                    }
                    ui.label(format!("{} {address}", i.tr("Remote access")))
                        .on_hover_text(i.tr(
                            "Other programs can run actions here (settings: Remote access)",
                        ));
                }
                // UI-012: "#" for out-of-date connections in the project, "*" on the page.
                let markers = self.state.connection_markers();
                if !markers.is_empty() {
                    ui.label(RichText::new(markers).strong()).on_hover_text(i.tr(
                        "Connections are out of date (#: in the project, *: on this page); update them with Project data > Update connections",
                    ));
                }
                let markers = self.state.routing_markers();
                if !markers.is_empty() {
                    ui.label(RichText::new(markers).strong()).on_hover_text(i.tr(
                        "The routing path network is outdated (~: in a layout space of the project, *: in the open one); route the project's connections again",
                    ));
                }
                // UI-012: "+" while the extended log slows the program; a click ends it.
                if self.state.settings.bool(crate::state::EXTENDED_LOG_SETTING)
                    && ui
                        .small_button(RichText::new("+").strong())
                        .on_hover_text(i.tr(
                            "The extended log is on: every command is written to the system message log. Click to switch it off",
                        ))
                        .clicked()
                    && let Err(e) = self
                        .state
                        .set_setting(crate::state::EXTENDED_LOG_SETTING, seized_core::value::Value::Bool(false))
                {
                    self.state.report_error(e);
                }
                // UI-012: the direct-editing marker while a text is edited in place.
                if self.state.direct_edit.is_some() {
                    crate::icons::badge(
                        ui,
                        crate::icons::ui::DIRECT_EDITING,
                        i.tr("Text being edited in place"),
                    );
                }
                // UI-002: a newer version exists.
                crate::updates_ui::status_icon(&mut self.state, ui);
                let unseen = self.state.errors.len() - self.state.messages_seen;
                let warn = ui.visuals().warn_fg_color;
                let size = ui.text_style_height(&egui::TextStyle::Button).round();
                let text = RichText::new(format!("{} {unseen}", i.tr("Messages:"))).color(warn);
                let button = match crate::icons::image(ui.ctx(), crate::icons::ui::WARNING, size, warn)
                {
                    Some(img) => egui::Button::image_and_text(img, text),
                    None => egui::Button::new(text),
                };
                if unseen > 0
                    && ui
                        .add(button)
                        .on_hover_text(i.tr("New system messages: click to show them"))
                        .clicked()
                {
                    self.state.show_messages = true;
                }
            });
        });
    }

    /// The System messages window and, when enabled, a short notice for each new message.
    fn system_messages(&mut self, ctx: &egui::Context) {
        let i = self.state.i18n.clone();
        let now = ctx.input(|inp| inp.time);
        let count = self.state.errors.len();
        if count > self.toast.map_or(self.state.messages_seen, |t| t.0) {
            self.toast = Some((count, now));
        }
        if self.state.show_messages {
            let mut open = true;
            egui::Window::new(i.tr("System messages"))
                .open(&mut open)
                .default_width(520.0)
                .show(ctx, |ui| {
                    if self.state.errors.is_empty() {
                        ui.weak(i.tr("No system messages."));
                    }
                    egui::ScrollArea::vertical()
                        .max_height(300.0)
                        .show(ui, |ui| {
                            for (n, m) in self.state.errors.iter().enumerate().rev() {
                                let mut text = RichText::new(m);
                                if n >= self.state.messages_seen {
                                    text = text.strong();
                                }
                                ui.label(text);
                            }
                        });
                    if ui.button(i.tr("Clear")).clicked() {
                        self.state.errors.clear();
                    }
                    // RPT-014: the stored log of this and earlier sessions.
                    egui::CollapsingHeader::new(i.tr("System message log"))
                        .id_salt("system_log_section")
                        .show(ui, |ui| crate::log_ui::show(&mut self.state, ui, &i));
                });
            self.state.show_messages = open;
            // Viewing the list marks every message as seen (the status bar icon goes).
            self.state.messages_seen = self.state.errors.len();
            self.toast = None;
        }
        const NOTICE_SECONDS: f64 = 6.0;
        if let Some((n, since)) = self.toast
            && n > self.state.messages_seen
            && self.state.settings.bool("user.gui.notify_messages")
        {
            let left = since + NOTICE_SECONDS - now;
            if left <= 0.0 {
                self.toast = Some((n, f64::NEG_INFINITY));
                return;
            }
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
            let last = self.state.errors.last().cloned().unwrap_or_default();
            egui::Area::new(egui::Id::unique("system_message_notice"))
                .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-12.0, -36.0))
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.set_max_width(360.0);
                        ui.label(RichText::new(i.tr("New system message")).strong());
                        ui.label(last);
                        if ui.link(i.tr("Show system messages")).clicked() {
                            self.state.show_messages = true;
                        }
                    });
                });
        }
    }

    fn start_screen(&mut self, ui: &mut egui::Ui) {
        let i = self.state.i18n.clone();
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.3);
            ui.heading(APP_NAME);
            ui.label(i.tr("Open or create a project to start."));
            ui.add_space(12.0);
            if ui.button(i.tr("New project…")).clicked() {
                self.run("project.new", &mut ActionContext::new());
            }
            if ui.button(i.tr("Open project…")).clicked() {
                self.run("project.open", &mut ActionContext::new());
            }
        });
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        // PART-003: what parts management opened works on its database.
        let managing = self
            .state
            .parts_management_dialog()
            .then(|| self.state.enter_parts_management());
        self.show_dialogs(ctx);
        if let Some(turn) = managing {
            self.state.leave_parts_management(turn);
        }
    }

    fn show_dialogs(&mut self, ctx: &egui::Context) {
        crate::config_files_ui::command_browser(&mut self.state, ctx);
        crate::support_ui::report_window(&mut self.state, ctx);
        crate::part_request_ui::window(&mut self.state, ctx);
        crate::updates_ui::show(&mut self.state, ctx);
        #[cfg(target_os = "macos")]
        for file in crate::platform::opened_files(ctx) {
            if let Err(e) = self.state.open_from_command_line(&file, None) {
                self.state.report_error(e);
            }
        }
        let i = self.state.i18n.clone();
        // PAGE-024: asked once the dialogs that added pages are closed.
        if self.state.dialog.is_none() && std::mem::take(&mut self.state.paths_prompt) {
            self.state.dialog = Some(Dialog::UpdatePaths);
        }
        // The dialog a closed one was opened from comes back.
        if self.state.dialog.is_none()
            && let Some(mut waiting) = self.state.waiting_dialog.take()
        {
            if let Dialog::GeneratePlc(d) = waiting.as_mut() {
                self.state.resume_plc_generation(d);
            }
            self.state.dialog = Some(*waiting);
        }
        // PRJ-054, PRJ-055: what a properties dialog edits is locked while it is open. Held
        // by another user it shows for viewing, until a refresh finds it free again.
        self.state.lock_dialog_shown();
        let Some(mut dialog) = self.state.dialog.take() else {
            return;
        };
        crate::multi_user_ui::set_held_by(ctx, self.state.dialog_held_by());
        let mut keep = true;
        let mut next = None;
        let title = match &dialog {
            Dialog::NewPage { .. } => "New page",
            Dialog::PageProperties { .. } => "Page properties",
            Dialog::NumberPages(_) => "Number pages",
            Dialog::EditElements(d) => d.title(),
            Dialog::Increment(_) => "Select increment",
            Dialog::Color(_) => "Colour",
            Dialog::SpecialText(_) => "Insert special text",
            Dialog::Block(_) => "Block properties",
            Dialog::CopyImage(_) => "Copy image file",
            Dialog::ClipDescription(d) if d.cut => "Cut",
            Dialog::ClipDescription(_) => "Copy",
            Dialog::ChooseClip(_) => "Paste",
            Dialog::SaveMacro(_) => "Save as macro",
            Dialog::InsertMacro(_) => "Insert macro",
            Dialog::ChooseMacro(_) => "Choose macro",
            Dialog::ExchangeMacro(_) => "Exchange macro variant",
            Dialog::InsertionMode { .. } => "Insertion mode",
            Dialog::Image(_) => "Image file",
            Dialog::Hyperlink(_) => "Hyperlink",
            Dialog::ReferencedFiles(_) => "Referenced files",
            Dialog::ExportPdf(_) => "Export PDF",
            Dialog::ExportImages(_) => "Export image files",
            Dialog::Print(d) if d.choosing_attached => "Select attached documents",
            Dialog::ExportDxf(_) => "Export DXF/DWG",
            Dialog::ImportDxf(_) => "Import DXF/DWG",
            Dialog::DxfMacros(_) => "Macros from DXF/DWG",
            Dialog::SqlServer(_) => "SQL Server database",
            Dialog::ManagementDatabase(_) => "Settings: Project management database",
            Dialog::Print(_) => "Print",
            Dialog::UpdatePaths => "Update path designations",
            Dialog::Qr(_) => "QR code",
            Dialog::FunctionDefinitions(_) => "Function definitions",
            Dialog::SymbolLibraries(_) => "Symbol libraries",
            Dialog::UpdateSymbolLibraries(_) => "Update symbol libraries",
            Dialog::MasterDataSync(_) => "Synchronize project",
            Dialog::ShippedMasterData(_) => "Synchronize system master data",
            Dialog::ShippedPrompt => "Shipped master data",
            Dialog::BackupMasterData(_) => "Back up master data",
            Dialog::RestoreMasterData(_) => "Restore master data",
            Dialog::SymbolSelect(_) => "Symbol selection",
            Dialog::Component(d) => d.subject.title(),
            Dialog::SyncTexts(_) => "Synchronize function texts",
            Dialog::PropertyArrangements(_) => "Property arrangements",
            Dialog::Text(d) => match d.target {
                crate::text_ui::TextTarget::Insert => "Insert text",
                crate::text_ui::TextTarget::Edit(_) => "Text properties",
            },
            Dialog::LayerAssign(_) => "Change layer assignment",
            Dialog::LayerPick(_) => "Select layer",
            Dialog::CoordInput(_) => "Coordinate input",
            Dialog::RelativeInput(_) => "Relative coordinate input",
            Dialog::ConfirmDeletePages { .. } => "Delete pages",
            Dialog::ConfirmDeleteFunctions { .. } => "Delete functions",
            Dialog::ConfirmDeleteConnections { .. } => "Delete connections",
            Dialog::ConfirmDeletePiping { .. } => "Delete piping",
            Dialog::RegenerateConnections => "Regenerate connections",
            Dialog::NewConnection(_) => "New connection",
            Dialog::PlaceDevice(_) => "Place device",
            Dialog::InterruptionPoint(_) => "Interruption point",
            Dialog::BundlePoint(_) => "Bundle connection point",
            Dialog::PotentialPoint(_) => "Potential definition point",
            Dialog::PipingPoint(_) => "Piping definition point",
            Dialog::BlockEdit(_) => "Properties",
            Dialog::ObjectSelection(_) => "Object selection",
            Dialog::CarryDesignation { .. } => "Carry over connection designation",
            Dialog::ConfirmDeletePotential { .. } => "Delete potential",
            Dialog::SortInterruptionPoints(_) => "Sort interruption points",
            Dialog::ConfirmDeleteInterruptionPoints { .. } => "Delete interruption points",
            Dialog::GenerateFunctions(d) if d.several => "Generate functions",
            Dialog::GenerateFunctions(_) => "New function",
            Dialog::NewTerminals(_) => "New terminals (devices)",
            Dialog::CableSelection(_) => "Automatic cable selection",
            Dialog::CableLengths(_) => "Add up cable lengths",
            Dialog::RenameDevice(_) => "Rename device",
            Dialog::StructureBox(_) => "Structure box",
            Dialog::MacroBox(_) => "Macro box",
            Dialog::LayoutSpace(_) => "Layout space",
            Dialog::ConfirmSubordinateUpdate { .. } => "Update macro",
            Dialog::RenameIdentifier { .. } => "Rename structure identifier",
            Dialog::GenerateMacros(_) => "Generate macros automatically",
            Dialog::GeneratePlc(_) => "Generate PLC schematic",
            Dialog::ProjectOptions(_) => "Project options",
            Dialog::ProjectSection(_) => "Section",
            Dialog::GenerateRevision(_) => "Generate revision",
            Dialog::CompleteRevision(d) => {
                if d.pages.is_some() {
                    "Complete pages"
                } else {
                    "Complete project"
                }
            }
            Dialog::RemoveWriteProtection => "Remove write protection",
            Dialog::LastAction => "Last action",
            Dialog::ConfirmExit => "Exit",
            Dialog::McpConfirm => "Agent request",
            Dialog::Scripts => "Scripts",
            Dialog::Plugins => "Plug-ins",
            Dialog::ModelVariables(_) => "Model variables",
            Dialog::EditRevisions(_) => "Edit revision data",
            Dialog::DeleteRevisionMarkers(_) => "Delete revision markers",
            Dialog::DeletedPages(_) => "Deleted pages",
            Dialog::DescribeChange(_) => "Describe the change",
            Dialog::Dictionary(_) => "Dictionary",
            Dialog::Translate(_) => "Translate",
            Dialog::RemoveTranslation(_) => "Remove translation",
            Dialog::TranslationSettings(_) => "Translation settings",
            Dialog::TranslationTest(_) => "Test translation",
            Dialog::Multilingual(_) => "Multilingual input",
            Dialog::Comment(_) => "Comment",
            Dialog::ImportPdfComments(_) => "Import PDF comments",
            Dialog::ProjectRules(d) => match d.run {
                crate::compress_ui::Run::Compress => "Compress project",
                crate::compress_ui::Run::CleanUp => "Clean up project",
            },
            Dialog::AutomationRun(_) => "Run: Automated processing",
            Dialog::Verify(_) => "Verify project",
            Dialog::ExternalEdit(_) => "Edit externally",
            Dialog::Subprojects(_) => "Subprojects",
            Dialog::ImportProjectXml(_) => "Import project",
            Dialog::CustomerData(_) => "Read customer data",
            Dialog::WorkingSections(d) => {
                if d.admin {
                    "Define working sections as project administrator"
                } else {
                    "Define working sections"
                }
            }
            Dialog::PartsEditImport(_) => "Import parts data",
            Dialog::VerifyResults(_) => "Project verification results",
            Dialog::AutomationSettings(_) => "Settings: Automated processing",
            Dialog::GenerateReference(_) => "Generate reference project",
            Dialog::CompareProjects(_) => "Compare projects",
            Dialog::ComparisonResults(_) => "Comparison results",
            Dialog::PrepareMacros(_) => "Prepare for automatic generation",
            Dialog::Placeholder(_) => "Placeholder object",
            Dialog::AssignValueSet(_) => "Assign value set",
            Dialog::MacroUpdateSettings(_) => "Settings: Update macros / Exchange macro variant",
            Dialog::OpenSymbol(_) => "Open symbol",
            Dialog::NewSymbol(_) => "New symbol",
            Dialog::SymbolProperties(_) => "Symbol properties",
            Dialog::NewVariant(_) => "New variant",
            Dialog::NumberSymbolPoints(_) => "Number connection points",
            Dialog::PlaceSymbolProperty(_) => "Place property",
            Dialog::SymbolPoint(_) => "Connection point",
            Dialog::Junction(d) => crate::connection_symbols_ui::dialog_title(d.choice.number),
            Dialog::DefinitionPoint(_) => "Connection definition point",
            Dialog::ConnectionTables(_) => "Connection colours and cross-sections",
            Dialog::SymbolArrangements(_) => "Arrangements",
            Dialog::SymbolContactImage(_) => "Contact image of the symbol",
            Dialog::NumberingFormats(_) => "Numbering formats",
            Dialog::DeviceNumbering(d) if d.proposals.is_some() => "Numbering preview",
            Dialog::DeviceNumbering(_) => "Number devices",
            Dialog::ConnectionNumbering(d) if d.proposals.is_some() => {
                "Preview of connection numbering"
            }
            Dialog::ConnectionNumbering(d) => d.command.title(),
            Dialog::MultiLevel(_) => "Generate multi-level terminals",
            Dialog::StripEditor(_) => "Edit terminal strip",
            Dialog::NumberTerminals(_) => "Number terminals",
            Dialog::PlugEditor(_) => "Edit plug",
            Dialog::GenerateCables(_) => "Generate cables",
            Dialog::NumberCables(_) => "Number cables",
            Dialog::EditCable(_) => "Edit cable",
            Dialog::EditRack(_) => "Edit rack",
            Dialog::PlcReuse(_) => "Use existing PLC points",
            Dialog::PlcMoveIo(_) => "Move PLC inputs/outputs",
            Dialog::PlcAddress(_) => "Address PLC connection points",
            Dialog::PlcStarts(_) => "Start addresses",
            Dialog::PlcSchemes(_) => "PLC-specific settings",
            Dialog::PlcAssignment(_) => "Assignment list",
            Dialog::PlcUseAddresses(_) => "Use addresses",
            Dialog::CorrectMains(_) => "Correct main functions",
            Dialog::SyncRepresentations(_) => "Synchronize representations",
            Dialog::OptimizeDistributed(_) => "Optimize distributed terminals",
            Dialog::Identifiers(_) => "Identifiers",
            Dialog::Subclasses(_) => "Identifier subclasses",
            Dialog::PartsSource(_) => "Parts database",
            Dialog::DeviceSelection(_) => "Device selection",
            Dialog::NewDevice(_) => "New device",
            Dialog::DeviceList(_) => "Device list",
            Dialog::PartsSync(_) => "Synchronize parts",
            Dialog::DeleteStoredProperties(_) => "Delete stored part properties",
            Dialog::AddPart(_) => "Add part",
            Dialog::Reroute(_) => "Change route",
            Dialog::Segment(d) if d.template.is_some() => "Segment template",
            Dialog::Segment(_) => "Segment",
            Dialog::MacroPlacement(_) => "Select representation type and variant",
            Dialog::UpdateDetailed(_) => "Update detailed planning",
            Dialog::SegmentDefinitions(_) => "Configure segment definitions",
            Dialog::Reports(_) => "Reports",
            Dialog::Labeling(_) => "Manufacturing data export / Labeling",
            Dialog::RunCheck(_) => "Run check",
            Dialog::InterruptionSchemes(_) => "Interruption point symbol schemes",
            Dialog::PlcNumbering(_) => "Number using PLC data",
            Dialog::PlcNumberingPreview(_) => "Preview of numbering using PLC data",
            Dialog::Designations(_) => "Connection point designations",
            Dialog::CopySymbols(_) => "Copy symbols",
            Dialog::AssignTags(_) => "Assign tags",
            Dialog::InsertCenterScheme(_) => "Insert center",
            Dialog::TableScheme(_) => "Table editing scheme",
            Dialog::Find(_) => "Find",
            Dialog::TagManagement(_) => "Tag management",
            Dialog::NewSymbolLibrary(_) => "New symbol library",
            Dialog::SymbolLibraryProperties(_) => "Symbol library properties",
            Dialog::ImportSymbolLibrary(_) => "Import symbol library",
            Dialog::PrintSymbolLibrary(_) => "Print symbol library",
            Dialog::ScaleSymbolLibrary(_) => "Copy and scale symbol library",
            Dialog::ExportSymbols(_) => "Export symbols",
            Dialog::ImportSymbol(_) => "Import symbol",
            Dialog::CloseSymbolEditor => "Close symbol editor",
            Dialog::NewForm(_) => "New form",
            Dialog::OpenForm(_) => "Open form",
            Dialog::CopyForm(_) => "Copy form",
            Dialog::FormProperties(_) => "Form properties",
            Dialog::FormPlaceholder(_) => "Placeholder text",
            Dialog::FormSpecial(_) => "Special text",
            Dialog::FormNextForm(_) => "Insertion point of next form",
            Dialog::FormArea(_) => "Dynamic area",
            Dialog::FormMessages(_) => "Check form",
            Dialog::Frames(d) => match d.kind {
                crate::plot_frame_editor::FramesKind::Open => "Open plot frame",
                crate::plot_frame_editor::FramesKind::New => "New plot frame",
                crate::plot_frame_editor::FramesKind::Copy => "Copy plot frame",
                crate::plot_frame_editor::FramesKind::Print => "Print plot frames",
            },
            Dialog::FrameProperties(_) => "Plot frame properties",
            Dialog::FrameField(_) => "Title block field",
            Dialog::Outline(d) => d.title(),
            Dialog::Area(d) => d.title(),
            Dialog::PastePages(_) => "Insert pages",
            Dialog::CopyFromProject(_) => "Copy pages from project",
            Dialog::CopyProject(_) => "Copy project",
            Dialog::Backup(_) => "Back up projects",
            Dialog::Restore(_) => "Restore projects",
            Dialog::ListColumns(_) => "Configure representation",
            Dialog::Reorganize(_) => "Reorganize project",
            Dialog::SyncProjectData(_) => "Synchronize project data",
            Dialog::ConfirmOpen { .. } => "Synchronised folder",
            Dialog::ConfirmUpgrade { .. } => "Project of an older version",
        };
        egui::Window::new(i.tr(title))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| match &mut dialog {
                Dialog::ConfirmOpen {
                    path,
                    mode,
                    message,
                } => {
                    ui.set_max_width(420.0);
                    ui.label(message.as_str());
                    match ok_cancel(ui, &i, "Open anyway") {
                        Some(true) => {
                            if let Err(e) = self.state.open_project_confirmed(path, *mode) {
                                self.state.status = e;
                            }
                            keep = false;
                        }
                        Some(false) => keep = false,
                        None => {}
                    }
                }
                Dialog::ConfirmUpgrade { path, mode } => {
                    ui.set_max_width(420.0);
                    ui.label(i.tr(
                        "The project was made by an older version. Import it? It is backed up into its directory first; afterwards older versions cannot open it.",
                    ));
                    match ok_cancel(ui, &i, "Import") {
                        Some(true) => {
                            if let Err(e) = self.state.open_upgraded_project(path, *mode) {
                                self.state.status = e;
                            }
                            keep = false;
                        }
                        Some(false) => keep = false,
                        None => {}
                    }
                }
                Dialog::NewPage {
                    name,
                    page_type,
                    description,
                    structure,
                    document,
                    store_document,
                    error,
                } => {
                    let syntax = self.state.page_structure.syntax.clone();
                    if let Some(block) = structure_editor(
                        ui,
                        &i,
                        structure,
                        &syntax,
                        &mut self.state.picked_identifier,
                    ) {
                        self.state.identifier_picker = Some(crate::filter_ui::IdentifierPicker::new(block));
                    }
                    egui::Grid::new("npg").num_columns(2).show(ui, |ui| {
                        field(ui, i.tr("Page name"), name);
                        ui.end_row();
                        page_type_combo(ui, &i, page_type, "ptype", true);
                        ui.end_row();
                        field(ui, i.tr("Description"), description);
                        ui.end_row();
                        // External document pages refer to a file (PAGE-011).
                        if *page_type == PageType::External {
                            let l = ui.label(i.tr("Document"));
                            ui.horizontal(|ui| {
                                ui.text_edit_singleline(document).labelled_by(l.id);
                                crate::widgets::path_variable_menu(
                                    ui,
                                    &i,
                                    &self.state.project_path_vars(),
                                    document,
                                );
                                if ui.button(i.tr("Browse…")).clicked()
                                    && let Some(f) = self.state.picker.open_file(
                                        &self.state.projects_dir,
                                        crate::picker::FileKind::Document,
                                    )
                                {
                                    *document = f.display().to_string();
                                }
                            });
                            ui.end_row();
                            ui.label("");
                            ui.checkbox(
                                store_document,
                                i.tr("Copy into the project's documents folder"),
                            )
                            .on_hover_text(
                                i.tr("Stored documents are included in backups and basic projects"),
                            );
                            ui.end_row();
                        }
                    });
                    ui.weak(format!(
                        "{}: {}",
                        i.tr("Full page name"),
                        preview_full_name(structure, name, &self.state.page_structure)
                    ));
                    show_error(ui, error);
                    ui.separator();
                    let mut create = false;
                    let mut close_after = false;
                    ui.horizontal(|ui| {
                        if ui.button(i.tr("OK")).clicked() {
                            create = true;
                            close_after = true;
                        }
                        if ui
                            .button(i.tr("Apply"))
                            .on_hover_text(i.tr("Create the page and keep this dialog open"))
                            .clicked()
                        {
                            create = true;
                        }
                        if ui.button(i.tr("Clear fields")).clicked() {
                            description.clear();
                            for (_, v) in structure.iter_mut() {
                                v.clear();
                            }
                            *name = self.state.suggest_page_name(structure);
                        }
                        if ui.button(i.tr("Cancel")).clicked()
                            || ui.input(|inp| inp.key_pressed(egui::Key::Escape))
                        {
                            keep = false;
                        }
                    });
                    // Ignoring syntax errors applies again, without the check (PDAT-011).
                    if let Some(close) = self.state.syntax_ignored {
                        create = true;
                        close_after = close;
                    }
                    if create && self.state.syntax_gate(structure, close_after) {
                        let created = if *page_type == PageType::External {
                            self.state.create_document_page(
                                name,
                                description,
                                structure,
                                std::path::Path::new(document.trim()),
                                *store_document,
                            )
                        } else {
                            self.state
                                .create_page_in(name, *page_type, description, structure)
                        };
                        match created {
                            Ok(_) => {
                                *error = None;
                                if close_after {
                                    keep = false;
                                } else {
                                    *name = self.state.suggest_page_name(structure);
                                    description.clear();
                                }
                            }
                            Err(e) => *error = Some(e),
                        }
                    }
                }
                Dialog::ConfirmDeletePages { ids } => {
                    ui.label(format!(
                        "{} {} {}",
                        i.tr("Delete"),
                        ids.len(),
                        i.tr("page(s)?")
                    ));
                    ui.horizontal(|ui| {
                        if ui.button(i.tr("Delete")).clicked() {
                            if let Err(e) = self.state.delete_pages(ids) {
                                self.state.status = e;
                            }
                            keep = false;
                        }
                        if ui.button(i.tr("Cancel")).clicked()
                            || ui.input(|inp| inp.key_pressed(egui::Key::Escape))
                        {
                            keep = false;
                        }
                    });
                }
                Dialog::CableLengths(d) => {
                    keep = !crate::cable_parts_ui::lengths_ui(&mut self.state, ui, &i, d);
                }
                Dialog::CableSelection(d) => {
                    keep = !crate::cable_parts_ui::dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::NewTerminals(d) => {
                    keep = !crate::terminal_devices_ui::dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::GenerateFunctions(d) => {
                    keep = !crate::device_nav::generate_ui(&mut self.state, ui, &i, d);
                }
                Dialog::StructureBox(d) => {
                    keep = !crate::boxes_ui::dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::LayoutSpace(d) => {
                    keep = !crate::layout_space_props_ui::dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::MacroBox(d) => {
                    keep = !crate::macro_box_ui::dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::RenameIdentifier {
                    block,
                    old,
                    new,
                    subs,
                    error,
                } => {
                    ui.label(format!("{}: {old}", i.tr(block.label())));
                    let l = ui.label(i.tr("New name"));
                    let r = ui.text_edit_singleline(new).labelled_by(l.id);
                    if !r.has_focus() && !r.lost_focus() {
                        r.request_focus();
                    }
                    if let Some(subs) = subs {
                        ui.checkbox(subs, i.tr("Rename the sub-identifiers too"));
                    }
                    ui.weak(i.tr(
                        "Pages and device tags are rewritten; the update cannot be undone.",
                    ));
                    if let Some(e) = error {
                        ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
                    }
                    match ok_cancel(ui, &i, "Rename") {
                        Some(true) => match self.state.rename_identifier(
                            *block,
                            old,
                            new,
                            subs.unwrap_or(false),
                        ) {
                            Ok(()) => keep = false,
                            Err(e) => *error = Some(e),
                        },
                        Some(false) => keep = false,
                        None => {}
                    }
                }
                Dialog::ConfirmSubordinateUpdate { element, letter } => {
                    ui.label(i.tr(
                        "The macro's box is subordinate: update it anyway?",
                    ));
                    ui.horizontal(|ui| {
                        if ui.button(i.tr("Update")).clicked() {
                            if let Err(e) = self.state.replace_placed_macro(*element, *letter) {
                                self.state.status = e;
                            }
                            keep = false;
                        }
                        if ui.button(i.tr("Cancel")).clicked() {
                            keep = false;
                        }
                    });
                }
                Dialog::GenerateMacros(d) => {
                    keep = !crate::macro_generation_ui::generate_ui(&mut self.state, ui, &i, d);
                }
                Dialog::GeneratePlc(d) => {
                    keep = !crate::plc_generation_ui::generate_ui(&mut self.state, ui, &i, d);
                }
                Dialog::ProjectOptions(d) => {
                    keep = !crate::options_ui::options_ui(&mut self.state, ui, &i, d);
                }
                Dialog::ProjectSection(d) => {
                    keep = !crate::options_ui::section_ui(&mut self.state, ui, &i, d);
                }
                Dialog::GenerateRevision(d) => {
                    keep = !crate::revision_ui::generate_ui(&mut self.state, ui, &i, d);
                }
                Dialog::CompleteRevision(d) => {
                    keep = !crate::revision_ui::complete_ui(&mut self.state, ui, &i, d);
                }
                Dialog::RemoveWriteProtection => {
                    keep = !crate::revision_ui::unprotect_ui(&mut self.state, ui, &i);
                }
                Dialog::LastAction => {
                    match &self.state.last_action {
                        Some((id, params)) => {
                            let label = self.state.actions.get(id).map_or(id.as_str(), |d| d.label);
                            ui.label(format!("{}: {id}", i.tr(label)));
                            let line = params.command_line(id);
                            ui.horizontal(|ui| {
                                ui.monospace(&line);
                                if ui.button(i.tr("Copy")).clicked() {
                                    ui.ctx().copy_text(line.clone());
                                }
                            });
                        }
                        None => {
                            ui.weak(i.tr("No action has run yet."));
                        }
                    }
                    keep = !ui.button(i.tr("Close")).clicked();
                }
                Dialog::Scripts => {
                    keep = !crate::scripting::scripts_ui(&mut self.state, ui, &i);
                }
                Dialog::Plugins => {
                    keep = !crate::plugins::manager_ui(&mut self.state, ui, &i);
                }
                Dialog::McpConfirm => {
                    let question = self
                        .state
                        .mcp
                        .as_ref()
                        .and_then(|m| m.pending.first())
                        .map(|p| p.held.question.clone());
                    match question {
                        None => keep = false,
                        Some(q) => {
                            ui.label(q);
                            ui.horizontal(|ui| {
                                if ui.button(i.tr("Allow")).clicked() {
                                    self.state.answer_mcp(true);
                                    keep = false;
                                }
                                if ui.button(i.tr("Refuse")).clicked() {
                                    self.state.answer_mcp(false);
                                    keep = false;
                                }
                            });
                        }
                    }
                }
                Dialog::ConfirmExit => keep = self.state.exit_ui(ui),
                Dialog::ModelVariables(d) => {
                    keep = !crate::model_vars_ui::editor_ui(&mut self.state, ui, &i, d);
                }
                Dialog::EditRevisions(d) => {
                    keep = !crate::revision_ui::edit_ui(&mut self.state, ui, &i, d);
                }
                Dialog::Translate(d) => {
                    keep = !crate::translation_ui::translate_ui(&mut self.state, ui, &i, d);
                }
                Dialog::RemoveTranslation(d) => {
                    keep = !crate::translation_ui::remove_ui(&mut self.state, ui, &i, d);
                }
                Dialog::ProjectRules(d) => {
                    keep = !crate::compress_ui::ui(&mut self.state, ui, &i, d);
                }
                Dialog::CustomerData(d) => {
                    keep = !crate::project_info_ui::customer_ui(&mut self.state, ui, &i, d);
                }
                Dialog::ImportProjectXml(d) => {
                    keep = !crate::project_exchange_ui::import_ui(&mut self.state, ui, &i, d);
                }
                Dialog::Subprojects(d) => {
                    keep = !crate::subprojects_ui::subprojects_ui(&mut self.state, ui, &i, d);
                }
                Dialog::WorkingSections(d) => {
                    keep = !crate::working_sections_ui::sections_ui(&mut self.state, ui, &i, d);
                }
                Dialog::ExternalEdit(d) => {
                    keep = !crate::external_edit_ui::edit_ui(&mut self.state, ui, &i, d);
                }
                Dialog::PartsEditImport(d) => {
                    keep = !crate::external_edit_ui::parts_import_ui(&mut self.state, ui, &i, d);
                }
                Dialog::Verify(d) => {
                    keep = !crate::verification_ui::verify_ui(&mut self.state, ui, &i, d);
                }
                Dialog::VerifyResults(d) => {
                    keep = !crate::verification_ui::results_ui(&mut self.state, ui, &i, d);
                }
                Dialog::AutomationRun(d) => {
                    keep = !crate::automated_ui::run_ui(&mut self.state, ui, &i, d);
                }
                Dialog::AutomationSettings(d) => {
                    keep = !crate::automated_ui::settings_ui(&mut self.state, ui, &i, d);
                }
                Dialog::ImportPdfComments(p) => {
                    keep = !crate::comment_ui::import_ui(&mut self.state, ui, &i, p);
                }
                Dialog::Comment(d) => {
                    keep = !crate::comment_ui::dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::Multilingual(d) => {
                    keep = !crate::translation_ui::multilingual_ui(&mut self.state, ui, &i, d);
                }
                Dialog::TranslationTest(d) => {
                    keep = !crate::translation_ui::test_ui(&mut self.state, ui, &i, d);
                }
                Dialog::TranslationSettings(d) => {
                    keep = !crate::translation_ui::settings_ui(&mut self.state, ui, &i, d);
                }
                Dialog::Dictionary(d) => {
                    keep = !crate::dictionary_ui::ui(&mut self.state, ui, &i, d);
                }
                Dialog::DeletedPages(d) => {
                    keep = !crate::revision_ui::deleted_pages_ui(&mut self.state, ui, &i, d);
                }
                Dialog::DescribeChange(d) => {
                    keep = !crate::revision_ui::describe_ui(&mut self.state, ui, &i, d);
                }
                Dialog::DeleteRevisionMarkers(d) => {
                    keep = !crate::revision_ui::delete_markers_ui(&mut self.state, ui, &i, d);
                }
                Dialog::GenerateReference(d) => {
                    keep = !crate::compare_ui::reference_ui(&mut self.state, ui, &i, d);
                }
                Dialog::CompareProjects(d) => {
                    keep = !crate::compare_ui::compare_ui(&mut self.state, ui, &i, d);
                }
                Dialog::ComparisonResults(d) => {
                    keep = !crate::compare_ui::results_ui(&mut self.state, ui, &i, d);
                }
                Dialog::Placeholder(d) => {
                    keep = !crate::placeholder_ui::dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::AssignValueSet(d) => {
                    keep = !crate::placeholder_ui::assign_ui(&mut self.state, ui, &i, d);
                }
                Dialog::PrepareMacros(d) => {
                    keep = !crate::macro_generation_ui::prepare_ui(&mut self.state, ui, &i, d);
                }
                Dialog::MacroUpdateSettings(d) => {
                    keep = !crate::macro_box_ui::update_settings_ui(&mut self.state, ui, &i, d);
                }
                Dialog::OpenSymbol(d) => {
                    keep = !crate::symbol_editor::open_dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::NewSymbol(d) => {
                    keep = !crate::symbol_editor::new_dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::SymbolProperties(d) => {
                    keep = !crate::symbol_editor::properties_dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::NewVariant(d) => {
                    keep = !crate::symbol_editor::new_variant_ui(&mut self.state, ui, &i, d);
                }
                Dialog::NewSymbolLibrary(d) => {
                    keep = !crate::library_files::new_library_ui(&mut self.state, ui, &i, d);
                }
                Dialog::SymbolLibraryProperties(d) => {
                    keep = !crate::library_files::properties_ui(&mut self.state, ui, &i, d);
                }
                Dialog::PrintSymbolLibrary(d) => {
                    // OK opens the print dialog, which takes its place.
                    keep = !crate::library_files::print_library_ui(&mut self.state, ui, &i, d);
                }
                Dialog::ImportSymbolLibrary(d) => {
                    keep = !crate::library_files::import_library_ui(&mut self.state, ui, &i, d);
                }
                Dialog::ScaleSymbolLibrary(d) => {
                    keep = !crate::library_files::scale_ui(&mut self.state, ui, &i, d);
                }
                Dialog::ExportSymbols(d) => {
                    keep = !crate::library_files::export_symbols_ui(&mut self.state, ui, &i, d);
                }
                Dialog::ImportSymbol(d) => {
                    keep = !crate::library_files::import_symbol_ui(&mut self.state, ui, &i, d);
                }
                Dialog::Find(d) => {
                    keep = !crate::find_ui::find_ui(&mut self.state, ui, &i, d);
                }
                Dialog::InsertCenterScheme(d) => {
                    keep = !crate::insert_center::scheme_dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::TableScheme(d) => {
                    keep = !crate::table_edit_ui::scheme_dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::AssignTags(d) => {
                    keep = !crate::tags_ui::assign_ui(&mut self.state, ui, &i, d);
                }
                Dialog::TagManagement(d) => {
                    keep = !crate::tags_ui::management_ui(&mut self.state, ui, &i, d);
                }
                Dialog::CopySymbols(d) => {
                    keep = !crate::symbol_editor::copy_symbols_ui(&mut self.state, ui, &i, d);
                }
                Dialog::NumberingFormats(d) => {
                    keep = !crate::numbering_ui::formats_ui(&mut self.state, ui, &i, d);
                }
                Dialog::DeviceNumbering(d) => {
                    keep = !crate::numbering_ui::device_numbering_ui(&mut self.state, ui, &i, d);
                }
                Dialog::ConnectionNumbering(d) => {
                    keep = !crate::connection_numbering_ui::run_ui(&mut self.state, ui, &i, d);
                }
                Dialog::MultiLevel(d) => {
                    keep = !crate::terminal_ui::multi_level_ui(&mut self.state, ui, &i, d);
                }
                Dialog::StripEditor(d) => {
                    keep = !crate::strip_ui::editor_ui(&mut self.state, ui, &i, d);
                }
                Dialog::GenerateCables(d) => {
                    keep = !crate::cable_nav::generate_ui(&mut self.state, ui, &i, d);
                }
                Dialog::NumberCables(d) => {
                    keep = !crate::cable_nav::number_ui(&mut self.state, ui, &i, d);
                }
                Dialog::EditCable(d) => {
                    keep = !crate::cable_nav::edit_cable_ui(&mut self.state, ui, &i, d);
                }
                Dialog::EditRack(d) => {
                    keep = !crate::plc_nav::edit_rack_ui(&mut self.state, ui, &i, d);
                }
                Dialog::PlcReuse(d) => {
                    keep = !crate::plc_nav::reuse_ui(&mut self.state, ui, &i, d);
                }
                Dialog::PlcMoveIo(d) => {
                    keep = !crate::plc_nav::move_io_ui(&mut self.state, ui, &i, d);
                }
                Dialog::PlcAddress(d) => {
                    keep = !crate::plc_address_ui::address_ui(&mut self.state, ui, &i, d);
                }
                Dialog::PlcStarts(d) => {
                    keep = !crate::plc_address_ui::starts_ui(&mut self.state, ui, &i, d);
                }
                Dialog::PlcSchemes(d) => {
                    keep = !crate::plc_address_ui::scheme_ui(&mut self.state, ui, &i, d);
                }
                Dialog::PlcAssignment(d) => {
                    keep = !crate::plc_list_ui::assignment_ui(&mut self.state, ui, &i, d);
                }
                Dialog::PlcUseAddresses(d) => {
                    keep = !crate::plc_list_ui::use_addresses_ui(&mut self.state, ui, &i, d);
                }
                Dialog::CorrectMains(d) => {
                    keep = !crate::global_ui::correct_ui(&mut self.state, ui, &i, d);
                }
                Dialog::SyncRepresentations(d) => {
                    keep = !crate::global_ui::sync_ui(&mut self.state, ui, &i, d);
                }
                Dialog::PlugEditor(d) => {
                    keep = !crate::plug_ui::editor_ui(&mut self.state, ui, &i, d);
                }
                Dialog::NumberTerminals(d) => {
                    keep = !crate::terminal_numbering_ui::number_ui(&mut self.state, ui, &i, d);
                }
                Dialog::OptimizeDistributed(d) => {
                    keep = !crate::terminal_ui::optimize_ui(&mut self.state, ui, &i, d);
                }
                Dialog::Designations(d) => {
                    keep = !crate::numbering_ui::designations_ui(&mut self.state, ui, &i, d);
                }
                Dialog::Identifiers(d) => {
                    keep = !crate::numbering_ui::identifiers_ui(&mut self.state, ui, &i, d);
                }
                Dialog::PartsSource(d) => {
                    keep = !crate::parts_ui::source_ui(&mut self.state, ui, &i, d);
                }
                Dialog::RunCheck(d) => {
                    keep = !crate::check_ui::run_ui(&mut self.state, ui, &i, d);
                }
                Dialog::SaveMacro(d) => {
                    keep = !crate::macro_ui::save_macro_ui(&mut self.state, ui, &i, d);
                }
                Dialog::ExchangeMacro(d) => {
                    keep = !crate::macro_ui::exchange_macro_ui(&mut self.state, ui, &i, d);
                }
                Dialog::ChooseMacro(d) => {
                    keep = !crate::macro_choice_ui::dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::InsertMacro(d) => {
                    keep = !crate::macro_ui::insert_macro_ui(&mut self.state, ui, &i, d);
                }
                Dialog::MasterDataSync(d) => {
                    keep = !crate::master_data_ui::sync_ui(&mut self.state, ui, &i, d);
                }
                Dialog::ShippedMasterData(d) => {
                    keep = !crate::master_data_ui::shipped_ui(&mut self.state, ui, &i, d);
                }
                Dialog::BackupMasterData(d) => {
                    keep = !crate::master_data_backup_ui::backup_ui(&mut self.state, ui, &i, d);
                }
                Dialog::RestoreMasterData(d) => {
                    keep = !crate::master_data_backup_ui::restore_ui(&mut self.state, ui, &i, d);
                }
                Dialog::ShippedPrompt => {
                    keep = !crate::master_data_ui::shipped_prompt_ui(&mut self.state, ui, &i);
                }
                Dialog::Reports(d) => {
                    keep = !crate::reports_ui::dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::Labeling(d) => {
                    keep = !crate::labeling_ui::dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::DeviceSelection(d) => {
                    keep = !crate::device_selection_ui::dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::AddPart(d) => {
                    keep = !crate::device_list_ui::add_part_ui(&mut self.state, ui, &i, d);
                }
                Dialog::Reroute(d) => {
                    keep = !crate::routing_ui::dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::Segment(d) => {
                    keep = !crate::segment_dialog_ui::segment_ui(&mut self.state, ui, &i, d);
                }
                Dialog::MacroPlacement(d) => {
                    keep = !crate::planning_place_ui::macro_placement_ui(&mut self.state, ui, &i, d);
                }
                Dialog::UpdateDetailed(d) => {
                    keep = !crate::planning_place_ui::update_ui(&mut self.state, ui, &i, d);
                }
                Dialog::SegmentDefinitions(d) => {
                    keep = !crate::segment_definitions_ui::definitions_ui(&mut self.state, ui, &i, d);
                }
                Dialog::PartsSync(d) => {
                    keep = !crate::parts_sync_ui::dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::DeleteStoredProperties(d) => {
                    keep = !crate::stored_properties_ui::dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::DeviceList(d) => {
                    keep = !crate::device_list_ui::dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::NewDevice(d) => {
                    keep = !crate::device_insert_ui::new_device_ui(&mut self.state, ui, &i, d);
                }
                Dialog::Subclasses(d) => {
                    keep = !crate::subclass_ui::dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::InterruptionSchemes(d) => {
                    keep = !crate::smart_connect_ui::dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::PlcNumbering(d) => {
                    keep = !crate::plc_numbering_ui::run_ui(&mut self.state, ui, &i, d);
                }
                Dialog::PlcNumberingPreview(d) => {
                    keep = !crate::plc_numbering_ui::preview_ui(&mut self.state, ui, &i, d);
                }
                Dialog::SymbolContactImage(d) => {
                    keep = !crate::symbol_editor::contact_image_dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::SymbolArrangements(d) => {
                    keep = !crate::symbol_editor::arrangements_ui(&mut self.state, ui, &i, d);
                }
                Dialog::SymbolPoint(d) => {
                    keep = !crate::symbol_editor::point_dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::Junction(d) => {
                    keep =
                        !crate::connection_symbols_ui::junction_dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::DefinitionPoint(d) => {
                    keep = !crate::definition_point_ui::dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::ConnectionTables(d) => {
                    keep = !crate::definition_point_ui::tables_ui(&mut self.state, ui, &i, d);
                }
                Dialog::PlaceSymbolProperty(d) => {
                    keep = !crate::symbol_editor::place_property_ui(&mut self.state, ui, &i, d);
                }
                Dialog::NewForm(d) => {
                    keep = !crate::form_editor::new_dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::OpenForm(d) => {
                    keep = !crate::form_editor::open_dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::CopyForm(d) => {
                    keep = !crate::form_editor::copy_dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::FormProperties(d) => {
                    keep = !crate::form_editor::properties_dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::FormPlaceholder(d) => {
                    keep = !crate::form_editor::placeholder_dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::FormSpecial(d) => {
                    keep = !crate::form_editor::special_dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::FormNextForm(d) => {
                    keep = !crate::form_editor::next_form_dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::FormArea(d) => {
                    keep = !crate::form_editor::area_dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::FormMessages(d) => {
                    keep = !crate::form_editor::messages_ui(&mut self.state, ui, &i, d);
                }
                Dialog::Frames(d) => {
                    keep = !crate::plot_frame_editor::frames_dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::FrameProperties(d) => {
                    keep = !crate::plot_frame_editor::properties_dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::FrameField(d) => {
                    keep = !crate::plot_frame_editor::field_dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::Outline(d) => {
                    keep = !crate::outline_ui::dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::Area(d) => {
                    keep = !crate::drilling3d_ui::dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::NumberSymbolPoints(order) => {
                    keep = !crate::symbol_editor::numbering_ui(&mut self.state, ui, &i, order);
                }
                Dialog::CloseSymbolEditor => {
                    ui.label(i.tr("Save the open symbols in their library first?"));
                    ui.horizontal(|ui| {
                        let close = |state: &mut crate::state::AppState, save: bool| {
                            let saved = if save { state.save_symbols().map(|_| ()) } else { Ok(()) };
                            if let Err(e) = saved.and_then(|()| state.close_symbol_editor()) {
                                state.status = e;
                            }
                        };
                        if ui.button(i.tr("Yes")).clicked() {
                            close(&mut self.state, true);
                            keep = false;
                        }
                        if ui.button(i.tr("No")).clicked() {
                            close(&mut self.state, false);
                            keep = false;
                        }
                        if ui.button(i.tr("Cancel")).clicked() {
                            keep = false;
                        }
                    });
                }
                Dialog::RenameDevice(d) => {
                    keep = !crate::device_nav::rename_ui(&mut self.state, ui, &i, d);
                }
                Dialog::ConfirmDeleteFunctions { ids } => {
                    ui.label(format!(
                        "{} {} {}",
                        i.tr("Delete"),
                        ids.len(),
                        i.tr("function(s), placed and unplaced? Their connections may change.")
                    ));
                    ui.horizontal(|ui| {
                        if ui.button(i.tr("Delete")).clicked() {
                            if let Err(e) = self.state.delete_functions(ids) {
                                self.state.status = e;
                            }
                            keep = false;
                        }
                        if ui.button(i.tr("Cancel")).clicked()
                            || ui.input(|inp| inp.key_pressed(egui::Key::Escape))
                        {
                            keep = false;
                        }
                    });
                }
                Dialog::ConfirmDeletePiping { ids } => {
                    keep = !crate::piping_ui::delete_dialog_ui(&mut self.state, ui, &i, ids);
                }
                Dialog::RegenerateConnections => {
                    keep = !crate::piping_ui::regenerate_dialog_ui(&mut self.state, ui, &i);
                }
                Dialog::ConfirmDeleteConnections { ids } => {
                    ui.label(format!(
                        "{} {} {}",
                        i.tr("Delete"),
                        ids.len(),
                        i.tr("unplaced connection(s)?")
                    ));
                    ui.horizontal(|ui| {
                        if ui.button(i.tr("Delete")).clicked() {
                            if let Err(e) = self.state.delete_connections(ids) {
                                self.state.status = e;
                            }
                            keep = false;
                        }
                        if ui.button(i.tr("Cancel")).clicked()
                            || ui.input(|inp| inp.key_pressed(egui::Key::Escape))
                        {
                            keep = false;
                        }
                    });
                }
                Dialog::NewConnection(d) => {
                    keep = !crate::connection_nav::new_dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::PlaceDevice(d) => {
                    keep = !crate::device_nav::place_device_ui(&mut self.state, ui, &i, d);
                }
                Dialog::InterruptionPoint(d) => {
                    keep = !crate::interruption_ui::dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::BundlePoint(d) => {
                    keep = !crate::bundle_ui::dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::PotentialPoint(d) => {
                    keep = !crate::potential_ui::dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::PipingPoint(d) => {
                    keep = !crate::piping_point_ui::dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::ObjectSelection(d) => {
                    keep = !crate::block_edit::object_selection_ui(&mut self.state, ui, &i, d);
                }
                Dialog::BlockEdit(d) => {
                    keep = !crate::block_edit::dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::CarryDesignation {
                    designation,
                    name,
                    ids,
                } => {
                    ui.label(format!(
                        "{} {designation} {} {} {} {name}?",
                        i.tr("Give"),
                        i.tr("to the"),
                        ids.len(),
                        i.tr("other connection(s) of")
                    ));
                    ui.horizontal(|ui| {
                        if ui.button(i.tr("Carry over")).clicked() {
                            if let Err(e) = self.state.carry_designation(ids, designation) {
                                self.state.status = e;
                            }
                            keep = false;
                        }
                        if ui.button(i.tr("Cancel")).clicked()
                            || ui.input(|inp| inp.key_pressed(egui::Key::Escape))
                        {
                            keep = false;
                        }
                    });
                }
                Dialog::ConfirmDeletePotential { ids } => {
                    ui.label(format!(
                        "{} {} {}",
                        i.tr("Delete"),
                        ids.len(),
                        i.tr("potential definition point(s) of the potential?")
                    ));
                    ui.horizontal(|ui| {
                        if ui.button(i.tr("Delete")).clicked() {
                            if let Err(e) = self.state.delete_potential_points(ids) {
                                self.state.status = e;
                            }
                            keep = false;
                        }
                        if ui.button(i.tr("Cancel")).clicked()
                            || ui.input(|inp| inp.key_pressed(egui::Key::Escape))
                        {
                            keep = false;
                        }
                    });
                }
                Dialog::SortInterruptionPoints(d) => {
                    keep = !crate::interruption_ui::sort_ui(&mut self.state, ui, &i, d);
                }
                Dialog::ConfirmDeleteInterruptionPoints { ids } => {
                    ui.label(format!(
                        "{} {} {}",
                        i.tr("Delete"),
                        ids.len(),
                        i.tr("interruption point(s) with their placements?")
                    ));
                    ui.horizontal(|ui| {
                        if ui.button(i.tr("Delete")).clicked() {
                            if let Err(e) = self.state.delete_interruption_points(ids) {
                                self.state.status = e;
                            }
                            keep = false;
                        }
                        if ui.button(i.tr("Cancel")).clicked()
                            || ui.input(|inp| inp.key_pressed(egui::Key::Escape))
                        {
                            keep = false;
                        }
                    });
                }
                Dialog::NumberPages(d) => {
                    if let Some(close) = self.number_dialog(ui, &i, d) {
                        keep = !close;
                    }
                }
                Dialog::EditElements(d) => {
                    keep = !crate::element_edit::edit_dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::Increment(d) => {
                    keep = !crate::grid::increment_ui(&mut self.state, ui, &i, d);
                }
                Dialog::Color(d) => {
                    keep = !crate::color_ui::color_dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::Text(d) => {
                    keep = !crate::text_ui::text_dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::SpecialText(d) => {
                    keep = !crate::text_ui::special_dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::Block(d) => {
                    keep = !crate::groups_ui::block_dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::CopyImage(d) => {
                    keep = !crate::image_ui::copy_image_ui(&mut self.state, ui, &i, d);
                }
                // GED-024: several clipboards, each with a description.
                Dialog::ClipDescription(d) => {
                    keep = !crate::clipboard::describe_ui(&mut self.state, ui, &i, d);
                }
                Dialog::InsertionMode {
                    copy,
                    mode,
                    number_prefix,
                    number_circuit,
                    always,
                } => {
                    use seized_core::numbering::CopyMode;
                    for (m, label) in [
                        (CopyMode::Keep, "Do not modify"),
                        (CopyMode::Number, "Number"),
                        (CopyMode::Flag, "Number with flag \"?\""),
                    ] {
                        ui.radio_value(mode, m, i.tr(label));
                    }
                    // Copies in 3D only count the number at the end up.
                    if copy.page().is_some() {
                        ui.add_enabled(
                            *mode != CopyMode::Keep,
                            egui::Checkbox::new(number_prefix, i.tr("Number prefix if existing")),
                        );
                        ui.add_enabled(
                            *mode != CopyMode::Keep,
                            egui::Checkbox::new(
                                number_circuit,
                                i.tr("Number circuit number if existing"),
                            ),
                        );
                    }
                    ui.checkbox(always, i.tr("Always use this insertion mode"));
                    match ok_cancel(ui, &i, "OK") {
                        Some(true) => {
                            let copy = copy.clone();
                            if let Err(e) =
                                self.state.choose_insertion_mode(
                                    *mode,
                                    *number_prefix,
                                    *number_circuit,
                                    *always,
                                )
                            {
                                self.state.status = e;
                            }
                            keep = false;
                            if let Err(e) = self.state.make_copy(copy) {
                                self.state.status = e;
                            }
                        }
                        Some(false) => keep = false,
                        None => {}
                    }
                }
                Dialog::ChooseClip(d) => {
                    keep = !crate::clipboard::choose_ui(&mut self.state, ui, &i, d);
                }
                Dialog::Image(d) => {
                    keep = !crate::image_ui::image_dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::Hyperlink(d) => {
                    keep = !crate::hyperlink_ui::hyperlink_dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::UpdatePaths => {
                    ui.label(i.tr(
                        "Path designations of other pages no longer follow the page order. Update them now?",
                    ));
                    match ok_cancel(ui, &i, "Update") {
                        Some(true) => {
                            if let Err(e) = self.state.update_path_designations() {
                                self.state.status = e;
                            }
                            keep = false;
                        }
                        Some(false) => keep = false,
                        None => {}
                    }
                }
                Dialog::ExportDxf(d) => {
                    keep = !crate::dxf_ui::dxf_dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::ImportDxf(d) => {
                    keep = !crate::dxf_import_ui::dxf_import_ui(&mut self.state, ui, &i, d);
                }
                Dialog::SqlServer(d) => {
                    keep = !crate::sql_server_ui::dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::ManagementDatabase(d) => {
                    keep = !crate::management_database_ui::dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::DxfMacros(d) => {
                    keep = !crate::dxf_macro_ui::dxf_macro_ui(&mut self.state, ui, &i, d);
                }
                Dialog::Print(d) => {
                    keep = !crate::print_ui::print_dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::ExportImages(d) => {
                    keep = !crate::image_export_ui::image_dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::ExportPdf(d) => {
                    keep = !crate::pdf_ui::pdf_dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::ReferencedFiles(d) => {
                    keep = !crate::referenced_ui::referenced_files_ui(&mut self.state, ui, &i, d);
                }
                Dialog::Qr(d) => {
                    keep = !crate::qr_ui::qr_dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::FunctionDefinitions(d) => {
                    keep = crate::function_definitions_ui::dialog_ui(&mut self.state, ui, &i, d)
                        == crate::function_definitions_ui::Answer::Open;
                }
                Dialog::SyncTexts(d) => {
                    keep = !crate::sync_texts_ui::dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::PropertyArrangements(d) => {
                    keep = !crate::arrangement_ui::config_ui(&mut self.state, ui, &i, d);
                }
                Dialog::Component(d) => {
                    keep = !crate::component_ui::dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::SymbolSelect(d) => {
                    keep = !crate::symbol_select_ui::dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::SymbolLibraries(d) => {
                    keep = !crate::symbol_libraries_ui::dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::UpdateSymbolLibraries(d) => {
                    keep = !crate::symbol_libraries_ui::update_ui(&mut self.state, ui, &i, d);
                }
                Dialog::LayerAssign(d) => {
                    keep = !crate::layer_ui::assign_ui(&mut self.state, ui, &i, d);
                }
                Dialog::LayerPick(d) => {
                    keep = !crate::layer_ui::pick_ui(&mut self.state, ui, &i, d);
                }
                Dialog::CoordInput(d) => {
                    keep = !crate::coord_input::coord_dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::RelativeInput(d) => {
                    keep = !crate::coord_input::relative_dialog_ui(&mut self.state, ui, &i, d);
                }
                Dialog::CopyProject(d) => {
                    ui.horizontal(|ui| {
                        ui.label(i.tr("Source project"));
                        ui.weak(d.source.display().to_string());
                    });
                    egui::Grid::new("copy_project")
                        .num_columns(2)
                        .show(ui, |ui| {
                            field(ui, i.tr("Target folder"), &mut d.target_dir);
                            ui.end_row();
                            field(ui, i.tr("Target project"), &mut d.target_name);
                            ui.end_row();
                        });
                    ui.label(RichText::new(i.tr("Copy")).strong());
                    for scope in seized_store::basic_project::CopyScope::ALL {
                        ui.radio_value(&mut d.scope, scope, i.tr(scope.label()));
                    }
                    d.stamp.ui(ui, &i);
                    show_error(ui, &d.error);
                    match ok_cancel(ui, &i, "Copy") {
                        Some(true) => {
                            let copy = d.clone();
                            match self.state.copy_project(&copy) {
                                Ok(()) => keep = false,
                                Err(e) => d.error = Some(e),
                            }
                        }
                        Some(false) => keep = false,
                        None => {}
                    }
                }
                Dialog::Backup(d) => {
                    keep = !crate::backup_ui::backup_ui(&mut self.state, ui, &i, d);
                }
                Dialog::Restore(d) => {
                    keep = !crate::backup_ui::restore_ui(&mut self.state, ui, &i, d);
                }
                Dialog::ListColumns(d) => {
                    keep = !crate::navigator::columns_dialog(&mut self.state, ui, &i, d);
                }
                Dialog::Reorganize(d) => {
                    keep = !crate::project_data_ui::reorganize_ui(&mut self.state, ui, &i, d);
                }
                Dialog::SyncProjectData(d) => {
                    keep = !crate::project_data_ui::sync_ui(&mut self.state, ui, &i, d);
                }
                Dialog::PastePages(d) => {
                    if let Some(close) = self.paste_dialog(ui, &i, d) {
                        keep = !close;
                    }
                }
                Dialog::CopyFromProject(d) => match self.copy_from_dialog(ui, &i, d) {
                    crate::page_copy_ui::CopyFromOutcome::Stay => {}
                    crate::page_copy_ui::CopyFromOutcome::Close => keep = false,
                    crate::page_copy_ui::CopyFromOutcome::Paste(p) => next = Some(p),
                },
                Dialog::PageProperties {
                    ids,
                    name,
                    page_type,
                    description,
                    plot_frame,
                    form,
                    structure,
                    error,
                } => {
                    let single = ids.len() == 1;
                    crate::multi_user_ui::fields(ui, &i, |ui| {
                    if single {
                        let syntax = self.state.page_structure.syntax.clone();
                        if let Some(block) = structure_editor(
                            ui,
                            &i,
                            structure,
                            &syntax,
                            &mut self.state.picked_identifier,
                        ) {
                            self.state.identifier_picker =
                                Some(crate::filter_ui::IdentifierPicker::new(block));
                        }
                    } else {
                        ui.label(format!(
                            "{} {}",
                            ids.len(),
                            i.tr("pages selected; empty fields stay unchanged.")
                        ));
                    }
                    egui::Grid::new("pprops").num_columns(2).show(ui, |ui| {
                        if single {
                            field(ui, i.tr("Page name"), name);
                            ui.end_row();
                        }
                        page_type_combo(ui, &i, page_type, "pp_type", false);
                        ui.end_row();
                        field(ui, i.tr("Description"), description);
                        ui.end_row();
                        let l = ui.label(i.tr("Plot frame"));
                        let unchanged = i.tr("(unchanged)");
                        let frames = self.state.plot_frame_names();
                        crate::widgets::plot_frame_combo(
                            ui,
                            &i,
                            "pp_frame",
                            &frames,
                            plot_frame,
                            (!single).then_some(unchanged),
                        )
                        .labelled_by(l.id);
                        ui.end_row();
                        field(ui, i.tr("Form"), form);
                        ui.end_row();
                    });
                    if single {
                        ui.weak(format!(
                            "{}: {}",
                            i.tr("Full page name"),
                            preview_full_name(structure, name, &self.state.page_structure)
                        ));
                    }
                    });
                    show_error(ui, error);
                    let mut answer = ok_cancel(ui, &i, "OK");
                    if self.state.syntax_ignored.is_some() {
                        answer = Some(true);
                    }
                    match answer {
                        Some(true) if !self.state.syntax_gate(structure, true) => {}
                        Some(true) => {
                            let r = self.state.apply_page_properties(
                                ids,
                                name,
                                *page_type,
                                description,
                                plot_frame,
                                form,
                                structure,
                            );
                            match r {
                                Ok(()) => keep = false,
                                Err(e) => *error = Some(e),
                            }
                        }
                        Some(false) => keep = false,
                        None => {}
                    }
                }
            });
        // UI-040: the device list's part preview goes with it.
        if !keep && matches!(dialog, Dialog::DeviceList(_)) {
            self.state.part_preview.clear();
        }
        crate::multi_user_ui::set_held_by(ctx, None);
        self.state.dialog_refresh |= crate::multi_user_ui::refresh_pressed(ctx);
        // A dialog opened from this one (or one it returns to) takes its place.
        if let Some(paste) = next {
            self.state.dialog = Some(Dialog::PastePages(*paste));
        } else if keep && self.state.dialog.is_none() {
            self.state.dialog = Some(dialog);
        }
        // CON-009: once the dialog that changed a designation has closed, the offer.
        if self.state.dialog.is_none()
            && let Some((connections, designation)) = self.state.pending_carry.take()
        {
            self.state.offer_carry_over(&connections, &designation);
        }
    }

    fn undo_history(&mut self, ctx: &egui::Context) {
        let i = self.state.i18n.clone();
        if !self.state.show_undo_list {
            return;
        }
        let mut open = true;
        let mut undo_n = None;
        let mut redo_n = None;
        egui::Window::new(i.tr("Undo history"))
            .open(&mut open)
            .default_width(280.0)
            .show(ctx, |ui| {
                let Some(sess) = self.state.undo_session() else {
                    ui.weak(i.tr("No project open"));
                    return;
                };
                ui.label(RichText::new(i.tr("Undo (most recent first)")).strong());
                // MCP-011: the checkpoints between the steps they lie between.
                let mut marks: Vec<(u64, String)> = if self.state.library_part_open() {
                    Vec::new()
                } else {
                    self.state
                        .project_checkpoints()
                        .map(|c| {
                            let name = format!("{}: {} ({})", i.tr("Checkpoint"), c.name, c.client);
                            (c.seq.unwrap_or(0), name)
                        })
                        .collect()
                };
                marks.sort_by_key(|(seq, _)| *seq);
                for (n, step) in sess.history.undo_steps().enumerate() {
                    while let Some((_, name)) = marks.pop_if(|(seq, _)| *seq >= step.seq()) {
                        ui.weak(name);
                    }
                    if ui
                        .button(&step.label)
                        .on_hover_text(i.tr("Undo up to here"))
                        .clicked()
                    {
                        undo_n = Some(n + 1);
                    }
                }
                while let Some((_, name)) = marks.pop() {
                    ui.weak(name);
                }
                ui.separator();
                ui.label(RichText::new(i.tr("Redo")).strong());
                for (n, label) in sess.history.redo_labels().enumerate() {
                    if ui
                        .button(label)
                        .on_hover_text(i.tr("Redo up to here"))
                        .clicked()
                    {
                        redo_n = Some(n + 1);
                    }
                }
            });
        self.state.show_undo_list = open;
        let step = |n: usize| ActionContext::from([("steps".to_string(), n.to_string())]);
        if let Some(n) = undo_n {
            self.run("edit.undo", &mut step(n));
        }
        if let Some(n) = redo_n {
            self.run("edit.redo", &mut step(n));
        }
    }
}

/// Structure identifier blocks with their signs; values typed or picked with the identifier
/// picker (Full page name, PAGE-013, PDAT-013). Applies a value the picker returned and
/// returns the block whose picker was asked for.
pub(crate) fn structure_editor(
    ui: &mut egui::Ui,
    i: &I18n,
    structure: &mut [(Block, String)],
    syntax: &Syntax,
    picked: &mut Option<(Block, String)>,
) -> Option<Block> {
    if let Some((block, value)) = picked.take()
        && let Some((_, v)) = structure.iter_mut().find(|(b, _)| *b == block)
    {
        *v = value;
    }
    ui.label(RichText::new(i.tr("Full page name")).strong());
    structure_grid(ui, i, structure, syntax)
}

/// The rows of [`structure_editor`]; returns the block whose picker was asked for.
pub(crate) fn structure_grid(
    ui: &mut egui::Ui,
    i: &I18n,
    structure: &mut [(Block, String)],
    syntax: &Syntax,
) -> Option<Block> {
    let mut pick = None;
    egui::Grid::new("structure").num_columns(3).show(ui, |ui| {
        for (block, value) in structure.iter_mut() {
            let sign = syntax.sign(*block);
            let l = ui.label(format!("{} ({sign})", i.tr(block.label())));
            ui.add(egui::TextEdit::singleline(value).min_size(egui::vec2(200.0, 0.0)))
                .labelled_by(l.id);
            if ui
                .small_button("…")
                .on_hover_text(i.tr("Select an identifier of this project"))
                .clicked()
            {
                pick = Some(*block);
            }
            ui.end_row();
        }
    });
    pick
}

/// Full page name preview from structure values and a page name.
fn preview_full_name(structure: &[(Block, String)], name: &str, st: &PageStructure) -> String {
    let prefix = st.syntax.format_blocks(
        st.identifying
            .iter()
            .filter_map(|b| structure.iter().find(|(s, _)| s == b))
            .map(|(b, v)| (*b, v.trim())),
    );
    format!("{prefix}/{}", name.trim())
}

/// Page type choice: the interactive types, and with `external` the external document type
/// (a new page can be one; an existing page cannot become one, PAGE-011).
fn page_type_combo(
    ui: &mut egui::Ui,
    i: &I18n,
    page_type: &mut PageType,
    id: &str,
    external: bool,
) {
    let combo_label = ui.label(i.tr("Page type"));
    egui::ComboBox::from_id_salt(id)
        .selected_text(i.tr(page_type.label()))
        .show_ui(ui, |ui| {
            let offered =
                |t: &PageType| t.is_interactive() || (external && *t == PageType::External);
            for t in PageType::ALL.into_iter().filter(offered) {
                ui.selectable_value(page_type, t, i.tr(t.label()));
            }
        })
        .response
        .labelled_by(combo_label.id);
}

/// Environment-check results (SYS-004) and the settings-migration question (UI-003).
fn startup_windows(state: &mut AppState, ctx: &egui::Context) {
    let i = state.i18n.clone();
    if !state.startup_checks.is_empty() {
        let fatal = state.startup_checks.iter().any(|c| c.fatal);
        let mut dismiss = false;
        egui::Window::new(i.tr("Environment check"))
            .collapsible(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                for c in &state.startup_checks {
                    let tag = if c.fatal {
                        i.tr("Problem")
                    } else {
                        i.tr("Warning")
                    };
                    ui.label(RichText::new(format!("{tag}: {}", i.tr(&c.title))).strong());
                    ui.label(format!("{}: {}", i.tr("Found"), c.found));
                    ui.label(format!("{}: {}", i.tr("Required"), c.required));
                    ui.label(format!("{}: {}", i.tr("Fix"), c.remedy));
                    ui.separator();
                }
                ui.horizontal(|ui| {
                    if fatal {
                        if ui.button(i.tr("Exit")).clicked() {
                            // Nothing to confirm: the program cannot run here.
                            state.exit_confirmed = true;
                            state.exit_requested = true;
                        }
                    } else if ui.button(i.tr("Continue")).clicked() {
                        dismiss = true;
                    }
                });
            });
        if dismiss {
            state.startup_checks.clear();
        }
        return;
    }
    crate::support_ui::crash_window(state, ctx);
    let Some(mut m) = state.migration.clone() else {
        return;
    };
    let mut done = false;
    egui::Window::new(i.tr("Settings from an earlier version"))
        .collapsible(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label(format!(
                "{} {}. {}",
                i.tr("These settings were last used by version"),
                m.from,
                i.tr("Which should be kept? The others are reset to defaults.")
            ));
            ui.checkbox(&mut m.keep_user, i.tr("User"));
            ui.checkbox(&mut m.keep_station, i.tr("Workstation"));
            ui.checkbox(&mut m.keep_company, i.tr("Company"));
            if ui.button(i.tr("OK")).clicked() {
                done = true;
            }
        });
    if done {
        crate::session::apply_migration(state, &m);
        state.migration = None;
    } else {
        state.migration = Some(m);
    }
}

/// Applies the "Design" setting (UI-048) when it differs from the current preference.
pub(crate) fn apply_theme(ctx: &egui::Context, theme: &str) {
    let pref = match theme {
        "light" => egui::ThemePreference::Light,
        "dark" => egui::ThemePreference::Dark,
        _ => egui::ThemePreference::System,
    };
    if ctx.options(|o| o.theme_preference) != pref {
        ctx.set_theme(pref);
    }
}

/// OK/Cancel row. `Some(true)` = confirmed, `Some(false)` = cancelled.
pub(crate) fn ok_cancel(ui: &mut egui::Ui, i: &I18n, ok: &str) -> Option<bool> {
    let mut r = None;
    ui.separator();
    ui.horizontal(|ui| {
        // Enter alone: with a modifier it is something else, such as a line break in a
        // text (Ctrl+Enter, GED-041). The modifiers are the key event's own: Ctrl may be
        // released in the same frame, so the frame's modifier state can miss it.
        let enter = ui.input(|i| {
            i.events.iter().any(|e| {
                matches!(
                    e,
                    egui::Event::Key {
                        key: egui::Key::Enter,
                        pressed: true,
                        modifiers,
                        ..
                    } if modifiers.is_none()
                )
            })
        });
        // PRJ-054: nothing to confirm in a dialog on data another user holds.
        let may = !crate::multi_user_ui::view_only(ui.ctx());
        if ui.add_enabled(may, egui::Button::new(i.tr(ok))).clicked() || (enter && may) {
            r = Some(true);
        }
        if ui.button(i.tr("Cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            r = Some(false);
        }
    });
    r
}

/// Renders dock tabs from the application state.
struct DockViewer<'a> {
    state: &'a mut AppState,
}

impl egui_stack::TabViewer for DockViewer<'_> {
    type Tab = Tab;

    fn id(&mut self, tab: &mut Tab) -> egui::Id {
        egui::Id::unique(("dock_tab", *tab))
    }

    fn title(&mut self, tab: &mut Tab) -> egui::WidgetText {
        if let Tab::Page(id) = tab
            && let Some(title) = self.state.page_title(*id)
        {
            return title.into();
        }
        if let Tab::ConfigEditor(id) = tab
            && let Some(title) = crate::config_workbench_ui::editor_title(self.state, *id)
        {
            return title.into();
        }
        if let Tab::ConfigForm(id, page) = tab
            && let Some(title) = crate::config_form_ui::title(self.state, *id, *page)
        {
            return title.into();
        }
        if let Tab::ConfigFormSource(id) = tab
            && let Some(title) = crate::config_form_source_ui::title(self.state, *id)
        {
            return title.into();
        }
        if let Tab::LayoutSpace(id) = tab
            && let Some(o) = self.state.session().and_then(|s| s.doc.get(*id))
        {
            let name = seized_core::layout_space::label(o);
            return format!("{} – {name}", self.state.i18n.tr(tab.title())).into();
        }
        // UI-046: an additional navigator names its project group.
        if let Tab::Navigator(n) = tab
            && let Some(nav) = self.state.project_groups().navigators.get(usize::from(*n))
        {
            let g = self.state.project_groups();
            return format!(
                "{} – {}",
                self.state.i18n.tr("Pages"),
                crate::project_groups_ui::label(&self.state.i18n, &g, i64::from(nav.group))
            )
            .into();
        }
        let title = self.state.i18n.tr(tab.title());
        // HDOC-061: names, icons or both.
        let look = self
            .state
            .settings
            .text(seized_core::harness_prefs::TABS_SETTING);
        let title = match (look.as_str(), tab.glyph()) {
            ("icons", Some(g)) => g.to_string(),
            ("names and icons", Some(g)) => format!("{g} {title}"),
            _ => title.to_string(),
        };
        if tab.is_navigator() {
            self.state.section_title(title).into()
        } else {
            title.into()
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, tab: &mut Tab) {
        let window = match tab {
            Tab::Page(id) => self
                .state
                .undocked
                .iter()
                .find(|(p, _)| p == id)
                .map(|(_, s)| *s),
            _ => None,
        };
        let area = ui.max_rect();
        // UI-008: an undocked editor has its own ribbon of the editor's commands, drawn
        // into this room once the dock is drawn.
        if window.is_some() {
            let height = self.state.ribbon.undocked_height;
            let (rect, _) = ui.allocate_exact_size(
                egui::vec2(ui.available_width(), height),
                egui::Sense::hover(),
            );
            self.state.ribbon_slots.push((ui.layer_id(), rect));
            ui.separator();
        }
        crate::panels::show(self.state, ui, *tab);
        // UI-016: the main working window has a blue frame.
        if window.is_some() && window == self.state.main_window {
            ui.painter().rect_stroke(
                area,
                0.0,
                egui::Stroke::new(2.0, egui::Color32::from_rgb(40, 110, 230)),
                egui::StrokeKind::Inside,
            );
        }
    }

    fn is_closeable(&self, tab: &Tab) -> bool {
        !matches!(tab, Tab::Editor)
    }

    /// UI-017: a window's tab docks back; UI-016: an undocked editor becomes the main
    /// working window (the built-in items undock and close).
    fn context_menu(&mut self, ui: &mut egui::Ui, tab: &mut Tab, path: egui_stack::TabPath) {
        let i = self.state.i18n.clone();
        // UI-017: a panel pinned to a margin as a flyout.
        if tab.can_fly_out() {
            ui.menu_button(i.tr("Flyout"), |ui| {
                for side in crate::dock::Side::ALL {
                    if ui.button(i.tr(side.label())).clicked() {
                        self.state.flyout_request = Some((*tab, side));
                        ui.close();
                    }
                }
            });
        }
        if path.surface.is_main() {
            return;
        }
        if ui.button(i.tr("Dock")).clicked() {
            self.state.dock_request = Some(*tab);
            ui.close();
        }
        if matches!(tab, Tab::Page(_)) {
            let on = self.state.main_window == Some(path.surface);
            if ui
                .selectable_label(on, i.tr("Main working window"))
                .clicked()
            {
                self.state.main_window = (!on).then_some(path.surface);
                ui.close();
            }
        }
    }
}

impl eframe::App for SeizedSchematicApp {
    fn on_exit(&mut self) {
        self.state.fire_event(crate::scripting::SHUTDOWN);
        self.state.exit_plugins();
        // Session writes are throttled; keep the last page change.
        crate::session::flush(&mut self.state);
        self.state.keep_config_log();
        self.state.send_usage();
    }

    /// What goes on between frames, and also while the window is minimized, hidden or covered,
    /// when `ui` is not called: other programs must not hang because the user looks at
    /// something else.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.state.wake.set(ctx);
        self.state.mouse3d.poll(ctx);
        seized_core::harness_prefs::use_naming(&self.state.settings);
        // ECU-002: the browser renderer's requests, answered against the open model; MCP-001,
        // API-017: agents' and other programs' requests, never inside a user's edit.
        self.state.poll_local_web();
        self.state.poll_mcp();
        self.state.poll_remote();
        self.state.log_profile();
        if self.state.mcp_running.is_some() {
            ctx.request_repaint();
        } else if self.state.local_web.is_some()
            || self.state.mcp.is_some()
            || self.state.remote.is_some()
        {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
        if self.state.poll_resource_edits() {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
        if self.state.close_now() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.draw(ui);
        // After every way a frame ends, so that no page stays on a screen without it.
        let store = || self.state.config.root.join("station").join("web_pages");
        for url in self.web_pages.follow(ui.ctx(), frame, store) {
            ui.ctx().open_url(egui::OpenUrl::new_tab(url));
        }
    }
}

impl SeizedSchematicApp {
    /// The whole window.
    fn draw(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.state.prop_ui.editing.start_frame();
        // Before every screen: some of them end the frame here.
        crate::prod_client_ui::apply_look(
            &self.state,
            &ctx,
            &self.state.settings.text("user.gui.theme"),
        );
        if std::mem::take(&mut self.start_minimized) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
        // eframe shows every window once its first frame is drawn, also one built hidden.
        if std::mem::take(&mut self.start_hidden) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        self.state.poll_delivered_content();
        if self.state.delivered_content.is_some() {
            // Taken over when done, also with nobody at the mouse.
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
        // MCP-010: a held agent call asks the user.
        if self.state.dialog.is_none()
            && self
                .state
                .mcp
                .as_ref()
                .is_some_and(|m| !m.pending.is_empty())
        {
            self.state.dialog = Some(Dialog::McpConfirm);
        }
        // ADR-0196: a running batch holds the input behind a modal that can cancel it.
        if let Some(r) = &self.state.mcp_running {
            let i = self.state.i18n.clone();
            let (done, all) = r.progress();
            let who = r.caller.client.clone();
            let mut cancel = false;
            egui::Modal::new(egui::Id::unique("agent_batch")).show(&ctx, |ui| {
                ui.label(format!("{} {who}: {done} / {all}", i.tr("Agent working")));
                ui.add(egui::ProgressBar::new(done as f32 / all.max(1) as f32));
                cancel = ui.button(i.tr("Cancel")).clicked();
            });
            if cancel {
                self.state.end_batch(Err("cancelled by the user".into()));
            }
            ctx.request_repaint();
        }
        // MCP-011: the user's review of the agents' steps since a checkpoint.
        crate::mcp_review::review_window(&mut self.state, &ctx);
        crate::mcp_sessions::sessions_window(&mut self.state, &ctx);
        // Before the screens: without a seat it stands in front of each of them.
        crate::seats_ui::window(&mut self.state, &ctx);
        // ECA-020: the window's close button asks first, as Exit does.
        if ctx.input(|inp| inp.viewport().close_requested()) && !self.state.exit_confirmed {
            self.state.exit_requested = true;
            if !self.state.close_now() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
        }
        let i = self.state.i18n.clone();
        self.state.drag_hint = None;
        // HPRJ-074: Alt held overrides the fixed length block on control point moves.
        self.state.alt_held = ctx.input(|inp| inp.modifiers.alt);
        // GED-049: smooth lines, or sharper ones without anti-aliasing.
        let smooth = self.state.settings.bool("user.graphics.antialias");
        ctx.tessellation_options_mut(|o| o.feathering = smooth);
        // While the graphical editor has the keys, Tab belongs to it (stepping through
        // element points, switching area corners; GED-005, GED-023). egui picks a focus
        // direction from Tab when the pass begins and hands focus to the next widget as
        // widgets are laid out, so the direction is withdrawn before any widget is.
        // In the 3D view it goes through the mounting surfaces to exchange (P3D-042).
        let held = ctx.input(|i| i.modifiers);
        let tab_taken = self.state.canvas.has_keys && !held.any()
            || self.state.exchanges_surfaces() && !held.command && !held.alt;
        if tab_taken
            && self.state.dialog.is_none()
            && ctx.memory(|m| m.focused().is_none())
            && ctx.input(|i| i.key_pressed(egui::Key::Tab))
        {
            ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
        }
        // CON-036: Shift turns an update of connections into a full regeneration.
        self.state.shift_held = ctx.input(|i| i.modifiers.shift);
        crate::help::show(&mut self.state, &ctx);
        self.handle_device_buttons();
        self.handle_shortcuts(&ctx);
        self.handle_dropped_files(&ctx);
        self.state.update_on_page_switch();
        if let Some(url) = self.state.launch.take() {
            ctx.open_url(egui::OpenUrl::new_tab(url));
        }
        self.update_window_title(&ctx);

        // ECU-003: the form UI perspective shows only its page; F11 switches to the normal
        // view and back.
        if let Some(k) = self.state.form_kiosk.as_mut() {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F11)) {
                k.shown = !k.shown;
            }
            if k.fullscreen != k.shown {
                k.fullscreen = k.shown;
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(k.shown));
            }
        }
        if let Some(k) = self.state.form_kiosk.clone().filter(|k| k.shown) {
            egui::CentralPanel::default().show(ui, |ui| {
                crate::config_form_ui::show(&mut self.state, ui, k.instance, k.key);
            });
            self.dialogs(&ctx);
            if self.state.close_now() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            return;
        }
        if self.state.production_client.is_some() {
            // The production client covers the whole window (BLD-051).
            crate::prod_client_ui::show(&mut self.state, ui);
            self.dialogs(&ctx);
            if self.state.close_now() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            return;
        }
        if self.state.backstage.is_some() {
            // The backstage view covers the whole window (UI-014); dialogs it opens still show.
            self.backstage(ui);
            self.dialogs(&ctx);
            crate::syntax_check_ui::show(&mut self.state, &ctx);
            crate::settings_ui::show(&mut self.state, &ctx);
            crate::keys_ui::show(&mut self.state, &ctx);
            if self.state.close_now() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            return;
        }
        egui::Panel::top("command_bar").show(ui, |ui| self.command_bar(ui));
        egui::Panel::bottom("status_bar").show(ui, |ui| self.status_bar(ui));
        // UI-017: the margins with flyouts, before the work area makes room for them.
        let strips = crate::flyout_ui::strips(&mut self.state, ui);

        egui::CentralPanel::no_frame().show(ui, |ui| {
            // HLIB-040, HLIB-057: a library part's 3D window or its 2D windows take the whole
            // work area. The library is of no project, and beside the project's panels its view would be a narrow strip.
            if self.state.open_window3d_part().is_some() {
                crate::harness_window3d_ui::show(&mut self.state, ui);
                return;
            }
            if self.state.harness_w2d.is_some() {
                crate::harness_window2d_ui::show(&mut self.state, ui);
                return;
            }
            // The configurator works on its model, with or without a project.
            let configures = self.state.config_workbench.is_some()
                && crate::dock::has_config_tab(&self.state.dock);
            if !self.state.has_project() && !configures {
                self.start_screen(ui);
                return;
            }
            let s = &mut self.state;
            // Tabs of pages no open project has any more (deleted, or their project closed).
            let gone: Vec<_> = crate::dock::page_tabs(&s.dock)
                .into_iter()
                .filter(|id| s.project_of(*id).is_none())
                .collect();
            if !gone.is_empty() {
                crate::dock::prune_pages(&mut s.dock, |id| !gone.contains(&id));
            }
            s.settle_views3d();
            s.refresh_edited_report();
            s.ask_unexplained();
            s.prune_element_selection();
            if s.selected_page
                .is_some_and(|id| s.session().and_then(|x| x.doc.get(id)).is_none())
            {
                s.selected_page = crate::dock::page_tabs(&s.dock).first().copied();
            }
            crate::panels::sync_canvas(s);
            // The page list says again this frame whether its table has the keyboard.
            s.list_has_keys = false;
            // The dock is drawn from a copy, because its viewer borrows the whole state. The
            // state keeps the arrangement meanwhile: panels drawn inside the dock ask which
            // pages are open (the insert center, the navigators) and open or close tabs
            // themselves (Enter or a double-click in the page navigator). With an empty
            // placeholder here, those panels saw no open page and their changes were
            // overwritten when the drawn layout was stored back.
            let before = crate::dock::fingerprint(&s.dock);
            let mut layout = s.dock.clone();
            // UI-016: undocked editors and the main working window, while it exists.
            s.undocked = crate::dock::undocked_pages(&layout);
            if s.main_window
                .is_some_and(|w| !crate::dock::is_window(&layout, w))
            {
                s.main_window = None;
            }
            s.ribbon_slots.clear();
            let menu = &mut layout.translations.tab_context_menu;
            menu.eject_button = s.i18n.tr("Undock").to_string();
            menu.close_button = s.i18n.tr("Close").to_string();
            egui_stack::DockArea::new(&mut layout)
                .style(egui_stack::Style::from_egui(ui.style().as_ref()))
                .show_leaf_close_all_buttons(false)
                .show_inside(ui, &mut DockViewer { state: s });
            // A panel changed the arrangement while it was drawn: its change wins over what
            // the dock itself did this frame (a tab drag continues next frame).
            if crate::dock::fingerprint(&s.dock) != before {
                layout = s.dock.clone();
                ui.ctx().request_repaint();
            }
            // The arrangement changes after the dock was drawn: draw it again at once.
            if let Some(tab) = s.dock_request.take() {
                crate::dock::dock(&mut layout, tab);
                ui.ctx().request_repaint();
            }
            if let Some((tab, side)) = s.flyout_request.take() {
                crate::dock::pin(&mut layout, &mut s.flyouts, tab, side);
                ui.ctx().request_repaint();
            }
            // Follow focus changes between page tabs (not every frame, so a navigator click
            // that selects another page is kept).
            // The focused panel decides what the selection set holds (API-023).
            s.focused_tab = layout.find_active_focused().map(|(_, t)| *t);
            let focused = match s.focused_tab {
                Some(Tab::Page(id)) => Some(id),
                _ => None,
            };
            if let Some(id) = focused
                && s.last_focused_tab != Some(id)
            {
                s.focus_page(id);
            }
            s.follow_focused_view3d();
            s.dock = layout;
            s.remember_layout(ui.ctx());
        });

        crate::flyout_ui::show(&mut self.state, &ctx, &strips);
        // UI-008: undocked editors' ribbons, in the room their tabs kept, on their layer.
        for (n, (layer, rect)) in std::mem::take(&mut self.state.ribbon_slots)
            .into_iter()
            .enumerate()
        {
            let mut ui = egui::Ui::new(
                ctx.clone(),
                egui::Id::unique(("undocked_ribbon", n)),
                egui::UiBuilder::new().layer_id(layer).max_rect(rect),
            );
            self.context_ribbon(&mut ui);
        }
        if let Some(c) = self.pending_command.take() {
            self.run_command(&c);
        }
        self.dialogs(&ctx);
        crate::syntax_check_ui::show(&mut self.state, &ctx);
        crate::bld_area_ui::show(&mut self.state, &ctx);
        self.undo_history(&ctx);
        crate::settings_ui::show(&mut self.state, &ctx);
        crate::keys_ui::show(&mut self.state, &ctx);
        self.customize_window(&ctx);
        self.system_messages(&ctx);
        crate::routing3d_ui::report_window(&mut self.state, &ctx);
        crate::routing_aids_ui::properties_window(&mut self.state, &ctx);
        crate::workspace_ui::show(&mut self.state, &ctx, &mut self.workspace_name);
        crate::identifier_ui::show(&mut self.state, &ctx);
        // ADR-0095: other users' changes taken over every few seconds, and a conflict an
        // edit ran into shown.
        let now = ctx.input(|i| i.time);
        let refresh = now - self.last_refresh >= crate::multi_user_ui::REFRESH_SECONDS;
        if refresh {
            self.last_refresh = now;
            // HLIB-008: the harness library is shared too, or waited for.
            self.state.refresh_harness_library();
        }
        self.state.poll_library_sync(&ctx);
        self.state.poll_cloud_transfer();
        if self.state.project.is_some() {
            if refresh {
                self.state.refresh_shared();
                // ADR-0098: new and renamed pages join or leave the working section.
                self.state.update_section_scope();
            }
            // HDOC-063: the auto backup's restore points.
            if let Some(Err(e)) = self
                .state
                .harness_auto_backup_tick(crate::harness_project_ui::now())
            {
                self.state.report_error(e);
            }
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(
                crate::multi_user_ui::REFRESH_SECONDS,
            ));
        }
        self.state.take_conflict();
        crate::multi_user_ui::window(&mut self.state, &ctx);
        crate::filter_ui::dialog(&mut self.state, &ctx);
        crate::connection_numbering_ui::settings_window(&mut self.state, &ctx);
        crate::panel_layout_nav::windows(&mut self.state, &ctx);
        crate::collision3d_ui::window(&mut self.state, &ctx);
        crate::devices3d_ui::window(&mut self.state, &ctx);
        crate::layout_copy_ui::window(&mut self.state, &ctx);
        crate::exchange3d_ui::window(&mut self.state, &ctx);
        crate::legend_ui::window(&mut self.state, &ctx);
        crate::interconnect_ui::window(&mut self.state, &ctx);
        crate::trade_ui::window(&mut self.state, &ctx);
        crate::hose_ui::window(&mut self.state, &ctx);
        crate::hose_settings_ui::window(&mut self.state, &ctx);
        crate::wirefab_ui::windows(&mut self.state, &ctx);
        crate::topology_nav::contents_window(&mut self.state, &ctx);
        crate::topology_nav::extra_windows(&mut self.state, &ctx);
        crate::topology_tabs::filter_window(&mut self.state, &ctx);
        self.state.follow_frame(&ctx);
        crate::busbar3d_ui::windows(&mut self.state, &ctx);
        crate::net3d_ui::windows(&mut self.state, &ctx);
        crate::bundling3d_ui::windows(&mut self.state, &ctx);
        crate::harness_nav::windows(&mut self.state, &ctx);
        crate::harness_sync_ui::windows(&mut self.state, &ctx);
        crate::nav_commands::marker_window(&mut self.state, &ctx);
        crate::segment_template_ui::window(&mut self.state, &ctx);
        crate::segment_nav_ui::windows(&mut self.state, &ctx);
        crate::preplanning_ui::planning_deletion_window(&mut self.state, &ctx);
        crate::preplanning_ui::drawn_segment_window(&mut self.state, &ctx);
        crate::preplanning_ui::unplaced_window(&mut self.state, &ctx);
        crate::structure_sort_ui::window(&mut self.state, &ctx);
        crate::standard_change_ui::window(&mut self.state, &ctx);
        crate::rights_ui::window(&mut self.state, &ctx);
        crate::parts_ui::upgrade_prompt(&mut self.state, &ctx);
        crate::parts_ui::check_window(&mut self.state, &ctx);
        crate::net_ui::window(&mut self.state, &ctx);
        crate::preplanning_import_ui::windows(&mut self.state, &ctx);
        crate::list_import_ui::windows(&mut self.state, &ctx);
        crate::model_view_ui::windows(&mut self.state, &ctx);
        crate::drilling_frame_ui::window(&mut self.state, &ctx);
        crate::machining_ui::window(&mut self.state, &ctx);
        crate::copper_ui::place_window(&mut self.state, &ctx);
        crate::copper_ui::edit_window(&mut self.state, &ctx);
        crate::copper_ui::tables_window(&mut self.state, &ctx);
        crate::thermal_ui::window(&mut self.state, &ctx);
        crate::thermal_ui::power_window(&mut self.state, &ctx);
        crate::thermal_ui::production_window(&mut self.state, &ctx);
        crate::production_package_ui::window(&mut self.state, &ctx);
        crate::plc_exchange_ui::window(&mut self.state, &ctx);
        crate::plc_exchange_ui::import_window(&mut self.state, &ctx);
        crate::cloud_ui::window(&mut self.state, &ctx);
        self.dashboard(&ctx);
        crate::assistant_ui::window(&mut self.state, &ctx);
        crate::improvement::question(&mut self.state, &ctx);
        crate::network_ui::window(&mut self.state, &ctx);
        crate::seat_admin_ui::window(&mut self.state, &ctx);
        crate::cloud_parts::prompt(&mut self.state, &ctx);
        crate::cloud_parts_upload::window(&mut self.state, &ctx);
        crate::cloud_parts_upload::delete_question(&mut self.state, &ctx);
        crate::cloud_master_data::window(&mut self.state, &ctx);
        crate::library_migration::window(&mut self.state, &ctx);
        // PART-003: what the portal imports goes where it was opened from.
        if self.state.parts_editor.is_some() {
            self.state
                .in_parts_management(|s| crate::catalog_ui::window(s, &ctx));
        } else {
            crate::catalog_ui::window(&mut self.state, &ctx);
        }
        crate::viewer_window::window(&mut self.state, &ctx);
        crate::harness_library_window_ui::window(&mut self.state, &ctx);
        crate::library_sync_ui::controller(&mut self.state, &ctx);
        crate::harness_project_ui::window(&mut self.state, &ctx);
        crate::harness_html_ui::window(&mut self.state, &ctx);
        crate::harness_instructions_ui::window(&mut self.state, &ctx);
        crate::harness_files_ui::restore_window(&mut self.state, &ctx);
        crate::harness_doc_import_ui::window(&mut self.state, &ctx);
        crate::harness_workspace_ui::window(&mut self.state, &ctx);
        crate::harness_navigator_ui::window(&mut self.state, &ctx);
        crate::harness_draw_ui::window(&mut self.state, &ctx);
        crate::harness_route_ui::window(&mut self.state, &ctx);
        crate::harness_connections_ui::window(&mut self.state, &ctx);
        crate::harness_accessories_ui::window(&mut self.state, &ctx);
        crate::harness_attached_ui::window(&mut self.state, &ctx);
        crate::harness_add_to_ui::window(&mut self.state, &ctx);
        crate::harness_attach_ui::window(&mut self.state, &ctx);
        crate::harness_points_ui::window(&mut self.state, &ctx);
        crate::harness_replace_ui::mismatch_window(&mut self.state, &ctx);
        crate::harness_replace_ui::update_window(&mut self.state, &ctx);
        crate::harness_cable_units_ui::window(&mut self.state, &ctx);
        crate::harness_prototypes_ui::window(&mut self.state, &ctx);
        crate::harness_background_ui::window(&mut self.state, &ctx);
        crate::harness_bend_ui::window(&mut self.state, &ctx);
        crate::harness_align_ui::window(&mut self.state, &ctx);
        crate::harness_measure_ui::window(&mut self.state, &ctx);
        crate::harness_auxiliary_ui::window(&mut self.state, &ctx);
        crate::harness_dimension_ui::window(&mut self.state, &ctx);
        crate::harness_reconnect_ui::window(&mut self.state, &ctx);
        crate::harness_hub_ui::window(&mut self.state, &ctx);
        crate::harness_group_ui::keys(&mut self.state, &ctx);
        crate::harness_nailboard_ui::wizard(&mut self.state, &ctx);
        crate::harness_board_ui::windows(&mut self.state, &ctx);
        crate::harness_display_ui::window(&mut self.state, &ctx);
        crate::harness_chooser_ui::project_window(&mut self.state, &ctx);
        crate::harness_table_ui::window(&mut self.state, &ctx);
        crate::harness_report_ui::wizard(&mut self.state, &ctx);
        crate::harness_report_ui::window(&mut self.state, &ctx);
        crate::harness_translation_ui::window(&mut self.state, &ctx);
        crate::config_workbench_ui::prune_editors(&mut self.state);
        crate::export3d_ui::window(&mut self.state, &ctx);
        crate::import3d_ui::window(&mut self.state, &ctx);
        crate::step_macro_ui::window(&mut self.state, &ctx);
        crate::interpret3d_ui::window(&mut self.state, &ctx);
        crate::filter_ui::picker(&mut self.state, &ctx);
        crate::find_ui::results_window(&mut self.state, &ctx);
        crate::table_edit_ui::window(&mut self.state, &ctx);
        crate::format_editor::window(&mut self.state, &ctx);
        crate::format_editor::table_window(&mut self.state, &ctx);
        let state = &mut self.state;
        if state
            .user_props
            .as_ref()
            .is_some_and(|d| d.target == crate::property_panel::GridDoc::Parts)
        {
            state.in_parts_management(|s| crate::user_props_ui::window(s, &ctx));
        } else {
            crate::user_props_ui::window(state, &ctx);
        }
        crate::protection_ui::window(&mut self.state, &ctx);
        crate::nav_list::window(&mut self.state, &ctx);
        crate::management_ui::show(&mut self.state, &ctx);
        let state = &mut self.state;
        if state.in_parts_management(|s| crate::parts_editor::show(s, &ctx)) {
            crate::parts_editor::offer_sync(state);
        }
        crate::property_panel::config_window(&mut self.state, &ctx, &mut self.prop_cfg_name);
        startup_windows(&mut self.state, &ctx);
        if let Some((id, args)) = self.state.pending_action.take() {
            let mut args = args;
            self.run(&id, &mut args);
        }
        if let Some(wait) = crate::session::remember(&mut self.state, ctx.input(|i| i.time)) {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
        }

        egui::Window::new(format!("About {APP_NAME}"))
            .id(egui::Id::unique("about"))
            .open(&mut self.state.show_about)
            .collapsible(false)
            .resizable(false)
            .show(&ctx, |ui| {
                ui.heading(APP_NAME);
                ui.label(format!("{} {APP_VERSION}", i.tr("Version")));
                ui.label(i.tr("Open-source electrical and automation CAD, written in Rust."));
                ui.separator();
                // ADR-0041: the icon set's licence asks for its notice with the program.
                ui.label(
                    i.tr("Icons: Tabler Icons (MIT licence) and own drawings in their style."),
                );
                ui.collapsing(i.tr("Tabler Icons licence"), |ui| {
                    ui.label(egui::RichText::new(crate::icons::TABLER_LICENSE).small());
                });
            });

        if self.state.close_now() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

#[cfg(test)]
mod ui_tests {
    use super::*;
    use crate::state::AppState;
    use eframe::egui::accesskit::Role;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use seized_core::page::{self, PageRef};
    use seized_core::ribbon::Command;
    use seized_store::project_file::FixedEnv;

    /// A kittest harness that fails the test if any internal error was reported.
    struct Checked(Harness<'static, SeizedSchematicApp>);

    impl std::ops::Deref for Checked {
        type Target = Harness<'static, SeizedSchematicApp>;
        fn deref(&self) -> &Self::Target {
            &self.0
        }
    }

    impl std::ops::DerefMut for Checked {
        fn deref_mut(&mut self) -> &mut Self::Target {
            &mut self.0
        }
    }

    impl Drop for Checked {
        fn drop(&mut self) {
            if !std::thread::panicking() {
                let errors = &self.0.state().state.errors;
                assert!(errors.is_empty(), "internal errors reported: {errors:?}");
            }
        }
    }

    mod agents;
    mod assistant;
    mod cloud_services;
    mod configurator;
    mod exchange_files;
    mod export3d;
    mod generator;
    mod harness_align;
    mod harness_attach;
    mod harness_build;
    mod harness_connector;
    mod harness_drawing_style;
    mod harness_html;
    mod harness_instructions;
    mod harness_keys;
    mod harness_library;
    mod harness_measure;
    mod harness_mouse;
    mod harness_projects;
    mod harness_tree;
    mod harness_window2d;
    mod harness_window3d;
    mod import3d;
    mod large_project;
    mod list_import;
    mod macros3d;
    mod manual;
    mod manufacturing;
    mod model_views;
    mod mouse3d;
    mod networks;
    mod panel_layout;
    mod pilot_cabinet;
    mod pipings;
    mod placement_properties;
    mod plc;
    mod preplanning;
    mod preplanning_graphics;
    mod preplanning_import;
    mod preplanning_placing;
    mod preplanning_settings;
    mod preplanning_templates;
    mod production;
    mod projects;
    mod property_model;
    mod routing3d;
    mod routing_mouse;
    mod seats;
    mod sequence;
    mod standard_change;
    mod translation;
    mod view3d_mouse;
    mod wire_nets;
    mod wiring_tools;

    /// Double-clicks `text`, apart from the clicks before: a third at once would make a
    /// triple-click.
    fn double_click(h: &mut Checked, text: &str) {
        let t = h.ctx.input(|i| i.time) + 1.0;
        h.input_mut().time = Some(t);
        h.step();
        for _ in 0..2 {
            h.get_by_label(text).click();
            h.step();
        }
        h.run_steps(3);
    }

    #[test]
    fn the_production_client_covers_the_window_and_leaves() {
        // BLD-051: the application mode from the Tools tab's action, back to the editor.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        h.state_mut()
            .run("tools.production_client", &mut ActionContext::new());
        h.run();
        assert!(h.state().state.production_client.is_some());
        h.get_by_label("Leave production").click();
        h.run();
        assert!(h.state().state.production_client.is_none());
    }

    #[test]
    fn the_project_generator_opens_and_steps_through_its_areas() {
        // BLD-001: the window from the Tools tab's action, the tour, both areas drawn.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        h.state_mut().run(
            "tools.project_generator",
            &mut ActionContext::from([("Area", "authoring")]),
        );
        h.run();
        assert!(h.state().state.generator.is_some());
        h.get_by_label("Tour").click();
        h.run();
        h.get_by_label("Next tip").click();
        h.run();
        assert_eq!(h.state().state.generator.as_ref().unwrap().tour, Some(1));
        h.get_by_label("Typical Groups").click();
        h.run();
        h.get_by_label("Generation").click();
        h.run();
        assert_eq!(
            h.state().state.generator.as_ref().unwrap().area,
            crate::bld_area_ui::Area::Generation
        );
    }

    #[test]
    fn the_last_action_is_kept_and_failures_reach_the_system_messages() {
        // API-006: the action a button ran is kept for the diagnostics (not the diagnostics'
        // own); API-059: a failing action writes a system message.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let app = h.state_mut();
        app.run("view.preview", &mut ActionContext::new());
        app.run(crate::actions::LAST_ACTION, &mut ActionContext::new());
        assert_eq!(
            app.state.last_action.as_ref().map(|(id, _)| id.as_str()),
            Some("view.preview")
        );
        assert!(matches!(app.state.dialog, Some(Dialog::LastAction)));
        app.state.dialog = None;
        app.run("page.new", &mut ActionContext::from([("type", "nonsense")]));
        let texts: Vec<String> = app
            .state
            .system_log
            .as_ref()
            .expect("the log opened")
            .entries(None)
            .unwrap()
            .into_iter()
            .map(|e| e.text)
            .collect();
        assert!(texts.iter().any(|t| t.contains("nonsense")), "{texts:?}");
    }

    #[test]
    fn the_scripts_dialog_runs_menu_items_and_unloads() {
        // AUTO-016: the loaded scripts listed; a @menu item runs; Unload removes the
        // script's actions.
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("menu.rhai");
        std::fs::write(
            &file,
            "/// @menu Say hello\nfn hello() { set_string(\"user.identity.code\", \"hello\"); }\n\
             /// @action MyScriptAction\nfn act() {}",
        )
        .unwrap();
        let mut h = harness(tmp.path());
        h.state_mut().state.load_script(&file, false).unwrap();
        h.state_mut()
            .run("script.scripts", &mut ActionContext::new());
        h.run();
        h.get_by_label("Say hello").click();
        h.run();
        assert_eq!(h.state().state.settings.text("user.identity.code"), "hello");
        h.get_by_label("Unload").click();
        h.run();
        assert!(h.state().state.scripts.is_empty());
        assert!(h.state().state.actions.get("MyScriptAction").is_none());
    }

    fn harness(dir: &std::path::Path) -> Checked {
        harness_sized(dir, 1400.0)
    }

    fn harness_sized(dir: &std::path::Path, width: f32) -> Checked {
        let mut state = AppState::with_env(
            Box::new(FixedEnv {
                user: "tester".into(),
                host: "box".into(),
            }),
            dir.to_path_buf(),
        );
        state.fonts = crate::fonts::FontLibrary::new(Box::new(crate::fonts::testing::TestFonts));
        // Master data folders stay inside the test's directory, never in the home folder.
        state
            .set_setting(
                "user.symbols_dir",
                seized_core::value::Value::Text(dir.join("symbols").display().to_string()),
            )
            .unwrap();
        Checked(
            Harness::builder()
                .with_size(egui::vec2(width, 900.0))
                .build_eframe(move |_| SeizedSchematicApp::with_state(state)),
        )
    }

    fn page_count_of(s: &AppState) -> usize {
        s.session()
            .map(|s| page::pages(&s.doc, &seized_core::page::PageStructure::default()).len())
            .unwrap_or(0)
    }

    fn page_count(h: &Harness<'_, SeizedSchematicApp>) -> usize {
        h.state()
            .state
            .session()
            .map(|s| page::pages(&s.doc, &seized_core::page::PageStructure::default()).len())
            .unwrap_or(0)
    }

    #[test]
    fn the_plc_generation_dialog_shows_and_calculates_pages() {
        // PLC-054, PLC-055: the device rows with status, the type check boxes, start pages
        // and Calculate pages; the messages of a selected row.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness_sized(tmp.path(), 2200.0);
        project_with_pages(&mut h, tmp.path(), &["1"]);
        {
            let s = &mut h.state_mut().state;
            let root = s.project.as_ref().unwrap().root;
            let mut b = seized_core::object::Object::new(seized_core::function::CLASS);
            b.parent = Some(root);
            b.props.insert_raw(
                seized_core::function::DEFINITION_KEY,
                0,
                seized_core::value::Value::Text(seized_core::plc::BOX_DEFINITION.into()),
            );
            b.props.insert_raw(
                seized_core::identifier::Block::Device.key(),
                0,
                seized_core::value::Value::Text("A1".into()),
            );
            s.project
                .as_mut()
                .unwrap()
                .session
                .commit("card", vec![seized_core::command::Change::Insert(b)])
                .unwrap();
            s.ask_generate_plc_schematic().unwrap();
            let Some(crate::state::Dialog::GeneratePlc(d)) = s.dialog.as_mut() else {
                panic!()
            };
            d.selected = vec![0];
            d.show_messages = true;
        }
        h.run_steps(8);
        h.get_by_label("Generate multi-line");
        h.get_by_label("No macro is assigned");
        h.get_by_label("Calculate pages").click();
        h.run_steps(4);
        let s = &h.state().state;
        let Some(crate::state::Dialog::GeneratePlc(d)) = s.dialog.as_ref() else {
            panic!("the dialog stays open")
        };
        assert_eq!(d.rows.len(), 1);
        assert_eq!(d.rows[0].status, seized_core::plc_generation::Status::Red);
        assert!(
            d.rows[0].pages.iter().all(String::is_empty),
            "red rows get no page"
        );
    }

    #[test]
    fn the_placeholder_tabs_and_assign_dialog_show() {
        // MAC-019, MAC-021: the Assignment and Values tabs, and Assign value set.
        use seized_core::symbol::VariantName;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness_sized(tmp.path(), 2200.0);
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let k = {
            let s = &mut h.state_mut().state;
            let page = s.open_pages()[0];
            let k = s
                .place_symbol(page, pt(100.0, 200.0), "IEC_Symbol", 1, VariantName::A)
                .unwrap();
            s.element_selection.page = Some(page);
            s.element_selection.ids = [k].into_iter().collect();
            s.create_placeholder().unwrap();
            let Some(crate::state::Dialog::Placeholder(d)) = s.dialog.as_mut() else {
                panic!()
            };
            d.data
                .bind(k, seized_core::function::FUNCTION_TEXT_KEY, 0, "<Power> kW")
                .unwrap();
            d.data.sets.push(seized_core::placeholder::ValueSet {
                name: "5.5 kW".into(),
                values: [("Power".to_string(), "5.5".to_string())].into(),
            });
            k
        };
        h.run_steps(8);
        h.get_by_label("Hide objects without selected properties");
        h.get_by_label("Values").click();
        h.run_steps(8);
        h.get_by_label("Delete unused variables");
        h.get_by_label("OK").click();
        h.run_steps(8);
        let p = {
            let s = &mut h.state_mut().state;
            let doc = &s.session().unwrap().doc;
            let p = doc
                .iter()
                .find(|o| seized_core::placeholder::is(o))
                .unwrap()
                .id;
            s.ask_assign_value_set(vec![p]).unwrap();
            p
        };
        h.run_steps(8);
        h.get_by_label("Assign").click();
        h.run_steps(8);
        let s = &h.state().state;
        assert!(s.dialog.is_none());
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            doc.get(p)
                .unwrap()
                .text(seized_core::placeholder::LAST_SET_KEY),
            "5.5 kW"
        );
        assert!(
            doc.get(k)
                .unwrap()
                .get(seized_core::function::FUNCTION_TEXT_KEY)
                .is_some()
        );
    }

    #[test]
    fn the_macro_navigator_shows_its_tree_and_list() {
        // MAC-011: the navigator panel, tree then list.
        use seized_core::macro_box as mb;
        use seized_core::value::Value;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness_sized(tmp.path(), 2200.0);
        project_with_pages(&mut h, tmp.path(), &["1"]);
        {
            let s = &mut h.state_mut().state;
            s.set_setting(
                mb::PROJECT_TYPE_SETTING,
                Value::Text(mb::MACRO_PROJECT.into()),
            )
            .unwrap();
            let page = s.open_pages()[0];
            s.insert_box(
                page,
                crate::tools::BoxKind::Macro,
                seized_geom::Shape::Rectangle {
                    corner: pt(20.0, 150.0),
                    width: 60.0,
                    height: 60.0,
                    angle: 0.0,
                },
            )
            .unwrap();
            let Some(crate::state::Dialog::MacroBox(mut d)) = s.dialog.take() else {
                panic!()
            };
            d.name = "Starter".into();
            d.description = "Direct on line".into();
            s.apply_macro_box(&d).unwrap();
        }
        h.state_mut()
            .run("data.macro_navigator", &mut ActionContext::new());
        h.run_steps(8);
        h.get_by_label("Defining");
        h.get_by_label("Variant A  Direct on line");
        h.state_mut().state.macro_nav.mode.list = true;
        h.run_steps(8);
        h.get_by_label("Starter");
        h.get_by_label("Starter.sschwm");
    }

    #[test]
    fn save_as_assigns_parts_data_through_its_dialogs() {
        // MAC-014: Save as > Extras > Assign parts data lists the selected objects with
        // their properties; "…" opens the Format dialog, whose part property element is
        // added and applied as the assignment.
        use seized_core::symbol::VariantName;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness_sized(tmp.path(), 2200.0);
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let coil = {
            let s = &mut h.state_mut().state;
            let page = s.open_pages()[0];
            let coil = s
                .place_symbol(page, pt(100.0, 200.0), "IEC_Symbol", 1, VariantName::A)
                .unwrap();
            s.element_selection.page = Some(page);
            s.element_selection.ids = [coil].into_iter().collect();
            s.ask_save_macro().unwrap();
            coil
        };
        h.run_steps(8);
        h.get_by_label("Assign parts data…").click();
        // The property grids size themselves over a few frames.
        h.run_steps(8);
        h.get_by_label("Only display properties with value in Assignment column");
        {
            let s = &mut h.state_mut().state;
            let Some(crate::state::Dialog::SaveMacro(d)) = s.dialog.as_mut() else {
                panic!("the Save as dialog stays open")
            };
            let a = d.assigning.as_mut().unwrap();
            a.category = "Function".into();
            a.format = Some(crate::parts_data_ui::FormatDialog {
                target: (coil, seized_core::function::FUNCTION_TEXT_KEY.into(), 0),
                elements: Vec::new(),
                text: String::new(),
                key: "part.description".into(),
                digits: 0,
                filler: "0".into(),
            });
        }
        h.run_steps(8);
        h.get_by_label("Minimum number of digits");
        h.get_all_by_label("Add").last().unwrap().click();
        h.run_steps(8);
        h.get_by_label("OK").click();
        h.run_steps(8);
        let s = &h.state().state;
        let Some(crate::state::Dialog::SaveMacro(d)) = s.dialog.as_ref() else {
            panic!()
        };
        let a = d
            .parts_data
            .get(coil, seized_core::function::FUNCTION_TEXT_KEY, 0)
            .unwrap();
        assert_eq!(
            a.elements,
            [seized_core::parts_data::Element::part("part.description")]
        );
    }

    #[test]
    fn a_parts_user_defined_property_shows_on_its_tab() {
        // PART-020, EDT-054: a part property of the database, assigned automatically to a
        // new part, shows with its value on the variant's User-defined properties tab.
        use crate::property_panel::GridDoc;
        use seized_core::user_properties::UserProperty;
        use seized_core::value::{MlText, Value};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        {
            let s = &mut h.state_mut().state;
            s.create_parts_database(&tmp.path().join("Parts")).unwrap();
            let mut p = UserProperty::for_parts("Acme.Color");
            p.displayed = MlText::single(s.lang.clone(), "Colour");
            s.save_user_property(GridDoc::Parts, &p, true).unwrap();
            let values = std::collections::BTreeMap::from([
                ("Acme.Color".to_string(), Value::Text("teal".into())),
                (
                    seized_core::part_properties::AUTO_KEY.to_string(),
                    Value::Bool(true),
                ),
            ]);
            s.save_part_property_scheme("Std", values).unwrap();
            s.open_parts_editor().unwrap();
            let mut ed = s.parts_editor.take().unwrap();
            ed.sel = Some(crate::parts_editor::Sel::Main(0));
            s.parts_new(&mut ed).unwrap();
            ed.tab = crate::parts_editor::Tab::UserProperties;
            s.parts_editor = Some(ed);
        }
        h.run();
        h.get_by_label("Colour");
        assert!(
            h.query_all_by_value("teal").next().is_some(),
            "the value shows"
        );
    }

    #[test]
    fn create_project_and_pages_through_dialogs() {
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());

        // Start screen: New project dialog, typing the name.
        h.get_by_label("New project…").click();
        h.run();
        let name = h.get_by_role_and_label(Role::TextInput, "Project name");
        name.focus();
        name.type_text("Plant");
        h.run();
        h.get_by_label("Create").click();
        h.run();
        assert!(h.state().state.has_project());
        assert!(tmp.path().join("Plant.ssch").is_file());

        // PAGE-012 acceptance: press Apply three times; three pages with auto-incremented names.
        h.get_by_label("New: more commands").click(); // Home > Page > New, arrow list
        h.run();
        h.get_by_label("Overview…").click();
        h.run();
        for _ in 0..3 {
            h.get_by_label("Apply").click();
            h.run();
        }
        h.get_by_label("Cancel").click();
        h.run();
        assert!(h.state().state.dialog.is_none());
        assert_eq!(page_count(&h), 3);
        let names: Vec<String> = h
            .state()
            .state
            .session()
            .map(|s| {
                page::pages(&s.doc, &seized_core::page::PageStructure::default())
                    .iter()
                    .map(|p| p.name().to_string())
                    .collect()
            })
            .unwrap();
        assert_eq!(names, ["1", "2", "3"]);
    }

    #[test]
    fn undo_with_keyboard_shortcut() {
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        h.state_mut().state.create_project(tmp.path(), "P").unwrap();
        h.state_mut()
            .state
            .create_page("1", PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        h.run();
        h.state_mut().run("page.delete", &mut ActionContext::new());
        h.run();
        assert_eq!(
            page_count(&h),
            1,
            "Page > Delete page asks first (PAGE-014)"
        );
        h.get_by_role_and_label(Role::Window, "Delete pages")
            .get_by_label("Delete")
            .click();
        h.run();
        assert_eq!(page_count(&h), 0);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        h.run();
        assert_eq!(page_count(&h), 1, "Ctrl+Z restores the deleted page");
    }

    #[test]
    fn switching_language_translates_menus() {
        // UI-049 acceptance (applied immediately instead of after restart).
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        h.get_by_label("File");
        let args = ActionContext::from([
            ("path".to_string(), "user.gui.language".to_string()),
            ("value".to_string(), "de".to_string()),
        ]);
        h.state_mut().run("settings.set", &mut args.clone());
        h.run();
        h.get_by_label("Datei").click(); // opens the backstage view
        h.run();
        h.get_by_label("Neu");
        h.get_by_label("Öffnen");
        h.get_by_label("Beenden");
        assert!(h.query_by_label("File").is_none());
    }

    #[test]
    fn settings_dialog_changes_units_in_status_bar() {
        // UI-050 acceptance: inch with 3 decimals shows 25.4 mm as 1.000 in.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        h.get_by_label("File").click();
        h.run();
        h.get_by_label_contains("Settings").click();
        h.run();
        let find = h.get_by_role_and_label(Role::TextInput, "Find");
        find.focus();
        // The query names the setting: "units" alone also finds the configurator's
        // parameter-unit preferences, which push it below the visible rows.
        find.type_text("decimal places");
        h.run();
        h.get_by_label("Decimal places");
        let s = &mut h.state_mut().state;
        s.set_setting(
            "user.display.length_unit",
            seized_core::value::Value::Text("in".into()),
        )
        .unwrap();
        s.set_setting("user.display.decimals", seized_core::value::Value::Int(3))
            .unwrap();
        assert_eq!(s.fmt_length(25.4), "1.000 in");
    }

    #[test]
    fn custom_shortcut_triggers_action() {
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        h.state_mut().state.create_project(tmp.path(), "P").unwrap();
        h.run();
        let s = &mut h.state_mut().state;
        s.keymap
            .assign("edit.history", "Ctrl+Alt+H", false)
            .unwrap();
        h.key_press_modifiers(
            egui::Modifiers::COMMAND | egui::Modifiers::ALT,
            egui::Key::H,
        );
        h.run();
        assert!(h.state().state.show_undo_list);
    }

    /// Saves the current layout as workspace `name` through the Workspaces dialog.
    fn new_workspace(h: &mut Checked, name: &str) {
        h.state_mut().state.show_workspaces = true;
        h.state_mut().workspace_name = name.into();
        h.run();
        h.get_all_by_label("New…").last().unwrap().click();
        h.run();
        h.state_mut().state.show_workspaces = false;
        h.run();
        assert_eq!(h.state().state.selected_workspace, name);
    }

    #[test]
    fn the_configurator_views_and_a_component_editor_render() {
        // ECC-026, ECC-027: the configurator's dock panels draw over a model with a class.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        h.state_mut().state.create_project(tmp.path(), "P").unwrap();
        h.run();
        {
            let s = &mut h.state_mut().state;
            s.settings
                .set(
                    crate::config_workbench_ui::CONNECTION_SETTING,
                    seized_core::value::Value::Text("empty".into()),
                )
                .unwrap();
            s.open_configurator().unwrap();
            let l = s
                .new_config_assembly(
                    seized_core::config_model::AssemblyKind::Library,
                    "Lib",
                    &["Base".into()],
                )
                .unwrap();
            let c = s
                .new_config_class(l, "Motor", seized_core::config_component::MECHATRONIC)
                .unwrap();
            s.open_config_editor(c).unwrap();
        }
        h.run();
        h.get_by_label("New library");
        h.get_by_label("New project");
        h.get_by_label("Parameters");
        h.get_all_by_label("Motor").next().unwrap();
    }

    #[test]
    fn workspaces_save_and_restore_layouts() {
        // UI-033 acceptance: arrange, save as "PLC", change, select "PLC": restored.
        use crate::dock::{Tab, contains};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        h.state_mut().state.create_project(tmp.path(), "P").unwrap();
        h.run();
        crate::dock::toggle(&mut h.state_mut().state.dock, Tab::Properties);
        new_workspace(&mut h, "PLC");
        let s = &mut h.state_mut().state;
        s.dock = crate::dock::default_layout();
        assert!(contains(&s.dock, Tab::Properties));
        h.state_mut().run(
            "view.workspaces",
            &mut ActionContext::from([("apply".to_string(), "PLC".to_string())]),
        );
        h.run();
        assert!(!contains(&h.state().state.dock, Tab::Properties));

        // A new session of the same user still has the workspace and the last layout.
        let mut h2 = harness(tmp.path());
        h2.run();
        let s2 = &h2.state().state;
        assert!(s2.workspaces.get("PLC").is_some());
        assert!(!contains(&s2.dock, Tab::Properties), "last layout restored");
    }

    #[test]
    fn open_view_lists_recent_projects_and_browses() {
        // PRJ-009: recent list, Browse via the (preset) picker, open, pin.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        let s = &mut h.state_mut().state;
        s.create_project(tmp.path(), "Alpha").unwrap();
        s.create_project(tmp.path(), "Beta").unwrap();
        let alpha = tmp.path().join("Alpha.ssch");
        s.close_all_projects();
        s.picker = Box::new(crate::picker::NoPicker {
            project: Some(alpha.clone()),
            ..Default::default()
        });
        h.run();
        h.get_by_label("Open project…").click();
        h.run();
        h.get_by_label_contains("Beta");
        h.get_by_label_contains("Alpha");
        h.get_by_label("Browse…").click();
        h.run();
        h.get_by_label_contains("Creator"); // preview of the browsed project
        h.get_all_by_label("Pin").next().unwrap().click();
        h.run();
        assert_eq!(h.state().state.recent.pinned.len(), 1);
        h.get_by_role_and_label(Role::Button, "Open project")
            .click();
        h.run();
        let s = &h.state().state;
        assert_eq!(s.project.as_ref().map(|p| p.path.clone()), Some(alpha));
        assert_eq!(s.recent.entries[0].path, tmp.path().join("Alpha.ssch"));
    }

    #[test]
    fn structure_tab_lists_page_blocks_with_their_state() {
        // PRJ-029: one row per page block with its sign and state.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        h.state_mut().state.open_backstage(None, false);
        h.run();
        h.get_by_label("Structure").click();
        h.run();
        for label in [
            "Function designation (=)",
            "Location designation (+)",
            "User-defined structure (#)",
        ] {
            assert!(h.query_by_label(label).is_some(), "{label}");
        }
        let state_of = |h: &Checked, label: &str| {
            h.get_by_role_and_label(Role::ComboBox, label)
                .value()
                .unwrap_or_default()
        };
        assert_eq!(state_of(&h, "Function designation (=)"), "Identifying");
        assert_eq!(state_of(&h, "User-defined structure (#)"), "Not available");
    }

    #[test]
    fn identifier_editor_renames_and_applies_after_confirmation() {
        // PDAT-007/PDAT-012: rename an identifier in the editor, confirm the update; pages
        // follow and the update cannot be undone.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1", "2"]);
        h.state_mut()
            .run("data.structure_identifiers", &mut ActionContext::new());
        h.run();
        assert!(
            h.query_by_label("Structure identifier management")
                .is_some()
        );
        h.get_by_role_and_label(Role::TextInput, "1").focus();
        h.run();
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.run();
        h.get_by_role_and_label(Role::TextInput, "1")
            .type_text("B7");
        h.run();
        h.get_by_label("Apply").click();
        h.run();
        h.get_by_label("Update").click();
        h.run();
        let s = &h.state().state;
        let st = &s.page_structure;
        let names: Vec<String> = seized_core::page::pages(&s.session().unwrap().doc, st)
            .iter()
            .map(|p| p.full_name(st))
            .collect();
        assert_eq!(names, ["=B7/1", "=B7/2"]);
        assert!(!s.session().unwrap().history.can_undo(), "PDAT-012");
        assert!(s.identifier_editor.is_some(), "Apply keeps the window open");
    }

    #[test]
    fn identifiers_are_found_downward_and_replaced() {
        // PDAT-009: Find next goes down from the selected row, Replace changes that row and
        // moves on; with match case only exact matches change; an illegal character opens
        // the syntax check.
        use seized_core::value::Value;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        {
            let s = &mut h.state_mut().state;
            s.create_project(tmp.path(), "P").unwrap();
            for fd in ["AX1", "BX1", "C"] {
                s.create_page("1", PageType::SchematicMultiLine, "", fd, "")
                    .unwrap();
            }
        }
        h.state_mut()
            .run("data.structure_identifiers", &mut ActionContext::new());
        h.run();
        h.get_by_role_and_label(Role::Button, "1").click();
        h.run();
        let values = |h: &Checked| -> Vec<String> {
            let ed = h.state().state.identifier_editor.as_ref().unwrap();
            ed.rows.iter().map(|r| r.draft.value.clone()).collect()
        };
        {
            let ed = h.state_mut().state.identifier_editor.as_mut().unwrap();
            assert_eq!(ed.find, "AX1", "prefilled with the selected cell");
            ed.find = "X".into();
            ed.replace = "Y".into();
            ed.match_case = true;
        }
        h.get_by_label("Find next").click();
        h.run();
        assert_eq!(
            h.state().state.identifier_editor.as_ref().unwrap().selected,
            Some(1),
            "below the selected row"
        );
        h.get_by_label("Replace").click();
        h.run();
        assert_eq!(values(&h), ["AX1", "BY1", "C"]);
        assert_eq!(
            h.state().state.identifier_editor.as_ref().unwrap().selected,
            None,
            "nothing further down"
        );
        let s = &mut h.state_mut().state;
        s.set_setting("project.dt_check.identifiers.enabled", Value::Bool(true))
            .unwrap();
        s.set_setting(
            "project.dt_check.identifiers.charset",
            Value::Text("upper".into()),
        )
        .unwrap();
        {
            let ed = s.identifier_editor.as_mut().unwrap();
            ed.find = "C".into();
            ed.replace = "c".into();
        }
        h.get_by_label("Replace all").click();
        h.run();
        assert_eq!(values(&h), ["AX1", "BY1", "c"]);
        assert!(h.state().state.syntax_error.is_some(), "illegal lower case");
    }

    #[test]
    fn identifier_rows_move_by_dragging() {
        // T1.29: a row dragged by its number takes the place it is dropped on.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        {
            let s = &mut h.state_mut().state;
            s.create_project(tmp.path(), "P").unwrap();
            for fd in ["A1", "A2", "A3"] {
                s.create_page("1", PageType::SchematicMultiLine, "", fd, "")
                    .unwrap();
            }
        }
        h.state_mut()
            .run("data.structure_identifiers", &mut ActionContext::new());
        h.run();
        let values = |h: &Checked| -> Vec<String> {
            h.state()
                .state
                .identifier_editor
                .as_ref()
                .unwrap()
                .rows
                .iter()
                .map(|r| r.draft.value.clone())
                .collect()
        };
        assert_eq!(values(&h), ["A1", "A2", "A3"]);
        let at = |h: &Checked, n: &str| h.get_by_role_and_label(Role::Button, n).rect().center();
        let (from, to) = (at(&h, "3"), at(&h, "1"));
        drag(&mut h, from, to, egui::Modifiers::NONE);
        assert_eq!(values(&h), ["A3", "A1", "A2"]);
    }

    #[test]
    fn copy_and_paste_a_page_with_a_new_name() {
        // PAGE-017 acceptance through the UI: copy page 3, paste, change the name to 30.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["3"]);
        h.state_mut().run("edit.copy", &mut ActionContext::new());
        h.state_mut().run("edit.paste", &mut ActionContext::new());
        h.run();
        assert!(
            h.query_by_label("Insert pages").is_some(),
            "structure adaptation dialog"
        );
        // The property panel has a "Page name" field too: edit the dialog's row directly.
        match &mut h.state_mut().state.dialog {
            Some(Dialog::PastePages(d)) => {
                assert!(d.overwrite, "preselected: page 3 exists");
                d.rows[0].name = "30".into();
            }
            other => panic!("expected the paste dialog, got {other:?}"),
        }
        h.run();
        h.get_by_label("Overwrite").click();
        h.run();
        h.get_by_label("OK").click();
        h.run();
        let s = &h.state().state;
        let st = &s.page_structure;
        let names: Vec<String> = seized_core::page::pages(&s.session().unwrap().doc, st)
            .iter()
            .map(|p| p.full_name(st))
            .collect();
        assert_eq!(names, ["=A1/3", "=A1/30"]);
        assert!(s.dialog.is_none());
    }

    #[test]
    fn page_elements_are_drawn_hit_and_copied_with_their_page() {
        // T2.2: elements under a page are what its editor draws (rebuilt when the document
        // changes), the topmost one under the cursor is hit, and a copied page takes them.
        use seized_geom::{Shape, pt};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["3"]);
        let page = h.state().state.selected_page.unwrap();
        let s = &mut h.state_mut().state;
        let (line, ins) = seized_core::graphics::new_element(
            page,
            Shape::Line {
                a: pt(10.0, 10.0),
                b: pt(100.0, 10.0),
            },
        );
        let (frame, ins2) =
            seized_core::graphics::new_element(page, Shape::rect(pt(50.0, 5.0), pt(60.0, 15.0)));
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("Draw", vec![ins, ins2])
            .unwrap();
        let content = s.page_content(page).unwrap();
        assert_eq!(content.items.len(), 2);
        assert_eq!(content.hit(pt(30.0, 10.2), 0.5).map(|i| i.id), Some(line));
        assert_eq!(
            content.hit(pt(50.0, 10.0), 0.5).map(|i| i.id),
            Some(frame),
            "on top"
        );
        assert!(content.hit(pt(30.0, 12.0), 0.5).is_none());
        h.run(); // drawn without trouble
        h.state_mut().run("edit.copy", &mut ActionContext::new());
        h.state_mut().run("edit.paste", &mut ActionContext::new());
        h.run();
        match &mut h.state_mut().state.dialog {
            Some(Dialog::PastePages(d)) => d.rows[0].name = "30".into(),
            other => panic!("expected the paste dialog, got {other:?}"),
        }
        h.run();
        h.get_by_label("OK").click();
        h.run();
        let s = &h.state().state;
        let doc = &s.session().unwrap().doc;
        let copy = seized_core::page::pages(doc, &s.page_structure)
            .into_iter()
            .find(|p| p.name() == "30")
            .unwrap()
            .id();
        let copied = seized_core::graphics::elements(doc, copy);
        assert_eq!(copied.len(), 2, "the elements came along");
        assert!(
            copied.iter().all(|o| o.id != line && o.id != frame),
            "fresh ids"
        );
    }

    /// A left click at page point (x, y) mm in the current page's editor.
    fn click_page_at(h: &mut Checked, x: f32, y: f32) {
        click_page_with(h, x, y, egui::Modifiers::NONE);
        h.run();
    }

    /// A left click at page point (x, y) mm with `modifiers` held, stepped up to the frame
    /// that handles the release (what it leaves for the next frame is still there).
    fn click_page_with(h: &mut Checked, x: f32, y: f32, modifiers: egui::Modifiers) {
        let at = h.state().state.canvas.screen_of(egui::pos2(x, y));
        h.input_mut()
            .events
            .push(egui::Event::ModifiersChanged(modifiers));
        h.input_mut().events.push(egui::Event::PointerMoved(at));
        h.step();
        for pressed in [true, false] {
            h.input_mut().events.push(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers,
            });
            h.step();
        }
        h.input_mut()
            .events
            .push(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
    }

    fn shapes_on(h: &Checked, page: seized_core::object::ObjectId) -> Vec<seized_geom::Shape> {
        let doc = &h.state().state.session().unwrap().doc;
        seized_core::graphics::elements(doc, page)
            .into_iter()
            .filter_map(|o| seized_core::graphics::shape_of(o).cloned())
            .collect()
    }

    #[test]
    fn references_with_path_variables_resolve_where_they_point() {
        // PAGE-011, GED-046: the path-variable menu inserts $(NAME); a document page written
        // with one keeps it and opens the file it names now; the navigator shows the kind.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        std::fs::write(tmp.path().join("manual.pdf"), b"%PDF").unwrap();
        let s = &mut h.state_mut().state;
        let page = s
            .create_document_page(
                "2",
                "Manual",
                &[],
                std::path::Path::new("$(PROJECT)/manual.pdf"),
                false,
            )
            .unwrap();
        let reference = s
            .session()
            .unwrap()
            .doc
            .get(page)
            .unwrap()
            .text(seized_core::page::EXTERNAL_DOCUMENT_KEY)
            .to_string();
        assert_eq!(reference, "$(PROJECT)/manual.pdf", "kept as written");
        s.open_page(page);
        let url = s.launch.take().unwrap();
        assert!(url.ends_with("/manual.pdf") && !url.contains("$("), "{url}");
        use crate::icons::ui;
        assert_eq!(ui::file_kind(&reference), ui::FILE_PDF);
        assert_eq!(ui::file_kind("plan.dwg"), ui::FILE_CAD);
        assert_eq!(ui::file_kind("notes"), ui::FILE);

        // The menu beside the hyperlink's document field.
        let first = s
            .session()
            .unwrap()
            .doc
            .of_class(seized_core::props::class::PAGE)
            .map(|o| o.id)
            .find(|id| *id != page)
            .unwrap();
        s.open_page(first);
        h.run();
        h.state_mut()
            .run("draw.hyperlink", &mut ActionContext::new());
        h.run();
        h.get_by_label("$(…)").click();
        h.run();
        h.get_by_label("$(PROJECT)").click();
        h.run();
        let Some(Dialog::Hyperlink(d)) = &h.state().state.dialog else {
            panic!("the hyperlink dialog")
        };
        assert_eq!(d.document, "$(PROJECT)");
    }

    fn wheel(h: &mut Checked, modifiers: egui::Modifiers) {
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, 1.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers,
        });
        h.run();
    }

    #[test]
    fn the_wheel_zooms_around_the_cursor_in_cad_style_and_scrolls_otherwise() {
        // GED-008 acceptance: in CAD style wheel-up zooms in around the cursor; in
        // word-processing style it scrolls.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        h.run();
        let at = h.state().state.canvas.screen_of(egui::pos2(150.0, 100.0));
        h.event(egui::Event::PointerMoved(at));
        h.run();
        let (zoom, pan) = (h.state().state.canvas.zoom, h.state().state.canvas.pan);
        wheel(&mut h, egui::Modifiers::NONE);
        let c = &h.state().state.canvas;
        assert_eq!(c.zoom, zoom, "word processing: no zoom");
        assert!(
            (c.pan.y - pan.y - 40.0).abs() < 1e-3,
            "scrolled: {:?}",
            c.pan
        );
        let s = &mut h.state_mut().state;
        s.set_setting(
            "user.graphics.scroll",
            seized_core::value::Value::Text("CAD".into()),
        )
        .unwrap();
        let at = s.canvas.screen_of(egui::pos2(150.0, 100.0));
        h.event(egui::Event::PointerMoved(at));
        h.run();
        let zoom = h.state().state.canvas.zoom;
        wheel(&mut h, egui::Modifiers::NONE);
        let c = &h.state().state.canvas;
        assert!(
            (c.zoom / zoom - crate::canvas::ZOOM_STEP).abs() < 1e-4,
            "zoomed in"
        );
        let after = c.screen_of(egui::pos2(150.0, 100.0));
        assert!(
            (after - at).length() < 0.01,
            "around the cursor: {after:?} {at:?}"
        );
        let pan = c.pan;
        wheel(&mut h, egui::Modifiers::CTRL);
        assert!(
            (h.state().state.canvas.pan.y - pan.y - 40.0).abs() < 1e-3,
            "Ctrl scrolls"
        );
    }

    #[test]
    fn a_window_zoom_interrupts_a_line_which_then_continues() {
        // GED-001 acceptance (in one editor): start a line, zoom, the line resumes at its
        // point. GED-008: the window is shown as large as it fits. GED-007: Back and
        // Forward step through the zoom changes and page changes.
        use seized_geom::{Shape, pt};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1", "2"]);
        let page = h.state().state.selected_page.unwrap();
        h.run();
        h.state_mut().run("draw.line", &mut ActionContext::new());
        click_page_at(&mut h, 100.0, 100.0);
        let fitted = h.state().state.canvas.zoom;
        h.state_mut()
            .run("view.zoom_window", &mut ActionContext::new());
        h.run();
        click_page_at(&mut h, 80.0, 80.0);
        click_page_at(&mut h, 140.0, 120.0);
        h.run();
        let s = &h.state().state;
        let zoomed = s.canvas.zoom;
        assert!(zoomed > fitted * 3.0, "{fitted} to {zoomed}");
        let v = s.canvas.visible_mm();
        assert!(
            v.min.x <= 80.5 && v.max.x >= 139.5 && v.min.y <= 80.5 && v.max.y >= 119.5,
            "{v:?}"
        );
        assert!(
            matches!(s.tools.active, crate::tools::Tool::Line { start: Some(a) } if a.approx_eq(pt(100.0, 100.0))),
            "{:?}",
            s.tools.active
        );
        click_page_at(&mut h, 120.0, 100.0);
        let shapes = shapes_on(&h, page);
        assert!(
            matches!(shapes.as_slice(), [Shape::Line { a, b }] if a.approx_eq(pt(100.0, 100.0)) && b.approx_eq(pt(120.0, 100.0))),
            "{shapes:?}"
        );
        h.key_press(egui::Key::Escape);
        h.run();

        // Another page, then back to the zoomed view and the fitted one, and forward.
        let other = h
            .state()
            .state
            .session()
            .unwrap()
            .doc
            .of_class(seized_core::props::class::PAGE)
            .map(|o| o.id)
            .find(|id| *id != page)
            .unwrap();
        h.state_mut().state.open_page(other);
        h.run();
        h.run();
        h.state_mut().run("view.back", &mut ActionContext::new());
        h.run();
        let s = &h.state().state;
        assert_eq!(s.selected_page, Some(page));
        assert!((s.canvas.zoom - zoomed).abs() < 1e-4);
        h.state_mut().run("view.back", &mut ActionContext::new());
        h.run();
        assert!((h.state().state.canvas.zoom - fitted).abs() < 1e-4);
        h.state_mut().run("view.forward", &mut ActionContext::new());
        h.run();
        assert!((h.state().state.canvas.zoom - zoomed).abs() < 1e-4);
        h.state_mut().run("view.forward", &mut ActionContext::new());
        h.run();
        assert_eq!(h.state().state.selected_page, Some(other));
    }

    #[test]
    fn drawing_lines_polygons_and_rectangles_in_the_editor() {
        // T2.4/T2.7: commands from the ribbon actions, points picked by clicks or by the
        // keyboard cursor (GED-005), Space completes, Esc ends; each drawing is undoable and
        // stamps the page.
        use seized_geom::{Shape, pt};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = h.state().state.selected_page.unwrap();
        h.run();
        h.state_mut().run("draw.line", &mut ActionContext::new());
        click_page_at(&mut h, 100.0, 100.0);
        click_page_at(&mut h, 200.0, 100.0);
        let shapes = shapes_on(&h, page);
        assert_eq!(shapes.len(), 1);
        let Shape::Line { a, b } = &shapes[0] else {
            panic!("{shapes:?}")
        };
        assert!(a.distance(pt(100.0, 100.0)) < 0.5 && b.distance(pt(200.0, 100.0)) < 0.5);
        assert!(
            matches!(
                h.state().state.tools.active,
                crate::tools::Tool::Line { start: Some(_) }
            ),
            "drawing continues"
        );
        h.key_press(egui::Key::Escape);
        h.run();
        assert!(!h.state().state.tools.active.is_running(), "Esc ends it");

        // GED-033 acceptance: a polygon with four clicks and Space has a closing segment.
        h.state_mut().run("draw.polygon", &mut ActionContext::new());
        for (x, y) in [(40.0, 40.0), (80.0, 40.0), (80.0, 80.0), (40.0, 80.0)] {
            click_page_at(&mut h, x, y);
        }
        h.key_press(egui::Key::Space);
        h.run();
        let shapes = shapes_on(&h, page);
        assert!(
            matches!(&shapes[1], Shape::Polyline { points, closed: true, .. } if points.len() == 4),
            "{shapes:?}"
        );
        h.key_press(egui::Key::Escape);
        h.run();

        // A rectangle by the keyboard (GED-005): arrows step by the grid, Enter picks.
        h.state_mut()
            .run("draw.rectangle", &mut ActionContext::new());
        h.state_mut().state.canvas.key_cursor = Some(egui::pos2(200.0, 200.0));
        h.key_press(egui::Key::Enter);
        h.run();
        for _ in 0..3 {
            h.key_press(egui::Key::ArrowRight);
            h.run();
        }
        h.key_press(egui::Key::ArrowUp);
        h.run();
        h.key_press(egui::Key::Enter);
        h.run();
        let grid = f64::from(h.state().state.canvas.grid_mm);
        let shapes = shapes_on(&h, page);
        assert_eq!(
            shapes[2],
            Shape::rect(pt(200.0, 200.0), pt(200.0 + 3.0 * grid, 200.0 + grid)),
            "three grid steps right, one up"
        );
        // Undoable, one drawing at a time; the page records the change.
        let s = &mut h.state_mut().state;
        assert_eq!(
            s.session()
                .unwrap()
                .doc
                .get(page)
                .unwrap()
                .text("last_editor_sign_in_name"),
            "tester"
        );
        s.undo(1).unwrap();
        assert_eq!(shapes_on(&h, page).len(), 2);
    }

    #[test]
    fn grid_snap_orthogonal_mode_and_increment() {
        // GED-018: with snap on, clicks land on grid points; GED-021: < twice allows only
        // vertical movement; GED-040: an increment of X=2, Y=1 grid steps moves 8 and 4 mm.
        use seized_geom::{Shape, pt};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = h.state().state.selected_page.unwrap();
        h.state_mut().run("draw.line", &mut ActionContext::new());
        click_page_at(&mut h, 101.3, 98.6);
        click_page_at(&mut h, 150.9, 99.2);
        assert_eq!(
            shapes_on(&h, page),
            [Shape::Line {
                a: pt(100.0, 100.0),
                b: pt(152.0, 100.0)
            }],
            "on the 4 mm grid"
        );
        for _ in 0..2 {
            h.event(egui::Event::Text("<".into()));
            h.run();
        }
        assert_eq!(h.state().state.ortho, crate::grid::Ortho::Vertical);
        h.get_by_label("Orthogonal: vertical");
        click_page_at(&mut h, 180.0, 140.0);
        assert_eq!(
            shapes_on(&h, page)[1],
            Shape::Line {
                a: pt(152.0, 100.0),
                b: pt(152.0, 140.0)
            },
            "only vertical"
        );
        h.event(egui::Event::Text("<".into()));
        h.key_press(egui::Key::Escape);
        h.run();
        assert_eq!(h.state().state.ortho, crate::grid::Ortho::Off);

        h.state_mut()
            .run("view.increment", &mut ActionContext::new());
        match &mut h.state_mut().state.dialog {
            Some(crate::state::Dialog::Increment(d)) => (d.new.x, d.new.y) = (2.0, 1.0),
            other => panic!("{other:?}"),
        }
        h.run();
        h.get_by_label("OK").click();
        h.run();
        h.state_mut().state.canvas.key_cursor = Some(egui::pos2(200.0, 200.0));
        h.key_press(egui::Key::ArrowRight);
        h.key_press(egui::Key::ArrowUp);
        h.run();
        assert_eq!(
            h.state().state.canvas.key_cursor,
            Some(egui::pos2(208.0, 204.0))
        );
    }

    #[test]
    fn align_on_grid_puts_endpoints_on_grid_points() {
        // GED-018 acceptance: draw off the grid, select, Align on grid.
        use seized_geom::{Shape, pt};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = h.state().state.selected_page.unwrap();
        put_shapes(
            &mut h,
            vec![Shape::Line {
                a: pt(101.3, 98.6),
                b: pt(150.9, 120.7),
            }],
        );
        h.state_mut().state.select_all_elements(page);
        h.state_mut()
            .run("edit.align_grid", &mut ActionContext::new());
        h.run();
        assert_eq!(
            shapes_on(&h, page),
            [Shape::Line {
                a: pt(100.0, 100.0),
                b: pt(152.0, 120.0)
            }]
        );
    }

    #[test]
    fn typing_coordinates_into_the_input_box() {
        // GED-013 acceptance: a line from "250 180" with "45<200" is 200 mm long at 45°.
        use seized_geom::{Shape, pt};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = h.state().state.selected_page.unwrap();
        h.state_mut().run("draw.line", &mut ActionContext::new());
        h.state_mut().state.canvas.has_keys = true;
        for entry in ["250 180", "45<200"] {
            h.event(egui::Event::Text(entry.into()));
            h.run();
            assert!(h.state().state.input_box.is_some(), "typing opens the box");
            h.key_press(egui::Key::Enter);
            h.run();
        }
        let [Shape::Line { a, b }] = shapes_on(&h, page)[..] else {
            panic!("{:?}", shapes_on(&h, page))
        };
        assert!(a.approx_eq(pt(250.0, 180.0)));
        assert!((a.distance(b) - 200.0).abs() < 1e-9 && ((b - a).angle() - 45.0).abs() < 1e-9);
        // Esc closes the box; the command goes on.
        h.event(egui::Event::Text("1".into()));
        h.run();
        h.key_press(egui::Key::Escape);
        h.run();
        assert!(h.state().state.input_box.is_none());
        assert!(h.state().state.tools.active.is_running());
    }

    #[test]
    fn coordinate_and_relative_coordinate_input() {
        // GED-037 acceptance: a line started at (10,10) by coordinate input and ended by
        // relative input 30 at 0° ends at (40,10). GED-038: 5/3 in the electrical system is
        // 5 and 3 grid steps from the upper left. GED-039: 90° and 20 go 20 mm up. GED-017:
        // after a base point, relative 50/20 lands at base + (50,20).
        use crate::state::Dialog;
        use seized_geom::{Shape, pt};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = h.state().state.selected_page.unwrap();
        h.state_mut().run("draw.line", &mut ActionContext::new());
        h.state_mut()
            .run("view.coordinate_input", &mut ActionContext::new());
        h.run();
        h.get_by_label("Graphic").click();
        h.run();
        match &mut h.state_mut().state.dialog {
            Some(Dialog::CoordInput(d)) => (d.x, d.y) = (10.0, 10.0),
            other => panic!("{other:?}"),
        }
        h.run();
        h.get_by_label("OK").click();
        h.run();
        h.state_mut()
            .run("view.relative_input", &mut ActionContext::new());
        h.run();
        h.get_by_label("Length").set_value_accesskit(30.0);
        h.run();
        h.get_by_label("OK").click();
        h.run();
        assert_eq!(
            shapes_on(&h, page),
            [Shape::Line {
                a: pt(10.0, 10.0),
                b: pt(40.0, 10.0)
            }]
        );
        h.key_press(egui::Key::Escape);
        h.run();

        h.state_mut()
            .run("view.coordinate_input", &mut ActionContext::new());
        h.run();
        h.get_by_label("Electrical engineering").click();
        h.run();
        match &mut h.state_mut().state.dialog {
            Some(Dialog::CoordInput(d)) => (d.x, d.y) = (5.0, 3.0),
            other => panic!("{other:?}"),
        }
        h.run();
        h.get_by_label("OK").click();
        h.run();
        let top = h
            .state()
            .state
            .page_coords(page)
            .map(|c| c.top_mm as f32)
            .unwrap();
        assert_eq!(
            h.state().state.canvas.key_cursor,
            Some(egui::pos2(20.0, top - 12.0))
        );

        h.state_mut()
            .run("view.relative_input", &mut ActionContext::new());
        h.run();
        h.get_by_label("Angle").set_value_accesskit(90.0);
        h.get_by_label("Length").set_value_accesskit(20.0);
        h.run();
        h.get_by_label("OK").click();
        h.run();
        assert_eq!(
            h.state().state.canvas.key_cursor,
            Some(egui::pos2(20.0, top + 8.0)),
            "20 mm up"
        );

        h.state_mut()
            .run("view.base_point", &mut ActionContext::new());
        h.state_mut()
            .state
            .pick_point(page, pt(100.0, 100.0), false)
            .unwrap();
        h.state_mut().state.canvas.coord_override =
            Some(seized_core::coords::CoordSystem::Graphical);
        h.state_mut()
            .run("view.relative_input", &mut ActionContext::new());
        h.run();
        h.get_by_label("DX").set_value_accesskit(50.0);
        h.get_by_label("DY").set_value_accesskit(20.0);
        h.run();
        h.get_by_label("OK").click();
        h.run();
        let k = h.state().state.canvas.key_cursor.unwrap();
        assert!(
            (k.x - 150.0).abs() < 1e-3 && (k.y - 120.0).abs() < 1e-3,
            "{k:?}"
        );
    }

    #[test]
    fn highlighting_an_area_by_keyboard() {
        // GED-023: Space starts it, Enter sets a corner, arrows open the frame, Tab
        // switches corners, Enter ends; Ctrl+Space toggles the element at the cursor.
        use seized_geom::{Shape, pt};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let ids = put_shapes(
            &mut h,
            vec![
                Shape::rect(pt(100.0, 100.0), pt(120.0, 120.0)),
                Shape::Line {
                    a: pt(200.0, 100.0),
                    b: pt(240.0, 100.0),
                },
            ],
        );
        {
            let s = &mut h.state_mut().state;
            s.canvas.has_keys = true;
            s.canvas.key_cursor = Some(egui::pos2(96.0, 96.0));
        }
        h.key_press(egui::Key::Space);
        h.run();
        h.key_press(egui::Key::Enter);
        h.run();
        for _ in 0..7 {
            h.key_press(egui::Key::ArrowRight);
            h.key_press(egui::Key::ArrowUp);
            h.run();
        }
        h.key_press(egui::Key::Tab);
        h.run();
        assert_eq!(
            h.state().state.canvas.key_cursor,
            Some(egui::pos2(96.0, 96.0)),
            "Tab: back to the first corner"
        );
        h.key_press(egui::Key::Enter);
        h.run();
        let selected: Vec<_> = h
            .state()
            .state
            .element_selection
            .ids
            .iter()
            .copied()
            .collect();
        assert_eq!(selected, [ids[0]]);
        assert!(!h.state().state.tools.active.is_running(), "it ends");
        h.state_mut().state.canvas.key_cursor = Some(egui::pos2(220.0, 100.0));
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Space);
        h.run();
        assert_eq!(
            h.state().state.element_selection.ids.len(),
            2,
            "Ctrl+Space adds"
        );
        // GED-005: Tab steps through the selection's element points (egui would otherwise
        // take Tab to move focus to the next widget).
        h.key_press(egui::Key::Tab);
        h.run();
        let k = h.state().state.canvas.key_cursor.unwrap();
        let on_point = shapes_on(&h, h.state().state.selected_page.unwrap())
            .iter()
            .flat_map(Shape::element_points)
            .any(|p| p.approx_eq(pt(f64::from(k.x), f64::from(k.y))));
        assert!(on_point, "{k:?}");
        assert!(
            h.ctx.memory(|m| m.focused().is_none()),
            "no widget took the focus"
        );
    }

    #[test]
    fn object_snap_and_design_mode() {
        // GED-011 acceptance: drawing a line near a circle offers a tangent point.
        // GED-020 acceptance: in design mode a rectangle moved by its centre onto a line end
        // lands there exactly. GED-005: Shift+Alt+Right jumps to the next element point at
        // the same height.
        use seized_geom::{Shape, pt};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = h.state().state.selected_page.unwrap();
        let circle = Shape::Circle {
            center: pt(100.0, 100.0),
            radius: 20.0,
        };
        let line_end = pt(203.3, 151.7); // off the grid: only object snap hits it
        let ids = put_shapes(
            &mut h,
            vec![
                circle.clone(),
                Shape::Line {
                    a: pt(160.0, 151.7),
                    b: line_end,
                },
                Shape::rect(pt(100.0, 200.0), pt(140.0, 220.0)),
            ],
        );
        h.state_mut().run("draw.line", &mut ActionContext::new());
        click_page_at(&mut h, 160.0, 100.0);
        let tangent = circle.tangent_points(pt(160.0, 100.0))[0];
        let near = |p: seized_geom::Point| (p.x as f32 + 0.3, p.y as f32 - 0.2);
        let (x, y) = near(tangent);
        h.event(egui::Event::PointerMoved(
            h.state().state.canvas.screen_of(egui::pos2(x, y)),
        ));
        h.run();
        assert_eq!(
            h.state().state.canvas.snap_target.map(|t| t.1),
            Some(crate::snap::SnapKind::Tangent),
            "a tangent point is offered"
        );
        click_page_at(&mut h, x, y);
        let drawn = shapes_on(&h, page);
        let Shape::Line { b, .. } = drawn[3] else {
            panic!("{drawn:?}")
        };
        assert!(b.approx_eq(tangent), "{b:?} {tangent:?}");
        h.key_press(egui::Key::Escape);
        h.run();
        h.state_mut().state.undo(1).unwrap();

        h.get_by_label("Design mode: Off").click();
        h.run();
        assert!(h.state().state.design_mode);
        h.state_mut().run("edit.move", &mut ActionContext::new());
        h.run();
        h.get_by_label("Pick the element");
        click_page_at(&mut h, 100.0, 210.0); // the rectangle's left side
        assert_eq!(
            h.state()
                .state
                .element_selection
                .ids
                .iter()
                .copied()
                .collect::<Vec<_>>(),
            [ids[2]]
        );
        click_page_at(&mut h, 120.6, 210.4); // near its centre: the base point
        let (x, y) = near(line_end);
        click_page_at(&mut h, x, y); // near the line end: the target
        let moved = &shapes_on(&h, page)[2];
        assert!(
            moved.center().unwrap().approx_eq(line_end),
            "centre on the line end: {moved:?}"
        );

        h.state_mut().state.canvas.key_cursor = Some(egui::pos2(120.0, 151.7));
        h.key_press_modifiers(
            egui::Modifiers::SHIFT | egui::Modifiers::ALT,
            egui::Key::ArrowRight,
        );
        h.run();
        assert_eq!(
            h.state().state.canvas.key_cursor,
            Some(egui::pos2(160.0, 151.7)),
            "the line's start, at the same height"
        );
        // Shift+arrow scrolls and leaves the cursor; Alt+Home goes to the nearest element
        // point (egui ignores extra Shift and Alt, so they used to be taken as plain keys).
        let pan = h.state().state.canvas.pan;
        h.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::ArrowRight);
        h.run();
        assert_ne!(h.state().state.canvas.pan, pan, "scrolled");
        assert_eq!(
            h.state().state.canvas.key_cursor,
            Some(egui::pos2(160.0, 151.7))
        );
        h.state_mut().state.canvas.key_cursor = Some(egui::pos2(200.0, 148.0));
        h.key_press_modifiers(egui::Modifiers::ALT, egui::Key::Home);
        h.run();
        let k = h.state().state.canvas.key_cursor.unwrap();
        assert!(
            (k.x - 203.3).abs() < 1e-3 && (k.y - 151.7).abs() < 1e-3,
            "the line end: {k:?}"
        );
    }

    #[test]
    fn formats_in_the_property_panel_and_the_colour_dialog() {
        // GED-054 acceptance: a single-colour fill in a colour of its own differs from the
        // outline. UI-039: the colour dialog sets a colour number. GED-023: a filled element
        // is selected by clicking inside; GED-049: invisible elements drop out until shown.
        use seized_core::format::{self, Choice, Fill};
        use seized_core::value::Value;
        use seized_geom::{Shape, pt};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = h.state().state.selected_page.unwrap();
        let ids = put_shapes(
            &mut h,
            vec![Shape::rect(pt(100.0, 100.0), pt(140.0, 130.0))],
        );
        click_page_at(&mut h, 100.0, 115.0); // its edge
        // "Filled" shows only what has a value; the formats are not set yet.
        h.get_by_label("All").click();
        h.run_steps(8);
        h.get_by_label("Colour: 0").click(); // the swatch
        h.run();
        h.get_by_label("Colour 9").click();
        h.get_by_label("OK").click();
        h.run();
        let get = |h: &Checked, key: &str| {
            h.state()
                .state
                .session()
                .unwrap()
                .doc
                .get(ids[0])
                .unwrap()
                .get(key)
                .cloned()
        };
        assert_eq!(get(&h, format::COLOR_KEY), Some(Value::Int(9)));
        h.get_by_label("Fill").click(); // the combo box
        h.run();
        h.get_by_label("Single colour").click();
        h.run();
        assert_eq!(
            get(&h, format::FILL_KEY),
            Some(Value::Int(Fill::Solid.code()))
        );
        h.state_mut()
            .state
            .set_property(&ids, format::FILL_OWN_COLOR_KEY, 0, Some(Value::Bool(true)))
            .unwrap();
        h.state_mut()
            .state
            .set_property(&ids, format::FILL_COLOR_KEY, 0, Some(Value::Int(3)))
            .unwrap();
        let content = h.state().state.page_content(page).unwrap();
        let f = &content.items[0].format;
        assert!(f.fill.solid() && f.fill_color != f.color, "{f:?}");

        h.key_press(egui::Key::Escape);
        h.run();
        click_page_at(&mut h, 120.0, 115.0); // inside
        assert_eq!(
            h.state()
                .state
                .element_selection
                .ids
                .iter()
                .copied()
                .collect::<Vec<_>>(),
            [ids[0]],
            "a filled element is hit inside"
        );

        h.state_mut()
            .state
            .set_property(
                &ids,
                format::VISIBILITY_KEY,
                0,
                Some(Value::Int(format::Visibility::Invisible.code())),
            )
            .unwrap();
        assert!(h.state().state.page_content(page).unwrap().items.is_empty());
        h.state_mut()
            .state
            .set_setting("user.graphics.show_invisible", Value::Bool(true))
            .unwrap();
        assert_eq!(h.state().state.page_content(page).unwrap().items.len(), 1);
    }

    #[test]
    fn copy_and_assign_format_only_to_the_same_type() {
        // GED-032 acceptance (with what exists so far: graphics): a line's format assigned
        // to a rectangle changes nothing; to another line it carries everything over, as one
        // undoable step. GED-049: anti-aliasing follows its setting.
        use seized_core::format;
        use seized_core::value::Value;
        use seized_geom::{Shape, pt};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = h.state().state.selected_page.unwrap();
        let line = |y: f64| Shape::Line {
            a: pt(40.0, y),
            b: pt(80.0, y),
        };
        let ids = put_shapes(
            &mut h,
            vec![
                line(40.0),
                Shape::rect(pt(100.0, 100.0), pt(120.0, 120.0)),
                line(60.0),
            ],
        );
        let s = &mut h.state_mut().state;
        s.set_property(&ids[..1], format::COLOR_KEY, 0, Some(Value::Int(7)))
            .unwrap();
        s.set_property(&ids[..1], format::LINE_TYPE_KEY, 0, Some(Value::Int(1)))
            .unwrap();
        s.element_selection.page = Some(page);
        s.element_selection.ids = [ids[0]].into_iter().collect();
        h.state_mut()
            .run("edit.copy_format", &mut ActionContext::new());
        let s = &mut h.state_mut().state;
        s.element_selection.ids = [ids[1], ids[2]].into_iter().collect();
        h.state_mut()
            .run("edit.assign_format", &mut ActionContext::new());
        let doc = &h.state().state.session().unwrap().doc;
        let color = |id| doc.get(id).unwrap().get(format::COLOR_KEY).cloned();
        assert_eq!(color(ids[1]), None, "the rectangle stays as it is");
        assert_eq!(color(ids[2]), Some(Value::Int(7)));
        assert_eq!(
            doc.get(ids[2]).unwrap().get(format::LINE_TYPE_KEY),
            Some(&Value::Int(1))
        );
        h.state_mut().state.undo(1).unwrap();
        let doc = &h.state().state.session().unwrap().doc;
        assert_eq!(
            doc.get(ids[2]).unwrap().get(format::COLOR_KEY),
            None,
            "one step"
        );

        h.state_mut()
            .state
            .set_setting("user.graphics.antialias", Value::Bool(false))
            .unwrap();
        h.run();
        assert!(!h.ctx.tessellation_options(|o| o.feathering));
    }

    #[test]
    fn geometry_fields_reshape_the_element() {
        // GED-036: a spline's properties show its four points, and a typed value moves one.
        // GED-054: geometry per element type, e.g. a line's length.
        use seized_geom::{Shape, pt};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = h.state().state.selected_page.unwrap();
        let ids = put_shapes(
            &mut h,
            vec![
                Shape::Spline {
                    start: pt(100.0, 100.0),
                    c1: pt(110.0, 120.0),
                    c2: pt(130.0, 120.0),
                    end: pt(140.0, 100.0),
                },
                Shape::Line {
                    a: pt(100.0, 50.0),
                    b: pt(120.0, 50.0),
                },
            ],
        );
        let select = |h: &mut Checked, id| {
            let s = &mut h.state_mut().state;
            s.element_selection.page = Some(page);
            s.element_selection.ids = [id].into_iter().collect();
            h.run();
        };
        select(&mut h, ids[0]);
        for name in ["Start X", "End Y", "Control point 1 X", "Control point 2 Y"] {
            h.get_by_label(name);
        }
        let field = h.get_by_label("Control point 1 Y");
        field.focus();
        h.run();
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.get_by_label("Control point 1 Y").type_text("135");
        h.run();
        h.key_press(egui::Key::Enter);
        h.run();
        let Shape::Spline { c1, .. } = shapes_on(&h, page)[0] else {
            panic!()
        };
        assert_eq!(c1, pt(110.0, 135.0));

        select(&mut h, ids[1]);
        h.get_by_label("Length").focus();
        h.run();
        // Replace the text: select all, then type.
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.get_by_label("Length").type_text("35");
        h.run();
        h.key_press(egui::Key::Enter);
        h.run();
        let Shape::Line { b, .. } = shapes_on(&h, page)[1] else {
            panic!()
        };
        assert!(b.approx_eq(pt(135.0, 50.0)), "{b:?}");
    }

    #[test]
    fn layers_give_formats_and_keep_the_background_out_of_reach() {
        // ADR-0008: an element without a colour of its own takes its layer's. GED-027: on a
        // background layer it cannot be selected until "Edit background" is on.
        use seized_core::layers::{self, Layers};
        use seized_core::value::Value;
        use seized_geom::{Shape, pt};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = h.state().state.selected_page.unwrap();
        let ids = put_shapes(
            &mut h,
            vec![Shape::rect(pt(100.0, 100.0), pt(140.0, 130.0))],
        );
        let s = &mut h.state_mut().state;
        let project = s.project.as_ref().unwrap().root;
        let doc = &s.session().unwrap().doc;
        let change = layers::set(
            &Layers::of(doc),
            project,
            layers::GRAPHICS,
            seized_core::format::COLOR_KEY,
            Some(Value::Int(9)),
        )
        .unwrap();
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("layer colour", change)
            .unwrap();
        assert_eq!(s.page_content(page).unwrap().items[0].format.color, 9);

        s.set_property(
            &ids,
            layers::LAYER_KEY,
            0,
            Some(Value::Int(layers::WALLPAPER)),
        )
        .unwrap();
        h.run();
        click_page_at(&mut h, 100.0, 115.0);
        assert!(
            h.state().state.element_selection.is_empty(),
            "the background is out of reach"
        );
        assert_eq!(
            h.state().state.page_content(page).unwrap().background.len(),
            1
        );
        h.state_mut()
            .run("view.edit_background", &mut ActionContext::new());
        click_page_at(&mut h, 100.0, 115.0);
        assert_eq!(
            h.state()
                .state
                .element_selection
                .ids
                .iter()
                .copied()
                .collect::<Vec<_>>(),
            [ids[0]]
        );
    }

    #[test]
    fn layer_management_creates_describes_switches_and_deletes_layers() {
        // PDAT-017: two new layers are NEW_LAYER_1 and NEW_LAYER_2. PDAT-015: description
        // A.B gives nodes A > B. PDAT-016: a switch in the table applies at once.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        h.state_mut().run("view.layers", &mut ActionContext::new());
        h.run();
        h.get_by_label("Layer management");
        for _ in 0..2 {
            h.get_by_label("New layer").click();
            h.run();
        }
        let layers = h.state().state.layers().unwrap();
        let a = layers.by_name("NEW_LAYER_1").expect("first").id;
        let b = layers.by_name("NEW_LAYER_2").expect("second").id;

        h.get_by_label("Description NEW_LAYER_1").focus();
        h.run();
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.get_by_label("Description NEW_LAYER_1").type_text("A.B");
        h.key_press(egui::Key::Enter);
        h.run();
        let en = h.state().state.lang.clone();
        assert_eq!(
            h.state().state.layers().unwrap().get(a).unwrap().path(&en),
            ["A", "B"]
        );
        h.get_by_label("A");
        h.get_by_label("B");

        h.get_by_label("Visible NEW_LAYER_1").click_accesskit(); // beyond the visible columns
        h.run();
        assert!(!h.state().state.layers().unwrap().get(a).unwrap().visible);

        h.state_mut().state.layer_ui.selected = vec![b];
        h.get_by_label("Delete layers").click();
        h.run();
        assert!(h.state().state.layers().unwrap().get(b).is_none());
        h.state_mut().state.undo(1).unwrap();
        assert!(
            h.state().state.layers().unwrap().get(b).is_some(),
            "undoable"
        );
        assert!(
            h.state_mut()
                .state
                .delete_layers(&[seized_core::layers::GRAPHICS])
                .is_err(),
            "standard layers stay"
        );
        // Ctrl+click chooses several layers (PDAT-016).
        h.state_mut().state.layer_ui.node.clear();
        h.run();
        h.get_by_label("SEIZED100").click();
        h.run();
        h.get_by_label("SEIZED101")
            .click_modifiers(egui::Modifiers::COMMAND);
        h.run();
        assert_eq!(h.state().state.layer_ui.selected, [100, 101]);
    }

    #[test]
    fn find_reassign_export_import_and_pick_layers() {
        // PDAT-019: find lists only the layer's objects. PDAT-018: reassigning for one page
        // changes only that page's objects. PDAT-020: export, change a colour, import: the
        // colour is back. PDAT-021: Enter in the find field keeps only matching layers.
        use seized_core::layers::{self, LAYER_KEY};
        use seized_core::value::Value;
        use seized_geom::{Shape, pt};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1", "2"]);
        let pages: Vec<_> = {
            let s = &h.state().state;
            let st = &s.page_structure;
            seized_core::page::pages(&s.session().unwrap().doc, st)
                .iter()
                .map(|p| p.0.id)
                .collect()
        };
        let line = || Shape::Line {
            a: pt(10.0, 10.0),
            b: pt(30.0, 10.0),
        };
        h.state_mut().state.open_page(pages[0]);
        h.run();
        let on_first = put_shapes(&mut h, vec![line()]);
        h.state_mut().state.open_page(pages[1]);
        h.run();
        let on_second = put_shapes(&mut h, vec![line()]);
        let x = h.state_mut().state.new_layer().unwrap();
        let all: Vec<_> = on_first.iter().chain(&on_second).copied().collect();
        h.state_mut()
            .state
            .set_property(&all, LAYER_KEY, 0, Some(Value::Int(x)))
            .unwrap();

        h.state_mut().run("view.layers", &mut ActionContext::new());
        h.state_mut().state.layer_ui.selected = vec![x];
        h.run();
        // PDAT-019: the objects on X, on both pages, go to the search results, nothing else.
        h.get_by_label("Find objects").click();
        h.run();
        let mut found: Vec<_> = h.state().state.results.hits.iter().map(|h| h.id).collect();
        found.sort();
        let mut want = all.clone();
        want.sort();
        assert_eq!(found, want);
        assert!(h.state().state.results.open);
        // Only the open page.
        h.state_mut().state.results.hits.clear();
        h.state_mut().state.layer_ui.find_range = crate::layer_ui::Scope::Page;
        h.state_mut().state.find_by_layer(x).unwrap();
        let found: Vec<_> = h.state().state.results.hits.iter().map(|h| h.id).collect();
        assert_eq!(found, on_second);

        // The second page is open: reassign X to the wallpaper there only.
        let moved = h
            .state_mut()
            .state
            .reassign_layer(crate::layer_ui::Scope::Page, x, layers::WALLPAPER)
            .unwrap();
        assert_eq!(moved, 1);
        let doc = &h.state().state.session().unwrap().doc;
        let layer_of = |id| doc.get(id).unwrap().get(LAYER_KEY).cloned();
        assert_eq!(layer_of(on_first[0]), Some(Value::Int(x)));
        assert_eq!(layer_of(on_second[0]), Some(Value::Int(layers::WALLPAPER)));

        let file = tmp.path().join("P.layers.toml");
        h.state_mut().state.picker = Box::new(crate::picker::NoPicker {
            file: Some(file.clone()),
            ..Default::default()
        });
        h.get_by_label("Export…").click();
        h.run();
        assert!(file.exists());
        h.state_mut()
            .state
            .set_layer(x, seized_core::format::COLOR_KEY, Some(Value::Int(7)))
            .unwrap();
        h.get_by_label("Import…").click();
        h.run();
        assert_eq!(h.state().state.layers().unwrap().get(x).unwrap().color, 0);

        h.state_mut().state.element_selection.page = Some(pages[0]);
        h.state_mut().state.element_selection.ids = [on_first[0]].into_iter().collect();
        h.state_mut().state.dialog = Some(crate::state::Dialog::LayerPick(
            crate::layer_ui::PickDialog {
                objs: on_first.clone(),
                chosen: x,
                find: String::new(),
                filter: String::new(),
            },
        ));
        h.run();
        h.get_by_label("Find layer").focus();
        h.get_by_label("Find layer").type_text("wallpaper");
        h.key_press(egui::Key::Enter);
        h.run();
        let dialog = h.get_by_role_and_label(Role::Window, "Select layer");
        assert!(dialog.query_by_label("SEIZED100").is_none(), "filtered");
        dialog.get_by_label("SEIZED102").click();
        h.run();
        h.get_by_label("OK").click();
        h.run();
        let doc = &h.state().state.session().unwrap().doc;
        assert_eq!(
            doc.get(on_first[0]).unwrap().get(LAYER_KEY),
            Some(&Value::Int(layers::WALLPAPER))
        );
    }

    #[test]
    fn texts_are_drawn_hit_and_selected_by_their_block() {
        // T2.15: a free text is an element of class text (ADR-0007); it takes size and
        // alignment from its layer, is hit anywhere on its block and selected by a window
        // around the block.
        use seized_core::text::{self, LINE_PITCH};
        use seized_core::value::{MlText, Value};
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = h.state().state.selected_page.unwrap();
        let lang = h.state().state.lang.clone();
        let (id, change) = text::new_text(
            page,
            pt(100.0, 100.0),
            [(
                text::CONTENT_KEY,
                Value::MlText(MlText::single(lang, "Motor\nM1")),
            )],
        );
        h.state_mut()
            .state
            .project
            .as_mut()
            .unwrap()
            .session
            .commit("text", vec![change])
            .unwrap();
        h.run();
        let content = h.state().state.page_content(page).unwrap();
        let t = content.items[0].text.as_ref().unwrap();
        assert_eq!(t.lines, ["Motor", "M1"]);
        let (w, hgt) = t.extent();
        assert!((hgt - 3.5 * LINE_PITCH * 2.0).abs() < 1e-9);
        // Lower left is the default anchor: the block lies up and to the right.
        click_page_at(&mut h, 100.0 + w as f32 / 2.0, 100.0 + hgt as f32 / 2.0);
        assert_eq!(
            h.state()
                .state
                .element_selection
                .ids
                .iter()
                .copied()
                .collect::<Vec<_>>(),
            [id],
            "hit on its block"
        );
        h.key_press(egui::Key::Escape);
        h.run();
        h.state_mut().state.select_window(
            page,
            pt(95.0, 95.0),
            pt(100.0 + w + 5.0, 100.0 + hgt + 5.0),
            false,
        );
        assert_eq!(
            h.state().state.element_selection.ids.len(),
            1,
            "inside the window"
        );
    }

    #[test]
    fn a_text_is_inserted_through_its_dialog_and_placed() {
        // GED-041 acceptance: a two-line text keeps its line break. Ctrl+Enter breaks the
        // line, Enter confirms; the text then follows the cursor until a click places it.
        // A double-click on it opens its properties (GED-042).
        use seized_core::text;
        use seized_core::value::Value;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = h.state().state.selected_page.unwrap();
        h.state_mut().run("draw.text", &mut ActionContext::new());
        h.run();
        text_field(&h, "Insert text").focus();
        h.run();
        text_field(&h, "Insert text").type_text("Motor");
        // Ctrl+Enter with Ctrl already up when the frame runs, as a fast typist (or
        // xdotool) delivers it: the frame's modifier state shows no Ctrl, the key event does.
        for pressed in [true, false] {
            h.event(egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            });
        }
        h.run();
        assert!(
            h.state().state.dialog.is_some(),
            "Ctrl+Enter breaks the line"
        );
        text_field(&h, "Insert text").type_text("M1");
        h.key_press(egui::Key::Enter);
        h.run();
        assert!(h.state().state.dialog.is_none(), "Enter confirms");
        assert!(matches!(
            h.state().state.tools.active,
            crate::tools::Tool::PlaceText { .. }
        ));
        click_page_at(&mut h, 100.0, 100.0);
        let content = h.state().state.page_content(page).unwrap();
        let [item] = &content.items[..] else {
            panic!("one text: {:?}", content.items.len())
        };
        let t = item.text.as_ref().unwrap();
        assert_eq!(t.lines, ["Motor", "M1"]);
        assert!(t.at.approx_eq(seized_geom::pt(100.0, 100.0)));
        assert!(!h.state().state.tools.active.is_running(), "placed once");
        let id = item.id;

        // Double-click: the properties, on the Format tab the font size.
        let (w, hgt) = t.extent();
        let at = h
            .state()
            .state
            .canvas
            .screen_of(egui::pos2(100.0 + w as f32 / 2.0, 100.0 + hgt as f32 / 2.0));
        h.input_mut().events.push(egui::Event::PointerMoved(at));
        h.step();
        // A step is a quarter second or more: the clicks' frames are timed explicitly to
        // fall within the double-click delay.
        let t0 = h.ctx.input(|i| i.time);
        for k in 1..=2 {
            h.input_mut().time = Some(t0 + 0.1 * f64::from(k));
            for pressed in [true, false] {
                h.input_mut().events.push(egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            h.step();
        }
        h.run();
        let dialog = h.get_by_role_and_label(Role::Window, "Text properties");
        dialog.get_by_label("Format").click();
        h.run();
        h.get_by_role_and_label(Role::Window, "Text properties")
            .get_by_role_and_label(Role::SpinButton, "Font size")
            .focus();
        h.run();
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.get_by_role_and_label(Role::Window, "Text properties")
            .get_by_role_and_label(Role::SpinButton, "Font size")
            .type_text("5");
        h.key_press(egui::Key::Tab);
        h.run();
        h.get_by_role_and_label(Role::Window, "Text properties")
            .get_by_label("OK")
            .click();
        h.run();
        let doc = &h.state().state.session().unwrap().doc;
        assert_eq!(
            doc.get(id).unwrap().get(text::SIZE_KEY),
            Some(&Value::Coord(5.0))
        );

        // GED-013: the input box places a text like a click.
        let s = &mut h.state_mut().state;
        s.start_tool(crate::tools::Tool::PlaceText {
            props: vec![(text::CONTENT_KEY, Value::Text("P1".into()))],
        });
        s.input_entry(page, "40 50", false).unwrap();
        let content = s.page_content(page).unwrap();
        let placed = content
            .items
            .iter()
            .filter_map(|it| it.text.as_ref())
            .find(|t| t.lines == ["P1"])
            .expect("placed");
        assert!(placed.at.approx_eq(seized_geom::pt(40.0, 50.0)));
    }

    #[test]
    fn changing_a_font_slot_redraws_the_texts_of_that_slot() {
        // GED-053 acceptance: change Font 3 and the texts using slot 3 are drawn in the new
        // font; texts of other slots stay as they are.
        use seized_core::text;
        use seized_core::value::{MlText, Value};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = h.state().state.selected_page.unwrap();
        let lang = h.state().state.lang.clone();
        let changes = [("Slot three", 3, 100.0), ("Slot one", 1, 150.0)].map(|(t, slot, y)| {
            text::new_text(
                page,
                seized_geom::pt(100.0, y),
                [
                    (
                        text::CONTENT_KEY,
                        Value::MlText(MlText::single(lang.clone(), t)),
                    ),
                    (text::FONT_KEY, Value::Int(slot)),
                ],
            )
            .1
        });
        h.state_mut()
            .state
            .project
            .as_mut()
            .unwrap()
            .session
            .commit("texts", changes.to_vec())
            .unwrap();
        h.run();
        // The family each text was laid out in, from the frame's shapes.
        let family_of = |h: &Checked, content: &str| {
            h.output()
                .shapes
                .iter()
                .find_map(|c| match &c.shape {
                    egui::Shape::Text(t) if t.galley.job.text == content => {
                        Some(t.galley.job.sections[0].format.font_id.family.clone())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("{content} is drawn"))
        };
        assert_eq!(family_of(&h, "Slot three"), egui::FontFamily::Proportional);
        h.state_mut()
            .state
            .set_setting(text::PROJECT_FONTS[2], Value::Text("Test Mono".into()))
            .unwrap();
        h.run();
        assert_eq!(
            family_of(&h, "Slot three"),
            egui::FontFamily::Name("slot:Test Mono:00".into())
        );
        assert_eq!(family_of(&h, "Slot one"), egui::FontFamily::Proportional);
    }

    #[test]
    fn fit_texts_shrinks_texts_into_their_alignment_boxes() {
        // GED-010: the command fits the selected texts, or with none selected every text on
        // the selected pages; only eligible texts that are too large change.
        use seized_core::text;
        use seized_core::value::Value;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = h.state().state.selected_page.unwrap();
        let boxed = |content: &str, fitting: bool| {
            text::new_text(
                page,
                seized_geom::pt(100.0, 100.0),
                [
                    (text::CONTENT_KEY, Value::Text(content.into())),
                    (text::SIZE_KEY, Value::Coord(2.0)),
                    (text::BOX_ACTIVE_KEY, Value::Bool(true)),
                    (text::BOX_WIDTH_KEY, Value::Coord(12.0)),
                    (text::BOX_HEIGHT_KEY, Value::Coord(4.0)),
                    (text::WIDTH_FIXED_KEY, Value::Bool(true)),
                    (text::HEIGHT_FIXED_KEY, Value::Bool(true)),
                    (text::FITTING_KEY, Value::Bool(fitting)),
                ],
            )
        };
        let (a, ca) = boxed("Motor M1 drives the conveyor", true);
        let (b, cb) = boxed("Pump P2 feeds the tank", true);
        let (c, cc) = boxed("Not permitted to shrink", false);
        h.state_mut()
            .state
            .project
            .as_mut()
            .unwrap()
            .session
            .commit("texts", vec![ca, cb, cc])
            .unwrap();
        let size = |h: &Checked, id| {
            let doc = &h.state().state.session().unwrap().doc;
            seized_core::format::number(doc.get(id).unwrap(), text::SIZE_KEY).unwrap()
        };
        h.state_mut().state.element_selection.page = Some(page);
        h.state_mut().state.element_selection.ids = [a].into_iter().collect();
        // GED-048: texts fitted below the project's minimum font size are reported.
        h.state_mut()
            .state
            .set_setting("project.graphics.min_font_size", Value::Dec(1.9))
            .unwrap();
        h.state_mut()
            .run("edit.fit_texts", &mut ActionContext::new());
        h.run();
        assert!(size(&h, a) < 1.9, "the selected text");
        assert_eq!(
            h.state().state.status,
            "Texts fitted: 1; smaller than the minimum font size: 1"
        );
        assert_eq!(size(&h, b), 2.0, "not selected");
        h.state_mut().state.element_selection.ids.clear();
        h.state_mut()
            .run("edit.fit_texts", &mut ActionContext::new());
        h.run();
        assert!(size(&h, b) < 2.0, "every text of the selected page");
        assert_eq!(size(&h, c), 2.0, "fitting not permitted");
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        h.run();
        assert_eq!(size(&h, b), 2.0, "one undoable step");
    }

    #[test]
    fn scaling_and_rotating_a_text_changes_its_size_and_angle() {
        // GED-029: texts scale including their font size, also as a copy.
        use seized_core::text;
        use seized_core::value::Value;
        use seized_geom::{Transform, pt};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = h.state().state.selected_page.unwrap();
        let (id, change) = text::new_text(
            page,
            pt(100.0, 100.0),
            [(text::CONTENT_KEY, Value::Text("M1".into()))],
        );
        let s = &mut h.state_mut().state;
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("text", vec![change])
            .unwrap();
        s.element_selection.page = Some(page);
        s.element_selection.ids = [id].into_iter().collect();
        s.transform_elements(page, &Transform::scale(2.0, pt(0.0, 0.0)), true)
            .unwrap();
        let copy = *s.element_selection.ids.first().unwrap();
        assert_ne!(copy, id);
        s.transform_elements(page, &Transform::rotate(90.0, pt(0.0, 0.0)), false)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let num = |id, k| seized_core::format::number(doc.get(id).unwrap(), k);
        assert_eq!(
            num(copy, text::SIZE_KEY),
            Some(7.0),
            "twice the layer's 3.5 mm"
        );
        assert_eq!(num(copy, text::ANGLE_KEY), Some(90.0));
        assert_eq!(num(id, text::SIZE_KEY), None, "the original is as it was");
        assert_eq!(
            seized_core::graphics::shape_of(doc.get(copy).unwrap()),
            Some(&seized_geom::Shape::Point {
                at: Transform::rotate(90.0, pt(0.0, 0.0)).apply(pt(200.0, 200.0))
            })
        );
    }

    #[test]
    fn empty_texts_and_insertion_points_show_on_request() {
        // GED-022: "Empty texts" shows a text without content as a placeholder that can be
        // clicked; "Insertion points" (I) marks where texts are inserted.
        use seized_core::text;
        use seized_core::value::Value;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = h.state().state.selected_page.unwrap();
        let (id, change) = text::new_text(
            page,
            seized_geom::pt(100.0, 100.0),
            [(text::CONTENT_KEY, Value::Text(String::new()))],
        );
        h.state_mut()
            .state
            .project
            .as_mut()
            .unwrap()
            .session
            .commit("text", vec![change])
            .unwrap();
        h.run();
        click_page_at(&mut h, 103.0, 102.0);
        assert!(
            h.state().state.element_selection.is_empty(),
            "nothing to click"
        );
        h.state_mut()
            .run("view.empty_texts", &mut ActionContext::new());
        h.run();
        let content = h.state().state.page_content(page).unwrap();
        assert_eq!(
            content.items[0].text.as_ref().unwrap().lines,
            ["(empty text)"]
        );
        click_page_at(&mut h, 103.0, 102.0);
        assert!(h.state().state.element_selection.contains(id), "selectable");
        // A selected text shows its insertion point anyway (GED-011): deselect.
        h.key_press(egui::Key::Escape);
        h.run();

        let marker = |h: &Checked| {
            let at = h.state().state.canvas.screen_of(egui::pos2(100.0, 100.0));
            h.output().shapes.iter().any(|c| {
                matches!(&c.shape, egui::Shape::Rect(r)
                    if r.rect.center().distance(at) < 0.5 && r.fill != egui::Color32::TRANSPARENT)
            })
        };
        assert!(!marker(&h));
        h.key_press(egui::Key::I);
        h.run();
        assert!(
            h.state()
                .state
                .settings
                .bool("user.graphics.show_insertion_points")
        );
        assert!(marker(&h), "a filled square on the insertion point");
    }

    #[test]
    fn a_special_text_shows_the_page_description_and_follows_it() {
        // GED-009: a special text shows a page property and updates automatically.
        use seized_core::value::{MlText, Value};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = h.state().state.selected_page.unwrap();
        let lang = h.state().state.lang.clone();
        h.state_mut()
            .state
            .set_property(
                &[page],
                "page_description",
                0,
                Some(Value::MlText(MlText::single(lang.clone(), "Motor M1"))),
            )
            .unwrap();
        h.state_mut()
            .run("draw.special_text", &mut ActionContext::new());
        h.run();
        let dialog = h.get_by_role_and_label(Role::Window, "Insert special text");
        dialog.get_by_label("Find property").focus();
        h.run();
        h.get_by_label("Find property")
            .type_text("Page description");
        h.run();
        h.get_by_role_and_label(Role::Window, "Insert special text")
            .get_by_label("Page description")
            .click();
        h.run();
        h.get_by_role_and_label(Role::Window, "Insert special text")
            .get_by_label("OK")
            .click();
        h.run();
        click_page_at(&mut h, 100.0, 100.0);
        let lines = |h: &Checked| {
            let content = h.state().state.page_content(page).unwrap();
            content.items[0].text.as_ref().unwrap().lines.clone()
        };
        assert_eq!(lines(&h), ["Motor M1"]);
        h.state_mut()
            .state
            .set_property(
                &[page],
                "page_description",
                0,
                Some(Value::MlText(MlText::single(lang.clone(), "Pump P2"))),
            )
            .unwrap();
        h.run();
        assert_eq!(lines(&h), ["Pump P2"], "follows the page");
        let id = h.state().state.page_content(page).unwrap().items[0].id;
        let doc = &h.state().state.session().unwrap().doc;
        assert_eq!(
            seized_core::layers::Layers::of(doc)
                .of_element(doc.get(id).unwrap())
                .id,
            seized_core::layers::SPECIAL_PAGE
        );
    }

    #[test]
    fn an_at_font_at_minus_90_degrees_stands_east_asian_characters_upright() {
        // GED-009 acceptance (display): Chinese text in an "@" font at -90 degrees reads top
        // to bottom with its characters upright; Latin letters turn with the line.
        use seized_core::text;
        use seized_core::value::Value;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        // The test fonts have no Chinese glyphs: boxes stand in, the layout is the point.
        h.ctx
            .set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = h.state().state.selected_page.unwrap();
        h.state_mut()
            .state
            .set_setting(text::PROJECT_FONTS[1], Value::Text("@Test Sans".into()))
            .unwrap();
        let (_, change) = text::new_text(
            page,
            seized_geom::pt(100.0, 150.0),
            [
                // "电机M", escaped: the bundled-font check scans literals for UI text.
                (text::CONTENT_KEY, Value::Text("\u{7535}\u{673a}M".into())),
                (text::FONT_KEY, Value::Int(2)),
                (text::ANGLE_KEY, Value::Dec(-90.0)),
            ],
        );
        h.state_mut()
            .state
            .project
            .as_mut()
            .unwrap()
            .session
            .commit("text", vec![change])
            .unwrap();
        h.run();
        let glyphs: Vec<(String, f32, egui::Pos2)> = h
            .output()
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t)
                    if ["\u{7535}", "\u{673a}", "M"].contains(&t.galley.job.text.as_str()) =>
                {
                    Some((t.galley.job.text.clone(), t.angle, t.pos))
                }
                _ => None,
            })
            .collect();
        let [(a, angle_a, pos_a), (b, angle_b, pos_b), (m, angle_m, _)] = &glyphs[..] else {
            panic!("one shape a character: {glyphs:?}")
        };
        assert_eq!(
            (a.as_str(), b.as_str(), m.as_str()),
            ("\u{7535}", "\u{673a}", "M")
        );
        assert!(angle_a.abs() < 1e-6 && angle_b.abs() < 1e-6, "upright");
        assert!(
            (angle_m - std::f32::consts::FRAC_PI_2).abs() < 1e-6,
            "Latin turns with the line"
        );
        assert!(pos_b.y > pos_a.y + 1.0, "top to bottom");
        assert!((pos_b.x - pos_a.x).abs() < 0.5, "in one column");
    }

    #[test]
    fn the_text_field_offers_special_characters_at_the_cursor() {
        // GED-041: the text field's context menu inserts special characters; every one of
        // them renders in the bundled fonts (the harness panics on a missing glyph).
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        h.state_mut().run("draw.text", &mut ActionContext::new());
        h.run();
        text_field(&h, "Insert text").type_text("90");
        h.run();
        text_field(&h, "Insert text").click_secondary();
        h.run();
        h.get_by_label("Special characters").hover();
        h.run();
        h.get_by_label("°").click();
        h.run();
        text_field(&h, "Insert text").type_text("C");
        h.run();
        let Some(crate::state::Dialog::Text(d)) = &h.state().state.dialog else {
            panic!("the dialog stays open")
        };
        assert_eq!(d.content.get_exact(&d.lang), Some("90°C"));
    }

    #[test]
    fn multi_line_input_edits_a_field_in_a_dialog() {
        // UI-032: Multi-line input opens the field's text in a dialog; Ctrl+Enter breaks the
        // line, Enter takes the text into the field.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        h.state_mut().run("draw.text", &mut ActionContext::new());
        h.run();
        text_field(&h, "Insert text").type_text("Main");
        h.run();
        text_field(&h, "Insert text").click_secondary();
        h.run();
        h.get_by_label("Multi-line input…").click();
        h.run_steps(3);
        let typed = |h: &mut Checked, t: &str| {
            h.input_mut().events.push(egui::Event::Text(t.into()));
            h.run();
        };
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::End);
        h.run();
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Enter);
        h.run();
        typed(&mut h, "supply");
        h.key_press(egui::Key::Enter);
        h.run_steps(3);
        let Some(crate::state::Dialog::Text(d)) = &h.state().state.dialog else {
            panic!("the dialog stays open")
        };
        assert_eq!(d.content.get_exact(&d.lang), Some("Main\nsupply"));
    }

    #[test]
    fn text_boxes_take_the_projects_size() {
        // GED-048, GED-055: with a project text box size, boxes have that size about their
        // text; without one they fit the text.
        use seized_core::format::Choice;
        use seized_core::layers::TextBox;
        use seized_core::text;
        use seized_core::value::Value;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = h.state().state.selected_page.unwrap();
        let (_, change) = text::new_text(
            page,
            seized_geom::pt(100.0, 100.0),
            [
                (text::CONTENT_KEY, Value::Text("M1".into())),
                (text::TEXT_BOX_KEY, Value::Int(TextBox::Rectangle.code())),
            ],
        );
        h.state_mut()
            .state
            .project
            .as_mut()
            .unwrap()
            .session
            .commit("text", vec![change])
            .unwrap();
        let box_width = |h: &mut Checked| {
            h.run();
            let zoom = h.state().state.canvas.zoom;
            // The narrowest closed rectangle: the plot frame's borders are rectangles too.
            h.output()
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Path(p) if p.closed && p.points.len() == 4 => {
                        let xs = p.points.iter().map(|q| q.x);
                        let (lo, hi) =
                            xs.fold((f32::MAX, f32::MIN), |(a, b), x| (a.min(x), b.max(x)));
                        Some((hi - lo) / zoom)
                    }
                    _ => None,
                })
                .min_by(f32::total_cmp)
                .expect("the text box is drawn")
        };
        let fitted = box_width(&mut h);
        assert!(fitted < 10.0, "fits the text: {fitted}");
        h.state_mut()
            .state
            .set_setting("project.graphics.text_box_width", Value::Dec(30.0))
            .unwrap();
        let sized = box_width(&mut h);
        assert!((sized - 30.0).abs() < 0.1, "the project's width: {sized}");
    }

    #[test]
    fn a_docked_text_moves_with_its_main_text_and_returns_when_undocked() {
        // GED-031 acceptance: dock text B to A, move A and B follows; undock and B returns.
        use seized_core::text;
        use seized_core::value::Value;
        use seized_geom::{Transform, pt};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = h.state().state.selected_page.unwrap();
        let (a, ca) = text::new_text(
            page,
            pt(100.0, 100.0),
            [(text::CONTENT_KEY, Value::Text("Motor".into()))],
        );
        let (b, cb) = text::new_text(
            page,
            pt(100.0, 90.0),
            [(text::CONTENT_KEY, Value::Text("M1".into()))],
        );
        h.state_mut()
            .state
            .project
            .as_mut()
            .unwrap()
            .session
            .commit("texts", vec![ca, cb])
            .unwrap();
        let at = |h: &Checked, id| {
            let content = h.state().state.page_content(page).unwrap();
            let it = content.items.iter().find(|it| it.id == id).unwrap();
            it.text.as_ref().unwrap().at
        };
        h.state_mut()
            .run("edit.dock_text", &mut ActionContext::new());
        h.run();
        click_page_at(&mut h, 101.0, 92.0); // B
        click_page_at(&mut h, 102.0, 102.0); // A, the main text
        assert!(!h.state().state.tools.active.is_running(), "docked");
        assert!(at(&h, b).approx_eq(pt(100.0, 90.0)), "docked where it was");

        let s = &mut h.state_mut().state;
        s.element_selection.page = Some(page);
        s.element_selection.ids = [a].into_iter().collect();
        s.transform_elements(page, &Transform::translate(pt(20.0, 5.0)), false)
            .unwrap();
        assert!(at(&h, b).approx_eq(pt(120.0, 95.0)), "follows A");
        // Turned with A.
        let s = &mut h.state_mut().state;
        s.transform_elements(page, &Transform::rotate(90.0, pt(120.0, 105.0)), false)
            .unwrap();
        let content = h.state().state.page_content(page).unwrap();
        let docked = content.items.iter().find(|it| it.id == b).unwrap();
        assert_eq!(docked.text.as_ref().unwrap().angle, 90.0, "takes A's angle");

        let s = &mut h.state_mut().state;
        s.element_selection.ids = [b].into_iter().collect();
        h.state_mut()
            .run("edit.undock_text", &mut ActionContext::new());
        h.run();
        assert!(at(&h, b).approx_eq(pt(100.0, 90.0)), "back where it was");
    }

    #[test]
    fn undocked_editors_main_working_window_and_their_ribbon() {
        // UI-016 acceptance: designate editor B as main working window; a page opened with
        // "Open in new window" appears in B. UI-008: an undocked editor shows its own ribbon
        // of editor commands. GED-001 acceptance with two editors: a line started in the
        // undocked one resumes after a window zoom. UI-017: Dock puts the page back.
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1", "2", "3"]);
        let ids: Vec<_> = h
            .state()
            .state
            .session()
            .unwrap()
            .doc
            .of_class(seized_core::props::class::PAGE)
            .map(|o| o.id)
            .collect();
        let (p1, p2, p3) = (ids[0], ids[1], ids[2]);
        let s = &mut h.state_mut().state;
        s.open_page(p1);
        s.open_in_new_window(p2);
        let surface = |s: &AppState, p| s.dock.find_tab(&Tab::Page(p)).unwrap().surface;
        let b = surface(s, p2);
        assert!(!b.is_main(), "an undocked editor");
        assert!(surface(s, p1).is_main(), "the first stays docked");
        h.run();
        h.run();
        // Its own ribbon: the main one shows Home, so Line is the undocked editor's (in its
        // Graphics group, or that group's list when the window is too narrow for it).
        if h.query_by_label("Line").is_none() {
            h.get_by_role_and_label(Role::Button, "Graphics ⏷").click();
            h.run();
        }
        h.get_by_label_contains("Line").click();
        h.run();
        assert!(matches!(
            h.state().state.tools.active,
            crate::tools::Tool::Line { start: None }
        ));
        // A line in the undocked editor, a window zoom, and the line goes on.
        h.state_mut().state.focus_page(p2);
        h.run();
        h.run();
        click_page_at(&mut h, 100.0, 100.0);
        h.state_mut()
            .run("view.zoom_window", &mut ActionContext::new());
        click_page_at(&mut h, 80.0, 80.0);
        click_page_at(&mut h, 140.0, 120.0);
        h.run();
        assert!(
            matches!(h.state().state.tools.active, crate::tools::Tool::Line { start: Some(a) } if a.approx_eq(pt(100.0, 100.0))),
            "{:?}",
            h.state().state.tools.active
        );
        h.key_press(egui::Key::Escape);
        h.key_press(egui::Key::Escape);

        let s = &mut h.state_mut().state;
        s.main_window = Some(b);
        s.open_in_new_window(p3);
        assert_eq!(surface(s, p3), b, "into the main working window");
        s.dock_request = Some(Tab::Page(p3));
        h.run();
        assert!(surface(&h.state().state, p3).is_main(), "docked again");
    }

    #[test]
    fn docked_panels_see_and_change_the_open_pages() {
        // The dock is drawn from a layout taken out of the state, so a panel drawn inside it
        // must still learn which pages are open (the docked insert center offers symbols)
        // and must be able to open one (Enter on a page in the navigator).
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1", "2"]);
        let s = &mut h.state_mut().state;
        let pages = s.open_pages();
        assert_eq!(pages.len(), 2, "both pages open as they are created");
        s.dock_request = Some(Tab::InsertCenter);
        h.run();
        h.run();
        assert!(
            h.query_by_label("Open a project page to insert symbols")
                .is_none(),
            "the docked insert center knows a page is open"
        );

        let s = &mut h.state_mut().state;
        crate::dock::prune_pages(&mut s.dock, |id| id == pages[1]);
        s.focus_page(pages[0]);
        h.run();
        assert_eq!(h.state().state.open_pages(), vec![pages[1]]);
        h.key_press(egui::Key::Enter);
        h.run();
        let open = h.state().state.open_pages();
        assert!(
            open.contains(&pages[0]),
            "Enter in the navigator opens the page"
        );
        assert!(open.contains(&pages[1]), "and the other tab stays");
    }

    #[test]
    fn a_panel_flies_out_at_a_margin_and_docks_again() {
        // UI-017: pinned to the right margin, the navigator hides behind a tab; pointing at
        // it shows the panel, leaving hides it, Dock restores it; the arrangement is kept.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        h.state_mut().state.flyout_request = Some((Tab::Pages, crate::dock::Side::Right));
        h.run_steps(8);
        let s = &h.state().state;
        assert!(!crate::dock::contains(&s.dock, Tab::Pages));
        assert_eq!(
            s.settings.text("user.workspace.flyouts"),
            "pages:right",
            "kept"
        );
        assert!(h.query_by_label("Page types").is_none(), "hidden");
        h.get_by_label("Pages").hover();
        h.run();
        assert_eq!(h.state().state.flyout_open, Some(Tab::Pages));
        h.get_by_label("Page types");
        h.event(egui::Event::PointerMoved(egui::pos2(500.0, 500.0)));
        h.run();
        assert_eq!(h.state().state.flyout_open, None, "leaving hides it");
        h.get_by_label("Pages").hover();
        h.run();
        h.get_by_label("Dock").click();
        h.run();
        let s = &h.state().state;
        assert!(crate::dock::contains(&s.dock, Tab::Pages) && s.flyouts.is_empty());
    }

    #[test]
    fn several_clipboards_texts_for_other_programs_and_table_cells() {
        // GED-024: with multiple clipboards, copy asks for a description and paste offers a
        // choice; page list cells go as HTML with their column headers. GED-009: texts go to
        // other programs as text, and text from them comes back as a text.
        use seized_core::value::{MlText, Value};
        use seized_geom::{Shape, pt};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1", "2"]);
        let page = h.state().state.selected_page.unwrap();
        let system = std::rc::Rc::new(crate::clipboard::testing::Recording::default());
        h.state_mut().state.system_clipboard = system.clone();
        h.state_mut()
            .state
            .set_setting(crate::clipboard::MULTIPLE_SETTING, Value::Bool(true))
            .unwrap();
        let ids = put_shapes(
            &mut h,
            vec![
                Shape::rect(pt(10.0, 10.0), pt(20.0, 20.0)),
                Shape::Circle {
                    center: pt(50.0, 50.0),
                    radius: 5.0,
                },
            ],
        );
        h.run();
        for (id, name) in [(ids[0], "square"), (ids[1], "round")] {
            let s = &mut h.state_mut().state;
            s.element_selection.page = Some(page);
            s.element_selection.ids = [id].into_iter().collect();
            s.canvas.has_keys = true;
            h.state_mut().run("edit.copy", &mut ActionContext::new());
            h.run();
            h.get_by_role_and_label(Role::TextInput, "Description")
                .type_text(name);
            h.run();
            h.get_by_label("OK").click();
            h.run();
        }
        assert_eq!(h.state().state.clipboards.list().len(), 2, "both kept");
        h.state_mut().run("edit.paste", &mut ActionContext::new());
        h.run();
        h.get_by_label("square").click();
        h.run();
        h.get_by_role_and_label(Role::Window, "Paste")
            .get_by_role_and_label(Role::Button, "Paste")
            .click();
        h.run();
        let s = &mut h.state_mut().state;
        assert!(matches!(s.tools.active, crate::tools::Tool::Place { .. }));
        s.pick_point(page, pt(110.0, 110.0), false).unwrap();
        let shapes = shapes_on(&h, page);
        assert!(
            shapes.contains(&Shape::rect(pt(110.0, 110.0), pt(120.0, 120.0))),
            "the square, not the circle: {shapes:?}"
        );

        // A two-line text copied goes to other programs as text.
        let lang = h.state().state.lang.clone();
        let (text_id, change) = seized_core::text::new_text(
            page,
            pt(100.0, 30.0),
            [(
                seized_core::text::CONTENT_KEY,
                Value::MlText(MlText::single(lang.clone(), "Motor\nM1")),
            )],
        );
        let s = &mut h.state_mut().state;
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("t", vec![change])
            .unwrap();
        s.set_setting(crate::clipboard::MULTIPLE_SETTING, Value::Bool(false))
            .unwrap();
        s.element_selection.ids = [text_id].into_iter().collect();
        s.copy_elements(false).unwrap();
        assert_eq!(system.text.borrow().as_deref(), Some("Motor\nM1"));
        // Text from another program comes back as a text, its lines kept.
        h.run();
        h.event(egui::Event::Paste("Pump\r\nP1".into()));
        h.run();
        let crate::tools::Tool::PlaceText { props } = &h.state().state.tools.active else {
            panic!("{:?}", h.state().state.tools.active)
        };
        assert_eq!(props[0].1, Value::MlText(MlText::single(lang, "Pump\nP1")));
        h.key_press(egui::Key::Escape);
        h.run();

        // A copied drawing holds no text, yet takes the system clipboard over: Ctrl+V pastes
        // it and not what the other program copied before.
        let s = &mut h.state_mut().state;
        s.element_selection.ids = [ids[1]].into_iter().collect();
        s.copy_elements(false).unwrap();
        let own = system.text.borrow().clone().unwrap();
        assert!(!own.is_empty() && own != "Motor\nM1", "{own}");
        h.run();
        h.event(egui::Event::Paste(own));
        h.run();
        let tool = &h.state().state.tools.active;
        assert!(matches!(tool, crate::tools::Tool::Place { .. }), "{tool:?}");
        h.key_press(egui::Key::Escape);
        h.run();
        // So do copied pages.
        h.state_mut().state.copy_pages(false).unwrap();
        let names = system.text.borrow().clone().unwrap();
        assert!(names.ends_with('1') || names.ends_with('2'), "{names}");

        // The page list's cells, with their headers in HTML only.
        let s = &mut h.state_mut().state;
        s.canvas.has_keys = false;
        s.nav.mode.list = true;
        let table = s.page_list_table();
        h.run();
        crate::table::activate(&h.ctx, &table, 0);
        h.run();
        h.event(egui::Event::Copy);
        h.run();
        let html = system.html.borrow().clone().expect("cells copied");
        assert!(html.starts_with("<table><tr><th>"), "{html}");
        let text = system.text.borrow().clone().unwrap();
        assert!(
            !text.contains("<"),
            "plain text without the headers: {text}"
        );
    }

    /// Whether the last frame filled a rectangle with `color`.
    fn painted(h: &Checked, color: egui::Color32) -> bool {
        h.output().shapes.iter().any(|c| match &c.shape {
            egui::epaint::Shape::Rect(r) => r.fill == color,
            _ => false,
        })
    }

    #[test]
    fn project_groups_colour_their_projects_and_have_navigators() {
        // UI-046 acceptance: define group 3 in red, assign the project: its node shows a red
        // edge. The group's additional navigator opens under View and shows its projects.
        use seized_core::project_groups::{Navigator, NavigatorType, ProjectGroups};
        use seized_core::value::Value;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let red = crate::color_ui::color32(1, seized_core::color::Background::White);
        // In the settings: group 3's colour activated from its row.
        let s = &mut h.state_mut().state;
        s.settings_ui.open = true;
        s.settings_ui.page = "User/Display/Project groups".into();
        h.run();
        h.get_by_label("Colour 3 1").click();
        h.run();
        h.get_by_label("Colour activated 3").click();
        h.run();
        let g = h.state().state.project_groups();
        assert!(g.groups[2].colored && g.groups[2].color == 1, "{g:?}");
        h.state_mut().state.settings_ui.open = false;
        h.run();
        assert!(!painted(&h, red), "no group yet");
        let s = &mut h.state_mut().state;
        s.set_setting(seized_core::project_groups::PROJECT_SETTING, Value::Int(3))
            .unwrap();
        h.run();
        assert!(painted(&h, red), "the red edge");

        // An additional navigator for group 3.
        let mut g: ProjectGroups = h.state().state.project_groups();
        g.navigators.push(Navigator {
            kind: NavigatorType::Pages,
            group: 3,
        });
        let s = &mut h.state_mut().state;
        s.set_setting(
            seized_core::project_groups::SETTING,
            Value::Text(g.to_text()),
        )
        .unwrap();
        h.state_mut()
            .run("view.further_navigators", &mut ActionContext::new());
        h.run();
        assert!(crate::dock::contains(
            &h.state().state.dock,
            Tab::Navigator(0)
        ));
        assert!(
            h.query_by_label("No open project belongs to this group.")
                .is_none(),
            "its project is shown"
        );
        h.state_mut()
            .state
            .set_setting(seized_core::project_groups::PROJECT_SETTING, Value::Int(4))
            .unwrap();
        h.run();
        h.get_by_label("No open project belongs to this group.");
        h.state_mut()
            .run("view.further_navigators", &mut ActionContext::new());
        h.run();
        assert!(
            !crate::dock::contains(&h.state().state.dock, Tab::Navigator(0)),
            "closed again"
        );
    }

    #[test]
    fn a_structure_routing_point_shows_its_connected_structures_tab() {
        // CAB-042 acceptance: a structure routing point's dialog shows the Connected
        // structures tab beside the Routing point tab; an ordinary one does not.
        use seized_core::topology as tp;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        let st = &mut h.state_mut().state;
        st.create_project(tmp.path(), "P").unwrap();
        let page = st
            .create_page("1", seized_core::PageType::Topology, "", "", "")
            .unwrap();
        st.open_page(page);
        let c = st.completion();
        let mut ids = Vec::new();
        for (x, structure) in [(20.0, true), (60.0, false)] {
            let doc = &st.session().unwrap().doc;
            let (id, ch) = tp::new_routing_point(
                doc,
                page,
                seized_geom::Point::new(x, 200.0),
                structure,
                &[],
                &c,
            )
            .unwrap();
            st.commit_on_page(page, "rp".into(), ch).unwrap();
            ids.push(id);
        }
        st.open_component(ids[0]);
        h.run();
        h.get_by_label("Routing point");
        h.get_by_label("Connected structures").click();
        h.run();
        h.get_by_label("Topology functions of this structure");
        h.state_mut().state.dialog = None;
        h.state_mut().state.open_component(ids[1]);
        h.run();
        h.get_by_label("Routing point");
        assert!(h.query_by_label("Connected structures").is_none());
    }

    #[test]
    fn the_project_symbol_libraries_are_edited_in_their_dialog() {
        // MD-013: a new project holds the delivered libraries (the starter and the special
        // library, CON-002); a preceding sign changes in the dialog as one undo step; a
        // library is removed and added again from the folder.
        use seized_core::project_symbols::libraries;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        h.state_mut().state.create_project(tmp.path(), "P").unwrap();
        let rows = |h: &Checked| libraries(&h.state().state.session().unwrap().doc);
        let names = |h: &Checked| rows(h).into_iter().map(|l| l.name).collect::<Vec<_>>();
        let special = seized_core::connection_symbol::library().symbols.len();
        assert_eq!(names(&h), ["IEC_Symbol", "IEC_single_line", "Special"]);
        assert_eq!(rows(&h)[0].prefix, "I");

        h.state_mut()
            .run("master.symbol_libraries", &mut ActionContext::new());
        h.run();
        assert!(
            tmp.path()
                .join("symbols/IEC_Symbol.sschsym/1.toml")
                .exists()
        );
        let win = h.get_by_role_and_label(Role::Window, "Symbol libraries");
        win.get_by_value("IEC_Symbol");
        // The first row's: IEC_Symbol.
        let sign = || (Role::TextInput, "Preceding sign");
        h.get_all_by_role_and_label(sign().0, sign().1)
            .next()
            .unwrap()
            .focus();
        h.key_press(egui::Key::Backspace);
        h.get_all_by_role_and_label(sign().0, sign().1)
            .next()
            .unwrap()
            .type_text("E");
        h.run();
        h.get_by_label("OK").click();
        h.run();
        assert!(h.state().state.dialog.is_none());
        assert_eq!(rows(&h)[0].prefix, "E");
        h.state_mut().state.undo(1).unwrap();
        assert_eq!(rows(&h)[0].prefix, "I");

        // Delete the row, OK: the library and its copies go.
        h.state_mut()
            .run("master.symbol_libraries", &mut ActionContext::new());
        h.run();
        let win = h.get_by_role_and_label(Role::Window, "Symbol libraries");
        win.get_by_label("1").click();
        h.run();
        let win = h.get_by_role_and_label(Role::Window, "Symbol libraries");
        win.get_by_label("Delete").click();
        h.run();
        h.get_by_label("OK").click();
        h.run();
        assert_eq!(names(&h), ["IEC_single_line", "Special"]);
        let doc = &h.state().state.session().unwrap().doc;
        let single_line = seized_core::symbol_starter::single_line_library()
            .symbols
            .len();
        assert_eq!(doc.of_class("symbol").count(), single_line + special);

        // Add it again from the folder.
        h.state_mut()
            .run("master.symbol_libraries", &mut ActionContext::new());
        h.run();
        h.get_by_role_and_label(Role::ComboBox, "Add symbol library…")
            .click();
        h.run();
        h.get_by_label("IEC_Symbol").click();
        h.run();
        h.get_by_label("OK").click();
        h.run();
        assert_eq!(rows(&h)[0].name, "IEC_Symbol");
        let doc = &h.state().state.session().unwrap().doc;
        assert_eq!(
            doc.of_class("symbol").count(),
            seized_core::symbol_starter::library().symbols.len()
                + seized_core::symbol_starter::single_line_library()
                    .symbols
                    .len()
                + special
        );
    }

    #[test]
    fn the_function_definitions_dialog_finds_and_shows_definitions() {
        // FUN-012 acceptance: searching "NO" narrows the tree; selecting a definition fills
        // both tabs. Clearing the field restores the tree.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        h.state_mut()
            .run("master.function_definitions", &mut ActionContext::new());
        h.run();
        let dialog = || (Role::Window, "Function definitions");
        let win = h.get_by_role_and_label(dialog().0, dialog().1);
        win.get_by_label("General");
        win.get_by_label("Fluid power");
        assert!(
            win.query_by_label("NO contact, general").is_none(),
            "closed"
        );

        h.get_by_role_and_label(Role::TextInput, "Find").focus();
        h.get_by_role_and_label(Role::TextInput, "Find")
            .type_text("NO contact, general");
        h.run();
        let win = h.get_by_role_and_label(dialog().0, dialog().1);
        assert!(win.query_by_label("General").is_none(), "filtered out");
        assert!(win.query_by_label("Fluid power").is_none());
        win.get_by_label("NO contact, general").click();
        h.run();
        h.run();
        let win = h.get_by_role_and_label(dialog().0, dialog().1);
        win.get_by_label("Contact (contact image)");
        win.get_by_role_and_label(Role::CheckBox, "Main function");
        win.get_by_label("Connection point data").click();
        h.run();
        let win = h.get_by_role_and_label(dialog().0, dialog().1);
        win.get_by_label("Potential type");
        win.get_by_label("13");
        win.get_by_label("14");
        assert!(win.query_by_label("Symbol connection point").is_none());

        // Clearing the field brings the whole tree back, as it was before the search.
        h.get_by_role_and_label(Role::TextInput, "Find").focus();
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.key_press(egui::Key::Backspace);
        h.run();
        let win = h.get_by_role_and_label(dialog().0, dialog().1);
        win.get_by_label("General");
        assert!(
            win.query_by_label("Coils, contacts, and protective circuits")
                .is_none(),
            "the tree is collapsed again"
        );
        win.get_by_label("Potential type");
        win.get_by_label("Close").click();
        h.run();
        assert!(h.state().state.dialog.is_none());
    }

    #[test]
    fn a_text_is_edited_in_place_with_f2_and_enter() {
        // GED-070 acceptance (for a free text; device tags come with Phase 3): select the
        // text, F2, type, Enter: the text changes without a dialog. Esc discards; in direct
        // editing mode a double-click edits in place; special texts cannot be edited so.
        use seized_core::text;
        use seized_core::value::{MlText, Value};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = h.state().state.selected_page.unwrap();
        let lang = h.state().state.lang.clone();
        let (id, change) = text::new_text(
            page,
            seized_geom::pt(100.0, 100.0),
            [(
                text::CONTENT_KEY,
                Value::MlText(MlText::single(lang.clone(), "-M1")),
            )],
        );
        h.state_mut()
            .state
            .project
            .as_mut()
            .unwrap()
            .session
            .commit("text", vec![change])
            .unwrap();
        let content = |h: &Checked| {
            let doc = &h.state().state.session().unwrap().doc;
            match doc.get(id).unwrap().get(text::CONTENT_KEY) {
                Some(Value::MlText(ml)) => text::in_language(ml, &lang),
                other => panic!("{other:?}"),
            }
        };
        h.run();
        click_page_at(&mut h, 102.0, 102.0);
        h.key_press(egui::Key::F2);
        h.run();
        assert!(h.state().state.direct_edit.is_some(), "the frame opens");
        assert!(h.state().state.dialog.is_none(), "no dialog");
        // UI-012: the direct-editing marker; UI-013: the language the text is entered in.
        h.get_by_label("Text being edited in place");
        h.get_by_label(&format!("Logic [{lang}]"));
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.event(egui::Event::Text("-M2".into()));
        h.key_press(egui::Key::Enter);
        h.run();
        assert!(h.state().state.direct_edit.is_none(), "Enter closes");
        assert_eq!(content(&h), "-M2");
        assert!(
            !h.state().state.tools.active.is_running(),
            "Enter is the frame's: no point editing starts"
        );
        assert!(
            h.state().state.element_selection.contains(id),
            "still selected"
        );

        h.key_press(egui::Key::F2);
        h.run();
        h.event(egui::Event::Text("X".into()));
        h.key_press(egui::Key::Escape);
        h.run();
        assert!(h.state().state.direct_edit.is_none(), "Esc closes");
        assert_eq!(content(&h), "-M2", "and discards");
        assert!(
            h.state().state.element_selection.contains(id),
            "the selection stays"
        );

        // A slow second click on the selected text opens the frame.
        click_page_at(&mut h, 102.0, 102.0);
        for _ in 0..4 {
            h.step();
        }
        h.run();
        assert!(h.state().state.direct_edit.is_some(), "slow click");
        h.key_press(egui::Key::Escape);
        h.run();

        // Direct editing mode: a double-click edits in place, not in the dialog.
        h.state_mut()
            .run("edit.direct_editing", &mut ActionContext::new());
        h.state_mut().state.element_selection.clear();
        h.run();
        let at = h.state().state.canvas.screen_of(egui::pos2(102.0, 102.0));
        h.event(egui::Event::PointerMoved(at));
        let t0 = h.ctx.input(|i| i.time);
        for k in 1..=2 {
            h.input_mut().time = Some(t0 + 0.1 * f64::from(k));
            for pressed in [true, false] {
                h.input_mut().events.push(egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            h.step();
        }
        h.run();
        assert!(h.state().state.dialog.is_none());
        assert!(h.state().state.direct_edit.is_some(), "in place");
        h.key_press(egui::Key::Escape);
        h.run();

        // Special texts show a property: not edited in place.
        let (special, change) = text::new_text(
            page,
            seized_geom::pt(50.0, 50.0),
            [(
                text::SPECIAL_KEY,
                Value::Text(text::Special::Page("page_description".into()).encode()),
            )],
        );
        let s = &mut h.state_mut().state;
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("special", vec![change])
            .unwrap();
        assert!(!s.start_direct_edit(special, None));
    }

    #[test]
    fn excluding_a_translated_text_from_translation_removes_its_translations() {
        // GED-042 acceptance: tick "Do not translate automatically" on a translated text;
        // after Yes the translations are gone and the text is language-neutral.
        use seized_core::text;
        use seized_core::value::{Lang, MlText, Value};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = h.state().state.selected_page.unwrap();
        let lang = h.state().state.lang.clone();
        let mut ml = MlText::single(lang, "Motor");
        ml.set(Lang::new("xx"), "Moteur");
        let (id, change) = text::new_text(
            page,
            seized_geom::pt(100.0, 100.0),
            [(text::CONTENT_KEY, Value::MlText(ml))],
        );
        h.state_mut()
            .state
            .project
            .as_mut()
            .unwrap()
            .session
            .commit("text", vec![change])
            .unwrap();
        h.state_mut().state.open_text(id);
        h.run();
        h.get_by_label("Do not translate automatically").click();
        h.run();
        h.get_by_role_and_label(Role::Window, "Text properties")
            .get_by_label("OK")
            .click();
        h.run();
        h.get_by_label("Yes").click();
        h.run();
        assert!(h.state().state.dialog.is_none());
        let doc = &h.state().state.session().unwrap().doc;
        let o = doc.get(id).unwrap();
        assert_eq!(
            o.get(text::CONTENT_KEY),
            Some(&Value::MlText(MlText::single(Lang::new(""), "Motor")))
        );
        assert_eq!(o.get(text::NO_TRANSLATE_KEY), Some(&Value::Bool(true)));
    }

    /// The text field of the text dialog titled `title`.
    fn text_field<'a>(h: &'a Checked, title: &'a str) -> egui_kittest::Node<'a> {
        h.get_by_role_and_label(Role::Window, title)
            .get_by_role_and_label(Role::MultilineTextInput, "Text")
    }

    /// Right-clicks the page at (`x`, `y`) mm: the editor's pop-up menu.
    fn right_click_page_at(h: &mut Checked, x: f32, y: f32) {
        let p = h.state().state.canvas.screen_of(egui::pos2(x, y));
        h.event(egui::Event::PointerMoved(p));
        h.step();
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton {
                pos: p,
                button: egui::PointerButton::Secondary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            h.step();
        }
        h.run();
    }

    #[test]
    fn tangential_and_perpendicular_construction() {
        // GED-035 acceptance: a line drawn tangential to a circle touches it at one point.
        // A circle's radius through tangent touches a line; a perpendicular line starts at
        // the foot on its target.
        use seized_geom::{Shape, pt};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = h.state().state.selected_page.unwrap();
        put_shapes(
            &mut h,
            vec![
                Shape::Circle {
                    center: pt(100.0, 100.0),
                    radius: 20.0,
                },
                Shape::Line {
                    a: pt(200.0, 60.0),
                    b: pt(300.0, 60.0),
                },
            ],
        );
        h.state_mut().run("draw.line", &mut ActionContext::new());
        right_click_page_at(&mut h, 180.0, 180.0);
        h.get_by_label("Tangential").click();
        h.run();
        h.get_by_label("Pick the element to construct from");
        click_page_at(&mut h, 120.0, 100.0); // on the circle
        click_page_at(&mut h, 160.0, 140.0); // the end
        let Shape::Line { a, b } = shapes_on(&h, page)[2] else {
            panic!("{:?}", shapes_on(&h, page))
        };
        assert!(
            (a.distance(pt(100.0, 100.0)) - 20.0).abs() < 1e-9,
            "starts on the circle"
        );
        assert!(b.approx_eq(pt(160.0, 140.0)));
        assert!(
            (a - pt(100.0, 100.0)).dot(b - a).abs() < 1e-9,
            "the radius is perpendicular to the line: it touches at one point"
        );

        h.key_press(egui::Key::Escape);
        h.run();
        h.state_mut().run("draw.circle", &mut ActionContext::new());
        click_page_at(&mut h, 240.0, 100.0); // the centre
        right_click_page_at(&mut h, 250.0, 100.0);
        h.get_by_label("Tangential").click();
        h.run();
        click_page_at(&mut h, 250.0, 60.0); // the line
        click_page_at(&mut h, 240.0, 64.0); // near where the circle touches it
        assert_eq!(
            shapes_on(&h, page)[3],
            Shape::Circle {
                center: pt(240.0, 100.0),
                radius: 40.0
            }
        );

        h.key_press(egui::Key::Escape);
        h.run();
        h.state_mut().run("draw.line", &mut ActionContext::new());
        right_click_page_at(&mut h, 180.0, 180.0);
        h.get_by_label("Perpendicular").click();
        h.run();
        click_page_at(&mut h, 220.0, 60.0);
        click_page_at(&mut h, 260.0, 20.0);
        assert_eq!(
            shapes_on(&h, page)[4],
            Shape::Line {
                a: pt(260.0, 60.0),
                b: pt(260.0, 20.0)
            }
        );
    }

    #[test]
    fn curves_corners_and_a_typed_radius() {
        // GED-034: circle by centre and a typed radius (input box); GED-033: Enter on a
        // selected polyline's segment midpoint inserts a corner.
        use seized_geom::{Shape, pt};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = h.state().state.selected_page.unwrap();
        h.state_mut().run("draw.circle", &mut ActionContext::new());
        click_page_at(&mut h, 100.0, 100.0);
        h.state_mut().state.canvas.has_keys = true;
        h.event(egui::Event::Text("15".into()));
        h.run();
        h.key_press(egui::Key::Enter);
        h.run();
        assert_eq!(
            shapes_on(&h, page),
            [Shape::Circle {
                center: pt(100.0, 100.0),
                radius: 15.0
            }]
        );
        h.key_press(egui::Key::Escape);
        h.key_press(egui::Key::Escape);
        h.run();

        let ids = put_shapes(
            &mut h,
            vec![Shape::polyline(
                vec![pt(200.0, 100.0), pt(240.0, 100.0), pt(240.0, 140.0)],
                false,
            )],
        );
        {
            let s = &mut h.state_mut().state;
            s.element_selection.page = Some(page);
            s.element_selection.ids = [ids[0]].into_iter().collect();
            s.canvas.has_keys = true;
            s.canvas.key_cursor = Some(egui::pos2(220.0, 100.0)); // a midpoint
        }
        h.key_press(egui::Key::Enter);
        h.run();
        h.get_by_label("Place the new corner");
        h.state_mut().state.canvas.key_cursor = Some(egui::pos2(220.0, 80.0));
        h.key_press(egui::Key::Enter);
        h.run();
        assert_eq!(
            shapes_on(&h, page)[1],
            Shape::Polyline {
                points: vec![
                    pt(200.0, 100.0),
                    pt(220.0, 80.0),
                    pt(240.0, 100.0),
                    pt(240.0, 140.0)
                ],
                closed: false,
                bulges: Vec::new()
            }
        );
    }

    /// Draws `shapes` on the current page directly (as one edit) and returns their ids.
    #[test]
    fn cut_off_removes_the_clicked_section_and_repeats() {
        // GED-015: the section between two crossings goes; the command stays for the next.
        use seized_geom::{Shape, pt};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = h.state().state.selected_page.unwrap();
        let line = |a, b| Shape::Line { a, b };
        let ids = put_shapes(
            &mut h,
            vec![
                line(pt(100.0, 100.0), pt(160.0, 100.0)),
                line(pt(120.0, 80.0), pt(120.0, 120.0)),
                line(pt(140.0, 80.0), pt(140.0, 120.0)),
            ],
        );
        h.state_mut().run("edit.cut_off", &mut ActionContext::new());
        h.run();
        click_page_at(&mut h, 130.0, 100.0);
        let shapes = shapes_on(&h, page);
        assert!(shapes.contains(&line(pt(100.0, 100.0), pt(120.0, 100.0))));
        assert!(shapes.contains(&line(pt(140.0, 100.0), pt(160.0, 100.0))));
        assert_eq!(shapes.len(), 4, "split in two");
        let doc = &h.state().state.session().unwrap().doc;
        assert!(
            doc.get(ids[0]).is_some(),
            "the element itself keeps one part"
        );
        assert_eq!(
            h.state().state.tools.active,
            crate::tools::Tool::CutOff,
            "repeats"
        );
        // The upper end of a wall: from the crossing to its end.
        click_page_at(&mut h, 120.0, 115.0);
        assert!(shapes_on(&h, page).contains(&line(pt(120.0, 80.0), pt(120.0, 100.0))));

        // An ellipse crossed by a wall keeps the rest as an elliptical arc.
        h.key_press(egui::Key::Escape);
        h.run();
        let ellipse = put_shapes(
            &mut h,
            vec![Shape::Ellipse {
                center: pt(140.0, 200.0),
                rx: 30.0,
                ry: 15.0,
                angle: 0.0,
            }],
        )[0];
        put_shapes(&mut h, vec![line(pt(140.0, 170.0), pt(140.0, 230.0))]);
        h.state_mut().run("edit.cut_off", &mut ActionContext::new());
        h.run();
        click_page_at(&mut h, 170.0, 200.0);
        let doc = &h.state().state.session().unwrap().doc;
        let left = seized_core::graphics::shape_of(doc.get(ellipse).unwrap()).unwrap();
        let Shape::EllipticArc(e) = left else {
            panic!("{left:?}")
        };
        assert!(
            e.point_at(e.start + e.sweep / 2.0)
                .approx_eq(pt(110.0, 200.0)),
            "{e:?}"
        );
    }

    #[test]
    fn fillet_a_rectangle_corner_with_r16_and_reuse_it() {
        // GED-015 acceptance: fillet a rectangle corner with R16: a polygon with an arc
        // segment; a second corner click reuses R16. Chamfer and change length alongside.
        use seized_geom::{Shape, bulge_arc, pt};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = h.state().state.selected_page.unwrap();
        let ids = put_shapes(
            &mut h,
            vec![Shape::rect(pt(100.0, 100.0), pt(200.0, 160.0))],
        );
        h.state_mut().run("edit.fillet", &mut ActionContext::new());
        h.run();
        click_page_at(&mut h, 200.0, 160.0);
        h.state_mut().state.input_entry(page, "16", false).unwrap();
        h.run();
        let radii = |h: &Checked| -> Vec<f64> {
            let doc = &h.state().state.session().unwrap().doc;
            let shape = seized_core::graphics::shape_of(doc.get(ids[0]).unwrap()).unwrap();
            shape
                .segments()
                .into_iter()
                .filter_map(|(a, b, bulge)| bulge_arc(a, b, bulge).map(|s| s.radius))
                .collect()
        };
        let doc = &h.state().state.session().unwrap().doc;
        let shape = seized_core::graphics::shape_of(doc.get(ids[0]).unwrap()).unwrap();
        assert!(
            matches!(shape, Shape::Polyline { closed: true, points, .. } if points.len() == 5),
            "a polygon now: {shape:?}"
        );
        assert_eq!(radii(&h).len(), 1);
        assert!((radii(&h)[0] - 16.0).abs() < 1e-9);
        click_page_at(&mut h, 100.0, 100.0);
        assert_eq!(radii(&h).len(), 2, "the second corner, at once");
        assert!((radii(&h)[1] - 16.0).abs() < 1e-9, "with R16 again");
        h.key_press(egui::Key::Escape);
        h.run();

        // Chamfer between two lines meeting: both shortened, a line between.
        let lines = put_shapes(
            &mut h,
            vec![
                Shape::Line {
                    a: pt(250.0, 100.0),
                    b: pt(300.0, 100.0),
                },
                Shape::Line {
                    a: pt(300.0, 100.0),
                    b: pt(300.0, 150.0),
                },
            ],
        );
        h.state_mut().run("edit.chamfer", &mut ActionContext::new());
        h.run();
        h.state_mut().state.input_entry(page, "10", false).unwrap();
        click_page_at(&mut h, 300.0, 100.0);
        let shapes = shapes_on(&h, page);
        assert!(shapes.contains(&Shape::Line {
            a: pt(290.0, 100.0),
            b: pt(300.0, 110.0)
        }));
        let doc = &h.state().state.session().unwrap().doc;
        assert_eq!(
            seized_core::graphics::shape_of(doc.get(lines[0]).unwrap()),
            Some(&Shape::Line {
                a: pt(250.0, 100.0),
                b: pt(290.0, 100.0)
            })
        );
        h.key_press(egui::Key::Escape);
        h.run();

        // Change length: an end follows the line's direction; the input box adds to it.
        h.state_mut()
            .run("edit.change_length", &mut ActionContext::new());
        h.run();
        click_page_at(&mut h, 252.0, 100.0);
        click_page_at(&mut h, 240.0, 104.0);
        let line_of = |h: &Checked| {
            let doc = &h.state().state.session().unwrap().doc;
            seized_core::graphics::shape_of(doc.get(lines[0]).unwrap()).cloned()
        };
        assert_eq!(
            line_of(&h),
            Some(Shape::Line {
                a: pt(240.0, 100.0),
                b: pt(290.0, 100.0)
            })
        );
        // A click near the handle where the line, extended, meets the wall lands on it.
        put_shapes(
            &mut h,
            vec![Shape::Line {
                a: pt(230.0, 90.0),
                b: pt(230.0, 110.0),
            }],
        );
        h.state_mut().state.canvas.snap_grid = false;
        click_page_at(&mut h, 241.0, 100.0);
        click_page_at(&mut h, 230.4, 100.3);
        assert_eq!(
            line_of(&h),
            Some(Shape::Line {
                a: pt(230.0, 100.0),
                b: pt(290.0, 100.0)
            }),
            "on the handle"
        );
        click_page_at(&mut h, 288.0, 100.0);
        h.state_mut().state.input_entry(page, "-5", false).unwrap();
        assert_eq!(
            line_of(&h),
            Some(Shape::Line {
                a: pt(230.0, 100.0),
                b: pt(285.0, 100.0)
            })
        );
    }

    #[test]
    fn groups_pick_whole_and_ungrouped_members_stay_alone() {
        // GED-025 acceptance: group two items, delete one with Grouping off, the other stays.
        // With Grouping on a click picks the whole group, Shift a single member; copies take
        // their group along; Ungroup dissolves it.
        use seized_geom::{Shape, pt};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = h.state().state.selected_page.unwrap();
        let line = |y| Shape::Line {
            a: pt(100.0, y),
            b: pt(150.0, y),
        };
        let ids = put_shapes(&mut h, vec![line(100.0), line(120.0), line(140.0)]);
        let selected = |h: &Checked| {
            let mut v: Vec<_> = h
                .state()
                .state
                .element_selection
                .ids
                .iter()
                .copied()
                .collect();
            v.sort();
            v
        };
        let s = &mut h.state_mut().state;
        s.element_selection.page = Some(page);
        s.element_selection.ids = [ids[0], ids[1]].into_iter().collect();
        h.state_mut().run("edit.group", &mut ActionContext::new());
        h.run();
        h.key_press(egui::Key::Escape);
        click_page_at(&mut h, 125.0, 100.0);
        assert_eq!(selected(&h), [ids[0], ids[1]], "the whole group");
        // Shift: a single member.
        let at = h.state().state.canvas.screen_of(egui::pos2(125.0, 120.0));
        h.event(egui::Event::ModifiersChanged(egui::Modifiers::SHIFT));
        h.event(egui::Event::PointerMoved(at));
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::SHIFT,
            });
        }
        h.event(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
        h.run();
        assert_eq!(selected(&h), [ids[1]], "Shift picks the member");

        // GED-015: construction leaves grouped elements alone while Grouping is on.
        let before = shapes_on(&h, page);
        h.state_mut()
            .state
            .cut_off(page, pt(110.0, 100.0), 0.5)
            .unwrap();
        assert_eq!(shapes_on(&h, page), before);
        assert!(h.state().state.status.contains("ungroup it"));

        // A copy of the group is a group of its own.
        click_page_at(&mut h, 125.0, 100.0);
        h.state_mut()
            .state
            .duplicate_elements(page, pt(0.0, 60.0), 2)
            .unwrap();
        let copies = selected(&h);
        assert_eq!(copies.len(), 2);
        let doc = &h.state().state.session().unwrap().doc;
        let g = |id| doc.get(id).and_then(seized_core::groups::group_of);
        assert!(g(copies[0]).is_some() && g(copies[0]) == g(copies[1]));
        assert_ne!(g(copies[0]), g(ids[0]), "a new group");

        // Grouping off: delete one member, the other stays.
        h.state_mut()
            .run("edit.grouping", &mut ActionContext::new());
        h.run();
        click_page_at(&mut h, 125.0, 100.0);
        assert_eq!(selected(&h), [ids[0]], "Grouping off: the element alone");
        h.state_mut().state.delete_elements().unwrap();
        let doc = &h.state().state.session().unwrap().doc;
        assert!(doc.get(ids[0]).is_none() && doc.get(ids[1]).is_some());

        // Ungroup the copies (Grouping on again).
        h.state_mut()
            .run("edit.grouping", &mut ActionContext::new());
        click_page_at(&mut h, 125.0, 160.0);
        h.state_mut().run("edit.ungroup", &mut ActionContext::new());
        h.run();
        click_page_at(&mut h, 125.0, 160.0);
        assert_eq!(selected(&h).len(), 1, "ungrouped");
    }

    #[test]
    fn a_block_is_picked_whole_until_broken_up() {
        // GED-028 acceptance: block three lines; a click picks the whole block; break up and
        // each line is picked alone. GED-056: the block has a name.
        use seized_geom::{Shape, pt};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = h.state().state.selected_page.unwrap();
        let line = |y| Shape::Line {
            a: pt(100.0, y),
            b: pt(150.0, y),
        };
        let ids = put_shapes(&mut h, vec![line(100.0), line(120.0), line(140.0)]);
        h.state_mut()
            .run("view.invisible", &mut ActionContext::new()); // unrelated toggle
        let s = &mut h.state_mut().state;
        s.element_selection.page = Some(page);
        s.element_selection.ids = ids.iter().copied().collect();
        s.set_setting(
            seized_core::groups::GROUPING_SETTING,
            seized_core::value::Value::Bool(false),
        )
        .unwrap();
        h.state_mut().run("edit.block", &mut ActionContext::new());
        h.run();
        h.key_press(egui::Key::Escape);
        click_page_at(&mut h, 125.0, 120.0);
        assert_eq!(
            h.state().state.element_selection.ids.len(),
            3,
            "the whole block, Grouping off"
        );
        let block = h.state().state.selected_block().expect("a block");
        h.state_mut()
            .run("edit.block_properties", &mut ActionContext::new());
        h.run();
        let dialog = h.get_by_role_and_label(Role::Window, "Block properties");
        dialog.get_by_label("Block name").focus();
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.get_by_label("Block name").type_text("Motor graphics");
        h.run();
        h.get_by_role_and_label(Role::Window, "Block properties")
            .get_by_label("OK")
            .click();
        h.run();
        let doc = &h.state().state.session().unwrap().doc;
        assert_eq!(
            doc.get(block)
                .unwrap()
                .text(seized_core::groups::BLOCK_NAME_KEY),
            "Motor graphics"
        );
        h.state_mut()
            .run("edit.break_up", &mut ActionContext::new());
        h.run();
        click_page_at(&mut h, 125.0, 120.0);
        assert_eq!(
            h.state()
                .state
                .element_selection
                .ids
                .iter()
                .copied()
                .collect::<Vec<_>>(),
            [ids[1]],
            "broken up"
        );
        assert!(h.state().state.session().unwrap().doc.get(block).is_none());
    }

    #[test]
    fn arrange_spaces_aligns_and_restacks() {
        // GED-026 acceptance (texts; symbols come with Phase 3): space four horizontally and
        // the gaps between the first and the last are equal. Align puts them on one line;
        // Foreground and Background decide which of two overlapping elements a click hits.
        use seized_core::text;
        use seized_core::value::Value;
        use seized_geom::{Shape, pt};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = h.state().state.selected_page.unwrap();
        let (ids, changes): (Vec<_>, Vec<_>) = [
            (100.0, 100.0),
            (112.0, 103.0),
            (150.0, 98.0),
            (190.0, 101.0),
        ]
        .into_iter()
        .map(|(x, y)| {
            text::new_text(
                page,
                pt(x, y),
                [(text::CONTENT_KEY, Value::Text("T".into()))],
            )
        })
        .unzip();
        let s = &mut h.state_mut().state;
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("texts", changes)
            .unwrap();
        s.element_selection.page = Some(page);
        s.element_selection.ids = ids.iter().copied().collect();
        let at = |h: &Checked, id| {
            let doc = &h.state().state.session().unwrap().doc;
            match seized_core::graphics::shape_of(doc.get(id).unwrap()) {
                Some(Shape::Point { at }) => *at,
                other => panic!("{other:?}"),
            }
        };
        h.state_mut()
            .run("edit.space_horizontally", &mut ActionContext::new());
        let xs: Vec<f64> = ids.iter().map(|id| at(&h, *id).x).collect();
        assert_eq!(xs, [100.0, 130.0, 160.0, 190.0], "equal gaps");
        h.state_mut()
            .run("edit.align_horizontally", &mut ActionContext::new());
        let ys: Vec<f64> = ids.iter().map(|id| at(&h, *id).y).collect();
        assert!(ys.iter().all(|y| (y - 100.5).abs() < 1e-9), "{ys:?}");

        // Two overlapping filled rectangles: the newer is on top until sent back.
        let rects = put_shapes(
            &mut h,
            vec![
                Shape::rect(pt(200.0, 50.0), pt(240.0, 80.0)),
                Shape::rect(pt(210.0, 60.0), pt(250.0, 90.0)),
            ],
        );
        let hit = |h: &Checked| {
            let content = h.state().state.page_content(page).unwrap();
            content.hit(pt(210.0, 80.0), 0.1).map(|it| it.id)
        };
        assert_eq!(hit(&h), Some(rects[1]), "newest on top");
        let s = &mut h.state_mut().state;
        s.element_selection.ids = [rects[1]].into_iter().collect();
        h.state_mut()
            .run("edit.background", &mut ActionContext::new());
        assert_eq!(hit(&h), Some(rects[0]), "sent back");
        let s = &mut h.state_mut().state;
        s.element_selection.ids = [rects[1]].into_iter().collect();
        h.state_mut()
            .run("edit.foreground", &mut ActionContext::new());
        assert_eq!(hit(&h), Some(rects[1]), "brought forward");
    }

    #[test]
    fn help_line_handles_and_segment_values_of_dimensions() {
        // GED-066: dragging a help line's end past the dimension line lengthens the help
        // lines. GED-068: segments chosen in the list (Ctrl for several) take a prefix
        // together; the others keep the dimension's.
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = h.state().state.selected_page.unwrap();
        let look = |h: &Checked| {
            let c = h.state().state.page_content(page).unwrap();
            c.items
                .iter()
                .find_map(|it| it.dim.clone().map(|(d, _)| (it.id, it.handles(), d)))
                .unwrap()
        };
        let pick = |h: &mut Checked, x: f64, y: f64| {
            let tol = h.state().state.canvas.tolerance_mm();
            h.state_mut()
                .state
                .pick_with(page, pt(x, y), tol, false)
                .unwrap();
        };
        h.state_mut()
            .run("draw.dim_continued", &mut ActionContext::new());
        pick(&mut h, 100.0, 100.0);
        pick(&mut h, 150.0, 100.0);
        pick(&mut h, 150.0, 120.0);
        pick(&mut h, 200.0, 100.0);
        pick(&mut h, 260.0, 100.0);
        h.key_press(egui::Key::Escape);
        h.run();
        let (id, handles, d) = look(&h);
        assert_eq!(d.parts.len(), 3);
        let (start, end) = d.parts[0].help[0];
        assert!(handles.contains(&end), "the help line's end is a handle");
        h.state_mut()
            .state
            .stretch_elements(
                page,
                seized_geom::Rect::from_corners(end, end).expand(0.5),
                (end - start) * (5.0 / start.distance(end)),
            )
            .unwrap();
        let (_, _, after) = look(&h);
        let (s2, e2) = after.parts[0].help[0];
        assert!(
            (s2.distance(e2) - start.distance(end) - 5.0).abs() < 1e-6,
            "5 mm longer: {} to {}",
            start.distance(end),
            s2.distance(e2)
        );

        // The segments list in the properties: 2, then Ctrl+3.
        h.state_mut().state.element_selection.page = Some(page);
        h.state_mut().state.element_selection.ids = [id].into_iter().collect();
        h.run();
        h.get_by_label("Segments");
        h.get_by_label("2").click();
        h.run_steps(8);
        h.get_by_label("3")
            .click_modifiers(egui::Modifiers::COMMAND);
        h.run();
        assert_eq!(h.state().state.prop_ui.segments.1, [2, 3]);
        let field = h.get_by_role_and_label(Role::TextInput, "Segment prefix [2]");
        field.focus();
        field.type_text("~");
        h.run();
        h.key_press(egui::Key::Enter);
        h.run();
        let (_, _, d) = look(&h);
        let labels: Vec<&str> = d.labels.iter().map(|l| l.0.as_str()).collect();
        assert_eq!(labels, ["50", "~50", "~60"]);
    }

    #[test]
    fn dimensions_measure_what_was_picked() {
        // GED-062: a 100 mm rectangle edge reads "100", centred. GED-063: baseline points
        // stack with values from the base. GED-064: a circle of radius 10 from outside reads
        // 10. GED-065: Ctrl picks the middle of two points. GED-066: moving a measured point
        // changes the value.
        use seized_core::dimension::DimLook;
        use seized_geom::{Shape, pt};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = h.state().state.selected_page.unwrap();
        put_shapes(
            &mut h,
            vec![
                Shape::rect(pt(100.0, 100.0), pt(200.0, 150.0)),
                Shape::Circle {
                    center: pt(300.0, 120.0),
                    radius: 10.0,
                },
            ],
        );
        let dims = |h: &Checked| -> Vec<(seized_core::object::ObjectId, DimLook)> {
            let content = h.state().state.page_content(page).unwrap();
            content
                .items
                .iter()
                .filter_map(|it| it.dim.clone().map(|(d, _)| (it.id, d)))
                .collect()
        };
        let pick = |h: &mut Checked, x: f64, y: f64| {
            let tol = h.state().state.canvas.tolerance_mm();
            h.state_mut()
                .state
                .pick_with(page, pt(x, y), tol, false)
                .unwrap();
        };
        h.state_mut()
            .run("draw.dim_linear", &mut ActionContext::new());
        pick(&mut h, 100.0, 150.0);
        pick(&mut h, 200.0, 150.0);
        pick(&mut h, 150.0, 165.0);
        let (id, d) = dims(&h).remove(0);
        assert_eq!(d.labels[0].0, "100");
        assert!((d.labels[0].1.x - 150.0).abs() < 1e-9, "centred");
        assert!(d.labels[0].1.y > 165.0, "above its line");
        assert_eq!(d.parts[0].help.len(), 2);
        h.key_press(egui::Key::Escape);

        // GED-066: a measured point moved, the value follows.
        h.state_mut()
            .state
            .stretch_elements(
                page,
                seized_geom::Rect::from_corners(pt(195.0, 145.0), pt(205.0, 155.0)),
                pt(20.0, 0.0),
            )
            .unwrap();
        let d = dims(&h).into_iter().find(|(i, _)| *i == id).unwrap().1;
        assert_eq!(d.labels[0].0, "120");

        // Baseline from the rectangle's corner over three points.
        h.state_mut()
            .run("draw.dim_baseline", &mut ActionContext::new());
        pick(&mut h, 100.0, 100.0);
        pick(&mut h, 130.0, 100.0);
        pick(&mut h, 130.0, 90.0);
        pick(&mut h, 160.0, 100.0);
        pick(&mut h, 200.0, 100.0);
        h.key_press(egui::Key::Escape);
        let base = dims(&h)
            .into_iter()
            .find(|(_, d)| d.parts.len() == 3)
            .expect("one baseline dimension of three")
            .1;
        let values: Vec<&str> = base.labels.iter().map(|l| l.0.as_str()).collect();
        assert_eq!(values, ["30", "60", "100"]);
        let heights: Vec<f64> = base
            .parts
            .iter()
            .map(|p| match p.line {
                seized_geom::DimLine::Straight(a, _) => a.y,
                seized_geom::DimLine::Arc(_) => panic!(),
            })
            .collect();
        assert!(
            heights[0] > heights[1] && heights[1] > heights[2],
            "stacked: {heights:?}"
        );

        // Radius from outside.
        h.state_mut()
            .run("draw.dim_radius", &mut ActionContext::new());
        pick(&mut h, 310.0, 120.0);
        pick(&mut h, 330.0, 120.0);
        h.key_press(egui::Key::Escape);
        assert!(dims(&h).iter().any(|(_, d)| d.labels[0].0 == "10"));

        // Ctrl: the middle of the rectangle's left side to its right side's middle.
        h.state_mut()
            .run("draw.dim_aligned", &mut ActionContext::new());
        let tol = h.state().state.canvas.tolerance_mm();
        let s = &mut h.state_mut().state;
        s.pick_with(page, pt(100.0, 100.0), tol, true).unwrap();
        s.pick_with(page, pt(100.0, 150.0), tol, true).unwrap();
        s.pick_with(page, pt(200.0, 125.0), tol, false).unwrap();
        s.pick_with(page, pt(150.0, 130.0), tol, false).unwrap();
        let mid = dims(&h)
            .into_iter()
            .find(|(i, _)| {
                let doc = &h.state().state.session().unwrap().doc;
                matches!(
                    seized_core::graphics::shape_of(doc.get(*i).unwrap()),
                    Some(Shape::Dimension(d)) if d.kind == seized_geom::DimKind::Aligned
                )
            })
            .unwrap()
            .1;
        assert_eq!(mid.labels[0].0, "100", "from the middle of the left side");
    }

    #[test]
    fn a_click_right_after_a_quick_move_snaps_where_it_lands() {
        // GED-011: the snap target comes from the cursor of the frame the click is in, not
        // from where the mouse rested before (found drawing dimensions in the real app).
        use seized_geom::{Shape, pt};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = h.state().state.selected_page.unwrap();
        put_shapes(
            &mut h,
            vec![Shape::Line {
                a: pt(100.0, 100.0),
                b: pt(150.3, 100.2),
            }],
        );
        h.state_mut().state.canvas.snap_grid = false;
        h.state_mut().run("draw.line", &mut ActionContext::new());
        h.run();
        let far = h.state().state.canvas.screen_of(egui::pos2(300.0, 300.0));
        h.event(egui::Event::PointerMoved(far));
        h.run();
        // Move and click in one frame, near the line's end.
        let near = h.state().state.canvas.screen_of(egui::pos2(150.6, 100.5));
        h.input_mut().events.push(egui::Event::PointerMoved(near));
        for pressed in [true, false] {
            h.input_mut().events.push(egui::Event::PointerButton {
                pos: near,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
        h.step();
        h.run();
        let crate::tools::Tool::Line { start: Some(s) } = h.state().state.tools.active.clone()
        else {
            panic!("{:?}", h.state().state.tools.active)
        };
        assert!(s.approx_eq(pt(150.3, 100.2)), "on the end point: {s:?}");
        let _ = page;
    }

    #[test]
    fn images_are_copied_framed_resized_and_put_in_the_background() {
        // GED-043 acceptance: a PNG inserted with Copy exists under the project's images
        // folder; the frame keeps the image's aspect ratio. GED-044: 50 percent with the
        // aspect lock halves both sides. GED-027: on a background layer it cannot be picked
        // until the background is edited. A missing file shows its path.
        use seized_geom::{Shape, pt};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = h.state().state.selected_page.unwrap();
        let src = tmp.path().join("photos");
        std::fs::create_dir_all(&src).unwrap();
        let png = src.join("pump.png");
        image::RgbaImage::from_pixel(96, 48, image::Rgba([200, 30, 30, 255]))
            .save(&png)
            .unwrap();
        h.state_mut().state.picker = Box::new(crate::picker::NoPicker {
            file: Some(png.clone()),
            ..Default::default()
        });
        h.state_mut().run("draw.image", &mut ActionContext::new());
        h.run();
        h.get_by_role_and_label(Role::Window, "Copy image file")
            .get_by_label("OK")
            .click();
        h.run();
        click_page_at(&mut h, 100.0, 100.0);
        click_page_at(&mut h, 150.0, 140.0);
        let project = h.state().state.project.as_ref().unwrap().path.clone();
        assert!(
            seized_store::images::images_dir(&project)
                .join("photos/pump.png")
                .exists(),
            "copied into the project"
        );
        let content = h.state().state.page_content(page).unwrap();
        let item = content.items.iter().find(|it| it.image.is_some()).unwrap();
        assert_eq!(item.image.as_deref(), Some("photos/pump.png"));
        let Shape::Rectangle { width, height, .. } = item.shape else {
            panic!("{:?}", item.shape)
        };
        assert!(
            width > 0.0 && (height / width - 0.5).abs() < 1e-9,
            "aspect kept: {width} x {height}"
        );
        let id = item.id;

        // GED-044: 50 percent of its own size (25.4 x 12.7 mm at 96 dpi), aspect locked.
        h.state_mut().state.open_image(id);
        h.run();
        let dialog = || Role::Window;
        h.get_by_role_and_label(dialog(), "Image file")
            .get_by_role_and_label(Role::SpinButton, "Size in percent")
            .focus();
        h.run();
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.get_by_role_and_label(dialog(), "Image file")
            .get_by_role_and_label(Role::SpinButton, "Size in percent")
            .type_text("50");
        h.key_press(egui::Key::Tab);
        h.run();
        h.get_by_role_and_label(dialog(), "Image file")
            .get_by_label("OK")
            .click();
        h.run();
        let doc = &h.state().state.session().unwrap().doc;
        let Some(Shape::Rectangle { width, height, .. }) =
            seized_core::graphics::shape_of(doc.get(id).unwrap()).cloned()
        else {
            panic!()
        };
        assert!(
            (width - 12.7).abs() < 1e-6 && (height - 6.35).abs() < 1e-6,
            "{width} x {height}"
        );

        // GED-027: on the wallpaper layer it is out of reach until the background is edited.
        let s = &mut h.state_mut().state;
        s.set_property(
            &[id],
            seized_core::layers::LAYER_KEY,
            0,
            Some(seized_core::value::Value::Int(
                seized_core::layers::WALLPAPER,
            )),
        )
        .unwrap();
        s.element_selection.clear();
        h.key_press(egui::Key::Escape);
        click_page_at(&mut h, 105.0, 103.0);
        assert!(
            h.state().state.element_selection.is_empty(),
            "not selectable"
        );
        h.state_mut()
            .run("view.edit_background", &mut ActionContext::new());
        h.run();
        click_page_at(&mut h, 105.0, 103.0);
        assert!(
            h.state().state.element_selection.contains(id),
            "selectable now"
        );
        h.state_mut()
            .run("view.edit_background", &mut ActionContext::new());

        // A missing file: its frame and its path.
        std::fs::remove_file(seized_store::images::images_dir(&project).join("photos/pump.png"))
            .unwrap();
        h.run();
        let shows_path = h.output().shapes.iter().any(
            |c| matches!(&c.shape, egui::Shape::Text(t) if t.galley.job.text == "photos/pump.png"),
        );
        assert!(shows_path, "the path is shown");
        let _ = pt(0.0, 0.0);
    }

    #[test]
    fn hyperlinks_open_with_ctrl_click() {
        // GED-046 acceptance: Browse fills in the document and the text defaults to the file
        // name without extension. GED-045 acceptance: Ctrl+click on the hyperlink opens the
        // PDF; a plain click selects it; double-click opens the dialog again.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = h.state().state.selected_page.unwrap();
        let pdf = tmp.path().join("manual.pdf");
        std::fs::write(&pdf, b"%PDF").unwrap();
        h.state_mut().state.picker = Box::new(crate::picker::NoPicker {
            file: Some(pdf.clone()),
            ..Default::default()
        });
        h.state_mut()
            .run("draw.hyperlink", &mut ActionContext::new());
        h.run();
        h.get_by_role_and_label(Role::Window, "Hyperlink")
            .get_by_label("Browse…")
            .click();
        h.run();
        let Some(crate::state::Dialog::Hyperlink(d)) = &h.state().state.dialog else {
            panic!("{:?}", h.state().state.dialog)
        };
        assert_eq!(d.text, "manual", "the file name without extension");
        assert_eq!(d.document, pdf.to_string_lossy());
        h.get_by_role_and_label(Role::Window, "Hyperlink")
            .get_by_label("OK")
            .click();
        h.run();
        click_page_at(&mut h, 100.0, 100.0);
        h.key_press(egui::Key::Escape);
        h.run();
        let doc = &h.state().state.session().unwrap().doc;
        let link = seized_core::graphics::elements(doc, page)
            .into_iter()
            .find(|o| seized_core::text::hyperlink_of(o).is_some())
            .expect("a hyperlink was placed");
        let id = link.id;
        h.state_mut().state.element_selection.clear();

        click_page_with(&mut h, 100.0, 100.0, egui::Modifiers::COMMAND);
        assert_eq!(
            h.state().state.launch,
            Some(crate::state::file_url(&pdf)),
            "Ctrl+click opens the document"
        );
        assert!(
            h.state().state.element_selection.is_empty(),
            "and does not select"
        );
        h.run();
        click_page_at(&mut h, 100.0, 100.0);
        assert!(h.state().state.element_selection.contains(id));
        assert_eq!(h.state().state.selected_link(), Some(id));
        assert_eq!(
            h.state().state.element_tooltip(id).as_deref(),
            Some(pdf.to_string_lossy().as_ref())
        );
    }

    #[test]
    fn qr_codes_show_their_address_and_never_turn() {
        // GED-047 acceptance: a QR code of a web address shows it as its tooltip and opens it
        // with Ctrl+click; rotating it is refused. GED-048: Shift JIS encodes Japanese text
        // in fewer bytes than UTF-8, so the code is no larger.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = h.state().state.selected_page.unwrap();
        h.state_mut().run("draw.qr", &mut ActionContext::new());
        h.run();
        h.get_by_role_and_label(Role::Window, "QR code")
            .get_by_role_and_label(Role::MultilineTextInput, "Content")
            .focus();
        h.run();
        h.get_by_role_and_label(Role::Window, "QR code")
            .get_by_role_and_label(Role::MultilineTextInput, "Content")
            .type_text("https://example.com/pump");
        h.run();
        h.get_by_role_and_label(Role::Window, "QR code")
            .get_by_label("OK")
            .click();
        h.run();
        click_page_at(&mut h, 100.0, 100.0);
        click_page_at(&mut h, 130.0, 130.0);
        h.key_press(egui::Key::Escape);
        h.run();
        let doc = &h.state().state.session().unwrap().doc;
        let qr = seized_core::graphics::elements(doc, page)
            .into_iter()
            .find(|o| o.class == seized_core::props::class::QR_CODE)
            .expect("a QR code was placed");
        let id = qr.id;
        let s = &h.state().state;
        assert_eq!(
            s.element_tooltip(id).as_deref(),
            Some("https://example.com/pump")
        );
        h.state_mut().state.element_selection.clear();
        click_page_with(&mut h, 115.0, 115.0, egui::Modifiers::COMMAND);
        assert_eq!(
            h.state().state.launch.as_deref(),
            Some("https://example.com/pump")
        );
        h.run();

        click_page_at(&mut h, 115.0, 115.0);
        assert!(h.state().state.element_selection.contains(id));
        let before = seized_core::graphics::shape_of(
            h.state().state.session().unwrap().doc.get(id).unwrap(),
        )
        .cloned();
        let s = &mut h.state_mut().state;
        let turn = seized_geom::Transform::rotate(90.0, seized_geom::pt(115.0, 115.0));
        let err = s.transform_elements(page, &turn, false).unwrap_err();
        assert_eq!(err, "QR codes cannot be rotated or flipped");
        let moved = seized_geom::Transform::translate(seized_geom::pt(10.0, 0.0));
        s.transform_elements(page, &moved, false).unwrap();
        let after =
            seized_core::graphics::shape_of(s.session().unwrap().doc.get(id).unwrap()).cloned();
        assert_ne!(before, after, "moving is fine");

        let japanese = "\u{30dd}\u{30f3}\u{30d7}\u{5236}\u{5fa1}\u{76e4}".repeat(8);
        let (utf8, _) = seized_io::qr::modules(&japanese, false).unwrap();
        let (sjis, _) = seized_io::qr::modules(&japanese, true).unwrap();
        assert!(sjis < utf8, "Shift JIS: {sjis} modules, UTF-8: {utf8}");
    }

    #[test]
    fn referenced_files_are_stored_from_the_dialog() {
        // PAGE-026 acceptance: tick a not-stored image; it is copied to the images folder
        // and becomes manually copied. Copying it again asks first and updates the copy. From
        // the backup dialog, closing returns to it.
        use seized_core::files::{FileRef, Storage};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = h.state().state.selected_page.unwrap();
        let photos = tmp.path().join("photos");
        std::fs::create_dir_all(&photos).unwrap();
        let png = photos.join("pump.png");
        std::fs::write(&png, b"v1").unwrap();
        let (id, change) = seized_core::image::new_image(
            page,
            seized_geom::Shape::rect(seized_geom::pt(0.0, 0.0), seized_geom::pt(5.0, 5.0)),
            &FileRef::referenced(png.to_string_lossy()),
            (5.0, 5.0),
        );
        h.state_mut()
            .state
            .project
            .as_mut()
            .unwrap()
            .session
            .commit("image", vec![change])
            .unwrap();
        let project = h.state().state.project.as_ref().unwrap().path.clone();
        let storage = |h: &Checked| {
            let doc = &h.state().state.session().unwrap().doc;
            seized_core::files::storage_of(doc.get(id).unwrap())
        };
        let tick = |h: &mut Checked| {
            h.get_by_role_and_label(Role::Window, "Referenced files")
                .get_by_role_and_label(Role::CheckBox, &format!("Copy {}", png.display()))
                .click();
            h.run();
            h.get_by_role_and_label(Role::Window, "Referenced files")
                .get_by_label("OK")
                .click();
            h.run();
        };

        h.state_mut()
            .run("project.store_files", &mut ActionContext::new());
        h.run();
        h.get_by_label("Not stored");
        tick(&mut h);
        assert!(
            h.state().state.dialog.is_none(),
            "closed: {:?} {}",
            h.state().state.dialog,
            h.state().state.status
        );
        let stored = seized_store::images::images_dir(&project).join("photos/pump.png");
        assert_eq!(std::fs::read(&stored).unwrap(), b"v1");
        assert_eq!(storage(&h), Some(Storage::Manual));
        let doc = &h.state().state.session().unwrap().doc;
        assert_eq!(
            seized_core::image::file_of(doc.get(id).unwrap()),
            "photos/pump.png"
        );

        // Again, from the backup dialog: the manual copy is overwritten after asking.
        std::fs::write(&png, b"v2").unwrap();
        h.state_mut()
            .run("project.backup", &mut ActionContext::new());
        h.run();
        h.get_by_label("Store referenced files…").click();
        h.run();
        h.get_by_label("Manually copied");
        tick(&mut h);
        h.get_by_label_contains("Overwrite the stored copies");
        assert_eq!(
            std::fs::read(&stored).unwrap(),
            b"v1",
            "not before the answer"
        );
        h.get_by_role_and_label(Role::Window, "Referenced files")
            .get_by_label("Overwrite")
            .click();
        h.run();
        assert_eq!(std::fs::read(&stored).unwrap(), b"v2", "updated");
        assert!(
            matches!(h.state().state.dialog, Some(Dialog::Backup(_))),
            "back to the backup dialog"
        );
    }

    #[test]
    fn plot_frame_paths_and_title_block() {
        // PRJ-007 acceptance: a changed path numbering option leaves the pages' paths as
        // they are until "Update path designations" runs. PAGE-024: a page added in between
        // asks to renumber the others. The title block follows a changed project property.
        use seized_core::plot_frame::{self, stored};
        use seized_core::value::Value;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1", "2"]);
        let page = |h: &Checked, name: &str| {
            let s = &h.state().state;
            let doc = &s.session().unwrap().doc;
            seized_core::page::pages(doc, &s.page_structure)
                .into_iter()
                .find(|p| p.name() == name)
                .map(|p| stored(doc, p.0))
                .unwrap()
        };
        let shows = |h: &Checked, text: &str| {
            h.output()
                .shapes
                .iter()
                .any(|c| matches!(&c.shape, egui::Shape::Text(t) if t.galley.job.text == text))
        };
        assert_eq!(page(&h, "2"), (0, String::new()), "page by page");

        let s = &mut h.state_mut().state;
        s.set_setting(plot_frame::MODE_SETTING, Value::Text("project".into()))
            .unwrap();
        h.run();
        assert_eq!(page(&h, "2"), (0, String::new()), "not renumbered yet");
        h.state_mut()
            .run("page.update_paths", &mut ActionContext::new());
        h.run();
        assert_eq!(page(&h, "2"), (10, String::new()));
        assert!(shows(&h, "19"), "page 2 shows paths 10 to 19");

        // A page between 1 and 2 takes 10; page 2 is behind, so the question comes.
        let s = &mut h.state_mut().state;
        s.create_page("1.a", PageType::SchematicMultiLine, "", "A1", "")
            .unwrap();
        h.run();
        assert_eq!(page(&h, "1.a"), (10, String::new()));
        h.get_by_role_and_label(Role::Window, "Update path designations")
            .get_by_label("Update")
            .click();
        h.run();
        assert_eq!(page(&h, "2"), (20, String::new()));

        // The title block shows the project description as it is now.
        let s = &mut h.state_mut().state;
        let root = s.project.as_ref().unwrap().root;
        let lang = s.lang.clone();
        s.set_property(
            &[root],
            "project_description",
            0,
            Some(Value::MlText(seized_core::value::MlText::single(
                lang,
                "Water treatment",
            ))),
        )
        .unwrap();
        h.run();
        assert!(shows(&h, "Water treatment"));
    }

    #[test]
    fn pdf_export_writes_one_file_of_the_pages() {
        // PAGE-045 acceptance: export pages; one PDF with the pages and bookmarks. PAGE-051:
        // a margin set in the PDF dialog is the print setting afterwards. GED-045: the
        // hyperlink is a link.
        use seized_core::value::Value;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1", "2", "3"]);
        let page = h.state().state.selected_page.unwrap();
        let (_, link) = seized_core::text::new_text(
            page,
            seized_geom::pt(60.0, 100.0),
            [(
                seized_core::text::HYPERLINK_KEY,
                Value::Text("https://example.com/pump".into()),
            )],
        );
        let s = &mut h.state_mut().state;
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("link", vec![link])
            .unwrap();
        h.state_mut()
            .run("project.export_pdf", &mut ActionContext::new());
        h.run();
        let win = || Role::Window;
        h.get_by_role_and_label(win(), "Export PDF")
            .get_by_label("Apply to entire project")
            .click();
        h.run();
        h.get_by_role_and_label(win(), "Export PDF")
            .get_by_label("Use print margins")
            .click();
        h.run();
        h.get_by_role_and_label(win(), "Export PDF")
            .get_by_role_and_label(Role::SpinButton, "Left")
            .focus();
        h.run();
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.get_by_role_and_label(win(), "Export PDF")
            .get_by_role_and_label(Role::SpinButton, "Left")
            .type_text("20");
        h.key_press(egui::Key::Tab);
        h.run();
        let file = match &h.state().state.dialog {
            Some(Dialog::ExportPdf(d)) => PathBuf::from(&d.file),
            other => panic!("{other:?}"),
        };
        h.get_by_role_and_label(win(), "Export PDF")
            .get_by_label("OK")
            .click();
        h.run();
        assert!(
            h.state().state.dialog.is_none(),
            "{}",
            h.state().state.status
        );
        let pdf = std::fs::read(&file).unwrap();
        let count = |n: &[u8]| pdf.windows(n.len()).filter(|w| *w == n).count();
        assert!(pdf.starts_with(b"%PDF-"));
        assert_eq!(
            count(b"/Type/Page") - count(b"/Type/Pages"),
            3,
            "the whole project"
        );
        assert!(count(b"/Outlines") > 0 && count(b"/URI") > 0);
        let s = &h.state().state;
        assert_eq!(
            s.settings.dec("user.print.margin_left"),
            20.0,
            "shared with printing"
        );
        assert!(
            file.starts_with(seized_store::documents::documents_dir(
                &s.project.as_ref().unwrap().path
            )),
            "the project's documents folder by default"
        );

        // From the command line: the selected page only.
        let out = tmp.path().join("one.pdf");
        h.state_mut().run(
            "project.export_pdf",
            &mut ActionContext::from([("file".to_string(), out.display().to_string())]),
        );
        let pdf = std::fs::read(&out).unwrap();
        let count = |n: &[u8]| pdf.windows(n.len()).filter(|w| *w == n).count();
        assert_eq!(count(b"/Type/Page") - count(b"/Type/Pages"), 1);

        // PAGE-046 acceptance: one file per page in a folder per top structure identifier.
        let s = &mut h.state_mut().state;
        let mut d = s.pdf_dialog();
        d.file = tmp.path().join("pages/x.pdf").display().to_string();
        d.entire_project = true;
        d.values.file_names = crate::pdf_files_ui::FileNames::Pages;
        d.values.folders = crate::pdf_files_ui::Folders::PageTree;
        s.export_pdf(&d).unwrap();
        let folder = tmp.path().join("pages/=A1");
        let mut files: Vec<String> = std::fs::read_dir(&folder)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        files.sort();
        assert_eq!(files, ["=A1_1.pdf", "=A1_2.pdf", "=A1_3.pdf"], "{folder:?}");
    }

    #[test]
    fn pages_export_as_image_files() {
        // PAGE-041 acceptance: a project exported as TIFF gives a folder named after the
        // project with one TIFF per page. PAGE-042: every page has the scheme's width. A
        // single page can be given its own file name.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1", "2"]);
        h.state_mut()
            .run("project.export_images", &mut ActionContext::new());
        h.run();
        let win = || Role::Window;
        h.get_by_role_and_label(win(), "Export image files")
            .get_by_role_and_label(Role::ComboBox, "File type")
            .click();
        h.run();
        h.get_by_label("TIF").click();
        h.run();
        h.get_by_role_and_label(win(), "Export image files")
            .get_by_label("Apply to entire project")
            .click();
        h.run();
        let out = tmp.path().join("images");
        if let Some(Dialog::ExportImages(d)) = &mut h.state_mut().state.dialog {
            d.dir = out.display().to_string();
            d.values.width = 600;
        }
        h.get_by_role_and_label(win(), "Export image files")
            .get_by_label("OK")
            .click();
        h.run();
        assert!(
            h.state().state.dialog.is_none(),
            "{}",
            h.state().state.status
        );
        let folder = out.join("P");
        let mut files: Vec<String> = std::fs::read_dir(&folder)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        files.sort();
        assert_eq!(files, ["=A1_1.tif", "=A1_2.tif"]);
        let img = image::open(folder.join("=A1_1.tif")).unwrap();
        assert_eq!(img.width(), 600);

        // One page, its own name.
        let s = &mut h.state_mut().state;
        let mut d = s.image_dialog();
        d.dir = out.display().to_string();
        d.file = "cover".into();
        s.export_images(&d).unwrap();
        assert!(out.join("cover.png").is_file());
    }

    #[test]
    fn printing_changed_pages_attached_documents_and_to_file() {
        // PAGE-054 acceptance: "changed pages only" after one page changed previews only that
        // page. PAGE-056 acceptance: "only attached documents" prints the ticked files and
        // ignores web links. Printing to a file writes the job's PDF.
        use seized_core::value::Value;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        let spooler = std::rc::Rc::new(crate::spool::testing::Recording::default());
        h.state_mut().state.spooler = spooler.clone();
        project_with_pages(&mut h, tmp.path(), &["1", "2", "3"]);
        let ids: Vec<_> = {
            let s = &h.state().state;
            seized_core::page::pages(&s.session().unwrap().doc, &s.page_structure)
                .iter()
                .map(|p| p.id())
                .collect()
        };
        // Pages 1 and 3 printed after their last change, page 2 changed since.
        let mut changes = Vec::new();
        for (id, modified) in ids.iter().zip([100, 300, 100]) {
            changes.push(seized_core::command::Change::set(
                *id,
                "modification_date_automatic",
                Value::DateTime(modified),
            ));
            changes.push(seized_core::command::Change::set(
                *id,
                seized_core::page::PRINT_DATE_KEY,
                Value::DateTime(200),
            ));
        }
        // Page 1 links to two local files and a web page.
        let docs: Vec<std::path::PathBuf> = ["a.pdf", "b.pdf"]
            .iter()
            .map(|n| {
                let f = tmp.path().join(n);
                std::fs::write(&f, b"%PDF").unwrap();
                f
            })
            .collect();
        for target in [
            docs[0].display().to_string(),
            docs[1].display().to_string(),
            "https://example.com/manual".to_string(),
        ] {
            let (_, c) = seized_core::text::new_text(
                ids[0],
                seized_geom::pt(50.0, 50.0),
                [(seized_core::text::HYPERLINK_KEY, Value::Text(target))],
            );
            changes.push(c);
        }
        let s = &mut h.state_mut().state;
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit_system("setup", changes)
            .unwrap();
        s.selected_page = Some(ids[0]);
        h.state_mut()
            .run("project.print", &mut ActionContext::new());
        h.run();
        let win = || Role::Window;
        h.get_by_role_and_label(win(), "Print")
            .get_by_label("Changed pages only")
            .click();
        h.run();
        h.get_by_role_and_label(win(), "Print").get_by_label("/ 1");
        h.get_by_role_and_label(win(), "Print")
            .get_by_label("=A1/2");

        // Only the attached documents of page 1; untick b.pdf.
        h.get_by_role_and_label(win(), "Print")
            .get_by_label("Current page")
            .click();
        h.run();
        h.get_by_role_and_label(win(), "Print")
            .get_by_label("Only attached documents")
            .click();
        h.run();
        h.get_by_role_and_label(win(), "Print")
            .get_by_label("Select attached documents…")
            .click();
        h.run();
        h.get_by_role_and_label(win(), "Select attached documents")
            .get_by_role_and_label(Role::CheckBox, &format!("Print {}", docs[1].display()))
            .click();
        h.run();
        h.get_by_role_and_label(win(), "Select attached documents")
            .get_by_label("OK")
            .click();
        h.run();
        // PAGE-054 Properties: a driver option other than its default goes with the job.
        h.get_by_role_and_label(win(), "Print")
            .get_by_label("Properties…")
            .click();
        h.run();
        h.get_by_role_and_label(win(), "Print")
            .get_by_label("Media Size")
            .click();
        h.run();
        h.get_by_label("Letter").click();
        h.run();
        h.get_by_role_and_label(win(), "Print")
            .get_by_label("Print")
            .click();
        h.run();
        assert!(
            h.state().state.dialog.is_none(),
            "{}",
            h.state().state.status
        );
        let jobs = spooler.jobs.borrow().clone();
        assert_eq!(jobs.len(), 1, "{jobs:?}");
        assert_eq!(jobs[0].0, "Office");
        assert_eq!(jobs[0].1, docs[0], "the ticked file only, no web link");
        assert_eq!(
            spooler.options.borrow()[0],
            crate::spool::DriverChoices::from([("PageSize".to_string(), "Letter".to_string())])
        );

        // To a file: the whole project in reverse, as a PDF; the pages count as printed.
        let s = &mut h.state_mut().state;
        let mut d = s.print_dialog();
        d.which = crate::print_ui::Which::Project;
        d.reverse = true;
        d.to_file = true;
        d.file = tmp.path().join("job.pdf").display().to_string();
        let job = s.print(&d).unwrap();
        assert_eq!(job.pages, ids.iter().rev().copied().collect::<Vec<_>>());
        let pdf = std::fs::read(tmp.path().join("job.pdf")).unwrap();
        let count = |n: &[u8]| pdf.windows(n.len()).filter(|w| *w == n).count();
        assert_eq!(count(b"/Type/Page") - count(b"/Type/Pages"), 3);
        assert!(
            s.print_pages(crate::print_ui::Which::Changed)
                .unwrap()
                .is_empty(),
            "nothing changed since"
        );
        assert_eq!(
            spooler.jobs.borrow().len(),
            1,
            "a file is not sent to the printer"
        );
    }

    #[test]
    fn pages_export_as_dxf_files() {
        // PAGE-028 acceptance: three pages with "page names" give three files named after
        // them. PAGE-033 acceptance: "from page tree" puts =A1 pages in an =A1 folder. DWG
        // without a converter is refused with a message.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1", "2", "3"]);
        h.state_mut()
            .run("project.export_dxf", &mut ActionContext::new());
        h.run();
        let win = || Role::Window;
        h.get_by_role_and_label(win(), "Export DXF/DWG")
            .get_by_label("Apply to entire project")
            .click();
        h.run();
        let out = tmp.path().join("cad");
        if let Some(Dialog::ExportDxf(d)) = &mut h.state_mut().state.dialog {
            d.dir = out.display().to_string();
        }
        h.get_by_role_and_label(win(), "Export DXF/DWG")
            .get_by_label("OK")
            .click();
        h.run();
        assert!(
            h.state().state.dialog.is_none(),
            "{}",
            h.state().state.status
        );
        let folder = out.join("P");
        let mut files: Vec<String> = std::fs::read_dir(&folder)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        files.sort();
        assert_eq!(files, ["=A1_1.dxf", "=A1_2.dxf", "=A1_3.dxf"]);
        let d = dxf_crate::Drawing::load_file(folder.join("=A1_2.dxf")).unwrap();
        assert!(d.entities().count() > 0, "the frame at least");

        let s = &mut h.state_mut().state;
        let mut d = s.dxf_dialog();
        d.dir = out.display().to_string();
        d.entire_project = true;
        d.values.folders = crate::dxf_ui::Folders::Tree;
        d.values.naming = crate::dxf_ui::Naming::Number;
        s.export_dxf(&d).unwrap();
        let tree = out.join("P").join("=A1");
        let mut files: Vec<String> = std::fs::read_dir(&tree)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        files.sort();
        assert_eq!(files, ["1.dxf", "2.dxf", "3.dxf"]);

        d.values.dwg = true;
        let err = s.export_dxf(&d).unwrap_err();
        assert!(err.contains("converter"), "{err}");
    }

    #[test]
    fn a_named_block_is_written_as_a_cad_block() {
        // GED-056 acceptance: name a block, export DXF, and the file has that block.
        use seized_geom::{Shape, pt};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let ids = put_shapes(
            &mut h,
            vec![
                Shape::rect(pt(10.0, 10.0), pt(30.0, 20.0)),
                Shape::rect(pt(40.0, 10.0), pt(50.0, 20.0)),
            ],
        );
        let s = &mut h.state_mut().state;
        let page = s.selected_page.unwrap();
        let (_, changes) = seized_core::groups::group(page, &ids, Some("Motor"));
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("Block", changes)
            .unwrap();
        let mut d = s.dxf_dialog();
        d.dir = tmp.path().join("cad").display().to_string();
        let files = s.export_dxf(&d).unwrap();
        let cad = dxf_crate::Drawing::load_file(&files[0]).unwrap();
        let block = cad
            .blocks()
            .find(|b| b.name == "Motor")
            .expect("the block is written");
        assert_eq!(block.entities.len(), 2);
        let inserts = cad
            .entities()
            .filter(|e| matches!(&e.specific, dxf_crate::entities::EntityType::Insert(i) if i.name == "Motor"))
            .count();
        assert_eq!(inserts, 1);
    }

    /// A DXF of a `w` × `h` rectangle (lines on layer WALLS, ACI red) and a text, saved in
    /// `dir` as `name`; layer HIDDEN is off and holds a line.
    fn cad_file(dir: &std::path::Path, name: &str, w: f64, h: f64) -> std::path::PathBuf {
        use dxf_crate::entities::{Entity, EntityType, Line, Text};
        use dxf_crate::{Color, Point};
        let mut d = dxf_crate::Drawing::new();
        let corners = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)];
        for k in 0..4 {
            let (a, b) = (corners[k], corners[(k + 1) % 4]);
            let mut e = Entity::new(EntityType::Line(Line::new(
                Point::new(a.0, a.1, 0.0),
                Point::new(b.0, b.1, 0.0),
            )));
            e.common.layer = "WALLS".into();
            e.common.color = Color::from_index(1);
            d.add_entity(e);
        }
        let text = Text {
            location: Point::new(w / 2.0, h / 2.0, 0.0),
            text_height: 5.0,
            value: "Hall".into(),
            ..Default::default()
        };
        d.add_entity(Entity::new(EntityType::Text(text)));
        let mut layer = dxf_crate::tables::Layer {
            name: "HIDDEN".into(),
            ..Default::default()
        };
        layer.is_layer_on = false;
        d.add_layer(layer);
        let mut e = Entity::new(EntityType::Line(Line::new(
            Point::new(0.0, 0.0, 0.0),
            Point::new(w, h, 0.0),
        )));
        e.common.layer = "HIDDEN".into();
        d.add_entity(e);
        let file = dir.join(name);
        d.save_file(&file).unwrap();
        file
    }

    fn page_elements(
        s: &AppState,
        page: seized_core::object::ObjectId,
    ) -> Vec<&seized_core::object::Object> {
        let doc = &s.session().unwrap().doc;
        doc.iter().filter(|o| o.parent == Some(page)).collect()
    }

    #[test]
    fn drawings_import_as_numbered_graphics_pages() {
        // PAGE-029 acceptance: three files, start page 10, increment 5: pages 10, 15, 20.
        // PAGE-035 read backwards: the CAD layer becomes a project layer; hidden layers are
        // left out. An existing page is replaced only with Overwrite.
        use seized_core::page::PageRef;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let files: Vec<_> = ["plan10.dxf", "plan2.dxf", "plan1.dxf"]
            .iter()
            .map(|n| cad_file(tmp.path(), n, 200.0, 100.0))
            .collect();
        h.state_mut().state.picker = Box::new(crate::picker::NoPicker {
            files: files.clone(),
            ..Default::default()
        });
        h.state_mut()
            .run("project.import_dxf", &mut ActionContext::new());
        h.run();
        let Some(Dialog::ImportDxf(d)) = &mut h.state_mut().state.dialog else {
            panic!("the import dialog opens: {}", h.state().state.status)
        };
        d.values.import.start_page = 10;
        d.values.import.increment = 5;
        d.renumber();
        let order: Vec<_> = d
            .drawings
            .iter()
            .map(|d| {
                (
                    d.file.file_name().unwrap().to_string_lossy().into_owned(),
                    d.page.clone(),
                )
            })
            .collect();
        assert_eq!(
            order,
            [
                ("plan1.dxf".to_string(), "10".to_string()),
                ("plan2.dxf".into(), "15".into()),
                ("plan10.dxf".into(), "20".into()),
            ],
            "numeric order"
        );
        h.run();
        h.get_by_role_and_label(Role::Window, "Import DXF/DWG")
            .get_by_label("OK")
            .click();
        h.run();
        let s = &h.state().state;
        assert!(s.dialog.is_none(), "{:?}", s.dialog);
        let doc = &s.session().unwrap().doc;
        let pages: Vec<_> = doc
            .of_class(seized_core::props::class::PAGE)
            .map(PageRef)
            .filter(|p| p.page_type() == PageType::Graphics)
            .collect();
        let mut names: Vec<_> = pages.iter().map(|p| p.name().to_string()).collect();
        names.sort_by_key(|n| n.parse::<i64>().unwrap());
        assert_eq!(names, ["10", "15", "20"]);
        let layers = seized_core::layers::Layers::of(doc);
        let walls = layers.by_name("WALLS").expect("the CAD layer is created");
        assert!(
            layers.by_name("HIDDEN").is_none(),
            "hidden layers are ignored"
        );
        let elements = page_elements(s, pages[0].id());
        assert_eq!(elements.len(), 5, "four lines and the text");
        let line = elements
            .iter()
            .find(|o| o.class == seized_core::props::class::GRAPHICAL_ELEMENT)
            .unwrap();
        assert_eq!(
            line.get(seized_core::layers::LAYER_KEY)
                .and_then(seized_core::value::Value::as_int),
            Some(walls.id)
        );
        assert!(
            line.get(seized_core::format::COLOR_KEY)
                .and_then(seized_core::value::Value::as_int)
                .is_some(),
            "the element's own colour"
        );

        // Again: page 10 exists.
        let s = &mut h.state_mut().state;
        let mut d = s
            .dxf_import_dialog(
                "Default".into(),
                crate::dxf_ui::DxfScheme::default(),
                files[2..].to_vec(),
                crate::dxf_import_ui::Target::Pages,
            )
            .unwrap();
        d.drawings[0].page = "10".into();
        // PAGE-029: each row has its own identifiers.
        let mut other = d.clone();
        other.drawings[0].structure = vec![(
            seized_core::identifier::Block::FunctionDesignation,
            "A7".into(),
        )];
        let made = s.import_dxf_pages(&other).unwrap()[0];
        let full =
            PageRef(s.session().unwrap().doc.get(made).unwrap()).full_name(&s.page_structure);
        assert!(full.starts_with("=A7"), "{full}");
        let err = s.import_dxf_pages(&d).unwrap_err();
        assert!(err.contains("Overwrite"), "{err}");
        d.drawings[0].overwrite = true;
        s.import_dxf_pages(&d).unwrap();
        let count = s
            .session()
            .unwrap()
            .doc
            .of_class(seized_core::props::class::PAGE)
            .filter(|o| PageRef(o).page_type() == PageType::Graphics)
            .count();
        assert_eq!(count, 4, "replaced, not added (and the one under =A7)");
    }

    #[test]
    fn a_site_plan_imports_at_full_size_with_an_adapted_page_scale() {
        // PAGE-034 acceptance: a large site plan with "adapt page scale": the page scale
        // changes and the plot frame holds it.
        use seized_core::page::PageRef;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let file = cad_file(tmp.path(), "site.dxf", 5000.0, 3000.0);
        let s = &mut h.state_mut().state;
        let mut d = s
            .dxf_import_dialog(
                "Default".into(),
                crate::dxf_ui::DxfScheme::default(),
                vec![file],
                crate::dxf_import_ui::Target::Pages,
            )
            .unwrap();
        d.drawings[0].page = "2".into();
        assert!(
            d.values.import.adapt_page_scale,
            "on in the standard scheme"
        );
        let page = s.import_dxf_pages(&d).unwrap()[0];
        let doc = &s.session().unwrap().doc;
        let p = PageRef(doc.get(page).unwrap());
        assert_eq!(p.scale(), 20.0);
        let (w, h) = p.sheet_mm(doc);
        let elements = page_elements(s, page);
        let bounds = elements
            .iter()
            .filter_map(|o| seized_core::graphics::shape_of(o))
            .map(|s| s.bounds())
            .reduce(seized_geom::Rect::union)
            .unwrap();
        assert!((bounds.width() - 5000.0).abs() < 1e-6, "1:1");
        assert!(
            bounds.min.x >= 0.0 && bounds.min.y >= 0.0 && bounds.max.x <= w && bounds.max.y <= h,
            "{bounds:?} in {w} × {h}"
        );
    }

    #[test]
    fn the_import_action_inserts_a_drawing_scaled_and_moved() {
        // AUTO-030 acceptance: a drawing inserted with scale 0.5 and offset 100, 100 is placed
        // accordingly on the page.
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let file = cad_file(tmp.path(), "door.dxf", 20.0, 10.0);
        let s = &mut h.state_mut().state;
        let page = s.selected_page.unwrap();
        let mut c = ActionContext::from([
            ("TYPE", "DXFPAGE"),
            ("IMPORTFILE", file.to_str().unwrap()),
            ("PAGENAME", "=A1/1"),
            ("XSCALE", "0.5"),
            ("YSCALE", "0.5"),
            ("XOFFSET", "100"),
            ("YOFFSET", "100"),
        ]);
        s.run_action(
            Some(seized_core::action::Channel::CommandLine),
            "import",
            &mut c,
        )
        .unwrap();
        assert!(s.dialog.is_none() && s.inserting.is_none());
        let b = page_elements(s, page)
            .into_iter()
            .filter_map(seized_core::graphics::shape_of)
            .map(|s| s.bounds())
            .reduce(seized_geom::Rect::union)
            .unwrap();
        assert_eq!(
            (b.min, b.width(), b.height()),
            (pt(100.0, 100.0), 10.0, 5.0)
        );
    }

    #[test]
    fn a_drawing_is_inserted_where_it_is_placed() {
        // PAGE-030: insert into the open page, positioned with the mouse.
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let file = cad_file(tmp.path(), "door.dxf", 20.0, 10.0);
        let s = &mut h.state_mut().state;
        let page = s.selected_page.unwrap();
        s.open_page(page);
        s.picker = Box::new(crate::picker::NoPicker {
            file: Some(file),
            ..Default::default()
        });
        h.state_mut().run("draw.dxf", &mut ActionContext::new());
        let s = &mut h.state_mut().state;
        let Some(Dialog::ImportDxf(d)) = s.dialog.take() else {
            panic!("the import dialog opens: {}", s.status)
        };
        s.insert_dxf(&d).unwrap();
        assert!(matches!(s.tools.active, crate::tools::Tool::Place { .. }));
        assert_eq!(
            s.tool_subject(page).len(),
            5,
            "the drawing follows the cursor"
        );
        // The drawing's lower left goes where the point is picked.
        s.pick_point(page, pt(50.0, 40.0), false).unwrap();
        assert!(s.inserting.is_none());
        let shapes: Vec<_> = page_elements(s, page)
            .into_iter()
            .filter_map(seized_core::graphics::shape_of)
            .map(|s| s.bounds())
            .collect();
        let b = shapes.into_iter().reduce(seized_geom::Rect::union).unwrap();
        assert_eq!((b.min, b.width(), b.height()), (pt(50.0, 40.0), 20.0, 10.0));
        s.project.as_mut().unwrap().session.undo().unwrap();
        assert!(page_elements(s, page).is_empty(), "one step");
    }

    #[test]
    fn a_drawing_inserted_into_a_symbol_is_saved_with_it() {
        // PAGE-030, MD-014: a DXF drawing inserted on a symbol's page becomes its graphics
        // and fixed text; checking puts its CAD layers back on standard layers (MD-024).
        use seized_core::symbol::{SymbolLibrary, VariantName};
        use seized_geom::pt;
        use seized_store::symbol_store;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let file = cad_file(tmp.path(), "relay.dxf", 8.0, 4.0);
        let symbols = tmp.path().join("symbols");
        let s = &mut h.state_mut().state;
        s.set_setting(
            "user.symbols_dir",
            seized_core::value::Value::Text(symbols.display().to_string()),
        )
        .unwrap();
        symbol_store::write(&symbols, &SymbolLibrary::new("Mine", "test")).unwrap();
        s.new_symbol("Mine", 9, "K", "").unwrap();
        let page = s.selected_page.unwrap();
        let origin = {
            let doc = &s.session().unwrap().doc;
            let o = doc
                .children(page)
                .find(|o| o.class == seized_core::symbol_page::ORIGIN_CLASS)
                .unwrap();
            seized_core::graphics::shape_of(o).unwrap().bounds().min
        };
        s.picker = Box::new(crate::picker::NoPicker {
            file: Some(file),
            ..Default::default()
        });
        h.state_mut().run("draw.dxf", &mut ActionContext::new());
        let s = &mut h.state_mut().state;
        let Some(Dialog::ImportDxf(d)) = s.dialog.take() else {
            panic!("the import dialog opens: {}", s.status)
        };
        s.insert_dxf(&d).unwrap();
        s.pick_point(page, origin, false).unwrap();
        s.save_symbols().unwrap();
        let lib = symbol_store::load(&symbol_store::library_dir(&symbols, "Mine")).unwrap();
        let v = &lib.symbols[&9].variants[&VariantName::A];
        let bounds = v
            .shapes
            .iter()
            .map(seized_geom::Shape::bounds)
            .reduce(seized_geom::Rect::union)
            .unwrap();
        assert_eq!(
            (bounds.min, bounds.width(), bounds.height()),
            (pt(0.0, 0.0), 8.0, 4.0)
        );
        assert_eq!(v.labels.len(), 1, "the drawing's text");
        s.close_symbol_editor().unwrap();
    }

    #[test]
    fn a_drawing_inserted_into_a_form_is_saved_with_it_and_forms_print() {
        // PAGE-030: DXF/DWG into the form editor; PAGE-054: printing forms.
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let file = cad_file(tmp.path(), "logo.dxf", 8.0, 4.0);
        let forms = tmp.path().join("forms");
        let s = &mut h.state_mut().state;
        s.set_setting(
            "user.forms_dir",
            seized_core::value::Value::Text(forms.display().to_string()),
        )
        .unwrap();
        let page = s.new_form("Parts", "parts_list").unwrap();
        s.picker = Box::new(crate::picker::NoPicker {
            file: Some(file),
            ..Default::default()
        });
        h.state_mut().run("draw.dxf", &mut ActionContext::new());
        let s = &mut h.state_mut().state;
        let Some(Dialog::ImportDxf(d)) = s.dialog.take() else {
            panic!("the import dialog opens: {}", s.status)
        };
        s.insert_dxf(&d).unwrap();
        s.pick_point(page, pt(20.0, 20.0), false).unwrap();
        let messages = s.close_form_editor().unwrap();
        assert!(messages.is_empty(), "{messages:?}");
        let f = seized_store::forms_store::load(&forms, "Parts").unwrap();
        let bounds = f
            .graphics
            .shapes
            .iter()
            .map(seized_geom::Shape::bounds)
            .reduce(seized_geom::Rect::union)
            .unwrap();
        assert_eq!((bounds.width(), bounds.height()), (8.0, 4.0));
        assert_eq!(f.graphics.labels.len(), 1, "the drawing's text");
        s.print_forms(&["Parts".into()]).unwrap();
        assert!(matches!(s.dialog, Some(Dialog::Print(_))));
        assert_eq!(s.selection(), [s.form_page("Parts").unwrap()]);
        s.dialog = None;
        s.close_form_editor().unwrap();
    }

    #[test]
    fn a_drawing_inserted_into_a_plot_frame_is_saved_and_frames_print() {
        // PAGE-030: DXF/DWG into the plot frame editor; PAGE-054: printing plot frames.
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let file = cad_file(tmp.path(), "logo.dxf", 8.0, 4.0);
        let frames = tmp.path().join("frames");
        let s = &mut h.state_mut().state;
        s.set_setting(
            "user.plot_frames_dir",
            seized_core::value::Value::Text(frames.display().to_string()),
        )
        .unwrap();
        let page = s.new_plot_frame("Logo").unwrap();
        let before = seized_store::plot_frames_store::load(&frames, "Logo")
            .unwrap()
            .lines
            .len();
        s.picker = Box::new(crate::picker::NoPicker {
            file: Some(file),
            ..Default::default()
        });
        h.state_mut().run("draw.dxf", &mut ActionContext::new());
        let s = &mut h.state_mut().state;
        let Some(Dialog::ImportDxf(d)) = s.dialog.take() else {
            panic!("the import dialog opens: {}", s.status)
        };
        s.insert_dxf(&d).unwrap();
        s.pick_point(page, pt(300.0, 20.0), false).unwrap();
        s.close_plot_frame_editor().unwrap();
        let f = seized_store::plot_frames_store::load(&frames, "Logo").unwrap();
        assert!(f.lines.len() > before, "the drawing's lines");
        s.print_plot_frames(&["Logo".into()]).unwrap();
        assert!(matches!(s.dialog, Some(Dialog::Print(_))));
        assert_eq!(s.selection(), [s.plot_frame_page("Logo").unwrap()]);
        s.dialog = None;
        s.close_plot_frame_editor().unwrap();
    }

    fn put_shapes(
        h: &mut Checked,
        shapes: Vec<seized_geom::Shape>,
    ) -> Vec<seized_core::object::ObjectId> {
        let s = &mut h.state_mut().state;
        let page = s.selected_page.unwrap();
        let (ids, changes): (Vec<_>, Vec<_>) = shapes
            .into_iter()
            .map(|sh| seized_core::graphics::new_element(page, sh))
            .unzip();
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("Draw", changes)
            .unwrap();
        h.run();
        ids
    }

    #[test]
    fn selecting_elements_by_click_and_window() {
        // GED-023 acceptance: a window dragged right to left also takes elements it only
        // partly covers; left to right only those wholly inside.
        use seized_geom::{Shape, pt};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let ids = put_shapes(
            &mut h,
            vec![
                Shape::rect(pt(100.0, 100.0), pt(120.0, 120.0)), // inside the window
                Shape::Line {
                    a: pt(110.0, 140.0),
                    b: pt(200.0, 140.0),
                }, // partly
                Shape::Circle {
                    center: pt(300.0, 200.0),
                    radius: 10.0,
                }, // outside
            ],
        );
        let screen =
            |h: &Checked, x: f32, y: f32| h.state().state.canvas.screen_of(egui::pos2(x, y));
        let selected = |h: &Checked| -> Vec<seized_core::object::ObjectId> {
            h.state()
                .state
                .element_selection
                .ids
                .iter()
                .copied()
                .collect()
        };
        let (a, b) = (screen(&h, 90.0, 90.0), screen(&h, 150.0, 150.0));
        drag(&mut h, a, b, egui::Modifiers::NONE);
        assert_eq!(selected(&h), [ids[0]], "left to right: wholly inside");
        drag(&mut h, b, a, egui::Modifiers::NONE);
        assert_eq!(
            selected(&h),
            [ids[0], ids[1]],
            "right to left: also partly inside"
        );
        // The property panel shows the selected elements: a line and a rectangle are two
        // types (EDT-042), the first chosen, so its geometry fields show too.
        assert!(h.get_all_by_label("Geometry").next().is_some());
        assert!(h.query_by_label("Object type").is_some());

        click_page_at(&mut h, 300.0, 210.0); // on the circle
        assert_eq!(selected(&h), [ids[2]]);
        click_page_with(&mut h, 150.0, 140.0, egui::Modifiers::COMMAND);
        h.run();
        assert_eq!(selected(&h), [ids[2], ids[1]], "Ctrl+click adds");
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.run();
        assert_eq!(selected(&h).len(), 3, "Ctrl+A");
        h.key_press(egui::Key::Escape);
        h.run();
        assert!(selected(&h).is_empty(), "Esc deselects");
        click_page_at(&mut h, 300.0, 300.0); // nothing there
        assert!(selected(&h).is_empty());
    }

    #[test]
    fn dragging_copying_pasting_and_deleting_elements() {
        // GED-024: drag moves, Ctrl+drag copies; Ctrl+C and Ctrl+V while the editor has the
        // keys paste elements, X keeps them level with the original; Del deletes.
        use seized_geom::{Shape, pt};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        put_shapes(
            &mut h,
            vec![Shape::rect(pt(100.0, 100.0), pt(140.0, 120.0))],
        );
        let page = h.state().state.selected_page.unwrap();
        let screen =
            |h: &Checked, x: f32, y: f32| h.state().state.canvas.screen_of(egui::pos2(x, y));
        let lefts = |h: &Checked| -> Vec<(f64, f64)> {
            let mut v: Vec<(f64, f64)> = shapes_on(h, page)
                .iter()
                .map(|s| (s.bounds().min.x.round(), s.bounds().min.y.round()))
                .collect();
            v.sort_by(|a, b| a.partial_cmp(b).unwrap());
            v
        };
        click_page_at(&mut h, 100.0, 110.0); // the left edge
        assert_eq!(h.state().state.element_selection.ids.len(), 1);
        let (a, b) = (screen(&h, 140.0, 110.0), screen(&h, 160.0, 110.0));
        drag(&mut h, a, b, egui::Modifiers::NONE);
        assert_eq!(lefts(&h), [(120.0, 100.0)], "moved by the drag");
        let (a, b) = (screen(&h, 160.0, 110.0), screen(&h, 160.0, 150.0));
        drag(&mut h, a, b, egui::Modifiers::COMMAND);
        assert_eq!(
            lefts(&h),
            [(120.0, 100.0), (120.0, 140.0)],
            "Ctrl+drag copies"
        );

        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::C);
        h.run();
        assert!(!h.state().state.clipboards.is_empty(), "elements copied");
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::V);
        h.run();
        assert!(matches!(
            h.state().state.tools.active,
            crate::tools::Tool::Place { .. }
        ));
        h.key_press(egui::Key::X);
        h.run();
        click_page_at(&mut h, 248.0, 200.0);
        assert_eq!(
            lefts(&h),
            [(120.0, 100.0), (120.0, 140.0), (248.0, 140.0)],
            "X: level with the original"
        );

        h.key_press(egui::Key::Delete);
        h.run();
        assert_eq!(lefts(&h).len(), 2, "Del removes the pasted copy");
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        h.run();
        assert_eq!(lefts(&h).len(), 3, "undo restores it");
    }

    #[test]
    fn copy_pages_from_another_project() {
        // PAGE-018 acceptance: copy two pages from project B into A.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        let b = {
            let s = &mut h.state_mut().state;
            s.create_project(tmp.path(), "B").unwrap();
            for n in ["1", "2", "3"] {
                s.create_page(n, PageType::SchematicMultiLine, "", "B1", "")
                    .unwrap();
            }
            let path = s.project.as_ref().unwrap().path.clone();
            s.close_project();
            path
        };
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let mut clip = h.state().state.load_copy_source(&b).unwrap();
        clip.copies.truncate(2);
        let s = &mut h.state_mut().state;
        s.put_pages(String::new(), clip, None);
        s.open_paste_dialog().unwrap();
        h.run();
        h.get_by_label("OK").click();
        h.run();
        let s = &h.state().state;
        let st = &s.page_structure;
        let names: Vec<String> = seized_core::page::pages(&s.session().unwrap().doc, st)
            .iter()
            .map(|p| p.full_name(st))
            .collect();
        assert_eq!(names, ["=A1/1", "=B1/1", "=B1/2"]);
    }

    #[test]
    fn copy_dialog_takes_pages_from_an_open_project() {
        // PAGE-018 with two projects open: the dialog starts on the current project, the
        // other is chosen as the source, a structure level picks its pages, and the copies
        // arrive through the structure adaptation.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        {
            let s = &mut h.state_mut().state;
            s.create_project(tmp.path(), "B").unwrap();
            for n in ["1", "2", "3"] {
                s.create_page(n, PageType::SchematicMultiLine, "", "B1", "")
                    .unwrap();
            }
        }
        project_with_pages(&mut h, tmp.path(), &["1"]);
        h.state_mut()
            .run("page.copy_from_project", &mut ActionContext::new());
        h.run_steps(4);
        let source = |h: &Checked| match &h.state().state.dialog {
            Some(Dialog::CopyFromProject(d)) => d.path.clone(),
            other => panic!("copy dialog expected, got {other:?}"),
        };
        assert!(
            source(&h).ends_with("P.ssch"),
            "starts on the current project"
        );
        h.get_by_role_and_label(Role::ComboBox, "Source project")
            .click_accesskit();
        h.run_steps(3);
        // The navigator lists the other project "B" too: take the pop-up's entry.
        h.get_all_by_label("B")
            .max_by(|a, b| a.rect().min.x.total_cmp(&b.rect().min.x))
            .unwrap()
            .click_accesskit();
        h.run_steps(4);
        assert!(source(&h).ends_with("B.ssch"));
        h.get_by_label("=B1").click_accesskit(); // the structure level picks its pages
        h.run();
        h.get_by_label("=B1/3").click_accesskit(); // and one is dropped again
        h.run();
        h.get_all_by_label("Copy").last().unwrap().click_accesskit(); // the ribbon has one too
        h.run_steps(4);
        assert!(matches!(
            h.state().state.dialog,
            Some(Dialog::PastePages(_))
        ));
        h.get_by_label("OK").click();
        h.run();
        let s = &h.state().state;
        let st = &s.page_structure;
        let names: Vec<String> = seized_core::page::pages(&s.session().unwrap().doc, st)
            .iter()
            .map(|p| p.full_name(st))
            .collect();
        assert_eq!(names, ["=A1/1", "=B1/1", "=B1/2"]);
    }

    /// A project with pages 1–4 in locations K1, K2, K1, K2 and a page filter
    /// "K1 pages" (location designation = K1, quick input) stored with the project.
    fn filtered_project(h: &mut Checked, dir: &std::path::Path) {
        use seized_core::filter::{Criterion, Filter, Operator, Row};
        let s = &mut h.state_mut().state;
        s.create_project(dir, "P").unwrap();
        for (n, loc) in [("1", "K1"), ("2", "K2"), ("3", "K1"), ("4", "K2")] {
            s.create_page(n, PageType::SchematicMultiLine, "", "A1", loc)
                .unwrap();
        }
        let mut c = Criterion::new("location_designation", Operator::Equal, "K1");
        c.quick_input = true;
        let f = Filter {
            rows: vec![Row::Criterion(c)],
        };
        s.page_filter
            .schemes
            .create(
                "K1 pages",
                "",
                seized_core::scheme::SchemeOrigin::Project,
                f.to_values(),
            )
            .unwrap();
        h.run();
    }

    #[test]
    fn page_filter_hides_pages_and_page_down_skips_them() {
        // PAGE-010 acceptance: activate a filter; only matching pages show and Page Down
        // skips the others.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        filtered_project(&mut h, tmp.path());
        let s = &mut h.state_mut().state;
        s.activate_page_filter(Some("K1 pages")).unwrap();
        let id = |s: &AppState, n: &str| {
            let st = &s.page_structure;
            seized_core::page::pages(&s.session().unwrap().doc, st)
                .into_iter()
                .find(|p| p.name() == n)
                .unwrap()
                .id()
        };
        let one = id(s, "1");
        s.open_page(one);
        s.step_page(1).unwrap();
        assert_eq!(s.selected_page, Some(id(s, "3")), "2 is filtered out");
        s.step_page(1).unwrap();
        assert_eq!(
            s.selected_page,
            Some(id(s, "3")),
            "4 too: stays on the last"
        );
        assert_eq!(
            s.settings.text("user.filter.pages"),
            "K1 pages",
            "remembered"
        );
        h.run();
        assert!(h.query_by_label("+K2").is_none(), "K2 group hidden");
        assert!(h.query_by_label("+K1").is_some());
        // Deactivating shows everything again.
        h.state_mut().state.activate_page_filter(None).unwrap();
        h.run();
        assert!(h.query_by_label("+K2").is_some());
    }

    #[test]
    fn quick_input_changes_the_filter_value() {
        // UI-023: a value typed in the quick-input field filters at once and is written
        // back into the filter scheme.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        filtered_project(&mut h, tmp.path());
        h.state_mut()
            .state
            .activate_page_filter(Some("K1 pages"))
            .unwrap();
        h.run();
        assert!(h.query_by_label("+K2").is_none());
        h.get_by_role_and_label(Role::TextInput, "location_designation =")
            .focus();
        h.run();
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.run();
        h.get_by_role_and_label(Role::TextInput, "location_designation =")
            .type_text("K2");
        h.run();
        h.key_press(egui::Key::Enter);
        h.run();
        h.run();
        assert!(h.query_by_label("+K2").is_some());
        assert!(h.query_by_label("+K1").is_none());
        let s = &h.state().state;
        let stored = seized_core::filter::Filter::from_values(
            &s.page_filter.schemes.get("K1 pages").unwrap().values,
        )
        .unwrap();
        let seized_core::filter::Row::Criterion(c) = &stored.rows[0] else {
            panic!("criterion")
        };
        assert_eq!(c.value, "K2", "written back to the scheme");
    }

    #[test]
    fn filter_dialog_builds_and_activates_a_filter() {
        // UI-024: the dialog adds criteria and saves them as a new scheme.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        filtered_project(&mut h, tmp.path());
        h.get_by_label("…").click();
        h.run();
        h.get_by_label("Add criterion").click();
        // The window grows with its new row over a few frames.
        h.run_steps(8);
        // The main window has "Name" fields too: set the dialog's name directly.
        h.state_mut().state.filter_dialog.as_mut().unwrap().name = "Mine".into();
        h.get_by_label("New…").click();
        h.run();
        h.get_by_label("OK").click();
        h.run();
        let s = &h.state().state;
        assert!(
            s.filter_dialog.is_none(),
            "{:?}",
            s.filter_dialog.as_ref().map(|d| &d.message)
        );
        assert_eq!(
            s.page_filter.active.as_ref().map(|(n, _)| n.as_str()),
            Some("Mine")
        );
        assert_eq!(s.page_filter.filter().unwrap().rows.len(), 1);
    }

    #[test]
    fn identifier_picker_fills_the_structure_field() {
        // PDAT-013: the picker lists the block's identifiers, a filter narrows them, and the
        // choice goes into the dialog's field.
        use seized_core::filter::{Criterion, Filter, Operator, Row};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        filtered_project(&mut h, tmp.path());
        let s = &mut h.state_mut().state;
        let f = Filter {
            rows: vec![Row::Criterion(Criterion::new(
                seized_core::identifier_db::IDENTIFIER_KEY,
                Operator::Equal,
                "K2",
            ))],
        };
        s.identifier_filter
            .schemes
            .create(
                "Only K2",
                "",
                seized_core::scheme::SchemeOrigin::User,
                f.to_values(),
            )
            .unwrap();
        s.dialog = Some(s.new_page_dialog(PageType::SchematicMultiLine));
        h.run();
        h.get_all_by_label("…").nth(2).unwrap().click();
        h.run();
        let picker = (Role::Window, "Select identifier: Location designation");
        let listed = |h: &Checked, id: &str| {
            h.get_by_role_and_label(picker.0, picker.1)
                .query_by_label(id)
                .is_some()
        };
        assert!(listed(&h, "K1") && listed(&h, "K2"));
        h.state_mut()
            .state
            .identifier_filter
            .activate(Some("Only K2"))
            .unwrap();
        h.run();
        assert!(!listed(&h, "K1"), "filtered");
        h.get_by_role_and_label(picker.0, picker.1)
            .get_by_label("K2")
            .click();
        h.run();
        h.get_by_label("Select").click();
        h.run();
        h.run();
        match &h.state().state.dialog {
            Some(Dialog::NewPage { structure, .. }) => assert!(
                structure.iter().any(|(b, v)| *b
                    == seized_core::identifier::Block::LocationDesignation
                    && v == "K2"),
                "{structure:?}"
            ),
            other => panic!("new page dialog expected, got {other:?}"),
        }
    }

    #[test]
    fn the_object_identifier_is_picked_from_another_blocks_identifiers() {
        // PDAT-013: for the object identifier the picker lists blocks first; the identifier
        // picked comes back with its block's sign (ADR-0026).
        use seized_core::identifier::Block;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        filtered_project(&mut h, tmp.path());
        h.state_mut().state.identifier_picker = Some(crate::filter_ui::IdentifierPicker::new(
            Block::ObjectIdentifier,
        ));
        h.run();
        let picker = || (Role::Window, "Select identifier: Object identifier");
        h.get_by_role_and_label(picker().0, picker().1)
            .get_by_label("Location designation")
            .click();
        h.run();
        h.get_by_role_and_label(picker().0, picker().1)
            .get_by_label("K2")
            .click();
        h.run();
        h.get_by_label("Select").click();
        h.run();
        let sign = h
            .state()
            .state
            .page_structure
            .syntax
            .sign(Block::LocationDesignation)
            .to_string();
        assert_eq!(
            h.state().state.picked_identifier,
            Some((Block::ObjectIdentifier, format!("{sign}K2")))
        );
    }

    #[test]
    fn facing_symbols_connect_and_a_move_disconnects_them() {
        // CON-001 acceptance: two symbols with facing connection points get a line and a
        // connection; moved out of alignment, both go. DEV-022: placing connects at once.
        // GED-019: quick snap pulls the next symbol onto the line.
        use seized_core::connection;
        let tmp = tempfile::tempdir().unwrap();
        // Wide enough for the status bar with a command's prompt in it.
        let mut h = harness_sized(tmp.path(), 2200.0);
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = h.state().state.open_pages()[0];
        let place_coil = |h: &mut Checked| {
            h.state_mut()
                .state
                .start_tool(crate::tools::Tool::PlaceSymbol {
                    library: seized_core::symbol_starter::NAME.into(),
                    number: 1,
                    variant: seized_core::symbol::VariantName::A,
                    ctrl_travel: 0.0,
                    first: None,
                    existing: Vec::new(),
                });
            h.run();
        };
        let count =
            |h: &Checked| connection::connections(&h.state().state.session().unwrap().doc).count();
        let lines = |h: &Checked| {
            h.state()
                .state
                .page_content(page)
                .unwrap()
                .connections
                .len()
        };
        place_coil(&mut h);
        for y in [200.0, 160.0] {
            click_page_at(&mut h, 100.0, y);
            h.key_press(egui::Key::Enter); // the properties dialog after placing
            h.run();
        }
        assert_eq!((count(&h), lines(&h)), (1, 1), "placing connects at once");
        // Quick snap: off by default; on, Q held pulls the third coil onto the column.
        h.get_by_label("Quick snap: Off").click();
        h.run();
        assert!(h.state().state.quick_snap);
        h.event(egui::Event::Key {
            key: egui::Key::Q,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });
        h.event(egui::Event::PointerMoved(
            h.state().state.canvas.screen_of(egui::pos2(101.0, 120.0)),
        ));
        h.run();
        let snapped = h.state().state.canvas.snap_target;
        assert_eq!(
            snapped.map(|t| t.1),
            Some(crate::snap::SnapKind::QuickSnap),
            "{snapped:?}"
        );
        // Pulled onto the column; the row stays where the mouse is.
        let at = snapped.unwrap().0;
        assert!(
            (at.x - 100.0).abs() < 1e-6 && (at.y - 120.0).abs() < 0.5,
            "{at:?}"
        );
        h.event(egui::Event::Key {
            key: egui::Key::Q,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });
        h.key_press(egui::Key::Escape);
        h.run();
        // Dragging the lower coil sideways removes the line and the connection.
        click_page_at(&mut h, 103.0, 156.0);
        assert_eq!(h.state().state.element_selection.ids.len(), 1);
        let screen =
            |h: &Checked, x: f32, y: f32| h.state().state.canvas.screen_of(egui::pos2(x, y));
        let (a, b) = (screen(&h, 103.0, 156.0), screen(&h, 123.0, 156.0));
        drag(&mut h, a, b, egui::Modifiers::NONE);
        assert_eq!((count(&h), lines(&h)), (0, 0), "out of alignment");
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        h.run();
        assert_eq!((count(&h), lines(&h)), (1, 1), "undo reconnects");
    }

    #[test]
    fn out_of_date_connections_show_in_the_status_bar_until_updated() {
        // UI-012 acceptance: "#" and "*" appear for a stale connection and go with the
        // update (CON-036, Project data > Update connections).
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = h.state().state.open_pages()[0];
        let s = &mut h.state_mut().state;
        s.set_setting(
            seized_core::connection::AUTO_UPDATE_SETTING,
            seized_core::value::Value::Bool(false),
        )
        .unwrap();
        for y in [200.0, 160.0] {
            s.place_symbol(
                page,
                seized_geom::pt(100.0, y),
                seized_core::symbol_starter::NAME,
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        }
        h.run();
        h.get_by_label("#*");
        h.get_by_label("Project data").click();
        h.run();
        h.get_by_label("Update connections").click();
        h.run();
        assert!(h.query_by_label("#*").is_none());
        let doc = &h.state().state.session().unwrap().doc;
        assert_eq!(seized_core::connection::connections(doc).count(), 1);
    }

    #[test]
    fn ribbon_and_quick_access_show_command_icons() {
        // ADR-0041: ribbon buttons and the quick access toolbar draw their commands' icons;
        // the label stays the button's name.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let drawn = crate::icons::drawn(&h.ctx);
        for id in ["edit.undo", "edit.redo", "edit.copy", "page.new"] {
            assert!(drawn.contains(&id), "{id} not drawn: {drawn:?}");
        }
        h.get_by_label("Copy");
        // UI-020: the page navigator shows each page's type as an icon.
        assert!(
            h.query_all_by_label("Schematic multi-line")
                .next()
                .is_some(),
            "page type icon"
        );
    }

    /// A double-click at page point (x, y) mm in the current page's editor.
    fn double_click_page_at(h: &mut Checked, x: f32, y: f32) {
        let at = h.state().state.canvas.screen_of(egui::pos2(x, y));
        double_click_at(h, at);
    }

    /// Two quick clicks at `at` on the screen.
    fn double_click_at(h: &mut Checked, at: egui::Pos2) {
        h.input_mut().events.push(egui::Event::PointerMoved(at));
        h.step();
        // Apart from the clicks before: the clock stands still between frames, and a third
        // click at once would make a triple-click.
        let t0 = h.ctx.input(|i| i.time) + 1.0;
        for k in 1..=2 {
            h.input_mut().time = Some(t0 + 0.1 * f64::from(k));
            for pressed in [true, false] {
                h.input_mut().events.push(egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            h.step();
        }
        h.run();
    }

    #[test]
    fn definition_points_give_connections_their_data_and_turn_them_round() {
        // CON-027: a click on a line places a definition point and opens its properties;
        // OK gives the connection its data (CON-026); a double-click opens them again;
        // Exchange source and target turns the connection round (CON-025).
        use seized_core::connection::{self, ConnectionRef};
        use seized_core::connection_data as cd;
        use seized_core::symbol::VariantName;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness_sized(tmp.path(), 2200.0);
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = {
            let s = &mut h.state_mut().state;
            let page = s.open_pages()[0];
            for y in [200.0, 170.0] {
                s.place_symbol(page, pt(100.0, y), "IEC_Symbol", 1, VariantName::A)
                    .unwrap();
            }
            page
        };
        h.run();
        let doc = |h: &Checked| h.state().state.session().unwrap().doc.clone();
        let the_connection = |h: &Checked| {
            let d = doc(h);
            let all: Vec<_> = connection::connections(&d).map(|c| c.0.clone()).collect();
            assert_eq!(all.len(), 1);
            all[0].clone()
        };
        h.state_mut().run(
            "insert.connection_definition_point",
            &mut ActionContext::new(),
        );
        h.run();
        click_page_at(&mut h, 101.0, 182.0);
        match &mut h.state_mut().state.dialog {
            Some(crate::state::Dialog::DefinitionPoint(d)) => {
                d.cross_section = "1.5".into();
                d.cross_unit = cd::CrossSectionUnit::Mm2;
                d.color = "BK".into();
            }
            other => panic!("the properties open: {:?}", other.is_some()),
        }
        h.run();
        // Ctrl+N's button: the next free designation.
        h.get_by_label("Next free").click();
        h.run();
        h.get_by_label("OK").click();
        h.run();
        let c = the_connection(&h);
        assert_eq!(c.text(cd::DESIGNATION_KEY), "1");
        assert_eq!(c.text(cd::CROSS_SECTION_KEY), "1.5");
        let points: Vec<_> = seized_core::definition_point::on_page(&doc(&h), page)
            .map(|o| o.id)
            .collect();
        assert_eq!(points.len(), 1);
        h.key_press(egui::Key::Escape);
        h.run();
        double_click_page_at(&mut h, 100.0, 182.0);
        match &h.state().state.dialog {
            Some(crate::state::Dialog::DefinitionPoint(d)) => {
                assert_eq!(d.designation, "1");
                assert_eq!(d.color, "BK");
            }
            other => panic!("the properties open again: {:?}", other.is_some()),
        }
        h.get_by_label("Cancel").click();
        h.run();
        let before = ConnectionRef(&the_connection(&h)).source();
        {
            let s = &mut h.state_mut().state;
            s.element_selection.page = Some(page);
            s.element_selection.ids = points.iter().copied().collect();
        }
        h.state_mut()
            .run("edit.exchange_source_target", &mut ActionContext::new());
        h.run();
        let after = the_connection(&h);
        assert!(ConnectionRef(&after).exchanged());
        assert_eq!(ConnectionRef(&after).target(), before);
        // GED-071: the designation edited directly in its placed text.
        {
            let s = &mut h.state_mut().state;
            let placed = seized_io::scene::PlacedRef {
                property: cd::DESIGNATION_KEY.into(),
                slot: 0,
                index: 0,
            };
            assert!(s.start_direct_edit(points[0], Some(placed)));
            s.direct_edit.as_mut().unwrap().text = "W9".into();
            s.finish_direct_edit(true).unwrap();
        }
        h.run();
        assert_eq!(the_connection(&h).text(cd::DESIGNATION_KEY), "W9");
    }

    #[test]
    fn the_connections_navigator_lists_places_and_edits_connections() {
        // CON-039 acceptance: a connection is listed twice in the tree. CON-035 acceptance:
        // Delete placement of a definition point leaves an unplaced connection with its
        // data; Place puts it back on a line. CON-044 acceptance: a property edited in the
        // navigator's dialog places a definition point. CON-033: New.
        use seized_core::connection::{self, Administration};
        use seized_core::connection_data as cd;
        use seized_core::symbol::VariantName;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness_sized(tmp.path(), 2200.0);
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = {
            let s = &mut h.state_mut().state;
            let page = s.open_pages()[0];
            for y in [200.0, 170.0] {
                s.place_symbol(page, pt(100.0, y), "IEC_Symbol", 1, VariantName::A)
                    .unwrap();
            }
            page
        };
        h.run();
        h.state_mut()
            .run("data.connections_navigator", &mut ActionContext::new());
        h.run();
        let rows = h.state().state.connection_rows();
        assert_eq!(rows.len(), 1);
        let label = crate::connection_nav::row_label(&rows[0]);
        assert_eq!(
            h.query_all_by_label(&label).count(),
            2,
            "under source and target"
        );
        // Properties of the placed connection: a cross-section places a definition point.
        let id = rows[0].id;
        h.state_mut().state.open_connection(id);
        // The dialog's grid sizes its columns over a few frames.
        h.run_steps(8);
        match &mut h.state_mut().state.dialog {
            Some(crate::state::Dialog::DefinitionPoint(d)) => {
                assert!(d.connection.as_ref().is_some_and(|c| !c.unplaced));
                d.cross_section = "2.5".into();
                d.designation = "W1".into();
            }
            other => panic!("the connection's properties: {:?}", other.is_some()),
        }
        h.get_by_label("OK").click();
        h.run();
        let doc = |h: &Checked| h.state().state.session().unwrap().doc.clone();
        let points: Vec<_> = seized_core::definition_point::on_page(&doc(&h), page)
            .map(|o| o.id)
            .collect();
        assert_eq!(points.len(), 1);
        assert_eq!(doc(&h).get(id).unwrap().text(cd::DESIGNATION_KEY), "W1");
        // Delete placement of the definition point.
        {
            let s = &mut h.state_mut().state;
            s.element_selection.page = Some(page);
            s.element_selection.ids = points.iter().copied().collect();
        }
        h.state_mut()
            .run("edit.delete_placement", &mut ActionContext::new());
        h.run();
        let unplaced: Vec<_> = connection::connections(&doc(&h))
            .filter(|c| c.administration() == Administration::Unplaced)
            .map(|c| (c.0.id, c.0.text(cd::DESIGNATION_KEY).to_string()))
            .collect();
        assert_eq!(unplaced.len(), 1);
        assert_eq!(unplaced[0].1, "W1");
        // The list sorts by type of administration (CON-029).
        h.state_mut().state.connection_nav.mode.list = true;
        h.run();
        let rows = h.state().state.connection_rows();
        let i = h.state().state.i18n.clone();
        let cells: Vec<Vec<String>> = rows
            .iter()
            .map(|r| {
                (0..crate::connection_nav::COLUMNS.len())
                    .map(|c| r.cell(&i, c))
                    .collect()
            })
            .collect();
        let first = crate::nav_list::order(&cells, Some((6, true)))[0];
        assert_eq!(rows[first].administration, Administration::Unplaced);
        // Place it back on the line.
        h.state_mut()
            .state
            .start_placing_connections(vec![unplaced[0].0])
            .unwrap();
        h.run();
        click_page_at(&mut h, 100.0, 182.0);
        let d = doc(&h);
        assert!(connection::connections(&d).all(|c| c.administration() == Administration::Placed));
        assert_eq!(
            connection::connections(&d)
                .next()
                .unwrap()
                .0
                .text(cd::DESIGNATION_KEY),
            "W1"
        );
        // New: an unplaced connection between two points.
        let ends: Vec<_> = connection::connections(&d)
            .next()
            .map(|c| [c.source(), c.target()])
            .unwrap()
            .to_vec();
        let dialog = crate::connection_nav::NewDialog {
            definition: String::new(),
            source: ends[0],
            target: ends[1],
        };
        h.state_mut().state.dialog = Some(crate::state::Dialog::NewConnection(Box::new(dialog)));
        h.run();
        h.get_by_label("OK").click();
        h.run();
        assert_eq!(
            connection::connections(&doc(&h))
                .filter(|c| c.administration() == Administration::Unplaced)
                .count(),
            1
        );
    }

    #[test]
    fn placing_from_the_device_navigator_offers_the_representation_type() {
        // CON-022: the Place device options set the representation type of the functions.
        use seized_core::function::{Function, Representation};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness_sized(tmp.path(), 2200.0);
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let f = {
            let s = &mut h.state_mut().state;
            let page = s.open_pages()[0];
            let id = s
                .place_symbol(
                    page,
                    seized_geom::pt(100.0, 200.0),
                    "IEC_Symbol",
                    1,
                    seized_core::symbol::VariantName::A,
                )
                .unwrap();
            s.delete_placements(&[id]).unwrap();
            id
        };
        h.state_mut().state.dialog = Some(crate::state::Dialog::PlaceDevice(
            crate::device_nav::PlaceDeviceDialog {
                ids: vec![f],
                representation: Some(Representation::SingleLine),
                ..Default::default()
            },
        ));
        h.run();
        h.get_by_label("OK").click();
        h.run();
        let s = &h.state().state;
        let o = s.session().unwrap().doc.get(f).unwrap().clone();
        assert_eq!(Function(&o).representation(), Representation::SingleLine);
        assert!(matches!(
            s.dialog,
            Some(crate::state::Dialog::SymbolSelect(_))
        ));
    }

    #[test]
    fn interruption_points_join_connections_across_pages() {
        // CON-016 acceptance; CON-017: each placement opens the properties; CON-020: the
        // navigator lists the points under their name; CON-021: the sort dialog.
        use seized_core::connection;
        use seized_core::symbol::{Direction, VariantName};
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness_sized(tmp.path(), 2200.0);
        project_with_pages(&mut h, tmp.path(), &["1", "2"]);
        let pages: Vec<seized_core::object::ObjectId> = {
            let s = &h.state().state;
            let doc = &s.session().unwrap().doc;
            let mut v: Vec<_> = doc
                .of_class(seized_core::props::class::PAGE)
                .map(|p| (p.text("page_name").to_string(), p.id))
                .collect();
            v.sort();
            v.into_iter().map(|(_, id)| id).collect()
        };
        for (k, (page, d, variant)) in [
            (pages[0], Direction::Down, VariantName::A),
            (pages[1], Direction::Up, VariantName::C),
        ]
        .into_iter()
        .enumerate()
        {
            let s = &mut h.state_mut().state;
            let id = s
                .place_symbol(
                    page,
                    pt(100.0 + 40.0 * k as f64, 200.0),
                    "IEC_Symbol",
                    1,
                    VariantName::A,
                )
                .unwrap();
            let doc = &s.session().unwrap().doc;
            let (_, v) = seized_core::component::placed_variant(doc, doc.get(id).unwrap()).unwrap();
            let at = v.points.iter().find(|p| p.direction == d).unwrap().at;
            let dy = if d == Direction::Down { -20.0 } else { 20.0 };
            s.place_interruption_point(
                page,
                pt(at.x, at.y + dy),
                &seized_core::interruption::Placement::new(variant, Vec::new()),
            )
            .unwrap();
            match &mut s.dialog {
                Some(crate::state::Dialog::InterruptionPoint(d)) => d.displayed = "L1".into(),
                other => panic!("the properties open: {:?}", other.is_some()),
            }
            h.run_steps(8);
            h.get_by_label("OK").click();
            h.run();
        }
        let doc = |h: &Checked| h.state().state.session().unwrap().doc.clone();
        let d = doc(&h);
        assert_eq!(connection::connections(&d).count(), 1);
        assert_eq!(connection::connections(&d).next().unwrap().pages().len(), 2);
        // The navigator lists both under L1; the sort dialog opens from it.
        h.state_mut()
            .run("data.interruption_points", &mut ActionContext::new());
        h.run();
        let l1 = h.query_all_by_label_contains("L1").count();
        assert!(l1 >= 1, "the navigator names L1");
        let first = seized_core::interruption::all(&d).next().unwrap().id;
        h.state_mut().state.open_sort_interruption_points(first);
        h.run_steps(4);
        h.get_by_label("Sort graphically").click();
        h.run();
        h.get_by_label("OK").click();
        h.run();
        assert!(h.state().state.dialog.is_none());
    }

    #[test]
    fn potentials_are_placed_assigned_tracked_and_carry_designations() {
        // CON-049: a potential definition point on a line opens its properties; CON-050: a
        // project-wide update assigns the potential, tracking highlights it; CON-051: the
        // navigator lists it; CON-009: a designation changed by hand is offered to the
        // potential's other connections.
        use seized_core::connection;
        use seized_core::potential as pt;
        use seized_core::symbol::VariantName;
        use seized_geom::pt as p;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness_sized(tmp.path(), 2200.0);
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = {
            let s = &mut h.state_mut().state;
            s.settings
                .set(
                    crate::potential_ui::CARRY_SETTING,
                    seized_core::value::Value::Bool(true),
                )
                .unwrap();
            let page = s.open_pages()[0];
            for x in [100.0, 140.0] {
                for y in [200.0, 170.0] {
                    s.place_symbol(page, p(x, y), "IEC_Symbol", 1, VariantName::A)
                        .unwrap();
                }
            }
            page
        };
        h.run();
        h.state_mut().state.start_potential_points(false);
        h.run();
        click_page_with(&mut h, 101.0, 182.0, egui::Modifiers::NONE);
        h.run_steps(8);
        match &mut h.state_mut().state.dialog {
            Some(crate::state::Dialog::PotentialPoint(d)) => d.potential = "L1".into(),
            other => panic!("the properties open: {:?}", other.is_some()),
        }
        h.run_steps(8);
        h.get_by_label("OK").click();
        h.run();
        h.key_press(egui::Key::Escape);
        h.run();
        let doc = |h: &Checked| h.state().state.session().unwrap().doc.clone();
        // CON-051: Place in the navigator puts L1 on the second line, without the dialog.
        let l1 = pt::on_page(&doc(&h), page).next().unwrap().id;
        h.state_mut().state.place_potential_like(l1).unwrap();
        h.run();
        click_page_with(&mut h, 141.0, 182.0, egui::Modifiers::NONE);
        h.run_steps(4);
        assert!(
            h.state().state.dialog.is_none(),
            "no dialog for a placed copy"
        );
        h.key_press(egui::Key::Escape);
        h.run();
        assert!(pt::on_page(&doc(&h), page).all(|o| o.text(pt::NAME_KEY) == "L1"));
        assert_eq!(pt::on_page(&doc(&h), page).count(), 2);
        h.state_mut().state.update_connections(false).unwrap();
        h.run();
        let d = doc(&h);
        assert!(connection::connections(&d).all(|c| c.0.text(pt::NAME_KEY) == "L1"));
        // Tracking: a click on a line highlights L1.
        h.state_mut()
            .state
            .start_tracking(crate::potential_ui::Tracked::Potential);
        h.run();
        click_page_at(&mut h, 100.0, 185.0);
        assert_eq!(
            h.state().state.highlight.as_ref().map(|x| x.name.clone()),
            Some("L1".to_string())
        );
        // CON-050: drawn in the potential tracking colour of the user settings.
        let white = seized_core::color::Background::White;
        let (lines, color) = h.state().state.tracking_preview(page, white);
        assert!(!lines.is_empty());
        assert_eq!(color, crate::color_ui::color32(1, white));
        h.state_mut()
            .state
            .settings
            .set(
                pt::POTENTIAL_TRACKING_COLOR_SETTING,
                seized_core::value::Value::Int(5),
            )
            .unwrap();
        assert_eq!(
            h.state().state.tracking_preview(page, white).1,
            crate::color_ui::color32(5, white)
        );
        h.key_press(egui::Key::Escape);
        h.run();
        // The navigator.
        h.state_mut()
            .run("data.potentials", &mut ActionContext::new());
        h.run();
        assert!(h.query_all_by_label_contains("L1").count() >= 1);
        // Carry over: W5 at one connection is offered to the other.
        let first = connection::connections(&d).next().unwrap().0.id;
        h.state_mut().state.open_connection(first);
        h.run_steps(8);
        match &mut h.state_mut().state.dialog {
            Some(crate::state::Dialog::DefinitionPoint(d)) => d.designation = "W5".into(),
            other => panic!("the connection's properties: {:?}", other.is_some()),
        }
        h.get_by_label("OK").click();
        h.run();
        assert!(matches!(
            h.state().state.dialog,
            Some(crate::state::Dialog::CarryDesignation { .. })
        ));
        h.get_by_label("Carry over").click();
        h.run();
        let d = doc(&h);
        assert!(
            connection::connections(&d).all(|c| c.0.text("connection_designation") == "W5"),
            "both connections carry W5"
        );
    }

    #[test]
    fn the_connection_tables_are_edited_in_their_dialog() {
        // CON-030, CON-032: the project's colour and cross-section tables.
        use seized_core::connection_data as cd;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness_sized(tmp.path(), 2200.0);
        project_with_pages(&mut h, tmp.path(), &["1"]);
        h.state_mut()
            .run("data.connection_tables", &mut ActionContext::new());
        h.run();
        match &mut h.state_mut().state.dialog {
            Some(crate::state::Dialog::ConnectionTables(d)) => {
                d.colors.push(cd::ColorEntry {
                    code: "XX".into(),
                    name: Default::default(),
                    display: 1,
                });
            }
            other => panic!("the tables open: {:?}", other.is_some()),
        }
        h.get_by_label("Cross-sections / diameters").click();
        h.run();
        h.get_by_label("OK").click();
        h.run();
        let s = &h.state().state;
        let colors = cd::parse_color_table(&s.settings.text(cd::COLOR_TABLE_SETTING));
        assert_eq!(colors.last().unwrap().code, "XX");
        assert!(s.dialog.is_none());
    }

    #[test]
    fn junctions_are_inserted_with_their_prompt_and_changed_from_their_variant_list() {
        // CON-009 acceptance: in the mixed mode inserting a T-node always prompts. CON-004:
        // T-node right, variant 3: the coil reached through the angle has the coil above as
        // first target and the one below as second. CON-007: a double-click lists the
        // variants; variant 1 rewires it.
        use seized_core::connection::{self, End};
        use seized_core::connection_symbol as cs;
        use seized_core::object::ObjectId;
        use seized_core::symbol::VariantName;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness_sized(tmp.path(), 2200.0);
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let (page, [k1, k2, k3]) = {
            let s = &mut h.state_mut().state;
            s.settings
                .set(
                    cs::DRAW_JUNCTIONS_SETTING,
                    seized_core::value::Value::Text(cs::DRAW_EITHER.into()),
                )
                .unwrap();
            let page = s.open_pages()[0];
            let mut coil = |x, y| {
                s.place_symbol(page, pt(x, y), "IEC_Symbol", 1, VariantName::A)
                    .unwrap()
            };
            (
                page,
                [coil(100.0, 200.0), coil(100.0, 170.0), coil(120.0, 170.0)],
            )
        };
        h.run();
        let doc = |h: &Checked| h.state().state.session().unwrap().doc.clone();
        let joined = |h: &Checked| {
            let d = doc(h);
            let mut v: Vec<(ObjectId, ObjectId)> = connection::connections(&d)
                .map(|c| {
                    let (a, b) = (c.source().unwrap().function, c.target().unwrap().function);
                    (a.min(b), a.max(b))
                })
                .collect();
            v.sort();
            v
        };
        let pair = |a: ObjectId, b: ObjectId| (a.min(b), a.max(b));
        // The T-node: the prompt follows the click.
        h.state_mut()
            .run("insert.t_node", &mut ActionContext::new());
        h.run();
        click_page_at(&mut h, 100.0, 180.0);
        assert!(matches!(
            h.state().state.dialog,
            Some(crate::state::Dialog::Junction(_))
        ));
        h.get_by_label("A (above, below, right)").click();
        h.run();
        h.get_by_label("Variant 3: from right: above, below")
            .click();
        h.run();
        h.get_by_label("OK").click();
        h.run();
        // The angle turns the T-node's stem down to K3.
        h.key_press(egui::Key::Escape);
        h.run();
        h.state_mut().run("insert.angle", &mut ActionContext::new());
        h.run();
        click_page_at(&mut h, 120.0, 180.0);
        h.get_by_label("C (left, below)").click();
        h.run();
        h.get_by_label("OK").click();
        h.run();
        h.key_press(egui::Key::Escape);
        h.run();
        let mut want = vec![pair(k3, k1), pair(k3, k2)];
        want.sort();
        assert_eq!(joined(&h), want);
        let d = doc(&h);
        assert_eq!(
            connection::targets_from(
                &d,
                page,
                End {
                    function: k3,
                    point: 1
                }
            ),
            [
                End {
                    function: k1,
                    point: 2
                },
                End {
                    function: k2,
                    point: 1
                }
            ],
            "the first target above, the second below"
        );
        // The variant list on double-click.
        double_click_page_at(&mut h, 100.0, 180.0);
        h.get_by_label("Variant 1: from above: below, right")
            .click();
        h.run();
        h.get_by_label("OK").click();
        h.run();
        let mut want = vec![pair(k1, k2), pair(k1, k3)];
        want.sort();
        assert_eq!(joined(&h), want);
        let t = doc(&h)
            .children(page)
            .find(|o| o.class == cs::CLASS && cs::ConnectionSymbol(o).target_variant() == 1)
            .map(|o| o.id);
        assert!(t.is_some(), "one undo step changed it in place");
    }

    #[test]
    fn multi_connect_places_and_connects_a_symbol_under_every_stack() {
        // DEV-022 acceptance: press-drag across three vertical stacks: three symbols
        // placed, no dialog, connected.
        use seized_core::connection;
        use seized_core::symbol::VariantName;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness_sized(tmp.path(), 2200.0);
        project_with_pages(&mut h, tmp.path(), &["1"]);
        {
            let s = &mut h.state_mut().state;
            let page = s.open_pages()[0];
            for x in [100.0, 120.0, 140.0] {
                s.place_symbol(page, pt(x, 200.0), "IEC_Symbol", 1, VariantName::A)
                    .unwrap();
            }
            s.start_tool(crate::tools::Tool::PlaceSymbol {
                library: seized_core::symbol_starter::NAME.into(),
                number: 1,
                variant: VariantName::A,
                ctrl_travel: 0.0,
                first: None,
                existing: Vec::new(),
            });
        }
        h.run();
        let screen = |h: &Checked, x, y| h.state().state.canvas.screen_of(egui::pos2(x, y));
        let (from, to) = (screen(&h, 92.0, 160.0), screen(&h, 148.0, 160.0));
        drag(&mut h, from, to, egui::Modifiers::NONE);
        let s = &h.state().state;
        assert!(s.dialog.is_none(), "no properties dialog");
        let doc = &s.session().unwrap().doc;
        assert_eq!(doc.of_class(seized_core::function::CLASS).count(), 6);
        assert_eq!(connection::connections(doc).count(), 3);
        assert!(s.tools.active.is_running(), "placing goes on");
    }

    #[test]
    fn break_points_and_diagonal_connections_are_drawn_with_clicks() {
        // CON-008 acceptance: a break point on the line removes line and connection.
        // CON-011 acceptance: a diagonal connection by two clicks connects over the diagonal.
        use seized_core::connection;
        use seized_core::symbol::VariantName;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness_sized(tmp.path(), 2200.0);
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = {
            let s = &mut h.state_mut().state;
            let page = s.open_pages()[0];
            for (x, y) in [
                (100.0, 200.0),
                (100.0, 160.0),
                (140.0, 200.0),
                (160.0, 152.0),
            ] {
                s.place_symbol(page, pt(x, y), "IEC_Symbol", 1, VariantName::A)
                    .unwrap();
            }
            page
        };
        h.run();
        let count =
            |h: &Checked| connection::connections(&h.state().state.session().unwrap().doc).count();
        assert_eq!(count(&h), 1);
        h.state_mut()
            .run("insert.break_point", &mut ActionContext::new());
        h.run();
        click_page_at(&mut h, 100.5, 176.0);
        assert_eq!(count(&h), 0);
        assert!(
            h.state()
                .state
                .page_content(page)
                .unwrap()
                .connections
                .is_empty()
        );
        h.key_press(egui::Key::Escape);
        h.run();
        h.state_mut()
            .run("insert.diagonal_connection", &mut ActionContext::new());
        h.run();
        click_page_at(&mut h, 140.0, 180.0);
        click_page_at(&mut h, 160.0, 160.0);
        h.key_press(egui::Key::Escape);
        h.run();
        assert_eq!(
            count(&h),
            1,
            "the coils at (140, 200) and (160, 152) connect"
        );
    }

    #[test]
    fn the_project_s_junction_display_draws_t_nodes_as_dots() {
        // GED-048, CON-010 acceptance: point wiring draws every T-node as a dot.
        use seized_core::connection_symbol as cs;
        use seized_geom::{Shape, pt};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = {
            let s = &mut h.state_mut().state;
            let page = s.open_pages()[0];
            let p = cs::Placement {
                number: cs::T_NODE,
                variant: seized_core::symbol::VariantName::A,
                target_variant: 3,
                specify_targets: true,
                draw_as_point: false,
            };
            s.place_connection_symbol(page, pt(50.0, 50.0), p).unwrap();
            page
        };
        let dots = |h: &Checked| {
            h.state()
                .state
                .page_content(page)
                .unwrap()
                .items
                .iter()
                .filter(|it| {
                    matches!(it.shape, Shape::Circle { .. })
                        && it.format.fill == seized_core::format::Fill::Solid
                })
                .count()
        };
        assert_eq!(dots(&h), 0, "with its target mark");
        // ADR-0042: picked at its insertion point, which is never drawn as a point.
        let content = h.state().state.page_content(page).unwrap();
        let t = content.hit(pt(50.0, 50.0), 0.5).unwrap().id;
        assert!(content.drawn().any(|it| it.id == t), "its mark is drawn");
        assert!(
            content
                .drawn()
                .all(|it| !matches!(it.shape, Shape::Point { .. })),
            "no point drawn"
        );
        // A break point is invisible: neither drawn nor hit until invisible elements show.
        let line = {
            let s = &mut h.state_mut().state;
            let id = s
                .place_symbol(
                    page,
                    pt(100.0, 100.0),
                    "IEC_Symbol",
                    1,
                    seized_core::symbol::VariantName::A,
                )
                .unwrap();
            s.place_symbol(
                page,
                pt(100.0, 60.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
            let doc = &s.session().unwrap().doc;
            let (_, changes) = cs::interrupt(doc, page, pt(100.0, 80.0), 1.0)
                .unwrap()
                .unwrap();
            s.commit_on_page(page, "break".into(), changes).unwrap();
            id
        };
        let at_break = |h: &Checked| {
            h.state()
                .state
                .page_content(page)
                .unwrap()
                .hit(pt(100.0, 80.0), 0.5)
                .map(|it| it.id)
        };
        assert!(at_break(&h).is_none_or(|id| id == line));
        h.state_mut()
            .state
            .settings
            .set(
                "user.graphics.show_invisible",
                seized_core::value::Value::Bool(true),
            )
            .unwrap();
        let shown = at_break(&h).unwrap();
        assert_ne!(shown, line, "the break point shows and can be picked");
        h.state_mut()
            .state
            .settings
            .set(
                cs::DISPLAY_SETTING,
                seized_core::value::Value::Text(cs::DISPLAY_POINTS.into()),
            )
            .unwrap();
        assert_eq!(dots(&h), 1);
    }

    #[test]
    fn symbols_are_chosen_and_placed_until_cancelled() {
        // DEV-026 acceptance: typing in the direct entry selects the first match. DEV-025:
        // placing repeats until Esc, Tab turns the symbol. DEV-030: each placed coil is a
        // device with a proposed DT, shown on the page without the page's structure.
        use seized_core::component::SymbolRef;
        use seized_core::symbol::VariantName;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = h.state().state.open_pages()[0];
        h.state_mut()
            .run("insert.symbol", &mut ActionContext::new());
        h.run();
        let entry = || (Role::TextInput, "Direct entry");
        h.get_by_role_and_label(entry().0, entry().1).focus();
        h.get_by_role_and_label(entry().0, entry().1)
            .type_text("i:k");
        h.run();
        match &h.state().state.dialog {
            Some(Dialog::SymbolSelect(d)) => {
                assert_eq!(d.selected, Some(("IEC_Symbol".to_string(), 1)));
            }
            other => panic!("symbol selection expected, got {other:?}"),
        }
        h.get_by_label("OK").click();
        h.run();
        assert!(matches!(
            h.state().state.tools.active,
            crate::tools::Tool::PlaceSymbol { .. }
        ));
        click_page_at(&mut h, 100.0, 200.0);
        // DEV-022: a guide line from the first symbol to the cursor helps align a row.
        let preview = h
            .state()
            .state
            .tools
            .active
            .preview(seized_geom::pt(150.0, 200.0), &[]);
        assert!(preview.contains(&seized_geom::Shape::Line {
            a: seized_geom::pt(100.0, 200.0),
            b: seized_geom::pt(150.0, 200.0)
        }));
        // DEV-022: the properties dialog follows each placement; Enter confirms it.
        assert!(matches!(h.state().state.dialog, Some(Dialog::Component(_))));
        h.key_press(egui::Key::Enter);
        h.run();
        assert!(h.state().state.dialog.is_none());
        h.key_press(egui::Key::Tab);
        h.run();
        click_page_at(&mut h, 160.0, 200.0);
        h.key_press(egui::Key::Enter);
        h.run();
        assert!(
            h.state().state.tools.active.is_running(),
            "placing goes on until cancelled"
        );
        h.key_press(egui::Key::Escape);
        h.run();
        assert!(!h.state().state.tools.active.is_running());

        let s = &h.state().state;
        let doc = &s.session().unwrap().doc;
        let placed: Vec<_> = doc
            .children(page)
            .filter(|o| o.class == seized_core::function::CLASS)
            .collect();
        assert_eq!(placed.len(), 2);
        let variants: Vec<VariantName> = placed
            .iter()
            .map(|o| SymbolRef::of(o).unwrap().variant)
            .collect();
        assert!(variants.contains(&VariantName::A) && variants.contains(&VariantName::B));
        let content = s.page_content(page).unwrap();
        let texts: Vec<&str> = content
            .items
            .iter()
            .filter_map(|it| it.text.as_ref())
            .map(|t| t.lines[0].as_str())
            .collect();
        assert!(
            texts.contains(&"-K1") && texts.contains(&"-K2"),
            "{texts:?}"
        );
        assert!(texts.contains(&"A1") && texts.contains(&"A2"), "{texts:?}");
        // Undo takes the last placement back.
        h.state_mut().state.undo(1).unwrap();
        let doc = &h.state().state.session().unwrap().doc;
        assert_eq!(
            doc.children(page)
                .filter(|o| o.class == seized_core::function::CLASS)
                .count(),
            1
        );
    }

    #[test]
    fn the_properties_of_a_component_are_edited_in_its_dialog() {
        // DEV-039: a double-click on a component opens its properties. DEV-042: a typed
        // displayed DT with another location moves the device there. FUN-006: designations
        // one per line. PDAT-005: the new location joins its table. DEV-051: switched to
        // Graphical, the function is no device. FUN-007: logic edits are stored on the
        // function. One undo step takes it all back. DEV-068: a DT breaking the syntax check
        // opens the check dialog.
        use seized_core::function::{Function, Representation};
        use seized_core::point_logic::Potential;
        use seized_core::symbol::VariantName;
        use seized_core::value::Value;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let (page, coil) = {
            let s = &mut h.state_mut().state;
            let page = s.open_pages()[0];
            let id = s
                .place_symbol(page, pt(100.0, 200.0), "IEC_Symbol", 1, VariantName::A)
                .unwrap();
            (page, id)
        };
        h.run();
        // Double-click on the coil's rectangle (its left edge at x = 97).
        let at = h.state().state.canvas.screen_of(egui::pos2(97.0, 196.0));
        h.input_mut().events.push(egui::Event::PointerMoved(at));
        h.step();
        let t0 = h.ctx.input(|i| i.time);
        for k in 1..=2 {
            h.input_mut().time = Some(t0 + 0.1 * f64::from(k));
            for pressed in [true, false] {
                h.input_mut().events.push(egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            h.step();
        }
        h.run();
        let Some(Dialog::Component(d)) = &mut h.state_mut().state.dialog else {
            panic!("the component's properties");
        };
        assert_eq!(d.id, coil);
        assert_eq!(d.displayed, "-K1");
        assert_eq!(d.designations, "A1\nA2");
        d.displayed = "+PT1-K7".into();
        d.designations = "A1\nB2".into();
        d.function_text = "Pump".into();
        d.representation = Representation::Graphical;
        d.logic[1].potential = Potential::PE;
        h.run();
        h.get_by_role_and_label(Role::Window, "Properties (components)")
            .get_by_label("OK")
            .click();
        h.run();
        assert!(h.state().state.dialog.is_none());
        let s = &h.state().state;
        let syntax = &s.page_structure.syntax;
        let doc = &s.session().unwrap().doc;
        let f = Function(doc.get(coil).unwrap());
        assert_eq!(f.device_tag(syntax), "=A1+PT1-K7");
        assert_eq!(
            f.0.props.get("connection_point_designation", 2),
            Some(&Value::Text("B2".into()))
        );
        assert_eq!(f.representation(), Representation::Graphical);
        assert!(seized_core::function::devices(doc, &s.completion()).is_empty());
        assert_eq!(f.logic()[1].potential, Potential::PE);
        let table = seized_core::identifier_db::identifiers(
            doc,
            seized_core::identifier::Block::LocationDesignation,
        );
        assert!(table.iter().any(|i| i.identifier() == "PT1"));
        h.state_mut().state.undo(1).unwrap();
        let s = &h.state().state;
        let f = Function(s.session().unwrap().doc.get(coil).unwrap());
        assert_eq!(f.device_tag(&s.page_structure.syntax), "=A1-K1", "one step");

        // DEV-068: with the device check on, "3k1" opens the syntax check dialog.
        {
            let s = &mut h.state_mut().state;
            s.set_setting("project.dt_check.devices.enabled", Value::Bool(true))
                .unwrap();
            s.set_setting(
                "project.dt_check.devices.prefix",
                Value::Text("forbidden".into()),
            )
            .unwrap();
            s.open_component(coil);
            let Some(Dialog::Component(d)) = &mut s.dialog else {
                panic!("properties");
            };
            d.displayed = "-3k1".into();
        }
        h.run_steps(8);
        h.get_by_role_and_label(Role::Window, "Properties (components)")
            .get_by_label("OK")
            .click();
        h.run();
        h.get_by_role_and_label(Role::Window, "DT syntax check");
        let _ = page;
    }

    #[test]
    fn the_logic_dialog_and_the_definition_chooser_open_from_the_symbol_data_tab() {
        // FUN-007 acceptance: a changed cell differs from the default and Restore default
        // clears it. FUN-012: the chooser offers keeping the logic.
        use seized_core::point_logic::Potential;
        use seized_core::symbol::VariantName;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        {
            let s = &mut h.state_mut().state;
            let page = s.open_pages()[0];
            let id = s
                .place_symbol(page, pt(100.0, 200.0), "IEC_Symbol", 4, VariantName::A)
                .unwrap();
            s.open_component(id);
        }
        h.run_steps(8);
        let win = || (Role::Window, "Properties (components)");
        h.get_by_role_and_label(win().0, win().1)
            .get_by_label("Symbol / function data")
            .click();
        h.run_steps(8);
        h.get_by_label("Logic…").click();
        h.run_steps(8);
        h.get_by_role_and_label(Role::Window, "Connection point logic");
        let changed = |h: &Checked| match &h.state().state.dialog {
            Some(Dialog::Component(d)) => d.logic[1].potential,
            _ => panic!("properties"),
        };
        if let Some(Dialog::Component(d)) = &mut h.state_mut().state.dialog {
            d.logic[1].potential = Potential::PE;
        }
        h.run_steps(8);
        assert_eq!(changed(&h), Potential::PE);
        h.get_by_role_and_label(Role::Window, "Connection point logic")
            .get_by_label("Restore default")
            .click();
        h.run_steps(8);
        assert_eq!(changed(&h), Potential::Undefined);
        h.get_by_role_and_label(Role::Window, "Connection point logic")
            .get_by_label("OK")
            .click();
        h.run_steps(8);
        h.get_by_role_and_label(win().0, win().1)
            .get_by_role_and_label(Role::Button, "Function definition")
            .click();
        h.run_steps(8);
        h.get_by_role_and_label(Role::Window, "Function definitions")
            .get_by_role_and_label(
                Role::CheckBox,
                "Keep connection point logic of the function",
            );
    }

    #[test]
    fn a_recommended_designation_set_is_picked_from_the_definition() {
        // FUN-006 acceptance: pick the third recommended designation set; the function
        // stores it.
        use seized_core::symbol::VariantName;
        use seized_core::value::Value;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let contact = {
            let s = &mut h.state_mut().state;
            let page = s.open_pages()[0];
            let id = s
                .place_symbol(page, pt(100.0, 200.0), "IEC_Symbol", 4, VariantName::A)
                .unwrap();
            s.open_component(id);
            id
        };
        h.run_steps(8);
        let win = || (Role::Window, "Properties (components)");
        let menus = h.get_by_role_and_label(win().0, win().1);
        // The second "…": the first edits the full DT.
        menus.get_all_by_label("…").nth(1).unwrap().click();
        h.run_steps(8);
        h.get_by_label("33 / 34").click();
        h.run_steps(8);
        h.get_by_role_and_label(win().0, win().1)
            .get_by_label("OK")
            .click();
        h.run_steps(8);
        let doc = &h.state().state.session().unwrap().doc;
        let o = doc.get(contact).unwrap();
        assert_eq!(
            o.props.get("connection_point_designation", 1),
            Some(&Value::Text("33".into()))
        );
        assert_eq!(
            o.props.get("connection_point_designation", 2),
            Some(&Value::Text("34".into()))
        );
    }

    #[test]
    fn function_texts_are_synchronised_across_a_device() {
        // DEV-046 acceptance: transfer from contact K1:13; all K1 functions show that text.
        use seized_core::command::Change;
        use seized_core::symbol::VariantName;
        use seized_core::value::{MlText, Value};
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let (coil, contact) = {
            let s = &mut h.state_mut().state;
            let page = s.open_pages()[0];
            let coil = s
                .place_symbol(page, pt(100.0, 200.0), "IEC_Symbol", 1, VariantName::A)
                .unwrap();
            let contact = s
                .place_symbol(page, pt(160.0, 200.0), "IEC_Symbol", 4, VariantName::A)
                .unwrap();
            let mut text = MlText::default();
            text.set(s.lang.clone(), "Start motor");
            let p = s.project.as_mut().unwrap();
            p.session
                .commit(
                    "setup",
                    vec![
                        Change::set(contact, "device_identifier", Value::Text("K1".into())),
                        Change::set(contact, "function_text", Value::MlText(text)),
                    ],
                )
                .unwrap();
            s.element_selection.page = Some(page);
            s.element_selection.ids = [contact].into_iter().collect();
            (coil, contact)
        };
        h.state_mut()
            .run("data.sync_function_texts", &mut ActionContext::new());
        h.run_steps(8);
        let win = h.get_by_role_and_label(Role::Window, "Synchronize function texts");
        let transfers: Vec<_> = win.get_all_by_label("Transfer function text").collect();
        assert_eq!(transfers.len(), 2, "the coil and the contact of K1");
        // The contact is the second row (functions in creation order).
        transfers[1].click();
        h.run_steps(8);
        h.get_by_role_and_label(Role::Window, "Synchronize function texts")
            .get_by_label("OK")
            .click();
        h.run_steps(8);
        let s = &h.state().state;
        let doc = &s.session().unwrap().doc;
        for id in [coil, contact] {
            let text = match doc.get(id).unwrap().get("function_text") {
                Some(Value::MlText(m)) => m.get(&s.lang, &s.lang).unwrap_or("").to_string(),
                _ => String::new(),
            };
            assert_eq!(text, "Start motor");
        }
    }

    #[test]
    fn the_full_dt_dialog_edits_blocks_and_counter() {
        // DEV-042: the Full DT dialog shows the structure blocks and the DT's parts; its OK
        // writes the displayed DT (lamp H1 under A1, location O1 moved to PT1).
        use seized_core::identifier::Block;
        use seized_core::symbol::VariantName;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        {
            let s = &mut h.state_mut().state;
            let page = s.open_pages()[0];
            let id = s
                .place_symbol(page, pt(100.0, 200.0), "IEC_Symbol", 21, VariantName::A)
                .unwrap();
            s.open_component(id);
        }
        h.run_steps(8);
        let win = || (Role::Window, "Properties (components)");
        h.get_by_role_and_label(win().0, win().1)
            .get_all_by_label("…")
            .next()
            .unwrap()
            .click();
        h.run_steps(8);
        h.get_by_role_and_label(Role::Window, "Full DT");
        if let Some(Dialog::Component(d)) = &mut h.state_mut().state.dialog {
            let f = d.full_dt.as_mut().expect("the Full DT dialog");
            assert_eq!(f.id.letters, "H");
            for (b, v) in &mut f.blocks {
                if *b == Block::LocationDesignation {
                    *v = "PT1".into();
                }
            }
            f.id.counter = "5".into();
        }
        h.run_steps(8);
        h.get_by_role_and_label(Role::Window, "Full DT")
            .get_by_label("OK")
            .click();
        h.run_steps(8);
        let Some(Dialog::Component(d)) = &h.state().state.dialog else {
            panic!("properties");
        };
        assert!(d.full_dt.is_none());
        assert_eq!(d.displayed, "+PT1-H5");
    }

    #[test]
    fn an_existing_device_or_function_is_used() {
        // FUN-003 acceptance: with a device node only the DT is adopted; with a function
        // node its editable properties too.
        use seized_core::command::Change;
        use seized_core::symbol::VariantName;
        use seized_core::value::{MlText, Value};
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        {
            let s = &mut h.state_mut().state;
            let page = s.open_pages()[0];
            let coil = s
                .place_symbol(page, pt(100.0, 200.0), "IEC_Symbol", 1, VariantName::A)
                .unwrap();
            let contact = s
                .place_symbol(page, pt(160.0, 200.0), "IEC_Symbol", 4, VariantName::A)
                .unwrap();
            let mut text = MlText::default();
            text.set(s.lang.clone(), "Pump");
            let p = s.project.as_mut().unwrap();
            p.session
                .commit(
                    "setup",
                    vec![Change::set(coil, "function_text", Value::MlText(text))],
                )
                .unwrap();
            s.open_component(contact);
        }
        h.run_steps(8);
        let pick = |h: &mut Checked, item: &str| {
            h.get_by_label("Existing").click();
            h.run_steps(8);
            h.get_all_by_label("=A1-K1").next().unwrap().hover();
            h.run_steps(8);
            h.get_by_label(item).click();
            h.run_steps(8);
        };
        pick(&mut h, "Device tag only");
        let dialog = |h: &Checked| match &h.state().state.dialog {
            Some(Dialog::Component(d)) => (*d).clone(),
            _ => panic!("properties"),
        };
        let d = dialog(&h);
        assert_eq!(d.displayed, "-K1");
        assert_eq!(d.function_text, "");
        assert!(!d.main, "the device has its main function");
        pick(&mut h, "Coil, general A1:A2");
        let d = dialog(&h);
        assert_eq!(d.function_text, "Pump");
        assert_eq!(d.designations, "A1\nA2");
    }

    #[test]
    fn a_change_over_function_on_a_two_point_symbol_needs_its_points_assigned() {
        // FUN-009 acceptance, through the properties: confirming without assignment is
        // refused; assigned, the page shows the designations of the assigned points.
        use seized_core::symbol::VariantName;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let s = &mut h.state_mut().state;
        let page = s.open_pages()[0];
        let id = s
            .place_symbol(page, pt(100.0, 200.0), "IEC_Symbol", 4, VariantName::A)
            .unwrap();
        s.open_component(id);
        let Some(Dialog::Component(d)) = &mut s.dialog else {
            panic!("properties");
        };
        let co = "electrical_engineering/coils_contacts_and_protective_circuits/change_over_contact/change_over_contact_3_connection_points/change_over_contact_general";
        d.definition = co.into();
        d.logic = seized_core::function_definitions::library()
            .get(co)
            .unwrap()
            .logic(3);
        d.designations = "11\n12\n14".into();
        let mut d = (**d).clone();
        let err = s.apply_component(&d).unwrap_err();
        assert!(err.contains("Assign"), "{err}");
        d.logic[0].symbol_point = Some(1);
        d.logic[2].symbol_point = Some(2);
        assert!(s.apply_component(&d).unwrap());
        let content = s.page_content(page).unwrap();
        let texts: Vec<&str> = content
            .items
            .iter()
            .filter_map(|it| it.text.as_ref())
            .map(|t| t.lines[0].as_str())
            .collect();
        assert!(texts.contains(&"11") && texts.contains(&"14"), "{texts:?}");
        assert!(!texts.contains(&"12"), "point 2 is not on the symbol");
    }

    #[test]
    fn a_component_is_formatted_on_its_format_tab() {
        // DEV-052 acceptance (on a component): Invisible = yes takes it off the sheet unless
        // invisible elements are shown; its own colour draws its symbol.
        use seized_core::format::{Choice, Visibility};
        use seized_core::symbol::VariantName;
        use seized_core::value::Value;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let s = &mut h.state_mut().state;
        let page = s.open_pages()[0];
        let id = s
            .place_symbol(page, pt(100.0, 200.0), "IEC_Symbol", 1, VariantName::A)
            .unwrap();
        s.open_component(id);
        let Some(Dialog::Component(d)) = &mut s.dialog else {
            panic!("properties");
        };
        d.color = Some(3);
        let d1 = (**d).clone();
        assert!(s.apply_component(&d1).unwrap());
        let drawn = |s: &AppState| -> Vec<u8> {
            s.page_content(page)
                .unwrap()
                .items
                .iter()
                .filter(|it| it.id == id)
                .map(|it| it.format.color)
                .collect()
        };
        assert!(!drawn(s).is_empty() && drawn(s).iter().all(|c| *c == 3));
        let mut d2 = d1.clone();
        d2.visibility = Visibility::Invisible.code();
        assert!(s.apply_component(&d2).unwrap());
        assert!(drawn(s).is_empty(), "invisible");
        s.set_setting("user.graphics.show_invisible", Value::Bool(true))
            .unwrap();
        assert!(!drawn(s).is_empty(), "shown when invisible elements are");
    }

    #[test]
    fn a_manual_cross_reference_is_typed_in_the_component_dialog() {
        // EDT-013 acceptance: a two-line manual reference appears above the generated one;
        // EDT-002: the display mode is chosen in the same dialog.
        use seized_core::symbol::VariantName;
        use seized_core::xref;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let s = &mut h.state_mut().state;
        let page = s.open_pages()[0];
        let id = s
            .place_symbol(page, pt(100.0, 200.0), "IEC_Symbol", 1, VariantName::A)
            .unwrap();
        s.open_component(id);
        h.run_steps(8);
        fn field(h: &Checked) -> egui_kittest::Node<'_> {
            h.get_by_role_and_label(Role::Window, "Properties (components)")
                .get_by_role_and_label(Role::MultilineTextInput, "Manual cross-reference")
        }
        field(&h).focus();
        h.run();
        field(&h).type_text("See");
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Enter);
        field(&h).type_text("manual");
        h.run();
        h.get_by_role_and_label(Role::Window, "Properties (components)")
            .get_by_label("Cross-reference display")
            .click();
        h.run_steps(4);
        h.get_by_label("Always").click();
        h.run_steps(4);
        h.get_by_role_and_label(Role::Window, "Properties (components)")
            .get_by_label("OK")
            .click();
        h.run_steps(4);
        let doc = &h.state().state.session().unwrap().doc;
        let o = doc.get(id).unwrap();
        assert_eq!(o.text(xref::MANUAL_KEY), "See\nmanual");
        assert_eq!(xref::Display::of(o), xref::Display::Always);
    }

    #[test]
    fn numbering_formats_are_edited_per_device_group() {
        // NUM-023 acceptance: unticking terminal strips stores it; NUM-024: a counter of three
        // digits shows in the preview (K003).
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        h.state_mut()
            .run("tools.numbering_formats", &mut ActionContext::new());
        h.run_steps(8);
        fn window(h: &Checked) -> egui_kittest::Node<'_> {
            h.get_by_role_and_label(Role::Window, "Numbering formats")
        }
        window(&h).get_by_label("Terminal strips").click();
        h.run_steps(2);
        window(&h).get_all_by_label("Edit…").next().unwrap().click();
        h.run_steps(4);
        window(&h).get_by_label("Counter").click();
        h.run_steps(2);
        window(&h)
            .get_by_role_and_label(Role::SpinButton, "Minimum digits")
            .focus();
        h.run();
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        window(&h)
            .get_by_role_and_label(Role::SpinButton, "Minimum digits")
            .type_text("3");
        h.key_press(egui::Key::Tab);
        h.run_steps(2);
        assert_eq!(
            h.query_all_by_label("K003").count(),
            2,
            "in the list and the preview"
        );
        window(&h).get_by_label("OK").click();
        h.run_steps(4);
        let online = seized_core::numbering::Online::from_settings(&h.state().state.settings);
        assert!(!online.group("terminal_strips").enabled);
        assert_eq!(
            online.group("general").format.compose(
                &seized_core::numbering::Parts {
                    identifier: "K",
                    ..Default::default()
                },
                3
            ),
            "K003"
        );
    }

    #[test]
    fn devices_are_numbered_offline_through_the_dialog() {
        // NUM-035: the row per identifier with its start value; NUM-037: the preview lists the
        // new DTs before they are applied.
        use seized_core::identifier::Block;
        use seized_core::symbol::VariantName;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let s = &mut h.state_mut().state;
        let page = s.open_pages()[0];
        let mut ids = Vec::new();
        for (x, dt) in [(100.0, "K7"), (200.0, "K3")] {
            let id = s
                .place_symbol(page, pt(x, 200.0), "IEC_Symbol", 1, VariantName::A)
                .unwrap();
            s.project
                .as_mut()
                .unwrap()
                .session
                .commit(
                    "dt",
                    vec![seized_core::command::Change::set(
                        id,
                        Block::Device.key(),
                        seized_core::value::Value::Text(dt.into()),
                    )],
                )
                .unwrap();
            ids.push(id);
        }
        h.state_mut()
            .run("tools.numbering", &mut ActionContext::new());
        h.run_steps(8);
        fn window<'a>(h: &'a Checked, title: &'a str) -> egui_kittest::Node<'a> {
            h.get_by_role_and_label(Role::Window, title)
        }
        assert_eq!(h.query_all_by_label("2 device(s) in the range").count(), 1);
        let start = window(&h, "Number devices")
            .get_all_by_role(Role::SpinButton)
            .next()
            .unwrap();
        start.focus();
        h.run();
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        window(&h, "Number devices")
            .get_all_by_role(Role::SpinButton)
            .next()
            .unwrap()
            .type_text("20");
        h.key_press(egui::Key::Tab);
        h.run_steps(2);
        window(&h, "Number devices").get_by_label("OK").click();
        h.run_steps(6);
        let Some(Dialog::DeviceNumbering(d)) = &h.state().state.dialog else {
            panic!("the preview is shown");
        };
        let news: Vec<&str> = d
            .proposals
            .iter()
            .flatten()
            .map(|p| p.new.as_str())
            .collect();
        assert_eq!(news, ["K20", "K21"], "the left one first");
        assert!(h.query_all_by_value("K21").count() > 0, "shown");
        window(&h, "Numbering preview")
            .get_by_label("Apply")
            .click();
        h.run_steps(6);
        assert!(h.state().state.dialog.is_none());
        let doc = &h.state().state.session().unwrap().doc;
        let dts: Vec<&str> = ids
            .iter()
            .map(|id| doc.get(*id).unwrap().text(Block::Device.key()))
            .collect();
        assert_eq!(dts, ["K20", "K21"]);
    }

    #[test]
    fn connections_are_designated_through_the_preview() {
        // NUM-016, NUM-017 acceptance: the preview lists the new designations; one edited
        // there is applied; NUM-005: the settings window opens from the command.
        use seized_core::connection_data::DESIGNATION_KEY;
        use seized_core::symbol::VariantName;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let s = &mut h.state_mut().state;
        let page = s.open_pages()[0];
        for x in [40.0, 80.0] {
            for y in [200.0, 160.0] {
                s.place_symbol(page, pt(x, y), "IEC_Symbol", 1, VariantName::A)
                    .unwrap();
            }
        }
        h.state_mut()
            .run("data.designate_connections", &mut ActionContext::new());
        h.run_steps(8);
        fn window<'a>(h: &'a Checked, title: &'a str) -> egui_kittest::Node<'a> {
            h.get_by_role_and_label(Role::Window, title)
        }
        window(&h, "Designate connections")
            .get_by_label("…")
            .click();
        h.run_steps(6);
        assert!(h.state().state.connection_settings.is_some());
        window(&h, "Connection numbering")
            .get_by_label("Designation")
            .click();
        h.run_steps(4);
        assert!(h.query_all_by_label("General connections").count() > 0);
        window(&h, "Connection numbering")
            .get_by_label("OK")
            .click();
        h.run_steps(4);
        window(&h, "Designate connections")
            .get_by_label("OK")
            .click();
        h.run_steps(8);
        if let Some(Dialog::ConnectionNumbering(d)) = &mut h.state_mut().state.dialog {
            let p = d.proposals.as_mut().expect("the preview");
            assert_eq!(
                p.iter().map(|p| p.new.as_str()).collect::<Vec<_>>(),
                ["1", "2"]
            );
            p[1].new = "W7".into();
        } else {
            panic!("the preview is shown");
        }
        h.run_steps(2);
        window(&h, "Preview of connection numbering")
            .get_by_label("Apply")
            .click();
        h.run_steps(8);
        assert!(h.state().state.dialog.is_none());
        let doc = &h.state().state.session().unwrap().doc;
        let mut got: Vec<String> = seized_core::connection::connections(doc)
            .map(|c| c.0.text(DESIGNATION_KEY).to_string())
            .collect();
        got.sort();
        assert_eq!(got, ["1", "W7"]);
    }

    #[test]
    fn a_terminal_has_its_terminal_and_connections_tabs() {
        // TRM-026, TRM-027: the component dialog of a terminal shows its Terminal tab with
        // the designation and its Connections tab with each point's targets.
        use seized_core::symbol::VariantName;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let s = &mut h.state_mut().state;
        let page = s.open_pages()[0];
        let x = s
            .place_symbol(
                page,
                pt(100.0, 200.0),
                seized_core::symbol_starter::NAME,
                23,
                VariantName::A,
            )
            .unwrap();
        s.open_component(x);
        h.run_steps(6);
        fn window(h: &Checked) -> egui_kittest::Node<'_> {
            h.get_by_role_and_label(Role::Window, "Properties (components)")
        }
        window(&h).get_by_label("Terminal data").click();
        h.run_steps(4);
        assert!(h.query_all_by_label("Designation").count() > 0);
        assert!(h.query_all_by_label("Main terminal").count() > 0);
        window(&h).get_by_label("Connections").click();
        h.run_steps(4);
        assert!(h.query_all_by_label("Number of targets").count() > 0);
        assert!(h.query_all_by_label("Reset connection properties").count() > 0);
    }

    #[test]
    fn generate_cables_dialog_and_the_cable_navigator() {
        // CAB-023: the dialog with generation and numbering; CAB-029: the navigator lists the
        // cable with its definition line.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let s = &mut h.state_mut().state;
        let page = s.open_pages()[0];
        s.insert_cable_line(
            page,
            crate::tools::LineKind::Cable,
            seized_geom::Point::new(40.0, 180.0),
            seized_geom::Point::new(120.0, 180.0),
        )
        .unwrap();
        s.dialog = None;
        h.state_mut()
            .run("tools.generate_cables", &mut ActionContext::new());
        h.run_steps(6);
        fn window<'a>(h: &'a Checked, title: &'a str) -> egui_kittest::Node<'a> {
            h.get_by_role_and_label(Role::Window, title)
        }
        assert!(
            window(&h, "Generate cables")
                .query_all_by_label("Combine main functions between identical targets")
                .count()
                > 0
        );
        assert!(
            window(&h, "Generate cables")
                .query_all_by_label("Keep existing cable DTs")
                .count()
                > 0
        );
        window(&h, "Generate cables").get_by_label("Cancel").click();
        h.run_steps(4);
        h.state_mut().run("data.cables", &mut ActionContext::new());
        h.run_steps(6);
        assert!(
            h.query_all_by_label_contains("W1").count() > 0,
            "the cable is listed"
        );
    }

    #[test]
    fn a_cable_definition_line_opens_its_cable_tab() {
        // CAB-030: a new definition line opens its properties with the Cable data tab.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let s = &mut h.state_mut().state;
        let page = s.open_pages()[0];
        s.insert_cable_line(
            page,
            crate::tools::LineKind::Cable,
            seized_geom::Point::new(40.0, 180.0),
            seized_geom::Point::new(120.0, 180.0),
        )
        .unwrap();
        h.run_steps(6);
        fn window<'a>(h: &'a Checked, title: &'a str) -> egui_kittest::Node<'a> {
            h.get_by_role_and_label(Role::Window, title)
        }
        window(&h, "Properties (components)")
            .get_by_label("Cable data")
            .click();
        h.run_steps(4);
        assert!(
            h.query_all_by_label("Use connected devices as source and target")
                .count()
                > 0
        );
        assert!(h.query_all_by_label("Number of connections").count() > 0);
    }

    #[test]
    fn the_plugs_navigator_edit_plug_and_pin_tab() {
        // TRM-043: the navigator lists a plug's pins; TRM-044: Edit plug shows them as rows;
        // TRM-042: a pin's component dialog has its Pin tab.
        use seized_core::symbol::VariantName;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let s = &mut h.state_mut().state;
        let page = s.open_pages()[0];
        let ids: Vec<_> = [100.0, 120.0]
            .into_iter()
            .map(|x| {
                s.place_symbol(
                    page,
                    pt(x, 200.0),
                    seized_core::symbol_starter::NAME,
                    25,
                    VariantName::A,
                )
                .unwrap()
            })
            .collect();
        s.element_selection.ids.clear();
        h.state_mut().run("data.plugs", &mut ActionContext::new());
        h.run_steps(6);
        assert!(h.query_all_by_label("Plugs").count() > 0);
        let pin = h
            .query_all_by_label_contains(":2 (Male and female pin)")
            .next()
            .expect("the second pin is listed");
        pin.click();
        h.run_steps(4);
        assert_eq!(h.state().state.plug_nav.selected, [ids[1]]);
        h.state_mut().run("edit.plug", &mut ActionContext::new());
        h.run_steps(8);
        fn window<'a>(h: &'a Checked, title: &'a str) -> egui_kittest::Node<'a> {
            h.get_by_role_and_label(Role::Window, title)
        }
        assert!(
            window(&h, "Edit plug")
                .query_all_by_label("Pin designation")
                .count()
                > 0
        );
        window(&h, "Edit plug").get_by_label("Cancel").click();
        h.run_steps(4);
        h.state_mut().state.open_component(ids[0]);
        h.run_steps(6);
        window(&h, "Properties (components)")
            .get_by_label("Pin data")
            .click();
        h.run_steps(4);
        assert!(
            h.query_all_by_label("Assignment to male / female pin end")
                .count()
                > 0
        );
    }

    #[test]
    fn numbering_terminals_through_the_dialog() {
        // TRM-034: Number terminals over all strips from a start value; the scheme settings
        // open from its "…".
        use seized_core::symbol::VariantName;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let s = &mut h.state_mut().state;
        let page = s.open_pages()[0];
        let ids: Vec<_> = [100.0, 120.0, 140.0]
            .into_iter()
            .map(|x| {
                s.place_symbol(
                    page,
                    pt(x, 200.0),
                    seized_core::symbol_starter::NAME,
                    23,
                    VariantName::A,
                )
                .unwrap()
            })
            .collect();
        s.element_selection.ids.clear();
        h.state_mut()
            .run("edit.number_terminals", &mut ActionContext::new());
        h.run_steps(6);
        fn window<'a>(h: &'a Checked, title: &'a str) -> egui_kittest::Node<'a> {
            h.get_by_role_and_label(Role::Window, title)
        }
        assert!(
            window(&h, "Number terminals")
                .query_all_by_label("Terminals with alphabetical characters")
                .count()
                > 0
        );
        window(&h, "Number terminals").get_by_label("…").click();
        h.run_steps(4);
        // TRM-035: the default formats, by online format or device definition.
        assert!(h.query_all_by_label("Default formats").count() > 0);
        assert!(
            h.query_all_by_label("According to device definition")
                .count()
                > 0
        );
        h.get_by_label("Cancel").click();
        h.run_steps(4);
        if let Some(Dialog::NumberTerminals(d)) = &mut h.state_mut().state.dialog {
            assert!(d.settings.is_none());
            d.options.start = 5;
        } else {
            panic!("the dialog stays open");
        }
        h.run_steps(2);
        window(&h, "Number terminals").get_by_label("OK").click();
        h.run_steps(6);
        assert!(h.state().state.dialog.is_none());
        let doc = &h.state().state.session().unwrap().doc;
        let names: Vec<_> = ids
            .iter()
            .map(|x| seized_core::terminal::designation(doc.get(*x).unwrap()).to_string())
            .collect();
        assert_eq!(names, ["5", "6", "7"]);
    }

    #[test]
    fn the_terminal_strips_navigator_and_editor() {
        // TRM-028: the navigator lists a strip's terminals; TRM-029: Edit terminal strip
        // shows them as rows of the scheme's columns, a typed designation written on OK.
        use seized_core::symbol::VariantName;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let s = &mut h.state_mut().state;
        let page = s.open_pages()[0];
        let ids: Vec<_> = [100.0, 120.0]
            .into_iter()
            .map(|x| {
                s.place_symbol(
                    page,
                    pt(x, 200.0),
                    seized_core::symbol_starter::NAME,
                    23,
                    VariantName::A,
                )
                .unwrap()
            })
            .collect();
        h.state_mut()
            .run("data.terminal_strips", &mut ActionContext::new());
        h.run_steps(6);
        assert!(h.query_all_by_label("Terminal strips").count() > 0);
        assert!(
            h.query_all_by_label("-X1:1").count() > 0,
            "the first terminal is listed"
        );
        h.query_all_by_label("-X1:2").next().unwrap().click();
        h.run_steps(4);
        assert_eq!(h.state().state.strip_nav.selected, [ids[1]]);
        h.state_mut()
            .run("edit.terminal_strip", &mut ActionContext::new());
        h.run_steps(8);
        fn window<'a>(h: &'a Checked, title: &'a str) -> egui_kittest::Node<'a> {
            h.get_by_role_and_label(Role::Window, title)
        }
        assert!(
            window(&h, "Edit terminal strip")
                .query_all_by_label("Terminal designation")
                .count()
                > 0
        );
        window(&h, "Edit terminal strip")
            .query_all_by_role_and_label(Role::TextInput, "Terminal designation")
            .next()
            .expect("the designation fields")
            .focus();
        h.run();
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.run();
        window(&h, "Edit terminal strip")
            .query_all_by_role_and_label(Role::TextInput, "Terminal designation")
            .next()
            .unwrap()
            .type_text("7");
        h.run_steps(4);
        window(&h, "Edit terminal strip").get_by_label("OK").click();
        h.run_steps(6);
        assert!(h.state().state.dialog.is_none());
        let doc = &h.state().state.session().unwrap().doc;
        assert_eq!(
            seized_core::terminal::designation(doc.get(ids[0]).unwrap()),
            "7"
        );
    }

    #[test]
    fn a_coils_contact_image_is_set_on_its_display_tab() {
        // DEV-057 acceptance: "show in tabular form" heads the image with the NO and NC
        // labels; EDT-019: only a user-defined image takes its own options.
        use seized_core::contact_image as ci;
        use seized_core::symbol::VariantName;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let s = &mut h.state_mut().state;
        let page = s.open_pages()[0];
        let id = s
            .place_symbol(page, pt(100.0, 200.0), "IEC_Symbol", 1, VariantName::A)
            .unwrap();
        s.open_component(id);
        h.run_steps(8);
        h.get_by_role_and_label(Role::Window, "Properties (components)")
            .get_by_label("Display")
            .click();
        h.run_steps(4);
        // DEV-053: the Connection points part lists the designations, the Components part
        // the rest.
        let designations = |h: &Checked| {
            h.query_all_by_label_contains("Connection point designation")
                .count()
        };
        assert_eq!(designations(&h), 0);
        h.get_by_role_and_label(Role::Window, "Properties (components)")
            .get_by_label("Connection points")
            .click();
        h.run_steps(4);
        assert_eq!(designations(&h), 2, "one per point");
        h.get_by_role_and_label(Role::Window, "Properties (components)")
            .get_by_label("Contact image")
            .click();
        h.run_steps(4);
        for label in ["User-defined", "Show in tabular form"] {
            h.get_by_role_and_label(Role::Window, "Properties (components)")
                .get_by_label(label)
                .click();
            h.run_steps(2);
        }
        h.get_by_role_and_label(Role::Window, "Properties (components)")
            .get_by_label("OK")
            .click();
        h.run_steps(4);
        let s = &h.state().state;
        let o = s.session().unwrap().doc.get(id).unwrap();
        let image = ci::of(&s.session().unwrap().doc, o).unwrap();
        assert!(image.user_defined && image.options.tabular);
        let labels: Vec<String> = s
            .page_content(page)
            .unwrap()
            .items
            .iter()
            .filter(|it| it.id == id && it.layer == seized_core::layers::CROSS_REFERENCE_TEXTS)
            .filter_map(|it| it.text.as_ref())
            .flat_map(|t| t.lines.clone())
            .collect();
        assert_eq!(labels, ["NO", "NC"]);
    }

    #[test]
    fn the_display_tab_arranges_a_components_property_texts() {
        // DEV-053: a change on the Display tab makes the arrangement user-defined; the
        // texts follow it (DEV-055 acceptance: kW with 3 decimals on "750 W" shows
        // "0.750 kW"); the reset command returns to the default (DEV-040).
        use seized_core::arrangement::{KEY, PlacedProperty};
        use seized_core::command::Change;
        use seized_core::symbol::{Placeholder, VariantName};
        use seized_core::value::Value;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let (page, id) = {
            let s = &mut h.state_mut().state;
            let page = s.open_pages()[0];
            let id = s
                .place_symbol(page, pt(100.0, 200.0), "IEC_Symbol", 1, VariantName::A)
                .unwrap();
            let p = s.project.as_mut().unwrap();
            p.session
                .commit(
                    "setup",
                    vec![
                        Change::set(id, "device_identifier", Value::Text("K1".into())),
                        Change::set(id, "technical_characteristics", Value::Text("750".into())),
                    ],
                )
                .unwrap();
            s.open_component(id);
            (page, id)
        };
        let texts = |s: &AppState| -> Vec<(String, f64)> {
            s.page_content(page)
                .unwrap()
                .items
                .iter()
                .filter(|it| it.id == id)
                .filter_map(|it| it.text.as_ref())
                .map(|t| (t.lines.join(" "), t.at.x))
                .collect()
        };
        let dt_x = |s: &AppState| texts(s).into_iter().find(|(t, _)| t == "-K1").unwrap().1;
        let before = dt_x(&h.state().state);
        h.run_steps(8);
        h.get_by_role_and_label(Role::Window, "Properties (components)")
            .get_by_label("Display")
            .click();
        h.run_steps(8);
        let arrangement = |h: &Checked| {
            h.get_by_role_and_label(Role::ComboBox, "Property arrangement")
                .value()
                .unwrap_or_default()
        };
        assert_eq!(arrangement(&h), "Default setting");
        if let Some(Dialog::Component(d)) = &mut h.state_mut().state.dialog {
            let disp = d.display.as_mut().unwrap();
            disp.arrangement.properties[0].at.x -= 10.0;
            let mut p = PlacedProperty::of(&Placeholder {
                rotated: None,
                property: "technical_characteristics".into(),
                slot: 0,
                at: pt(0.0, -10.0),
                align: 0,
                angle: 0.0,
            });
            p.unit = Some("kW".into());
            p.decimals = 3;
            disp.arrangement.properties.push(p);
        }
        h.run_steps(8);
        assert_eq!(arrangement(&h), "User defined");
        h.get_by_role_and_label(Role::Window, "Properties (components)")
            .get_by_label("OK")
            .click();
        h.run_steps(8);
        let s = &h.state().state;
        assert!(s.dialog.is_none());
        assert!(s.session().unwrap().doc.get(id).unwrap().get(KEY).is_some());
        assert_eq!(dt_x(s), before - 10.0);
        assert!(
            texts(s).iter().any(|(t, _)| t == "0.750 kW"),
            "{:?}",
            texts(s)
        );
        let s = &mut h.state_mut().state;
        s.element_selection.page = Some(page);
        s.element_selection.ids = [id].into_iter().collect();
        h.state_mut()
            .run("edit.reset_property_arrangement", &mut ActionContext::new());
        let s = &h.state().state;
        assert!(s.session().unwrap().doc.get(id).unwrap().get(KEY).is_none());
        assert_eq!(dt_x(s), before);
        assert!(!texts(s).iter().any(|(t, _)| t.contains("kW")));
    }

    #[test]
    fn a_placed_block_property_shows_its_result_and_follows_changes() {
        // EDT-048 acceptance: a block property combining DT and page name shows both on the
        // symbol, on the block property layer, and updates on change; the property panel
        // shows it as well.
        use seized_core::arrangement::{Arrangement, KEY, PlacedProperty};
        use seized_core::block_format::{
            BlockFormat, Element, FORMAT_KEY, Level, Options, PropertyElement, VALUE_KEY,
        };
        use seized_core::command::Change;
        use seized_core::symbol::{Placeholder, VariantName};
        use seized_core::value::Value;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let prop = |path: Vec<Level>, key: &str| {
            Element::Property(PropertyElement {
                path,
                key: key.into(),
                slot: 0,
                options: Options::default(),
            })
        };
        let format = BlockFormat {
            elements: vec![
                prop(Vec::new(), seized_core::derived::DT_FULL_KEY),
                Element::Separator { text: " @ ".into() },
                prop(vec![Level::Page], seized_core::derived::PAGE_NAME_FULL_KEY),
            ],
            ..BlockFormat::default()
        };
        let placed = PlacedProperty::of(&Placeholder {
            rotated: None,
            property: VALUE_KEY.into(),
            slot: 1,
            at: pt(0.0, -10.0),
            align: 0,
            angle: 0.0,
        });
        let arrangement = Arrangement {
            variant: VariantName::A,
            properties: vec![placed],
        };
        let (page, id) = {
            let s = &mut h.state_mut().state;
            let page = s.open_pages()[0];
            let id = s
                .place_symbol(page, pt(100.0, 200.0), "IEC_Symbol", 1, VariantName::A)
                .unwrap();
            let p = s.project.as_mut().unwrap();
            let mut set = vec![Change::set(
                id,
                "device_identifier",
                Value::Text("K1".into()),
            )];
            set.push(Change::SetProp {
                id,
                key: FORMAT_KEY.into(),
                slot: 1,
                value: Some(Value::Text(format.to_text())),
            });
            set.push(Change::set(id, KEY, Value::Text(arrangement.to_text())));
            p.session.commit("setup", set).unwrap();
            (page, id)
        };
        let shown = |s: &AppState| -> Vec<(String, i64)> {
            s.page_content(page)
                .unwrap()
                .items
                .iter()
                .filter(|it| it.id == id)
                .filter_map(|it| Some((it.text.as_ref()?.lines.join(" "), it.layer)))
                .collect()
        };
        let block = seized_core::layers::BLOCK_PROPERTY_TEXTS;
        assert_eq!(
            shown(&h.state().state),
            [("=A1-K1 @ =A1/1".to_string(), block)]
        );
        {
            let s = &mut h.state_mut().state;
            let p = s.project.as_mut().unwrap();
            p.session
                .commit(
                    "rename",
                    vec![Change::set(
                        id,
                        "device_identifier",
                        Value::Text("K2".into()),
                    )],
                )
                .unwrap();
        }
        assert_eq!(
            shown(&h.state().state),
            [("=A1-K2 @ =A1/1".to_string(), block)]
        );
        let s = &mut h.state_mut().state;
        s.element_selection.page = Some(page);
        s.element_selection.ids = [id].into_iter().collect();
        h.run_steps(4);
        assert!(h.get_all_by_label("=A1-K2 @ =A1/1").next().is_some());
    }

    #[test]
    fn the_format_editor_builds_and_reorders_a_block_format() {
        // EDT-050 acceptance: reordering elements changes the output order. The format is
        // made in the editor from the property panel's "…" (EDT-051), previewed on the
        // component, and written to its format property on OK.
        use seized_core::block_format::{FORMAT_KEY, VALUE_KEY};
        use seized_core::command::Change;
        use seized_core::symbol::VariantName;
        use seized_core::value::{MlText, Value};
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let id = {
            let s = &mut h.state_mut().state;
            let page = s.open_pages()[0];
            let id = s
                .place_symbol(page, pt(100.0, 200.0), "IEC_Symbol", 1, VariantName::A)
                .unwrap();
            let p = s.project.as_mut().unwrap();
            p.session
                .commit(
                    "setup",
                    vec![
                        Change::set(id, "device_identifier", Value::Text("K1".into())),
                        Change::set(
                            id,
                            "function_text",
                            Value::MlText(MlText::single(s.lang.clone(), "Pump")),
                        ),
                    ],
                )
                .unwrap();
            s.element_selection.page = Some(page);
            s.element_selection.ids = [id].into_iter().collect();
            s.prop_ui.mode = crate::property_panel::Mode::All;
            s.prop_ui.find = "block property format [1]".into();
            id
        };
        h.run_steps(8);
        let window = || Role::Window;
        let find = |h: &mut Checked, text: &str| {
            let field = h
                .get_by_role_and_label(window(), "Format")
                .get_by_role_and_label(Role::TextInput, "Find");
            field.focus();
            h.run_steps(2);
            h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
            h.event(egui::Event::Text(text.into()));
            h.run_steps(8);
        };
        let add = |h: &mut Checked, name: &str| {
            h.get_by_role_and_label(window(), "Format")
                .get_by_label(name)
                .click();
            h.run_steps(4);
            h.get_by_label("Add").click();
            h.run_steps(8);
        };
        // The property panel's "…" on Block property format [1] opens the editor.
        h.get_by_role_and_label(Role::Button, "Block property format [1]")
            .click();
        h.run_steps(8);
        find(&mut h, "dt full");
        add(&mut h, "DT full");
        find(&mut h, "function text");
        add(&mut h, "Function text");
        h.get_by_role_and_label(window(), "Format")
            .get_by_label("Preview");
        h.get_by_label("=A1-K1Pump");
        h.get_by_role_and_label(window(), "Format")
            .get_by_label("OK")
            .click();
        h.run_steps(8);
        let value = |h: &Checked| {
            let s = &h.state().state;
            let ctx = s.derived().unwrap();
            seized_core::derived::value(&ctx, ctx.doc.get(id).unwrap(), VALUE_KEY, 1)
        };
        assert_eq!(value(&h), Some(Value::Text("=A1-K1Pump".into())));
        // Reopened, the function text moved up comes first.
        h.state_mut()
            .state
            .open_format_editor(crate::format_editor::Target::Objects {
                ids: vec![id],
                key: FORMAT_KEY.into(),
                slot: 1,
            })
            .unwrap();
        h.run_steps(8);
        h.get_by_role_and_label(window(), "Format")
            .get_all_by_label("Function text")
            .last()
            .unwrap()
            .click();
        h.run_steps(4);
        h.get_by_label("Up").click();
        h.run_steps(4);
        h.get_by_role_and_label(window(), "Format")
            .get_by_label("OK")
            .click();
        h.run_steps(8);
        assert_eq!(value(&h), Some(Value::Text("Pump=A1-K1".into())));
    }

    #[test]
    fn a_symbols_block_formats_go_to_its_placed_components() {
        // EDT-049: a function without a format takes its symbol's of the same index at
        // insertion; one it has stays.
        use seized_core::block_format::{BlockFormat, Element, FORMAT_KEY};
        use seized_core::symbol::{SymbolFormat, VariantName};
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let s = &mut h.state_mut().state;
        let format = BlockFormat {
            elements: vec![Element::Separator { text: "S".into() }],
            ..BlockFormat::default()
        };
        // The project's copy of the symbol carries the format.
        let p = s.project.as_mut().unwrap();
        let mut symbol =
            seized_core::project_symbols::find(&p.session.doc, "IEC_Symbol", 1).unwrap();
        symbol.block_formats.push(SymbolFormat {
            index: 2,
            format: format.clone(),
        });
        let changes =
            seized_core::project_symbols::update_symbol(&p.session.doc, "IEC_Symbol", &symbol)
                .unwrap();
        p.session.commit_system("symbol", changes).unwrap();
        let page = s.open_pages()[0];
        let id = s
            .place_symbol(page, pt(100.0, 200.0), "IEC_Symbol", 1, VariantName::A)
            .unwrap();
        let o = s.session().unwrap().doc.get(id).unwrap();
        assert_eq!(
            o.props.get(FORMAT_KEY, 2).and_then(|v| v.as_text()),
            Some(format.to_text().as_str())
        );
        assert!(o.props.get(FORMAT_KEY, 1).is_none());
    }

    #[test]
    fn user_defined_properties_are_made_in_their_dialog() {
        // EDT-057 acceptance: a name without a dot is rejected; EDT-056 acceptance: the
        // new property appears on assigned objects (functions by default).
        use seized_core::user_properties as up;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        h.state_mut()
            .run("data.user_properties", &mut ActionContext::new());
        h.run_steps(8);
        let window = || Role::Window;
        h.get_by_role_and_label(window(), "User-defined properties")
            .get_by_label("New")
            .click();
        h.run_steps(8);
        let name = |h: &mut Checked, text: &str| {
            let field = h.get_by_role_and_label(Role::TextInput, "Identifying name");
            field.focus();
            h.run_steps(2);
            h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
            h.event(egui::Event::Text(text.into()));
            h.run_steps(4);
        };
        name(&mut h, "abc");
        h.get_by_label("Create").click();
        h.run_steps(8);
        h.get_by_label_contains("at least one dot");
        assert!(up::all(&h.state().state.session().unwrap().doc).is_empty());
        name(&mut h, "Acme.Rating");
        h.get_by_label("Create").click();
        h.run_steps(8);
        let s = &h.state().state;
        assert_eq!(up::all(&s.session().unwrap().doc).len(), 1);
        assert!(
            s.session()
                .unwrap()
                .registry
                .get(seized_core::function::CLASS, "Acme.Rating")
                .is_some()
        );
        // The tree shows it under its first level.
        h.get_by_label("Acme");
        // In the tree, and as the selected property's name.
        assert_eq!(h.get_all_by_label("Acme.Rating").count(), 2);
    }

    #[test]
    fn a_components_property_text_is_edited_in_place() {
        // GED-071 acceptance: direct edit the technical characteristics text; the property
        // value updates. The displayed DT edits the DT's blocks; unlisted properties stay
        // closed to direct editing.
        use seized_core::arrangement::{KEY, PlacedProperty};
        use seized_core::command::Change;
        use seized_core::symbol::{Placeholder, VariantName};
        use seized_core::value::Value;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let id = {
            let s = &mut h.state_mut().state;
            let page = s.open_pages()[0];
            let id = s
                .place_symbol(page, pt(100.0, 200.0), "IEC_Symbol", 1, VariantName::A)
                .unwrap();
            let doc = &s.session().unwrap().doc;
            let mut a = seized_core::component::arrangements(doc, doc.get(id).unwrap())
                .unwrap()
                .shown;
            a.properties.push(PlacedProperty::of(&Placeholder {
                rotated: None,
                property: "technical_characteristics".into(),
                slot: 0,
                at: pt(0.0, -10.0),
                align: 0,
                angle: 0.0,
            }));
            let p = s.project.as_mut().unwrap();
            p.session
                .commit(
                    "setup",
                    vec![
                        Change::set(id, "device_identifier", Value::Text("K1".into())),
                        Change::set(id, "technical_characteristics", Value::Text("750".into())),
                        Change::set(id, KEY, Value::Text(a.to_text())),
                    ],
                )
                .unwrap();
            id
        };
        h.run();
        let tc = |h: &Checked| {
            h.state()
                .state
                .session()
                .unwrap()
                .doc
                .get(id)
                .unwrap()
                .get("technical_characteristics")
                .cloned()
        };
        // The text "750" sits lower left at (100, 190): a click selects the component, a
        // slow second click on the text opens the frame on that property.
        click_page_at(&mut h, 101.0, 191.0);
        assert!(h.state().state.element_selection.contains(id));
        click_page_at(&mut h, 101.0, 191.0);
        for _ in 0..4 {
            h.step();
        }
        h.run();
        let d = h
            .state()
            .state
            .direct_edit
            .clone()
            .expect("the frame opens");
        let r = d.property.unwrap();
        assert_eq!(
            (r.property.as_str(), r.slot),
            ("technical_characteristics", 0)
        );
        assert_eq!(d.text, "750");
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.event(egui::Event::Text("1000".into()));
        h.key_press(egui::Key::Enter);
        h.run();
        assert!(h.state().state.direct_edit.is_none());
        assert_eq!(tc(&h), Some(Value::Text("1000".into())));

        // A slow click on the DT text edits the DT.
        let dt = h
            .state()
            .state
            .page_content(h.state().state.open_pages()[0])
            .unwrap()
            .items
            .iter()
            .find(|it| {
                it.placed
                    .as_ref()
                    .is_some_and(|r| r.property == "dt_displayed")
            })
            .and_then(|it| it.text.as_ref())
            .map(|t| t.at)
            .unwrap();
        click_page_at(&mut h, dt.x as f32 - 1.5, dt.y as f32);
        for _ in 0..4 {
            h.step();
        }
        h.run();
        assert_eq!(
            h.state().state.direct_edit.as_ref().map(|d| d.text.clone()),
            Some("-K1".into())
        );
        h.key_press(egui::Key::Escape);
        h.run();
        let s = &mut h.state_mut().state;
        let placed = |key: &str| {
            Some(seized_io::scene::PlacedRef {
                property: key.into(),
                slot: 0,
                index: 0,
            })
        };
        assert!(s.start_direct_edit(id, placed("dt_displayed")));
        assert_eq!(s.direct_edit.as_ref().unwrap().text, "-K1");
        s.direct_edit.as_mut().unwrap().text = "-K7".into();
        s.finish_direct_edit(true).unwrap();
        let o = s.session().unwrap().doc.get(id).unwrap();
        assert_eq!(o.text("device_identifier"), "K7");
        assert!(!s.start_direct_edit(id, placed("representation_type")));
    }

    #[test]
    fn dragging_a_property_text_moves_it_alone() {
        // DEV-040: a drag on a selected component's property text moves that text; the
        // component stays and its arrangement becomes its own, one undoable step.
        use seized_core::command::Change;
        use seized_core::symbol::VariantName;
        use seized_core::value::Value;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let (page, id) = {
            let s = &mut h.state_mut().state;
            let page = s.open_pages()[0];
            let id = s
                .place_symbol(page, pt(100.0, 200.0), "IEC_Symbol", 1, VariantName::A)
                .unwrap();
            let p = s.project.as_mut().unwrap();
            p.session
                .commit(
                    "setup",
                    vec![Change::set(
                        id,
                        "device_identifier",
                        Value::Text("K1".into()),
                    )],
                )
                .unwrap();
            s.element_selection.page = Some(page);
            s.element_selection.ids = [id].into_iter().collect();
            (page, id)
        };
        h.run();
        let dt_at = |h: &Checked| {
            h.state()
                .state
                .page_content(page)
                .unwrap()
                .items
                .iter()
                .find(|it| {
                    it.placed
                        .as_ref()
                        .is_some_and(|r| r.property == "dt_displayed")
                })
                .and_then(|it| it.text.as_ref())
                .map(|t| t.at)
                .unwrap()
        };
        let before = dt_at(&h);
        let screen = |h: &Checked, x: f64, y: f64| {
            h.state()
                .state
                .canvas
                .screen_of(egui::pos2(x as f32, y as f32))
        };
        let from = screen(&h, before.x - 1.5, before.y);
        let to = screen(&h, before.x - 1.5 - 8.0, before.y + 8.0);
        drag(&mut h, from, to, egui::Modifiers::NONE);
        let after = dt_at(&h);
        assert!(
            (after.x - (before.x - 8.0)).abs() < 1e-6,
            "{before:?} -> {after:?}"
        );
        assert!(
            (after.y - (before.y + 8.0)).abs() < 1e-6,
            "{before:?} -> {after:?}"
        );
        let s = &mut h.state_mut().state;
        let o = s.session().unwrap().doc.get(id).unwrap();
        assert_eq!(
            seized_core::component::insertion_point(o),
            Some(pt(100.0, 200.0)),
            "the component stays"
        );
        assert!(o.get(seized_core::arrangement::KEY).is_some());
        assert_eq!(
            s.session().unwrap().history.undo_labels().next(),
            Some("Move property text")
        );
    }

    #[test]
    fn a_symbols_own_arrangement_is_chosen_in_the_display_tab() {
        // ADR-0028: the Display tab offers the symbol's own arrangements of the variant;
        // choosing one references it by name.
        use seized_core::project_arrangements as pa;
        use seized_core::project_symbols;
        use seized_core::symbol::{SymbolArrangement, VariantName};
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let id = {
            let s = &mut h.state_mut().state;
            let page = s.open_pages()[0];
            let p = s.project.as_mut().unwrap();
            let mut coil = project_symbols::find(&p.session.doc, "IEC_Symbol", 1).unwrap();
            coil.arrangements.push(SymbolArrangement {
                name: "Only DT".into(),
                variant: VariantName::A,
                texts: coil.variants[&VariantName::A].texts[..1].to_vec(),
            });
            let c = project_symbols::update_symbol(&p.session.doc, "IEC_Symbol", &coil).unwrap();
            p.session.commit_system("arrangement", c).unwrap();
            let id = s
                .place_symbol(page, pt(100.0, 200.0), "IEC_Symbol", 1, VariantName::A)
                .unwrap();
            s.open_component(id);
            id
        };
        h.run_steps(8);
        let win = || (Role::Window, "Properties (components)");
        h.get_by_role_and_label(win().0, win().1)
            .get_by_label("Display")
            .click();
        h.run_steps(8);
        h.get_by_role_and_label(Role::ComboBox, "Property arrangement")
            .click();
        h.run_steps(8);
        h.get_by_label("Only DT (symbol)").click();
        h.run_steps(8);
        assert_eq!(
            h.get_by_role_and_label(Role::ComboBox, "Property arrangement")
                .value()
                .unwrap_or_default(),
            "Only DT"
        );
        h.get_by_role_and_label(win().0, win().1)
            .get_by_label("OK")
            .click();
        h.run_steps(8);
        let s = &h.state().state;
        let doc = &s.session().unwrap().doc;
        assert_eq!(doc.get(id).unwrap().text(pa::REF_KEY), "Only DT");
        let shown = seized_core::component::arrangements(doc, doc.get(id).unwrap()).unwrap();
        assert_eq!(shown.shown.properties.len(), 1);
        assert!(pa::all(doc).is_empty(), "no project arrangement is made");
    }

    #[test]
    fn a_saved_default_arrangement_is_used_by_inserted_symbols() {
        // DEV-040 acceptance: save arrangement "Compact" as default for a variant;
        // inserting that symbol uses it. DEV-041: usage, Remove unused keeps it, Delete
        // returns its components to the placeholders.
        use seized_core::command::Change;
        use seized_core::project_arrangements as pa;
        use seized_core::symbol::VariantName;
        use seized_core::value::Value;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let (page, first) = {
            let s = &mut h.state_mut().state;
            let page = s.open_pages()[0];
            let id = s
                .place_symbol(page, pt(100.0, 200.0), "IEC_Symbol", 1, VariantName::A)
                .unwrap();
            let p = s.project.as_mut().unwrap();
            p.session
                .commit(
                    "setup",
                    vec![Change::set(
                        id,
                        "device_identifier",
                        Value::Text("K1".into()),
                    )],
                )
                .unwrap();
            s.open_component(id);
            (page, id)
        };
        h.run_steps(8);
        let win = || (Role::Window, "Properties (components)");
        h.get_by_role_and_label(win().0, win().1)
            .get_by_label("Display")
            .click();
        h.run_steps(8);
        if let Some(Dialog::Component(d)) = &mut h.state_mut().state.dialog {
            d.display.as_mut().unwrap().arrangement.properties[0].at.x -= 10.0;
        }
        h.run_steps(8);
        h.get_by_label("Save…").click();
        h.run_steps(8);
        h.get_by_role_and_label(Role::TextInput, "Name").focus();
        h.run_steps(2);
        h.event(egui::Event::Text("Compact".into()));
        h.run_steps(2);
        h.get_by_label("Use as default").click();
        h.run_steps(8);
        h.get_by_role_and_label(win().0, win().1)
            .get_by_label("Save")
            .click();
        h.run_steps(8);
        assert_eq!(
            h.get_by_role_and_label(Role::ComboBox, "Property arrangement")
                .value()
                .unwrap_or_default(),
            "Compact"
        );
        h.get_by_role_and_label(win().0, win().1)
            .get_by_label("OK")
            .click();
        h.run_steps(8);
        let dt_offset = |s: &AppState, id| {
            let content = s.page_content(page).unwrap();
            let o = s.session().unwrap().doc.get(id).unwrap();
            let at = seized_core::component::insertion_point(o).unwrap();
            content
                .items
                .iter()
                .find(|it| {
                    it.id == id
                        && it
                            .placed
                            .as_ref()
                            .is_some_and(|r| r.property == "dt_displayed")
                })
                .and_then(|it| it.text.as_ref())
                .map(|t| (t.at.x - at.x, t.at.y - at.y))
                .unwrap()
        };
        let s = &mut h.state_mut().state;
        let doc = &s.session().unwrap().doc;
        let saved = pa::all(doc);
        assert_eq!(saved.len(), 1);
        assert!(saved[0].default);
        assert_eq!(doc.get(first).unwrap().text(pa::REF_KEY), "Compact");
        let compact = dt_offset(s, first);
        let second = s
            .place_symbol(page, pt(160.0, 200.0), "IEC_Symbol", 1, VariantName::A)
            .unwrap();
        let p = s.project.as_mut().unwrap();
        p.session
            .commit(
                "tag",
                vec![Change::set(
                    second,
                    "device_identifier",
                    Value::Text("K2".into()),
                )],
            )
            .unwrap();
        assert_eq!(dt_offset(s, second), compact, "inserting uses the default");

        h.state_mut()
            .run("tools.property_arrangements", &mut ActionContext::new());
        h.run_steps(8);
        h.get_by_label("Check usage").click();
        h.run_steps(8);
        h.get_by_label("2");
        h.get_by_label("Remove unused").click();
        h.run_steps(8);
        assert_eq!(pa::all(&h.state().state.session().unwrap().doc).len(), 1);
        // The name, then its displayed name (none set: the name again).
        h.get_all_by_label("Compact").next().unwrap().click();
        h.run_steps(8);
        // DEV-041: the components using it go to the search results.
        h.get_by_role_and_label(Role::Window, "Property arrangements")
            .get_by_label("Insert into search results")
            .click();
        h.run_steps(8);
        let mut found: Vec<_> = h.state().state.results.hits.iter().map(|x| x.id).collect();
        found.sort();
        let mut both = vec![first, second];
        both.sort();
        assert_eq!(found, both);
        h.get_by_role_and_label(Role::Window, "Property arrangements")
            .get_by_label("Delete")
            .click();
        h.run_steps(8);
        let s = &h.state().state;
        assert!(pa::all(&s.session().unwrap().doc).is_empty());
        assert_ne!(dt_offset(s, second), compact, "back to the placeholders");
    }

    #[test]
    fn properties_placed_automatically_stack_in_the_path() {
        // DEV-056 acceptance: two properties with automatic Y and offsets 0 and -5 mm
        // appear stacked in the path; X stays the base point's. A page's own value
        // overrides the plot frame's.
        use seized_core::arrangement::{KEY, PlacedProperty};
        use seized_core::command::Change;
        use seized_core::symbol::{Placeholder, VariantName};
        use seized_core::value::{MlText, Value};
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let s = &mut h.state_mut().state;
        let page = s.open_pages()[0];
        let id = s
            .place_symbol(page, pt(100.0, 200.0), "IEC_Symbol", 1, VariantName::A)
            .unwrap();
        let placed = |key: &str, y: f64| {
            let mut p = PlacedProperty::of(&Placeholder {
                rotated: None,
                property: key.into(),
                slot: 0,
                at: pt(2.0, y),
                align: 0,
                angle: 0.0,
            });
            p.auto_y = true;
            p
        };
        let a = seized_core::arrangement::Arrangement {
            variant: VariantName::A,
            properties: vec![
                placed("function_text", 0.0),
                placed("technical_characteristics", -5.0),
            ],
        };
        let mut text = MlText::default();
        text.set(s.lang.clone(), "Pump");
        let p = s.project.as_mut().unwrap();
        p.session
            .commit(
                "setup",
                vec![
                    Change::set(id, "function_text", Value::MlText(text)),
                    Change::set(id, "technical_characteristics", Value::Text("4".into())),
                    Change::set(id, KEY, Value::Text(a.to_text())),
                ],
            )
            .unwrap();
        let at = |s: &AppState| -> Vec<(f64, f64)> {
            s.page_content(page)
                .unwrap()
                .items
                .iter()
                .filter(|it| it.id == id)
                .filter_map(|it| it.text.as_ref())
                .map(|t| (t.at.x, t.at.y))
                .collect()
        };
        let frame_y = seized_core::plot_frame::built_in()[0].auto_y.unwrap();
        assert_eq!(at(s), [(102.0, frame_y), (102.0, frame_y - 5.0)]);
        let p = s.project.as_mut().unwrap();
        p.session
            .commit(
                "page",
                vec![Change::set(
                    page,
                    seized_core::plot_frame::AUTO_Y_KEY,
                    Value::Dec(60.0),
                )],
            )
            .unwrap();
        assert_eq!(at(s), [(102.0, 60.0), (102.0, 55.0)]);
    }

    #[test]
    fn a_contact_adopts_the_coils_dt_and_keeps_it_when_moved_with_shift() {
        // DEV-033 acceptance: in an IEC project a contact without DT to the right of a
        // coil adopts the coil's DT; with Shift-move the contact keeps its old full DT.
        use seized_core::command::Change;
        use seized_core::symbol::VariantName;
        use seized_core::value::Value;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let (page, coil, contact) = {
            let s = &mut h.state_mut().state;
            let page = s.open_pages()[0];
            let coil = s
                .place_symbol(page, pt(100.0, 200.0), "IEC_Symbol", 1, VariantName::A)
                .unwrap();
            let contact = s
                .place_symbol(page, pt(160.0, 200.0), "IEC_Symbol", 4, VariantName::A)
                .unwrap();
            let p = s.project.as_mut().unwrap();
            p.session
                .commit(
                    "tags",
                    vec![
                        Change::set(coil, "device_identifier", Value::Text("K1".into())),
                        Change::set(contact, "device_identifier", Value::Text("S9".into())),
                    ],
                )
                .unwrap();
            s.open_component(contact);
            (page, coil, contact)
        };
        let dt_of = |h: &Checked, id| {
            h.state()
                .state
                .session()
                .unwrap()
                .doc
                .get(id)
                .unwrap()
                .text("device_identifier")
                .to_string()
        };
        let shows_dt = |h: &Checked, id| {
            h.state()
                .state
                .page_content(page)
                .unwrap()
                .items
                .iter()
                .any(|it| {
                    it.id == id
                        && it
                            .placed
                            .as_ref()
                            .is_some_and(|r| r.property == "dt_displayed")
                })
        };
        if let Some(Dialog::Component(d)) = &mut h.state_mut().state.dialog {
            d.displayed.clear();
        }
        h.run_steps(8);
        h.get_by_role_and_label(Role::Window, "Properties (components)")
            .get_by_label("OK")
            .click();
        h.run_steps(8);
        assert_eq!(dt_of(&h, contact), "K1", "adopted");
        assert!(!shows_dt(&h, contact) && shows_dt(&h, coil));
        // Renaming the coil renames the contact.
        h.state_mut().state.open_component(coil);
        if let Some(Dialog::Component(d)) = &mut h.state_mut().state.dialog {
            d.displayed = "-K2".into();
        }
        h.run_steps(8);
        h.get_by_role_and_label(Role::Window, "Properties (components)")
            .get_by_label("OK")
            .click();
        h.run_steps(8);
        assert_eq!(dt_of(&h, contact), "K2");
        // Shift-move: the contact keeps its full DT and shows it at its new place (the
        // drag itself is the editor's, GED-024; Shift is what it holds while committing).
        let s = &mut h.state_mut().state;
        s.element_selection.page = Some(page);
        s.element_selection.ids = [contact].into_iter().collect();
        s.shift_held = true;
        let down = seized_geom::Transform::translate(pt(0.0, -40.0));
        s.transform_elements(page, &down, false).unwrap();
        s.shift_held = false;
        let o = s.session().unwrap().doc.get(contact).cloned().unwrap();
        assert_eq!(
            seized_core::component::insertion_point(&o),
            Some(pt(160.0, 160.0)),
            "moved"
        );
        assert_eq!(dt_of(&h, contact), "K2", "kept with Shift");
        assert!(shows_dt(&h, contact), "now shown");
        // Moved back without Shift beside a coil now named K3: it shows no DT, so it
        // adopts again at its new place.
        let s = &mut h.state_mut().state;
        let p = s.project.as_mut().unwrap();
        p.session
            .commit(
                "rename",
                vec![Change::set(
                    coil,
                    "device_identifier",
                    Value::Text("K3".into()),
                )],
            )
            .unwrap();
        let up = seized_geom::Transform::translate(pt(0.0, 40.0));
        s.transform_elements(page, &up, false).unwrap();
        assert_eq!(
            dt_of(&h, contact),
            "K2",
            "it showed its DT: it does not adopt"
        );
    }

    #[test]
    fn designations_entered_at_the_first_contact_go_to_its_followers() {
        // DEV-036 acceptance: enter 1;2;3;4;5;6 at the first of three contacts: they
        // show 1;2 / 3;4 / 5;6.
        use seized_core::command::Change;
        use seized_core::symbol::{POINT_DESIGNATION, VariantName};
        use seized_core::value::Value;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let contacts: Vec<_> = {
            let s = &mut h.state_mut().state;
            let page = s.open_pages()[0];
            let ids: Vec<_> = [100.0, 140.0, 180.0]
                .into_iter()
                .map(|x| {
                    s.place_symbol(page, pt(x, 200.0), "IEC_Symbol", 4, VariantName::A)
                        .unwrap()
                })
                .collect();
            let p = s.project.as_mut().unwrap();
            p.session
                .commit(
                    "one device",
                    ids.iter()
                        .map(|id| Change::set(*id, "device_identifier", Value::Text("K1".into())))
                        .collect(),
                )
                .unwrap();
            s.open_component(ids[0]);
            ids
        };
        h.run_steps(8);
        if let Some(Dialog::Component(d)) = &mut h.state_mut().state.dialog {
            d.designations = "1\n2\n3\n4\n5\n6".into();
        }
        h.run_steps(8);
        h.get_by_role_and_label(Role::Window, "Properties (components)")
            .get_by_label("OK")
            .click();
        h.run_steps(8);
        let doc = &h.state().state.session().unwrap().doc;
        let points = |id| -> Vec<String> {
            (1..=2)
                .map(|n| {
                    doc.get(id)
                        .unwrap()
                        .props
                        .get(POINT_DESIGNATION, n)
                        .and_then(Value::as_text)
                        .unwrap_or("")
                        .to_string()
                })
                .collect()
        };
        assert_eq!(
            contacts.iter().map(|id| points(*id)).collect::<Vec<_>>(),
            [["1", "2"], ["3", "4"], ["5", "6"]]
        );
    }

    #[test]
    fn the_device_navigator_lists_devices_and_goes_to_their_functions() {
        // FUN-013 acceptance: selecting a function marks all functions of its device;
        // FUN-018: a double-click on a placed one goes to it; FUN-014: Delete.
        use egui_kittest::kittest::NodeT;
        use seized_core::command::Change;
        use seized_core::identifier::Block;
        use seized_core::symbol::VariantName;
        use seized_core::value::Value;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let (page, coil, unplaced) = {
            let s = &mut h.state_mut().state;
            let page = s.open_pages()[0];
            let coil = s
                .place_symbol(page, pt(100.0, 200.0), "IEC_Symbol", 1, VariantName::A)
                .unwrap();
            let p = s.project.as_mut().unwrap();
            let def = p
                .session
                .doc
                .get(coil)
                .unwrap()
                .text(seized_core::function::DEFINITION_KEY)
                .to_string();
            let root = p.root;
            // The coil's DT: the page's structure and K1.
            let mut tag = seized_core::device_tag::blocks_of(p.session.doc.get(coil).unwrap());
            for (b, v) in &mut tag {
                if *b == Block::Device {
                    *v = "K1".into();
                }
            }
            let (unplaced, mut changes) = seized_core::function::create(
                &p.session.doc,
                root,
                &def,
                &tag,
                &Default::default(),
            )
            .unwrap();
            changes.push(Change::set(
                coil,
                "device_identifier",
                Value::Text("K1".into()),
            ));
            p.session.commit("setup", changes).unwrap();
            (page, coil, unplaced)
        };
        h.state_mut().run("data.devices", &mut ActionContext::new());
        h.run_steps(8);
        // The device's header.
        let header = h
            .get_all_by_label("-K1")
            .find(|n| n.accesskit_node().role() == Role::DisclosureTriangle)
            .map(|n| n.rect().center())
            .unwrap();
        h.input_mut().events.push(egui::Event::PointerMoved(header));
        for pressed in [true, false] {
            h.input_mut().events.push(egui::Event::PointerButton {
                pos: header,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
        h.run_steps(8);
        let rows: Vec<String> = h
            .get_all_by(|n| n.label().is_some_and(|l| l.starts_with("Coil")))
            .map(|n| n.accesskit_node().label().unwrap())
            .collect();
        assert_eq!(rows.len(), 2, "{rows:?}");
        assert!(rows.iter().any(|r| r.contains("/1")), "{rows:?}");
        assert!(rows.iter().any(|r| r.contains("(unplaced)")), "{rows:?}");
        // UI-020 acceptance: the placed multi-line main function shows its representation
        // and main-function icons, each with its own tooltip; the device row its icon.
        for icon in ["Multi-line", "Main function", "Unplaced", "Device"] {
            assert!(
                h.query_all_by_label(icon).next().is_some(),
                "no {icon} icon"
            );
        }
        // Select the unplaced one: the device's placed coil is marked too.
        h.get_by(|n| n.label().is_some_and(|l| l.contains("(unplaced)")))
            .click();
        h.run_steps(8);
        let marked = h.state().state.device_nav_marked();
        assert!(marked.contains(&coil) && marked.contains(&unplaced));
        // Go to the coil.
        h.state_mut().state.element_selection.ids.clear();
        let placed = h
            .get_by(|n| {
                n.label()
                    .is_some_and(|l| l.starts_with("Coil") && l.contains("/1"))
            })
            .rect()
            .center();
        let t0 = h.ctx.input(|i| i.time);
        for k in 1..=2 {
            h.input_mut().time = Some(t0 + 0.1 * f64::from(k));
            for pressed in [true, false] {
                h.input_mut().events.push(egui::Event::PointerButton {
                    pos: placed,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            h.step();
        }
        h.run_steps(8);
        let s = &h.state().state;
        assert_eq!(s.selected_page, Some(page));
        assert!(s.element_selection.contains(coil));
        // Delete the unplaced function after confirming.
        h.get_by(|n| n.label().is_some_and(|l| l.contains("(unplaced)")))
            .click_secondary();
        h.run_steps(8);
        h.get_all_by_label("Delete").last().unwrap().click();
        h.run_steps(8);
        h.get_by_role_and_label(Role::Window, "Delete functions")
            .get_by_label("Delete")
            .click();
        h.run_steps(8);
        let doc = &h.state().state.session().unwrap().doc;
        assert!(doc.get(unplaced).is_none());
        assert!(doc.get(coil).is_some());
    }

    #[test]
    fn new_functions_come_from_a_numbering_pattern_and_devices_rename() {
        // FUN-017 acceptance: pattern 1a,1b,2a-8b shows 16 and creates them in the
        // navigator. FUN-014 acceptance: renaming a DT re-sorts its functions under it.
        use egui_kittest::kittest::NodeT;
        use seized_core::command::Change;
        use seized_core::symbol::VariantName;
        use seized_core::value::Value;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        {
            let s = &mut h.state_mut().state;
            let page = s.open_pages()[0];
            let pin = s
                .place_symbol(page, pt(100.0, 200.0), "IEC_Symbol", 1, VariantName::A)
                .unwrap();
            let p = s.project.as_mut().unwrap();
            p.session
                .commit(
                    "tag",
                    vec![Change::set(
                        pin,
                        "device_identifier",
                        Value::Text("X1".into()),
                    )],
                )
                .unwrap();
        }
        h.state_mut().run("data.devices", &mut ActionContext::new());
        h.run_steps(8);
        let header = h
            .get_all_by_label("-X1")
            .find(|n| n.accesskit_node().role() == Role::DisclosureTriangle)
            .unwrap();
        header.click_secondary();
        h.run_steps(8);
        h.get_by_label("New functions…").click();
        h.run_steps(8);
        h.get_by_role_and_label(Role::Window, "Generate functions");
        h.get_by_role_and_label(Role::TextInput, "Numbering pattern")
            .focus();
        h.run_steps(2);
        h.event(egui::Event::Text("1a,1b,2a-8b".into()));
        h.run_steps(8);
        h.get_by_label("16");
        let count = |h: &Checked, tag: &str| {
            let s = &h.state().state;
            seized_core::function::devices(&s.session().unwrap().doc, &s.completion())
                .into_iter()
                .find(|d| d.tag.ends_with(tag))
                .map_or(0, |d| d.functions.len())
        };
        h.get_by_role_and_label(Role::Window, "Generate functions")
            .get_by_label("OK")
            .click();
        h.run_steps(8);
        assert!(h.state().state.dialog.is_none());
        assert_eq!(count(&h, "-X1"), 17, "the coil and 16 new ones");
        // Rename the device.
        let functions: Vec<_> = {
            let s = &h.state().state;
            seized_core::function::devices(&s.session().unwrap().doc, &s.completion())
                .into_iter()
                .find(|d| d.tag.ends_with("-X1"))
                .unwrap()
                .functions
        };
        let full = {
            let s = &h.state().state;
            seized_core::function::devices(&s.session().unwrap().doc, &s.completion())
                .into_iter()
                .find(|d| d.tag.ends_with("-X1"))
                .unwrap()
                .tag
        };
        h.state_mut().state.dialog = Some(Dialog::RenameDevice(crate::device_nav::RenameDialog {
            functions,
            full_dt: full.replace("-X1", "-X7"),
            error: None,
        }));
        h.run_steps(8);
        h.get_by_role_and_label(Role::Window, "Rename device")
            .get_by_label("OK")
            .click();
        h.run_steps(8);
        assert_eq!((count(&h, "-X1"), count(&h, "-X7")), (0, 17));
        h.get_by_label("-X7");
    }

    #[test]
    fn a_placement_returns_and_is_placed_again_from_the_navigator() {
        // FUN-055 acceptance: selecting a graphic object and a contact returns only the
        // contact. FUN-029 acceptance: placing it again keeps all its data.
        use seized_core::command::Change;
        use seized_core::symbol::VariantName;
        use seized_core::value::Value;
        use seized_geom::{Shape, pt};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let (page, contact, line) = {
            let s = &mut h.state_mut().state;
            let page = s.open_pages()[0];
            let contact = s
                .place_symbol(page, pt(100.0, 200.0), "IEC_Symbol", 4, VariantName::A)
                .unwrap();
            let p = s.project.as_mut().unwrap();
            p.session
                .commit(
                    "text",
                    vec![Change::set(
                        contact,
                        "device_identifier",
                        Value::Text("K4".into()),
                    )],
                )
                .unwrap();
            s.draw(
                page,
                vec![Shape::Line {
                    a: pt(10.0, 10.0),
                    b: pt(50.0, 10.0),
                }],
            )
            .unwrap();
            let line = s
                .session()
                .unwrap()
                .doc
                .children(page)
                .find(|o| o.class == seized_core::props::class::GRAPHICAL_ELEMENT)
                .unwrap()
                .id;
            s.element_selection.page = Some(page);
            s.element_selection.ids = [contact, line].into_iter().collect();
            (page, contact, line)
        };
        h.state_mut()
            .run("edit.delete_placement", &mut ActionContext::new());
        let s = &h.state().state;
        let doc = &s.session().unwrap().doc;
        let o = doc.get(contact).unwrap();
        assert!(
            !seized_core::function::Function(o).is_placed(doc),
            "the contact"
        );
        assert_eq!(o.text("device_identifier"), "K4");
        assert_eq!(doc.get(line).unwrap().parent, Some(page), "not the line");
        // Place it again: symbol selection with the contact's symbol preselected, OK, one
        // click; no properties dialog, the command ends.
        let d = s.place_functions_dialog(vec![contact]);
        assert_eq!(d.selected, Some(("IEC_Symbol".to_string(), 4)));
        h.state_mut().state.dialog = Some(Dialog::SymbolSelect(d));
        h.run_steps(8);
        h.get_by_role_and_label(Role::Window, "Symbol selection")
            .get_by_label("OK")
            .click();
        h.run_steps(8);
        click_page_at(&mut h, 150.0, 120.0);
        h.run_steps(4);
        let s = &h.state().state;
        let doc = &s.session().unwrap().doc;
        let o = doc.get(contact).unwrap();
        assert!(seized_core::function::Function(o).is_placed(doc));
        assert_eq!(o.text("device_identifier"), "K4");
        assert!(s.dialog.is_none(), "no properties dialog");
        assert!(
            !s.tools.active.is_running(),
            "the command ends with the last"
        );
    }

    #[test]
    fn exchanging_dts_and_converting_to_graphic_are_one_step_each() {
        // DEV-045 acceptance: with a component of -M1 and one of -M2 selected, Exchange DTs
        // gives each the other's DT. GED-030 acceptance: Convert to graphic leaves grouped
        // graphics in place of the component and no function behind.
        use seized_core::command::Change;
        use seized_core::symbol::VariantName;
        use seized_core::value::Value;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let (page, a, b) = {
            let s = &mut h.state_mut().state;
            let page = s.open_pages()[0];
            let a = s
                .place_symbol(page, pt(60.0, 200.0), "IEC_Symbol", 1, VariantName::A)
                .unwrap();
            let b = s
                .place_symbol(page, pt(140.0, 200.0), "IEC_Symbol", 1, VariantName::A)
                .unwrap();
            let p = s.project.as_mut().unwrap();
            p.session
                .commit(
                    "tags",
                    vec![
                        Change::set(a, "device_identifier", Value::Text("M1".into())),
                        Change::set(b, "device_identifier", Value::Text("M2".into())),
                    ],
                )
                .unwrap();
            s.element_selection.page = Some(page);
            s.element_selection.ids = [a, b].into_iter().collect();
            (page, a, b)
        };
        assert!(h.state().state.exchange_pair().is_some());
        h.state_mut()
            .run("data.exchange_devices", &mut ActionContext::new());
        let dt = |h: &Checked, id| {
            let doc = &h.state().state.session().unwrap().doc;
            doc.get(id).unwrap().text("device_identifier").to_string()
        };
        assert_eq!((dt(&h, a), dt(&h, b)), ("M2".into(), "M1".into()));
        // One step: undo restores both.
        h.state_mut().run("edit.undo", &mut ActionContext::new());
        assert_eq!((dt(&h, a), dt(&h, b)), ("M1".into(), "M2".into()));
        // Convert -M1 to graphics.
        {
            let s = &mut h.state_mut().state;
            s.element_selection.page = Some(page);
            s.element_selection.ids = [a].into_iter().collect();
        }
        h.state_mut()
            .run("edit.convert_to_graphic", &mut ActionContext::new());
        let s = &h.state().state;
        let doc = &s.session().unwrap().doc;
        assert!(doc.get(a).is_none(), "no function behind");
        assert!(doc.get(b).is_some(), "only the selected one");
        assert!(
            doc.children(page)
                .any(|o| o.class == seized_core::props::class::GROUP),
            "grouped graphics in its place"
        );
        assert!(s.element_selection.ids.is_empty());
    }

    #[test]
    fn function_flags_are_set_per_function_and_graphics_leave_the_navigator() {
        // DEV-051 acceptance: with signal isolation on, Net-connecting is greyed; switched to
        // Graphic, the function leaves the device navigator.
        use egui_kittest::kittest::NodeT;
        use seized_core::function::{self, Flag, Representation};
        use seized_core::symbol::VariantName;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let coil = {
            let s = &mut h.state_mut().state;
            let page = s.open_pages()[0];
            let coil = s
                .place_symbol(page, pt(100.0, 200.0), "IEC_Symbol", 1, VariantName::A)
                .unwrap();
            s.open_component(coil);
            coil
        };
        h.run_steps(8);
        let win = (Role::Window, "Properties (components)");
        h.get_by_role_and_label(win.0, win.1)
            .get_by_label("Symbol / function data")
            .click();
        h.run_steps(8);
        let greyed = |h: &Checked| {
            h.get_by_role_and_label(Role::CheckBox, "Net-connecting")
                .accesskit_node()
                .is_disabled()
        };
        assert!(!greyed(&h));
        h.get_by_role_and_label(Role::CheckBox, "Safety function")
            .click();
        h.get_by_role_and_label(Role::CheckBox, "With signal isolation")
            .click();
        h.run_steps(8);
        assert!(greyed(&h), "signal isolation implies net isolation");
        if let Some(Dialog::Component(d)) = &mut h.state_mut().state.dialog {
            d.representation = Representation::Graphical;
        }
        h.run_steps(4);
        h.get_by_role_and_label(win.0, win.1)
            .get_by_label("OK")
            .click();
        h.run_steps(8);
        let s = &h.state().state;
        let doc = &s.session().unwrap().doc;
        let f = function::Function(doc.get(coil).unwrap());
        assert!(f.flag(Flag::Safety) && f.flag(Flag::SignalIsolation));
        assert!(!f.flag(Flag::NetConnecting));
        let tree = seized_core::device_tree::tree(&s.derived().unwrap(), None);
        assert!(
            !tree
                .iter()
                .flat_map(|r| &r.devices)
                .flat_map(|d| &d.functions)
                .any(|f| f.id == coil),
            "a graphic function is not in the device navigator"
        );
    }

    #[test]
    fn global_editing_renames_every_function_of_the_device() {
        // DEV-047 acceptance: in global mode rename -K1 to -K5 at the coil: the contact
        // follows, after a confirmation. Off, only the coil changes. The contact is on
        // another page, so it does not adopt the coil's DT (ADR-0020).
        use seized_core::command::Change;
        use seized_core::symbol::VariantName;
        use seized_core::value::Value;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1", "2"]);
        let (coil, contact) = {
            let s = &mut h.state_mut().state;
            let pages: Vec<_> =
                seized_core::page::pages(&s.session().unwrap().doc, &s.page_structure)
                    .iter()
                    .map(|p| p.0.id)
                    .collect();
            let coil = s
                .place_symbol(pages[0], pt(60.0, 200.0), "IEC_Symbol", 1, VariantName::A)
                .unwrap();
            let contact = s
                .place_symbol(pages[1], pt(140.0, 200.0), "IEC_Symbol", 4, VariantName::A)
                .unwrap();
            let p = s.project.as_mut().unwrap();
            p.session
                .commit(
                    "tags",
                    vec![
                        Change::set(coil, "device_identifier", Value::Text("K1".into())),
                        Change::set(contact, "device_identifier", Value::Text("K1".into())),
                    ],
                )
                .unwrap();
            (coil, contact)
        };
        let dt = |h: &Checked, id| {
            let doc = &h.state().state.session().unwrap().doc;
            doc.get(id).unwrap().text("device_identifier").to_string()
        };
        let rename = |h: &mut Checked, to: &str| {
            h.state_mut().state.open_component(coil);
            if let Some(Dialog::Component(d)) = &mut h.state_mut().state.dialog {
                d.displayed = to.into();
            }
            h.run_steps(8);
            h.get_by_role_and_label(Role::Window, "Properties (components)")
                .get_by_label("OK")
                .click();
            h.run_steps(8);
        };
        // Off: only the coil.
        rename(&mut h, "-K2");
        assert_eq!((dt(&h, coil), dt(&h, contact)), ("K2".into(), "K1".into()));
        h.state_mut().run("edit.undo", &mut ActionContext::new());
        // On: asked, then the whole device.
        h.state_mut()
            .run("edit.global_editing", &mut ActionContext::new());
        rename(&mut h, "-K5");
        assert!(matches!(
            &h.state().state.dialog,
            Some(Dialog::Component(d)) if d.global_question == Some(1)
        ));
        assert_eq!(dt(&h, contact), "K1", "nothing before the answer");
        h.get_by_label("Yes").click();
        h.run_steps(8);
        assert!(h.state().state.dialog.is_none());
        assert_eq!((dt(&h, coil), dt(&h, contact)), ("K5".into(), "K5".into()));
        // One step.
        h.state_mut().run("edit.undo", &mut ActionContext::new());
        assert_eq!((dt(&h, coil), dt(&h, contact)), ("K1".into(), "K1".into()));
    }

    #[test]
    fn deleting_in_the_schematic_removes_only_the_selected_functions() {
        // FUN-030: deleting the coil in the schematic deletes its function; the device's
        // placed contact and its unplaced auxiliary function survive.
        use seized_core::command::Change;
        use seized_core::function;
        use seized_core::identifier::Block;
        use seized_core::symbol::VariantName;
        use seized_core::value::Value;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let (coil, contact, unplaced) = {
            let s = &mut h.state_mut().state;
            let page = s.open_pages()[0];
            let coil = s
                .place_symbol(page, pt(60.0, 200.0), "IEC_Symbol", 1, VariantName::A)
                .unwrap();
            let contact = s
                .place_symbol(page, pt(300.0, 100.0), "IEC_Symbol", 4, VariantName::A)
                .unwrap();
            let tag = vec![(Block::Device, "K1".to_string())];
            let completion = s.completion();
            let p = s.project.as_mut().unwrap();
            let key = function::Function(p.session.doc.get(contact).unwrap())
                .definition_key()
                .to_string();
            let (unplaced, mut changes) = function::generate(
                &p.session.doc,
                p.root,
                &key,
                &tag,
                None,
                &["23".into()],
                &completion,
            )
            .unwrap();
            for id in [coil, contact] {
                changes.push(Change::set(
                    id,
                    "device_identifier",
                    Value::Text("K1".into()),
                ));
            }
            p.session.commit("device", changes).unwrap();
            s.element_selection.page = Some(page);
            s.element_selection.ids = [coil].into_iter().collect();
            (coil, contact, unplaced[0])
        };
        h.state_mut().state.delete_elements().unwrap();
        let doc = &h.state().state.session().unwrap().doc;
        assert!(
            doc.get(coil).is_none(),
            "the function goes with its placement"
        );
        assert!(doc.get(contact).is_some(), "only the selection");
        assert!(doc.get(unplaced).is_some(), "unplaced functions survive");
    }

    #[test]
    fn copied_functions_keep_their_displayed_dt_and_paste_unplaced_into_the_navigator() {
        // ADR-0022, DEV-065 acceptance: the coil -K1 on page =A1, managing an unplaced NO
        // contact, copied and pasted on page =A2 shows -K1 there; the pasted result has one
        // unplaced auxiliary as well, renamed =A2-K1. FUN-031 acceptance: pasted into the
        // device navigator, the copied coil comes unplaced.
        use seized_core::command::Change;
        use seized_core::function::{self, Function};
        use seized_core::identifier::Block;
        use seized_core::symbol::VariantName;
        use seized_core::value::Value;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1", "2"]);
        let fd = Block::FunctionDesignation;
        let (b, coil) = {
            let s = &mut h.state_mut().state;
            let pages: Vec<_> =
                seized_core::page::pages(&s.session().unwrap().doc, &s.page_structure)
                    .iter()
                    .map(|p| p.0.id)
                    .collect();
            let (a, b) = (pages[0], pages[1]);
            let coil = s
                .place_symbol(a, pt(60.0, 200.0), "IEC_Symbol", 1, VariantName::A)
                .unwrap();
            let completion = s.completion();
            let p = s.project.as_mut().unwrap();
            let tag = vec![(fd, "A1".to_string()), (Block::Device, "K1".to_string())];
            let (_, mut changes) = function::generate(
                &p.session.doc,
                p.root,
                "electrical_engineering/coils_contacts_and_protective_circuits/no_contact/no_contact_2_connection_points/no_auxiliary_contact",
                &tag,
                None,
                &["13".into()],
                &completion,
            )
            .unwrap();
            changes.extend([
                Change::set(a, fd.key(), Value::Text("A1".into())),
                Change::set(b, fd.key(), Value::Text("A2".into())),
                Change::set(coil, fd.key(), Value::Text("A1".into())),
                Change::set(coil, "device_identifier", Value::Text("K1".into())),
                Change::set(coil, function::MANAGE_AUXILIARIES_KEY, Value::Bool(true)),
            ]);
            p.session.commit("setup", changes).unwrap();
            s.element_selection.page = Some(a);
            s.element_selection.ids = [coil].into_iter().collect();
            s.store_clip(false, String::new()).unwrap();
            (b, coil)
        };
        let unplaced = |h: &Checked, fd_value: &str| {
            let doc = &h.state().state.session().unwrap().doc;
            doc.of_class(function::CLASS)
                .filter(|o| !Function(o).is_placed(doc) && !Function(o).is_main())
                .filter(|o| o.text(fd.key()) == fd_value && o.text("device_identifier") == "K1")
                .count()
        };
        assert_eq!(unplaced(&h, "A1"), 1);
        // Pasted on =A2.
        h.state_mut()
            .state
            .place_clipboard(b, pt(0.0, 0.0))
            .unwrap();
        {
            let s = &h.state().state;
            let doc = &s.session().unwrap().doc;
            let copy = s
                .element_selection
                .ids
                .iter()
                .find_map(|id| doc.get(*id).filter(|o| o.class == function::CLASS));
            let copy = copy.expect("the coil's copy");
            assert_eq!(copy.parent, Some(b));
            assert_eq!(copy.text(fd.key()), "A2", "completed by its new page");
            assert_eq!(copy.text("device_identifier"), "K1", "shown as before");
            assert_eq!(
                doc.get(coil).unwrap().text(fd.key()),
                "A1",
                "the original stays"
            );
        }
        assert_eq!(unplaced(&h, "A2"), 1, "its auxiliary came along, renamed");
        assert_eq!(unplaced(&h, "A1"), 1, "the original's stays");
        // One step.
        h.state_mut().run("edit.undo", &mut ActionContext::new());
        assert_eq!(unplaced(&h, "A2"), 0);
        // Into the device navigator: unplaced.
        let ids = h.state_mut().state.paste_functions().unwrap();
        let s = &h.state().state;
        let doc = &s.session().unwrap().doc;
        let pasted_coil = ids
            .iter()
            .filter_map(|id| doc.get(*id))
            .find(|o| Function(o).is_main())
            .expect("the coil's copy");
        assert!(
            !Function(pasted_coil).is_placed(doc),
            "the placement is lost"
        );
        assert_eq!(pasted_coil.text("device_identifier"), "K1", "its data kept");
        assert_eq!(pasted_coil.text(fd.key()), "A1");
        assert_eq!(ids.len(), 2, "with its managed auxiliary");
    }

    #[test]
    fn swapping_a_symbol_keeps_the_function_and_offers_only_what_fits() {
        // DEV-024 acceptance: a coil swaps for another 2-point symbol keeping its DT; the
        // three-pole main switch is offered only when the component is swapped too.
        use seized_core::command::Change;
        use seized_core::symbol::VariantName;
        use seized_core::value::Value;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let coil = {
            let s = &mut h.state_mut().state;
            let page = s.open_pages()[0];
            let coil = s
                .place_symbol(page, pt(100.0, 200.0), "IEC_Symbol", 1, VariantName::A)
                .unwrap();
            let p = s.project.as_mut().unwrap();
            p.session
                .commit(
                    "tag",
                    vec![Change::set(
                        coil,
                        "device_identifier",
                        Value::Text("K7".into()),
                    )],
                )
                .unwrap();
            s.dialog = Some(Dialog::SymbolSelect(
                crate::symbol_select_ui::SymbolDialog {
                    swap_for: Some(coil),
                    selected: Some(("IEC_Symbol".into(), 4)),
                    ..Default::default()
                },
            ));
            coil
        };
        h.run_steps(8);
        // The list draws only the rows in view: what it offers is asked of the dialog.
        let main_switch = |s: &AppState| {
            let Some(Dialog::SymbolSelect(d)) = &s.dialog else {
                panic!("the dialog is open")
            };
            // The multi-line one, of six points (its single-line counterpart has two).
            crate::symbol_select_ui::offered(s, d).iter().any(|(l, n)| {
                l == seized_core::symbol_starter::NAME
                    && seized_core::project_symbols::find(&s.session().unwrap().doc, l, *n)
                        .is_some_and(|x| x.description == "Main switch, three-pole")
            })
        };
        assert!(!main_switch(&h.state().state), "six points do not fit two");
        h.get_by_label("Exchange the component (its function too)")
            .click();
        h.run_steps(8);
        assert!(main_switch(&h.state().state));
        h.get_by_label("Exchange the component (its function too)")
            .click();
        h.run_steps(8);
        h.get_by_role_and_label(Role::Window, "Symbol selection")
            .get_by_label("OK")
            .click();
        h.run_steps(8);
        let s = &h.state().state;
        let o = s.session().unwrap().doc.get(coil).unwrap();
        assert_eq!(
            seized_core::component::SymbolRef::of(o).unwrap().number,
            4,
            "the symbol is swapped"
        );
        assert_eq!(o.text("device_identifier"), "K7", "the function stays");
        assert!(s.dialog.is_none());
    }

    #[test]
    fn assigning_an_unplaced_function_replaces_the_components_function() {
        // FUN-016 acceptance: assign an unplaced 2-point function to a placed 2-point
        // component with a click; the component's function is replaced.
        use seized_core::command::Change;
        use seized_core::symbol::VariantName;
        use seized_core::value::Value;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let (source, target) = {
            let s = &mut h.state_mut().state;
            let page = s.open_pages()[0];
            let source = s
                .place_symbol(page, pt(60.0, 200.0), "IEC_Symbol", 4, VariantName::A)
                .unwrap();
            let target = s
                .place_symbol(page, pt(140.0, 200.0), "IEC_Symbol", 4, VariantName::A)
                .unwrap();
            let p = s.project.as_mut().unwrap();
            p.session
                .commit(
                    "tag",
                    vec![Change::set(
                        source,
                        "device_identifier",
                        Value::Text("K5".into()),
                    )],
                )
                .unwrap();
            s.delete_placements(&[source]).unwrap();
            s.start_tool(crate::tools::Tool::AssignFunction {
                queue: vec![source],
            });
            (source, target)
        };
        h.run();
        click_page_at(&mut h, 140.0, 200.0);
        h.run_steps(4);
        let s = &h.state().state;
        let doc = &s.session().unwrap().doc;
        assert!(doc.get(target).is_none(), "replaced: {}", s.status);
        let o = doc.get(source).unwrap();
        assert!(seized_core::function::Function(o).is_placed(doc));
        assert_eq!(
            seized_core::component::insertion_point(o),
            Some(pt(140.0, 200.0))
        );
        assert_eq!(o.text("device_identifier"), "K5");
        assert!(!s.tools.active.is_running(), "ends with the last");
    }

    #[test]
    fn the_device_navigator_shows_configured_properties_at_its_functions() {
        // UI-034 acceptance: add the "Function text" property to the device navigator's
        // tree format: nodes show it.
        use egui_kittest::kittest::NodeT;
        use seized_core::command::Change;
        use seized_core::symbol::VariantName;
        use seized_core::value::{MlText, Value};
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        {
            let s = &mut h.state_mut().state;
            let page = s.open_pages()[0];
            let coil = s
                .place_symbol(page, pt(100.0, 200.0), "IEC_Symbol", 1, VariantName::A)
                .unwrap();
            let mut text = MlText::default();
            text.set(s.lang.clone(), "Pump on");
            let p = s.project.as_mut().unwrap();
            p.session
                .commit(
                    "setup",
                    vec![
                        Change::set(coil, "device_identifier", Value::Text("K1".into())),
                        Change::set(coil, "function_text", Value::MlText(text)),
                    ],
                )
                .unwrap();
        }
        h.state_mut().run("data.devices", &mut ActionContext::new());
        h.run_steps(8);
        let header = h
            .get_all_by_label("-K1")
            .find(|n| n.accesskit_node().role() == Role::DisclosureTriangle)
            .unwrap();
        header.click();
        h.run_steps(8);
        assert!(h.query_by_label_contains("Pump on").is_none());
        // The tree format is a block format, made in the format editor (ADR-0031).
        h.get_by_label("Configure…").click();
        h.run_steps(8);
        let window = || Role::Window;
        h.get_by_role_and_label(window(), "Format")
            .get_by_role_and_label(Role::TextInput, "Find")
            .focus();
        h.run_steps(2);
        h.event(egui::Event::Text("function text".into()));
        h.run_steps(8);
        h.get_by_role_and_label(window(), "Format")
            .get_by_label("Function text")
            .click();
        h.run_steps(4);
        h.get_by_label("Add").click();
        h.run_steps(8);
        h.get_by_role_and_label(window(), "Format")
            .get_by_label("OK")
            .click();
        h.run_steps(8);
        h.get_by_label_contains("Pump on");
        assert!(h.state().state.format_editor.is_none());
    }

    #[test]
    fn selecting_a_device_previews_the_pages_of_its_functions() {
        // FUN-018 acceptance: selecting a device with functions on two pages shows both
        // pages in the preview, with the functions marked.
        use egui_kittest::kittest::NodeT;
        use seized_core::command::Change;
        use seized_core::symbol::VariantName;
        use seized_core::value::Value;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1", "2"]);
        let pages = {
            let s = &mut h.state_mut().state;
            let doc = &s.session().unwrap().doc;
            let pages: Vec<_> = seized_core::page::pages(doc, &s.page_structure)
                .iter()
                .map(|p| p.0.id)
                .collect();
            let coil = s
                .place_symbol(pages[0], pt(100.0, 200.0), "IEC_Symbol", 1, VariantName::A)
                .unwrap();
            let contact = s
                .place_symbol(pages[1], pt(100.0, 150.0), "IEC_Symbol", 4, VariantName::A)
                .unwrap();
            let p = s.project.as_mut().unwrap();
            p.session
                .commit(
                    "one device",
                    vec![
                        Change::set(coil, "device_identifier", Value::Text("K1".into())),
                        Change::set(contact, "device_identifier", Value::Text("K1".into())),
                    ],
                )
                .unwrap();
            pages
        };
        h.state_mut().run("data.devices", &mut ActionContext::new());
        h.state_mut().run("view.preview", &mut ActionContext::new());
        h.run_steps(8);
        h.get_all_by_label("-K1")
            .find(|n| n.accesskit_node().role() == Role::DisclosureTriangle)
            .unwrap()
            .click();
        h.run_steps(8);
        let shown = h.state().state.object_preview();
        assert_eq!(
            shown.iter().map(|(p, _)| *p).collect::<Vec<_>>(),
            pages,
            "both pages, in page order"
        );
        assert_eq!(shown[1].1, [pt(100.0, 150.0)]);
    }

    #[test]
    fn a_function_dropped_on_a_page_hangs_on_the_cursor_until_a_click() {
        // UI-022: an unplaced function dragged from the device navigator onto the editor
        // is placed with the next click, with a symbol of its definition.
        use seized_core::symbol::VariantName;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let contact = {
            let s = &mut h.state_mut().state;
            let page = s.open_pages()[0];
            let contact = s
                .place_symbol(page, pt(100.0, 200.0), "IEC_Symbol", 4, VariantName::A)
                .unwrap();
            s.delete_placements(&[contact]).unwrap();
            s.drop_functions(page, vec![contact]);
            assert!(
                matches!(&s.tools.active, crate::tools::Tool::PlaceSymbol { existing, number: 4, .. } if *existing == [contact]),
                "hangs on the cursor"
            );
            contact
        };
        h.run();
        click_page_at(&mut h, 160.0, 120.0);
        h.run_steps(4);
        let s = &h.state().state;
        let doc = &s.session().unwrap().doc;
        let o = doc.get(contact).unwrap();
        assert_eq!(
            seized_core::component::insertion_point(o),
            Some(pt(160.0, 120.0))
        );
        assert!(!s.tools.active.is_running());
    }

    #[test]
    fn a_device_box_drawn_around_a_component_nests_its_dt() {
        // EDT-020 acceptance: a box -A1 containing terminal strip -X1 yields -A1-X1; EDT-024:
        // the box is drawn from two corners and its properties follow.
        use seized_core::command::Change;
        use seized_core::symbol::VariantName;
        use seized_core::value::Value;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let x1 = {
            let s = &mut h.state_mut().state;
            let page = s.open_pages()[0];
            let x1 = s
                .place_symbol(page, pt(120.0, 160.0), "IEC_Symbol", 1, VariantName::A)
                .unwrap();
            let p = s.project.as_mut().unwrap();
            p.session
                .commit(
                    "tag",
                    vec![Change::set(
                        x1,
                        "device_identifier",
                        Value::Text("X1".into()),
                    )],
                )
                .unwrap();
            s.start_tool(crate::tools::Tool::PlaceBox {
                kind: crate::tools::BoxKind::Device,
                first: None,
                existing: None,
            });
            x1
        };
        h.run();
        click_page_at(&mut h, 80.0, 200.0);
        click_page_at(&mut h, 200.0, 120.0);
        h.run_steps(8);
        let s = &h.state().state;
        let doc = &s.session().unwrap().doc;
        let device_box = doc
            .of_class(seized_core::function::CLASS)
            .find(|o| seized_core::boxes::is_device_box(o))
            .expect("a device box");
        assert_eq!(device_box.text("device_identifier"), "A1");
        assert!(
            matches!(s.dialog, Some(Dialog::Component(_))),
            "its properties"
        );
        let full = seized_core::device_tag::full(
            &seized_core::device_tag::blocks_of(doc.get(x1).unwrap()),
            &s.page_structure.syntax,
        );
        assert!(full.ends_with("-A1-X1"), "{full}");
    }

    #[test]
    fn a_polygonal_device_box_is_drawn_point_by_point() {
        // EDT-026 acceptance: a five-point polygon device box is created and its insertion
        // point is its leftmost vertex.
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        h.state_mut()
            .run("insert.device_box_polygon", &mut ActionContext::new());
        h.run();
        for (x, y) in [
            (100.0, 100.0),
            (180.0, 100.0),
            (200.0, 160.0),
            (140.0, 200.0),
            (80.0, 160.0),
        ] {
            click_page_at(&mut h, x, y);
        }
        h.key_press(egui::Key::Space);
        h.run_steps(8);
        let s = &h.state().state;
        let doc = &s.session().unwrap().doc;
        let b = doc
            .of_class(seized_core::function::CLASS)
            .find(|o| seized_core::boxes::is_device_box(o))
            .expect("a device box");
        let shape = seized_core::graphics::shape_of(b).unwrap();
        assert_eq!(shape.element_points().len(), 5, "{shape:?}");
        assert_eq!(seized_core::boxes::anchor(b), Some(pt(80.0, 160.0)));
        assert!(
            matches!(s.dialog, Some(Dialog::Component(_))),
            "its properties"
        );
    }

    #[test]
    fn a_polygonal_plc_box_is_drawn_point_by_point() {
        // EDT-026 for PLC boxes: drawn as a polygon, its insertion point the leftmost vertex.
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        h.state_mut()
            .run("insert.plc_box_polygon", &mut ActionContext::new());
        h.run();
        for (x, y) in [
            (100.0, 100.0),
            (180.0, 100.0),
            (160.0, 180.0),
            (60.0, 140.0),
        ] {
            click_page_at(&mut h, x, y);
        }
        h.key_press(egui::Key::Space);
        h.run_steps(8);
        let s = &h.state().state;
        let doc = &s.session().unwrap().doc;
        let b = doc
            .of_class(seized_core::function::CLASS)
            .find(|o| {
                seized_core::function::Function(o)
                    .definition()
                    .is_some_and(|d| {
                        d.report == seized_core::function_definitions::ReportRole::PlcBox
                    })
            })
            .expect("a PLC box");
        assert_eq!(
            seized_core::graphics::shape_of(b)
                .unwrap()
                .element_points()
                .len(),
            4
        );
        assert_eq!(seized_core::boxes::anchor(b), Some(pt(60.0, 140.0)));
    }

    #[test]
    fn several_device_boxes_edit_together() {
        // EDT-027, EDT-042: two device boxes selected are one type in block editing; a value
        // set there reaches both.
        use seized_geom::{Shape, pt};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let s = &mut h.state_mut().state;
        let page = s.open_pages()[0];
        let mut ids = Vec::new();
        for x in [50.0, 150.0] {
            let shape = Shape::Rectangle {
                corner: pt(x, 100.0),
                width: 40.0,
                height: 40.0,
                angle: 0.0,
            };
            s.insert_box(page, crate::tools::BoxKind::Device, shape)
                .unwrap();
            s.dialog = None;
            let doc = &s.session().unwrap().doc;
            let newest = doc
                .children(page)
                .filter(|o| seized_core::boxes::is_device_box(o) && !ids.contains(&o.id))
                .map(|o| o.id)
                .next()
                .unwrap();
            ids.push(newest);
        }
        let types = crate::property_panel::object_types(&s.session().unwrap().doc, &ids);
        assert_eq!(types.len(), 1, "one type");
        s.set_property(
            &ids,
            "technical_characteristics",
            0,
            Some(seized_core::value::Value::Text("24".into())),
        )
        .unwrap();
        let doc = &s.session().unwrap().doc;
        for id in &ids {
            assert_eq!(
                doc.get(*id).unwrap().get("technical_characteristics"),
                Some(&seized_core::value::Value::Text("24".into()))
            );
        }
    }

    #[test]
    fn several_structure_boxes_edit_together() {
        // EDT-031: two selected structure boxes =A1 and =A2 get the location +L5 together;
        // their function designations, which differ, stay as they are.
        use seized_core::identifier::Block;
        use seized_geom::{Shape, pt};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let s = &mut h.state_mut().state;
        let page = s.open_pages()[0];
        let rect = |x: f64| Shape::Rectangle {
            corner: pt(x, 100.0),
            width: 40.0,
            height: 40.0,
            angle: 0.0,
        };
        let mut ids = Vec::new();
        for (x, fd) in [(50.0, "A1"), (150.0, "A2")] {
            s.insert_box(page, crate::tools::BoxKind::Structure, rect(x))
                .unwrap();
            let Some(Dialog::StructureBox(d)) = &mut s.dialog else {
                panic!("the box's identifiers");
            };
            d.blocks
                .iter_mut()
                .find(|(b, _)| *b == Block::FunctionDesignation)
                .unwrap()
                .1 = fd.into();
            let d = d.clone();
            s.apply_structure_box(&d).unwrap();
            s.dialog = None;
            ids.push(d.ids[0]);
        }
        s.element_selection.page = Some(page);
        s.element_selection.ids = ids.iter().copied().collect();
        s.open_structure_box(ids[1]);
        let Some(Dialog::StructureBox(d)) = &mut s.dialog else {
            panic!("both boxes' identifiers");
        };
        assert_eq!(d.ids, [ids[1], ids[0]]);
        let fd = d
            .blocks
            .iter()
            .find(|(b, _)| *b == Block::FunctionDesignation)
            .unwrap();
        assert_eq!(fd.1, "", "not shared");
        d.blocks
            .iter_mut()
            .find(|(b, _)| *b == Block::LocationDesignation)
            .unwrap()
            .1 = "L5".into();
        let d = d.clone();
        s.apply_structure_box(&d).unwrap();
        let doc = &s.session().unwrap().doc;
        let got: Vec<(String, String)> = ids
            .iter()
            .map(|id| {
                let o = doc.get(*id).unwrap();
                (
                    o.text(Block::FunctionDesignation.key()).to_string(),
                    o.text(Block::LocationDesignation.key()).to_string(),
                )
            })
            .collect();
        assert_eq!(
            got,
            [("A1".into(), "L5".into()), ("A2".into(), "L5".into())]
        );
    }

    #[test]
    fn a_box_given_a_dt_with_a_main_function_becomes_auxiliary() {
        // EDT-027 acceptance: assigning a DT that already has a main function clears the
        // main flag on the new box.
        use seized_geom::{Shape, pt};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let s = &mut h.state_mut().state;
        let page = s.open_pages()[0];
        let rect = |x: f64| Shape::Rectangle {
            corner: pt(x, 100.0),
            width: 40.0,
            height: 40.0,
            angle: 0.0,
        };
        s.insert_box(page, crate::tools::BoxKind::Device, rect(50.0))
            .unwrap();
        s.dialog = None;
        s.insert_box(page, crate::tools::BoxKind::Device, rect(150.0))
            .unwrap();
        let Some(Dialog::Component(d)) = &mut s.dialog else {
            panic!("the second box's properties");
        };
        assert!(d.main, "a new box is its device's main function");
        d.displayed = "-A1".into();
        let d = (**d).clone();
        assert!(s.apply_component(&d).unwrap());
        let doc = &s.session().unwrap().doc;
        let second = doc.get(d.id).unwrap();
        assert_eq!(second.text("device_identifier"), "A1");
        assert!(
            !seized_core::function::Function(second).is_main(),
            "auxiliary"
        );
    }

    #[test]
    fn a_configured_property_shows_on_all_functions_of_its_kind() {
        // DEV-039 acceptance: add a property in the configure dialog; it shows on all
        // functions of that type. Table values are edited by their types.
        use seized_core::symbol::VariantName;
        use seized_core::value::Value;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let (first, second) = {
            let s = &mut h.state_mut().state;
            let page = s.open_pages()[0];
            let a = s
                .place_symbol(page, pt(100.0, 200.0), "IEC_Symbol", 1, VariantName::A)
                .unwrap();
            let b = s
                .place_symbol(page, pt(160.0, 200.0), "IEC_Symbol", 26, VariantName::A)
                .unwrap();
            s.open_component(a);
            (a, b)
        };
        h.run_steps(8);
        h.get_by_label("Configure…").click();
        h.run_steps(8);
        h.get_by_role_and_label(Role::Window, "Configure properties");
        if let Some(Dialog::Component(d)) = &mut h.state_mut().state.dialog {
            d.configure
                .as_mut()
                .unwrap()
                .keys
                .push("symbolic_address".into());
        }
        h.run_steps(8);
        h.get_by_role_and_label(Role::Window, "Configure properties")
            .get_by_label("OK")
            .click();
        h.run_steps(8);
        let row = |h: &Checked, key: &str| match &h.state().state.dialog {
            Some(Dialog::Component(d)) => d.table.iter().position(|(k, _)| k == key),
            _ => panic!("properties"),
        };
        let at = row(&h, "symbolic_address").expect("added to the table");
        if let Some(Dialog::Component(d)) = &mut h.state_mut().state.dialog {
            d.table[at].1 = "Pump_on".into();
            let te = d
                .table
                .iter()
                .position(|(k, _)| k == "technical_characteristics")
                .unwrap();
            d.table[te].1 = "2,5".into();
        }
        h.run_steps(8);
        h.get_by_role_and_label(Role::Window, "Properties (components)")
            .get_by_label("OK")
            .click();
        h.run_steps(8);
        let doc = &h.state().state.session().unwrap().doc;
        let o = doc.get(first).unwrap();
        assert_eq!(
            o.get("symbolic_address"),
            Some(&Value::Text("Pump_on".into()))
        );
        assert_eq!(
            o.get("technical_characteristics"),
            Some(&Value::Text("2,5".into()))
        );
        // The resistor (a general device too) shows it.
        h.state_mut().state.open_component(second);
        h.run_steps(8);
        assert!(row(&h, "symbolic_address").is_some());
    }

    #[test]
    fn a_path_function_text_is_inserted_and_converted() {
        // GED-060 acceptance: insert a path function text above a relay, which takes it as
        // its automatic function text; cleared in the dialog, it no longer feeds it.
        use seized_core::path_text;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let s = &mut h.state_mut().state;
        let page = s.open_pages()[0];
        s.start_tool(crate::tools::Tool::PlaceSymbol {
            library: "IEC_Symbol".into(),
            number: 1,
            variant: seized_core::symbol::VariantName::A,
            ctrl_travel: 0.0,
            first: None,
            existing: Vec::new(),
        });
        s.jump_to(page, pt(68.0, 200.0), false).unwrap();
        s.tools.active = crate::tools::Tool::Idle;
        let automatic = |h: &Checked| {
            let doc = &h.state().state.session().unwrap().doc;
            let k = doc
                .children(page)
                .find(|o| o.class == seized_core::function::CLASS)
                .unwrap();
            match path_text::automatic(doc, k, &path_text::Settings::default()) {
                Some(seized_core::value::Value::MlText(m)) => {
                    m.0.values().next().cloned().unwrap_or_default()
                }
                other => format!("{other:?}"),
            }
        };
        h.state_mut()
            .run("draw.path_function_text", &mut ActionContext::new());
        h.run();
        text_field(&h, "Insert text").focus();
        h.run();
        text_field(&h, "Insert text").type_text("Pump");
        h.key_press(egui::Key::Enter);
        h.run();
        h.state_mut()
            .state
            .input_entry(page, "68 228", false)
            .unwrap();
        assert_eq!(automatic(&h), "Pump");
        let doc = &h.state().state.session().unwrap().doc;
        let t = doc.children(page).find(|o| path_text::is(o)).unwrap().id;
        h.state_mut().state.open_text(t);
        h.run();
        h.get_by_role_and_label(Role::Window, "Text properties")
            .get_by_label("Path function text")
            .click();
        h.run();
        h.get_by_role_and_label(Role::Window, "Text properties")
            .get_by_label("OK")
            .click();
        h.run();
        assert_eq!(automatic(&h), "None");
        let doc = &h.state().state.session().unwrap().doc;
        assert!(!path_text::is(doc.get(t).unwrap()), "an ordinary text");
    }

    #[test]
    fn coordinate_entry_places_a_symbols_insertion_point() {
        // GED-037: for symbols only the insertion point is entered.
        use seized_core::symbol::VariantName;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let s = &mut h.state_mut().state;
        let page = s.open_pages()[0];
        s.start_tool(crate::tools::Tool::PlaceSymbol {
            library: "IEC_Symbol".into(),
            number: 1,
            variant: VariantName::A,
            ctrl_travel: 0.0,
            first: None,
            existing: Vec::new(),
        });
        s.jump_to(page, pt(52.0, 148.0), false).unwrap();
        let doc = &s.session().unwrap().doc;
        let placed = doc
            .children(page)
            .find(|o| o.class == seized_core::function::CLASS)
            .unwrap();
        assert_eq!(
            seized_core::component::insertion_point(placed),
            Some(pt(52.0, 148.0))
        );
    }

    #[test]
    fn alt_and_ctrl_arrows_jump_to_insertion_points() {
        // GED-005: Alt+arrow jumps to the next symbol insertion point in that direction;
        // Ctrl+arrow to the next crossing of the lines through all insertion points.
        use seized_core::symbol::VariantName;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        {
            let s = &mut h.state_mut().state;
            let page = s.open_pages()[0];
            for (x, y) in [(100.0, 200.0), (160.0, 200.0), (160.0, 120.0)] {
                s.place_symbol(page, pt(x, y), "IEC_Symbol", 4, VariantName::A)
                    .unwrap();
            }
            s.canvas.has_keys = true;
            s.canvas.key_cursor = Some(egui::pos2(100.0, 200.0));
        }
        h.run();
        h.key_press_modifiers(egui::Modifiers::ALT, egui::Key::ArrowRight);
        h.run();
        assert_eq!(
            h.state().state.canvas.key_cursor,
            Some(egui::pos2(160.0, 200.0))
        );
        h.key_press_modifiers(egui::Modifiers::ALT, egui::Key::ArrowDown);
        h.run();
        assert_eq!(
            h.state().state.canvas.key_cursor,
            Some(egui::pos2(160.0, 120.0))
        );
        // Ctrl+Left: the crossing of x = 100 with y = 120, where no symbol is.
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::ArrowLeft);
        h.run();
        assert_eq!(
            h.state().state.canvas.key_cursor,
            Some(egui::pos2(100.0, 120.0))
        );
    }

    #[test]
    fn turned_symbols_take_their_variants() {
        // GED-014 acceptance: a valve turned three times by 90° takes B, C, D; turning by
        // another angle is refused.
        use seized_core::component::SymbolRef;
        use seized_core::symbol::VariantName;
        use seized_geom::{Transform, pt};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let s = &mut h.state_mut().state;
        let page = s.open_pages()[0];
        s.place_symbol(page, pt(100.0, 100.0), "IEC_Symbol", 32, VariantName::A)
            .unwrap();
        let valve = s
            .session()
            .unwrap()
            .doc
            .children(page)
            .find(|o| o.class == seized_core::function::CLASS)
            .unwrap()
            .id;
        s.element_selection.page = Some(page);
        s.element_selection.ids = [valve].into_iter().collect();
        let variant = |s: &AppState| {
            SymbolRef::of(s.session().unwrap().doc.get(valve).unwrap())
                .unwrap()
                .variant
        };
        let mut seen = vec![];
        for _ in 0..3 {
            s.transform_elements(page, &Transform::rotate(90.0, pt(100.0, 100.0)), false)
                .unwrap();
            seen.push(variant(s));
        }
        assert_eq!(seen, [VariantName::B, VariantName::C, VariantName::D]);
        assert!(
            s.transform_elements(page, &Transform::rotate(45.0, pt(100.0, 100.0)), false)
                .is_err()
        );
        assert_eq!(variant(s), VariantName::D, "unchanged");
    }

    #[test]
    fn a_forbidden_identifier_opens_the_syntax_check_dialog() {
        // PDAT-011 acceptance: with the check on, a forbidden character in an identifier
        // opens the dialog on OK. DEV-069: Cancel returns to the page dialog; Ignore stores
        // the identifier anyway.
        use seized_core::value::Value;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let s = &mut h.state_mut().state;
        s.set_setting("project.dt_check.identifiers.enabled", Value::Bool(true))
            .unwrap();
        s.set_setting(
            "project.dt_check.identifiers.charset",
            Value::Text("upper".into()),
        )
        .unwrap();
        h.state_mut().run("page.new", &mut ActionContext::new());
        match &mut h.state_mut().state.dialog {
            Some(Dialog::NewPage {
                name, structure, ..
            }) => {
                *name = "2".into();
                for (b, v) in structure.iter_mut() {
                    if *b == Block::FunctionDesignation {
                        *v = "a1".into();
                    }
                }
            }
            other => panic!("new page dialog expected, got {other:?}"),
        }
        h.run();
        h.get_by_label("OK").click();
        h.run();
        let check = h.get_by_role_and_label(Role::Window, "DT syntax check");
        check.get_by_label("Function designation:");
        check.get_by_label("Cancel").click();
        h.run();
        assert!(
            h.query_by_role_and_label(Role::Window, "DT syntax check")
                .is_none()
        );
        assert!(matches!(
            h.state().state.dialog,
            Some(Dialog::NewPage { .. })
        ));
        assert_eq!(page_count(&h), 1, "nothing was created");

        h.get_by_label("OK").click();
        h.run();
        let check = h.get_by_role_and_label(Role::Window, "DT syntax check");
        check.get_by_label("Ignore").click();
        h.run_steps(3);
        assert_eq!(
            page_count(&h),
            2,
            "the page is stored despite the violation"
        );
        assert!(h.state().state.dialog.is_none(), "OK closed the dialog");
    }

    #[test]
    fn external_document_page_copies_its_file_and_opens_it() {
        // PAGE-011 acceptance: an external document page for a file outside the project,
        // with copying chosen; the file appears in the project's documents folder. The page
        // opens the file and is skipped by paging.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1", "3"]);
        let pdf = tmp.path().join("manual.pdf");
        std::fs::write(&pdf, b"%PDF").unwrap();
        h.state_mut().run(
            "page.new",
            &mut ActionContext::from([("type".to_string(), "external".to_string())]),
        );
        match &mut h.state_mut().state.dialog {
            Some(Dialog::NewPage {
                name,
                document,
                store_document,
                ..
            }) => {
                assert!(*store_document, "copying is proposed");
                *name = "2".into();
                *document = pdf.display().to_string();
            }
            other => panic!("new page dialog expected, got {other:?}"),
        }
        h.run();
        assert!(
            h.query_by_label("Copy into the project's documents folder")
                .is_some()
        );
        h.get_by_label("OK").click();
        // The property panel grows by the page's file properties (storage, original): its
        // scroll area takes a few frames to settle.
        h.run_steps(8);
        let s = &mut h.state_mut().state;
        let path = s.project.as_ref().unwrap().path.clone();
        let stored = seized_store::documents::documents_dir(&path).join("manual.pdf");
        assert_eq!(std::fs::read(&stored).unwrap(), b"%PDF");
        let st = s.page_structure.clone();
        let reference = seized_store::referenced::references(&s.session().unwrap().doc);
        assert_eq!(
            reference[0].file,
            seized_core::files::FileRef::manual("manual.pdf", pdf.to_string_lossy()),
            "manually copied, the original kept (ADR-0013)"
        );
        let pages = seized_core::page::pages(&s.session().unwrap().doc, &st);
        let ids: Vec<_> = pages.iter().map(|p| p.id()).collect();
        let doc_page = pages
            .iter()
            .find(|p| p.page_type() == PageType::External)
            .unwrap();
        assert_eq!(doc_page.0.text("external_document"), "manual.pdf");
        let doc_id = doc_page.id();
        s.open_page(doc_id);
        assert_eq!(
            s.launch,
            Some(crate::state::file_url(&stored)),
            "opens the file"
        );
        // Paging from page 1 skips the document (it sorts as page 2).
        s.open_page(ids[0]);
        s.step_page(1).unwrap();
        assert_eq!(s.selected_page, Some(ids[2]));
    }

    #[test]
    fn pasted_pages_keep_their_components_displayed_dts() {
        // PAGE-019 DT tab, ADR-0022: page =A1/1 with -K1 and -K2, copied into =A2 with -K2
        // changed to -K7 on the DT tab: =A2-K1 and =A2-K7; =A1 keeps its own.
        use seized_core::command::Change;
        use seized_core::identifier::Block;
        use seized_core::symbol::VariantName;
        use seized_core::value::Value;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let fd = Block::FunctionDesignation;
        let page = {
            let s = &mut h.state_mut().state;
            let page = s.open_pages()[0];
            let k1 = s
                .place_symbol(page, pt(60.0, 200.0), "IEC_Symbol", 1, VariantName::A)
                .unwrap();
            let k2 = s
                .place_symbol(page, pt(160.0, 100.0), "IEC_Symbol", 1, VariantName::A)
                .unwrap();
            let p = s.project.as_mut().unwrap();
            p.session
                .commit(
                    "setup",
                    vec![
                        Change::set(page, fd.key(), Value::Text("A1".into())),
                        Change::set(k1, fd.key(), Value::Text("A1".into())),
                        Change::set(k2, fd.key(), Value::Text("A1".into())),
                        Change::set(k1, "device_identifier", Value::Text("K1".into())),
                        Change::set(k2, "device_identifier", Value::Text("K2".into())),
                    ],
                )
                .unwrap();
            s.copy_pages_to(&[page], &[(fd, "A2".into())]).unwrap();
            page
        };
        h.run_steps(8);
        let win = (Role::Window, "Insert pages");
        h.get_by_role_and_label(win.0, win.1)
            .get_by_label("DT")
            .click();
        h.run_steps(8);
        assert!(h.query_by_label("-K1").is_some(), "listed as displayed");
        if let Some(Dialog::PastePages(d)) = &mut h.state_mut().state.dialog {
            let row = d.dts.iter_mut().find(|r| r.source == "-K2").unwrap();
            row.target = "-K7".into();
        }
        h.run_steps(4);
        h.get_by_role_and_label(win.0, win.1)
            .get_by_label("OK")
            .click();
        h.run_steps(8);
        let s = &h.state().state;
        let doc = &s.session().unwrap().doc;
        let on = |p| {
            let mut v: Vec<(String, String)> = doc
                .children(p)
                .filter(|o| o.class == seized_core::function::CLASS)
                .map(|o| {
                    (
                        o.text(fd.key()).to_string(),
                        o.text("device_identifier").to_string(),
                    )
                })
                .collect();
            v.sort();
            v
        };
        let pasted = seized_core::page::pages(doc, &s.page_structure)
            .iter()
            .map(|p| p.0.id)
            .find(|p| *p != page)
            .expect("the pasted page");
        assert_eq!(
            on(pasted),
            [("A2".into(), "K1".into()), ("A2".into(), "K7".into())]
        );
        assert_eq!(
            on(page),
            [("A1".into(), "K1".into()), ("A1".into(), "K2".into())]
        );
    }

    #[test]
    fn pasted_pages_number_their_devices_by_the_insertion_mode() {
        // PAGE-017, PAGE-019, NUM-027: a page pasted into its own structure numbers its
        // devices on (K1, K2 become K3, K4); asked each time, "Do not modify" keeps them.
        use seized_core::command::Change;
        use seized_core::identifier::Block;
        use seized_core::numbering::CopyMode;
        use seized_core::symbol::VariantName;
        use seized_core::value::Value;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let s = &mut h.state_mut().state;
        let page = s.open_pages()[0];
        for (x, dt) in [(60.0, "K1"), (160.0, "K2")] {
            let k = s
                .place_symbol(page, pt(x, 200.0), "IEC_Symbol", 1, VariantName::A)
                .unwrap();
            s.project
                .as_mut()
                .unwrap()
                .session
                .commit(
                    "dt",
                    vec![Change::set(k, Block::Device.key(), Value::Text(dt.into()))],
                )
                .unwrap();
        }
        let pasted = |s: &mut AppState, name: &str, mode: Option<CopyMode>| {
            s.copy_pages_to(&[page], &[]).unwrap();
            let Some(Dialog::PastePages(mut d)) = s.dialog.take() else {
                panic!("paste dialog")
            };
            d.rows[0].name = name.into();
            d.overwrite = false;
            if mode.is_some() {
                assert!(d.mode.is_some(), "asked each time");
                d.mode = mode;
            }
            s.paste_pages(&d).unwrap();
            let doc = &s.session().unwrap().doc;
            let id = seized_core::page::pages(doc, &s.page_structure)
                .iter()
                .find(|p| p.name() == name)
                .unwrap()
                .id();
            let mut v: Vec<String> = doc
                .children(id)
                .filter(|o| o.class == seized_core::function::CLASS)
                .map(|o| o.text(Block::Device.key()).to_string())
                .collect();
            v.sort();
            v
        };
        assert_eq!(pasted(s, "2", None), ["K3", "K4"]);
        s.set_setting(
            seized_core::numbering::COPY_MODE_SETTING,
            Value::Text("prompt".into()),
        )
        .unwrap();
        assert_eq!(pasted(s, "3", Some(CopyMode::Keep)), ["K1", "K2"]);
    }

    #[test]
    fn copying_an_external_page_to_another_project_copies_its_file() {
        // PAGE-011: copied between projects, a stored document goes along.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        let source = {
            let s = &mut h.state_mut().state;
            s.create_project(tmp.path(), "Source").unwrap();
            let pdf = tmp.path().join("plan.pdf");
            std::fs::write(&pdf, b"%PDF-2").unwrap();
            s.create_document_page("9", "", &[], &pdf, true).unwrap();
            let path = s.project.as_ref().unwrap().path.clone();
            s.close_project();
            path
        };
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let s = &mut h.state_mut().state;
        let clip = s.load_copy_source(&source).unwrap();
        s.put_pages(String::new(), clip, None);
        s.open_paste_dialog().unwrap();
        let Some(Dialog::PastePages(d)) = s.dialog.clone() else {
            panic!("paste dialog")
        };
        s.paste_pages(&d).unwrap();
        let target = seized_store::documents::documents_dir(&s.project.as_ref().unwrap().path);
        assert_eq!(std::fs::read(target.join("plan.pdf")).unwrap(), b"%PDF-2");
    }

    /// A file dropped from the file manager.
    #[derive(Debug)]
    struct TestFile(std::path::PathBuf);

    impl egui::DroppedFile for TestFile {
        fn path(&self) -> &std::path::Path {
            &self.0
        }

        fn bytes(&self) -> Result<Vec<u8>, String> {
            std::fs::read(&self.0).map_err(|e| e.to_string())
        }
    }

    /// Drags with the primary button from `from` to `to`, holding `modifiers`.
    fn drag(h: &mut Checked, from: egui::Pos2, to: egui::Pos2, modifiers: egui::Modifiers) {
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers,
        };
        h.input_mut()
            .events
            .push(egui::Event::ModifiersChanged(modifiers));
        h.input_mut().events.push(egui::Event::PointerMoved(from));
        h.step();
        h.input_mut().events.push(button(from, true));
        h.step();
        for k in 1..=10 {
            let p = from + (to - from) * (k as f32 / 10.0);
            h.input_mut().events.push(egui::Event::PointerMoved(p));
            h.step();
        }
        h.input_mut().events.push(button(to, false));
        h.step();
        h.input_mut()
            .events
            .push(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
        h.run();
    }

    fn full_names(h: &Checked) -> Vec<String> {
        let s = &h.state().state;
        let st = &s.page_structure;
        seized_core::page::pages(&s.session().unwrap().doc, st)
            .iter()
            .map(|p| p.full_name(st))
            .collect()
    }

    #[test]
    fn dragging_a_page_onto_a_group_moves_it_there() {
        // UI-022: within the page navigator, dropping moves pages into the target's
        // structure; the move is one undoable step.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        filtered_project(&mut h, tmp.path());
        let from = h.get_by_label_contains("3  ").rect().center();
        let to = h.get_by_label("+K2").rect().center();
        drag(&mut h, from, to, egui::Modifiers::NONE);
        assert_eq!(
            full_names(&h),
            ["=A1+K1/1", "=A1+K2/2", "=A1+K2/3", "=A1+K2/4"]
        );
        let s = &mut h.state_mut().state;
        assert_eq!(
            s.session().unwrap().history.undo_labels().next(),
            Some("Move 1 page(s)")
        );
    }

    #[test]
    fn ctrl_dragging_a_page_copies_it_through_the_adaptation_dialog() {
        // UI-022 / PAGE-017: with Ctrl the drop copies; the target structure is filled in.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        filtered_project(&mut h, tmp.path());
        let from = h.get_by_label_contains("3  ").rect().center();
        let to = h.get_by_label("+K2").rect().center();
        drag(&mut h, from, to, egui::Modifiers::COMMAND);
        match &h.state().state.dialog {
            Some(Dialog::PastePages(d)) => assert!(d.rows[0].structure.iter().any(|(b, v)| *b
                == seized_core::identifier::Block::LocationDesignation
                && v == "K2")),
            other => panic!("adaptation dialog expected, got {other:?}"),
        }
        h.get_by_label("OK").click();
        h.run();
        assert_eq!(full_names(&h).len(), 5, "copied, the original stays");
    }

    #[test]
    fn dropped_files_become_document_pages() {
        // UI-022: a file dropped from the file manager becomes an external document page.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let pdf = tmp.path().join("wiring.pdf");
        std::fs::write(&pdf, b"%PDF").unwrap();
        h.input_mut()
            .dropped_files
            .push(std::sync::Arc::new(TestFile(pdf.clone())));
        h.run();
        let s = &h.state().state;
        let st = &s.page_structure;
        let pages = seized_core::page::pages(&s.session().unwrap().doc, st);
        let doc = pages
            .iter()
            .find(|p| p.page_type() == PageType::External)
            .expect("a document page");
        assert_eq!(
            doc.full_name(st),
            "=A1/2",
            "in the selected page's structure"
        );
        assert_eq!(doc.0.text("external_document"), "wiring.pdf");
    }

    #[test]
    fn project_management_needs_a_database_and_manages_loaded_projects() {
        // PRJ-016 acceptance: without a database a message explains it; once created, the
        // window opens without errors. PRJ-017/018: a loaded directory lists its projects,
        // which can be opened, renamed (onto an existing name only after confirmation),
        // moved and deleted.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        let root = tmp.path().join("plants");
        std::fs::create_dir_all(root.join("north")).unwrap();
        {
            let s = &mut h.state_mut().state;
            for (dir, name) in [(root.clone(), "A"), (root.join("north"), "B")] {
                s.create_project(&dir, name).unwrap();
                s.close_project();
            }
        }
        h.state_mut()
            .run("project.management", &mut ActionContext::new());
        h.run();
        assert!(
            h.query_by_label_contains("No project management database")
                .is_some(),
            "PRJ-016 message"
        );
        let s = &mut h.state_mut().state;
        s.create_management_db(&tmp.path().join("Projects.db"))
            .unwrap();
        assert_eq!(s.management_load(&root, true).unwrap(), 2);
        h.run();
        assert!(h.query_by_label("B").is_some(), "nested project listed");
        h.get_by_label("A").click();
        h.run();
        // The ribbon has an "Open" (page) too; the window is drawn last.
        h.get_all_by_label("Open").last().unwrap().click();
        h.run();
        let a = root.join("A.ssch");
        assert_eq!(
            h.state().state.project.as_ref().map(|p| p.path.clone()),
            Some(a.clone())
        );
        let s = &mut h.state_mut().state;
        s.close_project();
        let b = root.join("north/B.ssch");
        let b = s
            .management_move(&[b], &root)
            .map(|()| root.join("B.ssch"))
            .unwrap();
        assert!(b.exists() && !root.join("north/B.ssch").exists(), "moved");
        assert!(matches!(
            s.management_rename(&b, "A", false),
            Err(seized_store::project_file::ProjectError::Exists(_))
        ));
        let renamed = s.management_rename(&b, "A", true).unwrap();
        assert_eq!(renamed, a);
        let names: Vec<String> = s
            .management_db()
            .unwrap()
            .projects()
            .unwrap()
            .iter()
            .map(|p| p.name())
            .collect();
        assert_eq!(names, ["A"], "the old A went to the trash, B became A");
        s.management_delete(std::slice::from_ref(&a)).unwrap();
        assert!(!a.exists());
        assert!(s.management_db().unwrap().projects().unwrap().is_empty());
    }

    #[test]
    fn copying_a_project_with_only_header_data() {
        // PRJ-019 acceptance: copy with "only header data"; the copy opens with no pages.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1", "2"]);
        h.state_mut().run("project.copy", &mut ActionContext::new());
        h.run();
        assert!(h.query_by_label("Only header data").is_some());
        h.get_by_label("Only header data").click();
        h.run();
        let d = match &h.state().state.dialog {
            Some(Dialog::CopyProject(d)) => d.clone(),
            other => panic!("copy dialog expected, got {other:?}"),
        };
        assert_eq!(d.scope, seized_store::basic_project::CopyScope::HeaderOnly);
        assert_eq!(d.target_name, "P_copy");
        let s = &mut h.state_mut().state;
        s.copy_project(&d).unwrap();
        let p = s.project.as_ref().unwrap();
        assert_eq!(p.path, tmp.path().join("P_copy.ssch"), "the copy is opened");
        assert_eq!(
            p.session
                .doc
                .of_class(seized_core::props::class::PAGE)
                .count(),
            0
        );
        assert!(tmp.path().join("P.ssch").exists(), "the source stays");
    }

    #[test]
    fn backing_up_and_restoring_projects() {
        // PRJ-049 acceptance: with two projects selected the file name is not editable and
        // each backup is named after its project. PRJ-050: restoring onto the project open
        // here asks first, then replaces and reopens it.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        h.state_mut().state.create_project(tmp.path(), "Q").unwrap();
        h.state_mut().state.close_project();
        project_with_pages(&mut h, tmp.path(), &["1", "2"]);
        let (p, q) = (tmp.path().join("P.ssch"), tmp.path().join("Q.ssch"));
        let backups = tmp.path().join("backups");
        let mut d = h.state().state.backup_dialog(vec![p.clone(), q.clone()]);
        d.target_dir = backups.display().to_string();
        d.description = "Before the retrofit".into();
        h.state_mut().state.dialog = Some(Dialog::Backup(d.clone()));
        h.run_steps(8); // the dialog grows into place
        use egui_kittest::kittest::NodeT;
        assert!(
            h.get_by_role_and_label(Role::TextInput, "Backup file name")
                .accesskit_node()
                .is_disabled(),
            "several projects: no file name"
        );
        let s = &mut h.state_mut().state;
        s.back_up_projects(&d).unwrap();
        assert!(backups.join("P.sschbak").is_file() && backups.join("Q.sschbak").is_file());
        let p_mode = s.project.as_ref().map(|o| (o.path.clone(), o.mode));
        assert_eq!(
            p_mode,
            Some((p.clone(), OpenMode::Default)),
            "the open project was closed for the backup and reopened"
        );
        assert_eq!(
            s.settings.text("user.backup.directory"),
            backups.display().to_string(),
            "remembered for next time"
        );

        // The project changes after the backup; restoring brings the old state back.
        s.create_page("3", PageType::SchematicMultiLine, "", "A1", "")
            .unwrap();
        let mut r = match s.restore_dialog() {
            Dialog::Restore(r) => r,
            other => panic!("restore dialog expected, got {other:?}"),
        };
        assert_eq!(r.available.len(), 2, "the last backup directory is listed");
        assert_eq!(r.available[0].1.description, "Before the retrofit");
        r.selected = vec![backups.join("P.sschbak")];
        r.name = "P".into();
        let existing = s.restore_projects(&r, false).unwrap();
        assert_eq!(existing, std::slice::from_ref(&p), "asks before replacing");
        assert!(
            s.project.as_ref().is_some_and(|o| o.path == p),
            "nothing touched yet"
        );
        s.restore_projects(&r, true).unwrap();
        let open = s.project.as_ref().expect("reopened");
        assert_eq!(open.path, p);
        assert_eq!(
            open.session
                .doc
                .of_class(seized_core::props::class::PAGE)
                .count(),
            2,
            "the state of the backup"
        );

        // A second name restores a copy next to it (fresh ids, so both can be open) and
        // opens it.
        r.name = "P_old".into();
        assert!(s.restore_projects(&r, false).unwrap().is_empty());
        assert_eq!(
            s.project.as_ref().map(|o| o.path.clone()),
            Some(tmp.path().join("P_old.ssch"))
        );

        // The dialog lists the backups with their descriptions.
        h.state_mut()
            .run("project.restore", &mut ActionContext::new());
        h.run_steps(8);
        assert_eq!(
            h.get_all_by_label("Before the retrofit").count(),
            2,
            "one description per backup"
        );
        h.get_by_label("P.sschbak").click();
        h.run_steps(4);
        match &h.state().state.dialog {
            Some(Dialog::Restore(r)) => assert_eq!(r.name, "P", "one backup: its name"),
            other => panic!("restore dialog expected, got {other:?}"),
        }
    }

    #[test]
    fn synchronizing_project_data_and_reorganizing() {
        // PRJ-013 with settings ("synchronizing_layers" has the acceptance with layers):
        // "Update project" replaces the target's outdated item, "Complete project" adds the
        // missing one; a page structure that would give pages the same name is refused.
        // PRJ-012: reorganizing the open project closes and reopens it.
        use seized_core::identifier::Block;
        use seized_core::page::PageScheme;
        use seized_core::value::Value;
        use seized_store::project_data;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        let src = tmp.path().join("Src.ssch");
        // The target's plot frame is set first, so it is older than the source's or (within
        // the same second) differing: either way outdated. The clock is real.
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let target = tmp.path().join("P.ssch");
        {
            let s = &mut h.state_mut().state;
            s.create_page("1", PageType::SchematicMultiLine, "", "A2", "")
                .unwrap();
            s.set_setting("project.page.plot_frame", Value::Text("A3".into()))
                .unwrap();
            s.close_project();
            s.create_project(tmp.path(), "Src").unwrap();
            s.set_setting("project.page.plot_frame", Value::Text("A2".into()))
                .unwrap();
            s.set_setting("project.page.grid_pid", Value::Dec(5.0))
                .unwrap();
            s.set_setting(
                "project.structure.page_blocks",
                Value::Text(PageScheme::identifying(&[Block::DocumentType]).to_text()),
            )
            .unwrap();
            s.close_project();
            s.open_project(&target, seized_store::project_file::OpenMode::Default)
                .unwrap();
        }
        h.state_mut()
            .run("project.sync_data", &mut ActionContext::new());
        let mut d = match h.state().state.dialog.clone() {
            Some(Dialog::SyncProjectData(d)) => d,
            other => panic!("sync dialog expected, got {other:?}"),
        };
        d.source = src.display().to_string();
        h.state().state.load_sync_source(&mut d).unwrap();
        h.state_mut().state.dialog = Some(Dialog::SyncProjectData(d.clone()));
        h.run_steps(8);
        h.get_by_label("Target (open project)");

        let s = &mut h.state_mut().state;
        let clash: Vec<_> = d
            .source_items
            .iter()
            .filter(|i| i.name == "project.structure.page_blocks")
            .cloned()
            .collect();
        let err = s.sync_transfer(&mut d, &clash).unwrap_err();
        assert!(err.contains("same name"), "{err}");
        let update = project_data::update_selection(&d.target_items, &d.source_items);
        assert!(update.iter().any(|i| i.name == "project.page.plot_frame"));
        let update: Vec<_> = update
            .into_iter()
            .filter(|i| !i.name.starts_with("project.structure."))
            .collect();
        s.sync_transfer(&mut d, &update).unwrap();
        assert_eq!(s.settings.text("project.page.plot_frame"), "A2", "updated");
        // The target never set a page structure, so "Complete project" offers the clashing
        // one too, and is refused as a whole.
        let complete = project_data::complete_selection(&d.target_items, &d.source_items);
        assert!(s.sync_transfer(&mut d, &complete).is_err());
        let complete: Vec<_> = complete
            .into_iter()
            .filter(|i| !i.name.starts_with("project.structure."))
            .collect();
        s.sync_transfer(&mut d, &complete).unwrap();
        assert_eq!(
            s.settings.get("project.page.grid_pid").unwrap(),
            &Value::Dec(5.0)
        );
        assert_eq!(
            s.settings.text("user.sync.source"),
            src.display().to_string(),
            "remembered"
        );

        let r = crate::project_data_ui::ReorganizeDialog {
            projects: vec![tmp.path().join("P.ssch")],
            advanced: true,
            result: None,
        };
        let summary = s.reorganize_projects(&r).unwrap();
        assert!(summary.starts_with("P: "), "{summary}");
        assert_eq!(
            s.project.as_ref().map(|p| p.path.clone()),
            Some(tmp.path().join("P.ssch")),
            "reopened"
        );
        assert_eq!(s.settings.text("project.page.plot_frame"), "A2");
    }

    #[test]
    fn synchronizing_layers() {
        // PRJ-013 acceptance: the source has a differing layer: "Update project" replaces
        // the target's; "Complete project" adds the source's other layer and changes none of
        // the existing ones. Layers change as one undoable step.
        use seized_core::format::COLOR_KEY;
        use seized_core::layers::NAME_KEY;
        use seized_core::value::Value;
        use seized_store::project_data::{self, Kind};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        let target = tmp.path().join("P.ssch");
        let src = tmp.path().join("Src.ssch");
        let named = |s: &mut crate::state::AppState, name: &str, color: i64| {
            let id = s.new_layer().unwrap();
            s.set_layer(id, NAME_KEY, Some(Value::Text(name.into())))
                .unwrap();
            s.set_layer(id, COLOR_KEY, Some(Value::Int(color))).unwrap();
        };
        {
            let s = &mut h.state_mut().state;
            s.create_project(tmp.path(), "P").unwrap();
            named(s, "Shared", 1);
            s.close_project();
            s.create_project(tmp.path(), "Src").unwrap();
            named(s, "Shared", 5);
            named(s, "Extra", 3);
            s.close_project();
            s.open_project(&target, seized_store::project_file::OpenMode::Default)
                .unwrap();
        }
        h.state_mut()
            .run("project.sync_data", &mut ActionContext::new());
        let mut d = match h.state().state.dialog.clone() {
            Some(Dialog::SyncProjectData(d)) => d,
            other => panic!("sync dialog expected, got {other:?}"),
        };
        d.source = src.display().to_string();
        let s = &mut h.state_mut().state;
        s.load_sync_source(&mut d).unwrap();
        let layer = |items: &[project_data::Item], name: &str| {
            items
                .iter()
                .find(|i| i.kind == Kind::Layer && i.name == name)
                .cloned()
        };
        assert!(
            layer(&d.target_items, "Shared").is_some(),
            "layers are project data"
        );
        assert!(
            layer(&d.target_items, "SEIZED100") == layer(&d.source_items, "SEIZED100"),
            "untouched standard layers are identical"
        );
        let color = |s: &crate::state::AppState, name: &str| {
            s.layers().unwrap().by_name(name).map(|l| l.color)
        };

        let complete: Vec<_> = project_data::complete_selection(&d.target_items, &d.source_items)
            .into_iter()
            .filter(|i| i.kind == Kind::Layer)
            .collect();
        assert_eq!(complete.len(), 1);
        s.sync_transfer(&mut d, &complete).unwrap();
        assert_eq!(color(s, "Extra"), Some(3), "added");
        assert_eq!(
            color(s, "Shared"),
            Some(1),
            "Complete project changes no existing layer"
        );

        let update: Vec<_> = project_data::update_selection(&d.target_items, &d.source_items)
            .into_iter()
            .filter(|i| i.kind == Kind::Layer)
            .collect();
        s.sync_transfer(&mut d, &update).unwrap();
        assert_eq!(color(s, "Shared"), Some(5), "Update project replaces it");
        s.undo(1).unwrap();
        assert_eq!(color(s, "Shared"), Some(1), "undoable");
    }

    fn command_line(line: &str) -> crate::cmdline::CommandLine {
        let args: Vec<String> = line.split_whitespace().map(str::to_string).collect();
        crate::cmdline::CommandLine::parse(&args).unwrap()
    }

    #[test]
    fn command_line_actions_get_their_parameters_as_written() {
        // API-011 acceptance: a custom action shows its three parameters.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        let app = h.state_mut();
        std::rc::Rc::get_mut(&mut app.state.actions)
            .unwrap()
            .register(
                seized_core::action::ActionDef::new("test.echo", "Echo", "Shows its parameters"),
                |s: &mut AppState, a| {
                    s.status = a
                        .params()
                        .map(|(k, v)| format!("{k}={v}"))
                        .collect::<Vec<_>>()
                        .join(" ");
                    Ok(())
                },
            );
        assert!(app.start(&command_line("test.echo /A:1 -b:two /Cc"), true));
        assert_eq!(app.state.status, "A=1 Cc= b=two");
    }

    #[test]
    fn command_line_projects_quiet_runs_and_language() {
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let p = tmp.path().join("P.ssch");
        let app = h.state_mut();
        app.state.close_project();
        // AUTO-008: no project parameter: the most recently opened project is used.
        assert!(app.start(&command_line("page.new /name:7"), true));
        assert_eq!(
            app.state.project.as_ref().map(|o| o.path.clone()),
            Some(p.clone())
        );
        assert_eq!(page_count_of(&app.state), 2);
        // API-010 acceptance (the window part is main's: /Auto runs without one): a quiet
        // automatic run writes the file and succeeds.
        app.state.close_project();
        let target = tmp.path().join("out").join("P.sschbak");
        let line = format!(
            "/Auto /Quiet /Frame:0 project.backup /project:{} /target:{} /description:nightly",
            p.display(),
            target.display()
        );
        assert!(app.start(&command_line(&line), true));
        assert!(target.is_file());
        assert_eq!(
            seized_store::backup::read_info(&target)
                .unwrap()
                .description,
            "nightly"
        );
        // T6.28 acceptance (AUTO-008): print with /Auto /Quiet and a hidden frame prints the
        // page without a dialog.
        let spooler = std::rc::Rc::new(crate::spool::testing::Recording::default());
        app.state.spooler = spooler.clone();
        let line = format!(
            "/NoSplash /Frame:0 /Auto /Quiet print /TYPE:PAGES /PROJECTNAME:{} /PAGENAME:=A1/1",
            p.display()
        );
        assert!(
            app.start(&command_line(&line), true),
            "{:?}",
            app.state.errors
        );
        assert_eq!(spooler.jobs.borrow().len(), 1);
        assert!(app.state.dialog.is_none());
        // With dialogs suppressed, an action that needs one fails into the system messages.
        let errors = app.state.errors.len();
        assert!(!app.start(&command_line("/Quiet project.backup"), true));
        assert!(app.state.dialog.is_none());
        assert!(
            app.state.errors[errors..]
                .iter()
                .any(|e| e.contains("needs a dialog"))
        );
        // Without /Quiet the dialog appears.
        assert!(app.start(&command_line("project.backup"), true));
        assert!(matches!(app.state.dialog, Some(Dialog::Backup(_))));
        app.state.dialog = None;
        // AUTO-009: session language, the stored setting unchanged.
        let stored = app.state.settings.text("user.gui.language");
        assert!(app.start(&command_line("/Language:de_DE"), true));
        assert_eq!(app.state.i18n.lang(), "de");
        assert_eq!(app.state.settings.text("user.gui.language"), stored);
        app.start(&command_line("/Language:xx"), true);
        assert!(app.state.errors.last().unwrap().contains("not installed"));
        // A failing action reports and returns false.
        assert!(!app.start(&command_line("no.such.action"), true));
        app.state.errors.clear(); // all expected
        h.run();
    }

    #[test]
    fn several_projects_open_at_once() {
        // PAGE-001 acceptance: open two projects; both appear in the navigator; selecting
        // pages of both disables Delete. UI-019: a page of the other project makes it
        // current.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        {
            let s = &mut h.state_mut().state;
            s.create_project(tmp.path(), "Alpha").unwrap();
            s.create_page("1", PageType::SchematicMultiLine, "", "A1", "")
                .unwrap();
            s.create_project(tmp.path(), "Beta").unwrap();
            s.create_page("7", PageType::SchematicMultiLine, "", "B2", "")
                .unwrap();
            assert_eq!(s.open_projects().count(), 2, "Alpha stays open");
            assert_eq!(s.project.as_ref().unwrap().name(), "Beta");
        }
        h.run();
        h.get_by_label("Alpha").click(); // the other project's level
        h.run();
        let alpha_page = h.state().state.others[0]
            .project
            .session
            .doc
            .of_class(seized_core::props::class::PAGE)
            .next()
            .unwrap()
            .id;
        h.get_by_label("=A1/1")
            .click_modifiers(egui::Modifiers::COMMAND);
        h.run();
        let s = &h.state().state;
        assert_eq!(
            s.other_selection.len(),
            1,
            "a page of each project selected"
        );
        assert_eq!(
            s.project.as_ref().unwrap().name(),
            "Beta",
            "Ctrl does not switch"
        );
        assert!(!h.state().state.action_enabled("page.delete"));
        assert!(!h.state().state.action_enabled("edit.copy"));
        assert!(h.state().state.action_enabled("page.open"));
        // A plain click on Alpha's page makes Alpha current, with its own selection.
        h.get_by_label("=A1/1").click();
        h.run();
        let s = &h.state().state;
        assert_eq!(s.project.as_ref().unwrap().name(), "Alpha");
        assert_eq!(s.selected_page, Some(alpha_page));
        assert!(s.other_selection.is_empty());
        assert!(h.state().state.action_enabled("page.delete"));
        assert_eq!(s.others[0].project.name(), "Beta");
        // Both editor tabs stay; Beta's page waits to be made current.
        assert_eq!(s.open_pages().len(), 2);
        // Closing the current project makes the other current; Close all closes it too.
        let s = &mut h.state_mut().state;
        s.close_project();
        assert_eq!(s.project.as_ref().unwrap().name(), "Beta");
        assert_eq!(s.open_pages().len(), 1, "Alpha's tab went with it");
        s.close_all_projects();
        assert!(s.project.is_none() && s.others.is_empty());
    }

    #[test]
    fn other_projects_page_tabs_stay_and_name_their_project() {
        // The tab of the other project's page stays, named with its project (it looked gone:
        // its title fell back to the editor's when only the current project was searched).
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let page = h.state().state.open_pages()[0];
        h.state_mut()
            .state
            .create_project(tmp.path(), "Empty")
            .unwrap();
        h.run_steps(4);
        let s = &h.state().state;
        assert_eq!(s.open_pages(), [page]);
        assert!(
            s.selected_page.is_none(),
            "no page of the current project selected"
        );
        // The same at start: the last project reopened, then another opened by the command
        // line.
        let empty = tmp.path().join("Empty.ssch");
        let app = h.state_mut();
        crate::session::flush(&mut app.state);
        app.state.close_project(); // Empty; P becomes current
        crate::session::flush(&mut app.state);
        app.state.close_all_projects();
        let line = format!(
            "/UseLastOpenedProjects:1 project.open /path:{}",
            empty.display()
        );
        assert!(app.start(&command_line(&line), true));
        assert_eq!(app.state.open_projects().count(), 2);
        h.run_steps(4);
        assert_eq!(h.state().state.open_pages().len(), 1, "P's page tab stays");
        // Titled with its project, since it is not the current one's.
        assert!(h.query_by_label("P: =A1/1").is_some());
    }

    #[test]
    fn the_same_project_cannot_be_open_twice() {
        // A restored backup under its own name elsewhere has the same objects as the
        // original: opening both would make object ids ambiguous.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        let s = &mut h.state_mut().state;
        s.create_project(tmp.path(), "P").unwrap();
        let p = tmp.path().join("P.ssch");
        s.close_project();
        let backup = tmp.path().join("P.sschbak");
        seized_store::backup::back_up(
            &p,
            &backup,
            &seized_store::backup::BackupOptions::default(),
            s.env.as_ref(),
        )
        .unwrap();
        let elsewhere = tmp.path().join("old");
        drop(
            seized_store::backup::restore(&backup, &elsewhere, "P", false, s.env.as_ref()).unwrap(),
        );
        s.open_project_confirmed(&p, OpenMode::Default).unwrap();
        let err = s
            .open_project_confirmed(&elsewhere.join("P.ssch"), OpenMode::Default)
            .unwrap_err();
        assert!(err.contains("same project"), "{err}");
        assert_eq!(s.open_projects().count(), 1);
        assert_eq!(
            s.project.as_ref().unwrap().path,
            p,
            "the open one stays current"
        );
    }

    #[test]
    fn project_filters_are_unavailable_with_several_projects_open() {
        // UI-023: with several projects open, project-specific filter schemes are not
        // offered, and saving a filter then does not erase them from the project.
        use seized_core::filter::Filter;
        use seized_core::scheme::SchemeOrigin;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        let s = &mut h.state_mut().state;
        s.create_project(tmp.path(), "A").unwrap();
        s.page_filter
            .schemes
            .create(
                "Shared",
                "",
                SchemeOrigin::Project,
                Filter::default().to_values(),
            )
            .unwrap();
        let set = s.page_filter.schemes.clone();
        s.save_scheme_set(&set).unwrap();
        s.create_project(tmp.path(), "B").unwrap();
        s.make_current(&tmp.path().join("A.ssch")).unwrap();
        assert!(s.page_filter.schemes.get("Shared").is_none(), "hidden");
        s.page_filter
            .schemes
            .create(
                "Mine",
                "",
                SchemeOrigin::User,
                Filter::default().to_values(),
            )
            .unwrap();
        let set = s.page_filter.schemes.clone();
        s.save_scheme_set(&set).unwrap();
        s.close_path(&tmp.path().join("B.ssch"));
        assert!(
            s.page_filter.schemes.get("Shared").is_some(),
            "back, not erased"
        );
        assert!(s.page_filter.schemes.get("Mine").is_some());
    }

    #[test]
    fn project_management_filter_and_edit_mode() {
        // PRJ-020 acceptance: a filter on a property value shows only matching projects;
        // Deactivate and Activate toggle it. PRJ-024: properties are read-only until Edit;
        // Save writes them into the project.
        use seized_core::filter::{Criterion, Filter, Operator, Row};
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        let root = tmp.path().join("plants");
        std::fs::create_dir_all(&root).unwrap();
        {
            let s = &mut h.state_mut().state;
            for name in ["Alpha", "Beta"] {
                s.create_project(&root, name).unwrap();
                s.close_project();
            }
            s.create_management_db(&tmp.path().join("Projects.db"))
                .unwrap();
            s.management_load(&root, true).unwrap();
        }
        h.state_mut()
            .run("project.management", &mut ActionContext::new());
        let s = &mut h.state_mut().state;
        let f = Filter {
            rows: vec![Row::Criterion(Criterion::new(
                "project_name",
                Operator::Equal,
                "Al*",
            ))],
        };
        s.project_filter
            .schemes
            .create(
                "Alphas",
                "",
                seized_core::scheme::SchemeOrigin::User,
                f.to_values(),
            )
            .unwrap();
        s.project_filter.activate(Some("Alphas")).unwrap();
        h.run();
        assert!(h.query_by_label("Alpha").is_some());
        assert!(h.query_by_label("Beta").is_none(), "filtered out");
        h.state_mut().state.project_filter.activate(None).unwrap();
        h.run();
        assert!(h.query_by_label("Beta").is_some(), "deactivated");
        let last = h.state().state.project_filter.last.clone();
        assert_eq!(last.as_deref(), Some("Alphas"), "Activate offers it again");
        // View mode: read-only; Edit makes text properties editable.
        h.get_by_label("Beta").click();
        h.run();
        assert!(
            h.query_by_role_and_label(Role::TextInput, "Creator")
                .is_none(),
            "view mode is read-only"
        );
        // The ribbon has an Edit tab too; the window's button is drawn last.
        h.get_all_by_label("Edit").last().unwrap().click();
        h.run();
        assert!(
            h.query_by_role_and_label(Role::TextInput, "Creator")
                .is_some(),
            "edit mode"
        );
        let s = &mut h.state_mut().state;
        let beta = root.join("Beta.ssch");
        let values = std::collections::BTreeMap::from([(
            "project_description".to_string(),
            "Conveyor line".to_string(),
        )]);
        s.management_save_properties(&beta, &values).unwrap();
        let stored = s.management_db().unwrap().project(&beta).unwrap().unwrap();
        assert_eq!(
            stored
                .properties
                .get("project_description")
                .and_then(seized_core::value::Value::as_ml)
                .and_then(|m| m.0.values().next().cloned())
                .as_deref(),
            Some("Conveyor line"),
            "saved into the project and re-read"
        );
    }

    #[test]
    fn show_users_lists_this_session() {
        // PRJ-038: Show users opens the Users tab with this session's row.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        h.state_mut()
            .run("project.show_users", &mut ActionContext::new());
        h.run();
        assert!(h.query_by_label("Sign-in name").is_some());
        assert!(h.query_by_label("tester").is_some());
        assert!(h.query_by_label("box").is_some());
        assert!(h.query_by_label("Default").is_some());
        h.get_by_label("tester").click();
        h.run();
        h.get_by_label("Copy rows").click();
        h.run();
    }

    fn project_with_pages(h: &mut Checked, dir: &std::path::Path, names: &[&str]) {
        let s = &mut h.state_mut().state;
        s.create_project(dir, "P").unwrap();
        for n in names {
            s.create_page(n, PageType::SchematicMultiLine, "", "A1", "")
                .unwrap();
        }
        h.run();
    }

    #[test]
    fn edit_description_in_property_overview_and_undo() {
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        h.get_by_label("All").click();
        h.run();
        let field = h.get_by_role_and_label(Role::TextInput, "Page description");
        field.focus();
        field.type_text("Motor M1");
        h.run();
        h.key_press(egui::Key::Enter);
        h.run();
        let s = &h.state().state;
        let id = s.selected_page.unwrap();
        let desc = s
            .session()
            .unwrap()
            .doc
            .get(id)
            .unwrap()
            .get("page_description")
            .cloned();
        assert_eq!(
            desc.and_then(|v| v
                .as_ml()
                .and_then(|m| m.get_exact(&s.lang).map(String::from))),
            Some("Motor M1".to_string())
        );
        h.state_mut().run("edit.undo", &mut ActionContext::new());
        h.run();
        let s = &h.state().state;
        assert!(
            s.session()
                .unwrap()
                .doc
                .get(id)
                .unwrap()
                .get("page_description")
                .is_none()
        );
    }

    #[test]
    fn duplicate_page_name_is_refused_in_property_overview() {
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1", "2"]);
        h.get_by_role_and_label(Role::TextInput, "Page name")
            .focus();
        h.run();
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.run();
        h.get_by_role_and_label(Role::TextInput, "Page name")
            .type_text("1");
        h.run();
        h.key_press(egui::Key::Enter);
        h.run();
        let msg = h.state().state.prop_ui.message.clone().unwrap_or_default();
        assert!(msg.contains("already exists"), "message: {msg}");
    }

    #[test]
    fn many_selected_objects_load_on_request() {
        // UI-021 acceptance: select 150 objects: hint appears, "Load all objects" loads all.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        let names: Vec<String> = (1..=150).map(|n| n.to_string()).collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        project_with_pages(&mut h, tmp.path(), &refs);
        let all = {
            let s = &h.state().state;
            page::pages(
                &s.session().unwrap().doc,
                &seized_core::page::PageStructure::default(),
            )
            .iter()
            .map(|p| p.id())
            .collect::<Vec<_>>()
        };
        h.state_mut().state.extra_selection = all.into_iter().collect();
        h.run();
        h.get_by_label_contains("of 150 objects");
        h.get_by_label("Load all objects").click();
        h.run();
        assert!(h.state().state.prop_ui.load_all);
        h.get_by_label_contains("Page (150)");
    }

    #[test]
    fn list_view_sorts_by_description() {
        // PAGE-008 / UI-031 acceptance: double-clicking a header sorts ascending, then
        // descending, then restores the original order.
        use egui_kittest::kittest::NodeT;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        let s = &mut h.state_mut().state;
        s.create_project(tmp.path(), "P").unwrap();
        for (n, d) in [("1", "Bravo"), ("2", "Alpha"), ("3", "Charlie")] {
            s.create_page(n, PageType::SchematicMultiLine, d, "", "")
                .unwrap();
        }
        h.run();
        h.get_by_label("List").click();
        h.run();
        // Text in table cells is exposed as the accessible value (it may be truncated).
        let order = |h: &Checked| -> Vec<String> {
            h.query_all_by(|n| {
                n.value()
                    .is_some_and(|v| ["Alpha", "Bravo", "Charlie"].contains(&v.as_str()))
                    && n.role() == Role::Label
            })
            .filter_map(|n| n.accesskit_node().value())
            .collect()
        };
        // A second apart from earlier clicks (else egui counts a triple click), then two
        // clicks a frame apart (egui does not count two clicks within one frame).
        let double_click = |h: &mut Checked, text: &str| {
            let t = h.ctx.input(|i| i.time) + 1.0;
            h.input_mut().time = Some(t);
            h.step();
            h.get_by(|n| n.value().as_deref() == Some(text)).click();
            h.step();
            h.get_by(|n| n.value().as_deref() == Some(text)).click();
            h.run();
        };
        assert_eq!(order(&h), ["Bravo", "Alpha", "Charlie"], "page order");
        double_click(&mut h, "Page description");
        assert_eq!(order(&h), ["Alpha", "Bravo", "Charlie"]);
        double_click(&mut h, "Page description ⏶");
        assert_eq!(order(&h), ["Charlie", "Bravo", "Alpha"]);
        assert_eq!(h.state().state.nav.mode.sort, Some((1, true)));
        double_click(&mut h, "Page description ⏷");
        assert_eq!(
            order(&h),
            ["Bravo", "Alpha", "Charlie"],
            "original order again"
        );
    }

    #[test]
    fn list_columns_come_from_schemes_and_headers_move() {
        // UI-034: "Configure representation" adds a column, kept as the user's scheme;
        // PAGE-008: any page property can be a column and sorts. UI-031: a header dragged
        // onto another takes its place, remembered per scheme.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = list_with_pages(tmp.path(), 2);
        {
            let s = &mut h.state_mut().state;
            let ids = s.page_index().unwrap().order().to_vec();
            for (id, plot) in ids.iter().zip(["B3", "A4"]) {
                s.set_property(
                    &[*id],
                    "plot_frame_name",
                    0,
                    Some(seized_core::value::Value::Text(plot.into())),
                )
                .unwrap();
            }
        }
        h.run();
        h.get_by(|n| n.value().as_deref() == Some("Full name"))
            .click_secondary();
        h.run();
        h.get_by_label("Configure representation…").click();
        h.run_steps(8);
        assert!(matches!(
            h.state().state.dialog,
            Some(Dialog::ListColumns(_))
        ));
        let mut d = match h.state().state.dialog.clone() {
            Some(Dialog::ListColumns(d)) => d,
            _ => unreachable!(),
        };
        d.columns.push("plot_frame_name".into());
        h.state_mut().state.dialog = Some(Dialog::ListColumns(d));
        h.run_steps(4);
        // The shipped scheme stays as shipped: OK asks for a scheme of one's own.
        h.get_by_label("OK").click();
        h.run_steps(4);
        assert!(h.state().state.dialog.is_some());
        if let Some(Dialog::ListColumns(d)) = h.state_mut().state.dialog.as_mut() {
            d.name = "Plot".into();
        }
        h.run();
        h.get_all_by_label("New…").last().unwrap().click();
        h.run();
        h.get_by_label("OK").click();
        h.run_steps(8);
        let s = &h.state().state;
        assert!(s.dialog.is_none());
        assert_eq!(s.settings.text("user.navigator.columns"), "Plot");
        assert_eq!(
            s.page_list_columns(),
            [
                "full_name",
                "page_description",
                "page_type",
                "plot_frame_name"
            ]
        );
        let header = |h: &Checked, t: &str| {
            h.get_by(|n| n.value().as_deref().is_some_and(|v| v.starts_with(t)))
                .rect()
                .center()
        };
        let (ty, desc) = (header(&h, "Page type"), header(&h, "Page description"));
        drag(&mut h, ty, desc, egui::Modifiers::NONE);
        let table = h.state().state.page_list_table();
        assert_eq!(h.state().state.table_memory(&table).order, [0, 2, 1, 3]);
        assert!(
            header(&h, "Page type").x < header(&h, "Page description").x,
            "moved left"
        );
        // Sorting by the new column (its header lies outside the narrow navigator here);
        // the sort refers to the column, not its position.
        h.state_mut().state.nav.mode.sort = Some((3, false));
        h.run();
        let first = h.state().state.page_index().unwrap().order()[1];
        let rows = h.state_mut().state.nav_rows_for_test();
        assert_eq!(rows[0], first, "A4 before B3");
    }

    #[test]
    fn list_cells_edit_in_place_by_keyboard() {
        // UI-027 acceptance: without the mouse, expand the tree, switch to the list, edit a
        // cell and commit. PAGE-008: the edit is stored; Enter moves down one cell.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1", "2"]);
        let text = |h: &mut Checked, t: &str| {
            h.input_mut().events.push(egui::Event::Text(t.into()));
            h.run();
        };
        text(&mut h, "*"); // keypad *: expand all
        assert!(h.state().state.nav.collapsed.is_empty());
        let first = h.state().state.page_index().unwrap().order()[0];
        h.state_mut().state.selected_page = Some(first);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Tab);
        h.run();
        assert!(h.state().state.nav.mode.list);
        h.key_press(egui::Key::ArrowRight); // full name -> page description
        h.run();
        h.key_press(egui::Key::F2);
        h.run_steps(3);
        assert!(h.state().state.nav.cell_edit.is_some(), "F2 edits the cell");
        text(&mut h, "Main supply");
        h.key_press(egui::Key::Enter);
        h.run_steps(3);
        let s = &h.state().state;
        assert!(s.nav.cell_edit.is_none());
        let desc = |s: &AppState, id| {
            seized_core::page::PageRef(s.session().unwrap().doc.get(id).unwrap())
                .description(&s.lang, &s.source_lang())
                .to_string()
        };
        assert_eq!(desc(s, first), "Main supply");
        let second = s.page_index().unwrap().order()[1];
        assert_eq!(s.selected_page, Some(second), "Enter moved down one row");
        // UI-031: the table remembers the cell edited and reopens on it.
        let table = s.page_list_table();
        let edited = s.table_memory(&table).last_cell;
        assert!(matches!(edited, Some((0, c)) if c > 0), "{edited:?}");
        let mut again = harness(tmp.path());
        let other = tmp.path().join("again");
        std::fs::create_dir_all(&other).unwrap();
        project_with_pages(&mut again, &other, &["1"]);
        again.state_mut().state.nav.mode.list = true;
        again.run_steps(2);
        assert_eq!(crate::table::cursor(&again.ctx, &table), edited);
        drop(again);
        // Escape cancels; the type column is not edited in the list.
        h.key_press(egui::Key::F2);
        h.run_steps(3);
        text(&mut h, "x");
        h.key_press(egui::Key::Escape);
        h.run();
        assert_eq!(desc(&h.state().state, second), "");
        h.key_press(egui::Key::ArrowRight);
        h.run();
        h.key_press(egui::Key::F2);
        h.run();
        assert!(h.state().state.nav.cell_edit.is_none());
        // Persisted: a new session reads it back.
        let path = h.state().state.project.as_ref().unwrap().path.clone();
        h.state_mut().state.close_project();
        h.state_mut()
            .state
            .open_project(&path, seized_store::project_file::OpenMode::Default)
            .unwrap();
        assert_eq!(desc(&h.state().state, first), "Main supply");
    }

    #[test]
    fn tree_groups_collapse_and_expand() {
        // PAGE-007 / UI-027: clicking a group hides its pages; "Expand all" shows them again.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1", "2"]);
        h.get_by_label_contains("2  ");
        // The navigator's; the property panel shows the page's structure path too.
        h.get_all_by_label("=A1").next().unwrap().click();
        h.run();
        assert!(h.query_by_label_contains("2  ").is_none(), "collapsed");
        h.get_by_label("+").click();
        h.run();
        h.get_by_label_contains("2  ");
    }

    #[test]
    fn delete_from_context_menu_asks_first() {
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1", "2"]);
        h.get_by_label_contains("2  ").click_secondary();
        h.run();
        h.get_by_label_contains("Delete (1)").click();
        h.run();
        assert_eq!(page_count(&h), 2, "nothing deleted before confirming");
        h.get_by_role_and_label(Role::Window, "Delete pages")
            .get_by_label("Delete")
            .click();
        h.run();
        assert_eq!(page_count(&h), 1);
    }

    #[test]
    fn pages_open_in_tabs_and_close_with_deletion() {
        // PAGE-015: pages open as editor tabs; next page; deleting a page closes its tab.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1", "2", "3"]);
        let open = |h: &Checked| h.state().state.open_pages();
        assert_eq!(open(&h).len(), 3, "new pages open in the editor (PAGE-012)");
        h.get_by_label_contains("3  ").click();
        h.run();
        h.state_mut().run("page.open", &mut ActionContext::new());
        h.run();
        assert_eq!(open(&h).len(), 3, "opening an open page activates its tab");
        // The tab title; the property panel shows the derived full page name too.
        assert!(h.get_all_by_label("=A1/3").count() >= 2);
        h.state_mut()
            .run("page.previous", &mut ActionContext::new());
        h.run();
        let two = h.state().state.selected_page.unwrap();
        let name = |h: &Checked, id| {
            let s = &h.state().state;
            PageRef(s.session().unwrap().doc.get(id).unwrap())
                .name()
                .to_string()
        };
        assert_eq!(name(&h, two), "2", "Previous page from 3 is 2");
        h.state_mut().run("page.delete", &mut ActionContext::new());
        h.run();
        h.get_by_role_and_label(Role::Window, "Delete pages")
            .get_by_label("Delete")
            .click();
        h.run();
        assert!(!open(&h).contains(&two));
        h.state_mut().run("edit.undo", &mut ActionContext::new());
        h.run();
        assert_eq!(page_count(&h), 3);
    }

    #[test]
    fn preview_shows_selected_pages() {
        // PAGE-016: select 4 pages: four thumbnails; opening one from the preview.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1", "2", "3", "4"]);
        let all = {
            let s = &h.state().state;
            page::pages(
                &s.session().unwrap().doc,
                &seized_core::page::PageStructure::default(),
            )
            .iter()
            .map(|p| p.id())
            .collect::<Vec<_>>()
        };
        h.state_mut().state.extra_selection = all.iter().copied().collect();
        h.state_mut().run("view.preview", &mut ActionContext::new());
        h.run();
        assert!(h.query_all_by_label_contains("=A1/").count() >= 4);
        h.state_mut().state.open_page(all[3]);
        h.run();
        assert!(h.state().state.open_pages().contains(&all[3]));
    }

    #[test]
    fn page_properties_dialog_sets_plot_frame_on_ten_pages() {
        // PAGE-013 acceptance: select ten pages, set the same plot frame, all ten changed.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        let names: Vec<String> = (1..=10).map(|n| n.to_string()).collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        project_with_pages(&mut h, tmp.path(), &refs);
        let all = {
            let s = &h.state().state;
            page::pages(
                &s.session().unwrap().doc,
                &seized_core::page::PageStructure::default(),
            )
            .iter()
            .map(|p| p.id())
            .collect::<Vec<_>>()
        };
        h.state_mut().state.extra_selection = all.iter().copied().collect();
        h.state_mut()
            .run("page.properties", &mut ActionContext::new());
        h.run();
        h.get_by_label_contains("10 pages selected");
        h.get_by_role_and_label(Role::ComboBox, "Plot frame")
            .click();
        h.run();
        h.get_by_label("A4 portrait").click();
        h.run();
        h.get_by_label("OK").click();
        h.run();
        let s = &h.state().state;
        let doc = &s.session().unwrap().doc;
        assert!(
            all.iter()
                .all(|id| doc.get(*id).unwrap().text("plot_frame_name") == "A4 portrait")
        );
        assert_eq!(
            s.session().unwrap().history.undo_labels().next(),
            Some("Page properties (10 page(s))")
        );
    }

    #[test]
    fn page_properties_dialog_edits_full_page_name() {
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        h.state_mut()
            .run("page.properties", &mut ActionContext::new());
        h.run();
        let f = h.get_by_role_and_label(Role::TextInput, "Location designation (+)");
        f.focus();
        f.type_text("K9");
        h.run();
        h.get_by_label("OK").click();
        h.run();
        let s = &h.state().state;
        let id = s.selected_page.unwrap();
        assert_eq!(
            PageRef(s.session().unwrap().doc.get(id).unwrap())
                .full_name(&seized_core::page::PageStructure::default()),
            "=A1+K9/1"
        );
    }

    fn page_names(h: &Checked) -> Vec<String> {
        let s = &h.state().state;
        page::pages(
            &s.session().unwrap().doc,
            &seized_core::page::PageStructure::default(),
        )
        .iter()
        .map(|p| p.name().to_string())
        .collect()
    }

    fn select_all_pages(h: &mut Checked) {
        let all = {
            let s = &h.state().state;
            page::pages(
                &s.session().unwrap().doc,
                &seized_core::page::PageStructure::default(),
            )
            .iter()
            .map(|p| p.id())
            .collect::<Vec<_>>()
        };
        h.state_mut().state.extra_selection = all.into_iter().collect();
        h.run();
    }

    #[test]
    fn number_pages_applies_directly_without_collisions() {
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["3", "7", "9"]);
        select_all_pages(&mut h);
        h.state_mut().run("page.number", &mut ActionContext::new());
        h.run();
        h.get_by_label("OK").click();
        h.run();
        assert!(h.state().state.dialog.is_none());
        assert_eq!(page_names(&h), ["1", "2", "3"]);
    }

    #[test]
    fn number_pages_preview_refuses_collisions() {
        // PAGE-021 acceptance: a colliding target is marked and OK is refused.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1", "2"]);
        // Select only page 1 and number it starting at 2 (taken by the other page).
        let first = {
            let s = &h.state().state;
            page::pages(
                &s.session().unwrap().doc,
                &seized_core::page::PageStructure::default(),
            )[0]
            .id()
        };
        h.state_mut().state.focus_page(first);
        h.state_mut().run("page.number", &mut ActionContext::new());
        h.run();
        let start = h.get_by_role_and_label(Role::SpinButton, "Start");
        start.focus();
        start.type_text("2");
        h.run();
        h.key_press(egui::Key::Enter);
        h.run();
        h.get_by_label("OK").click();
        h.run();
        h.get_by_label("*");
        h.get_by_label("OK").click();
        h.run();
        assert!(
            h.state().state.dialog.is_some(),
            "OK refused while a collision remains"
        );
        assert_eq!(page_names(&h), ["1", "2"]);
    }

    #[test]
    fn rename_page_in_place_keeps_description() {
        // PAGE-022 acceptance: rename page 4 to 40; description unchanged.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        let s = &mut h.state_mut().state;
        s.create_project(tmp.path(), "P").unwrap();
        let id = s
            .create_page("4", PageType::SchematicMultiLine, "Main supply", "", "")
            .unwrap();
        h.run();
        h.state_mut().run("page.rename", &mut ActionContext::new());
        h.run();
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.run();
        h.get_by_role_and_label(Role::TextInput, "Rename page")
            .type_text("40");
        h.run();
        h.key_press(egui::Key::Enter);
        h.run();
        let s = &h.state().state;
        let o = s.session().unwrap().doc.get(id).unwrap();
        assert_eq!(o.text("page_name"), "40");
        assert_eq!(
            PageRef(o).description(&s.lang, &s.source_lang()),
            "Main supply"
        );
    }

    #[test]
    fn property_panel_never_writes_back_stale_text() {
        // Regression: a value changed elsewhere must not be overwritten when a field merely
        // gains and loses focus.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["4"]);
        h.get_by_role_and_label(Role::TextInput, "Page name"); // panel shows the field
        let id = h.state().state.selected_page.unwrap();
        h.state_mut().state.rename_page(id, "40").unwrap();
        h.run();
        let undo_steps = |h: &Checked| {
            h.state()
                .state
                .session()
                .unwrap()
                .history
                .undo_labels()
                .count()
        };
        let before = undo_steps(&h);
        h.get_by_role_and_label(Role::TextInput, "Page name")
            .focus();
        h.run();
        h.get_by_role_and_label(Role::TextInput, "Find").focus();
        h.run();
        assert_eq!(undo_steps(&h), before, "focus alone must not commit");
        let s = &h.state().state;
        assert_eq!(
            s.session().unwrap().doc.get(id).unwrap().text("page_name"),
            "40"
        );
    }

    #[test]
    fn custom_shortcuts_persist_across_sessions() {
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        h.run();
        let s = &mut h.state_mut().state;
        s.keymap
            .assign("edit.history", "Ctrl+Alt+H", false)
            .unwrap();
        let text = s.keymap.overrides();
        s.set_setting("user.keys.overrides", seized_core::value::Value::Text(text))
            .unwrap();
        let h2 = harness(tmp.path());
        assert_eq!(h2.state().state.keymap.keys("edit.history"), ["Ctrl+Alt+H"]);
    }

    /// PAGE-001: frame time of the main window with 20,000 pages, in the tree view, the list
    /// view, and with every page selected. Run with
    /// `cargo test --release -p seized-schematic -- --ignored --nocapture perf_`.
    #[test]
    #[ignore]
    fn perf_navigator_frames_20k() {
        use seized_core::command::Change;
        use seized_core::object::Object;
        use seized_core::props::class;
        use seized_core::value::Value;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        {
            let s = &mut h.state_mut().state;
            s.create_project(tmp.path(), "P").unwrap();
            let p = s.project.as_mut().unwrap();
            let root = p.root;
            let changes = (0..20_000)
                .map(|i| {
                    let mut o = Object::new(class::PAGE);
                    o.parent = Some(root);
                    let name = Value::Text(((i / 100) + 1).to_string());
                    o.props.insert_raw("page_name", 0, name);
                    let fd = Value::Text(format!("A{}", i % 100));
                    o.props.insert_raw("function_designation", 0, fd);
                    o.props
                        .insert_raw("page_type", 0, Value::Text("schematic".into()));
                    Change::Insert(o)
                })
                .collect();
            p.session.commit_system("bulk", changes).unwrap();
        }
        let frame = |h: &mut Checked, what: &str| {
            h.step(); // settle caches and layout
            let t = std::time::Instant::now();
            const N: u32 = 5;
            for _ in 0..N {
                h.step();
            }
            let ms = t.elapsed().as_secs_f64() * 1000.0 / f64::from(N);
            println!("{what}: {ms:.1} ms per frame");
        };
        frame(&mut h, "tree view");
        // The measurement is meaningless unless the navigator really draws page rows.
        h.get_by_label("28  ");
        h.state_mut().state.nav.mode.list = true;
        frame(&mut h, "list view");
        h.get_by_label("=A0/10");
        select_all_pages(&mut h);
        frame(&mut h, "list view, all selected");
        h.state_mut().state.nav.mode.list = false;
        frame(&mut h, "tree view, all selected");
        // An edit invalidates the page order and the rows: the next frame rebuilds them.
        let first = h.state().state.page_index().unwrap().order()[0];
        h.state_mut().state.focus_page(first);
        let t = std::time::Instant::now();
        h.state_mut().state.rename_page(first, "9999").unwrap();
        h.step();
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        println!("rename + first frame after it: {ms:.1} ms");
    }

    #[test]
    fn parts_management_keeps_what_is_typed_beside_the_properties_panel() {
        // Regression: the Properties panel, showing the selected page and without the focus
        // itself, dropped the text being typed in parts management on every frame.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        {
            let s = &mut h.state_mut().state;
            s.create_parts_database(&tmp.path().join("Parts")).unwrap();
            s.open_parts_editor().unwrap();
            let mut ed = s.parts_editor.take().unwrap();
            ed.sel = Some(crate::parts_editor::Sel::Main(0));
            s.parts_new(&mut ed).unwrap();
            ed.mode = crate::property_panel::Mode::Filled;
            ed.prop_tree = false;
            s.parts_editor = Some(ed);
        }
        h.run_steps(4);
        let number = |h: &Checked| {
            h.get_all_by_role_and_label(Role::TextInput, "Part number")
                .last()
                .unwrap()
                .focus();
        };
        number(&h);
        h.run_steps(2);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.run_steps(2);
        h.get_all_by_role_and_label(Role::TextInput, "Part number")
            .last()
            .unwrap()
            .type_text("CON-9A-230");
        h.run_steps(4);
        h.key_press(egui::Key::Tab);
        h.run_steps(4);
        let db = h.state_mut().state.parts_database().unwrap();
        assert!(seized_core::parts::find(&db.session.doc, "CON-9A-230", "").is_some());
    }

    /// Frame time of the main window with the Properties panel showing every property of a
    /// page, and of parts management showing every property of a part.
    #[test]
    #[ignore]
    fn perf_property_grid_frames() {
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let frame = |h: &mut Checked, what: &str| {
            h.run_steps(4); // settle caches and layout
            let t = std::time::Instant::now();
            const N: u32 = 5;
            for _ in 0..N {
                h.step();
            }
            let ms = t.elapsed().as_secs_f64() * 1000.0 / f64::from(N);
            println!("{what}: {ms:.1} ms per frame");
        };
        frame(&mut h, "a page, filled properties");
        h.state_mut().state.prop_ui.mode = crate::property_panel::Mode::All;
        frame(&mut h, "a page, all properties");
        let s = &mut h.state_mut().state;
        s.prop_ui.mode = crate::property_panel::Mode::Filled;
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        s.open_parts_editor().unwrap();
        let mut ed = s.parts_editor.take().unwrap();
        ed.sel = Some(crate::parts_editor::Sel::Main(0));
        s.parts_new(&mut ed).unwrap();
        ed.mode = crate::property_panel::Mode::All;
        ed.prop_tree = false;
        s.parts_editor = Some(ed);
        frame(&mut h, "a part, all properties");
    }

    #[test]
    fn commands_needing_a_project_do_nothing_without_one() {
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        h.get_by_label("Project data").click();
        h.run();
        h.get_by_label("Check project data").click();
        h.run();
        assert_eq!(h.state().state.status, "Ready");
    }

    // ---- Ribbon, quick access toolbar, find command (T0.10) ----

    fn ribbon_custom(h: &Checked) -> String {
        h.state().state.settings.text("user.ribbon.customization")
    }

    #[test]
    fn context_tabs_follow_the_editor() {
        // UI-008 acceptance: open a page editor: Insert/Edit/View appear; close all: they go.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        h.run();
        assert!(
            h.query_by_label("Insert").is_none(),
            "no editor, no Insert tab"
        );
        project_with_pages(&mut h, tmp.path(), &["1"]); // new pages open in the editor
        h.get_by_label("Insert");
        h.get_by_label("View");
        let open = h.state().state.open_pages();
        {
            let s = &mut h.state_mut().state;
            crate::dock::prune_pages(&mut s.dock, |id| !open.contains(&id));
        }
        h.run();
        assert!(h.query_by_label("Insert").is_none());
        assert!(h.query_by_label("View").is_none());
        h.get_by_label("Project data"); // standard tabs stay
    }

    #[test]
    fn find_command_lists_matches_with_their_places() {
        // UI-009: "page" finds navigator, new, number…; tooltips show where commands live.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let app = h.state();
        let found: Vec<String> = app.find_commands("page").into_iter().map(|f| f.1).collect();
        for want in ["Page navigator", "New page…", "Number pages…"] {
            assert!(found.iter().any(|f| f == want), "{want} in {found:?}");
        }
        assert!(
            found.iter().any(|f| f == "New page: Overview…"),
            "variants are found"
        );
        let paths = |id: &str| app.command_paths(&Command::new(id));
        assert_eq!(paths("page.number"), ["[Home | Page]"]);
        assert_eq!(paths("project.export_pdf"), ["[File]"]);
        assert_eq!(
            paths("view.minimize_ribbon"),
            ["Customize ribbon / Further commands (View)"],
            "commands not placed by default say how to place them"
        );
        // A command that has no place on the ribbon and needs no arguments is found as well.
        let found = app.find_commands("change of standard");
        assert_eq!(found[0].0.id, "project.change_standard", "{found:?}");
        assert_eq!(paths("project.change_standard"), ["Find command"]);
        let found = app.find_commands("SetFluidCircuit");
        assert!(found.is_empty(), "it needs a number: {found:?}");
        // The label itself beats a description that mentions it.
        let found = app.find_commands("qr code");
        assert_eq!(found[0].0.id, "draw.qr", "{found:?}");
        assert!(found.iter().any(|f| f.0.id == "edit.open_hyperlink"));
        // Typing in the field and pressing Enter runs the first match.
        let field = h.get_by_role_and_label(Role::TextInput, "Find command");
        field.focus();
        field.type_text("change of standard");
        h.run();
        h.key_press(egui::Key::Enter);
        h.run();
        assert!(h.state().state.errors.is_empty());
        assert!(h.state().state.standard_change.is_some());
        h.state_mut().state.standard_change = None;
        // ADR-0092: a customized button still cannot run it.
        let command = seized_core::ribbon::Command::new("project.change_standard");
        h.state_mut().run_command(&command);
        assert!(h.state().state.standard_change.is_none());
        h.run();
        let field = h.get_by_role_and_label(Role::TextInput, "Find command");
        field.focus();
        field.type_text("number pages");
        h.run();
        h.key_press(egui::Key::Enter);
        h.run();
        assert!(matches!(
            h.state().state.dialog,
            Some(crate::state::Dialog::NumberPages(_))
        ));
    }

    #[test]
    fn narrow_windows_collapse_groups_instead_of_hiding_commands() {
        // UI-010 acceptance: no command becomes unreachable in a narrow window.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness_sized(tmp.path(), 520.0);
        project_with_pages(&mut h, tmp.path(), &["1"]);
        // The rightmost group collapses first; its command stays one click away.
        let docked = |h: &Checked| crate::dock::contains(&h.state().state.dock, Tab::Properties);
        assert!(docked(&h));
        h.get_by_label("Edit ⏷").click();
        h.run();
        h.get_by_label("Properties panel").click();
        h.run();
        assert!(!docked(&h), "the collapsed group's command ran");
    }

    #[test]
    fn ribbon_minimizes_with_ctrl_f1_and_shows_a_tab_on_click() {
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        h.get_by_label("Number");
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::F1);
        h.run();
        assert!(h.state().state.settings.bool("user.ribbon.minimized"));
        assert!(
            h.query_by_label("Number").is_none(),
            "only tab headers remain"
        );
        h.get_by_label("Home").click();
        h.run();
        h.get_by_label("Number").click(); // shown temporarily
        h.run();
        assert!(h.state().state.dialog.is_some());
        assert!(!h.state().state.ribbon.popup, "running a command closes it");
    }

    #[test]
    fn quick_access_additions_persist_and_reset() {
        // UI-011 acceptance: add "Number" from the ribbon; restart; still there; Reset.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        h.get_by_label("Number").click_secondary();
        h.run();
        h.get_by_label("Add to quick access toolbar").click();
        h.run();
        let mut h2 = harness(tmp.path());
        h2.run();
        assert!(
            h2.state()
                .state
                .ribbon
                .quick_access
                .contains(&Command::new("page.number"))
        );
        h2.get_by_label("Number pages…"); // the toolbar button, named for its command
        h2.state_mut().state.ribbon.open_customize();
        h2.run();
        h2.get_by_label("Quick access").click();
        h2.run();
        h2.get_by_label("Reset…").click();
        h2.run();
        h2.get_by_label("Reset").click();
        h2.run();
        h2.get_by_label("OK").click();
        h2.run();
        assert_eq!(ribbon_custom(&h2), "", "back to the delivered toolbar");
        drop(h);
    }

    #[test]
    fn user_groups_survive_restart_and_export_reset_import() {
        // UI-028 acceptance (with an ordinary command; command-line actions come later).
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("ribbon.toml");
        let mut h = harness(tmp.path());
        h.state_mut().state.picker = Box::new(crate::picker::NoPicker {
            file: Some(file.clone()),
            ..Default::default()
        });
        h.state_mut().state.ribbon.open_customize();
        h.run();
        h.get_by_label("New command group").click();
        h.run();
        // Narrow "Select commands" to its Page category (an egui combo box; its "Page" item
        // shares the name of the tree's Page group).
        h.state_mut()
            .state
            .ribbon
            .customize
            .as_mut()
            .unwrap()
            .category = Some("Page");
        h.run();
        h.get_by_label("New page: Overview…").click();
        h.run();
        h.get_by_label("Assign").click();
        h.run();
        h.get_by_role_and_label(Role::Window, "Customize")
            .get_by_label("OK")
            .click();
        h.run();
        let custom = ribbon_custom(&h);
        assert!(custom.contains("overview"), "{custom}");

        let mut h = harness(tmp.path());
        h.state_mut().state.picker = Box::new(crate::picker::NoPicker {
            file: Some(file.clone()),
            ..Default::default()
        });
        h.run();
        h.get_by_label("New page: Overview…"); // the user group's command, on the Home tab
        h.state_mut().state.ribbon.open_customize();
        h.run();
        h.get_by_label("Export ribbon…").click();
        h.run();
        assert!(file.is_file());
        h.get_by_label("Reset…").click();
        h.run();
        h.get_by_label("Reset").click();
        h.run();
        h.get_by_label("Import ribbon…").click();
        h.run();
        h.get_by_label("Replace all customization").click();
        h.run();
        h.get_by_role_and_label(Role::Window, "Customize")
            .get_by_label("OK")
            .click();
        h.run();
        assert_eq!(ribbon_custom(&h), custom, "restored from the export");
    }

    #[test]
    fn an_action_with_a_command_line_and_an_image_on_the_ribbon() {
        // UI-025, UI-028, UI-029: an action assigned from the Actions category with its
        // command line; nameless it needs an image; on the ribbon it shows the image and its
        // click runs the command line.
        use crate::customize_ui::ACTIONS_CATEGORY;
        let tmp = tempfile::tempdir().unwrap();
        let svg = tmp.path().join("doc.svg");
        std::fs::write(
            &svg,
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><rect width="64" height="64" fill="red"/></svg>"#,
        )
        .unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        h.state_mut().state.ribbon.open_customize();
        h.run();
        h.get_by_label("New command group").click();
        h.run();
        {
            let c = h.state_mut().state.ribbon.customize.as_mut().unwrap();
            c.category = Some(ACTIONS_CATEGORY);
            c.pick = Some(seized_core::ribbon::Command::new("page.new"));
        }
        h.run();
        h.get_by_label("Assign").click();
        h.run();
        {
            let e = h
                .state_mut()
                .state
                .ribbon
                .customize
                .as_mut()
                .unwrap()
                .edit
                .as_mut()
                .unwrap();
            assert!(
                e.command.as_ref().unwrap().line.starts_with("page.new /"),
                "the template"
            );
            e.name.clear();
            e.command.as_mut().unwrap().line = "page.new /type:external /name:9".into();
        }
        h.run();
        h.get_by_role_and_label(Role::Window, "Edit")
            .get_by_label("OK")
            .click();
        h.run();
        h.get_by_label("Enter a displayed name or choose an image.");
        h.state_mut()
            .state
            .ribbon
            .customize
            .as_mut()
            .unwrap()
            .edit
            .as_mut()
            .unwrap()
            .command
            .as_mut()
            .unwrap()
            .image = svg.display().to_string();
        h.run();
        h.get_by_role_and_label(Role::Window, "Edit")
            .get_by_label("OK")
            .click();
        h.run();
        h.get_by_role_and_label(Role::Window, "Customize")
            .get_by_label("OK")
            .click();
        h.run();
        let entry = h
            .state()
            .state
            .ribbon
            .layout()
            .entries()
            .map(|(_, _, e)| e.clone())
            .find(|e| e.look.image.is_some())
            .expect("the command is on the ribbon");
        assert_eq!(
            entry.command.args.get("name").map(String::as_str),
            Some("9")
        );
        h.state_mut().run_command(&entry.command);
        h.run_steps(8);
        let s = &h.state().state;
        assert!(
            seized_core::page::pages(&s.session().unwrap().doc, &s.page_structure)
                .iter()
                .any(|p| p.name() == "9" && p.page_type() == PageType::External)
        );
    }

    #[test]
    fn edit_dialog_refuses_an_empty_name() {
        // UI-029 acceptance: no name and no image: OK is refused.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        h.state_mut().state.ribbon.open_customize();
        h.run();
        h.get_by_label("Edit…").click(); // the first tab is selected
        h.run();
        let name = h.get_by_role_and_label(Role::TextInput, "Displayed name");
        name.focus();
        h.run();
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.key_press(egui::Key::Backspace);
        h.run();
        h.get_by_role_and_label(Role::Window, "Edit")
            .get_by_label("OK")
            .click();
        h.run();
        h.get_by_label("Enter a displayed name.");
        let name = h.get_by_role_and_label(Role::TextInput, "Displayed name");
        name.focus();
        h.run();
        let name = h.get_by_role_and_label(Role::TextInput, "Displayed name");
        name.type_text("Start");
        h.run();
        h.get_by_role_and_label(Role::Window, "Edit")
            .get_by_label("OK")
            .click();
        h.run();
        let c = h.state().state.ribbon.customize.as_ref().unwrap();
        assert_eq!(c.layout.tabs[0].title, "Start");
    }

    #[test]
    fn menu_bar_mode_shows_the_same_commands() {
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        h.state_mut()
            .state
            .set_setting(
                "user.gui.command_bar",
                seized_core::value::Value::Text("menu".into()),
            )
            .unwrap();
        h.run();
        assert!(h.query_by_label("Number").is_none(), "no ribbon strip");
        h.get_by_label("Home").click();
        h.run();
        h.get_by_label("Number").click();
        h.run();
        assert!(h.state().state.dialog.is_some());
    }

    #[test]
    fn workspaces_carry_the_ribbon() {
        // UI-028: customization becomes part of a workspace once saved into it.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        h.run();
        h.state_mut()
            .state
            .add_to_quick_access(Command::new("page.number"))
            .unwrap();
        new_workspace(&mut h, "Mine");
        let s = &mut h.state_mut().state;
        s.remove_from_quick_access(&Command::new("page.number"))
            .unwrap();
        assert!(!s.ribbon.quick_access.contains(&Command::new("page.number")));
        s.apply_workspace("Mine").unwrap();
        assert!(s.ribbon.quick_access.contains(&Command::new("page.number")));
    }

    // ---- Backstage view (T0.11) ----

    #[test]
    fn alt_d_shows_access_letters_and_keys_choose_commands() {
        // UI-014 acceptance: Alt+D shows access letters; Up/Down + Enter selects a command.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        // A real Alt+D also delivers the text "d" (the Delete access letter), possibly a frame
        // later with Alt already released.
        h.key_press_modifiers(egui::Modifiers::ALT, egui::Key::D);
        h.run();
        h.event(egui::Event::Text("d".into()));
        h.run();
        h.get_by_label("[H]  Help");
        let page = |h: &Checked| h.state().state.backstage.as_ref().map(|b| b.page.clone());
        assert!(matches!(page(&h), Some(crate::backstage::Page::Info(_))));
        h.key_press(egui::Key::ArrowDown); // Information -> New
        h.run();
        h.key_press(egui::Key::Enter);
        h.run();
        assert!(matches!(page(&h), Some(crate::backstage::Page::New(_))));
        assert!(
            h.query_by_label("[H]  Help").is_none(),
            "letters go once a command is chosen"
        );
        h.key_press(egui::Key::Escape);
        h.run();
        assert!(
            h.state().state.backstage.is_none(),
            "Escape returns to the project"
        );
    }

    #[test]
    fn access_letter_opens_the_help_page_with_its_groups() {
        // UI-006 acceptance: File > Help has the three groups; information lists add-ons.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        h.state_mut().state.open_backstage(None, true);
        h.run();
        h.get_by_label("[H]  Help");
        h.key_press(egui::Key::H); // the access letter
        h.run();
        h.get_by_label("Contents");
        h.get_by_label("Support and updates");
        h.get_by_role_and_label(Role::Label, "Information"); // the group, not the command
        h.get_by_label("Licensed add-ons");
    }

    #[test]
    fn file_opens_the_backstage_and_new_creates_a_project() {
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        h.get_by_label("File").click();
        h.run();
        h.get_by_label("⏴ Back").click();
        h.run();
        assert!(h.state().state.backstage.is_none());
        h.get_by_label("File").click();
        h.run();
        h.get_by_role_and_label(Role::Button, "New").click();
        h.run();
        let name = h.get_by_role_and_label(Role::TextInput, "Project name");
        name.focus();
        name.type_text("Second");
        h.run();
        h.get_by_label("Create").click();
        h.run();
        assert!(
            h.state().state.backstage.is_none(),
            "the new project is shown"
        );
        assert!(tmp.path().join("Second.ssch").is_file());
    }

    #[test]
    fn delete_moves_the_active_project_to_the_trash() {
        // PRJ-014: Delete acts on the active project, after confirmation.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let path = tmp.path().join("P.ssch");
        assert!(path.is_file());
        h.state_mut()
            .run("project.delete", &mut ActionContext::new());
        h.run();
        assert!(path.is_file(), "nothing happens before confirming");
        h.get_by_role_and_label(Role::Button, "Delete project")
            .click();
        h.run();
        assert!(!path.is_file());
        assert!(!h.state().state.has_project());
        assert!(
            matches!(
                h.state().state.backstage.as_ref().map(|b| &b.page),
                Some(crate::backstage::Page::Open { .. })
            ),
            "without a project the Open page is shown"
        );
        assert!(
            h.state()
                .state
                .recent
                .entries
                .iter()
                .all(|e| e.path != path)
        );
    }

    // ---- Status bars (T0.12) ----

    #[test]
    fn the_editor_status_bar_wraps_while_a_command_runs() {
        // UI-013: with a command's prompt shown, every status bar item stays inside the
        // window; the bar wraps rather than cutting "Quick snap" off. It needs about 1400
        // points with the test fonts (more with the real ones, which cut it off at 1600).
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness_sized(tmp.path(), 1100.0);
        project_with_pages(&mut h, tmp.path(), &["1"]);
        h.state_mut().run("draw.line", &mut ActionContext::new());
        h.run();
        let right = h.get_by_label("Quick snap: Off").rect().right();
        assert!(right <= 1100.0, "Quick snap ends at {right}");
        let zoom = h.get_by_label_contains("Zoom ").rect().right();
        assert!(zoom <= 1100.0, "Zoom ends at {zoom}");
    }

    #[test]
    fn editor_status_bar_tracks_the_cursor_and_toggles_the_grid() {
        // UI-013 acceptance: moving the cursor updates the coordinates; the grid toggles
        // from the status bar.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        // GED-003: an electrical page counts grid units.
        h.get_by_label("RX –  RY –");
        h.event(egui::Event::PointerMoved(egui::pos2(700.0, 450.0)));
        h.run();
        assert!(h.state().state.canvas.cursor_mm.is_some());
        assert!(
            h.query_by_label("RX –  RY –").is_none(),
            "coordinates are shown"
        );
        h.get_by_label_contains("RX ").click(); // switch to millimetres
        h.run();
        assert!(h.state().state.canvas.coord_override.is_some());
        h.get_by_label("X –  Y –"); // the pointer is on the status bar now

        // GED-017: a base point makes them relative, DX/DY; O again switches it off.
        h.key_press(egui::Key::O);
        h.run();
        let page = h.state().state.selected_page.unwrap();
        h.state_mut()
            .state
            .pick_point(page, seized_geom::pt(100.0, 50.0), false)
            .unwrap();
        h.event(egui::Event::PointerMoved(
            h.state().state.canvas.screen_of(egui::pos2(150.0, 70.0)),
        ));
        h.run();
        // Screen round trips are not exact: 50 and 20 mm, give or take a hundredth.
        let near = |a: &str, b: &str| {
            h.query_by_label_contains(a).is_some() || h.query_by_label_contains(b).is_some()
        };
        assert!(near("DX 50.00 mm", "DX 49.99 mm"));
        assert!(near("DY 20.00 mm", "DY 19.99 mm"));
        h.key_press(egui::Key::O);
        h.run();
        assert!(h.state().state.base_point.is_none());
        assert!(h.state().state.canvas.show_grid);
        // GED-018: the grid menu has the stored grid sizes and grid display.
        h.get_by_label_contains("Grid 4.00 mm").click();
        h.run();
        h.get_by_label("8.00 mm").click();
        h.run();
        h.get_by_label("Grid 8.00 mm (On)").click_accesskit();
        h.run();
        h.get_by_label("Show grid").click();
        h.run();
        assert!(!h.state().state.canvas.show_grid);
        h.get_by_label("Grid 8.00 mm (Off)");
        h.state_mut().state.undo(1).unwrap();
        h.run();
        h.get_by_label("Snap to grid: On").click();
        h.run();
        assert!(!h.state().state.canvas.snap_grid);
        h.get_by_label("Logic");
        h.get_by_label("1:1");
    }

    #[test]
    fn new_system_messages_show_an_icon_and_a_notice_until_viewed() {
        // UI-012: the error icon appears for new system messages, clicking it opens the
        // list, and the icon goes once they have been viewed.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        h.run();
        assert!(h.query_by_label_contains("Messages:").is_none());
        h.state_mut().state.report_error("Disk full");
        h.run();
        h.get_by_label("New system message");
        h.get_by_label("Messages: 1").click();
        h.run();
        h.get_by_role_and_label(Role::Window, "System messages")
            .get_by_label("Disk full");
        assert!(
            h.query_by_label("Messages: 1").is_none(),
            "seen messages lose the icon"
        );
        assert!(h.query_by_label("New system message").is_none());
        h.get_by_label("Clear").click();
        h.run();
        assert!(h.state().state.errors.is_empty());
    }

    #[test]
    fn system_message_notice_can_be_switched_off() {
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        h.state_mut()
            .state
            .set_setting(
                "user.gui.notify_messages",
                seized_core::value::Value::Bool(false),
            )
            .unwrap();
        h.state_mut().state.report_error("Disk full");
        h.run();
        h.get_by_label("Messages: 1"); // the icon stays
        assert!(h.query_by_label("New system message").is_none());
        h.state_mut().state.errors.clear();
    }

    // ---- Tables (T0.14) ----

    /// A project with `n` pages in the navigator's list view.
    fn list_with_pages(tmp: &std::path::Path, n: usize) -> Checked {
        let mut h = harness(tmp);
        let s = &mut h.state_mut().state;
        s.create_project(tmp, "P").unwrap();
        for k in 1..=n {
            s.create_page(&k.to_string(), PageType::SchematicMultiLine, "", "", "")
                .unwrap();
        }
        s.nav.mode.list = true;
        h.run();
        h
    }

    #[test]
    fn frozen_rows_stay_while_the_rest_scrolls() {
        // UI-032 acceptance: freeze panes at row 3; scroll; rows 1-2 stay.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = list_with_pages(tmp.path(), 80);
        let row3 = h.state().state.page_index().unwrap().order()[2];
        h.state_mut().state.open_page(row3); // selects it (its editor tab gets focus)
        h.run();
        h.get_by(|n| n.value().as_deref() == Some("Full name"))
            .click_secondary();
        h.run();
        h.get_by_label("Freeze panes").click();
        h.run();
        assert_eq!(
            h.state()
                .state
                .table_memory(&h.state().state.page_list_table())
                .frozen_rows,
            2
        );
        // Every page also has an editor tab with the same title: count the navigator row.
        let shown = |h: &Checked, l: &str| h.query_all_by_label(l).count();
        let (one, two, three) = (shown(&h, "/1"), shown(&h, "/2"), shown(&h, "/3"));
        let body = h
            .get_by(|n| n.value().as_deref() == Some("Full name"))
            .rect()
            .center()
            + egui::vec2(0.0, 200.0);
        for _ in 0..10 {
            h.event(egui::Event::PointerMoved(body));
            h.event(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: egui::vec2(0.0, -10.0),
                modifiers: egui::Modifiers::NONE,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
            });
            h.run_steps(10); // scrolling animates over several frames
        }
        assert_eq!(shown(&h, "/3"), three - 1, "row 3 scrolled away");
        assert_eq!(shown(&h, "/1"), one, "frozen row 1 stays");
        assert_eq!(shown(&h, "/2"), two, "frozen row 2 stays");
    }

    #[test]
    fn ctrl_wheel_scales_the_font_and_font_size_100_resets_it() {
        // UI-031 acceptance: Ctrl+wheel, then "Font size 100%" resets.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = list_with_pages(tmp.path(), 3);
        // Over the rows (the header shows a tooltip that keeps repainting).
        let at = h
            .get_by(|n| n.value().as_deref() == Some("Full name"))
            .rect()
            .center()
            + egui::vec2(0.0, 40.0);
        h.event(egui::Event::PointerMoved(at));
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, 120.0),
            modifiers: egui::Modifiers::COMMAND,
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
        });
        h.run();
        let scale = |h: &Checked| {
            h.state()
                .state
                .table_memory(&h.state().state.page_list_table())
                .font_scale
        };
        assert!(scale(&h) > 1.0, "{}", scale(&h));
        h.get_by(|n| n.value().as_deref() == Some("Full name"))
            .click_secondary();
        h.run();
        h.get_by_label("Font size 100%").click();
        h.run();
        assert_eq!(scale(&h), 1.0);
    }

    #[test]
    fn only_widths_the_user_arranged_are_remembered() {
        // Regression: the widths a table measured by itself on its first frames were stored,
        // so a table first shown empty kept header-wide columns for good.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = list_with_pages(tmp.path(), 0);
        h.run_steps(4);
        let widths = |h: &Checked| {
            h.state()
                .state
                .table_memory(&h.state().state.page_list_table())
                .widths
        };
        assert!(widths(&h).is_empty(), "measured, not arranged");
        h.state_mut()
            .state
            .create_page(
                "1",
                PageType::SchematicMultiLine,
                "A long description",
                "",
                "",
            )
            .unwrap();
        h.run_steps(4);
        assert!(widths(&h).is_empty());
        // "Adjust column width" is an arrangement: the fitted widths are kept.
        h.get_by(|n| n.value().as_deref() == Some("Full name"))
            .click_secondary();
        h.run();
        h.get_by_label("Adjust column width").click();
        h.run_steps(4);
        assert_eq!(widths(&h).len(), 3, "fitted widths kept");
    }

    #[test]
    fn table_layout_is_remembered_across_sessions() {
        let tmp = tempfile::tempdir().unwrap();
        let mut h = list_with_pages(tmp.path(), 3);
        h.state_mut().state.set_table_memory(
            "page_navigator_list",
            crate::table::TableMemory {
                bold: true,
                row_height: Some(30.0),
                ..Default::default()
            },
        );
        drop(h);
        let h2 = harness(tmp.path());
        let m = h2.state().state.table_memory("page_navigator_list");
        assert!(m.bold);
        assert_eq!(m.row_height, Some(30.0));
    }

    // ---- Basic projects (T1.7) ----

    #[test]
    fn save_basic_project_then_create_a_project_from_it() {
        // PRJ-008 then PRJ-006 through the backstage: the new project has the pages, the
        // specified creator and records its template; the next New page offers it again.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1", "2"]);
        let templates = tmp.path().join("templates");
        h.state_mut().state.templates_dir = templates.clone();
        h.state_mut()
            .run("project.save_basic", &mut ActionContext::new());
        h.run();
        h.get_by_label("Save basic project").click();
        h.run();
        let basic = templates.join("P.sschb");
        assert!(
            basic.is_file(),
            "basic project in the basic projects folder"
        );

        h.state_mut().run("project.new", &mut ActionContext::new());
        h.run();
        let type_into = |h: &mut Checked, label: &str, text: &str| {
            {
                let f = h.get_by_role_and_label(Role::TextInput, label);
                f.focus();
                f.type_text(text);
            }
            h.run();
        };
        type_into(&mut h, "Project name", "Copy");
        type_into(&mut h, "Basic project", &basic.display().to_string());
        h.get_by_role_and_label(Role::CheckBox, "Specify creator")
            .click();
        h.run();
        h.get_by_role_and_label(Role::TextInput, "Specify creator")
            .focus();
        h.run();
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A); // replace the user name
        h.run();
        type_into(&mut h, "Specify creator", "Carla");
        h.get_by_label("Create").click();
        h.run();
        let s = &h.state().state;
        let p = s.project.as_ref().expect("the new project is open");
        assert_eq!(p.path, tmp.path().join("Copy.ssch"));
        let root = p.session.doc.get(p.root).unwrap();
        assert_eq!(root.text("creator"), "Carla");
        assert_eq!(root.text("project_template"), "P.sschb");
        assert_eq!(
            page::pages(&p.session.doc, &seized_core::page::PageStructure::default()).len(),
            2
        );
        assert_eq!(s.recent_basic_projects(), std::slice::from_ref(&basic));
        let next = s.new_page_state();
        assert!(
            matches!(&next, crate::backstage::Page::New(n) if n.basic == basic.display().to_string()),
            "the last basic project is offered first"
        );
        // NEWS-027: the same by action.
        let mut c = ActionContext::from([
            ("name", "ByAction"),
            ("dir", tmp.path().to_str().unwrap()),
            ("basic", basic.to_str().unwrap()),
        ]);
        h.state_mut().run("project.new", &mut c);
        let p = h.state().state.project.as_ref().unwrap();
        assert_eq!(p.path, tmp.path().join("ByAction.ssch"));
        assert_eq!(
            page::pages(&p.session.doc, &seized_core::page::PageStructure::default()).len(),
            2
        );
    }

    // ---- Project properties, formats, users (T1.10) ----

    #[test]
    fn project_date_format_shows_in_preview_and_output() {
        // PRJ-015 acceptance: DMYY with "." gives 5.1.07, in the preview and in output.
        use seized_core::value::Value;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = harness(tmp.path());
        project_with_pages(&mut h, tmp.path(), &["1"]);
        let s = &mut h.state_mut().state;
        s.set_setting("project.display.os_date_format", Value::Bool(false))
            .unwrap();
        s.set_setting("project.display.date_format", Value::Text("DMYY".into()))
            .unwrap();
        let f = s.display_format();
        assert_eq!(f.date_time.date(1_167_980_751), "5.1.07"); // 2007-01-05
        let created = {
            let p = s.project.as_ref().unwrap();
            match p.session.doc.get(p.root).unwrap().get("creation_date") {
                Some(Value::DateTime(t)) => *t,
                other => panic!("{other:?}"),
            }
        };
        // The overview shows the page's own dates: the page is created after the project, in
        // another minute when the clock turns in between.
        let page_created = {
            let page = s.selected_page.unwrap();
            match s
                .session()
                .unwrap()
                .doc
                .get(page)
                .unwrap()
                .get("creation_date")
            {
                Some(Value::DateTime(t)) => *t,
                other => panic!("{other:?}"),
            }
        };
        let expected = f.date_time.date_time(page_created);
        s.settings_ui.open = true;
        s.settings_ui.page = "Project/Display/Date, time and numbers".into();
        h.run();
        h.get_by_label_contains(&format!("Preview: {}", f.date_time.date(created)));
        // Output: the page's creation and modification dates in the property overview.
        assert!(h.query_all_by_label_contains(&expected).count() >= 1);
        h.state_mut()
            .state
            .set_setting("project.display.unit_blank", Value::Bool(false))
            .unwrap();
        assert_eq!(h.state().state.fmt_length(4.0), "4.00mm");
    }
}
