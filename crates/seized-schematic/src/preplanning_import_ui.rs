//! Updating detailed planning and importing pre-planning data in the app (T7.31, ADR-0113;
//! spec PRE-024, PRE-027, PRE-037, API-054): the Update detailed planning dialog, the
//! import dialog with its field assignment and synchronisation, and their actions.

use eframe::egui;
use seized_core::action::{ActionContext, ActionDef, ActionError, ActionRegistry, Param};
use seized_core::object::ObjectId;
use seized_core::planning_update as pu;
use seized_core::segment_import as si;
use seized_core::sync::{Action, Status};

use crate::state::AppState;

/// The import dialog (PRE-037).
#[derive(Debug, Clone, PartialEq)]
pub struct ImportDialog {
    pub target: ObjectId,
    pub file: String,
    /// The separator of a text source; a spreadsheet when the file is `.xlsx`.
    pub separator: String,
    pub header: bool,
    pub scheme: si::Scheme,
    pub options: si::Options,
    pub skip_errors: bool,
    /// The synchronisation, once read.
    pub rows: Option<Vec<si::Row>>,
    pub status: Option<Status>,
    pub error: Option<String>,
}

impl AppState {
    /// PRE-024: Update detailed planning of segments `ids` and their descendants.
    pub fn update_detailed_planning(
        &mut self,
        ids: &[ObjectId],
        o: &pu::Options,
    ) -> Result<usize, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = pu::update(doc, ids, o, &self.completion())?;
        let n = changes.len();
        if n > 0 {
            if !self.can_edit() {
                return Err("the project is open read-only".into());
            }
            let label = self.i18n.tr("Update detailed planning").to_string();
            let p = self.project.as_mut().ok_or("no project is open")?;
            p.session
                .commit(&label, changes)
                .map_err(|e| e.to_string())?;
        }
        Ok(n)
    }

    /// The table of `file` (PRE-037, MFG-034): a spreadsheet's first sheet, or a delimited
    /// text.
    pub(crate) fn import_table(
        &self,
        file: &str,
        separator: &str,
    ) -> Result<Vec<Vec<String>>, String> {
        let path = std::path::Path::new(file.trim());
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let xlsx = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("xlsx") || e.eq_ignore_ascii_case("xlsm"));
        if xlsx {
            return seized_io::list_file::read_xlsx(&bytes);
        }
        let sep = match separator {
            "" | "tab" | "\\t" => '\t',
            "blank" | " " => ' ',
            s => s.chars().next().unwrap_or('\t'),
        };
        Ok(si::read_text(&String::from_utf8_lossy(&bytes), sep))
    }

    /// PRE-037: the synchronisation of the dialog's file.
    pub fn read_import(&mut self, d: &mut ImportDialog) -> Result<(), String> {
        let table = self.import_table(&d.file, &d.separator)?;
        let records = si::records(&table, d.header, &d.scheme)?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        d.rows = Some(si::compare(doc, d.target, &records, &d.options));
        Ok(())
    }

    /// PRE-037: the synchronisation's actions applied, whatever the filter shows.
    pub fn apply_import(&mut self, d: &ImportDialog) -> Result<usize, String> {
        let rows = d.rows.as_ref().ok_or("Read the data source first")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = si::apply(doc, d.target, rows, d.skip_errors, &self.lang)?;
        let n = rows.iter().filter(|r| r.action != Action::None).count();
        if !changes.is_empty() {
            if !self.can_edit() {
                return Err("the project is open read-only".into());
            }
            let label = self.i18n.tr("Import pre-planning data").to_string();
            let p = self.project.as_mut().ok_or("no project is open")?;
            p.session
                .commit(&label, changes)
                .map_err(|e| e.to_string())?;
        }
        Ok(n)
    }

    /// The import dialog below segment `target`, with the first stored scheme.
    pub fn open_import(&mut self, target: ObjectId) {
        let schemes: seized_core::numbering::Schemes<si::Scheme> =
            seized_core::numbering::read_schemes(&self.settings.text(si::SCHEMES_SETTING));
        let scheme = schemes
            .into_values()
            .next()
            .map(|s| s.value)
            .unwrap_or_default();
        self.segment_import = Some(ImportDialog {
            target,
            file: String::new(),
            separator: ";".into(),
            header: true,
            scheme,
            options: si::Options::default(),
            skip_errors: true,
            rows: None,
            status: None,
            error: None,
        });
    }

    fn pre_planning_import_action(&mut self, c: &mut ActionContext) -> Result<(), ActionError> {
        let fail = ActionError::Failed;
        let flag = |c: &ActionContext, k: &str, d: &str| c.get(k).unwrap_or(d) == "1";
        let schemes: seized_core::numbering::Schemes<si::Scheme> =
            seized_core::numbering::read_schemes(&self.settings.text(si::SCHEMES_SETTING));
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
        let mut d = ImportDialog {
            target,
            file: c.get("FILE").unwrap_or("").to_string(),
            separator: c.get("DELIMITER").unwrap_or(";").to_string(),
            header: flag(c, "HEADER", "0"),
            scheme,
            options: si::Options {
                overwrite: flag(c, "OVERWRITE", "1"),
                update_only: flag(c, "UPDATEONLY", "0"),
                delete_missing: false,
            },
            skip_errors: flag(c, "SKIPERRORS", "1"),
            rows: None,
            status: None,
            error: None,
        };
        self.read_import(&mut d).map_err(fail)?;
        let n = self.apply_import(&d).map_err(fail)?;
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

/// The Update detailed planning and import windows.
pub fn windows(state: &mut AppState, ctx: &egui::Context) {
    let i = state.i18n.clone();
    if let Some((ids, mut o)) = state.planning_update.take() {
        let (mut ok, mut cancel) = (false, false);
        egui::Window::new(i.tr("Update detailed planning"))
            .collapsible(false)
            .show(ctx, |ui| {
                ui.checkbox(&mut o.place_macros, i.tr("Place macros again"));
                ui.checkbox(
                    &mut o.device_tags,
                    i.tr("Update device tags and symbolic addresses"),
                );
                ui.checkbox(
                    &mut o.placeholders,
                    i.tr("Update value sets of placeholder objects"),
                );
                ui.checkbox(&mut o.piping, i.tr("Update piping data"));
                ui.checkbox(&mut o.parts, i.tr("Synchronize parts"));
                ui.horizontal(|ui| {
                    ok = ui.button(i.tr("OK")).clicked();
                    cancel = ui.button(i.tr("Cancel")).clicked();
                });
            });
        if ok {
            match state.update_detailed_planning(&ids, &o) {
                Ok(n) => state.status = format!("{} {n}", i.tr("Changes:")),
                Err(e) => state.status = e,
            }
        } else if !cancel {
            state.planning_update = Some((ids, o));
        }
    }
    let Some(mut d) = state.segment_import.take() else {
        return;
    };
    let (mut read, mut ok, mut cancel) = (false, false, false);
    egui::Window::new(i.tr("Import pre-planning data"))
        .default_width(760.0)
        .show(ctx, |ui| {
            egui::Grid::new("pp_import").num_columns(2).show(ui, |ui| {
                ui.label(i.tr("Data source"));
                ui.text_edit_singleline(&mut d.file);
                ui.end_row();
                ui.label(i.tr("Separator"));
                ui.text_edit_singleline(&mut d.separator);
                ui.end_row();
                ui.label("");
                ui.checkbox(&mut d.header, i.tr("Column names in header row"));
                ui.end_row();
            });
            ui.strong(i.tr("Field assignment"));
            let mut remove = None;
            egui::Grid::new("pp_fields").striped(true).show(ui, |ui| {
                for h in [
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
                for (k, f) in d.scheme.fields.iter_mut().enumerate() {
                    ui.add(egui::TextEdit::singleline(&mut f.external).desired_width(90.0));
                    ui.add(egui::DragValue::new(&mut f.level).range(0..=20));
                    ui.add(egui::TextEdit::singleline(&mut f.definition).desired_width(150.0));
                    ui.add(egui::TextEdit::singleline(&mut f.property).desired_width(120.0));
                    ui.checkbox(&mut f.identifying, "");
                    ui.add(egui::TextEdit::singleline(&mut f.filter).desired_width(70.0));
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
                d.scheme.fields.push(si::Field {
                    level: 1,
                    property: seized_core::segments::DESIGNATION_KEY.into(),
                    ..Default::default()
                });
            }
            ui.checkbox(&mut d.skip_errors, i.tr("Ignore errors"));
            ui.checkbox(
                &mut d.options.overwrite,
                i.tr("Overwrite existing planning objects"),
            );
            ui.checkbox(
                &mut d.options.update_only,
                i.tr("Do not generate new structure segments and planning objects"),
            );
            ui.checkbox(
                &mut d.options.delete_missing,
                i.tr("Delete missing objects at re-import"),
            );
            read = ui.button(i.tr("Read")).clicked();
            if let Some(rows) = d.rows.as_mut() {
                ui.label(
                    i.tr("Filters do not limit the import: every row is applied with its action."),
                );
                egui::ComboBox::from_label(i.tr("Status"))
                    .selected_text(d.status.map_or_else(
                        || i.tr("All").to_string(),
                        |s| i.tr(status_name(s)).to_string(),
                    ))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut d.status, None, i.tr("All"));
                        for s in [
                            Status::Changed,
                            Status::Deleted,
                            Status::Identical,
                            Status::New,
                            Status::Invalid,
                        ] {
                            ui.selectable_value(&mut d.status, Some(s), i.tr(status_name(s)));
                        }
                    });
                egui::ScrollArea::vertical()
                    .max_height(260.0)
                    .show(ui, |ui| {
                        egui::Grid::new("pp_sync").striped(true).show(ui, |ui| {
                            for h in ["Row", "Status", "Action", "Name", "Changed"] {
                                ui.strong(i.tr(h));
                            }
                            ui.end_row();
                            for (k, r) in rows.iter_mut().enumerate() {
                                if d.status.is_some_and(|s| s != r.status) {
                                    continue;
                                }
                                ui.label((k + 1).to_string());
                                ui.label(i.tr(status_name(r.status)));
                                let choices = r.status.actions(false);
                                egui::ComboBox::from_id_salt(("pp_action", k))
                                    .selected_text(i.tr(action_name(r.action)))
                                    .show_ui(ui, |ui| {
                                        for a in choices {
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
                    .add_enabled(d.rows.is_some(), egui::Button::new(i.tr("OK")))
                    .clicked();
                cancel = ui.button(i.tr("Cancel")).clicked();
            });
        });
    if cancel {
        return;
    }
    if read && let Err(e) = state.read_import(&mut d) {
        d.error = Some(e);
    }
    if ok {
        match state.apply_import(&d) {
            Ok(n) => {
                state.status = format!("{} {n}", i.tr("Rows applied:"));
                return;
            }
            Err(e) => d.error = Some(e),
        }
    }
    state.segment_import = Some(d);
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    const IMPORT: &[Param] = &[
        Param::optional("PROJECTNAME", "The project; the open one when empty", ""),
        Param::required("FILE", "The data source"),
        Param::required("SCHEME", "The field assignment scheme"),
        Param::optional("DELIMITER", "The separator of a text source", ";"),
        Param::optional("HEADER", "1: the first row holds the column names", "0"),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    #[test]
    fn a_text_import_creates_segments_and_reimport_shows_the_change() {
        // PRE-037 through the app: read, synchronise, apply; again with a changed row.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let root = s.project.as_ref().unwrap().root;
        let file = tmp.path().join("segments.txt");
        std::fs::write(&file, "Area;Motor\nA1;M1\nA1;M2\n").unwrap();
        s.open_import(root);
        let mut d = s.segment_import.clone().unwrap();
        d.file = file.to_string_lossy().into();
        let structure = seized_core::segments::Basic::StructureSegment.builtin_name();
        let object = seized_core::segments::Basic::PlanningObject.builtin_name();
        d.scheme.fields = vec![
            si::Field {
                external: "Area".into(),
                level: 1,
                definition: structure,
                property: seized_core::segments::DESIGNATION_KEY.into(),
                identifying: true,
                ..Default::default()
            },
            si::Field {
                external: "Motor".into(),
                level: 2,
                definition: object,
                property: seized_core::segments::DESIGNATION_KEY.into(),
                identifying: true,
                ..Default::default()
            },
        ];
        s.read_import(&mut d).unwrap();
        assert_eq!(
            d.rows
                .as_ref()
                .unwrap()
                .iter()
                .filter(|r| r.status == Status::New)
                .count(),
            3
        );
        assert_eq!(s.apply_import(&d).unwrap(), 3);
        s.read_import(&mut d).unwrap();
        assert!(
            d.rows
                .as_ref()
                .unwrap()
                .iter()
                .all(|r| r.status == Status::Identical)
        );
    }
}
