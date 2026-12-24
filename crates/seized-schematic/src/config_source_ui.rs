//! The editors of data and media sources (ADR-0183; spec ECM-025, ECM-026, ECM-027, ECA-025):
//! data sources with their connection and a look at their rows, images with a preview, image
//! registers and their extensions with their table; taking files into the model, putting them out
//! of it and opening them in the program the system has for them.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::PathBuf;

use eframe::egui;

use crate::config_workbench_ui::{Ask, report};
use crate::i18n::I18n;
use crate::state::AppState;
use seized_core::command::Change;
use seized_core::config_component as cc;
use seized_core::config_model as cm;
use seized_core::config_prefs as cp;
use seized_core::config_resource as cr;
use seized_core::config_source::{self as cs, Kind, Request, Source, Table};
use seized_core::object::{Document, ObjectId};
use seized_core::value::Value;

/// How many rows of a data source its editor shows.
const SHOWN_ROWS: usize = 200;

/// The file holding the key to the passwords in the models of this installation.
const KEY_FILE: &str = "configurator.key";

/// The open editors of data and media sources.
#[derive(Default)]
pub struct SourceEditors {
    pub drafts: BTreeMap<ObjectId, cs::Draft>,
    /// The query typed at a data source, and what it gave.
    looks: BTreeMap<ObjectId, (String, Option<Table>)>,
    /// Files of the model being edited outside it.
    pub edited: BTreeMap<ObjectId, PathBuf>,
    /// The office document to open once its warning is read.
    pub office: Option<ObjectId>,
}

impl SourceEditors {
    pub fn close(&mut self, id: ObjectId) {
        self.drafts.remove(&id);
        self.looks.remove(&id);
    }
}

/// Writes new file `path` so that only its owner can read it.
fn write_secret(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        o.mode(0o600);
    }
    o.open(path)?.write_all(text.as_bytes())
}

impl AppState {
    /// What environment variable `name` says to a data source (ECA-062): a startup option
    /// first, then the environment, and for the key to the passwords this installation's own.
    pub(crate) fn config_env(&self, name: &str) -> Option<String> {
        if let Some(v) = self.startup.sources.get(name) {
            return Some(v.clone());
        }
        std::env::var(name).ok().or_else(|| {
            (name == seized_core::config_secret::KEY_VARIABLE)
                .then(|| std::fs::read_to_string(self.config.root.join(KEY_FILE)).ok())
                .flatten()
        })
    }

    /// The key passwords are encrypted with, made when there is none yet.
    pub(crate) fn config_key(&self) -> Result<String, String> {
        if let Some(k) = self.config_env(seized_core::config_secret::KEY_VARIABLE) {
            return Ok(k);
        }
        let path = self.config.root.join(KEY_FILE);
        let key = seized_core::config_secret::new_key();
        std::fs::create_dir_all(&self.config.root)
            .and_then(|()| write_secret(&path, &key))
            .map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(key)
    }

    /// Where the queries of data sources are logged (ECA-025).
    pub(crate) fn config_query_log(&self) -> PathBuf {
        self.config.root.join("queries.log")
    }

    /// What data source `source` answers to `request` (ADR-0183), its file found in the model,
    /// beside it or in the folder of the preferences.
    pub(crate) fn query_config_source(
        &self,
        source: &Source,
        request: &Request,
    ) -> Result<Table, String> {
        let w = self
            .config_workbench
            .as_ref()
            .ok_or("The configurator is not open")?;
        let mut source = source.clone();
        if source.kind.is_file()
            && let Some(id) = self
                .config_doc()
                .and_then(|d| seized_core::config_formula::library_object(d, &source.name))
        {
            source.file = self.resource_file(id, &source.file)?.display().to_string();
        }
        let r = w.sources.query(&self.config_base_dir(), &source, request);
        if self.settings.bool(cp::LOG_QUERIES_SETTING) {
            let what = match request {
                Request::Content(t) => {
                    format!("rows of {}", t.as_deref().unwrap_or(&source.table))
                }
                Request::Perform(q) => q.split_whitespace().collect::<Vec<_>>().join(" "),
                Request::Available => "available?".into(),
            };
            let result = match &r {
                Ok(t) => format!("{} rows", t.rows.len()),
                Err(e) => format!("ERROR {e}"),
            };
            let line = format!(
                "{} {}: {what} - {result}\n",
                seized_core::support::now(),
                source.name
            );
            // A log that cannot be written must not stop the query it is about.
            let _ = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(self.config_query_log())
                .and_then(|mut f| f.write_all(line.as_bytes()));
        }
        r
    }

    /// New data source `name` of `kind` in library or unit `parent`, opened in its editor.
    pub fn new_config_source(
        &mut self,
        parent: ObjectId,
        name: &str,
        kind: Kind,
    ) -> Result<ObjectId, String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let (id, c) = cs::add_source(doc, parent, name, kind)?;
        self.config_commit("New data source", vec![c])?;
        self.open_config_editor(id)?;
        Ok(id)
    }

    /// New image object `name` in library or unit `parent`, opened in its editor.
    pub fn new_config_image(&mut self, parent: ObjectId, name: &str) -> Result<ObjectId, String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let (id, c) = cs::add_image(doc, parent, name, "")?;
        self.config_commit("New image", vec![c])?;
        self.open_config_editor(id)?;
        Ok(id)
    }

    /// New image register `name`, or with `extends` an extension of that register, in library
    /// or unit `parent`, opened in its editor.
    pub fn new_config_register(
        &mut self,
        parent: ObjectId,
        name: &str,
        extends: Option<&str>,
    ) -> Result<ObjectId, String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        if let Some(r) = extends
            && !names(doc, cs::REGISTER_CLASS).contains(&r.to_string())
        {
            return Err("Choose the image register to extend".into());
        }
        let (id, c) = cs::add_register(doc, parent, name, extends)?;
        self.config_commit("New image register", vec![c])?;
        self.open_config_editor(id)?;
        Ok(id)
    }

    /// Whether the editor of source `id` has edits not saved.
    pub(crate) fn config_source_dirty(&self, id: ObjectId) -> bool {
        self.config_workbench
            .as_ref()
            .and_then(|w| w.source_editors.drafts.get(&id))
            .is_some_and(|d| {
                self.config_doc()
                    .and_then(|doc| cs::draft(doc, id))
                    .is_some_and(|saved| saved != *d)
            })
    }

    /// Save of a source's editor: the draft in one step, then the model written. A new image
    /// goes into the model at once where the model variables ask for it (ECM-027).
    pub fn save_config_source(&mut self, id: ObjectId) -> Result<(), String> {
        let draft = self
            .workbench()?
            .source_editors
            .drafts
            .get(&id)
            .cloned()
            .ok_or("The editor is not open")?;
        let key = match draft.password {
            Some(_) => Some(self.config_key()?),
            None => None,
        };
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let old = cr::path(doc, id);
        let mut changes = cs::set_draft(doc, id, &draft, key.as_deref())?;
        let file = draft.text(cs::IMAGE_FILE_KEY).trim();
        let file = if file.is_empty() {
            draft.text(cs::FILE_KEY).trim()
        } else {
            file
        };
        if file != old {
            // Another file: what the model holds is no longer it.
            let held = cr::internal(doc, id).is_some();
            let take = held || self.model_flag(crate::config_resource_ui::INTERNAL_VAR);
            if take && !file.is_empty() {
                changes.push(self.internalized(id, file)?);
            } else if held {
                changes.push(Change::set(id, cr::CONTENT_KEY, Value::Text(String::new())));
            }
        }
        if !changes.is_empty() {
            self.config_commit("Edit data source", changes)?;
        }
        if let Some(fresh) = self.config_doc().and_then(|doc| cs::draft(doc, id)) {
            self.workbench()?.source_editors.drafts.insert(id, fresh);
        }
        self.write_config_model()
    }

    /// Asks for the file of source `id` and puts it into its draft, relative to the model's
    /// folder where it lies in it.
    fn choose_config_source_file(&mut self, id: ObjectId, key: &'static str) -> Result<(), String> {
        let base = self.config_base_dir();
        let kind = if key == cs::IMAGE_FILE_KEY {
            crate::picker::FileKind::Image
        } else {
            crate::picker::FileKind::Document
        };
        let Some(file) = self.picker.open_file(&base, kind) else {
            return Ok(());
        };
        let file = file
            .strip_prefix(&base)
            .map(std::path::Path::to_path_buf)
            .unwrap_or(file);
        if let Some(d) = self.workbench()?.source_editors.drafts.get_mut(&id) {
            d.texts.insert(key, file.display().to_string());
        }
        Ok(())
    }

    /// Edit resource (ECM-026): the file of source `id` opened in the program the system has for
    /// it, its connections closed. One kept in the model is edited as a copy, put back with
    /// `take_edited_config_file`. An office document is opened once its warning is read.
    pub fn edit_config_source_file(&mut self, id: ObjectId, warned: bool) -> Result<(), String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let path = cr::path(doc, id);
        if path.is_empty() {
            return Err("It names no file".into());
        }
        let office = doc
            .get(id)
            .is_some_and(|o| Kind::of(o.text(cs::KIND_KEY)) == Some(Kind::Office));
        if office && !warned && self.settings.bool(cp::OFFICE_WARNING_SETTING) {
            self.workbench()?.source_editors.office = Some(id);
            return Ok(());
        }
        let mut file = self.resource_file(id, &path)?;
        if !file.is_file() {
            return Err(format!("There is no {}", file.display()));
        }
        if cr::internal(doc, id).is_some() {
            // Not the file the queries read: that one is written again from the model.
            let dir = self
                .config_temp_dir()
                .join("seized-edit")
                .join(id.to_string());
            std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            let copy = dir.join(
                std::path::Path::new(&path)
                    .file_name()
                    .unwrap_or_else(|| "file".as_ref()),
            );
            std::fs::copy(&file, &copy).map_err(|e| format!("{}: {e}", copy.display()))?;
            file = copy.clone();
            self.workbench()?.source_editors.edited.insert(id, copy);
        } else {
            self.workbench()?.sources.close_file(&file);
        }
        self.launch = Some(crate::state::file_url(&file));
        Ok(())
    }

    /// The copy of source `id`'s file that was edited goes into the model.
    pub fn take_edited_config_file(&mut self, id: ObjectId) -> Result<(), String> {
        let file = self
            .workbench()?
            .source_editors
            .edited
            .get(&id)
            .cloned()
            .ok_or("Its file is not being edited")?;
        let bytes = std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        self.config_commit("Edit resource", vec![cr::internalize(id, &bytes)])?;
        self.workbench()?.source_editors.edited.remove(&id);
        // Only the copy: the content is in the model now.
        let _ = std::fs::remove_file(file);
        Ok(())
    }

    /// The first rows of data source `id`, of query `sql` or, when it is empty, of its table.
    pub fn look_at_config_source(&mut self, id: ObjectId, sql: &str) -> Result<(), String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let source = cs::source(doc, id, &|n| self.config_env(n))?;
        let request = match sql.trim() {
            "" => Request::Content(None),
            q => Request::Perform(q.into()),
        };
        let table = self.query_config_source(&source, &request)?;
        self.workbench()?
            .source_editors
            .looks
            .insert(id, (sql.to_string(), Some(table)));
        Ok(())
    }
}

/// The absolute names of the model's objects of `class`, sorted.
fn names(doc: &Document, class: &str) -> Vec<String> {
    let mut v: Vec<String> = doc
        .of_class(class)
        .map(|o| cm::absolute_name(doc, o.id))
        .collect();
    v.sort();
    v
}

/// A choice of one of `offered` for `value`, red while it names nothing; with `none`, the empty
/// value under that caption.
fn choice(
    ui: &mut egui::Ui,
    salt: impl std::hash::Hash + std::fmt::Debug,
    value: &mut String,
    offered: &[String],
    none: Option<&str>,
) -> egui::Response {
    let known = offered.contains(value) || (value.is_empty() && none.is_some());
    let shown = match none {
        Some(n) if value.is_empty() => n,
        _ => value.as_str(),
    };
    let mut text = egui::RichText::new(if shown.is_empty() { "…" } else { shown });
    if !known {
        text = text.color(ui.visuals().error_fg_color);
    }
    egui::ComboBox::from_id_salt(salt)
        .selected_text(text)
        .width(180.0)
        .height(300.0)
        .show_ui(ui, |ui| {
            if let Some(n) = none {
                ui.selectable_value(value, String::new(), n);
            }
            for o in offered {
                ui.selectable_value(value, o.clone(), o);
            }
        })
        .response
}

/// The buttons that make data and media sources in library or unit `parent` (ECM-025, ECM-027),
/// named `name`.
pub(crate) fn new_buttons(
    ui: &mut egui::Ui,
    i: &I18n,
    doc: &Document,
    parent: ObjectId,
    name: &str,
    asks: &mut Vec<Ask>,
) {
    ui.menu_button(i.tr("New data source"), |ui| {
        for k in Kind::ALL {
            if ui.button(i.tr(k.label())).clicked() {
                let n = name.to_string();
                asks.push(Box::new(move |s: &mut AppState| {
                    s.new_config_source(parent, &n, k).map(drop)
                }));
                ui.close();
            }
        }
    });
    if ui.button(i.tr("New image")).clicked() {
        let n = name.to_string();
        asks.push(Box::new(move |s: &mut AppState| {
            s.new_config_image(parent, &n).map(drop)
        }));
    }
    if ui.button(i.tr("New image register")).clicked() {
        let n = name.to_string();
        asks.push(Box::new(move |s: &mut AppState| {
            s.new_config_register(parent, &n, None).map(drop)
        }));
    }
    let registers: Vec<String> = doc
        .of_class(cs::REGISTER_CLASS)
        .filter(|r| cm::visible(doc, parent, r.id))
        .map(|r| cm::absolute_name(doc, r.id))
        .collect();
    if !registers.is_empty() {
        ui.menu_button(i.tr("Extend image register"), |ui| {
            for r in registers {
                if ui.button(&r).clicked() {
                    let n = name.to_string();
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.new_config_register(parent, &n, Some(&r)).map(drop)
                    }));
                    ui.close();
                }
            }
        });
    }
}

/// A row of the editor: `label` and a one-line field for text `key` of the draft.
fn field(
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut cs::Draft,
    key: &'static str,
    label: &str,
    hint: &str,
    width: f32,
) {
    let l = ui.label(i.tr(label));
    let value = d.texts.entry(key).or_default();
    let r = ui
        .add(egui::TextEdit::singleline(value).desired_width(width))
        .labelled_by(l.id);
    if !hint.is_empty() {
        r.on_hover_text(i.tr(hint));
    }
}

/// The page of data or media source `id`.
pub fn editor(state: &mut AppState, ui: &mut egui::Ui, id: ObjectId) {
    let mut asks: Vec<Ask> = Vec::new();
    let i = state.i18n.clone();
    let dirty = state.config_source_dirty(id);
    let images = state.image_folders();
    let Some((doc, w)) = state.config_workbench.as_mut().and_then(|w| {
        let doc = &w.model.as_ref()?.session.doc;
        let saved = cs::draft(doc, id)?;
        w.source_editors.drafts.entry(id).or_insert(saved);
        Some((doc, &mut w.source_editors))
    }) else {
        ui.label(i.tr("The editor's component is not open"));
        return;
    };
    let Some(o) = doc.get(id) else { return };
    let held = cr::internal(doc, id).is_some();
    let edited = w.edited.contains_key(&id);
    let d = w.drafts.get_mut(&id).expect("opened above");
    ui.horizontal(|ui| {
        let what = match o.class.as_str() {
            cs::SOURCE_CLASS => "Data source",
            cs::IMAGE_CLASS => "Image",
            cs::REGISTER_CLASS => "Image register",
            _ => "Register extension",
        };
        ui.strong(format!("{} {}", i.tr(what), d.name));
        if ui
            .add_enabled(dirty, egui::Button::new(i.tr("Save")))
            .clicked()
        {
            asks.push(Box::new(move |s: &mut AppState| s.save_config_source(id)));
        }
        if ui.button(i.tr("Close")).clicked() {
            asks.push(Box::new(move |s: &mut AppState| {
                s.close_config_editor(id);
                Ok(())
            }));
        }
    });
    ui.separator();
    let has_password = !o.text(cs::PASSWORD_KEY).is_empty();
    egui::Grid::new(("config_source", id))
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Name"));
            ui.text_edit_singleline(&mut d.name).labelled_by(l.id);
            ui.end_row();
            match o.class.as_str() {
                cs::SOURCE_CLASS => connection(ui, &i, id, d, has_password, &mut asks),
                cs::IMAGE_CLASS => file_row(ui, &i, id, d, cs::IMAGE_FILE_KEY, &mut asks),
                cs::EXTENSION_CLASS => {
                    let l = ui.label(i.tr("Extends"));
                    let registers = names(doc, cs::REGISTER_CLASS);
                    let value = d.texts.entry(cs::EXTENDS_KEY).or_default();
                    choice(ui, ("config_extends", id), value, &registers, None).labelled_by(l.id);
                    ui.end_row();
                }
                _ => {}
            }
        });
    if cr::path_key(o).is_some() && !cr::path(doc, id).is_empty() {
        file_buttons(ui, &i, id, held, edited, &mut asks);
    }
    ui.separator();
    match o.class.as_str() {
        cs::SOURCE_CLASS => {
            let (sql, table) = w.looks.entry(id).or_default();
            let csv = d.kind() == Some(Kind::Csv);
            rows(ui, &i, id, csv, dirty, sql, table.as_ref(), &mut asks);
        }
        cs::IMAGE_CLASS => {
            ui.strong(i.tr("Preview"));
            let shown = seized_core::config_form::image(doc, &cc::Datum::Component(id)).and_then(
                |mut spec| {
                    let name = d.name.clone();
                    crate::config_form_ui::draw_image(ui, doc, &images, &spec, &name)?;
                    ui.label(i.tr("Inactive"));
                    spec.disabled = true;
                    let name = format!("{name} ({})", i.tr("Inactive"));
                    crate::config_form_ui::draw_image(ui, doc, &images, &spec, &name).map(drop)
                },
            );
            if let Err(e) = shown
                && !cr::path(doc, id).is_empty()
            {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
        }
        _ => assignments(ui, &i, doc, id, d),
    }
    if w.office == Some(id) {
        office_window(ui.ctx(), &i, id, &mut asks);
    }
    report(state, asks);
}

/// The row naming a source's file.
fn file_row(
    ui: &mut egui::Ui,
    i: &I18n,
    id: ObjectId,
    d: &mut cs::Draft,
    key: &'static str,
    asks: &mut Vec<Ask>,
) {
    let l = ui.label(i.tr("File"));
    ui.horizontal(|ui| {
        let value = d.texts.entry(key).or_default();
        ui.add(egui::TextEdit::singleline(value).desired_width(280.0))
            .labelled_by(l.id);
        if ui.button(i.tr("Choose…")).clicked() {
            asks.push(Box::new(move |s: &mut AppState| {
                s.choose_config_source_file(id, key)
            }));
        }
    });
    ui.end_row();
}

/// The rows of a data source's connection, those its kind has.
fn connection(
    ui: &mut egui::Ui,
    i: &I18n,
    id: ObjectId,
    d: &mut cs::Draft,
    has_password: bool,
    asks: &mut Vec<Ask>,
) {
    let kind = d.kind().unwrap_or(Kind::Csv);
    let l = ui.label(i.tr("Kind"));
    let mut chosen = kind;
    egui::ComboBox::from_id_salt(("config_source_kind", id))
        .selected_text(i.tr(kind.label()))
        .width(280.0)
        .show_ui(ui, |ui| {
            for k in Kind::ALL {
                ui.selectable_value(&mut chosen, k, i.tr(k.label()));
            }
        })
        .response
        .labelled_by(l.id);
    ui.end_row();
    if chosen != kind {
        d.texts.insert(cs::KIND_KEY, chosen.key().into());
    }
    if kind.is_file() {
        file_row(ui, i, id, d, cs::FILE_KEY, asks);
    }
    if kind == Kind::Csv {
        field(ui, i, d, cs::SEPARATOR_KEY, "Separator", "", 30.0);
        ui.end_row();
        field(
            ui,
            i,
            d,
            cs::COMMENT_CHAR_KEY,
            "Comment character",
            "Lines that start with it are skipped",
            30.0,
        );
        ui.end_row();
        field(
            ui,
            i,
            d,
            cs::ENCODING_KEY,
            "Encoding",
            "For example windows-1252; UTF-8 when it is empty. A byte order mark in the file wins",
            120.0,
        );
        ui.end_row();
    }
    if matches!(kind, Kind::Java | Kind::Office) {
        field(
            ui,
            i,
            d,
            cs::DRIVER_KEY,
            "Java driver",
            if kind == Kind::Java {
                "The driver's jar files, separated by semicolons, as its maker delivers them"
            } else {
                "The jar file of HSQLDB 1.8; the one of the installed office suite when it is empty"
            },
            280.0,
        );
        ui.end_row();
    }
    if !kind.is_file() {
        let hint = match kind {
            Kind::Postgres => "For example host=server port=5432 dbname=plant",
            Kind::SqlServer => {
                "For example server=tcp:server,1433;database=plant;TrustServerCertificate=true"
            }
            _ => "For example jdbc:oracle:thin:@//server:1521/plant or jdbc:derby://server/plant",
        };
        field(ui, i, d, cs::URL_KEY, "Connection URL", hint, 380.0);
        ui.end_row();
        // ECM-025: what stands in the URL is shown and logged.
        let url = d.text(cs::URL_KEY).to_lowercase();
        if ["password=", "pwd=", "password ="]
            .iter()
            .any(|p| url.contains(p))
        {
            ui.label("");
            ui.colored_label(
                ui.visuals().warn_fg_color,
                i.tr("A password in the URL can be read by everyone: use the field below"),
            );
            ui.end_row();
        }
        field(ui, i, d, cs::USER_KEY, "User", "", 200.0);
        ui.end_row();
        let l = ui.label(i.tr("Password"));
        ui.horizontal(|ui| {
            let mut text = d.password.clone().unwrap_or_default();
            let hint = if has_password && d.password.is_none() {
                i.tr("Stored encrypted")
            } else {
                ""
            };
            let r = ui
                .add(
                    egui::TextEdit::singleline(&mut text)
                        .password(true)
                        .hint_text(hint)
                        .desired_width(200.0),
                )
                .labelled_by(l.id)
                .on_hover_text(i.tr(
                    "Stored encrypted in the model; it opens on computers with the same key only",
                ));
            if r.changed() {
                d.password = (!text.is_empty()).then_some(text);
            }
            if (has_password || d.password.is_some())
                && ui.button(i.tr("Remove password")).clicked()
            {
                d.password = has_password.then(String::new);
            }
        });
        ui.end_row();
    }
    if kind != Kind::Csv {
        field(
            ui,
            i,
            d,
            cs::TABLE_KEY,
            "Default table",
            "What content() reads, written as in a query: with quotes where the database wants them",
            200.0,
        );
        ui.end_row();
    }
    ui.label("");
    ui.checkbox(
        &mut d.convert,
        i.tr("Convert values to Integer, Double and Boolean"),
    );
    ui.end_row();
}

/// Editing a source's file, and keeping it in the model or outside it (ECM-026, ECM-027).
fn file_buttons(
    ui: &mut egui::Ui,
    i: &I18n,
    id: ObjectId,
    held: bool,
    edited: bool,
    asks: &mut Vec<Ask>,
) {
    ui.horizontal_wrapped(|ui| {
        ui.label(if held {
            i.tr("The file is in the model")
        } else {
            i.tr("The file is outside the model")
        });
        if ui.button(i.tr("Edit resource")).clicked() {
            asks.push(Box::new(move |s: &mut AppState| {
                s.edit_config_source_file(id, false)
            }));
        }
        if edited && ui.button(i.tr("Take over the edited file")).clicked() {
            asks.push(Box::new(move |s: &mut AppState| {
                s.take_edited_config_file(id)
            }));
        }
        if !held && ui.button(i.tr("Internalize")).clicked() {
            asks.push(Box::new(move |s: &mut AppState| {
                s.internalize_resources(id).map(drop)
            }));
        }
        if held && ui.button(i.tr("Externalize…")).clicked() {
            asks.push(Box::new(move |s: &mut AppState| {
                let start = s.config_base_dir();
                match s.picker.pick_folder(&start) {
                    Some(f) => s.externalize_resources(id, &f).map(drop),
                    None => Ok(()),
                }
            }));
        }
    });
}

/// A look at what data source `id` answers.
#[allow(clippy::too_many_arguments)]
fn rows(
    ui: &mut egui::Ui,
    i: &I18n,
    id: ObjectId,
    csv: bool,
    dirty: bool,
    sql: &mut String,
    table: Option<&Table>,
    asks: &mut Vec<Ask>,
) {
    ui.horizontal(|ui| {
        if !csv {
            let l = ui.label(i.tr("Query"));
            ui.add(egui::TextEdit::singleline(sql).desired_width(320.0))
                .labelled_by(l.id)
                .on_hover_text(i.tr("Empty: the default table"));
        }
        // It is the saved source that is asked.
        if ui
            .add_enabled(!dirty, egui::Button::new(i.tr("Show rows")))
            .on_disabled_hover_text(i.tr("Save first"))
            .clicked()
        {
            let q = if csv { String::new() } else { sql.clone() };
            asks.push(Box::new(move |s: &mut AppState| {
                s.look_at_config_source(id, &q)
            }));
        }
        if let Some(t) = table {
            ui.label(format!("{}: {}", i.tr("Rows"), t.rows.len()));
        }
    });
    let Some(t) = table else { return };
    egui::ScrollArea::both().show(ui, |ui| {
        egui::Grid::new(("config_source_rows", id))
            .striped(true)
            .show(ui, |ui| {
                for c in &t.columns {
                    ui.strong(c);
                }
                ui.end_row();
                for r in t.rows.iter().take(SHOWN_ROWS) {
                    for v in r {
                        match v {
                            Some(v) => ui.label(v),
                            None => ui.weak("NULL"),
                        };
                    }
                    ui.end_row();
                }
            });
    });
}

/// The table of an image register or an extension (ECM-027).
fn assignments(ui: &mut egui::Ui, i: &I18n, doc: &Document, id: ObjectId, d: &mut cs::Draft) {
    let visible = |class: &str| -> Vec<String> {
        let mut v: Vec<String> = doc
            .of_class(class)
            .filter(|o| cm::visible(doc, id, o.id))
            .map(|o| cm::absolute_name(doc, o.id))
            .collect();
        v.sort();
        v
    };
    let classes = visible(cc::CLASS_CLASS);
    let images = visible(cs::IMAGE_CLASS);
    let mut gone = None;
    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::Grid::new(("config_assignments", id))
            .num_columns(4)
            .striped(true)
            .show(ui, |ui| {
                let heads: Vec<egui::Id> = ["Component", "Library image", "Project image"]
                    .iter()
                    .map(|h| ui.strong(i.tr(h)).id)
                    .collect();
                ui.end_row();
                for (k, row) in d.assignments.iter_mut().enumerate() {
                    let [class, library, project] = row;
                    choice(ui, ("class", id, k), class, &classes, None).labelled_by(heads[0]);
                    choice(ui, ("library", id, k), library, &images, None).labelled_by(heads[1]);
                    let same = i.tr("As the library image");
                    choice(ui, ("project", id, k), project, &images, Some(same))
                        .labelled_by(heads[2]);
                    if ui.small_button(i.tr("Remove")).clicked() {
                        gone = Some(k);
                    }
                    ui.end_row();
                }
            });
        if ui.button(i.tr("Add assignment")).clicked() {
            d.assignments.push(Default::default());
        }
    });
    if let Some(k) = gone {
        d.assignments.remove(k);
    }
}

/// The warning before an office document is opened (ECA-025).
fn office_window(ctx: &egui::Context, i: &I18n, id: ObjectId, asks: &mut Vec<Ask>) {
    egui::Window::new(i.tr("Edit an office database"))
        .id(egui::Id::unique("config_office_warning"))
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            ui.set_max_width(360.0);
            ui.label(i.tr(
                "Close the office suite and its quick starter first: they keep the document locked, and it would open read-only.",
            ));
            ui.horizontal(|ui| {
                if ui.button(i.tr("Open")).clicked() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.workbench()?.source_editors.office = None;
                        s.edit_config_source_file(id, true)
                    }));
                }
                if ui.button(i.tr("Open and do not warn again")).clicked() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.set_setting(cp::OFFICE_WARNING_SETTING, Value::Bool(false))?;
                        s.workbench()?.source_editors.office = None;
                        s.edit_config_source_file(id, true)
                    }));
                }
                if ui.button(i.tr("Cancel")).clicked() {
                    asks.push(Box::new(|s: &mut AppState| {
                        s.workbench()?.source_editors.office = None;
                        Ok(())
                    }));
                }
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::{Checked, test_state};
    use crate::config_workbench_ui::CONNECTION_SETTING;
    use egui_kittest::kittest::Queryable as _;
    use seized_core::config_component::Datum;
    use seized_core::config_model::AssemblyKind;

    /// A model beside the files of a test, with library `L`.
    fn model(dir: &std::path::Path) -> (Checked, ObjectId) {
        let mut s = test_state(dir);
        s.settings
            .set(CONNECTION_SETTING, Value::Text(String::new()))
            .unwrap();
        s.settings
            .set(
                cp::TEMP_FOLDER_SETTING,
                Value::Text(dir.join("tmp").display().to_string()),
            )
            .unwrap();
        s.open_configurator().unwrap();
        s.switch_model(&dir.join("m.sscm"), false).unwrap();
        let l = s
            .new_config_assembly(AssemblyKind::Library, "L", &["Base".into()])
            .unwrap();
        (s, l)
    }

    fn draft(s: &mut AppState, id: ObjectId) -> &mut cs::Draft {
        s.workbench()
            .unwrap()
            .source_editors
            .drafts
            .get_mut(&id)
            .unwrap()
    }

    fn png(path: &std::path::Path) {
        image::RgbaImage::from_pixel(4, 2, image::Rgba([200, 20, 20, 255]))
            .save(path)
            .unwrap();
    }

    #[test]
    fn a_data_file_is_edited_kept_in_the_model_and_read_by_a_formula() {
        // ECM-025, ECM-026.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, l) = model(tmp.path());
        // In the Windows encoding, and in the folder of the preferences.
        let folder = tmp.path().join("data");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("c.csv"), b"Name;Town\nP1;K\xf6ln\n").unwrap();
        s.settings
            .set(
                cp::DATA_FOLDER_SETTING,
                Value::Text(folder.display().to_string()),
            )
            .unwrap();
        let id = s.new_config_source(l, "Customers", Kind::Csv).unwrap();
        draft(&mut s, id).texts.insert(cs::FILE_KEY, "c.csv".into());
        assert!(s.config_source_dirty(id));
        s.save_config_source(id).unwrap();
        assert!(!s.config_source_dirty(id));
        let e = s.look_at_config_source(id, "").unwrap_err();
        assert!(e.contains("encoding"), "{e}");
        draft(&mut s, id)
            .texts
            .insert(cs::ENCODING_KEY, "windows-1252".into());
        s.save_config_source(id).unwrap();
        let town = |s: &mut AppState| {
            s.look_at_config_source(id, "").unwrap();
            let t = s.workbench().unwrap().source_editors.looks[&id].1.clone();
            t.unwrap().rows[0][1].clone().unwrap()
        };
        assert_eq!(town(&mut s), "Köln");

        // In the model, the file outside is not needed.
        assert_eq!(s.internalize_resources(id).unwrap(), 1);
        std::fs::remove_file(folder.join("c.csv")).unwrap();
        assert_eq!(town(&mut s), "Köln");
        // Edited as a copy, which goes back into the model when it is taken over.
        s.edit_config_source_file(id, false).unwrap();
        assert!(s.launch.take().is_some());
        let copy = s.workbench().unwrap().source_editors.edited[&id].clone();
        std::fs::write(&copy, "Name;Town\nP1;Bonn\n").unwrap();
        assert_eq!(town(&mut s), "Köln", "not taken over yet");
        s.take_edited_config_file(id).unwrap();
        assert_eq!(town(&mut s), "Bonn");
        // And out again, but over no other file.
        let out = tmp.path().join("out");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("c.csv"), "other").unwrap();
        assert!(s.externalize_resources(id, &out).is_err());
        std::fs::remove_file(out.join("c.csv")).unwrap();
        assert_eq!(s.externalize_resources(id, &out).unwrap(), 1);
        assert_eq!(town(&mut s), "Bonn");
        assert!(out.join("c.csv").is_file());
    }

    #[test]
    fn a_password_is_stored_encrypted_and_queries_are_logged() {
        // ECM-025, ECA-025, ECA-062.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, l) = model(tmp.path());
        s.settings
            .set("user.configurator.pool_attempts", Value::Int(1))
            .unwrap();
        s.apply_settings();
        s.settings
            .set(cp::LOG_QUERIES_SETTING, Value::Bool(true))
            .unwrap();
        let id = s.new_config_source(l, "Parts", Kind::Postgres).unwrap();
        let d = draft(&mut s, id);
        d.texts.insert(
            cs::URL_KEY,
            "host=127.0.0.1 port=1 connect_timeout=1".into(),
        );
        d.texts.insert(cs::USER_KEY, "ada".into());
        d.password = Some("s3cret".into());
        s.save_config_source(id).unwrap();
        let doc = s.config_doc().unwrap();
        let stored = doc.get(id).unwrap().text(cs::PASSWORD_KEY).to_string();
        assert!(!stored.is_empty() && !stored.contains("s3cret"));
        let read = |s: &AppState| {
            cs::source(s.config_doc().unwrap(), id, &|n| s.config_env(n)).map(|x| x.password)
        };
        assert_eq!(read(&s).unwrap(), "s3cret");
        assert!(s.look_at_config_source(id, "SELECT 1").is_err());
        let log = std::fs::read_to_string(s.config_query_log()).unwrap();
        assert!(log.contains("L.Parts: SELECT 1 - ERROR"), "{log}");
        assert!(!log.contains("s3cret"));
        // A startup option wins; on another computer the password has to be entered again.
        s.startup
            .sources
            .insert("SEIZED_CONFIG_L_PARTS_PASSWORD".into(), "other".into());
        assert_eq!(read(&s).unwrap(), "other");
        s.startup.sources.clear();
        std::fs::write(s.config.root.join(KEY_FILE), "another key").unwrap();
        assert!(read(&s).unwrap_err().contains("another computer"));
    }

    #[test]
    fn images_and_registers_are_made_in_their_editors() {
        // ECM-027 AC: an extension overrides the register's image.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, l) = model(tmp.path());
        for n in ["a.png", "b.png"] {
            png(&tmp.path().join(n));
        }
        s.set_model_variable(crate::config_resource_ui::INTERNAL_VAR, "true")
            .unwrap();
        let image = |s: &mut AppState, n: &str| {
            let id = s.new_config_image(l, n).unwrap();
            draft(s, id)
                .texts
                .insert(cs::IMAGE_FILE_KEY, format!("{n}.png"));
            s.save_config_source(id).unwrap();
            id
        };
        let a = image(&mut s, "a");
        image(&mut s, "b");
        assert!(cr::internal(s.config_doc().unwrap(), a).is_some());
        std::fs::remove_file(tmp.path().join("a.png")).unwrap();
        s.new_config_class(l, "Motor", cc::MECHATRONIC).unwrap();
        let r = s.new_config_register(l, "Icons", None).unwrap();
        let row = |i: &str| ["L.Motor".to_string(), i.to_string(), String::new()];
        draft(&mut s, r).assignments = vec![row("L.none")];
        assert!(s.save_config_source(r).is_err());
        draft(&mut s, r).assignments = vec![row("L.a")];
        s.save_config_source(r).unwrap();
        let x = s.new_config_register(l, "More", Some("L.Icons")).unwrap();
        draft(&mut s, x).assignments = vec![row("L.b")];
        s.save_config_source(x).unwrap();
        // Renamed, an image keeps its places in the registers.
        draft(&mut s, a).name = "arrow".into();
        s.save_config_source(a).unwrap();
        let doc = s.config_doc().unwrap();
        let d = cs::draft(doc, r).unwrap();
        assert_eq!(d.assignments, [row("L.arrow")]);
        let motor = cc::class_named(doc, "L.Motor").unwrap();
        assert_eq!(
            cs::register_image(doc, r, l, motor),
            Some(("L.b".into(), "L.b".into()))
        );
        let spec = seized_core::config_form::image(doc, &Datum::Component(a)).unwrap();
        assert_eq!(spec.object, Some(a));

        // The pages: an image with its two looks, a register with its table, a data source.
        let data = s.new_config_source(l, "Data", Kind::Office).unwrap();
        for id in [a, r, x, data] {
            let mut h = egui_kittest::Harness::builder()
                .with_size([900.0, 600.0])
                .build_ui_state(|ui, s: &mut Checked| editor(s, ui, id), s);
            h.run();
            if id == a {
                h.get_by_role_and_label(egui::accesskit::Role::Image, "arrow");
                h.get_by_role_and_label(egui::accesskit::Role::Image, "arrow (Inactive)");
            } else if id == data {
                h.get_by_label("Java driver");
            } else {
                h.get_by_label("Add assignment").click();
                h.run();
                assert_eq!(draft(h.state_mut(), id).assignments.len(), 2);
            }
            s = std::mem::replace(h.state_mut(), test_state(&tmp.path().join("other")));
        }
        // ECA-025: the warning of the office suite's quick starter.
        std::fs::write(tmp.path().join("d.odb"), "x").unwrap();
        draft(&mut s, data)
            .texts
            .insert(cs::FILE_KEY, "d.odb".into());
        s.set_model_variable(crate::config_resource_ui::INTERNAL_VAR, "false")
            .unwrap();
        s.save_config_source(data).unwrap();
        s.edit_config_source_file(data, false).unwrap();
        assert!(s.launch.is_none());
        let mut h = egui_kittest::Harness::builder()
            .with_size([900.0, 600.0])
            .build_ui_state(|ui, s: &mut Checked| editor(s, ui, data), s);
        h.run();
        h.get_by_label("Open and do not warn again").click();
        h.run();
        assert!(h.state().launch.is_some());
        assert!(!h.state().settings.bool(cp::OFFICE_WARNING_SETTING));
    }

    #[test]
    fn a_folder_of_pictures_and_data_files_is_imported_at_once() {
        // ECM-009, ECM-026, ECM-027.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, l) = model(tmp.path());
        let dir = tmp.path().join("res/Icons");
        std::fs::create_dir_all(&dir).unwrap();
        png(&dir.join("motor.png"));
        std::fs::write(tmp.path().join("res/parts.csv"), "A\n1\n").unwrap();
        let rows = s.scan_resources(l, &tmp.path().join("res")).unwrap();
        s.set_model_variable(crate::config_resource_ui::INTERNAL_VAR, "true")
            .unwrap();
        assert_eq!(s.create_from_resources(l, &rows).unwrap(), 2);
        let doc = s.config_doc().unwrap();
        assert_eq!(names(doc, cs::IMAGE_CLASS), ["L.Icons.motor"]);
        assert_eq!(names(doc, cs::SOURCE_CLASS), ["L.parts"]);
        for c in [cs::IMAGE_CLASS, cs::SOURCE_CLASS] {
            let id = doc.of_class(c).next().unwrap().id;
            assert!(cr::internal(doc, id).is_some());
        }
        assert!(s.scan_resources(l, &tmp.path().join("res")).unwrap()[0].existing);
    }
}
