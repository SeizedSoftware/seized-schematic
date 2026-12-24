//! Thermal design and enclosure weight in the application (T8.28, ADR-0142; spec MFG-041,
//! MFG-042, MFG-043, MFG-045, AUTO-036, API-053~): the commands, the 3D power density view
//! and the actions CalcEnclosureWeight, CreateEngravingText and ExportEnclosureMachiningAml.

use std::path::PathBuf;

use eframe::egui;
use seized_core::action::{ActionContext, ActionError, ActionRegistry, Param};
use seized_core::command::Change;
use seized_core::enclosure_weight as ew;
use seized_core::format::Choice;
use seized_core::layout_space;
use seized_core::object::ObjectId;
use seized_core::thermal as th;
use seized_core::thermal_air as air;
use seized_core::value::Value;
use seized_geom::view3d::{Mesh, v3};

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

/// Which of the airflow views are on (MFG-041).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AirViews {
    pub flow: bool,
    pub cooled: bool,
    pub reserved: bool,
}

const COLD: [f32; 4] = [0.15, 0.4, 0.95, 1.0];
const WARM: [f32; 4] = [0.9, 0.2, 0.1, 1.0];
const COOLED: [f32; 4] = [0.3, 0.6, 1.0, 0.25];
const RESERVED: [f32; 4] = [1.0, 0.6, 0.1, 0.3];

/// The airflow views' meshes for layout space `space` (MFG-041).
pub fn air_meshes(
    doc: &seized_core::object::Document,
    space: ObjectId,
    views: AirViews,
) -> Vec<Mesh> {
    let mut out = Vec::new();
    if views.flow {
        for a in air::airflow(doc, space) {
            let color = if a.cold { COLD } else { WARM };
            let along = a.to - a.from;
            let size = along.length();
            // Two strokes back from the tip, square to the line.
            let dir = along.normalized();
            let across = [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0)]
                .map(|x| x.cross(dir))
                .into_iter()
                .max_by(|p, q| p.length().total_cmp(&q.length()));
            let side = across.unwrap_or_default().normalized() * (size * 0.22);
            let back = a.to - dir * (size * 0.3);
            for end in [a.from, back + side, back - side] {
                out.extend(crate::routing3d_ui::bar(end, a.to, size * 0.07, color));
            }
        }
    }
    for o in seized_core::placement3d::items_in(doc, space) {
        let cooled = views.cooled.then(|| air::cooled(doc, o)).flatten();
        let reserved = views.reserved.then(|| air::reserved(doc, o)).flatten();
        for (zone, color) in [(cooled, COOLED), (reserved, RESERVED)] {
            let Some(z) = zone else { continue };
            let mut m = Mesh::cuboid(z.min, z.max, color);
            for p in &mut m.positions {
                *p = z.at.apply(*p);
            }
            out.push(m);
        }
    }
    out
}

/// The Calculate total power dissipation dialog (MFG-042).
#[derive(Debug, Clone, PartialEq)]
pub struct PowerDialog {
    /// Of the project: voltage, frequency and simultaneity factor.
    voltage: i64,
    frequency: i64,
    factor: f64,
    /// The fields of the other layout spaces too.
    whole_project: bool,
    rows: Vec<PowerRow>,
    error: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
struct PowerRow {
    of: th::FieldRow,
    on: bool,
    name: String,
    space: String,
    /// As in [`th::TEMPERATURES`]; none was entered where empty.
    temperatures: [Option<f64>; 4],
    situation: Option<i64>,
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

const NO_FIELD: &str = "No placement lies in an air-conditioning field: give an enclosure or mounting panel a field number";

impl PowerDialog {
    fn shows(&self, r: &PowerRow, state: &AppState) -> bool {
        self.whole_project || r.of.space == state.view3d.layout_space
    }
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
            return Err(NO_FIELD.into());
        }
        let changes = th::calculate(doc, only);
        self.commit_computed("Calculate total power dissipation", changes)?;
        Ok(fields
            .iter()
            .filter(|f| only.is_none_or(|o| o.contains(&f.field)))
            .map(|f| (f.field, f.total))
            .collect())
    }

    /// The dialog of Calculate total power dissipation (MFG-042), with the project's and the
    /// enclosures' data as they are.
    pub fn power_dialog(&self) -> Result<PowerDialog, String> {
        let s = self.session().ok_or("no project is open")?;
        let doc = &s.doc;
        let rows = th::field_rows(doc);
        if rows.is_empty() {
            return Err(NO_FIELD.into());
        }
        let open = self.view3d.layout_space;
        let here = |r: &th::FieldRow| open.is_some() && r.space == open;
        let whole_project = !rows.iter().any(here);
        let rows = rows
            .into_iter()
            .map(|r| {
                let o = doc.get(r.item);
                let of = |key| o.and_then(|o| th::number(o, key));
                let space = r.space.and_then(|id| doc.get(id));
                PowerRow {
                    on: whole_project || here(&r),
                    name: self.item_name_3d(r.item),
                    space: space.map(layout_space::label).unwrap_or_default(),
                    temperatures: th::TEMPERATURES.map(|(key, _)| of(key)),
                    situation: of(th::SITUATION_KEY).map(|v| v as i64),
                    of: r,
                }
            })
            .collect();
        let project = doc.get(self.project.as_ref().ok_or("no project is open")?.root);
        let of = |key| project.and_then(|o| th::number(o, key)).unwrap_or(0.0);
        Ok(PowerDialog {
            voltage: of(th::VOLTAGE_KEY) as i64,
            frequency: of(th::FREQUENCY_KEY) as i64,
            factor: th::project_factor(doc),
            whole_project,
            rows,
            error: None,
        })
    }

    /// OK of the dialog: what was entered is stored, then the fields chosen are calculated
    /// and reported.
    fn run_power_dialog(&mut self, d: &PowerDialog) -> Result<(), String> {
        let p = self.project.as_ref().ok_or("no project is open")?;
        let doc = &p.session.doc;
        let mut entered = vec![
            (p.root, th::VOLTAGE_KEY, Some(Value::Int(d.voltage))),
            (p.root, th::FREQUENCY_KEY, Some(Value::Int(d.frequency))),
            (
                p.root,
                th::PROJECT_SIMULTANEITY_KEY,
                Some(Value::Dec(d.factor)),
            ),
        ];
        for r in &d.rows {
            let item = r.of.item;
            for ((key, _), t) in th::TEMPERATURES.iter().zip(r.temperatures) {
                entered.push((item, key, t.map(Value::Dec)));
            }
            entered.push((item, th::SITUATION_KEY, r.situation.map(Value::Int)));
        }
        // Zero is what a project without the value has.
        let zero =
            |v: &Option<Value>| matches!(v, Some(Value::Int(0))) || *v == Some(Value::Dec(0.0));
        let changes: Vec<Change> = entered
            .into_iter()
            .filter(|(id, key, v)| {
                let now = doc.get(*id).and_then(|o| o.get(key));
                now != v.as_ref() && !(now.is_none() && zero(v) && *id == p.root)
            })
            .map(|(id, key, value)| Change::SetProp {
                id,
                key: key.into(),
                slot: 0,
                value,
            })
            .collect();
        if !changes.is_empty() {
            self.commit_3d("Calculate total power dissipation", changes)?;
        }
        let shown = d.rows.iter().filter(|r| r.on && d.shows(r, self));
        let mut fields: Vec<i64> = shown.map(|r| r.of.field).collect();
        fields.dedup();
        if fields.is_empty() {
            return Err("Choose the air-conditioning fields to calculate".into());
        }
        let totals = self.calculate_power_dissipation(Some(&fields))?;
        let field = self.i18n.tr("Air-conditioning field").to_string();
        self.thermal_report = Some(ThermalReport {
            title: "Total power dissipation".into(),
            lines: totals
                .iter()
                .map(|(f, w)| format!("{field} {f}: {w:.1} W"))
                .collect(),
        });
        Ok(())
    }

    /// Enclosures placed before their size was kept with them get it from their model, so
    /// that the connections routed in them count (MFG-045).
    fn measure_enclosures(&mut self) -> Result<(), String> {
        let p = self.project.as_ref().ok_or("no project is open")?;
        let doc = &p.session.doc;
        let mut changes = Vec::new();
        for e in ew::enclosures(doc) {
            let hash = e.text(seized_core::placement3d::MODEL_KEY);
            if hash.is_empty() || seized_core::collision3d::stored_bounds(doc, e).is_some() {
                continue;
            }
            let bounds = match self.models3d.get(hash) {
                Some(m) => m.bounds(),
                None => seized_store::models::load(&p.path, hash)?.bounds(),
            };
            if let Some((_, hi)) = bounds {
                let size = format!("{},{},{}", hi.x, hi.y, hi.z);
                let key = seized_core::mechanics3d::ENCLOSURE_SIZE_KEY;
                changes.push(Change::set(e.id, key, Value::Text(size)));
            }
        }
        if changes.is_empty() {
            return Ok(());
        }
        self.commit_computed("Calculate total enclosure weight", changes)
    }

    /// Calculate total enclosure weight (MFG-045): every enclosure's total; their totals.
    pub fn calculate_enclosure_weights(&mut self) -> Result<Vec<(String, f64)>, String> {
        self.measure_enclosures()?;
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
        // A project that is not open means the current one.
        let project = given("PROJECTPATH")
            .and_then(|name| self.open_project_named(name))
            .or_else(|| given("DATABASEID").and_then(|id| self.open_project_with_id(id)));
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
        let given = |name: &str| c.get(name).map(str::trim).filter(|t| !t.is_empty());
        let project = match (given("PROJECTNAME"), given("DATABASEID")) {
            (Some(name), _) => Some(match self.open_project_named(name) {
                Some(path) => path,
                // Opened for the calculation and closed again.
                None => Some(PathBuf::from(name))
                    .filter(|p| p.exists())
                    .ok_or_else(|| crate::actions::fail(format!("There is no project {name}")))?,
            }),
            (None, Some(id)) => {
                Some(self.open_project_with_id(id).ok_or_else(|| {
                    crate::actions::fail(format!("No open project has the id {id}"))
                })?)
            }
            _ => None,
        };
        let Some(path) = project else {
            return self.weigh_enclosures(c);
        };
        self.with_project(&path, |s| {
            s.weigh_enclosures(c).map_err(|e| match e {
                ActionError::Failed(e) => e,
                e => e.to_string(),
            })
        })
        .map_err(ActionError::Failed)
    }

    /// The path of the open project with the id `id`.
    fn open_project_with_id(&self, id: &str) -> Option<PathBuf> {
        let mut open = self.open_projects();
        open.find(|p| p.root.to_string() == id)
            .map(|p| p.path.clone())
    }

    /// The work of CalcEnclosureWeight in the current project.
    fn weigh_enclosures(&mut self, c: &mut ActionContext) -> Result<(), ActionError> {
        let fail = crate::actions::fail;
        self.measure_enclosures().map_err(fail)?;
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

/// The Calculate total power dissipation dialog (MFG-042).
pub fn power_window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.power_dialog.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut answer = None;
    egui::Window::new(i.tr("Calculate total power dissipation"))
        .collapsible(false)
        .show(ctx, |ui| {
            egui::Grid::new("power_project")
                .num_columns(2)
                .show(ui, |ui| {
                    let mut field = |label: &str, w: egui::DragValue<'_>| {
                        let l = ui.label(i.tr(label));
                        ui.add(w).labelled_by(l.id);
                        ui.end_row();
                    };
                    let voltage = egui::DragValue::new(&mut d.voltage).range(0..=1500);
                    field("Voltage", voltage.suffix(" V"));
                    let frequency = egui::DragValue::new(&mut d.frequency).range(0..=400);
                    field("Frequency", frequency.suffix(" Hz"));
                    let factor = egui::DragValue::new(&mut d.factor).range(0.0..=1.0);
                    field("Simultaneity factor", factor.speed(0.01));
                });
            let everywhere = i.tr("Display all fields in the project");
            ui.checkbox(&mut d.whole_project, everywhere);
            let (whole, open) = (d.whole_project, state.view3d.layout_space);
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .show(ui, |ui| {
                    egui::Grid::new("power_fields")
                        .striped(true)
                        .show(ui, |ui| {
                            for h in ["Air-conditioning field", "Item", "Layout space"] {
                                ui.strong(i.tr(h));
                            }
                            for (_, h) in th::TEMPERATURES {
                                ui.strong(i.tr(h));
                            }
                            for h in ["Installation situation", "Power dissipation"] {
                                ui.strong(i.tr(h));
                            }
                            ui.end_row();
                            for r in &mut d.rows {
                                if !whole && r.of.space != open {
                                    continue;
                                }
                                ui.checkbox(&mut r.on, r.of.field.to_string());
                                ui.label(&r.name);
                                ui.label(&r.space);
                                for t in &mut r.temperatures {
                                    let mut v = t.unwrap_or(0.0);
                                    let text = t.is_none().then_some("");
                                    let field = egui::DragValue::new(&mut v).range(-60.0..=120.0);
                                    let field =
                                        field.suffix(" °C").custom_formatter(move |v, _| {
                                            text.map_or_else(|| format!("{v}"), str::to_string)
                                        });
                                    if ui.add(field).changed() {
                                        *t = Some(v);
                                    }
                                }
                                let mut code = r.situation.unwrap_or(0);
                                let name = |c: i64| {
                                    let found = th::Situation::ALL.iter().find(|s| s.code() == c);
                                    found.map_or("", |s| i.tr(s.name()))
                                };
                                egui::ComboBox::from_id_salt(("situation", r.of.item))
                                    .selected_text(name(code))
                                    .show_ui(ui, |ui| {
                                        for s in th::Situation::ALL {
                                            ui.selectable_value(
                                                &mut code,
                                                s.code(),
                                                i.tr(s.name()),
                                            );
                                        }
                                    });
                                if code != 0 {
                                    r.situation = Some(code);
                                }
                                ui.label(format!("{:.1} W", r.of.total));
                                ui.end_row();
                            }
                        });
                });
            ui.small(i.tr(ORIENTATION));
            if let Some(e) = &d.error {
                ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
            }
            answer = crate::app::ok_cancel(ui, &i, "OK");
        });
    match answer {
        Some(false) => return,
        Some(true) => match state.run_power_dialog(&d) {
            Ok(()) => return,
            Err(e) => d.error = Some(e),
        },
        None => {}
    }
    state.power_dialog = Some(d);
}

const ORIENTATION: &str =
    "Orientation values only: the cooling must be verified by the assembly manufacturer";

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
            ui.small(i.tr(ORIENTATION));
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
                su::subdirectories_ui(ui, &i, output, by, false);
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
            "Calculate each placement's power dissipation and the total of the air-conditioning fields chosen",
        )
        .ui_only(),
        |s: &mut AppState, _| {
            s.power_dialog = Some(s.power_dialog().map_err(ActionError::Failed)?);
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
    r.register(
        ActionDef::new(
            "view.airflow_3d",
            "Airflow directions",
            "Show where the placements of the open layout space draw in and blow out air",
        )
        .ui_only(),
        |s: &mut AppState, _| {
            s.view3d.air.flow = !s.view3d.air.flow;
            Ok(())
        },
    );
    r.register(
        ActionDef::new(
            "view.cooled_area_3d",
            "Air-conditioned areas",
            "Show how far the climate control units' cold air reaches",
        )
        .ui_only(),
        |s: &mut AppState, _| {
            s.view3d.air.cooled = !s.view3d.air.cooled;
            Ok(())
        },
    );
    r.register(
        ActionDef::new(
            "view.airflow_area_3d",
            "Areas reserved for airflow",
            "Show the areas to keep free for the airflow",
        )
        .ui_only(),
        |s: &mut AppState, _| {
            s.view3d.air.reserved = !s.view3d.air.reserved;
            Ok(())
        },
    );
    for id in [
        "view.airflow_3d",
        "view.cooled_area_3d",
        "view.airflow_area_3d",
        "tools.power_dissipation",
        "tools.power_distribution_check",
        "tools.enclosure_weight",
        "view.power_density_3d",
    ] {
        r.enabled_when(id, AppState::has_project);
    }
    const WEIGHT: &[Param] = &[
        Param::optional(
            "PROJECTNAME",
            "The project by file or name; one that is not open is opened and closed again",
            "",
        ),
        Param::optional(
            "DATABASEID",
            "The id of an open project, where PROJECTNAME is empty",
            "",
        ),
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
    use seized_store::project_file::OpenMode;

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

    #[test]
    fn fields_are_calculated_with_the_inputs_of_the_dialog() {
        // MFG-042: the open layout space's fields with their inputs; those of the others when
        // asked for.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = crate::actions::tests::test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let body = seized_core::mechanics3d::EnclosureType::Body;
        let mut enclosures = Vec::new();
        for field in [1, 2] {
            let space = s.new_layout_space().unwrap();
            let e = s.place_enclosure(space, (800.0, 300.0, 1000.0), body);
            let e = e.unwrap();
            assert!(s.power_dialog().is_err() == (field == 1));
            let c = vec![Change::set(e, th::FIELD_KEY, Value::Int(field))];
            s.commit_3d("field", c).unwrap();
            enclosures.push((space, e));
        }
        s.open_layout_space(enclosures[0].0).unwrap();
        let mut d = s.power_dialog().unwrap();
        assert_eq!(
            d.rows.iter().map(|r| r.on).collect::<Vec<_>>(),
            [true, false]
        );
        d.voltage = 230;
        d.factor = 0.8;
        d.rows[0].temperatures[2] = Some(35.0);
        d.rows[0].situation = Some(th::Situation::SingleWall.code());
        // Nothing gives off heat yet.
        assert!(s.run_power_dialog(&d).is_err());
        let doc = &s.session().unwrap().doc;
        let enclosure = doc.get(enclosures[0].1).unwrap();
        assert_eq!(th::number(enclosure, th::TEMPERATURES[2].0), Some(35.0));
        assert_eq!(th::number(enclosure, th::SITUATION_KEY), Some(2.0));
        assert!(enclosure.get(th::TEMPERATURES[0].0).is_none());
        assert_eq!(th::project_factor(doc), 0.8);
        assert_eq!(s.power_dialog().unwrap().voltage, 230);
    }

    #[test]
    fn a_project_that_is_not_open_is_weighed_and_closed_again() {
        // AUTO-036: ProjectName opens the project for the calculation; it keeps the totals.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = crate::actions::tests::test_state(tmp.path());
        s.create_project(tmp.path(), "Closed").unwrap();
        let space = s.new_layout_space().unwrap();
        let body = seized_core::mechanics3d::EnclosureType::Body;
        let e = s.place_enclosure(space, (800.0, 300.0, 1000.0), body);
        let e = e.unwrap();
        // As it was placed before enclosures kept their size.
        let key = seized_core::mechanics3d::ENCLOSURE_SIZE_KEY;
        let c = Change::SetProp {
            id: e,
            key: key.into(),
            slot: 0,
            value: None,
        };
        s.commit_3d("size", vec![c]).unwrap();
        let closed = s.project.as_ref().unwrap().path.clone();
        s.close_project();
        s.create_project(tmp.path(), "Open").unwrap();
        let mut c = ActionContext::from([("PROJECTNAME", closed.to_str().unwrap())]);
        s.run_action(Some(Channel::CommandLine), "CalcEnclosureWeight", &mut c)
            .unwrap();
        assert_eq!(s.project.as_ref().unwrap().name(), "Open");
        assert!(s.others.is_empty());
        s.make_current(&closed).unwrap_err();
        s.open_project(&closed, OpenMode::Default).unwrap();
        let o = s.session().unwrap().doc.get(e).unwrap().clone();
        assert_eq!(th::number(&o, ew::TOTAL_KEY), Some(0.0));
        assert_eq!(o.text(key), "800,300,1000");
        let mut c = ActionContext::from([("PROJECTNAME", "Nowhere")]);
        let none = s.run_action(Some(Channel::CommandLine), "CalcEnclosureWeight", &mut c);
        assert!(none.is_err());
    }
}
