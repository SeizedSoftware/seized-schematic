//! Updating detailed planning and importing pre-planning data in the app (T7.31, ADR-0113;
//! spec PRE-024, PRE-027, PRE-037, API-054): the Update detailed planning dialog, the
//! import dialog with its field assignment and synchronisation, and their actions.

use eframe::egui;
use seized_core::action::{ActionContext, ActionDef, ActionError, ActionRegistry, Param};
use seized_core::numbering::{Schemes, read_schemes, write_schemes};
use seized_core::object::ObjectId;
use seized_core::planning_update as pu;
use seized_core::segment_import as si;
use seized_core::segments as sg;
use seized_core::sync::{Action, Status};
use seized_core::value::Value;
use seized_io::list_file::TableKind;

use crate::filter_ui::NavList;
use crate::i18n::I18n;
use crate::numbering_ui::{scheme_action, scheme_toolbar};
use crate::picker::FileKind;
use crate::state::AppState;

/// The separator of a text source (PRE-037): blank, tab or any other single character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Separator {
    Blank,
    Tab,
    Character,
}

/// A table of a workbook: what it is and its name.
type TableName = (TableKind, String);

/// Where the data comes from (PRE-037).
#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    /// A delimited text; a workbook otherwise.
    text: bool,
    pub file: String,
    /// The workbook's table; none: its first sheet.
    table: Option<TableName>,
    separator: Separator,
    character: String,
    /// The first row holds the column names; always so in a text.
    header: bool,
    /// The file's tables as last read: of a text, one without a name.
    read: Vec<(TableKind, String, Vec<Vec<String>>)>,
}

impl Source {
    fn new(file: &str) -> Source {
        Source {
            text: !is_workbook(file),
            file: file.to_string(),
            table: None,
            separator: Separator::Character,
            character: ";".into(),
            header: true,
            read: Vec::new(),
        }
    }

    fn read_file(&mut self) -> Result<(), String> {
        self.read.clear();
        let file = self.file.trim();
        if file.is_empty() {
            return Err("Choose the data source".into());
        }
        let bytes = std::fs::read(file).map_err(|e| format!("{file}: {e}"))?;
        self.read = if self.text {
            let sep = match self.separator {
                Separator::Blank => ' ',
                Separator::Tab => '\t',
                Separator::Character => self.character.chars().next().unwrap_or(';'),
            };
            let rows = si::read_text(&String::from_utf8_lossy(&bytes), sep);
            vec![(TableKind::Sheet, String::new(), rows)]
        } else {
            seized_io::list_file::read_xlsx_tables(&bytes)?
        };
        if self.chosen().is_none() {
            self.table = None;
        }
        Ok(())
    }

    fn chosen(&self) -> Option<&(TableKind, String, Vec<Vec<String>>)> {
        match &self.table {
            Some((k, n)) if !self.text => self.read.iter().find(|t| (&t.0, &t.1) == (k, n)),
            _ => self.read.first(),
        }
    }

    fn rows(&self) -> &[Vec<String>] {
        self.chosen().map_or(&[], |t| &t.2)
    }

    fn has_header(&self) -> bool {
        self.text || self.header
    }

    /// The external fields found.
    fn fields(&self) -> Vec<String> {
        si::field_names(self.rows(), self.has_header())
    }
}

fn is_workbook(file: &str) -> bool {
    std::path::Path::new(file.trim())
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("xlsx") || e.eq_ignore_ascii_case("xlsm"))
}

/// The field assignment window over the import dialog (PRE-037): the schemes as edited.
#[derive(Debug, Clone, PartialEq)]
pub struct Assignment {
    schemes: Schemes<si::Scheme>,
    scheme: Option<String>,
    fields: Vec<si::Field>,
    selected: Option<usize>,
    name: String,
    description: String,
    error: Option<String>,
}

/// The Synchronize window (PRE-037).
#[derive(Debug, Clone, PartialEq)]
pub struct Synchronisation {
    pub rows: Vec<si::Row>,
    /// The properties the scheme maps, in its order.
    properties: Vec<String>,
    status: Option<Status>,
    error: Option<String>,
}

/// The import dialog (PRE-037).
#[derive(Debug, Clone, PartialEq)]
pub struct ImportDialog {
    pub target: ObjectId,
    pub source: Source,
    pub scheme: Option<String>,
    pub options: si::Options,
    pub skip_errors: bool,
    pub assignment: Option<Assignment>,
    pub synchronisation: Option<Synchronisation>,
    error: Option<String>,
}

fn valid_scheme(s: &si::Scheme) -> Result<(), String> {
    s.problem().map_or(Ok(()), Err)
}

impl AppState {
    /// The table of `file` (MFG-034): a spreadsheet's first sheet, or a delimited text.
    pub(crate) fn import_table(
        &self,
        file: &str,
        separator: &str,
    ) -> Result<Vec<Vec<String>>, String> {
        let path = std::path::Path::new(file.trim());
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        if is_workbook(file) {
            return seized_io::list_file::read_xlsx(&bytes);
        }
        let sep = match separator {
            "" | "tab" | "\\t" => '\t',
            "blank" | " " => ' ',
            s => s.chars().next().unwrap_or('\t'),
        };
        Ok(si::read_text(&String::from_utf8_lossy(&bytes), sep))
    }

    fn import_schemes(&self) -> Schemes<si::Scheme> {
        read_schemes(&self.settings.text(si::SCHEMES_SETTING))
    }

    /// PRE-037: the synchronisation of source `d` with the project by `scheme`.
    fn synchronise_import(
        &self,
        d: &ImportDialog,
        scheme: &si::Scheme,
    ) -> Result<Synchronisation, String> {
        valid_scheme(scheme)?;
        let records = si::records(d.source.rows(), d.source.has_header(), scheme);
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut properties: Vec<String> = Vec::new();
        for f in scheme.fields.iter().filter(|f| !f.property.is_empty()) {
            if !properties.contains(&f.property) {
                properties.push(f.property.clone());
            }
        }
        Ok(Synchronisation {
            rows: si::compare(doc, d.target, &records, &d.options, &self.display_format()),
            properties,
            status: None,
            error: None,
        })
    }

    /// PRE-037: the actions of `rows` applied, whatever the filter shows: how many, and what
    /// failed.
    fn apply_import(
        &mut self,
        d: &ImportDialog,
        rows: &[si::Row],
    ) -> Result<(usize, Vec<String>), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let (changes, failed) = si::apply(
            doc,
            d.target,
            rows,
            d.skip_errors,
            d.options.update_from_templates,
            &self.lang,
        )?;
        self.segment_system_step("Import pre-planning data", changes)?;
        let n = rows.iter().filter(|r| r.action != Action::None).count();
        Ok((n - failed.len(), failed))
    }

    /// The import dialog below segment `target`, with the scheme last used.
    pub fn open_import(&mut self, target: ObjectId) {
        let schemes = self.import_schemes();
        let last = self.settings.text(si::CURRENT_SETTING).to_string();
        let scheme = Some(last).filter(|l| schemes.contains_key(l));
        self.segment_import = Some(ImportDialog {
            target: self.structure_at(target),
            source: Source {
                text: false,
                ..Source::new("")
            },
            scheme: scheme.or_else(|| schemes.into_keys().next()),
            options: si::Options::default(),
            skip_errors: true,
            assignment: None,
            synchronisation: None,
            error: None,
        });
    }

    /// The structure segment at or above `segment`; the project when there is none.
    fn structure_at(&self, segment: ObjectId) -> ObjectId {
        let (Some(s), Some(p)) = (self.session(), self.project.as_ref()) else {
            return segment;
        };
        let mut at = s.doc.get(segment);
        while let Some(o) = at {
            if sg::basic_of(&s.doc, o) == Some(sg::Basic::StructureSegment) {
                return o.id;
            }
            at = o.parent.and_then(|p| s.doc.get(p));
        }
        p.root
    }

    /// The project and its structure segments by full designation (PRE-037).
    fn import_targets(&self) -> Vec<(ObjectId, String)> {
        let (Some(s), Some(p)) = (self.session(), self.project.as_ref()) else {
            return Vec::new();
        };
        let mut out: Vec<(ObjectId, String)> = s
            .doc
            .of_class(sg::CLASS)
            .filter(|o| sg::basic_of(&s.doc, o) == Some(sg::Basic::StructureSegment))
            .map(|o| (o.id, sg::full_designation(&s.doc, o)))
            .collect();
        out.sort_by(|a, b| a.1.cmp(&b.1));
        out.insert(0, (p.root, self.i18n.tr("Project").to_string()));
        out
    }

    /// Stores the schemes of `a`, and chooses the one shown there.
    fn keep_import_schemes(
        &mut self,
        chosen: &mut Option<String>,
        mut a: Assignment,
    ) -> Result<(), String> {
        if let Some(s) = a.scheme.as_ref().and_then(|n| a.schemes.get_mut(n)) {
            s.value.fields = a.fields;
        }
        *chosen = a.scheme;
        let text = write_schemes(&a.schemes);
        self.set_setting(si::SCHEMES_SETTING, Value::Text(text))
    }

    fn pre_planning_import_action(&mut self, c: &mut ActionContext) -> Result<(), ActionError> {
        let fail = ActionError::Failed;
        let flag = |c: &ActionContext, k: &str, d: &str| c.get(k).unwrap_or(d) == "1";
        let schemes = self.import_schemes();
        let name = c.get("SCHEME").unwrap_or("").to_string();
        let scheme = schemes.get(&name).map(|s| s.value.clone()).ok_or_else(|| {
            ActionError::InvalidArgument(format!("No field assignment scheme {name}"))
        })?;
        let target = {
            let doc = &self
                .session()
                .ok_or_else(|| fail("no project is open".into()))?
                .doc;
            let full = c.get("TARGET").unwrap_or("").trim().to_string();
            if full.is_empty() {
                self.project
                    .as_ref()
                    .map(|p| p.root)
                    .ok_or_else(|| fail("no project".into()))?
            } else {
                doc.of_class(seized_core::segments::CLASS)
                    .find(|o| seized_core::segments::full_designation(doc, o) == full)
                    .map(|o| o.id)
                    .ok_or_else(|| ActionError::InvalidArgument(format!("No segment {full}")))?
            }
        };
        let mut source = Source::new(c.get("FILE").unwrap_or(""));
        source.header = flag(c, "HEADER", "0");
        (source.separator, source.character) = match c.get("DELIMITER").unwrap_or(";") {
            "" | "tab" | "\\t" => (Separator::Tab, String::new()),
            "blank" | " " => (Separator::Blank, String::new()),
            d => (Separator::Character, d.to_string()),
        };
        source.read_file().map_err(fail)?;
        let table = c.get("TABLE").unwrap_or("").trim().to_string();
        if !table.is_empty() && !source.text {
            let mut named = source.read.iter().filter(|t| t.1 == table);
            let filtered = flag(c, "FILTERED", "0");
            let found = named.find(|t| (t.0 == TableKind::Filter) == filtered);
            let (kind, name, _) =
                found.ok_or_else(|| ActionError::InvalidArgument(format!("No table {table}")))?;
            source.table = Some((*kind, name.clone()));
        }
        let d = ImportDialog {
            target,
            source,
            scheme: Some(name),
            options: si::Options {
                overwrite: flag(c, "OVERWRITE", "1"),
                update_only: flag(c, "UPDATEONLY", "0"),
                delete_missing: false,
                update_from_templates: flag(c, "UPDATETEMPLATES", "0"),
            },
            skip_errors: flag(c, "SKIPERRORS", "1"),
            assignment: None,
            synchronisation: None,
            error: None,
        };
        let sync = self.synchronise_import(&d, &scheme).map_err(fail)?;
        let (n, _) = self.apply_import(&d, &sync.rows).map_err(fail)?;
        c.set(seized_core::action::RESULT, n.to_string());
        Ok(())
    }

    fn detail_update_action(&mut self, c: &mut ActionContext) -> Result<(), ActionError> {
        let flag = |k: &str| c.get(k).unwrap_or("0") == "1";
        let o = pu::Options {
            place_macros: flag("PLACEMACROS"),
            device_tags: flag("DEVICETAGS"),
            placeholders: flag("PLACEHOLDERS"),
            piping: flag("PIPING"),
            parts: flag("PARTS"),
            ..Default::default()
        };
        let roots: Vec<ObjectId> = self
            .session()
            .map(|s| {
                let root = self.project.as_ref().map(|p| p.root);
                s.doc
                    .of_class(seized_core::segments::CLASS)
                    .filter(|o| o.parent == root)
                    .map(|o| o.id)
                    .collect()
            })
            .unwrap_or_default();
        let n = self
            .update_detailed_planning(&roots, &o)
            .map_err(ActionError::Failed)?;
        c.set(seized_core::action::RESULT, n.to_string());
        Ok(())
    }
}

pub(crate) fn status_name(s: Status) -> &'static str {
    match s {
        Status::New => "New",
        Status::Identical => "Identical",
        Status::Changed => "Changed",
        Status::Invalid => "Invalid",
        Status::Deleted => "Deleted",
    }
}

pub(crate) fn action_name(a: Action) -> &'static str {
    match a {
        Action::None => "None",
        Action::Import => "Import",
        Action::Change => "Change",
        Action::Delete => "Delete",
    }
}

/// A table of a workbook as the dialog lists it.
fn table_title(i: &I18n, kind: TableKind, name: &str) -> String {
    match kind {
        TableKind::Sheet => name.to_string(),
        TableKind::Range => format!("{name} ({})", i.tr("Named range")),
        TableKind::Filter => format!("{name} ({})", i.tr("Filtered rows")),
    }
}

/// The import's windows (PRE-037): the dialog, and over it the field assignment or the
/// synchronisation.
pub fn windows(state: &mut AppState, ctx: &egui::Context) {
    let i = state.i18n.clone();
    let Some(mut d) = state.segment_import.take() else {
        return;
    };
    let mut open = true;
    if let Some(mut a) = d.assignment.take() {
        match assignment_window(state, ctx, &i, &d.source.fields(), &mut a) {
            Some(true) => {
                d.error = state.keep_import_schemes(&mut d.scheme, a).err();
            }
            Some(false) => {}
            None => d.assignment = Some(a),
        }
    } else if let Some(mut s) = d.synchronisation.take() {
        match synchronise_window(state, ctx, &i, &mut s) {
            Some(true) => match state.apply_import(&d, &s.rows) {
                Ok((n, failed)) => {
                    state.status = format!("{} {n}", i.tr("Rows applied:"));
                    if !failed.is_empty() {
                        let failed = failed.join("; ");
                        state.status += &format!(". {} {failed}", i.tr("Not imported:"));
                    }
                    open = false;
                }
                Err(e) => {
                    s.error = Some(e);
                    d.synchronisation = Some(s);
                }
            },
            Some(false) => {}
            None => d.synchronisation = Some(s),
        }
    } else {
        open = import_window(state, ctx, &i, &mut d);
    }
    if open {
        state.segment_import = Some(d);
    }
}

/// The dialog itself; false when it closes.
fn import_window(
    state: &mut AppState,
    ctx: &egui::Context,
    i: &I18n,
    d: &mut ImportDialog,
) -> bool {
    let schemes = state.import_schemes();
    let targets = state.import_targets();
    let (mut edit, mut ok, mut cancel, mut reread) = (false, false, false, false);
    egui::Window::new(i.tr("Import pre-planning data"))
        .collapsible(false)
        .resizable(false)
        .default_width(560.0)
        .show(ctx, |ui| {
            egui::Grid::new("pp_import").num_columns(2).show(ui, |ui| {
                reread = source_rows(state, ui, i, &mut d.source);
                let l = ui.label(i.tr("Target segment"));
                let shown = targets.iter().find(|(id, _)| *id == d.target);
                egui::ComboBox::from_id_salt("pp_target")
                    .width(300.0)
                    .selected_text(shown.map_or("", |(_, n)| n))
                    .show_ui(ui, |ui| {
                        for (id, n) in &targets {
                            ui.selectable_value(&mut d.target, *id, n);
                        }
                    })
                    .response
                    .labelled_by(l.id);
                ui.end_row();
                let l = ui.label(i.tr("Field assignment"));
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt("pp_scheme")
                        .width(240.0)
                        .selected_text(d.scheme.as_deref().unwrap_or(i.tr("(none)")))
                        .show_ui(ui, |ui| {
                            for (n, s) in &schemes {
                                ui.selectable_value(&mut d.scheme, Some(n.clone()), n)
                                    .on_hover_text(&s.description);
                            }
                        })
                        .response
                        .labelled_by(l.id);
                    edit = ui.button(i.tr("Edit…")).clicked();
                });
                ui.end_row();
            });
            ui.separator();
            ui.checkbox(&mut d.skip_errors, i.tr("Ignore errors"));
            let o = &mut d.options;
            for (value, name) in [
                (&mut o.overwrite, "Overwrite existing planning objects"),
                (
                    &mut o.update_only,
                    "Do not generate new structure segments and planning objects",
                ),
                (&mut o.delete_missing, "Delete missing objects at re-import"),
                (
                    &mut o.update_from_templates,
                    "Update segments from segment templates after import",
                ),
            ] {
                ui.checkbox(value, i.tr(name));
            }
            if let Some(e) = &d.error {
                ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
            }
            ui.separator();
            ui.horizontal(|ui| {
                let ready = d.scheme.is_some() && !d.source.read.is_empty();
                ok = ui
                    .add_enabled(ready, egui::Button::new(i.tr("Synchronize…")))
                    .clicked();
                cancel = ui.button(i.tr("Cancel")).clicked();
            });
        });
    if reread {
        d.error = match d.source.file.trim() {
            "" => None,
            _ => d.source.read_file().err(),
        };
    }
    if edit {
        d.assignment = Some(Assignment {
            fields: scheme_of(&schemes, d.scheme.as_deref()).fields,
            schemes: schemes.clone(),
            scheme: d.scheme.clone(),
            selected: None,
            name: String::new(),
            description: String::new(),
            error: None,
        });
    }
    if ok {
        // The file may have changed since it was chosen.
        let result = d
            .source
            .read_file()
            .and_then(|()| state.synchronise_import(d, &scheme_of(&schemes, d.scheme.as_deref())));
        match result {
            Ok(s) => (d.synchronisation, d.error) = (Some(s), None),
            Err(e) => d.error = Some(e),
        }
        let used = d.scheme.clone().unwrap_or_default();
        if let Err(e) = state.set_setting(si::CURRENT_SETTING, Value::Text(used)) {
            state.status = e;
        }
    }
    !cancel
}

fn scheme_of(schemes: &Schemes<si::Scheme>, name: Option<&str>) -> si::Scheme {
    let found = name.and_then(|n| schemes.get(n));
    found.map(|s| s.value.clone()).unwrap_or_default()
}

/// The data source's rows of the dialog; true when the file must be read again.
fn source_rows(state: &AppState, ui: &mut egui::Ui, i: &I18n, s: &mut Source) -> bool {
    let before = (s.text, s.file.clone(), s.separator, s.character.clone());
    ui.label(i.tr("Data source type"));
    ui.horizontal(|ui| {
        ui.radio_value(&mut s.text, false, i.tr("Excel"));
        ui.radio_value(&mut s.text, true, i.tr("Text file"));
    });
    ui.end_row();
    let l = ui.label(i.tr("Data source"));
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut s.file).desired_width(300.0))
            .labelled_by(l.id);
        let b = ui.button("…");
        if crate::widgets::name_control(b, i.tr("Choose the data source")).clicked() {
            let kind = if s.text {
                FileKind::TextTable
            } else {
                FileKind::Workbook
            };
            let old = std::path::Path::new(&s.file).parent();
            let at = old.filter(|p| p.is_dir()).unwrap_or(&state.projects_dir);
            if let Some(p) = state.picker.open_file(at, kind) {
                s.file = p.display().to_string();
            }
        }
    });
    ui.end_row();
    if s.text {
        ui.label(i.tr("Separator"));
        ui.horizontal(|ui| {
            for (v, n) in [
                (Separator::Blank, "Blank"),
                (Separator::Tab, "Tab"),
                (Separator::Character, "Other character"),
            ] {
                ui.radio_value(&mut s.separator, v, i.tr(n));
            }
            let field = egui::TextEdit::singleline(&mut s.character)
                .char_limit(1)
                .desired_width(24.0);
            let on = s.separator == Separator::Character;
            let r = ui.add_enabled(on, field);
            crate::widgets::name_control(r, i.tr("Separator"));
        });
    } else {
        let l = ui.label(i.tr("Table"));
        let shown = s.chosen().map(|t| table_title(i, t.0, &t.1));
        let mut table = s.table.clone();
        egui::ComboBox::from_id_salt("pp_table")
            .width(300.0)
            .selected_text(shown.unwrap_or_default())
            .show_ui(ui, |ui| {
                for (k, n, _) in &s.read {
                    let title = table_title(i, *k, n);
                    ui.selectable_value(&mut table, Some((*k, n.clone())), title);
                }
            })
            .response
            .labelled_by(l.id);
        s.table = table;
    }
    ui.end_row();
    ui.label("");
    let mut header = s.has_header();
    ui.add_enabled(
        !s.text,
        egui::Checkbox::new(&mut header, i.tr("Column names in header row")),
    );
    if !s.text {
        s.header = header;
    }
    ui.end_row();
    before != (s.text, s.file.clone(), s.separator, s.character.clone())
}

/// The Field assignment window; `Some(true)` on OK, `Some(false)` on Cancel.
fn assignment_window(
    state: &mut AppState,
    ctx: &egui::Context,
    i: &I18n,
    found: &[String],
    a: &mut Assignment,
) -> Option<bool> {
    let mut answer = None;
    egui::Window::new(i.tr("Field assignment"))
        .collapsible(false)
        .default_size([900.0, 460.0])
        .show(ctx, |ui| {
            let names: Vec<String> = a.schemes.keys().cloned().collect();
            if let Some(ask) = scheme_toolbar(
                ui,
                state,
                i,
                "pp_schemes",
                &names,
                a.scheme.as_deref(),
                &mut a.name,
                &mut a.description,
                true,
                &[],
            ) {
                let current = si::Scheme {
                    fields: a.fields.clone(),
                };
                match scheme_action(
                    state,
                    ask,
                    &mut a.schemes,
                    &mut a.scheme,
                    &mut a.name,
                    &mut a.description,
                    &current,
                    valid_scheme,
                ) {
                    Ok(Some(s)) => (a.fields, a.selected, a.error) = (s.fields, None, None),
                    Ok(None) => a.error = None,
                    Err(e) => a.error = Some(e),
                }
            }
            if let Some(s) = a.scheme.as_ref().and_then(|n| a.schemes.get_mut(n)) {
                ui.horizontal(|ui| {
                    let l = ui.label(i.tr("Description of the scheme"));
                    ui.add(egui::TextEdit::singleline(&mut s.description).desired_width(400.0))
                        .labelled_by(l.id);
                });
            }
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button(i.tr("New")).clicked() {
                    let last = a.fields.last().cloned();
                    a.fields.push(si::Field {
                        level: last.as_ref().map_or(1, |f| f.level),
                        definition: last.map(|f| f.definition).unwrap_or_default(),
                        ..Default::default()
                    });
                    a.selected = Some(a.fields.len() - 1);
                }
                let on = a.selected.filter(|k| *k < a.fields.len());
                let delete = ui.add_enabled(on.is_some(), egui::Button::new(i.tr("Delete")));
                if let Some(k) = on.filter(|_| delete.clicked()) {
                    a.fields.remove(k);
                    a.selected = None;
                }
            });
            let choices = Choices::of(state, i);
            egui::ScrollArea::both()
                .max_height(260.0)
                .min_scrolled_height(260.0)
                .auto_shrink(false)
                .show(ui, |ui| {
                    egui::Grid::new("pp_fields").striped(true).show(ui, |ui| {
                        for h in [
                            "Status",
                            "External field",
                            "Level",
                            "Segment definition",
                            "Property",
                            "Identifying",
                            "Filter",
                        ] {
                            ui.strong(i.tr(h));
                        }
                        ui.end_row();
                        for (k, f) in a.fields.iter_mut().enumerate() {
                            field_row(ui, i, found, &choices, k, f, &mut a.selected);
                            ui.end_row();
                        }
                    });
                });
            if let Some(e) = &a.error {
                ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
            }
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button(i.tr("OK")).clicked() {
                    let fields = a.fields.clone();
                    let chosen = a.scheme.is_some() || fields.is_empty();
                    let scheme = si::Scheme { fields };
                    a.error = match scheme.problem() {
                        _ if !chosen => Some("Name the scheme and choose New scheme".into()),
                        Some(e) if a.scheme.is_some() => Some(e),
                        _ => None,
                    };
                    answer = a.error.is_none().then_some(true);
                }
                if ui.button(i.tr("Cancel")).clicked() {
                    answer = Some(false);
                }
            });
        });
    answer
}

/// What the field assignment offers, with the names shown.
struct Choices {
    definitions: Vec<(String, String)>,
    properties: Vec<(String, String)>,
}

impl Choices {
    fn of(state: &AppState, i: &I18n) -> Choices {
        let mut out = Choices {
            definitions: Vec::new(),
            properties: Vec::new(),
        };
        let Some(s) = state.session() else { return out };
        for d in sg::definitions(&s.doc) {
            let name = d.text(sg::NAME_KEY).to_string();
            let title = state.definition_title(&name);
            out.definitions.push((name, title));
        }
        out.properties = s
            .registry
            .listed(sg::CLASS)
            .filter(|p| !p.read_only || p.key == seized_core::segment_template::SEGMENT_KEY)
            .map(|p| (p.key.clone(), i.tr(&p.name).to_string()))
            .collect();
        out.properties
            .push((si::OBJECT_ID.into(), i.tr("Object ID").to_string()));
        out.properties.sort_by(|a, b| a.1.cmp(&b.1));
        out
    }
}

/// The name `key` is shown by among `choices`.
fn shown<'a>(choices: &'a [(String, String)], key: &'a str) -> &'a str {
    let found = choices.iter().find(|(k, _)| k == key);
    found.map_or(key, |(_, n)| n)
}

/// Row `k` of the field assignment.
fn field_row(
    ui: &mut egui::Ui,
    i: &I18n,
    found: &[String],
    choices: &Choices,
    k: usize,
    f: &mut si::Field,
    selected: &mut Option<usize>,
) {
    use crate::widgets::name_control;
    let name = |title: &str| format!("{} {}", i.tr(title), k + 1);
    let (color, tip) = if found.iter().any(|n| n == f.external.trim()) {
        (egui::Color32::from_rgb(60, 170, 80), "Found in the source")
    } else {
        (
            egui::Color32::from_rgb(225, 180, 30),
            "Not in the source: the row is ignored",
        )
    };
    let dot = ui.selectable_label(*selected == Some(k), egui::RichText::new("⏺").color(color));
    if name_control(dot, &format!("{}: {}", name("Status"), i.tr(tip))).clicked() {
        *selected = Some(k);
    }
    ui.horizontal(|ui| {
        let r = ui.add(egui::TextEdit::singleline(&mut f.external).desired_width(110.0));
        name_control(r, &name("External field"));
        let menu = ui.menu_button("⏷", |ui| {
            for n in found {
                if ui.button(n).clicked() {
                    f.external = n.clone();
                    ui.close();
                }
            }
        });
        name_control(menu.response, &name("Choose the external field"));
    });
    let r = ui.add(egui::DragValue::new(&mut f.level).range(0..=20));
    name_control(r, &name("Level"));
    let combo = |ui: &mut egui::Ui, title: &str, value: &mut String, list: &[(String, String)]| {
        let r = egui::ComboBox::from_id_salt((title, k))
            .width(180.0)
            .height(320.0)
            .selected_text(shown(list, value))
            .show_ui(ui, |ui| {
                ui.selectable_value(value, String::new(), "");
                for (key, n) in list {
                    ui.selectable_value(value, key.clone(), n);
                }
            });
        name_control(r.response, &name(title));
    };
    combo(
        ui,
        "Segment definition",
        &mut f.definition,
        &choices.definitions,
    );
    combo(ui, "Property", &mut f.property, &choices.properties);
    let r = ui.checkbox(&mut f.identifying, "");
    name_control(r, &name("Identifying"));
    let r = ui.add(
        egui::TextEdit::singleline(&mut f.filter)
            .desired_width(120.0)
            .min_size(egui::vec2(120.0, 0.0)),
    );
    name_control(r, &name("Filter")).on_hover_text(i.tr("A value, or a comparison such as > 100"));
}

/// The Synchronize window; `Some(true)` on OK, `Some(false)` on Cancel.
fn synchronise_window(
    state: &mut AppState,
    ctx: &egui::Context,
    i: &I18n,
    s: &mut Synchronisation,
) -> Option<bool> {
    let mut answer = None;
    let choices = Choices::of(state, i);
    egui::Window::new(i.tr("Synchronize pre-planning data"))
        .collapsible(false)
        .default_size([900.0, 500.0])
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                crate::filter_ui::nav_selector(state, ui, NavList::Segments);
                let l = ui.label(i.tr("Status"));
                let all = i.tr("All");
                egui::ComboBox::from_id_salt("pp_status")
                    .selected_text(s.status.map_or(all, |x| i.tr(status_name(x))))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut s.status, None, all);
                        for x in [
                            Status::Changed,
                            Status::Deleted,
                            Status::Identical,
                            Status::New,
                        ] {
                            ui.selectable_value(&mut s.status, Some(x), i.tr(status_name(x)));
                        }
                    })
                    .response
                    .labelled_by(l.id);
            });
            ui.label(
                i.tr("Filters do not limit the import: every row is applied with its action."),
            );
            let (status, properties) = (s.status, &s.properties);
            egui::ScrollArea::both()
                .max_height(360.0)
                .min_scrolled_height(360.0)
                .auto_shrink(false)
                .show(ui, |ui| {
                    egui::Grid::new("pp_sync").striped(true).show(ui, |ui| {
                        for h in ["Row", "Status", "Action"] {
                            ui.strong(i.tr(h));
                        }
                        for p in properties {
                            ui.strong(shown(&choices.properties, p));
                        }
                        ui.strong(i.tr("Segment definition"));
                        ui.strong(i.tr("Full designation"));
                        ui.end_row();
                        for (k, r) in s.rows.iter_mut().enumerate() {
                            if status.is_some_and(|x| x != r.status) || !passes(state, r) {
                                continue;
                            }
                            sync_row(state, ui, i, properties, k, r);
                            ui.end_row();
                        }
                    });
                });
            if let Some(e) = &s.error {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            ui.separator();
            ui.horizontal(|ui| {
                let ok = ui.add_enabled(state.can_edit(), egui::Button::new(i.tr("OK")));
                if ok.clicked() {
                    answer = Some(true);
                }
                if ui.button(i.tr("Cancel")).clicked() {
                    answer = Some(false);
                }
            });
        });
    answer
}

/// Whether the navigator's filter shows row `r`: the project's segment, or the new one with
/// the source's data.
fn passes(state: &AppState, r: &si::Row) -> bool {
    let Some(s) = state.session() else {
        return true;
    };
    if let Some(o) = r.project.and_then(|id| s.doc.get(id)) {
        return state.segment_passes(o);
    }
    let mut o = seized_core::object::Object::new(sg::CLASS);
    let given = r.part.iter().flat_map(|p| &p.props);
    let definition = (sg::DEFINITION_KEY.to_string(), r.definition.clone());
    for (k, v) in given.chain([&definition]) {
        let def = s.registry.get(sg::CLASS, k);
        let value = def.and_then(|d| seized_core::props::parse_value(d, v, None, &state.lang).ok());
        if let Some(v) = value.flatten() {
            o.props.insert_raw(k, 0, v);
        }
    }
    state.segment_passes(&o)
}

/// Row `k` of the synchronisation: a cell that differs is grey and tells the project's
/// value.
fn sync_row(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    properties: &[String],
    k: usize,
    r: &mut si::Row,
) {
    ui.label(r.line.map(|l| l.to_string()).unwrap_or_default());
    ui.label(i.tr(status_name(r.status)));
    let choices = r.status.actions(false);
    let combo = egui::ComboBox::from_id_salt(("pp_action", k))
        .selected_text(i.tr(action_name(r.action)))
        .show_ui(ui, |ui| {
            for a in choices {
                ui.selectable_value(&mut r.action, a, i.tr(action_name(a)));
            }
        });
    crate::widgets::name_control(combo.response, &format!("{} {}", i.tr("Action"), k + 1));
    let project = r.project.and_then(|id| state.session()?.doc.get(id));
    for p in properties {
        let given = r
            .part
            .as_ref()
            .and_then(|x| x.props.iter().find(|(key, _)| key == p));
        let Some((_, text)) = given else {
            // What the source says nothing about: of a missing segment, the project's value.
            let mine = project.filter(|_| r.part.is_none()).and_then(|o| o.get(p));
            ui.weak(
                mine.map(|v| v.display(&state.display_format()))
                    .unwrap_or_default(),
            );
            continue;
        };
        match r.changed.iter().find(|(key, _)| key == p) {
            Some((_, mine)) => {
                let cell = egui::RichText::new(if text.is_empty() { " " } else { text })
                    .background_color(egui::Color32::from_gray(90))
                    .color(egui::Color32::WHITE);
                ui.label(cell)
                    .on_hover_text(format!("{}: {mine}", i.tr("In the project")));
            }
            None => {
                ui.label(text);
            }
        }
    }
    ui.label(state.definition_title(&r.definition));
    ui.label(&r.name);
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    const IMPORT: &[Param] = &[
        Param::optional("PROJECTNAME", "The project; the open one when empty", ""),
        Param::required("FILE", "The data source"),
        Param::required("SCHEME", "The field assignment scheme"),
        Param::optional(
            "TABLE",
            "The sheet or named range of a workbook; empty: its first sheet",
            "",
        ),
        Param::optional(
            "FILTERED",
            "1: only the rows the filter of sheet TABLE shows",
            "0",
        ),
        Param::optional("DELIMITER", "The separator of a text source", ";"),
        Param::optional(
            "HEADER",
            "1: the first row of a workbook's table holds the column names; a text's always does",
            "0",
        ),
        Param::optional(
            "TARGET",
            "The target segment's full designation; empty: the project",
            "",
        ),
        Param::optional("SKIPERRORS", "1: rows that fail are skipped", "1"),
        Param::optional(
            "OVERWRITE",
            "1: existing planning objects of the same name are overwritten",
            "1",
        ),
        Param::optional(
            "UPDATEONLY",
            "1: only existing structure segments and planning objects are updated",
            "0",
        ),
        Param::optional(
            "UPDATETEMPLATES",
            "1: segments with a segment template are updated from it afterwards",
            "0",
        ),
    ];
    r.register(
        ActionDef::new(
            "ImportPrePlanningData",
            "Import pre-planning data",
            "Import segments from a spreadsheet or text file with a field assignment scheme",
        )
        .params(IMPORT)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.pre_planning_import_action(c),
    );
    const UPDATE: &[Param] = &[
        Param::optional("PROJECTNAME", "The project; the open one when empty", ""),
        Param::optional(
            "PLACEMACROS",
            "1: place the planning objects' macros again",
            "0",
        ),
        Param::optional(
            "DEVICETAGS",
            "1: write structure identifiers and DTs into functions",
            "0",
        ),
        Param::optional("PLACEHOLDERS", "1: update placeholder value sets", "0"),
        Param::optional(
            "PIPING",
            "1: write pipe class and substance to pipings",
            "0",
        ),
        Param::optional(
            "PARTS",
            "1: synchronise the segments' parts to their main functions",
            "0",
        ),
    ];
    r.register(
        ActionDef::new(
            "UpdateDetailEngineering",
            "Update detailed planning",
            "Transfer changed pre-planning data to the linked functions of every segment",
        )
        .params(UPDATE)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.detail_update_action(c),
    );
}
