//! Importing device and wiring lists in the application (T8.13, ADR-0130; spec MFG-034,
//! MFG-035): the Import device data and Import connection data dialogs with their field
//! assignment and synchronisation, and the scripting actions.

use eframe::egui;
use seized_core::action::{ActionContext, ActionDef, ActionError, ActionRegistry, Param};
use seized_core::harness_exchange::Row;
use seized_core::list_import::{self as li, Field, Kind, Read, Scheme};
use seized_core::numbering::{Schemes, read_schemes, write_schemes};
use seized_core::sync::{Action, Status};
use seized_core::value::Value;

use crate::preplanning_import_ui::{action_name, status_name};
use crate::state::AppState;

/// The Import device data / Import connection data dialog (MFG-035).
#[derive(Debug, Clone, PartialEq)]
pub struct ListImportDialog {
    pub kind: Kind,
    pub file: String,
    /// The separator of a text source; a spreadsheet when the file is `.xlsx` or `.xlsm`.
    pub separator: String,
    pub header: bool,
    pub scheme_name: String,
    pub scheme: Scheme,
    pub read: Option<Read>,
    pub rows: Option<Vec<Row>>,
    pub status: Option<Status>,
    pub error: Option<String>,
}

impl AppState {
    /// The field assignment schemes of `kind`, "Default" predefined (MFG-034).
    pub fn list_import_schemes(&self, kind: Kind) -> Schemes<Scheme> {
        let mut all: Schemes<Scheme> = read_schemes(&self.settings.text(kind.setting()));
        all.entry("Default".into())
            .or_insert_with(|| seized_core::numbering::Scheme {
                description: String::new(),
                value: li::default_scheme(kind),
            });
        all
    }

    /// Opens the import dialog of `kind` with the "Default" scheme.
    pub fn open_list_import(&mut self, kind: Kind) {
        let scheme = self
            .list_import_schemes(kind)
            .remove("Default")
            .map(|s| s.value)
            .unwrap_or_default();
        self.list_import = Some(ListImportDialog {
            kind,
            file: String::new(),
            separator: ";".into(),
            header: true,
            scheme_name: "Default".into(),
            scheme,
            read: None,
            rows: None,
            status: None,
            error: None,
        });
    }

    /// Saves the dialog's scheme under its name in the project settings.
    pub fn save_list_import_scheme(&mut self, d: &ListImportDialog) -> Result<(), String> {
        let name = d.scheme_name.trim();
        if name.is_empty() {
            return Err("Enter a scheme name".into());
        }
        let mut all = self.list_import_schemes(d.kind);
        all.insert(
            name.to_string(),
            seized_core::numbering::Scheme {
                description: String::new(),
                value: d.scheme.clone(),
            },
        );
        self.set_setting(d.kind.setting(), Value::Text(write_schemes(&all)))
    }

    /// MFG-035: the synchronisation of the dialog's data source.
    pub fn read_list_import(&mut self, d: &mut ListImportDialog) -> Result<(), String> {
        let table = self.import_table(&d.file, &d.separator)?;
        let records = li::records(&table, d.header, &d.scheme);
        let central = self.parts.as_ref().map(|p| &p.session.doc);
        let read = li::read(&records, d.kind, central)?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        d.rows = Some(li::compare(
            doc,
            &read,
            d.kind,
            &self.completion(),
            &self.display_format(),
        ));
        d.read = Some(read);
        Ok(())
    }

    /// MFG-035: every row's action applied, whatever the filter shows. Returns how many rows
    /// had an action.
    pub fn apply_list_import(&mut self, d: &ListImportDialog) -> Result<usize, String> {
        let (Some(read), Some(rows)) = (&d.read, &d.rows) else {
            return Err("Read the data source first".into());
        };
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let s = self.session().ok_or("no project is open")?;
        let central = self.parts.as_ref().map(|p| &p.session.doc);
        let changes = li::apply(
            &s.doc,
            read,
            rows,
            central,
            &self.completion(),
            &s.connections,
            &self.lang,
        )?;
        let n = rows.iter().filter(|r| r.action != Action::None).count();
        if !changes.is_empty() {
            let label = match d.kind {
                Kind::Devices => "Import device data",
                Kind::Connections => "Import connection data",
            };
            let label = self.i18n.tr(label).to_string();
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
        let name = c.get("SCHEME").unwrap_or("Default").to_string();
        let scheme = self
            .list_import_schemes(kind)
            .remove(&name)
            .map(|s| s.value)
            .ok_or_else(|| {
                ActionError::InvalidArgument(format!("No field assignment scheme {name}"))
            })?;
        let mut d = ListImportDialog {
            kind,
            file: c.get("FILE").unwrap_or("").to_string(),
            separator: c.get("DELIMITER").unwrap_or(";").to_string(),
            header: c.get("HEADER").unwrap_or("1") == "1",
            scheme_name: name,
            scheme,
            read: None,
            rows: None,
            status: None,
            error: None,
        };
        self.read_list_import(&mut d).map_err(fail)?;
        // Additional rows are deleted only when asked: their default action is none.
        if c.get("DELETEADDITIONAL").unwrap_or("0") == "1"
            && let Some(rows) = d.rows.as_mut()
        {
            for r in rows.iter_mut().filter(|r| r.status == Status::Deleted) {
                r.action = Action::Delete;
            }
        }
        let n = self.apply_list_import(&d).map_err(fail)?;
        c.set(seized_core::action::RESULT, n.to_string());
        Ok(())
    }
}

/// The status of an imported list's row as MFG-035 names it.
fn status_label(s: Status) -> &'static str {
    match s {
        Status::Deleted => "Additional",
        s => status_name(s),
    }
}

/// The import dialog's window.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.list_import.take() else {
        return;
    };
    let i = state.i18n.clone();
    let (mut read, mut ok, mut cancel, mut save) = (false, false, false, false);
    let title = match d.kind {
        Kind::Devices => "Import device data",
        Kind::Connections => "Import connection data",
    };
    let schemes: Vec<String> = state.list_import_schemes(d.kind).into_keys().collect();
    let mut pick: Option<String> = None;
    egui::Window::new(i.tr(title))
        .id(egui::Id::unique("list_import"))
        .default_width(760.0)
        .show(ctx, |ui| {
            egui::Grid::new("li_source").num_columns(2).show(ui, |ui| {
                ui.label(i.tr("Data source"));
                ui.text_edit_singleline(&mut d.file);
                ui.end_row();
                ui.label(i.tr("Separator"));
                ui.text_edit_singleline(&mut d.separator);
                ui.end_row();
                ui.label("");
                ui.checkbox(&mut d.header, i.tr("Column names in header row"));
                ui.end_row();
                ui.label(i.tr("Field assignment scheme"));
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt("li_scheme")
                        .selected_text(&d.scheme_name)
                        .show_ui(ui, |ui| {
                            for n in &schemes {
                                if ui.selectable_label(*n == d.scheme_name, n).clicked() {
                                    pick = Some(n.clone());
                                }
                            }
                        });
                    ui.add(egui::TextEdit::singleline(&mut d.scheme_name).desired_width(100.0));
                    save = ui.button(i.tr("Save")).clicked();
                });
                ui.end_row();
            });
            ui.strong(i.tr("Field assignment"));
            let mut remove = None;
            egui::Grid::new("li_fields").striped(true).show(ui, |ui| {
                ui.strong(i.tr("External field"));
                ui.strong(i.tr("Property"));
                ui.end_row();
                for (k, f) in d.scheme.fields.iter_mut().enumerate() {
                    ui.add(egui::TextEdit::singleline(&mut f.external).desired_width(120.0));
                    let shown = li::OWN_FIELDS
                        .iter()
                        .find(|(key, _)| *key == f.property)
                        .map_or_else(|| f.property.clone(), |(_, l)| i.tr(l).to_string());
                    egui::ComboBox::from_id_salt(("li_prop", k))
                        .selected_text(shown)
                        .show_ui(ui, |ui| {
                            for (key, label) in li::OWN_FIELDS {
                                ui.selectable_value(&mut f.property, key.to_string(), i.tr(label));
                            }
                        });
                    // Any other property by its key.
                    ui.add(egui::TextEdit::singleline(&mut f.property).desired_width(140.0));
                    if ui.button(i.tr("Delete")).clicked() {
                        remove = Some(k);
                    }
                    ui.end_row();
                }
            });
            if let Some(k) = remove {
                d.scheme.fields.remove(k);
            }
            if ui.button(i.tr("New")).clicked() {
                d.scheme.fields.push(Field::default());
            }
            read = ui.button(i.tr("Read")).clicked();
            if let Some(rows) = d.rows.as_mut() {
                ui.label(
                    i.tr("Filters do not limit the import: every row is applied with its action."),
                );
                egui::ComboBox::from_label(i.tr("Status"))
                    .selected_text(d.status.map_or_else(
                        || i.tr("All").to_string(),
                        |s| i.tr(status_label(s)).to_string(),
                    ))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut d.status, None, i.tr("All"));
                        for s in [
                            Status::Changed,
                            Status::Identical,
                            Status::New,
                            Status::Deleted,
                            Status::Invalid,
                        ] {
                            ui.selectable_value(&mut d.status, Some(s), i.tr(status_label(s)));
                        }
                    });
                egui::ScrollArea::vertical()
                    .max_height(260.0)
                    .show(ui, |ui| {
                        egui::Grid::new("li_sync").striped(true).show(ui, |ui| {
                            for h in ["Row", "Status", "Action", "Name", "Changed"] {
                                ui.strong(i.tr(h));
                            }
                            ui.end_row();
                            for (k, r) in rows.iter_mut().enumerate() {
                                if d.status.is_some_and(|s| s != r.status) {
                                    continue;
                                }
                                ui.label((k + 1).to_string());
                                ui.label(i.tr(status_label(r.status)));
                                egui::ComboBox::from_id_salt(("li_action", k))
                                    .selected_text(i.tr(action_name(r.action)))
                                    .show_ui(ui, |ui| {
                                        for a in r.status.actions(false) {
                                            ui.selectable_value(
                                                &mut r.action,
                                                a,
                                                i.tr(action_name(a)),
                                            );
                                        }
                                    });
                                ui.label(&r.name);
                                let changed = r
                                    .changed
                                    .iter()
                                    .map(|(k, v, mine)| format!("{k}: {v} ({mine})"))
                                    .collect::<Vec<_>>()
                                    .join("; ");
                                ui.label(changed);
                                ui.end_row();
                            }
                        });
                    });
            }
            if let Some(e) = &d.error {
                ui.colored_label(egui::Color32::RED, e);
            }
            ui.horizontal(|ui| {
                ok = ui
                    .add_enabled(
                        d.rows.is_some() && state.can_edit(),
                        egui::Button::new(i.tr("OK")),
                    )
                    .clicked();
                cancel = ui.button(i.tr("Cancel")).clicked();
            });
        });
    if cancel {
        return;
    }
    if let Some(n) = pick
        && let Some(s) = state.list_import_schemes(d.kind).remove(&n)
    {
        d.scheme = s.value;
        d.scheme_name = n;
        d.rows = None;
        d.read = None;
    }
    if save && let Err(e) = state.save_list_import_scheme(&d) {
        d.error = Some(e);
    }
    if read && let Err(e) = state.read_list_import(&mut d) {
        d.error = Some(e);
    }
    if ok {
        match state.apply_list_import(&d) {
            Ok(n) => {
                state.status = format!("{} {n}", i.tr("Rows applied:"));
                return;
            }
            Err(e) => d.error = Some(e),
        }
    }
    state.list_import = Some(d);
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    const IMPORT: &[Param] = &[
        Param::optional("PROJECTNAME", "The project; the open one when empty", ""),
        Param::required("FILE", "The data source"),
        Param::optional("SCHEME", "The field assignment scheme", "Default"),
        Param::optional("DELIMITER", "The separator of a text source", ";"),
        Param::optional("HEADER", "1: the first row holds the column names", "1"),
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
        let mut d = ListImportDialog {
            kind: Kind::Devices,
            file: csv.display().to_string(),
            separator: ";".into(),
            header: true,
            scheme_name: "With definitions".into(),
            scheme,
            read: None,
            rows: None,
            status: None,
            error: None,
        };
        s.save_list_import_scheme(&d).unwrap();
        s.read_list_import(&mut d).unwrap();
        assert_eq!(s.apply_list_import(&d).unwrap(), 2);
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
