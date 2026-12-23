//! Imports in the application (T11.29, T11.30, ADR-0179; spec ECT-031 to ECT-034, ECM-006,
//! ECM-007, ECU-071 to ECU-074, ECU-082): IMX files, CSV and workbooks through a stylesheet,
//! a schema file or a built-in scheme, XML through a stylesheet, JSON into a map parameter;
//! the import wizard in the workbench, the import commands, one commit per import and the
//! messages of what could not be set in the message log.

use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::action::{ActionDef, ActionError, Channels, Param};
use seized_core::config_imx::{self as imx, Imx, Target};
use seized_core::config_model as cm;
use seized_core::object::ObjectId;
use seized_io::config_table::{self as table, BuiltIn, Header};

use crate::picker::FileKind;
use crate::state::AppState;

/// The component this module logs as (ECA-032).
const LOG_COMPONENT: &str = "ModelImport";

/// The program applying stylesheets (ADR-0179).
pub const XSLT_SETTING: &str = "user.configurator.xslt_processor";
/// The map parameter a JSON file goes into by default (ECU-082).
pub const JSON_VAR: &str = "config_model.json_parameter";

/// The scheme chosen in the wizard (ECM-006).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SchemeChoice {
    /// A stylesheet or schema file of the customer's.
    #[default]
    Custom,
    KeyValue,
    Parameter,
    Typed,
}

/// The kind of file the wizard imports (ECM-006): its first choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ImportSource {
    #[default]
    Excel,
    Csv,
    Imx,
    Xml,
}

impl ImportSource {
    pub const ALL: [ImportSource; 4] = [
        ImportSource::Excel,
        ImportSource::Csv,
        ImportSource::Imx,
        ImportSource::Xml,
    ];

    fn label(self) -> &'static str {
        match self {
            ImportSource::Excel => "Excel",
            ImportSource::Csv => "CSV",
            ImportSource::Imx => "IMX",
            ImportSource::Xml => "XML",
        }
    }

    fn kind(self) -> FileKind {
        match self {
            ImportSource::Excel => FileKind::ExcelWorkbook,
            ImportSource::Csv => FileKind::Csv,
            ImportSource::Imx => FileKind::Imx,
            ImportSource::Xml => FileKind::Xml,
        }
    }
}

/// The import wizard's fields (ECT-031, ECM-006).
#[derive(Debug, Clone, PartialEq)]
pub struct ImportWizard {
    pub source: ImportSource,
    pub file: String,
    pub scheme: SchemeChoice,
    /// The customer's stylesheet or schema file.
    pub scheme_file: String,
    /// The map parameter the key/value scheme fills.
    pub map_parameter: String,
    /// Where the header of a table for a built-in scheme ends ([`Header::parse`]).
    pub header: String,
    /// A template whose `<importFragment/>` the import fills; empty for none.
    pub template: String,
    pub delimiter: String,
    /// Create a new project of this name (numbered when taken), else import into the
    /// selected project.
    pub new_project: bool,
    pub name: String,
}

impl Default for ImportWizard {
    fn default() -> Self {
        ImportWizard {
            source: ImportSource::default(),
            file: String::new(),
            scheme: SchemeChoice::default(),
            scheme_file: String::new(),
            map_parameter: String::new(),
            header: String::new(),
            template: String::new(),
            delimiter: ";".into(),
            new_project: false,
            name: String::new(),
        }
    }
}

impl ImportWizard {
    /// Imports as the fields say.
    fn run(&self, s: &mut AppState, into: &ImportInto) -> Result<(), String> {
        let file = Path::new(self.file.trim());
        let template = self.template.trim();
        let template = (!template.is_empty()).then(|| Path::new(template));
        if self.source == ImportSource::Imx {
            return s.import_imx(file, template, into).map(drop);
        }
        let built_in = |b| Scheme::BuiltIn(b, Header::parse(&self.header));
        let scheme = match self.scheme {
            _ if self.source == ImportSource::Xml => {
                Scheme::File(PathBuf::from(self.scheme_file.trim()))
            }
            SchemeChoice::Custom => Scheme::File(PathBuf::from(self.scheme_file.trim())),
            SchemeChoice::KeyValue => built_in(BuiltIn::KeyValue {
                parameter: self.map_parameter.trim().to_string(),
            }),
            SchemeChoice::Parameter => built_in(BuiltIn::Parameter),
            SchemeChoice::Typed => built_in(BuiltIn::Typed),
        };
        let sep = self.delimiter.chars().next().unwrap_or(';');
        s.import_config_table(file, &scheme, template, sep, into)
            .map(drop)
    }
}

/// Where an import goes.
#[derive(Debug, Clone, PartialEq)]
pub enum ImportInto {
    /// The projects the file names.
    File,
    /// This project, created or overwritten (ECU-074).
    Project(String),
    /// A new project of this name, numbered when the name is taken (ECM-006).
    NewProject(String),
    /// Below this project or component.
    Object(ObjectId),
}

/// How a table or an XML file becomes an import (ADR-0179).
#[derive(Debug, Clone, PartialEq)]
pub enum Scheme {
    /// A stylesheet (`.xsl`, `.xslt`) run by the XSLT processor, or a spreadsheet schema file.
    File(PathBuf),
    /// A built-in one over the rows below the table's header.
    BuiltIn(BuiltIn, Header),
}

impl Scheme {
    /// The scheme a command names: `KeyValue` (or `KeyValue:<map parameter>`), `Parameter`,
    /// `Typed`, else a file; `header` is where the table's header ends ([`Header::parse`]).
    pub fn parse(text: &str, header: &str) -> Scheme {
        let t = text.trim();
        let built_in = |b| Scheme::BuiltIn(b, Header::parse(header));
        match t.split_once(':').map_or((t, None), |(a, b)| (a, Some(b))) {
            ("KeyValue", p) => built_in(BuiltIn::KeyValue {
                parameter: p.unwrap_or("KeyValue").trim().to_string(),
            }),
            ("Parameter", None) => built_in(BuiltIn::Parameter),
            ("Typed", None) => built_in(BuiltIn::Typed),
            _ => Scheme::File(PathBuf::from(t)),
        }
    }
}

fn is_stylesheet(p: &Path) -> bool {
    p.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("xsl") || e.eq_ignore_ascii_case("xslt"))
}

fn file_name(p: &Path) -> String {
    p.file_name().map_or_else(
        || p.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

impl AppState {
    /// `name`, or `name2`, `name3`, … when a project has it (ECM-006).
    pub fn free_project_name(&self, name: &str) -> String {
        let taken = |n: &str| {
            self.config_doc().is_some_and(|d| {
                cm::assemblies(d, cm::AssemblyKind::Project)
                    .iter()
                    .any(|p| cm::name(p) == n)
            })
        };
        let name = name.trim();
        if !taken(name) {
            return name.to_string();
        }
        (2..)
            .map(|k| format!("{name}{k}"))
            .find(|n| !taken(n))
            .expect("a free name")
    }

    /// Applies import `x` in one commit labelled after `source`; the projects changed.
    fn apply_imx_tree(
        &mut self,
        x: &Imx,
        into: &ImportInto,
        source: &Path,
    ) -> Result<Vec<ObjectId>, String> {
        let free;
        let target = match into {
            ImportInto::File => Target::File,
            ImportInto::Project(n) => Target::Named(n),
            ImportInto::NewProject(n) => {
                free = self.free_project_name(n);
                Target::Named(&free)
            }
            ImportInto::Object(o) => Target::Object(*o),
        };
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let a = imx::apply(doc, x, target)?;
        for m in &a.messages {
            self.log_config(
                LOG_COMPONENT,
                seized_core::config_log::Severity::Warning,
                m,
                None,
            );
        }
        let name = file_name(source);
        self.config_commit(&format!("Import {name}"), a.changes)?;
        self.status = format!(
            "Imported {name}{}",
            if a.messages.is_empty() {
                String::new()
            } else {
                format!(" ({} message(s) in the log)", a.messages.len())
            }
        );
        Ok(a.projects)
    }

    /// Imports IMX file `file` (ECU-074), into template `template`'s insertion point when
    /// given.
    pub fn import_imx(
        &mut self,
        file: &Path,
        template: Option<&Path>,
        into: &ImportInto,
    ) -> Result<Vec<ObjectId>, String> {
        self.log_config_action(&format!("Import {}", file.display()));
        let x = match template {
            Some(t) => seized_io::config_imx::read_with_fragment(t, file)?,
            None => seized_io::config_imx::read(file)?,
        };
        self.apply_imx_tree(&x, into, file)
    }

    /// Imports CSV, workbook or XML file `file` through `scheme` (ECU-071 to ECU-073, ECM-006,
    /// ECM-007): an XML file through a stylesheet; a table through a stylesheet (applied to
    /// the neutral XML table), a schema file or a built-in scheme. The result fills
    /// template `template` when given; else it is a whole IMX file, or a fragment imported
    /// below the target object.
    pub fn import_config_table(
        &mut self,
        file: &Path,
        scheme: &Scheme,
        template: Option<&Path>,
        delimiter: char,
        into: &ImportInto,
    ) -> Result<Vec<ObjectId>, String> {
        self.log_config_action(&format!("Import {}", file.display()));
        let processor = self.settings.text(XSLT_SETTING);
        let xml_source = file
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("xml"));
        let out = if xml_source {
            let Scheme::File(xsl) = scheme else {
                return Err("An XML file is imported through a stylesheet".into());
            };
            let input =
                std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
            table::xslt(&processor, xsl, &input)?
        } else {
            let sheets = table::read_table(file, delimiter)?;
            match scheme {
                Scheme::File(p) if is_stylesheet(p) => {
                    let workbook = !file.extension().is_some_and(|e| {
                        e.eq_ignore_ascii_case("csv") || e.eq_ignore_ascii_case("txt")
                    });
                    table::xslt(&processor, p, &table::xml_table(&sheets, workbook))?
                }
                Scheme::File(p) => {
                    let text =
                        std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
                    table::schema_fragment(&table::parse_schema(&text)?, &sheets)?
                }
                Scheme::BuiltIn(b, header) => {
                    let rows = sheets
                        .first()
                        .map(|s| s.rows.as_slice())
                        .unwrap_or_default();
                    table::built_in(b, header.skip(rows)?)
                }
            }
        };
        let x = match template {
            Some(t) => seized_io::config_imx::read_with_fragment_text(t, &out)?,
            None if seized_io::config_imx::is_imx(&out) => {
                seized_io::config_imx::parse(&out, file.parent().unwrap_or(Path::new(".")))?
            }
            None => {
                if !matches!(into, ImportInto::Object(_)) {
                    return Err(
                        "The import gives components and values without a project: name a template or import into a project or component"
                            .into(),
                    );
                }
                seized_io::config_imx::fragment_only(&out)?
            }
        };
        self.apply_imx_tree(&x, into, file)
    }

    /// ECU-082: JSON file `file` into map parameter `parameter` of component `component`
    /// (the settings' parameter when empty), as a map whose `json` key holds the data.
    pub fn import_json(
        &mut self,
        file: &Path,
        component: ObjectId,
        parameter: &str,
    ) -> Result<(), String> {
        self.log_config_action(&format!("Import {}", file.display()));
        let parameter = match parameter.trim() {
            "" => self.model_var(JSON_VAR).trim().to_string(),
            p => p.to_string(),
        };
        let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
        let data = table::json(&text).map_err(|e| format!("{}: {e}", file.display()))?;
        let value = seized_core::config_component::Datum::Map(
            seized_core::config_component::MapKind::Map,
            vec![(
                seized_core::config_component::Datum::Str("json".into()),
                data,
            )],
        );
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let c = seized_core::config_component::set_value(doc, component, &parameter, &value)?;
        self.config_commit(&format!("Import {}", file_name(file)), vec![c])
    }

    /// The target of a command's `Project` and `Into` arguments: a component or project by
    /// absolute name, a project name, else the file's projects.
    fn import_target(&self, project: &str, into: &str) -> Result<ImportInto, String> {
        if !into.trim().is_empty() {
            let doc = self.config_doc().ok_or("Choose a model file")?;
            let o = seized_core::config_action::named(doc, into.trim())
                .ok_or_else(|| format!("There is nothing named {into}"))?;
            return Ok(ImportInto::Object(o.id));
        }
        Ok(if project.trim().is_empty() {
            ImportInto::File
        } else {
            ImportInto::Project(project.trim().to_string())
        })
    }
}

/// The import wizard (ECT-031, ECM-006): what kind of file, the file, its scheme, an optional
/// template, a new project's name or the selected project.
pub(crate) fn wizard(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    w: &mut ImportWizard,
    selected_project: Option<ObjectId>,
    asks: &mut Vec<crate::config_workbench_ui::Ask>,
) {
    egui::CollapsingHeader::new(i.tr("Import"))
        .id_salt("config_import")
        .show(ui, |ui| {
            egui::Grid::new("config_import_grid").show(ui, |ui| {
                let l = ui.label(i.tr("Import type"));
                egui::ComboBox::from_id_salt("config_import_type")
                    .selected_text(i.tr(w.source.label()))
                    .show_ui(ui, |ui| {
                        for s in ImportSource::ALL {
                            ui.selectable_value(&mut w.source, s, i.tr(s.label()));
                        }
                    })
                    .response
                    .labelled_by(l.id);
                ui.end_row();
                file_row(ui, i, "File", &mut w.file, w.source.kind(), asks, |w| {
                    &mut w.file
                });
                match w.source {
                    ImportSource::Imx => {}
                    ImportSource::Xml => {
                        file_row(
                            ui,
                            i,
                            "Scheme file",
                            &mut w.scheme_file,
                            FileKind::ImportScheme,
                            asks,
                            |w| &mut w.scheme_file,
                        );
                    }
                    ImportSource::Excel | ImportSource::Csv => scheme_rows(ui, i, w, asks),
                }
                if w.source == ImportSource::Csv {
                    let l = ui.label(i.tr("Separator"));
                    ui.add(egui::TextEdit::singleline(&mut w.delimiter).desired_width(20.0))
                        .labelled_by(l.id);
                    ui.end_row();
                }
                file_row(
                    ui,
                    i,
                    "Template",
                    &mut w.template,
                    FileKind::Imx,
                    asks,
                    |w| &mut w.template,
                );
                ui.checkbox(&mut w.new_project, i.tr("Create new project"));
                let l = ui.label(i.tr("Name"));
                ui.add_enabled(w.new_project, egui::TextEdit::singleline(&mut w.name))
                    .labelled_by(l.id);
                ui.end_row();
            });
            let into = if w.new_project {
                (!w.name.trim().is_empty())
                    .then(|| ImportInto::NewProject(w.name.trim().to_string()))
            } else {
                selected_project.map(ImportInto::Object)
            };
            let ready = into.is_some() && !w.file.trim().is_empty();
            if ui
                .add_enabled(ready, egui::Button::new(i.tr("Import")))
                .clicked()
                && let Some(into) = into
            {
                let w = w.clone();
                asks.push(Box::new(move |s: &mut AppState| w.run(s, &into)));
            }
        });
}

/// A row of the wizard naming a file: its path, typed or chosen in a dialog showing files of
/// `kind`; `field` is where the chosen one goes.
fn file_row(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    label: &str,
    path: &mut String,
    kind: FileKind,
    asks: &mut Vec<crate::config_workbench_ui::Ask>,
    field: fn(&mut ImportWizard) -> &mut String,
) {
    let l = ui.label(i.tr(label));
    ui.horizontal(|ui| {
        ui.text_edit_singleline(path).labelled_by(l.id);
        if ui.button(i.tr("Browse…")).clicked() {
            asks.push(Box::new(move |s: &mut AppState| {
                let start = s.config_base_dir();
                if let Some(p) = s.picker.open_file(&start, kind) {
                    *field(&mut s.workbench()?.import) = p.display().to_string();
                }
                Ok(())
            }));
        }
    });
    ui.end_row();
}

/// The wizard's rows choosing how a table is transformed.
fn scheme_rows(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    w: &mut ImportWizard,
    asks: &mut Vec<crate::config_workbench_ui::Ask>,
) {
    let shown = |s: SchemeChoice| match s {
        SchemeChoice::Custom => i.tr("Customer scheme"),
        SchemeChoice::KeyValue => i.tr("Key/value scheme"),
        SchemeChoice::Parameter => i.tr("Parameter scheme"),
        SchemeChoice::Typed => i.tr("Typed parameter scheme"),
    };
    let l = ui.label(i.tr("Scheme"));
    egui::ComboBox::from_id_salt("config_import_scheme")
        .selected_text(shown(w.scheme))
        .show_ui(ui, |ui| {
            for s in [
                SchemeChoice::Custom,
                SchemeChoice::KeyValue,
                SchemeChoice::Parameter,
                SchemeChoice::Typed,
            ] {
                ui.selectable_value(&mut w.scheme, s, shown(s));
            }
        })
        .response
        .labelled_by(l.id);
    ui.end_row();
    if w.scheme == SchemeChoice::Custom {
        file_row(
            ui,
            i,
            "Scheme file",
            &mut w.scheme_file,
            FileKind::ImportScheme,
            asks,
            |w| &mut w.scheme_file,
        );
        return;
    }
    if w.scheme == SchemeChoice::KeyValue {
        let l = ui.label(i.tr("Map parameter"));
        ui.text_edit_singleline(&mut w.map_parameter)
            .labelled_by(l.id);
        ui.end_row();
    }
    let l = ui.label(i.tr("Header ends"));
    ui.text_edit_singleline(&mut w.header)
        .on_hover_text(i.tr(
            "The number of header rows, or the text of the cell that ends the header; empty for no header",
        ))
        .labelled_by(l.id);
    ui.end_row();
}

/// The import commands (ECU-071 to ECU-074, ECU-082).
pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    const PROJECT: Param = Param::optional(
        "Project",
        "Create or overwrite this project instead of the file's",
        "",
    );
    const INTO: Param = Param::optional(
        "Into",
        "Import below this project or component, by absolute name",
        "",
    );
    const SCHEME: Param = Param::required(
        "Scheme",
        "A stylesheet (.xsl), a schema file, or KeyValue[:map parameter], Parameter, Typed",
    );
    const TEMPLATE: Param = Param::optional(
        "Template",
        "An IMX template with an <importFragment/> the import fills",
        "",
    );
    const IMPORT: &[Param] = &[Param::required("File", "The IMX file"), PROJECT, INTO];
    const WITH_TEMPLATE: &[Param] = &[
        Param::required("Template", "The IMX template with an <importFragment/>"),
        Param::required("File", "The IMX fragment filling it"),
        PROJECT,
        INTO,
    ];
    const HEADER: Param = Param::optional(
        "Header",
        "For a built-in scheme: the number of header rows, or the text of the cell ending the header",
        "",
    );
    // ECT-034: a form link passes the scheme, the template, the file, the separator and the
    // component, in this order.
    const CSV: &[Param] = &[
        SCHEME,
        TEMPLATE,
        Param::required("File", "The CSV file"),
        Param::optional("Delimiter", "The separator", ";"),
        INTO,
        PROJECT,
        HEADER,
    ];
    const XML: &[Param] = &[
        Param::required("Scheme", "The stylesheet (.xsl)"),
        TEMPLATE,
        Param::required("File", "The XML file"),
        INTO,
        PROJECT,
    ];
    const EXCEL: &[Param] = &[
        SCHEME,
        TEMPLATE,
        Param::required("File", "The workbook (.xls, .xlsx, .xlsm)"),
        INTO,
        PROJECT,
        HEADER,
    ];
    const JSON: &[Param] = &[
        Param::required("File", "The JSON file"),
        Param::required("Component", "The component, by absolute name"),
        Param::optional(
            "Parameter",
            "The map parameter (the settings' when empty)",
            "",
        ),
    ];
    let off_ribbon = Channels::new(true, true, false);
    type Run = fn(&mut AppState, &dyn Fn(&str) -> String) -> Result<(), String>;
    let commands: [(&str, &str, &str, &[Param], Run); 6] = [
        (
            "config.import_imx",
            "Import IMX file",
            "Create or change configurator projects from an IMX file (ECU-074)",
            IMPORT,
            |s, get| {
                let into = s.import_target(&get("Project"), &get("Into"))?;
                s.import_imx(Path::new(get("File").trim()), None, &into)
                    .map(drop)
            },
        ),
        (
            "config.import_imx_with_template",
            "Import IMX with template",
            "Import an IMX fragment into a template's insertion point (ECU-074)",
            WITH_TEMPLATE,
            |s, get| {
                let into = s.import_target(&get("Project"), &get("Into"))?;
                let t = get("Template");
                s.import_imx(
                    Path::new(get("File").trim()),
                    Some(Path::new(t.trim())),
                    &into,
                )
                .map(drop)
            },
        ),
        (
            "config.import_csv",
            "Import CSV file",
            "Import a CSV file through a stylesheet, a schema or a built-in scheme (ECU-071)",
            CSV,
            |s, get| run_table(s, get, get("Delimiter").chars().next().unwrap_or(';')),
        ),
        (
            "config.import_xml",
            "Import XML file",
            "Import an XML file through a stylesheet (ECU-072)",
            XML,
            |s, get| run_table(s, get, ';'),
        ),
        (
            "config.import_excel",
            "Import Excel file",
            "Import a workbook through a schema, a stylesheet or a built-in scheme (ECU-073)",
            EXCEL,
            |s, get| run_table(s, get, ';'),
        ),
        (
            "config.import_json",
            "Import JSON file",
            "Load a JSON file into a map parameter of a component (ECU-082)",
            JSON,
            |s, get| {
                let doc = s.config_doc().ok_or("Choose a model file")?;
                let c = seized_core::config_action::named(doc, get("Component").trim())
                    .map(|o| o.id)
                    .ok_or_else(|| format!("There is no component {}", get("Component")))?;
                s.import_json(Path::new(get("File").trim()), c, &get("Parameter"))
            },
        ),
    ];
    for (id, label, help, params, run) in commands {
        r.register(
            ActionDef::new(id, label, help)
                .params(params)
                .channels(off_ribbon),
            move |s: &mut AppState, ctx| {
                let get = |k: &str| ctx.get(k).unwrap_or_default().to_string();
                run(s, &get).map_err(ActionError::Failed)
            },
        );
    }
}

/// The CSV, XML and Excel commands: scheme, template, file and target from the arguments.
fn run_table(s: &mut AppState, get: &dyn Fn(&str) -> String, sep: char) -> Result<(), String> {
    let into = s.import_target(&get("Project"), &get("Into"))?;
    let template = get("Template");
    let t = (!template.trim().is_empty()).then(|| Path::new(template.trim()));
    s.import_config_table(
        Path::new(get("File").trim()),
        &Scheme::parse(&get("Scheme"), &get("Header")),
        t,
        sep,
        &into,
    )
    .map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use crate::config_workbench_ui::CONNECTION_SETTING;
    use seized_core::config_component::Datum;
    use seized_core::config_model::{self as cm, AssemblyKind};
    use seized_core::value::Value;
    use std::path::PathBuf;

    #[test]
    fn an_imx_file_imports_through_the_command_in_one_step() {
        // ECU-074 AC, ECT-031 AC on the tutorial's feeder: one object gives the feeder with
        // its installed components; the named project is created, then overwritten; undo
        // takes an import back whole.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.settings
            .set(CONNECTION_SETTING, Value::Text(String::new()))
            .unwrap();
        s.open_configurator().unwrap();
        s.switch_model(&tmp.path().join("m.sscm"), false).unwrap();
        s.add_feeder_sample().unwrap();
        let feeder =
            seized_core::config_examples::class_name(s.config_doc().unwrap(), "Feeder").unwrap();
        let file = tmp.path().join("one.imx");
        std::fs::write(
            &file,
            format!(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<imx version="1.0">
  <mapping><moTypeClass alias="Feeder" realName="{feeder}"/></mapping>
  <project name="FromFile">
    <libraries><add type="String" value="{lib}"/></libraries>
    <mo name="Feeder" typeClass="Feeder">
      <parameter name="{opt}" type="Boolean" value="true"/>
    </mo>
  </project>
</imx>"#,
                lib = seized_core::config_examples::MECHATRONIC,
                opt = seized_core::config_examples::INSPECT_OPTION,
            ),
        )
        .unwrap();
        let run = |s: &mut AppState, project: &str| {
            let ctx = seized_core::action::ActionContext::from([
                ("File".to_string(), file.display().to_string()),
                ("Project".to_string(), project.to_string()),
            ]);
            s.actions.clone().execute_via(
                seized_core::action::Channel::Script,
                s,
                "config.import_imx",
                &mut ctx.clone(),
            )
        };
        run(&mut s, "Imported").unwrap();
        let doc = s.config_doc().unwrap();
        let named = |doc: &seized_core::object::Document, n: &str| {
            seized_core::config_action::named(doc, n).map(|o| o.id)
        };
        let f = named(doc, "Imported.Feeder").unwrap();
        for n in ["Insert", "Move", "Store"] {
            assert!(named(doc, &format!("Imported.Feeder.{n}")).is_some(), "{n}");
        }
        assert_eq!(
            seized_core::config_component::value(
                doc,
                f,
                seized_core::config_examples::INSPECT_OPTION
            ),
            Ok(Datum::Bool(true))
        );
        // Again: overwritten, still one project of the name.
        run(&mut s, "Imported").unwrap();
        let doc = s.config_doc().unwrap();
        let count = cm::assemblies(doc, AssemblyKind::Project)
            .iter()
            .filter(|p| cm::name(p) == "Imported")
            .count();
        assert_eq!(count, 1);
        // Without a name the file's project; undo removes it whole.
        run(&mut s, "").unwrap();
        assert!(named(s.config_doc().unwrap(), "FromFile.Feeder").is_some());
        s.config_workbench
            .as_mut()
            .unwrap()
            .model
            .as_mut()
            .unwrap()
            .session
            .undo()
            .unwrap();
        assert!(named(s.config_doc().unwrap(), "FromFile").is_none());
    }

    /// A model with library L: a top-level Feeder with a map Pairs, a map Data, typed
    /// parameters and the lookup scenario's parameters (ECF-053); a template importing a
    /// fragment into its F.
    fn lookup_model(s: &mut AppState, dir: &Path) -> PathBuf {
        use seized_core::config_component as cc;
        s.settings
            .set(CONNECTION_SETTING, Value::Text(String::new()))
            .unwrap();
        s.open_configurator().unwrap();
        s.switch_model(&dir.join("m.sscm"), false).unwrap();
        let l = s
            .new_config_assembly(AssemblyKind::Library, "L", &["Base".into()])
            .unwrap();
        let f = s.new_config_class(l, "Feeder", cc::MECHATRONIC).unwrap();
        let doc = s.config_doc().unwrap().clone();
        let mut cs = cc::set_levels(f, &[], true);
        let mut work = doc.clone();
        for (n, ty, formula) in [
            ("Pairs", "Map", ""),
            ("Data", "Map", ""),
            ("Flag", "Boolean", "false"),
            ("Count", "Integer", "0"),
            ("Ratio", "Real", "0.0"),
            ("Label", "String", ""),
            ("ParameterMap1", "Map", ""),
            ("Make", "String", "C1"),
            (
                "ParameterBag",
                "Bag",
                "=$ParameterMap1.select(x|x.key=$Make).values",
            ),
            (
                "Drive",
                "String",
                "=$ParameterBag.value('Drive').asList.first",
            ),
            (
                "Relay",
                "String",
                "=$ParameterBag.value('Relay').asList.first",
            ),
        ] {
            let (_, c) = cc::add_parameter(&work, f, n, ty, "", formula).unwrap();
            seized_core::command::apply_raw(&mut work, vec![c.clone()]);
            cs.push(c);
        }
        s.config_commit("lookup", cs).unwrap();
        let template = dir.join("template.imx");
        std::fs::write(
            &template,
            r#"<?xml version="1.0" encoding="UTF-8"?>
<imx version="1.0"><mapping/>
  <project name="X"><libraries><add type="String" value="L"/></libraries>
    <mo name="F" typeClass="L.Feeder"><importFragment/></mo>
  </project>
</imx>"#,
        )
        .unwrap();
        template
    }

    fn value(s: &AppState, name: &str, p: &str) -> Datum {
        let doc = s.config_doc().unwrap();
        let id = seized_core::config_action::named(doc, name).unwrap().id;
        seized_core::config_component::value(doc, id, p).unwrap()
    }

    #[test]
    fn a_workbook_twice_into_a_new_project_gives_p_and_p2() {
        // ECM-006 AC with the key/value scheme (ECM-007): the second import numbers the
        // project; the map holds the rows as text.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let template = lookup_model(&mut s, tmp.path());
        let book = tmp.path().join("pairs.xlsx");
        let rows = |t: &[[&str; 2]]| -> Vec<Vec<String>> {
            t.iter()
                .map(|r| r.iter().map(|c| (*c).to_string()).collect())
                .collect()
        };
        std::fs::write(
            &book,
            seized_io::list_file::write_xlsx(&[("Table1", rows(&[["a", "1"], ["b", "2"]]))]),
        )
        .unwrap();
        let scheme = Scheme::parse("KeyValue:Pairs", "");
        for _ in 0..2 {
            s.import_config_table(
                &book,
                &scheme,
                Some(&template),
                ';',
                &ImportInto::NewProject("P".into()),
            )
            .unwrap();
        }
        let doc = s.config_doc().unwrap();
        let mut names: Vec<String> = cm::assemblies(doc, AssemblyKind::Project)
            .iter()
            .map(|p| cm::name(p).to_string())
            .collect();
        names.sort();
        assert_eq!(names, ["P", "P2"]);
        let str = |t: &str| Datum::Str(t.into());
        assert_eq!(
            value(&s, "P2.F", "Pairs"),
            Datum::Map(
                seized_core::config_component::MapKind::Map,
                vec![(str("a"), str("1")), (str("b"), str("2"))]
            )
        );
        // A file that is no workbook is refused by name.
        let old = tmp.path().join("pairs.xls");
        std::fs::write(&old, b"x").unwrap();
        let e = s
            .import_config_table(
                &old,
                &scheme,
                Some(&template),
                ';',
                &ImportInto::NewProject("Q".into()),
            )
            .unwrap_err();
        assert!(e.contains(".xls"), "{e}");
    }

    #[test]
    fn the_wizard_imports_a_typed_table_below_its_header() {
        // ECT-033 AC with a header block; ECM-006: the type of file first, the files chosen in
        // a dialog of that type.
        use egui_kittest::kittest::Queryable;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let template = lookup_model(&mut s, tmp.path());
        let csv = tmp.path().join("values.csv");
        std::fs::write(
            &csv,
            "Machine;Feeder\nName;Value;Type;#end\nFlag;true;Boolean\nCount;7;Integer\nRatio;2.5;Double\nLabel;7;String\n",
        )
        .unwrap();
        s.picker = Box::new(crate::picker::NoPicker {
            file: Some(csv.clone()),
            ..Default::default()
        });
        let mut h = egui_kittest::Harness::builder()
            .with_size(egui::vec2(700.0, 500.0))
            .build_ui_state(
                |ui: &mut egui::Ui, s: &mut crate::actions::tests::Checked| {
                    let i = s.i18n.clone();
                    let mut asks = Vec::new();
                    wizard(ui, &i, &mut s.workbench().unwrap().import, None, &mut asks);
                    for a in asks {
                        a(s).unwrap();
                    }
                },
                s,
            );
        h.get_by_label("Import").click();
        h.run();
        h.get_by_label("Import type").click();
        h.run();
        h.get_by_label("CSV").click();
        h.run();
        h.get_all_by_label("Browse…").next().unwrap().click();
        h.run();
        {
            let w = &mut h.state_mut().workbench().unwrap().import;
            assert_eq!(w.source, ImportSource::Csv);
            assert_eq!(w.file, csv.display().to_string());
            w.scheme = SchemeChoice::Typed;
            w.template = template.display().to_string();
            w.header = "#end".into();
            w.new_project = true;
            w.name = "P".into();
        }
        h.run();
        h.get_by_label("Header ends");
        h.get_all_by_label("Import").last().unwrap().click();
        h.run();
        let s = h.state();
        assert_eq!(value(s, "P.F", "Flag"), Datum::Bool(true));
        assert_eq!(value(s, "P.F", "Count"), Datum::Int(7));
        assert_eq!(value(s, "P.F", "Ratio"), Datum::Real(2.5));
        assert_eq!(value(s, "P.F", "Label"), Datum::Str("7".into()));
    }

    #[test]
    fn the_parameter_schemes_and_a_form_link() {
        // ECM-007 AC: `GripperA;1`-style rows give text formulas; ECT-033 AC: the typed scheme
        // gives typed values; ECT-034 AC: a form link fills the map with the key/value
        // scheme.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let template = lookup_model(&mut s, tmp.path());
        let csv = tmp.path().join("values.csv");
        std::fs::write(&csv, "Label;1\nCount;3\n").unwrap();
        let into = ImportInto::Project("V".into());
        s.import_config_table(
            &csv,
            &Scheme::parse("Parameter", ""),
            Some(&template),
            ';',
            &into,
        )
        .unwrap();
        assert_eq!(value(&s, "V.F", "Label"), Datum::Str("1".into()));
        std::fs::write(
            &csv,
            "Flag;true;Boolean\nCount;7;Integer\nRatio;2.5;Double\nLabel;Feeder;String\n",
        )
        .unwrap();
        s.import_config_table(
            &csv,
            &Scheme::parse("Typed", ""),
            Some(&template),
            ';',
            &into,
        )
        .unwrap();
        assert_eq!(value(&s, "V.F", "Flag"), Datum::Bool(true));
        assert_eq!(value(&s, "V.F", "Count"), Datum::Int(7));
        assert_eq!(value(&s, "V.F", "Ratio"), Datum::Real(2.5));
        assert_eq!(value(&s, "V.F", "Label"), Datum::Str("Feeder".into()));
        // The form link: scheme, template, file, separator, this.
        let pairs = tmp.path().join("pairs.csv");
        std::fs::write(&pairs, "x;10\ny;20\n").unwrap();
        let f = seized_core::config_action::named(s.config_doc().unwrap(), "V.F")
            .unwrap()
            .id;
        s.run_form_action_with(
            f,
            "config.import_csv",
            &format!(
                "List{{'KeyValue:Pairs', '', {}, ';', this}}",
                crate::actions::tests::path_literal(&pairs)
            ),
            &Default::default(),
            None,
        )
        .unwrap();
        let Datum::Map(_, m) = value(&s, "V.F", "Pairs") else {
            panic!("no map");
        };
        assert_eq!(m.len(), 2);
    }

    #[test]
    fn json_lands_in_a_map_parameter() {
        // ECU-082 AC: position 2 of the sample file is the Fuse.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let template = lookup_model(&mut s, tmp.path());
        s.import_config_table(
            &{
                let c = tmp.path().join("none.csv");
                std::fs::write(&c, "").unwrap();
                c
            },
            &Scheme::parse("Parameter", ""),
            Some(&template),
            ';',
            &ImportInto::Project("J".into()),
        )
        .unwrap();
        let file = tmp.path().join("order.json");
        std::fs::write(
            &file,
            r#"{"order": "A-1", "positions": [{"pos": 1, "part": "Motor"}, {"pos": 2, "part": "Fuse"}]}"#,
        )
        .unwrap();
        s.set_model_variable(JSON_VAR, "Data").unwrap();
        let ctx = seized_core::action::ActionContext::from([
            ("File".to_string(), file.display().to_string()),
            ("Component".to_string(), "J.F".to_string()),
        ]);
        s.actions
            .clone()
            .execute_via(
                seized_core::action::Channel::Script,
                &mut s,
                "config.import_json",
                &mut ctx.clone(),
            )
            .unwrap();
        let f = seized_core::config_action::named(s.config_doc().unwrap(), "J.F")
            .unwrap()
            .id;
        let part = s
            .evaluate_config_formula(
                f,
                "=$Data.get('json').get('positions').select(x|x.get('pos') = 2).first.get('part')",
            )
            .unwrap();
        assert_eq!(part, Datum::Str("Fuse".into()));
    }

    #[test]
    fn the_lookup_scenario_through_a_stylesheet() {
        // ECF-053 AC: a CSV of product sizes through the scenario's stylesheet into the map;
        // selecting C2 gives drive K21R71K4 and relay DILM7.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let template = lookup_model(&mut s, tmp.path());
        let csv = tmp.path().join("sizes.csv");
        std::fs::write(
            &csv,
            "Make;Drive;MotorProtectiveCircuitBreaker;Relay;Cable;Power\n\
             C1;K21R63K4;PKZM0-1;DILM7;3G1,5;0.25\n\
             C2;K21R71K4;PKZM0-1,6;DILM7;3G1,5;0.37\n\
             C3;K21R80K4;PKZM0-2,5;DILM9;3G2,5;0.75\n",
        )
        .unwrap();
        // The scenario's stylesheet: after the header row, a put per row whose key is the
        // first column and whose value maps the column names to the cells.
        let xsl = tmp.path().join("lookup.xsl");
        std::fs::write(
            &xsl,
            r#"<?xml version="1.0"?>
<xsl:stylesheet version="1.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform">
  <xsl:variable name="map" select="'ParameterMap1'"/>
  <xsl:variable name="headerEnd" select="1"/>
  <xsl:template match="/">
    <fragment>
      <parameter name="{$map}"><value><hashMap>
        <xsl:for-each select="xmlTable/row[@number &gt; $headerEnd]">
          <xsl:variable name="row" select="."/>
          <put><key value="{col[@number=1]}"/><value><hashMap>
            <xsl:for-each select="/xmlTable/row[@number=$headerEnd]/col">
              <xsl:variable name="n" select="@number"/>
              <put key="{.}" value="{$row/col[@number=$n]}"/>
            </xsl:for-each>
          </hashMap></value></put>
        </xsl:for-each>
      </hashMap></value></parameter>
    </fragment>
  </xsl:template>
</xsl:stylesheet>"#,
        )
        .unwrap();
        let r = s.import_config_table(
            &csv,
            &Scheme::File(xsl),
            Some(&template),
            ';',
            &ImportInto::Project("Sizes".into()),
        );
        if let Err(e) = r {
            // Without xsltproc the refusal names the processor (ADR-0179).
            assert!(e.contains("xsltproc"), "{e}");
            return;
        }
        let f = seized_core::config_action::named(s.config_doc().unwrap(), "Sizes.F")
            .unwrap()
            .id;
        s.set_config_value(f, "Make", "C2").unwrap();
        assert_eq!(value(&s, "Sizes.F", "Drive"), Datum::Str("K21R71K4".into()));
        assert_eq!(value(&s, "Sizes.F", "Relay"), Datum::Str("DILM7".into()));
    }
}
