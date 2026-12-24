//! Wire fabrication export in the application (T8.10, T14.10, ADR-0122, ADR-0241; spec
//! RTE-033, RTE-034, RTE-035, API-052, AUTO-035~): the export dialog and its result, the
//! `exportProductionWiring` action, the files written and the export state committed.

use std::path::PathBuf;

use eframe::egui;
use seized_core::action::{ActionContext, ActionError, Param};
use seized_core::object::ObjectId;
use seized_core::scheme::SchemeSet;
use seized_core::wirefab::{self as wf, Machine, Scheme};

use crate::i18n::I18n;
use crate::state::AppState;
use crate::widgets::text_field;
use crate::wirefab_machine_ui as machine_ui;

/// The machines that are switched on, by setting (RTE-033).
pub const MACHINE_SETTINGS: [(Machine, &str); 6] = seized_core::wirefab::MACHINE_SETTINGS;

/// The dialogs of wire fabrication that are open.
#[derive(Default)]
pub struct WirefabUi {
    pub export: Option<ExportDialog>,
    pub report: Option<Report>,
    pub machine: Option<machine_ui::MachineDialog>,
    pub removal: Option<machine_ui::RemovalDialog>,
    pub categories: Option<machine_ui::CategoriesDialog>,
}

/// The export dialog (RTE-034).
#[derive(Debug, Clone, PartialEq)]
pub struct ExportDialog {
    pub machine: Machine,
    /// The machine scheme, by name; its folder and file name start the two fields.
    pub scheme: String,
    /// The language of the program's routing direction texts.
    pub language: String,
    pub directory: String,
    pub file_name: String,
    pub reexport: bool,
    /// The connections selected; every one when `entire_project`.
    pub selection: Vec<ObjectId>,
    pub entire_project: bool,
    pub error: Option<String>,
}

/// One export run's request (RTE-034, API-052).
#[derive(Debug, Clone, PartialEq)]
pub struct WireExport {
    pub machine: Machine,
    /// The machine scheme by name; the shipped one when empty.
    pub scheme: String,
    /// Overrides the scheme's folder.
    pub directory: Option<PathBuf>,
    /// Overrides the scheme's file name (ignored for fixed names).
    pub file_name: Option<String>,
    /// Export manufactured wirings again (RTE-034).
    pub reexport: bool,
    /// The connections to export; every routed one when none.
    pub only: Option<Vec<ObjectId>>,
    /// The language of routing directions the scheme does not name; the program's when none.
    pub language: Option<String>,
}

/// What an export run did (RTE-033: the result dialog's content).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    pub machine: String,
    pub scheme: String,
    /// The output folder.
    pub directory: PathBuf,
    pub files: Vec<PathBuf>,
    pub exported: usize,
    pub not_exported: Vec<(String, String)>,
}

impl AppState {
    /// The machine's scheme set: shipped default and the user's (ADR-0122).
    pub fn wire_fabrication_schemes(&self, machine: Machine) -> SchemeSet {
        let mut set = SchemeSet::new(&machine.group(), Scheme::shipped(machine).to_values());
        let user = self.env.user();
        let _ = seized_store::scheme_store::load(&mut set, &self.config, &user, None);
        set.default_label = Some(machine.shipped_name());
        set
    }

    /// The machine's scheme exported with last, by name (RTE-034): `Default` at first.
    pub fn wire_fabrication_scheme_name(&self, machine: Machine) -> String {
        let used = self.settings.text(wf::SCHEMES_SETTING).to_string();
        let mut pairs = used.split(';').filter_map(|p| p.split_once('='));
        let name = pairs.find(|(m, _)| *m == machine.key()).map(|(_, n)| n);
        name.unwrap_or(seized_core::scheme::DEFAULT_SCHEME)
            .to_string()
    }

    /// Keeps the scheme `machine` is exported with.
    fn use_wire_fabrication_scheme(&mut self, machine: Machine, name: &str) -> Result<(), String> {
        let schemes: Vec<String> = Machine::ALL
            .into_iter()
            .map(|m| match m == machine {
                true => (m, name.to_string()),
                false => (m, self.wire_fabrication_scheme_name(m)),
            })
            .filter(|(_, n)| n != seized_core::scheme::DEFAULT_SCHEME)
            .map(|(m, n)| format!("{}={n}", m.key()))
            .collect();
        let value = seized_core::value::Value::Text(schemes.join(";"));
        self.set_setting(wf::SCHEMES_SETTING, value)
    }

    /// The machine's scheme in use: the shipped one when it is gone.
    pub fn wire_fabrication_scheme(&self, machine: Machine) -> Scheme {
        self.wire_fabrication_schemes(machine)
            .get(&self.wire_fabrication_scheme_name(machine))
            .and_then(|s| Scheme::from_values(&s.values))
            .unwrap_or_else(|| Scheme::shipped(machine))
    }

    /// The machines switched on (RTE-033).
    pub fn wire_machines(&self) -> Vec<Machine> {
        let on = |(m, key): (Machine, &str)| self.settings.bool(key).then_some(m);
        MACHINE_SETTINGS.into_iter().filter_map(on).collect()
    }

    /// Wire fabrication export (RTE-033, RTE-034): the files written, the exported wires
    /// recorded so they are not repeated without re-export.
    pub fn export_wire_fabrication(&mut self, req: &WireExport) -> Result<Report, String> {
        let set = self.wire_fabrication_schemes(req.machine);
        let missing = || format!("There is no wire fabrication scheme {}", req.scheme);
        let name = set.find(&req.scheme).ok_or_else(missing)?;
        let scheme = set
            .get(name)
            .and_then(|s| Scheme::from_values(&s.values))
            .ok_or_else(missing)?;
        let language = req.language.as_deref().unwrap_or(self.i18n.lang());
        let directions =
            ["Up", "Down", "Left", "Right"].map(|d| crate::i18n::translate(language, d));
        let mut scheme = scheme.with_directions(directions.each_ref().map(String::as_str));
        if let Some(f) = req.file_name.as_ref().filter(|f| !f.trim().is_empty()) {
            scheme.file_name = f.trim().to_string();
        }
        let p = self.project.as_ref().ok_or("no project is open")?;
        let doc = &p.session.doc;
        let c = self.completion();
        let wires = wf::wires(doc, req.only.as_deref(), self.wire_rules(), &c);
        let out = wf::export(doc, &wires, &scheme, req.reexport);
        let base = match &req.directory {
            Some(d) => d.clone(),
            None => PathBuf::from(self.project_path_vars().expand_reference(&scheme.path)),
        };
        // Komax: one file per subdirectory from properties (RTE-035); others one file.
        let mut groups: std::collections::BTreeMap<String, Vec<wf::Wire>> = Default::default();
        let root = doc.get(p.root);
        for w in &out.rows {
            let sub = if scheme.machine == Machine::KomaxZeta && !scheme.subdirectories.is_empty() {
                scheme.subdirectory(w.space.and_then(|id| doc.get(id)), root)
            } else {
                String::new()
            };
            groups.entry(sub).or_default().push(w.clone());
        }
        let mut files = Vec::new();
        for (sub, rows) in &groups {
            let dir = if sub.is_empty() {
                base.clone()
            } else {
                base.join(sub)
            };
            std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            let file = dir.join(scheme.full_file_name());
            let bytes = if scheme.machine == Machine::Generic {
                seized_io::wirefab::generic_list(&scheme, rows)
            } else {
                seized_io::wirefab::machine_file(&scheme, rows)
            };
            std::fs::write(&file, bytes).map_err(|e| format!("{}: {e}", file.display()))?;
            files.push(file);
        }
        let report = Report {
            machine: scheme.machine.label().to_string(),
            scheme: set.label(name).to_string(),
            directory: base,
            files,
            exported: out.rows.len(),
            not_exported: out
                .not_exported
                .iter()
                .map(|(w, why)| {
                    (
                        format!(
                            "{}:{} - {}:{}",
                            w.source, w.source_point, w.target, w.target_point
                        ),
                        why.clone(),
                    )
                })
                .collect(),
        };
        let label = self.i18n.tr("Wire fabrication").to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit_system(&label, out.state)
            .map_err(|e| e.to_string())?;
        Ok(report)
    }

    /// `exportProductionWiring` (AUTO-035~, API-052).
    fn export_production_wiring_action(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        let fail = crate::actions::fail;
        let kind = c.get("MACHINETYPE").unwrap_or_default();
        let machine = Machine::ALL
            .into_iter()
            .find(|m| {
                m.key().eq_ignore_ascii_case(kind)
                    || m.label().eq_ignore_ascii_case(kind)
                    || m.shipped_name().eq_ignore_ascii_case(kind)
            })
            .ok_or_else(|| fail(format!("Unknown machine type {kind}")))?;
        let req = WireExport {
            machine,
            scheme: c.get("MACHINENAME").unwrap_or_default().to_string(),
            directory: c
                .get("TARGETDIRECTORY")
                .filter(|d| !d.is_empty())
                .map(PathBuf::from),
            file_name: c.get("FILENAME").map(str::to_string),
            reexport: c.get("MULTIPLECONNECTIONS") == Some("1"),
            only: (c.get("USESELECTION") == Some("1")).then(|| self.selected_connections_3d()),
            language: Some(match c.get("LANGUAGE").filter(|l| !l.trim().is_empty()) {
                None => "de".into(),
                Some(l) => language_of(l).map_err(fail)?,
            }),
        };
        if req.only.is_some() && c.get("PROJECTNAME").is_some_and(|p| !p.trim().is_empty()) {
            return Err(fail(
                "UseSelection applies to the open project only: leave out ProjectName".into(),
            ));
        }
        let report = self.export_wire_fabrication(&req).map_err(fail)?;
        self.status = format!(
            "{}: {} {}",
            report.machine,
            report.exported,
            self.i18n.tr("connections exported")
        );
        Ok(())
    }
}

/// The language of the program's dialogs that `text` names, such as `de` or `de_DE`.
fn language_of(text: &str) -> Result<String, String> {
    let code = text.trim().split(['_', '-']).next().unwrap_or_default();
    let code = code.to_lowercase();
    if I18n::is_available(&code) {
        Ok(code)
    } else {
        Err(format!("The program has no language {text}"))
    }
}

/// The export dialog (RTE-034).
pub fn export_window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.wirefab_ui.export.take() else {
        return;
    };
    let i = state.i18n.clone();
    let vars = state.project_path_vars();
    let machines = state.wire_machines();
    let (mut answer, mut choose, mut details) = (None, false, false);
    egui::Window::new(i.tr("Export wire fabrication data"))
        .id(egui::Id::unique("wirefab_export"))
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            egui::Grid::new("wirefab_export_fields").show(ui, |ui| {
                let l = ui.label(i.tr("Machine"));
                let before = d.machine;
                crate::widgets::choice(ui, "wirefab_export_machine", i.tr(before.label()), |ui| {
                    for m in &machines {
                        ui.selectable_value(&mut d.machine, *m, i.tr(m.label()));
                    }
                })
                .labelled_by(l.id);
                ui.end_row();
                if d.machine != before {
                    d.show(state, d.machine);
                }
                let set = state.wire_fabrication_schemes(d.machine);
                let l = ui.label(i.tr("Scheme"));
                ui.horizontal(|ui| {
                    let mut chosen = None;
                    let shown = set.label(&d.scheme).to_string();
                    crate::widgets::choice(ui, "wirefab_export_scheme", &shown, |ui| {
                        for s in set.iter() {
                            let on = s.name == d.scheme;
                            if ui.selectable_label(on, set.label(&s.name)).clicked() {
                                chosen = Some(s.name.clone());
                            }
                        }
                    })
                    .labelled_by(l.id);
                    if let Some(n) = chosen {
                        d.take(state, &n);
                    }
                    details = ui
                        .button("…")
                        .on_hover_text(i.tr("Edit the machine's schemes"))
                        .accessible_name(i.tr("Edit the machine's schemes"))
                        .clicked();
                });
                ui.end_row();
                let l = ui.label(i.tr("Language")).on_hover_text(
                    i.tr("For the texts of routing directions the scheme does not name"),
                );
                let name = crate::help::language_name;
                let shown = name(&d.language).to_string();
                crate::widgets::choice(ui, "wirefab_language", &shown, |ui| {
                    for code in I18n::languages() {
                        ui.selectable_value(&mut d.language, code.to_string(), name(code));
                    }
                })
                .labelled_by(l.id);
                ui.end_row();
                let fixed = d.machine.fixed_file_name();
                let l = ui.label(i.tr("File name"));
                match fixed {
                    Some(name) => ui
                        .label(name)
                        .on_hover_text(i.tr("The manufacturer fixes this name")),
                    None => {
                        ui.horizontal(|ui| {
                            ui.add(text_field(&mut d.file_name, 200.0))
                                .labelled_by(l.id);
                            ui.label(format!(".{}", d.machine.extension()))
                        })
                        .inner
                    }
                };
                ui.end_row();
            });
            choose = machine_ui::folder_row(ui, &i, &vars, "File path", &mut d.directory);
            ui.checkbox(&mut d.reexport, i.tr("Export manufactured wirings again"))
                .on_hover_text(i.tr("Off: only wires not exported yet"));
            ui.add_enabled(
                !d.selection.is_empty(),
                egui::Checkbox::new(&mut d.entire_project, i.tr("Apply to entire project")),
            );
            if !d.entire_project {
                let n = d.selection.len();
                ui.label(format!("{n} {}", i.tr("connections selected")));
            }
            if let Some(e) = &d.error {
                ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
            }
            // Enter and Escape are the open scheme dialog's, not this window's.
            let front = state.wirefab_ui.machine.is_none();
            answer = ui
                .add_enabled_ui(front, |ui| crate::app::ok_cancel(ui, &i, "OK"))
                .inner
                .filter(|_| front);
        });
    if choose {
        let start = vars.expand_reference(&d.directory);
        if let Some(folder) = state.picker.pick_folder(std::path::Path::new(&start)) {
            d.directory = folder.display().to_string();
        }
    }
    if details {
        state.open_machine_dialog(d.machine, &d.scheme);
    }
    match answer {
        Some(false) => return,
        Some(true) => match state.run_export_dialog(&d) {
            Ok(report) => {
                state.wirefab_ui.report = Some(report);
                return;
            }
            Err(e) => d.error = Some(e),
        },
        None => {}
    }
    state.wirefab_ui.export = Some(d);
}

impl ExportDialog {
    /// Shows `machine` with the scheme it was exported with last.
    fn show(&mut self, state: &AppState, machine: Machine) {
        self.machine = machine;
        self.take(state, &state.wire_fabrication_scheme_name(machine));
    }

    /// Takes scheme `name` with its folder and file name; the shipped one when it is gone.
    fn take(&mut self, state: &AppState, name: &str) {
        let set = state.wire_fabrication_schemes(self.machine);
        let found = set
            .get(name)
            .and_then(|s| Scheme::from_values(&s.values).map(|v| (s.name.clone(), v)));
        let shipped = || {
            let name = seized_core::scheme::DEFAULT_SCHEME.to_string();
            (name, Scheme::shipped(self.machine))
        };
        let (name, scheme) = found.unwrap_or_else(shipped);
        self.scheme = name;
        self.directory = scheme.path;
        self.file_name = scheme.file_name;
    }
}

impl AppState {
    /// Opens the export dialog (RTE-034) for `machine` over the connections `selection`.
    pub fn open_wire_export(&mut self, machine: Machine, selection: Vec<ObjectId>) {
        let mut d = ExportDialog {
            machine,
            scheme: String::new(),
            language: self.i18n.lang().to_string(),
            directory: String::new(),
            file_name: String::new(),
            reexport: false,
            entire_project: selection.is_empty(),
            selection,
            error: None,
        };
        d.show(self, machine);
        self.wirefab_ui.export = Some(d);
    }

    /// OK of the export dialog: what the run did.
    pub fn run_export_dialog(&mut self, d: &ExportDialog) -> Result<Report, String> {
        if !self.wire_machines().contains(&d.machine) {
            return Err("This machine is switched off in the company settings".into());
        }
        let folder = self.project_path_vars().expand_reference(&d.directory);
        let report = self.export_wire_fabrication(&WireExport {
            machine: d.machine,
            scheme: d.scheme.clone(),
            directory: Some(PathBuf::from(folder)),
            file_name: Some(d.file_name.clone()),
            reexport: d.reexport,
            only: (!d.entire_project).then(|| d.selection.clone()),
            language: Some(d.language.clone()),
        })?;
        self.use_wire_fabrication_scheme(d.machine, &d.scheme)?;
        // RTE-033: the system messages keep what was not exported.
        for (wire, why) in &report.not_exported {
            self.log_message(
                seized_store::system_log::modules::EXPORT,
                1,
                seized_store::system_log::Severity::Warning,
                &format!("{}: {wire}: {why}", report.machine),
                None,
            );
        }
        Ok(report)
    }
}

/// The result of an export (RTE-033).
pub fn report_window(state: &mut AppState, ctx: &egui::Context) {
    let Some(r) = state.wirefab_ui.report.take() else {
        return;
    };
    let i = state.i18n.clone();
    let (mut open, mut done, mut messages) = (true, false, false);
    egui::Window::new(i.tr("Wire fabrication export"))
        .id(egui::Id::unique("wirefab_report"))
        .default_width(560.0)
        .open(&mut open)
        .show(ctx, |ui| {
            egui::Grid::new("wirefab_report_fields").show(ui, |ui| {
                for (name, value) in [
                    ("Format", i.tr(&r.machine).to_string()),
                    ("Scheme", r.scheme.clone()),
                    ("Output directory", r.directory.display().to_string()),
                    ("Exported connections", r.exported.to_string()),
                    ("Not exported", r.not_exported.len().to_string()),
                ] {
                    ui.label(i.tr(name));
                    ui.label(value);
                    ui.end_row();
                }
            });
            egui::ScrollArea::vertical()
                .max_height(260.0)
                .show(ui, |ui| {
                    for f in &r.files {
                        ui.label(f.display().to_string());
                    }
                    for (wire, why) in &r.not_exported {
                        let text = format!("{wire}: {}", i.tr(why));
                        ui.colored_label(ui.visuals().warn_fg_color, text);
                    }
                });
            if !r.not_exported.is_empty() {
                ui.label(i.tr("The system messages keep what was not exported."));
            }
            ui.separator();
            ui.horizontal(|ui| {
                done = ui.button(i.tr("Close")).clicked();
                messages =
                    !r.not_exported.is_empty() && ui.button(i.tr("System messages")).clicked();
            });
        });
    if messages {
        let c = &mut ActionContext::new();
        let _ = state.run_action(None, "view.system_messages", c);
    }
    if open && !done {
        state.wirefab_ui.report = Some(r);
    }
}

/// The dialogs of wire fabrication.
pub fn windows(state: &mut AppState, ctx: &egui::Context) {
    export_window(state, ctx);
    report_window(state, ctx);
    machine_ui::window(state, ctx);
    machine_ui::removal_window(state, ctx);
    machine_ui::categories_window(state, ctx);
}

pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::ActionDef;
    const PARAMS: &[Param] = &[
        Param::required(
            "MACHINETYPE",
            "generic, rittal_wt, steinhauer_pwa, cadcabel, metzner_triathlon or komax_zeta",
        ),
        Param::optional(
            "MACHINENAME",
            "The machine scheme; the shipped one when empty",
            "",
        ),
        Param::optional("TARGETDIRECTORY", "Overrides the scheme's folder", ""),
        Param::optional("FILENAME", "Overrides the scheme's file name", ""),
        Param::optional(
            "MULTIPLECONNECTIONS",
            "1 exports wires already exported again; 0 (default) only new ones",
            "0",
        )
        .one_of(&["0", "1"]),
        Param::optional("PROJECTNAME", "The project; the open one when empty", ""),
        Param::optional(
            "USESELECTION",
            "1 exports the connections of the selection; 0 (default) the whole project",
            "0",
        )
        .one_of(&["0", "1"]),
        Param::optional(
            "LANGUAGE",
            "The language of routing directions the scheme does not name, such as de_DE or en",
            "de_DE",
        ),
    ];
    r.register(
        ActionDef::new(
            "tools.wire_fabrication",
            "Wire fabrication…",
            "Export the routed wires of the selection or the project for a wire processing machine",
        )
        .ui_only(),
        |s: &mut AppState, _| {
            let machine = s.wire_machines().first().copied();
            let machine = machine.ok_or_else(|| {
                crate::actions::fail(
                    "Every machine is switched off in the company settings".to_string(),
                )
            })?;
            let selection = s.selected_connections_3d();
            s.open_wire_export(machine, selection);
            Ok(())
        },
    );
    r.enabled_when("tools.wire_fabrication", AppState::has_project);
    r.register(
        ActionDef::new(
            "tools.wire_removal_list",
            "Removal list…",
            "List the exported wires whose connections were deleted or changed since",
        )
        .ui_only(),
        |s: &mut AppState, _| {
            s.wirefab_ui.removal = Some(Default::default());
            Ok(())
        },
    );
    r.enabled_when("tools.wire_removal_list", AppState::has_project);
    r.register(
        ActionDef::new(
            "exportProductionWiring",
            "Wire fabrication",
            "Export the routed wires for wire fabrication: the generic wires parts list or a machine's file",
        )
        .params(PARAMS)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.export_production_wiring_action(c),
    );
    r.enabled_when("exportProductionWiring", AppState::has_project);
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::action::Channel;

    #[test]
    fn the_action_exports_once_and_again_only_on_request() {
        // API-052 AC: two runs with MultipleConnections 0 export nothing new the second time.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, _, _) = crate::routing3d_ui::routing_tests::wired(tmp.path());
        s.route_3d(None).unwrap();
        let out = tmp.path().join("out");
        let run = |s: &mut crate::actions::tests::Checked, again: &str| -> usize {
            let mut c = ActionContext::from([
                ("MACHINETYPE", "generic"),
                ("TARGETDIRECTORY", out.to_str().unwrap()),
                ("MULTIPLECONNECTIONS", again),
            ]);
            s.run_action(Some(Channel::CommandLine), "exportProductionWiring", &mut c)
                .unwrap();
            let text = std::fs::read(out.join("Wires.txt")).unwrap_or_default();
            // ANSI, but the test's values are ASCII.
            let text = String::from_utf8_lossy(&text).into_owned();
            let rows = text.lines().count().saturating_sub(1);
            let _ = std::fs::remove_file(out.join("Wires.txt"));
            rows
        };
        assert_eq!(run(&mut s, "0"), 1);
        assert_eq!(run(&mut s, "0"), 0, "nothing new: no file");
        assert_eq!(run(&mut s, "1"), 1);
        // A Komax scheme with folders from the layout space name.
        let mut komax = Scheme::shipped(Machine::KomaxZeta);
        komax.subdirectories = vec![
            wf::DirPart::Text("Cabinet ".into()),
            wf::DirPart::Property(seized_core::layout_space::NAME_KEY.into()),
            wf::DirPart::Separator,
            wf::DirPart::Text("Wires".into()),
        ];
        let mut set = s.wire_fabrication_schemes(Machine::KomaxZeta);
        set.create(
            "Line 1",
            "",
            seized_core::scheme::SchemeOrigin::User,
            komax.to_values(),
        )
        .unwrap();
        s.save_scheme_set(&set).unwrap();
        let report = s
            .export_wire_fabrication(&WireExport {
                machine: Machine::KomaxZeta,
                scheme: "Line 1".into(),
                directory: Some(out.clone()),
                file_name: None,
                reexport: false,
                only: None,
                language: None,
            })
            .unwrap();
        assert_eq!(report.exported, 1);
        assert_eq!(
            report.files,
            [out.join("Cabinet 1").join("Wires").join("Wires.csv")]
        );
        assert!(report.files[0].is_file());
        assert_eq!(report.scheme, "Line 1");
        // API-052: the selection alone, a scheme by its maker's name, a language that exists.
        let run = |s: &mut crate::actions::tests::Checked, more: &[(&str, &str)]| {
            let mut c = ActionContext::from([
                ("MACHINETYPE", "Komax"),
                ("MACHINENAME", "komax"),
                ("TARGETDIRECTORY", out.to_str().unwrap()),
                ("MULTIPLECONNECTIONS", "1"),
            ]);
            for (k, v) in more {
                c.set(k, *v);
            }
            s.run_action(Some(Channel::CommandLine), "exportProductionWiring", &mut c)
                .map(|()| s.status.clone())
        };
        assert!(
            run(&mut s, &[("USESELECTION", "0")])
                .unwrap()
                .contains(" 1 ")
        );
        s.connection_nav.selected.clear();
        s.selection3d.clear();
        s.layout_space_selection.clear();
        s.view3d.layout_space = None;
        assert!(
            run(&mut s, &[("USESELECTION", "1")])
                .unwrap()
                .contains(" 0 ")
        );
        assert!(run(&mut s, &[("LANGUAGE", "xx_XX")]).is_err());
        assert!(run(&mut s, &[("USESELECTION", "1"), ("PROJECTNAME", "P")]).is_err());
    }
}
