//! A project's master data against the pool in the app (T5.33, ADR-0085; spec MD-002,
//! MD-009, PRJ-039): Complete project, Update project, the Synchronize project dialog with
//! its two lists, filter, transfer buttons and Update menu, and the synchronization on
//! opening. Results go to the system message log.

use std::collections::{BTreeMap, BTreeSet};

use eframe::egui;
use seized_core::master_data::{self as md, Category, Filter, Row, Status};
use seized_core::report;
use seized_core::value::Value;
use seized_store::master_data_store::Folders;
use seized_store::system_log::{Severity, modules};

use crate::i18n::I18n;
use crate::state::AppState;

/// Which way items go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// From the pool into the project.
    ToProject,
    /// From the project into the pool.
    ToSystem,
}

/// What a transfer did (PRJ-039: how many were updated, or that they were identical).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Transferred {
    pub updated: usize,
    pub identical: usize,
    /// Items that could not go, with why.
    pub refused: Vec<String>,
}

/// The identities of the items a transfer moves.
pub type Keys = Vec<(Category, String)>;

/// The Synchronize project dialog (PRJ-039).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SyncDialog {
    pub filter: Filter,
    /// The rows chosen in the project's list and in the system's, by key.
    pub project_chosen: BTreeSet<(Category, String)>,
    pub system_chosen: BTreeSet<(Category, String)>,
    /// A transfer replacing newer with older items, waiting for confirmation (PRJ-039).
    pub confirm: Option<(Direction, Keys, usize)>,
    pub message: Option<String>,
}

impl AppState {
    /// The pool folders of the user's directory settings.
    pub fn master_data_folders(&self) -> Folders {
        Folders {
            symbols: self.symbols_dir.clone(),
            forms: self.forms_dir.clone(),
            plot_frames: self.plot_frames_dir.clone(),
        }
    }

    /// MD-002, MD-009: no synchronization while a master data editor is open.
    pub fn master_data_editor_open(&self) -> bool {
        self.symbol_editor.is_some()
            || self.form_editor.is_some()
            || self.plot_frame_editor.is_some()
            || self.outline_editor.is_some()
    }

    fn check_master_data_free(&self) -> Result<(), String> {
        if self.master_data_editor_open() {
            return Err("Close the master data editors first".into());
        }
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        Ok(())
    }

    /// What the project's settings name besides its objects: the standard plot frame and
    /// the forms of the report output settings.
    pub(crate) fn master_data_from_settings(&self) -> Vec<(Category, String)> {
        let mut out = vec![(
            Category::PlotFrame,
            self.settings
                .text(seized_core::plot_frame::STANDARD_FRAME_SETTING)
                .to_string(),
        )];
        // EDT-012: the contact image defaults' embedded forms.
        for path in [
            seized_core::contact_image::IN_PATH_FORM_SETTING,
            seized_core::contact_image::ON_COMPONENT_FORM_SETTING,
        ] {
            out.push((Category::Form, self.settings.text(path).to_string()));
        }
        for o in report::outputs(&self.settings).into_values() {
            out.push((Category::Form, o.form));
            out.push((Category::Form, o.partial_form));
        }
        out
    }

    /// The project's master data against the pool (PRJ-039); pool items that cannot be read
    /// go to the system message log.
    pub fn master_data_rows(&mut self) -> Result<Vec<Row>, String> {
        let project = md::project_items(&self.session().ok_or("no project is open")?.doc);
        let folders = self.master_data_folders();
        let (mut system, mut errors) = folders.items();
        // What the project uses may be delivered and have no file yet.
        for item in &project {
            let (c, name) = (item.data.category(), item.data.name());
            let known = |i: &md::Item| i.data.category() == c && md::same(i.data.name(), name);
            if !system.iter().any(known) {
                match folders.load(c, name) {
                    Ok(found) => system.extend(found),
                    Err(e) => errors.push(e),
                }
            }
        }
        for e in errors {
            self.log_master_data(Severity::Warning, &e);
        }
        Ok(md::compare(project, system))
    }

    /// EDT-058: the definitions of the project's user-defined properties `text` (a form's
    /// or plot frame's file text) names, as exchange XML; empty when it names none.
    pub fn used_property_configurations(&self, text: &str) -> String {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return String::new();
        };
        let used: Vec<_> = seized_core::user_properties::all(doc)
            .into_iter()
            .filter(|p| !p.from_parts && text.contains(&format!("\"{}\"", p.name)))
            .collect();
        if used.is_empty() {
            String::new()
        } else {
            seized_store::user_property_xml::to_xml(&used)
        }
    }

    /// The changes storing pool item `item` in the project (ADR-0085), with the property
    /// configurations it brings that the project lacks when the project's setting takes
    /// them (EDT-058).
    pub fn store_item(
        &self,
        doc: &seized_core::object::Document,
        item: &md::Item,
    ) -> Result<Vec<seized_core::command::Change>, String> {
        let mut changes = md::store(doc, item)?;
        let xml = item.data.properties();
        if xml.trim().is_empty() || !self.settings.bool(md::PROPERTIES_SETTING) {
            return Ok(changes);
        }
        let root = doc
            .of_class(seized_core::props::class::PROJECT)
            .next()
            .ok_or("No project")?
            .id;
        for p in seized_store::user_property_xml::from_xml(xml)? {
            if seized_core::user_properties::find(doc, &p.name).is_none() {
                changes.push(seized_core::user_properties::create(doc, root, &p)?.1);
            }
        }
        Ok(changes)
    }

    /// Stores the form or plot frame of file `path`, from any folder, in the project, dated
    /// as the file (MD-025: form files dropped onto the project; PRJ-007: a standard plot
    /// frame browsed for). Returns its name.
    pub fn adopt_master_data_file(&mut self, path: &std::path::Path) -> Result<String, String> {
        let item = seized_store::master_data_store::read_file(path)?
            .ok_or_else(|| format!("{}: no form or plot frame", path.display()))?;
        let name = item.data.name().to_string();
        let changes = self.store_item(&self.session().ok_or("no project is open")?.doc, &item)?;
        let label = self.i18n.tr(item.data.category().label()).to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit(&label, changes)
            .map_err(|e| e.to_string())?;
        Ok(name)
    }

    /// Whether the project's master data differ from the pool's (PRJ-050: after a
    /// restore): an item of the project not identical to the pool's.
    pub fn master_data_differs(&mut self) -> bool {
        self.master_data_rows().is_ok_and(|rows| {
            rows.iter()
                .any(|r| !matches!(r.status, Status::Identical | Status::OnlySystem))
        })
    }

    fn log_master_data(&mut self, severity: Severity, text: &str) {
        self.log_message(modules::MASTER_DATA, 1, severity, text, None);
    }

    /// Complete project (MD-009): what the project references but does not store, copied
    /// from the pool. Returns how many were copied; what the pool lacks is logged.
    pub fn complete_project(&mut self) -> Result<usize, String> {
        self.check_master_data_free()?;
        let extra = self.master_data_from_settings();
        let missing = md::missing(&self.session().ok_or("no project is open")?.doc, extra);
        let folders = self.master_data_folders();
        let mut items = Vec::new();
        let mut seen = BTreeSet::new();
        for (c, n) in missing {
            if !seen.insert(md::key(c, &n)) {
                continue;
            }
            match folders.load(c, &n) {
                Ok(Some(item)) => items.push(item),
                Ok(None) => {
                    let text = format!(
                        "{} {}: {n}",
                        self.i18n.tr("Not in the master data:"),
                        self.i18n.tr(c.label())
                    );
                    self.log_master_data(Severity::Warning, &text);
                }
                Err(e) => self.log_master_data(Severity::Error, &e),
            }
        }
        let n = self.store_in_project(&items, "Complete project")?;
        let text = format!("{n} {}", self.i18n.tr("master data item(s) completed"));
        self.log_master_data(Severity::Note, &text);
        self.status = text;
        Ok(n)
    }

    /// Update project (MD-009): the project copies whose pool items are newer replaced.
    pub fn update_project(&mut self) -> Result<usize, String> {
        self.check_master_data_free()?;
        // PRJ-054: synchronising master data changes references all over the project.
        self.lock_project()?;
        let items: Vec<md::Item> = self
            .master_data_rows()?
            .into_iter()
            .filter(|r| r.status == Status::SystemNewer)
            .filter_map(|r| r.system)
            .collect();
        let n = self.store_in_project(&items, "Update project")?;
        let text = format!("{n} {}", self.i18n.tr("master data item(s) updated"));
        self.log_master_data(Severity::Note, &text);
        self.status = text;
        Ok(n)
    }

    /// Synchronize project master data (PRJ-021) for each of `projects`: the project copies
    /// whose pool items are newer replaced. Returns how many items were updated.
    pub fn update_projects(&mut self, projects: &[std::path::PathBuf]) -> Result<usize, String> {
        let mut n = 0;
        for p in projects {
            n += self.with_project(p, |s| s.update_project())?;
        }
        Ok(n)
    }

    /// Stores pool items in the project, one step; items that cannot be stored (an
    /// incompatible symbol library, MD-009) are logged and left out. How many were stored.
    fn store_in_project(&mut self, items: &[md::Item], label: &str) -> Result<usize, String> {
        let mut changes = Vec::new();
        let mut stored = 0;
        let mut refused = Vec::new();
        {
            let doc = &self.session().ok_or("no project is open")?.doc;
            for item in items {
                match self.store_item(doc, item) {
                    Ok(c) => {
                        changes.extend(c);
                        stored += 1;
                    }
                    Err(e) => refused.push(e),
                }
            }
        }
        for e in refused {
            self.log_master_data(Severity::Error, &e);
        }
        let label = self.i18n.tr(label).to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit_system(&label, changes)
            .map_err(|e| e.to_string())?;
        Ok(stored)
    }

    /// The transfer of `keys` (PRJ-039: the arrow buttons and the Update menu). Replacing a
    /// newer item with an older one needs `confirmed`; without it the count of such items is
    /// the error `Err(Ok(n))`.
    pub fn transfer_master_data(
        &mut self,
        direction: Direction,
        keys: &[(Category, String)],
        confirmed: bool,
    ) -> Result<Transferred, Result<usize, String>> {
        self.check_master_data_free().map_err(Err)?;
        let rows: Vec<Row> = self
            .master_data_rows()
            .map_err(Err)?
            .into_iter()
            .filter(|r| keys.contains(&md::key(r.category, &r.name)))
            .collect();
        let older = rows
            .iter()
            .filter(|r| match direction {
                Direction::ToProject => r.status == Status::ProjectNewer,
                Direction::ToSystem => r.status == Status::SystemNewer,
            })
            .count();
        if older > 0 && !confirmed {
            return Err(Ok(older));
        }
        let mut out = Transferred::default();
        let mut items = Vec::new();
        for r in rows {
            let source = match direction {
                Direction::ToProject => r.system,
                Direction::ToSystem => r.project,
            };
            let Some(item) = source else {
                continue;
            };
            if r.status == Status::Identical {
                out.identical += 1;
            } else {
                items.push(item);
            }
        }
        match direction {
            Direction::ToProject => {
                let before = items.len();
                out.updated = self
                    .store_in_project(&items, "Synchronize project")
                    .map_err(Err)?;
                if out.updated < before {
                    out.refused
                        .push(self.i18n.tr("See the system messages").to_string());
                }
            }
            Direction::ToSystem => {
                let folders = self.master_data_folders();
                for item in &items {
                    match folders.write(item) {
                        Ok(()) => out.updated += 1,
                        Err(e) => {
                            self.log_master_data(Severity::Error, &e);
                            out.refused.push(e);
                        }
                    }
                }
            }
        }
        Ok(out)
    }

    /// MD-002: on opening, with synchronization on, the symbol libraries marked Synchronize,
    /// the plot frames used (with their setting) and the forms of the output settings
    /// marked Synchronize take their newer pool items.
    pub(crate) fn synchronize_master_data_on_open(&mut self) {
        if !self.settings.bool(md::SYNC_SETTING)
            || !self.can_edit()
            || self.master_data_editor_open()
        {
            return;
        }
        self.synchronize_symbol_libraries();
        let mut wanted: BTreeSet<(Category, String)> = report::outputs(&self.settings)
            .into_values()
            .filter(|o| o.synchronize)
            .flat_map(|o| [o.form, o.partial_form])
            .filter(|f| !f.is_empty())
            .map(|f| md::key(Category::Form, &f))
            .collect();
        let frames = self.settings.bool(md::SYNC_FRAMES_SETTING);
        let Ok(rows) = self.master_data_rows() else {
            return;
        };
        if frames {
            wanted.extend(
                rows.iter()
                    .filter(|r| r.category == Category::PlotFrame)
                    .map(|r| md::key(r.category, &r.name)),
            );
        }
        let items: Vec<md::Item> = rows
            .into_iter()
            .filter(|r| r.status == Status::SystemNewer)
            .filter(|r| wanted.contains(&md::key(r.category, &r.name)))
            .filter_map(|r| r.system)
            .collect();
        if items.is_empty() {
            return;
        }
        match self.store_in_project(&items, "Synchronize master data") {
            Ok(n) => {
                let text = format!("{n} {}", self.i18n.tr("master data item(s) updated"));
                self.log_master_data(Severity::Note, &text);
            }
            Err(e) => self.report_error(format!("Synchronizing master data failed: {e}")),
        }
    }
}

impl AppState {
    /// The folder settings as they are now (MD-003: what a directory scheme stores).
    pub fn directory_values(&self) -> BTreeMap<String, Value> {
        md::DIRECTORY_SETTINGS
            .iter()
            .map(|k| {
                (
                    k.to_string(),
                    Value::Text(self.settings.text(k).to_string()),
                )
            })
            .collect()
    }

    /// Puts directory scheme `name`'s folders in force (MD-003).
    pub fn activate_directory_scheme(&mut self, name: &str) -> Result<(), String> {
        let values = self
            .directory_schemes
            .get(name)
            .ok_or_else(|| format!("no directory scheme named {name}"))?
            .values
            .clone();
        for k in md::DIRECTORY_SETTINGS {
            if let Some(v) = values.get(k) {
                self.set_setting(k, v.clone())?;
            }
        }
        self.set_setting(md::DIRECTORY_SCHEME_SETTING, Value::Text(name.into()))
    }

    /// The user's master data against the shipped (MD-007): the project side of the rows
    /// is the user's, the system side the shipped.
    pub fn shipped_rows(&mut self) -> Vec<Row> {
        let (user, errors) = self.master_data_folders().items();
        for e in errors {
            self.log_master_data(Severity::Warning, &e);
        }
        md::compare(user, md::shipped())
    }

    /// Copies the shipped items `keys` into the user's folders (MD-007: the arrow button
    /// and the Update menu). Replacing a newer item with an older one needs `confirmed`;
    /// without it the count of such items is the error `Err(Ok(n))`.
    pub fn install_shipped(
        &mut self,
        keys: &[(Category, String)],
        confirmed: bool,
    ) -> Result<Transferred, Result<usize, String>> {
        let rows: Vec<Row> = self
            .shipped_rows()
            .into_iter()
            .filter(|r| keys.contains(&md::key(r.category, &r.name)))
            .collect();
        let newer = rows
            .iter()
            .filter(|r| r.status == Status::ProjectNewer)
            .count();
        if newer > 0 && !confirmed {
            return Err(Ok(newer));
        }
        let folders = self.master_data_folders();
        let mut out = Transferred::default();
        for r in rows {
            let Some(item) = r.system else { continue };
            if r.status == Status::Identical {
                out.identical += 1;
                continue;
            }
            match folders.write(&item) {
                Ok(()) => out.updated += 1,
                Err(e) => {
                    self.log_master_data(Severity::Error, &e);
                    out.refused.push(e);
                }
            }
        }
        let text = format!(
            "{} {}",
            out.updated,
            self.i18n.tr("shipped master data item(s) installed")
        );
        self.log_master_data(Severity::Note, &text);
        Ok(out)
    }

    /// MD-007: the first start after a new version. The shipped data the folders lack are
    /// copied; when some would overwrite the user's, the prompt asks. Once per version.
    pub fn check_shipped_master_data(&mut self) {
        if self.settings.int(md::SHIPPED_SETTING) >= md::SHIPPED_DATE {
            return;
        }
        let rows = self.shipped_rows();
        let missing: Keys = rows
            .iter()
            .filter(|r| r.status == Status::OnlySystem)
            .map(|r| md::key(r.category, &r.name))
            .collect();
        if !missing.is_empty()
            && let Err(Err(e)) = self.install_shipped(&missing, false)
        {
            self.report_error(e);
        }
        if rows.iter().any(|r| r.status == Status::SystemNewer) {
            self.dialog = Some(crate::state::Dialog::ShippedPrompt);
        } else {
            self.shipped_done();
        }
    }

    /// The folders are up to this version's shipped data (MD-007).
    pub fn shipped_done(&mut self) {
        if let Err(e) = self.set_setting(md::SHIPPED_SETTING, Value::Int(md::SHIPPED_DATE)) {
            self.report_error(e);
        }
    }

    /// The prompt's Yes (MD-007): the older items replaced and the missing added.
    pub fn update_shipped_automatically(&mut self) -> Result<Transferred, String> {
        let keys: Keys = self
            .shipped_rows()
            .into_iter()
            .filter(|r| matches!(r.status, Status::SystemNewer | Status::OnlySystem))
            .map(|r| md::key(r.category, &r.name))
            .collect();
        let out = self.install_shipped(&keys, false).map_err(|e| match e {
            Ok(n) => format!("{n} newer item(s) left alone"),
            Err(e) => e,
        })?;
        self.shipped_done();
        Ok(out)
    }
}

/// The directory schemes with Default: the installation's folders (MD-003).
pub fn default_directory_schemes() -> seized_core::scheme::SchemeSet {
    let defaults =
        seized_core::settings::Settings::new(seized_core::settings::SettingsRegistry::standard());
    seized_core::scheme::SchemeSet::new(
        md::DIRECTORY_SCHEMES,
        md::DIRECTORY_SETTINGS
            .iter()
            .map(|k| (k.to_string(), Value::Text(defaults.text(k).to_string())))
            .collect(),
    )
}

/// The directory scheme selector (MD-003, PRJ-039), with the scheme toolbar.
pub fn directories(state: &mut AppState, ui: &mut egui::Ui, i: &I18n) {
    let current = state
        .settings
        .text(md::DIRECTORY_SCHEME_SETTING)
        .to_string();
    let selected = if state.directory_schemes.get(&current).is_some() {
        current
    } else {
        seized_core::scheme::DEFAULT_SCHEME.to_string()
    };
    ui.label(i.tr("Directories"));
    // MD-004, CLD-040: the scheme in the selector goes up to the cloud, at its top level.
    if ui
        .button(i.tr("Upload to the cloud"))
        .on_hover_text(i.tr("Uploads the scheme's master data directories as a cloud scheme"))
        .clicked()
    {
        let result = crate::cloud_ui::load_connection(&state.config.root)
            .ok_or_else(|| "Connect to the data management server first".to_string())
            .and_then(|c| state.cloud_upload_scheme(&c, &selected));
        match result {
            Ok(n) => {
                state.status = format!(
                    "{n} {} {}",
                    i.tr("file(s) uploaded to"),
                    crate::cloud_master_data::cloud_name(&selected)
                )
            }
            Err(e) => state.report_error(e),
        }
    }
    let Some(cmd) = crate::widgets::scheme_bar(
        ui,
        i,
        "directory_schemes",
        &state.directory_schemes,
        &selected,
    ) else {
        return;
    };
    let config_root = state.config.root.clone();
    let values = state.directory_values();
    let mut name = std::mem::take(&mut state.directory_scheme_name);
    let r = crate::widgets::run_scheme_cmd(
        cmd,
        crate::widgets::SchemeTarget {
            set: &mut state.directory_schemes,
            selected: &selected,
            origin: seized_core::scheme::SchemeOrigin::User,
            config_root: &config_root,
        },
        &mut name,
        || values,
        i,
    );
    state.directory_scheme_name = name;
    match r {
        Ok(out) => {
            if out.changed {
                let set = state.directory_schemes.clone();
                if let Err(e) = state.save_scheme_set(&set) {
                    state.report_error(e);
                }
            }
            if let Some(n) = out.selected
                && let Err(e) = state.activate_directory_scheme(&n)
            {
                state.report_error(e);
            }
            if let Some(s) = out.status {
                state.status = s;
            }
        }
        Err(e) => state.report_error(e),
    }
}

/// The system master data synchronization (MD-007).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ShippedDialog {
    pub filter: md::ShippedFilter,
    pub chosen: BTreeSet<(Category, String)>,
    pub confirm: Option<(Keys, usize)>,
    pub message: Option<String>,
}

fn shipped_label(s: Status) -> &'static str {
    match s {
        Status::Identical => "Identical",
        Status::ProjectNewer => "Shipped older",
        Status::SystemNewer => "Shipped newer",
        Status::Different => "Different",
        Status::OnlyProject => "Only in system",
        Status::OnlySystem => "Only in shipped data",
    }
}

/// The system master data synchronization dialog (MD-007); true when it closes.
pub fn shipped_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut ShippedDialog,
) -> bool {
    directories(state, ui, i);
    let rows = state.shipped_rows();
    let shown: Vec<&Row> = rows.iter().filter(|r| d.filter.passes(r)).collect();
    let mut run: Option<(Keys, bool)> = None;
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Filter"));
        egui::ComboBox::from_id_salt("shipped_filter")
            .selected_text(i.tr(d.filter.label()))
            .show_ui(ui, |ui| {
                for f in md::ShippedFilter::ALL {
                    ui.selectable_value(&mut d.filter, f, i.tr(f.label()));
                }
            })
            .response
            .labelled_by(l.id);
        ui.menu_button(i.tr("Update"), |ui| {
            let of = |ok: &dyn Fn(Status) -> bool| -> Keys {
                rows.iter()
                    .filter(|r| ok(r.status))
                    .map(|r| md::key(r.category, &r.name))
                    .collect()
            };
            if ui
                .button(i.tr("Replace older system master data"))
                .clicked()
            {
                run = Some((of(&|s| s == Status::SystemNewer), false));
                ui.close();
            }
            if ui.button(i.tr("Add extensions")).clicked() {
                run = Some((of(&|s| s == Status::OnlySystem), false));
                ui.close();
            }
            if ui.button(i.tr("Both")).clicked() {
                run = Some((
                    of(&|s| matches!(s, Status::SystemNewer | Status::OnlySystem)),
                    false,
                ));
                ui.close();
            }
        });
    });
    let mut unused = BTreeSet::new();
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.strong(i.tr("System master data"));
            list(state, ui, i, &shown, true, &mut unused, shipped_label);
        });
        ui.vertical(|ui| {
            ui.add_space(60.0);
            if ui
                .add_enabled(!d.chosen.is_empty(), egui::Button::new("<"))
                .on_hover_text(i.tr("Copy the selected shipped master data into the system"))
                .clicked()
            {
                run = Some((d.chosen.iter().cloned().collect(), false));
            }
        });
        ui.vertical(|ui| {
            ui.strong(i.tr("Shipped master data"));
            list(state, ui, i, &shown, false, &mut d.chosen, shipped_label);
        });
    });
    if let Some((keys, n)) = d.confirm.clone() {
        ui.separator();
        ui.colored_label(
            ui.visuals().warn_fg_color,
            format!(
                "{n} {}",
                i.tr("item(s) would be replaced by older data. Continue?")
            ),
        );
        ui.horizontal(|ui| {
            if ui.button(i.tr("Yes")).clicked() {
                run = Some((keys.clone(), true));
            }
            if ui.button(i.tr("Cancel")).clicked() {
                d.confirm = None;
            }
        });
    }
    if let Some((keys, confirmed)) = run {
        d.confirm = None;
        match state.install_shipped(&keys, confirmed) {
            Ok(t) => {
                d.message = Some(report(i, &t));
                d.chosen.clear();
            }
            Err(Ok(n)) => d.confirm = Some((keys, n)),
            Err(Err(e)) => d.message = Some(e),
        }
    }
    if let Some(m) = &d.message {
        ui.label(m);
    }
    ui.separator();
    if ui.button(i.tr("Close")).clicked() {
        state.shipped_done();
        return true;
    }
    false
}

/// The first-start prompt (MD-007); true when it closes.
pub fn shipped_prompt_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n) -> bool {
    ui.label(i.tr(
        "The master data shipped with this version would overwrite some of your master data. Synchronize automatically?",
    ));
    let mut close = false;
    ui.horizontal(|ui| {
        if ui.button(i.tr("Yes")).clicked() {
            match state.update_shipped_automatically() {
                Ok(t) => state.status = report(i, &t),
                Err(e) => state.report_error(e),
            }
            close = true;
        }
        if ui.button(i.tr("User-defined…")).clicked() {
            state.dialog = Some(crate::state::Dialog::ShippedMasterData(Box::default()));
            // The dialog replaces this one.
            close = false;
        }
        if ui.button(i.tr("No")).clicked() {
            state.shipped_done();
            close = true;
        }
    });
    close
}

fn date(state: &AppState, t: Option<i64>) -> String {
    t.map(|t| seized_core::value::Value::DateTime(t).display(&state.display_format()))
        .unwrap_or_default()
}

/// One list of the dialog: the rows with an item on `side`.
fn list(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    rows: &[&Row],
    project_side: bool,
    chosen: &mut BTreeSet<(Category, String)>,
    label: fn(Status) -> &'static str,
) {
    egui::ScrollArea::vertical()
        .id_salt(("master_data_list", project_side))
        .max_height(320.0)
        .show(ui, |ui| {
            egui::Grid::new(("master_data_grid", project_side))
                .striped(true)
                .show(ui, |ui| {
                    for h in ["Status", "Name", "Type", "Modification date"] {
                        ui.strong(i.tr(h));
                    }
                    ui.end_row();
                    for r in rows {
                        let item = if project_side { &r.project } else { &r.system };
                        let Some(item) = item else { continue };
                        let k = md::key(r.category, &r.name);
                        let on = chosen.contains(&k);
                        ui.label(i.tr(label(r.status)));
                        if ui.selectable_label(on, &r.name).clicked() {
                            // Ctrl+click adds to the choice (multi-select).
                            if !ui.input(|x| x.modifiers.command) {
                                chosen.clear();
                            }
                            if on {
                                chosen.remove(&k);
                            } else {
                                chosen.insert(k);
                            }
                        }
                        ui.label(item.data.kind());
                        ui.label(date(state, item.modified));
                        ui.end_row();
                    }
                });
        });
}

fn report(i: &I18n, t: &Transferred) -> String {
    let mut s = format!(
        "{} {}, {} {}",
        t.updated,
        i.tr("updated"),
        t.identical,
        i.tr("identical")
    );
    for r in &t.refused {
        s.push('\n');
        s.push_str(r);
    }
    s
}

/// The Synchronize project dialog (PRJ-039); true when it closes.
pub fn sync_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut SyncDialog) -> bool {
    let rows = match state.master_data_rows() {
        Ok(r) => r,
        Err(e) => {
            ui.colored_label(ui.visuals().error_fg_color, e);
            return ui.button(i.tr("Close")).clicked();
        }
    };
    let shown: Vec<&Row> = rows.iter().filter(|r| d.filter.passes(r)).collect();
    let mut run: Option<(Direction, Keys, bool)> = None;
    // PRJ-039: the directory scheme whose folders are the system master data.
    directories(state, ui, i);
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Filter"));
        egui::ComboBox::from_id_salt("master_data_filter")
            .selected_text(i.tr(d.filter.label()))
            .show_ui(ui, |ui| {
                for f in Filter::ALL {
                    ui.selectable_value(&mut d.filter, f, i.tr(f.label()));
                }
            })
            .response
            .labelled_by(l.id);
        ui.menu_button(i.tr("Update"), |ui| {
            let all = |s: Status| -> Vec<(Category, String)> {
                rows.iter()
                    .filter(|r| r.status == s)
                    .map(|r| md::key(r.category, &r.name))
                    .collect()
            };
            if ui.button(i.tr("Project")).clicked() {
                run = Some((Direction::ToProject, all(Status::SystemNewer), false));
                ui.close();
            }
            if ui.button(i.tr("System")).clicked() {
                run = Some((Direction::ToSystem, all(Status::ProjectNewer), false));
                ui.close();
            }
        });
    });
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.strong(i.tr("Project master data"));
            list(
                state,
                ui,
                i,
                &shown,
                true,
                &mut d.project_chosen,
                Status::label,
            );
        });
        ui.vertical(|ui| {
            ui.add_space(60.0);
            if ui
                .add_enabled(!d.system_chosen.is_empty(), egui::Button::new("<"))
                .on_hover_text(i.tr("Store the selected system master data in the project"))
                .clicked()
            {
                run = Some((
                    Direction::ToProject,
                    d.system_chosen.iter().cloned().collect(),
                    false,
                ));
            }
            if ui
                .add_enabled(!d.project_chosen.is_empty(), egui::Button::new(">"))
                .on_hover_text(i.tr("Adopt the selected project master data into the system"))
                .clicked()
            {
                run = Some((
                    Direction::ToSystem,
                    d.project_chosen.iter().cloned().collect(),
                    false,
                ));
            }
        });
        ui.vertical(|ui| {
            ui.strong(i.tr("System master data"));
            list(
                state,
                ui,
                i,
                &shown,
                false,
                &mut d.system_chosen,
                Status::label,
            );
        });
    });
    if let Some((dir, keys, n)) = d.confirm.clone() {
        ui.separator();
        ui.colored_label(
            ui.visuals().warn_fg_color,
            format!(
                "{n} {}",
                i.tr("item(s) would be replaced by older data. Continue?")
            ),
        );
        ui.horizontal(|ui| {
            if ui.button(i.tr("Yes")).clicked() {
                run = Some((dir, keys.clone(), true));
            }
            if ui.button(i.tr("Cancel")).clicked() {
                d.confirm = None;
            }
        });
    }
    if let Some((dir, keys, confirmed)) = run {
        d.confirm = None;
        match state.transfer_master_data(dir, &keys, confirmed) {
            Ok(t) => {
                d.message = Some(report(i, &t));
                d.project_chosen.clear();
                d.system_chosen.clear();
            }
            Err(Ok(n)) => d.confirm = Some((dir, keys, n)),
            Err(Err(e)) => d.message = Some(e),
        }
    }
    if let Some(m) = &d.message {
        ui.label(m);
    }
    ui.separator();
    let mut close = false;
    ui.horizontal(|ui| {
        // PAGE-026: the referenced files are stored from here too; this dialog returns.
        if ui.button(i.tr("Store documents…")).clicked() {
            let back = crate::state::Dialog::MasterDataSync(Box::new(d.clone()));
            state.open_referenced_files(Some(back));
        }
        close = ui.button(i.tr("Close")).clicked();
    });
    close
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::form::Form;
    use seized_core::master_data::{Data, Item};
    use seized_core::value::Value;

    /// A state whose master data folders lie in `tmp`, never the user's documents.
    fn isolated(tmp: &std::path::Path) -> crate::actions::tests::Checked {
        let mut s = test_state(tmp);
        for (key, dir) in [
            ("user.symbols_dir", "symbols"),
            ("user.forms_dir", "forms"),
            ("user.plot_frames_dir", "frames"),
        ] {
            let path = tmp.join(dir).display().to_string();
            s.set_setting(key, Value::Text(path)).unwrap();
        }
        s
    }

    #[test]
    fn complete_update_and_synchronize_a_projects_master_data() {
        // MD-009: the output settings name a form the project lacks; Complete copies it from the pool,
        // Update takes the newer pool file, and a transfer to the system replacing a newer
        // file asks first. PRJ-039 acceptance-like round trip.
        let parts_row = |s: &mut AppState| {
            s.master_data_rows()
                .unwrap()
                .into_iter()
                .find(|r| r.name == "Parts")
                .unwrap()
        };
        let tmp = tempfile::tempdir().unwrap();
        let mut s = isolated(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let folders = s.master_data_folders();
        let item = |desc: &str, t: i64| {
            let mut f = Form::new("Parts", "parts_list");
            f.description = desc.into();
            Item {
                data: Data::Form(Box::new(f)),
                modified: Some(t),
            }
        };
        folders.write(&item("v1", 1_000)).unwrap();
        // The parts list's output settings name the form, in another case.
        let mut o = report::output(&s.settings, "parts_list");
        o.form = "parts".into();
        o.synchronize = true;
        let v = report::with_output(&s.settings, "parts_list", o);
        s.set_setting(report::OUTPUT_SETTING, v).unwrap();
        assert_eq!(s.complete_project().unwrap(), 1);
        assert_eq!(s.complete_project().unwrap(), 0, "nothing missing any more");
        // The pool file changes: the project is older.
        folders.write(&item("v2", 2_000)).unwrap();
        assert_eq!(parts_row(&mut s).status, Status::SystemNewer);
        // PRJ-050: after a restore, this difference opens the comparison.
        assert!(s.master_data_differs());
        // Adopting the project's older copy into the system asks first.
        let keys = vec![md::key(Category::Form, "Parts")];
        assert_eq!(
            s.transfer_master_data(Direction::ToSystem, &keys, false),
            Err(Ok(1))
        );
        assert_eq!(s.update_project().unwrap(), 1);
        assert_eq!(parts_row(&mut s).status, Status::Identical);
        let t = s
            .transfer_master_data(Direction::ToProject, &keys, false)
            .unwrap();
        assert_eq!((t.updated, t.identical), (0, 1));
        // Not while a master data editor is open.
        s.plot_frame_editor = Some(crate::plot_frame_editor::PlotFrameEditor {
            editing: tmp.path().join("e"),
            real: tmp.path().join("r"),
        });
        assert!(s.update_project().is_err());
        s.plot_frame_editor = None;
        // Synchronizing on opening: the form marked Synchronize takes the newer file.
        folders.write(&item("v3", 3_000)).unwrap();
        s.set_setting(md::SYNC_SETTING, Value::Bool(true)).unwrap();
        s.synchronize_master_data_on_open();
        let parts = parts_row(&mut s);
        assert_eq!(parts.status, Status::Identical);
        assert_eq!(parts.project.unwrap().modified, Some(3_000));
    }

    #[test]
    fn a_dropped_form_file_is_added_dated_as_its_file() {
        // MD-025: an existing form file dropped onto the project is added to it.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = isolated(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let elsewhere = tmp.path().join("elsewhere");
        let file =
            seized_store::forms_store::save(&elsewhere, &Form::new("Cables", "cable")).unwrap();
        assert_eq!(s.adopt_master_data_file(&file).unwrap(), "Cables");
        let doc = &s.session().unwrap().doc;
        let item = md::project_items(doc)
            .into_iter()
            .find(|i| i.data.name() == "Cables")
            .unwrap();
        assert!(item.modified.is_some());
        assert!(s.adopt_master_data_file(&tmp.path().join("x.txt")).is_err());
    }

    #[test]
    fn a_form_brings_the_property_configurations_it_uses() {
        // EDT-058: a form carries the definitions of the user-defined properties it uses;
        // taken into a project lacking them, they come along unless the setting says no.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = isolated(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let used = seized_core::user_properties::UserProperty::new("Acme.Rating");
        let mut form = Form::new("Parts", "parts_list");
        form.properties = seized_store::user_property_xml::to_xml(&[used]);
        let item = Item {
            data: Data::Form(Box::new(form)),
            modified: Some(1),
        };
        let has = |s: &AppState| {
            seized_core::user_properties::find(&s.session().unwrap().doc, "Acme.Rating").is_some()
        };
        s.set_setting(md::PROPERTIES_SETTING, Value::Bool(false))
            .unwrap();
        let c = s.store_item(&s.session().unwrap().doc, &item).unwrap();
        s.project.as_mut().unwrap().session.commit("f", c).unwrap();
        assert!(!has(&s), "the setting says no");
        s.set_setting(md::PROPERTIES_SETTING, Value::Bool(true))
            .unwrap();
        let c = s.store_item(&s.session().unwrap().doc, &item).unwrap();
        s.project.as_mut().unwrap().session.commit("f", c).unwrap();
        assert!(has(&s));
        // A form saved from this project names it, so it carries the definition.
        let xml = s.used_property_configurations("element = \"Acme.Rating\"");
        assert!(xml.contains("Acme.Rating"), "{xml}");
        assert!(s.used_property_configurations("nothing").is_empty());
    }

    #[test]
    fn directory_schemes_switch_the_folders() {
        // MD-003: a scheme stores the folders; activating it puts them in force.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = isolated(tmp.path());
        let customer = tmp.path().join("customer").display().to_string();
        let mut values = s.directory_values();
        values.insert("user.forms_dir".into(), Value::Text(customer.clone()));
        s.directory_schemes
            .create(
                "Customer",
                "",
                seized_core::scheme::SchemeOrigin::User,
                values,
            )
            .unwrap();
        s.activate_directory_scheme("Customer").unwrap();
        assert_eq!(s.forms_dir, std::path::PathBuf::from(&customer));
        assert_eq!(s.settings.text(md::DIRECTORY_SCHEME_SETTING), "Customer");
        s.activate_directory_scheme(seized_core::scheme::DEFAULT_SCHEME)
            .unwrap();
        assert_ne!(s.forms_dir, std::path::PathBuf::from(&customer));
        assert!(s.activate_directory_scheme("Missing").is_err());
    }

    #[test]
    fn shipped_master_data_come_once_per_version() {
        // MD-007: missing shipped data are copied on the first start; an edited copy older
        // than the shipped one makes the prompt ask, and Yes replaces it; afterwards the
        // check asks nothing until the next version.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = isolated(tmp.path());
        s.check_shipped_master_data();
        assert!(s.dialog.is_none(), "nothing overwritten: no question");
        assert_eq!(s.settings.int(md::SHIPPED_SETTING), md::SHIPPED_DATE);
        let rows = s.shipped_rows();
        assert!(
            rows.iter().all(|r| r.status == Status::Identical),
            "{rows:?}"
        );
        // An older, edited frame in the folder.
        let frame = seized_core::plot_frame::built_in()[0].clone();
        let mut edited = frame.clone();
        edited.description = "edited".into();
        s.master_data_folders()
            .write(&Item {
                data: Data::PlotFrame(Box::new(edited)),
                modified: Some(md::SHIPPED_DATE - 10),
            })
            .unwrap();
        s.set_setting(md::SHIPPED_SETTING, Value::Int(0)).unwrap();
        s.check_shipped_master_data();
        assert_eq!(s.dialog, Some(crate::state::Dialog::ShippedPrompt));
        let t = s.update_shipped_automatically().unwrap();
        assert_eq!(t.updated, 1);
        assert!(
            s.shipped_rows()
                .iter()
                .all(|r| r.status == Status::Identical)
        );
        // A newer user copy is only replaced when confirmed.
        let mut mine = frame.clone();
        mine.description = "mine".into();
        s.master_data_folders()
            .write(&Item {
                data: Data::PlotFrame(Box::new(mine)),
                modified: Some(md::SHIPPED_DATE + 10),
            })
            .unwrap();
        let keys = vec![md::key(Category::PlotFrame, &frame.name)];
        assert_eq!(s.install_shipped(&keys, false), Err(Ok(1)));
        assert_eq!(s.install_shipped(&keys, true).unwrap().updated, 1);
    }
}
