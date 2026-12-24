//! Thermal design and enclosure weight in the application (T8.28, ADR-0142; spec MFG-041,
//! MFG-042, MFG-043, MFG-045, AUTO-036, API-053~): the commands, the 3D power density view
//! and the actions CalcEnclosureWeight, CreateEngravingText and ExportEnclosureMachiningAml.

use std::path::PathBuf;

use eframe::egui;
use seized_core::action::{ActionContext, ActionError, ActionRegistry, Param};
use seized_core::enclosure_weight as ew;
use seized_core::object::ObjectId;
use seized_core::thermal as th;
use seized_geom::view3d::Mesh;

use crate::export3d_scheme_ui::{self as su, Chosen, Pending};
use crate::export3d_ui::{Written, write_all};
use crate::state::AppState;
use seized_core::export3d::scheme as sc;
use seized_core::machining::{Named, Output};

/// The density classes' colours (MFG-041), coolest first.
pub const DENSITY_COLORS: [[f32; 4]; 5] = [
    [0.2, 0.4, 0.9, 0.45],
    [0.2, 0.8, 0.8, 0.45],
    [0.3, 0.8, 0.3, 0.45],
    [0.95, 0.75, 0.1, 0.45],
    [0.9, 0.15, 0.1, 0.45],
];

/// The power density view's meshes for layout space `space` (MFG-041): every placement with
/// a density as a translucent box in its class's colour.
pub fn density_meshes(doc: &seized_core::object::Document, space: ObjectId) -> Vec<Mesh> {
    seized_core::placement3d::items_in(doc, space)
        .into_iter()
        .filter_map(|o| {
            let d = th::density(doc, o)?;
            let (lo, hi) = ew::world_box(doc, o)?;
            Some(Mesh::cuboid(
                lo,
                hi,
                DENSITY_COLORS[usize::from(th::density_class(d))],
            ))
        })
        .collect()
}

/// The thermal results window's content.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ThermalReport {
    pub title: String,
    pub lines: Vec<String>,
}

/// The production-planning export dialog (MFG-019, NEWS-019).
pub struct ProductionDialog {
    scheme: Chosen<Output>,
    /// The target file typed; empty takes the scheme's name.
    file: String,
    whole_project: bool,
    asking: Option<Pending>,
    message: Option<Result<String, String>>,
}

impl AppState {
    fn commit_computed(
        &mut self,
        label: &str,
        changes: Vec<seized_core::command::Change>,
    ) -> Result<(), String> {
        let label = self.i18n.tr(label).to_string();
        // Computed results: read-only to users, written as a system change.
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit_system(&label, changes)
            .map_err(|e| e.to_string())
    }

    /// Calculate total power dissipation (MFG-042) for `only` (every field when none); each
    /// field's total, by field.
    pub fn calculate_power_dissipation(
        &mut self,
        only: Option<&[i64]>,
    ) -> Result<Vec<(i64, f64)>, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let fields = th::fields(doc);
        if fields.is_empty() {
            return Err(
                "No placement lies in an air-conditioning field: give an enclosure or mounting panel a field number"
                    .into(),
            );
        }
        let changes = th::calculate(doc, only);
        self.commit_computed("Calculate total power dissipation", changes)?;
        Ok(fields
            .iter()
            .filter(|f| only.is_none_or(|o| o.contains(&f.field)))
            .map(|f| (f.field, f.total))
            .collect())
    }

    /// Calculate total enclosure weight (MFG-045): every enclosure's total; their totals.
    pub fn calculate_enclosure_weights(&mut self) -> Result<Vec<(String, f64)>, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let totals: Vec<(String, f64)> = ew::enclosures(doc)
            .iter()
            .map(|e| {
                (
                    seized_core::devices3d::label(doc, e),
                    ew::weight(doc, e).total,
                )
            })
            .collect();
        let changes = ew::calculate(doc);
        self.commit_computed("Calculate total enclosure weight", changes)?;
        Ok(totals)
    }

    /// CreateEngravingText (AUTO-036): every cable's engraving text; how many.
    pub fn create_engraving_texts(&mut self, complete: bool) -> Result<usize, String> {
        let c = self.completion();
        let st = seized_core::page::PageStructure::from_settings(&self.settings)?;
        let ends = seized_core::cable::Ends::from_settings(&self.settings);
        let lang = self.display_format().lang;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = ew::engraving_changes(doc, &c, &st, ends, complete, &lang);
        let n = changes.len();
        let label = self.i18n.tr("Create engraving text").to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit(&label, changes)
            .map_err(|e| e.to_string())?;
        Ok(n)
    }

    /// ExportEnclosureMachiningAml (AUTO-036) and the production-planning export (MFG-019,
    /// NEWS-019): the machining list of the enclosures of every layout space, or of those
    /// selected in the navigator, as AutomationML; how many enclosures it holds.
    pub fn enclosure_machining_aml(&self, whole_project: bool) -> Result<(usize, String), String> {
        use seized_core::machining as mc;
        let p = self.project.as_ref().ok_or("no project is open")?;
        let doc = &p.session.doc;
        // NEWS-019: the layout spaces chosen in the navigator, else the open one.
        let spaces: Vec<ObjectId> = if self.layout_space_selection.is_empty() {
            self.view3d.layout_space.into_iter().collect()
        } else {
            self.layout_space_selection.clone()
        };
        let enclosures: Vec<&seized_core::object::Object> = ew::enclosures(doc)
            .into_iter()
            .filter(|e| {
                whole_project
                    || seized_core::placement3d::layout_space_of(doc, e)
                        .is_some_and(|s| spaces.contains(&s))
            })
            .collect();
        if enclosures.is_empty() {
            return Err(
                "Select layout spaces with enclosures, or apply to the entire project".into(),
            );
        }
        let zero = mc::Zero::of(&self.settings);
        let lists: Vec<(String, mc::List)> = enclosures
            .iter()
            .map(|e| {
                let items = mc::selection(doc, &[e.id], false);
                (
                    seized_core::devices3d::label(doc, e),
                    // MFG-019: undefined and process-engineering parts never go out.
                    mc::fields(doc, &items, zero).for_production(doc),
                )
            })
            .collect();
        let out: Vec<seized_io::aml::Enclosure<'_>> = lists
            .iter()
            .map(|(name, l)| seized_io::aml::Enclosure {
                name: name.clone(),
                fields: l.fields.iter().collect(),
            })
            .collect();
        Ok((
            out.len(),
            seized_io::aml::machining(&self.project_name(), &out, self.env.now()),
        ))
    }

    /// The file the production dialog writes (MFG-019).
    fn production_file(&self, d: &ProductionDialog) -> Result<Written, String> {
        let p = self.project.as_ref().ok_or("no project is open")?;
        let output = &d.scheme.values;
        let named = Named {
            objects: p.session.doc.get(p.root).into_iter().collect(),
            label: self.project_name(),
        };
        let mut path = PathBuf::from(&output.paths(&[named], "aml", &self.display_format())[0]);
        let typed = d.file.trim();
        if !typed.is_empty() {
            path.set_file_name(crate::export3d_ui::with_extension(typed, "aml"));
        }
        let (_, text) = self.enclosure_machining_aml(d.whole_project)?;
        Ok((self.export_base(None, output).join(path), text.into_bytes()))
    }

    /// The production planning dialog with scheme `scheme` (MFG-019).
    fn production_dialog(&self, scheme: &str) -> Result<ProductionDialog, String> {
        let mut chosen = Chosen::new(self, sc::MACHINING_GROUP, sc::shipped_machining());
        chosen.select(self, scheme)?;
        Ok(ProductionDialog {
            scheme: chosen,
            file: String::new(),
            whole_project: false,
            asking: None,
            message: None,
        })
    }

    /// ExportEnclosureMachiningAml (AUTO-036, API-052): an open project's enclosures into one
    /// file; without a file name the dialog opens, which also asks before a file is replaced.
    fn enclosure_aml_action(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        let given = |name: &str| c.get(name).map(str::trim).filter(|t| !t.is_empty());
        let by_id = |id: &str| {
            let others = self.others.iter().map(|o| &o.project);
            let mut open = self.project.iter().chain(others);
            open.find(|p| p.root.to_string() == id)
                .map(|p| p.path.clone())
        };
        // A project that is not open means the current one.
        let project = given("PROJECTPATH")
            .and_then(|name| self.open_project_named(name))
            .or_else(|| given("DATABASEID").and_then(by_id));
        if let Some(path) = project {
            self.make_current(&path).map_err(ActionError::Failed)?;
        }
        let whole_project = c.get("WHOLEPROJECT") != Some("0");
        let mut d = self
            .production_dialog(given("CONFIGSCHEME").unwrap_or_default())
            .map_err(ActionError::Failed)?;
        d.whole_project = whole_project;
        let Some(file) = given("FILENAME").map(PathBuf::from) else {
            self.production_dialog = Some(d);
            return Ok(());
        };
        let (n, text) = self
            .enclosure_machining_aml(whole_project)
            .map_err(ActionError::Failed)?;
        let files = vec![(file, text.into_bytes())];
        if c.get("OVERWRITE") == Some("1") {
            write_all(files).map_err(ActionError::Failed)?;
        } else if let Err(pending) = Pending::write(files).map_err(ActionError::Failed)? {
            d.asking = Some(pending);
            self.production_dialog = Some(d);
            return Ok(());
        }
        self.status = format!("{n} {}", self.i18n.tr("enclosures exported"));
        Ok(())
    }

    /// CalcEnclosureWeight (AUTO-036, API-053~): all cabinets written, or with `Cabinet` one
    /// cabinet's total returned as `TotalWeight` and nothing written.
    fn calc_enclosure_weight_action(&mut self, c: &mut ActionContext) -> Result<(), ActionError> {
        let fail = crate::actions::fail;
        if let Some(id) = c.get("CABINET").filter(|t| !t.trim().is_empty()) {
            let doc = &self
                .session()
                .ok_or_else(|| fail("no project is open".into()))?
                .doc;
            let e = ObjectId::parse(id.trim())
                .and_then(|u| doc.get(u))
                .filter(|o| ew::enclosures(doc).iter().any(|e| e.id == o.id))
                .ok_or_else(|| fail(format!("{id} is no enclosure")))?;
            let total = ew::weight(doc, e).total;
            c.set("TOTALWEIGHT", format!("{total}"));
            return Ok(());
        }
        let totals = self.calculate_enclosure_weights().map_err(fail)?;
        self.status = format!(
            "{} {}",
            totals.len(),
            self.i18n.tr("enclosure weights calculated")
        );
        Ok(())
    }
}

/// The thermal results window.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(r) = state.thermal_report.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    egui::Window::new(i.tr(&r.title))
        .id(egui::Id::unique("thermal_results"))
        .open(&mut open)
        .show(ctx, |ui| {
            if r.lines.is_empty() {
                ui.label(i.tr("No messages"));
            }
            for l in &r.lines {
                ui.label(l);
            }
            ui.separator();
            ui.small(i.tr(
                "Orientation values only: the cooling must be verified by the assembly manufacturer",
            ));
        });
    if open {
        state.thermal_report = Some(r);
    }
}

/// The files written, a line each.
pub(crate) fn shown(files: &[PathBuf]) -> String {
    files
        .iter()
        .map(|f| f.display().to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

/// The production-planning export window (MFG-019, NEWS-019): the layout spaces selected in the
/// navigator, or every one with *Apply to entire project*.
pub fn production_window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.production_dialog.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let mut run = false;
    egui::Window::new(i.tr("Production planning"))
        .open(&mut open)
        .show(ctx, |ui| {
            ui.label(format!(
                "{}: {}",
                i.tr("Source"),
                state.export_source(d.whole_project)
            ));
            if let Err(e) = d.scheme.bar(ui, &i, state) {
                d.message = Some(Err(e));
            }
            su::directory_ui(ui, &i, &mut d.scheme.values);
            ui.collapsing(i.tr("Scheme settings"), |ui| {
                let by = &[seized_core::props::class::PROJECT];
                let output = &mut d.scheme.values;
                su::naming_ui(ui, &i, "File names", "Project name", &mut output.naming, by);
                su::subdirectories_ui(ui, &i, output, by);
            });
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Target file"));
                ui.text_edit_singleline(&mut d.file)
                    .labelled_by(l.id)
                    .on_hover_text(i.tr("Empty takes the name of the scheme"));
            });
            ui.checkbox(&mut d.whole_project, i.tr("Apply to entire project"));
            run = ui.button(i.tr("Export")).clicked();
            match d.asking.as_ref().and_then(|p| p.ui(ui, &i)) {
                Some(true) => {
                    if let Some(p) = d.asking.take() {
                        d.message = Some(p.overwrite().map(|f| shown(&f)));
                    }
                }
                Some(false) => d.asking = None,
                None => {}
            }
            match &d.message {
                Some(Ok(m)) => {
                    ui.label(m);
                }
                Some(Err(e)) => {
                    ui.colored_label(egui::Color32::RED, e);
                }
                None => {}
            }
        });
    if run {
        (d.asking, d.message) = (None, None);
        match state
            .production_file(&d)
            .and_then(|f| Pending::write(vec![f]))
        {
            Ok(Ok(files)) => d.message = Some(Ok(shown(&files))),
            Ok(Err(pending)) => d.asking = Some(pending),
            Err(e) => d.message = Some(Err(e)),
        }
    }
    if open {
        state.production_dialog = Some(d);
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    use seized_core::action::ActionDef;
    r.register(
        ActionDef::new(
            "file.export_production_planning",
            "Production planning…",
            "Export the enclosure machining of the selected layout spaces as AutomationML",
        ),
        |s: &mut AppState, _| {
            let d = s.production_dialog("").map_err(ActionError::Failed)?;
            s.production_dialog = Some(d);
            Ok(())
        },
    );
    r.register(
        ActionDef::new(
            "tools.power_dissipation",
            "Calculate total power dissipation",
            "Calculate each placement's power dissipation and the total of every air-conditioning field",
        ),
        |s: &mut AppState, _| {
            let totals = s
                .calculate_power_dissipation(None)
                .map_err(ActionError::Failed)?;
            s.thermal_report = Some(ThermalReport {
                title: "Total power dissipation".into(),
                lines: totals
                    .iter()
                    .map(|(f, w)| format!("{} {f}: {w:.1} W", s.i18n.tr("Air-conditioning field")))
                    .collect(),
            });
            Ok(())
        },
    );
    r.register(
        ActionDef::new(
            "tools.power_distribution_check",
            "Check power dissipation distribution",
            "Report air-conditioning fields whose upper or lower half carries at least 25 % more power dissipation",
        ),
        |s: &mut AppState, _| {
            let doc = &s
                .session()
                .ok_or_else(|| ActionError::Failed("no project is open".into()))?
                .doc;
            s.thermal_report = Some(ThermalReport {
                title: "Power dissipation distribution".into(),
                lines: th::distribution(doc),
            });
            Ok(())
        },
    );
    r.register(
        ActionDef::new(
            "tools.enclosure_weight",
            "Calculate total enclosure weight",
            "Calculate every enclosure's total weight from its parts, lengths and routed connections",
        ),
        |s: &mut AppState, _| {
            let totals = s
                .calculate_enclosure_weights()
                .map_err(ActionError::Failed)?;
            let doc = &s
                .session()
                .ok_or_else(|| ActionError::Failed("no project is open".into()))?
                .doc;
            let mut lines: Vec<String> = totals
                .iter()
                .map(|(n, w)| format!("{n}: {w:.1} kg"))
                .collect();
            lines.extend(ew::checks(doc).into_iter().map(|(_, m)| m));
            s.thermal_report = Some(ThermalReport {
                title: "Total enclosure weight".into(),
                lines,
            });
            Ok(())
        },
    );
    r.register(
        ActionDef::new(
            "view.power_density_3d",
            "Power dissipation density",
            "Colour the placements of the open layout space by power dissipation per footprint",
        ),
        |s: &mut AppState, _| {
            s.view3d.power_density = !s.view3d.power_density;
            Ok(())
        },
    );
    for id in [
        "tools.power_dissipation",
        "tools.power_distribution_check",
        "tools.enclosure_weight",
        "view.power_density_3d",
    ] {
        r.enabled_when(id, AppState::has_project);
    }
    const WEIGHT: &[Param] = &[
        Param::optional("PROJECTNAME", "The project; the open one when empty", ""),
        Param::optional(
            "CABINET",
            "One enclosure's id: its total is returned as TotalWeight and not stored",
            "",
        ),
    ];
    r.register(
        ActionDef::new(
            "CalcEnclosureWeight",
            "Calculate total enclosure weight",
            "Calculate every enclosure's total weight, or return one enclosure's",
        )
        .params(WEIGHT)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.calc_enclosure_weight_action(c),
    );
    const ENGRAVING: &[Param] = &[Param::optional(
        "COMPLETE",
        "1 keeps equal location identifiers; 0 (default) drops every shared leading identifier",
        "0",
    )
    .one_of(&["0", "1"])];
    r.register(
        ActionDef::new(
            "CreateEngravingText",
            "Create engraving text",
            "Write every cable's engraving text from the device tags of its source and target",
        )
        .params(ENGRAVING)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| {
            let n = s
                .create_engraving_texts(c.get("COMPLETE") == Some("1"))
                .map_err(ActionError::Failed)?;
            s.status = format!("{n} {}", s.i18n.tr("engraving texts written"));
            Ok(())
        },
    );
    const AML: &[Param] = &[
        Param::optional(
            "PROJECTPATH",
            "An open project by file or name; the current one when empty or not open",
            "",
        ),
        Param::optional(
            "DATABASEID",
            "The id of an open project, instead of PROJECTPATH",
            "",
        ),
        Param::optional(
            "FILENAME",
            "The AutomationML file to write; the export dialog opens when empty",
            "",
        ),
        Param::optional(
            "OVERWRITE",
            "1 replaces an existing file; 0 (default) asks in the export dialog",
            "0",
        )
        .one_of(&["0", "1"]),
        Param::optional(
            "CONFIGSCHEME",
            "The export scheme of the dialog; Default when empty",
            "",
        ),
        Param::optional(
            "WHOLEPROJECT",
            "1 (default) every layout space; 0 those selected in the layout space navigator",
            "1",
        )
        .one_of(&["0", "1"]),
    ];
    r.register(
        ActionDef::new(
            "ExportEnclosureMachiningAml",
            "Enclosure machining (AutomationML)",
            "Export the enclosures' machining data as AutomationML",
        )
        .params(AML)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.enclosure_aml_action(c),
    );
    for id in [
        "file.export_production_planning",
        "CalcEnclosureWeight",
        "CreateEngravingText",
        "ExportEnclosureMachiningAml",
    ] {
        r.enabled_when(id, AppState::has_project);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::action::Channel;

    #[test]
    fn enclosure_weight_actions_store_all_or_return_one() {
        // API-053 AC: all-cabinets mode stores weights; single mode leaves the property alone.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = crate::actions::tests::test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let space = s.new_layout_space().unwrap();
        let enc = s
            .place_enclosure(
                space,
                (800.0, 300.0, 1000.0),
                seized_core::mechanics3d::EnclosureType::Body,
            )
            .unwrap();
        let stored =
            |s: &AppState| th::number(s.session().unwrap().doc.get(enc).unwrap(), ew::TOTAL_KEY);
        let mut c = ActionContext::from([("CABINET", enc.to_string().as_str())]);
        s.run_action(Some(Channel::CommandLine), "CalcEnclosureWeight", &mut c)
            .unwrap();
        assert_eq!(c.get("TOTALWEIGHT"), Some("0"));
        assert!(stored(&s).is_none(), "single mode stores nothing");
        let mut c = ActionContext::new();
        s.run_action(Some(Channel::CommandLine), "CalcEnclosureWeight", &mut c)
            .unwrap();
        assert_eq!(stored(&s), Some(0.0));
        // The AutomationML export writes a file.
        let file = tmp.path().join("out.aml");
        let mut c = ActionContext::from([("FILENAME", file.to_str().unwrap())]);
        s.run_action(
            Some(Channel::CommandLine),
            "ExportEnclosureMachiningAml",
            &mut c,
        )
        .unwrap();
        assert!(
            std::fs::read_to_string(&file)
                .unwrap()
                .contains("<InternalElement")
        );
        // NEWS-019 AC: two of three layout spaces selected, the box off: only those two.
        let spaces: Vec<ObjectId> = (0..2)
            .map(|_| {
                let space = s.new_layout_space().unwrap();
                s.place_enclosure(
                    space,
                    (600.0, 300.0, 800.0),
                    seized_core::mechanics3d::EnclosureType::Body,
                )
                .unwrap();
                space
            })
            .collect();
        s.layout_space_selection = spaces.clone();
        let names: Vec<String> = {
            let doc = &s.session().unwrap().doc;
            ew::enclosures(doc)
                .into_iter()
                .map(|e| {
                    (
                        seized_core::placement3d::layout_space_of(doc, e),
                        seized_core::devices3d::label(doc, e),
                    )
                })
                .filter(|(sp, _)| sp.is_some_and(|sp| spaces.contains(&sp)))
                .map(|(_, n)| n)
                .collect()
        };
        let (n, text) = s.enclosure_machining_aml(false).unwrap();
        assert_eq!(n, 2);
        assert_eq!(
            text.matches("RefBaseSystemUnitPath=\"SeizedSchematicMachining/Enclosure\"")
                .count(),
            2
        );
        for n in &names {
            assert!(text.contains(&format!("Name=\"{n}\"")));
        }
        assert_eq!(s.enclosure_machining_aml(true).unwrap().0, 3);
        // Power dissipation without fields is refused; the density view toggles.
        assert!(s.calculate_power_dissipation(None).is_err());
    }
}
