//! Importing device and wiring lists in the application (T8.13, ADR-0130, ADR-0247; spec
//! MFG-034, MFG-035): the Import device data and Import connection data dialogs with their
//! field assignment and synchronisation, and the scripting actions.

use eframe::egui;
use seized_core::action::{ActionContext, ActionDef, ActionError, ActionRegistry, Param};
use seized_core::harness_exchange::Row;
use seized_core::list_import::{self as li, Field, Kind, Layout, Read, Scheme, Sides};
use seized_core::numbering::{Schemes, read_schemes, write_schemes};
use seized_core::object::Object;
use seized_core::sync::{Action, Status};
use seized_core::value::Value;

use crate::data_source_ui::{Form, Source, source_rows};
use crate::filter_ui::NavList;
use crate::i18n::I18n;
use crate::numbering_ui::{scheme_action, scheme_toolbar};
use crate::parts_editor::PartsEditor;
use crate::preplanning_import_ui::{action_name, status_name};
use crate::state::AppState;
use crate::widgets::name_control;

/// The scheme every project has.
const DEFAULT: &str = "Default";

/// The Import device data / Import connection data dialog (MFG-035), with the window open
/// over it.
#[derive(Debug, Clone, PartialEq)]
pub struct ListImportDialog {
    pub kind: Kind,
    pub source: Source,
    pub layout: Layout,
    pub scheme: String,
    /// What the list calls the sides of a terminal.
    pub sides: Sides,
    pub assignment: Option<Assignment>,
    pub synchronisation: Option<Synchronisation>,
    pub error: Option<String>,
}

impl ListImportDialog {
    fn new(kind: Kind, file: &str) -> ListImportDialog {
        ListImportDialog {
            kind,
            source: Source::new(file),
            layout: Layout::NAMED,
            scheme: DEFAULT.into(),
            sides: Sides::default(),
            assignment: None,
            synchronisation: None,
            error: None,
        }
    }
}

/// The field assignment window (MFG-034): the schemes as edited.
#[derive(Debug, Clone, PartialEq)]
pub struct Assignment {
    schemes: Schemes<Scheme>,
    scheme: Option<String>,
    fields: Vec<Field>,
    selected: Option<usize>,
    name: String,
    description: String,
    error: Option<String>,
}

/// The Synchronize window (MFG-035).
#[derive(Debug, Clone, PartialEq)]
pub struct Synchronisation {
    pub read: Read,
    pub rows: Vec<Row>,
    /// The properties the list gives, shown until the user configures other columns.
    properties: Vec<String>,
    pub status: Option<Status>,
    /// The part chooser, and the row it is for.
    pub chooser: Option<(usize, Box<PartsEditor>)>,
    error: Option<String>,
}

fn valid_scheme(s: &Scheme) -> Result<(), String> {
    let mut seen = std::collections::BTreeSet::new();
    let twice = s
        .fields
        .iter()
        .find(|f| !f.property.is_empty() && !seen.insert(&f.property));
    match twice {
        Some(f) => Err(format!(
            "Two fields are assigned to the same property: {}",
            f.external
        )),
        None => Ok(()),
    }
}

impl AppState {
    /// The field assignment schemes of `kind`, "Default" predefined (MFG-034).
    pub fn list_import_schemes(&self, kind: Kind) -> Schemes<Scheme> {
        let mut all: Schemes<Scheme> = read_schemes(&self.settings.text(kind.setting()));
        all.entry(DEFAULT.into())
            .or_insert_with(|| seized_core::numbering::Scheme {
                description: String::new(),
                value: li::default_scheme(kind),
            });
        all
    }

    fn list_import_scheme(&self, kind: Kind, name: &str) -> Result<Scheme, String> {
        let found = self.list_import_schemes(kind).remove(name);
        found
            .map(|s| s.value)
            .ok_or_else(|| format!("No field assignment scheme {name}"))
    }

    /// Opens the import dialog of `kind` with the "Default" scheme.
    pub fn open_list_import(&mut self, kind: Kind) {
        let mut d = ListImportDialog::new(kind, "");
        d.source.form = Form::Workbook;
        self.list_import = Some(d);
    }

    /// The function definition part `part` gives a device imported with it (MFG-034): that of
    /// its first function template, or of its macro when the project considers macros while
    /// generating devices.
    fn definition_from_part(&self, part: &Object) -> Option<String> {
        use seized_core::function_template::DEFINITION_KEY;
        let from_macro = self.generating_macro(part, false).ok().flatten();
        let key = match &from_macro {
            Some((templates, _)) => {
                seized_core::device_insert::main_template(&templates.iter().collect::<Vec<_>>())?
                    .text(DEFINITION_KEY)
            }
            None => {
                let parts = &self.parts.as_ref()?.session.doc;
                seized_core::part_reference::main_template(parts, part)?.text(DEFINITION_KEY)
            }
        };
        (!key.is_empty()).then(|| key.to_string())
    }

    /// Runs `f` with the open parts database, if there is one.
    fn with_catalogue<T>(&self, f: impl FnOnce(Option<&li::Catalogue<'_>>) -> T) -> T {
        let definition = |p: &Object| self.definition_from_part(p);
        let catalogue = self.parts.as_ref().map(|p| li::Catalogue {
            parts: &p.session.doc,
            definition: &definition,
        });
        f(catalogue.as_ref())
    }

    fn compare_list(&self, kind: Kind, read: &Read) -> Result<Vec<Row>, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let (c, fmt) = (self.completion(), self.display_format());
        Ok(li::compare(doc, read, kind, &c, &fmt))
    }

    /// MFG-035: the synchronisation of the dialog's data source, as last read.
    pub fn synchronise_list(&self, d: &ListImportDialog) -> Result<Synchronisation, String> {
        let scheme = self.list_import_scheme(d.kind, &d.scheme)?;
        valid_scheme(&scheme)?;
        let records = li::records(d.source.rows(), d.layout, &scheme);
        if records.is_empty() {
            return Err("No row has a value in a column the field assignment knows".into());
        }
        let read = self.with_catalogue(|c| li::read(&records, d.kind, &d.sides, c))?;
        let own = li::own_fields(d.kind);
        let mut properties: Vec<String> = Vec::new();
        for f in scheme.fields {
            let shown = !f.property.is_empty() && !own.iter().any(|(k, _)| *k == f.property);
            if shown && !properties.contains(&f.property) {
                properties.push(f.property);
            }
        }
        Ok(Synchronisation {
            rows: self.compare_list(d.kind, &read)?,
            read,
            properties,
            status: None,
            chooser: None,
            error: None,
        })
    }

    /// The rows compared again after parts were assigned; actions chosen by hand stay.
    fn compare_again(&self, kind: Kind, s: &mut Synchronisation) -> Result<(), String> {
        let before = std::mem::replace(&mut s.rows, self.compare_list(kind, &s.read)?);
        for (new, old) in s.rows.iter_mut().zip(before) {
            if new.status == old.status {
                new.action = old.action;
            }
        }
        Ok(())
    }

    /// Assign parts (MFG-035): the rows without a part get the one their order number, type or
    /// wire data name. Returns how many did.
    pub fn assign_list_parts(&self, kind: Kind, s: &mut Synchronisation) -> Result<usize, String> {
        let n = self.with_catalogue(|c| match c {
            Some(c) => Ok(s.read.assign_parts(kind, c)),
            None => Err("no parts database is open".to_string()),
        })?;
        self.compare_again(kind, s)?;
        Ok(n)
    }

    fn choose_list_part(
        &self,
        kind: Kind,
        s: &mut Synchronisation,
        row: usize,
        (number, variant): (&str, &str),
    ) -> Result<(), String> {
        self.with_catalogue(|c| {
            let c = c.ok_or("no parts database is open")?;
            let part = seized_core::parts::find(c.parts, number, variant).ok_or("No such part")?;
            s.read.set_part(row, part, c);
            Ok::<(), String>(())
        })?;
        self.compare_again(kind, s)
    }

    /// MFG-035: every row's action applied, whatever the filter shows. Returns how many rows
    /// had an action.
    pub fn apply_list_import(&mut self, kind: Kind, d: &Synchronisation) -> Result<usize, String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let s = self.session().ok_or("no project is open")?;
        let parts = self.parts.as_ref().map(|p| &p.session.doc);
        let c = self.completion();
        let changes = li::apply(
            &s.doc,
            &d.read,
            &d.rows,
            parts,
            &c,
            &s.connections,
            &self.lang,
        )?;
        let n = d.rows.iter().filter(|r| r.action != Action::None).count();
        if !changes.is_empty() {
            let label = self.i18n.tr(title(kind)).to_string();
            self.project
                .as_mut()
                .ok_or("no project is open")?
                .session
                .commit(&label, changes)
                .map_err(|e| e.to_string())?;
        }
        Ok(n)
    }

    fn list_import_action(&mut self, kind: Kind, c: &mut ActionContext) -> Result<(), ActionError> {
        let fail = ActionError::Failed;
        let text = |k: &str, d: &str| c.get(k).unwrap_or(d).trim().to_string();
        let mut d = ListImportDialog::new(kind, &text("FILE", ""));
        d.scheme = text("SCHEME", DEFAULT);
        d.source.separate_by(c.get("DELIMITER").unwrap_or(";"));
        d.source.read_file().map_err(fail)?;
        let table = text("TABLE", "");
        if !table.is_empty() && d.source.form == Form::Workbook {
            d.source
                .choose_table(&table, false)
                .map_err(ActionError::InvalidArgument)?;
        }
        let count = |k: &str, d: usize| -> Result<usize, ActionError> {
            match text(k, "").as_str() {
                "" => Ok(d),
                t => t
                    .parse()
                    .map_err(|_| ActionError::InvalidArgument(format!("{k} is a number"))),
            }
        };
        if text("HEADER", "1") == "1" {
            d.layout.names = count("NAMEROW", 1)?.max(1);
            d.layout.headers = count("HEADERROWS", d.layout.names)?;
        } else {
            d.layout.names = 0;
            d.layout.headers = count("HEADERROWS", 0)?;
        }
        for (k, side) in [
            ("INTERNAL", &mut d.sides.internal),
            ("EXTERNAL", &mut d.sides.external),
        ] {
            if let Some(t) = c.get(k).filter(|t| !t.trim().is_empty()) {
                *side = t.trim().to_string();
            }
        }
        let mut s = self.synchronise_list(&d).map_err(fail)?;
        if self.parts.is_some() {
            self.assign_list_parts(kind, &mut s).map_err(fail)?;
        }
        // Additional rows are deleted only when asked: their default action is none.
        if c.get("DELETEADDITIONAL").unwrap_or("0") == "1" {
            for r in s.rows.iter_mut().filter(|r| r.status == Status::Deleted) {
                r.action = Action::Delete;
            }
        }
        let n = self.apply_list_import(kind, &s).map_err(fail)?;
        c.set(seized_core::action::RESULT, n.to_string());
        Ok(())
    }
}

fn title(kind: Kind) -> &'static str {
    match kind {
        Kind::Devices => "Import device data",
        Kind::Connections => "Import connection data",
    }
}

/// The status of an imported list's row as MFG-035 names it.
fn status_label(s: Status) -> &'static str {
    match s {
        Status::Deleted => "Additional",
        s => status_name(s),
    }
}

/// The import's windows (MFG-035): the dialog, and over it the field assignment or the
/// synchronisation.
pub fn windows(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.list_import.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    if let Some(mut a) = d.assignment.take() {
        let columns = li::columns(d.source.rows(), d.layout);
        match assignment_window(state, ctx, &i, d.kind, &columns, &mut a) {
            Some(true) => {
                let text = write_schemes(&a.schemes);
                d.error = state.set_setting(d.kind.setting(), Value::Text(text)).err();
                d.scheme = a.scheme.unwrap_or_else(|| DEFAULT.into());
            }
            Some(false) => {}
            None => d.assignment = Some(a),
        }
    } else if let Some(mut s) = d.synchronisation.take() {
        match synchronise_window(state, ctx, &i, d.kind, &mut s) {
            Some(true) => match state.apply_list_import(d.kind, &s) {
                Ok(n) => {
                    state.status = format!("{} {n}", i.tr("Rows applied:"));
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
        state.list_import = Some(d);
    }
}

/// The dialog itself; false when it closes.
fn import_window(
    state: &mut AppState,
    ctx: &egui::Context,
    i: &I18n,
    d: &mut ListImportDialog,
) -> bool {
    let schemes = state.list_import_schemes(d.kind);
    let (mut edit, mut ok, mut cancel, mut reread) = (false, false, false, false);
    egui::Window::new(i.tr(title(d.kind)))
        .id(egui::Id::unique("list_import"))
        .collapsible(false)
        .resizable(false)
        .default_width(560.0)
        .show(ctx, |ui| {
            egui::Grid::new("li_source").num_columns(2).show(ui, |ui| {
                // The properties of a building model belong to devices, not to wires.
                let forms: &[Form] = match d.kind {
                    Kind::Devices => &[Form::Workbook, Form::Text, Form::Ifc],
                    Kind::Connections => &[Form::Workbook, Form::Text],
                };
                reread = source_rows(state, ui, i, &mut d.source, forms);
                if d.source.form == Form::Ifc {
                    d.layout = Layout::NAMED;
                } else {
                    let rows = [
                        ("Number of headers", &mut d.layout.headers),
                        ("Data field name in row", &mut d.layout.names),
                    ];
                    for (name, value) in rows {
                        let l = ui.label(i.tr(name));
                        ui.add(egui::DragValue::new(value).range(0..=999))
                            .labelled_by(l.id)
                            .on_hover_text(i.tr(
                                "Rows above the data; 0 as the row of the names: the columns are named by their numbers",
                            ));
                        ui.end_row();
                    }
                }
                let l = ui.label(i.tr("Field assignment scheme"));
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt("li_scheme")
                        .width(240.0)
                        .selected_text(&d.scheme)
                        .show_ui(ui, |ui| {
                            for (n, s) in &schemes {
                                ui.selectable_value(&mut d.scheme, n.clone(), n)
                                    .on_hover_text(&s.description);
                            }
                        })
                        .response
                        .labelled_by(l.id);
                    edit = ui.button(i.tr("Edit…")).clicked();
                });
                ui.end_row();
                if d.kind == Kind::Connections {
                    for (name, text) in [
                        ("Designation for 'internal'", &mut d.sides.internal),
                        ("Designation for 'external'", &mut d.sides.external),
                    ] {
                        let l = ui.label(i.tr(name));
                        ui.text_edit_singleline(text).labelled_by(l.id);
                        ui.end_row();
                    }
                }
            });
            if let Some(e) = &d.error {
                ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
            }
            ui.separator();
            ui.horizontal(|ui| {
                let ready = !d.source.read.is_empty();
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
            fields: schemes
                .get(&d.scheme)
                .map(|s| s.value.fields.clone())
                .unwrap_or_default(),
            scheme: Some(d.scheme.clone()),
            schemes,
            selected: None,
            name: String::new(),
            description: String::new(),
            error: None,
        });
    }
    if ok {
        // The file may have changed since it was chosen.
        let read = d.source.read_file();
        match read.and_then(|()| state.synchronise_list(d)) {
            Ok(s) => (d.synchronisation, d.error) = (Some(s), None),
            Err(e) => d.error = Some(e),
        }
    }
    !cancel
}

/// The Field assignment window; `Some(true)` on OK, `Some(false)` on Cancel.
fn assignment_window(
    state: &mut AppState,
    ctx: &egui::Context,
    i: &I18n,
    kind: Kind,
    columns: &[String],
    a: &mut Assignment,
) -> Option<bool> {
    let mut answer = None;
    egui::Window::new(i.tr("Field assignment"))
        .id(egui::Id::unique("list_import_fields"))
        .collapsible(false)
        .default_size([720.0, 460.0])
        .show(ctx, |ui| {
            let names: Vec<String> = a.schemes.keys().cloned().collect();
            if let Some(ask) = scheme_toolbar(
                ui,
                state,
                i,
                "li_schemes",
                &names,
                a.scheme.as_deref(),
                &mut a.name,
                &mut a.description,
                true,
                &[DEFAULT],
            ) {
                let current = Scheme {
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
            ui.separator();
            ui.horizontal(|ui| {
                // New activates a field of the source nothing is assigned to yet.
                if ui.button(i.tr("New")).clicked() {
                    let taken = |c: &&String| !a.fields.iter().any(|f| f.external == **c);
                    a.fields.push(Field {
                        external: columns.iter().find(taken).cloned().unwrap_or_default(),
                        property: String::new(),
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
            let choices = property_choices(state, i, kind);
            egui::ScrollArea::both()
                .max_height(260.0)
                .min_scrolled_height(260.0)
                .auto_shrink(false)
                .show(ui, |ui| {
                    egui::Grid::new("li_fields").striped(true).show(ui, |ui| {
                        for h in ["Status", "Column", "External field", "Property"] {
                            ui.strong(i.tr(h));
                        }
                        ui.end_row();
                        for (k, f) in a.fields.iter_mut().enumerate() {
                            field_row(ui, i, columns, &choices, k, f, &mut a.selected);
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
                    let scheme = Scheme {
                        fields: a.fields.clone(),
                    };
                    a.error = valid_scheme(&scheme).err();
                    if a.error.is_none()
                        && let Some(s) = a.scheme.as_ref().and_then(|n| a.schemes.get_mut(n))
                    {
                        s.value = scheme;
                        answer = Some(true);
                    }
                }
                if ui.button(i.tr("Cancel")).clicked() {
                    answer = Some(false);
                }
            });
        });
    answer
}

/// The properties a field can fill, by key, with the names shown: the import's own first.
fn property_choices(state: &AppState, i: &I18n, kind: Kind) -> Vec<(String, String)> {
    let own = li::own_fields(kind);
    let mut out: Vec<(String, String)> = own
        .iter()
        .map(|(k, n)| (k.to_string(), i.tr(n).to_string()))
        .collect();
    let mut others: Vec<(String, String)> = state
        .session()
        .into_iter()
        .flat_map(|s| s.registry.listed(kind.class()))
        .filter(|p| !p.read_only && !own.iter().any(|(k, _)| *k == p.key))
        .map(|p| (p.key.clone(), i.tr(&p.name).to_string()))
        .collect();
    others.sort_by(|a, b| a.1.cmp(&b.1));
    out.extend(others);
    out
}

/// Row `k` of the field assignment: whether the source has the field, its column, its name
/// and the property it fills.
fn field_row(
    ui: &mut egui::Ui,
    i: &I18n,
    columns: &[String],
    choices: &[(String, String)],
    k: usize,
    f: &mut Field,
    selected: &mut Option<usize>,
) {
    let at = columns.iter().position(|c| *c == f.external.trim());
    let name = |what: &str| format!("{} {}", i.tr(what), k + 1);
    let status = if at.is_some() {
        "In the source"
    } else {
        "Not in the source"
    };
    if ui
        .selectable_label(*selected == Some(k), i.tr(status))
        .clicked()
    {
        *selected = Some(k);
    }
    ui.label(at.map(|c| (c + 1).to_string()).unwrap_or_default());
    let shown = if f.external.is_empty() {
        "…"
    } else {
        &f.external
    };
    let combo = egui::ComboBox::from_id_salt(("li_external", k))
        .width(180.0)
        .selected_text(shown)
        .show_ui(ui, |ui| {
            for c in columns {
                ui.selectable_value(&mut f.external, c.clone(), c);
            }
        });
    name_control(combo.response, &name("External field"));
    let shown = choices
        .iter()
        .find(|(key, _)| *key == f.property)
        .map_or(f.property.as_str(), |(_, n)| n);
    let combo = egui::ComboBox::from_id_salt(("li_property", k))
        .width(280.0)
        .selected_text(shown)
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut f.property, String::new(), i.tr("(none)"));
            for (key, n) in choices {
                ui.selectable_value(&mut f.property, key.clone(), n);
            }
        });
    name_control(combo.response, &name("Property"));
}

/// What a click in the synchronisation asks for.
enum Ask {
    AssignParts,
    ChoosePart(usize),
}

/// The Synchronize window; `Some(true)` on OK, `Some(false)` on Cancel.
fn synchronise_window(
    state: &mut AppState,
    ctx: &egui::Context,
    i: &I18n,
    kind: Kind,
    s: &mut Synchronisation,
) -> Option<bool> {
    let mut answer = None;
    let mut ask = None;
    let list = match kind {
        Kind::Devices => NavList::MountingLayout,
        Kind::Connections => NavList::Connections,
    };
    egui::Window::new(i.tr("Synchronize"))
        .id(egui::Id::unique("list_import_sync"))
        .collapsible(false)
        .default_size([900.0, 480.0])
        .show(ctx, |ui| {
            egui::Panel::bottom("li_sync_buttons").show(ui, |ui| {
                if let Some(e) = &s.error {
                    ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
                }
                ui.horizontal(|ui| {
                    let ok = ui.add_enabled(state.can_edit(), egui::Button::new(i.tr("OK")));
                    if ok.clicked() {
                        answer = Some(true);
                    }
                    if ui.button(i.tr("Cancel")).clicked() {
                        answer = Some(false);
                    }
                    let assign = ui.add_enabled(
                        state.parts.is_some(),
                        egui::Button::new(i.tr("Assign parts")),
                    );
                    if assign
                        .on_hover_text(i.tr(
                            "Look for the missing parts by order number and type number, of wires by colour and cross-section",
                        ))
                        .clicked()
                    {
                        ask = Some(Ask::AssignParts);
                    }
                });
            });
            ui.horizontal(|ui| {
                crate::filter_ui::nav_selector(state, ui, list);
                let l = ui.label(i.tr("Status"));
                let all = i.tr("All");
                egui::ComboBox::from_id_salt("li_status")
                    .selected_text(s.status.map_or(all, |x| i.tr(status_label(x))))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut s.status, None, all);
                        for x in [
                            Status::Changed,
                            Status::Identical,
                            Status::New,
                            Status::Deleted,
                            Status::Invalid,
                        ] {
                            ui.selectable_value(&mut s.status, Some(x), i.tr(status_label(x)));
                        }
                    })
                    .response
                    .labelled_by(l.id);
            });
            ui.label(
                i.tr("Filters do not limit the import: every row is applied with its action."),
            );
            if let Some(a) = sync_table(state, ui, i, kind, list, s) {
                ask = Some(a);
            }
        });
    match ask {
        Some(Ask::AssignParts) => s.error = state.assign_list_parts(kind, s).err(),
        Some(Ask::ChoosePart(row)) => match state.part_chooser() {
            Ok(ed) => s.chooser = Some((row, ed)),
            Err(e) => s.error = Some(e),
        },
        None => {}
    }
    if let Some((row, ed)) = s.chooser.take() {
        let mut slot = Some(ed);
        let chosen = crate::parts_editor::choose_part(state, ctx, i, "list_import_part", &mut slot);
        s.chooser = slot.map(|ed| (row, ed));
        if let Some((number, variant)) = chosen {
            s.error = state
                .choose_list_part(kind, s, row, (&number, &variant))
                .err();
        }
    }
    answer
}

/// The columns before the properties'.
const FIXED: [&str; 7] = [
    "Row",
    "Status",
    "Action",
    "Full DT",
    "Source: part number",
    "Project: part number",
    "Changed",
];

/// The rows as a table: the fixed columns, then each property's value in the source and in
/// the project. A field that differs is darker and its tooltip says what the project has; the
/// row number is grey where a cell of the source has stray blanks.
fn sync_table(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    kind: Kind,
    list: NavList,
    s: &mut Synchronisation,
) -> Option<Ask> {
    let id = match kind {
        Kind::Devices => "list_import_devices",
        Kind::Connections => "list_import_connections",
    };
    let mut keys = state.table_memory(id).extra;
    if keys.is_empty() {
        keys = s.properties.clone();
    }
    let fmt = state.display_format();
    let session = state.session()?;
    let own = li::own_fields(kind);
    let title_of = |k: &str| {
        let own = own.iter().find(|(key, _)| *key == k).map(|(_, n)| *n);
        let known = session.registry.get(kind.class(), k);
        i.tr(own.or(known.map(|p| p.name.as_str())).unwrap_or(k))
            .to_string()
    };
    let mut titles: Vec<String> = FIXED.iter().map(|t| i.tr(t).to_string()).collect();
    for side in ["Source", "Project"] {
        titles.extend(
            keys.iter()
                .map(|k| format!("{}: {}", i.tr(side), title_of(k))),
        );
    }
    let rows: Vec<usize> = s
        .rows
        .iter()
        .enumerate()
        .filter(|(_, r)| s.status.is_none_or(|x| x == r.status))
        .filter(|(_, r)| state.nav_passes(list, &r.as_object(&session.doc)))
        .map(|(k, _)| k)
        .collect();
    let of_project: Vec<(String, Vec<String>, String)> = rows
        .iter()
        .map(|k| {
            let r = &s.rows[*k];
            let o = r.project.and_then(|id| session.doc.get(id));
            let parts = o.map(|o| li::part_numbers(&session.doc, o).join(", "));
            let shown = |k: &String| Some(o?.get(k)?.display(&fmt));
            let changed: Vec<String> = r.changed.iter().map(|(k, _, _)| title_of(k)).collect();
            (
                parts.unwrap_or_default(),
                keys.iter().map(|k| shown(k).unwrap_or_default()).collect(),
                changed.join(", "),
            )
        })
        .collect();
    let mut ask = None;
    let mut memory = state.table_memory(id);
    let out = crate::table::show(
        ui,
        i,
        id,
        &titles,
        None,
        &mut memory,
        rows.len(),
        None,
        crate::table::Features {
            configurable: true,
            ..Default::default()
        },
        |ui, r, c| {
            let row = &mut s.rows[rows[r]];
            let line = s.read.lines.get(rows[r]);
            let (part, values, changed) = &of_project[r];
            match c {
                0 => {
                    let Some(line) = line else { return };
                    let n = line.record.line.to_string();
                    if line.record.stray {
                        ui.weak(n).on_hover_text(
                            i.tr("Blanks or tabs around a value of the source are left out"),
                        );
                    } else {
                        ui.label(n);
                    }
                }
                1 => {
                    ui.label(i.tr(status_label(row.status)));
                }
                2 => {
                    let choices = row.status.actions(false);
                    let combo = egui::ComboBox::from_id_salt(("li_action", rows[r]))
                        .selected_text(i.tr(action_name(row.action)))
                        .show_ui(ui, |ui| {
                            for a in choices {
                                ui.selectable_value(&mut row.action, a, i.tr(action_name(a)));
                            }
                        });
                    name_control(combo.response, &format!("{} {}", i.tr("Action"), row.name));
                }
                3 => {
                    ui.label(&row.name);
                }
                4 => {
                    let Some(line) = line else { return };
                    ui.horizontal(|ui| {
                        let cell = match (line.unknown_part(), &line.part) {
                            (Some(n), _) => ui
                                .strong(n)
                                .on_hover_text(i.tr("The parts database has no such part")),
                            (None, Some((n, _))) => ui.label(n),
                            _ => ui.label(""),
                        };
                        cell.context_menu(|ui| {
                            if ui.button(i.tr("Assign parts")).clicked() {
                                ask = Some(Ask::AssignParts);
                                ui.close();
                            }
                        });
                        let choose = ui.small_button("…");
                        let name = format!("{} {}", i.tr("Choose the part"), row.name);
                        if name_control(choose, &name).clicked() {
                            ask = Some(Ask::ChoosePart(rows[r]));
                        }
                    });
                }
                5 => {
                    ui.label(part);
                }
                6 => {
                    ui.label(changed);
                }
                _ => {
                    let k = c - FIXED.len();
                    let Some(key) = keys.get(k) else {
                        ui.label(&values[k - keys.len()]);
                        return;
                    };
                    let text = row.source_value(key).unwrap_or_default();
                    match row.changed.iter().find(|(k, _, _)| k == key) {
                        Some((_, _, mine)) => {
                            let shade = ui.visuals().widgets.inactive.bg_fill;
                            let cell =
                                egui::RichText::new(if text.is_empty() { " " } else { text })
                                    .background_color(shade);
                            ui.label(cell)
                                .on_hover_text(format!("{}: {mine}", i.tr("In the project")));
                        }
                        None => {
                            ui.label(text);
                        }
                    }
                }
            }
        },
    );
    if out.memory_changed {
        state.set_table_memory(id, memory);
    }
    if out.configure {
        state.nav_columns = Some(crate::nav_list::ColumnsDialog {
            table: id.to_string(),
            class: kind.class().to_string(),
            keys,
        });
    }
    ask
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    const IMPORT: &[Param] = &[
        Param::optional("PROJECTNAME", "The project; the open one when empty", ""),
        Param::required("FILE", "The data source"),
        Param::optional("SCHEME", "The field assignment scheme", "Default"),
        Param::optional("DELIMITER", "The separator of a text source", ";"),
        Param::optional(
            "TABLE",
            "The sheet or named range of a workbook; empty: the first sheet",
            "",
        ),
        Param::optional(
            "HEADER",
            "1: a row holds the column names; 0: they are named by number",
            "1",
        ),
        Param::optional("NAMEROW", "The row with the column names", "1"),
        Param::optional(
            "HEADERROWS",
            "How many rows stand above the data; empty: up to the names",
            "",
        ),
        Param::optional(
            "INTERNAL",
            "What a wiring list calls the internal side of a terminal",
            "Internal",
        ),
        Param::optional(
            "EXTERNAL",
            "What a wiring list calls the external side of a terminal",
            "External",
        ),
        Param::optional(
            "DELETEADDITIONAL",
            "1: project items the list lacks are deleted",
            "0",
        ),
    ];
    r.register(
        ActionDef::new(
            "ImportDeviceList",
            "Import device data",
            "Create unplaced devices from a device list with a field assignment scheme",
        )
        .params(IMPORT)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.list_import_action(Kind::Devices, c),
    );
    r.register(
        ActionDef::new(
            "ImportConnectionList",
            "Import connection data",
            "Create unrouted connections from a wiring list with a field assignment scheme",
        )
        .params(IMPORT)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.list_import_action(Kind::Connections, c),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    #[test]
    fn a_device_list_through_the_action_gives_unplaced_devices() {
        // MFG-034 AC through the scripting action; DELETEADDITIONAL removes the rest.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let csv = tmp.path().join("devices.csv");
        let coil = "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general";
        std::fs::write(
            &csv,
            format!("Device tag;Definition\n-K1;{coil}\n-K2;{coil}\n"),
        )
        .unwrap();
        let mut scheme = li::default_scheme(Kind::Devices);
        scheme.fields.push(Field {
            external: "Definition".into(),
            property: li::DEFINITION.into(),
        });
        let mut all = s.list_import_schemes(Kind::Devices);
        all.insert(
            "With definitions".into(),
            seized_core::numbering::Scheme {
                description: String::new(),
                value: scheme,
            },
        );
        s.set_setting(Kind::Devices.setting(), Value::Text(write_schemes(&all)))
            .unwrap();
        let mut d = ListImportDialog::new(Kind::Devices, &csv.display().to_string());
        d.scheme = "With definitions".into();
        d.source.read_file().unwrap();
        let sync = s.synchronise_list(&d).unwrap();
        assert_eq!(s.apply_list_import(d.kind, &sync).unwrap(), 2);
        let c = s.completion();
        let tags = |s: &AppState| -> Vec<String> {
            seized_core::function::devices(&s.session().unwrap().doc, &c)
                .into_iter()
                .map(|d| d.tag)
                .collect()
        };
        assert_eq!(tags(&s), ["-K1", "-K2"]);
        // A list with K1 only, through the action: K2 is Additional and deleted on request.
        std::fs::write(&csv, format!("Device tag;Definition\n-K1;{coil}\n")).unwrap();
        let mut ctx = ActionContext::new();
        ctx.set("FILE", csv.display().to_string());
        ctx.set("SCHEME", "With definitions");
        ctx.set("DELETEADDITIONAL", "1");
        s.list_import_action(Kind::Devices, &mut ctx).unwrap();
        assert_eq!(tags(&s), ["-K1"]);
        // An unknown scheme is refused.
        let mut ctx = ActionContext::new();
        ctx.set("FILE", csv.display().to_string());
        ctx.set("SCHEME", "Nope");
        assert!(s.list_import_action(Kind::Devices, &mut ctx).is_err());
    }
}
