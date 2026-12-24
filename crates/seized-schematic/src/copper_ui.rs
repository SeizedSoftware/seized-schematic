//! Copper busbars in the application (ADR-0127, ADR-0252; spec MFG-021…MFG-029): the Busbar
//! (bending) dialog, the copper rail window of the selected rail and the bending tables. The
//! commands in the 3D view are in `copper_commands3d_ui`.

use eframe::egui;
use seized_core::action::{ActionError, ActionRegistry};
use seized_core::command::Change;
use seized_core::copper as cu;
use seized_core::copper_rail::{Rail, Style};
use seized_core::object::{Object, ObjectId};
use seized_core::outline::Kind;
use seized_core::value::Value;

use crate::copper_commands3d_ui::{Copper, Ready};
use crate::parts_editor::PartsEditor;
use crate::state::AppState;
use crate::tools3d_ui::Command;

/// The Busbar (bending) dialog (MFG-024). It keeps its inputs from one busbar to the next.
#[derive(Debug, Default)]
pub struct CopperPlace {
    pub open: bool,
    pub part: String,
    /// The form file's name in the macros folder.
    pub form: String,
    pub radius: f64,
    pub style: Style,
    chooser: Option<Box<PartsEditor>>,
    error: Option<String>,
}

/// A part's cross-section and delivery length from the parts database (MFG-023).
fn part_section(part: &Object) -> (f64, f64, f64) {
    let dec = |k: &str| match part.get(k) {
        Some(Value::Dec(d) | Value::Coord(d)) => *d,
        Some(Value::Int(i)) => *i as f64,
        _ => 0.0,
    };
    (
        dec(seized_core::part_data::WIDTH_KEY),
        dec("part.depth"),
        dec("part.delivery_length"),
    )
}

/// Whether part `o` is a busbar rail (MFG-023).
fn is_rail_part(o: &Object) -> bool {
    use seized_core::parts::{GROUP_KEY, SUBGROUP_KEY};
    o.text(GROUP_KEY) == "busbars" && o.text(SUBGROUP_KEY) == "rail"
}

impl AppState {
    fn copper_part(&self, number: &str) -> Result<&Object, String> {
        let db = self.parts.as_ref().ok_or("No parts database is open")?;
        seized_core::parts::find(&db.session.doc, number.trim(), "")
            .ok_or_else(|| format!("The parts database has no part {number}"))
    }

    /// The bent busbar in part `number`'s 3D macro, with whether it is prefabricated
    /// (MFG-024): the macro then gives the section, the form and the radius.
    fn copper_of_macro(&self, number: &str) -> Option<(Rail, bool)> {
        use seized_core::macros::Kind as MacroKind;
        let part = self.copper_part(number).ok()?;
        let (path, letter) = self.macro_location(&seized_core::part_macro::graphical(part)?);
        if MacroKind::of_path(&path) != Some(MacroKind::Layout3d) {
            return None;
        }
        let stored = crate::macro3d_ui::read_macro(&path, letter).ok()?;
        let o = stored.objects.iter().find(|o| cu::is(o))?;
        Some((cu::rail(o)?, cu::prefabricated(o)))
    }

    /// The busbar the dialog describes (MFG-024).
    fn copper_ready(&self, d: &CopperPlace) -> Result<Ready, String> {
        let part = d.part.trim().to_string();
        if part.is_empty() {
            return Err("Choose the busbar's part".into());
        }
        if let Some((rail, prefabricated)) = self.copper_of_macro(&part) {
            rail.check()?;
            return Ok(Ready {
                rail,
                part,
                prefabricated,
            });
        }
        let o = self.copper_part(&part)?;
        let (mut width, mut thickness, delivery) = part_section(o);
        if width <= 0.0 || thickness <= 0.0 {
            // A straight rail's 3D macro has the section too.
            let body = self.part_body(o).map(|b| b.size);
            let (w, _, t) = body.ok_or("The part has no width and depth to bend a busbar from")?;
            (width, thickness) = (w, t);
        }
        if d.form.trim().is_empty() {
            return Err("Choose the busbar's form".into());
        }
        if d.radius <= 0.0 {
            return Err("The bending radius is positive".into());
        }
        let path = seized_store::outline_file::path_of(&self.macros_dir, d.form.trim(), Kind::Form);
        let form = seized_store::outline_file::load(&path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Ready {
            rail: cu::rail_of_form(&form, d.radius, d.style, (width, thickness), delivery)?,
            part,
            prefabricated: false,
        })
    }

    /// The radii used so far, for the dialog's list: of the busbars placed and of the bending
    /// tables.
    fn copper_radii(&self) -> Vec<f64> {
        let tables = self.bending_tables().tables;
        let mut v: Vec<f64> = tables.iter().flat_map(|t| t.radii.clone()).collect();
        if let Some(s) = self.session() {
            let rails = s
                .doc
                .of_class(seized_core::function::CLASS)
                .filter_map(cu::rail);
            v.extend(rails.flat_map(|r| {
                (0..r.bends().len())
                    .map(|k| r.bend_radius(k))
                    .collect::<Vec<_>>()
            }));
        }
        v.sort_by(f64::total_cmp);
        v.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
        v
    }

    /// Takes hold of the busbar the dialog describes and places it with the mouse.
    pub fn start_copper_busbar(&mut self, d: &CopperPlace) -> Result<(), String> {
        self.tools3d.copper.ready = Some(self.copper_ready(d)?);
        self.start_tool3d(Command::Copper(Copper::Place))
    }

    /// The company's bending tables (MFG-028).
    pub fn bending_tables(&self) -> seized_core::bending::Tables {
        seized_core::bending::Tables::of(&self.settings.text(seized_core::bending::TABLES_SETTING))
    }

    /// Stores the company's bending tables (MFG-028). Rails keep their lengths until Update
    /// part placements.
    pub fn save_bending_tables(&mut self, t: &seized_core::bending::Tables) -> Result<(), String> {
        self.set_setting(
            seized_core::bending::TABLES_SETTING,
            Value::Text(t.to_text()),
        )
    }

    /// Update part placements (MFG-029): every rail's corrected length from the tables. The
    /// number of rails without one.
    pub fn update_copper_lengths(&mut self) -> Result<usize, String> {
        let tables = self.bending_tables();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = seized_core::bending::update_all(doc, &tables);
        self.commit_3d("Update part placements", changes)?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        Ok(doc
            .of_class(seized_core::function::CLASS)
            .filter(|o| cu::is(o) && seized_core::bending::length(o).is_none())
            .count())
    }

    /// Selects the rails of copper bundle `bundle` (MFG-025).
    pub fn select_copper_bundle(&mut self, bundle: ObjectId, add: bool) {
        let rails = self.session().map(|s| cu::rails_of(&s.doc, bundle));
        let ids: Vec<ObjectId> = rails.into_iter().flatten().map(|o| o.id).collect();
        self.select_3d(&ids, add);
    }
}

/// The Busbar (bending) window.
pub fn place_window(state: &mut AppState, ctx: &egui::Context) {
    if !state.copper_place.open {
        return;
    }
    let mut d = std::mem::take(&mut state.copper_place);
    let i = state.i18n.clone();
    let mut answer = None;
    let mut choose = false;
    let forms = form_files(&state.macros_dir);
    let radii = state.copper_radii();
    let from_macro = state.copper_of_macro(&d.part);
    egui::Window::new(i.tr("Busbar (bending)"))
        .collapsible(false)
        .show(ctx, |ui| {
            egui::Grid::new("copper_place")
                .num_columns(2)
                .show(ui, |ui| {
                    let label = ui.label(i.tr("Part number"));
                    ui.horizontal(|ui| {
                        ui.text_edit_singleline(&mut d.part).labelled_by(label.id);
                        let button = egui::Button::new("…");
                        choose = ui
                            .add(button)
                            .accessible_name(i.tr("Choose part"))
                            .clicked();
                    });
                    ui.end_row();
                    ui.label(i.tr("Form"));
                    ui.add_enabled_ui(from_macro.is_none(), |ui| {
                        egui::ComboBox::from_id_salt("copper_form")
                            .selected_text(&d.form)
                            .width(200.0)
                            .show_ui(ui, |ui| {
                                for f in &forms {
                                    ui.selectable_value(&mut d.form, f.clone(), f);
                                }
                            });
                    });
                    ui.end_row();
                    let label = ui.label(i.tr("Bending radius"));
                    ui.add_enabled_ui(from_macro.is_none(), |ui| {
                        ui.horizontal(|ui| {
                            let field = egui::DragValue::new(&mut d.radius).range(0.0..=1000.0);
                            ui.add(field.suffix(" mm")).labelled_by(label.id);
                            egui::ComboBox::from_id_salt("copper_radius")
                                .selected_text("")
                                .width(20.0)
                                .show_ui(ui, |ui| {
                                    for r in &radii {
                                        ui.selectable_value(&mut d.radius, *r, format!("{r} mm"));
                                    }
                                });
                        });
                    });
                    ui.end_row();
                    ui.label("");
                    ui.add_enabled_ui(from_macro.is_none(), |ui| {
                        ui.horizontal(|ui| {
                            ui.radio_value(&mut d.style, Style::Flat, i.tr("Flat bending"));
                            let edgewise = i.tr("Edgewise bending");
                            ui.radio_value(&mut d.style, Style::Edgewise, edgewise);
                        });
                    });
                    ui.end_row();
                });
            if from_macro.is_some() {
                ui.label(i.tr("The part's 3D macro gives the form and the bending radius"));
            }
            if let Some(e) = &d.error {
                ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
            }
            answer = crate::app::ok_cancel(ui, &i, "OK");
        });
    if choose {
        match state.part_chooser() {
            Ok(mut chooser) => {
                // Only busbar rails are offered, where the database has any.
                let rails: Vec<ObjectId> = state
                    .parts
                    .iter()
                    .flat_map(|db| seized_core::parts::parts(&db.session.doc))
                    .filter(|o| is_rail_part(o))
                    .map(|o| o.id)
                    .collect();
                if !rails.is_empty() {
                    chooser.view = crate::parts_editor::View::List;
                    chooser.list_only = Some(rails);
                }
                d.chooser = Some(chooser);
            }
            Err(e) => d.error = Some(e),
        }
    }
    let part = crate::parts_editor::choose_part(state, ctx, &i, "copper_part", &mut d.chooser);
    if let Some((number, _)) = part {
        d.part = number;
        d.error = None;
    }
    match answer {
        Some(true) => match state.start_copper_busbar(&d) {
            Ok(()) => (d.open, d.error) = (false, None),
            Err(e) => d.error = Some(e),
        },
        Some(false) => (d.open, d.error, d.chooser) = (false, None, None),
        None => {}
    }
    state.copper_place = d;
}

/// The names of the forms in folder `dir`.
fn form_files(dir: &std::path::Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.path().file_stem()?.to_str()?.to_string();
            let form = seized_store::outline_file::path_of(dir, &name, Kind::Form);
            (form == e.path()).then_some(name)
        })
        .collect();
    v.sort_by_key(|n| n.to_lowercase());
    v
}

/// What the copper rail window asks for, run after it is drawn.
enum Ask {
    Properties,
    BundleProperties(ObjectId),
    /// Into this bundle, or into a new one.
    Bundle(Option<ObjectId>),
    Flag(&'static str, bool),
    Radius(usize, f64),
    Unite,
}

/// The copper rail window (MFG-023, MFG-025, MFG-027, MFG-029) for rail `state.copper_edit`.
pub fn edit_window(state: &mut AppState, ctx: &egui::Context) {
    let Some(id) = state.copper_edit else { return };
    let i = state.i18n.clone();
    let tables = state.bending_tables();
    let edit = state.can_edit();
    let Some(s) = state.session() else {
        state.copper_edit = None;
        return;
    };
    let Some((o, rail)) = s.doc.get(id).and_then(|o| Some((o, cu::rail(o)?))) else {
        state.copper_edit = None;
        return;
    };
    let doc = &s.doc;
    let space = seized_core::placement3d::layout_space_of(doc, o);
    let bundles = space.map_or_else(Vec::new, |sp| cu::bundles(doc, sp));
    let bundle = cu::bundle_of(o);
    let name = |b: &Object| b.text(cu::BUNDLE_NAME_KEY).to_string();
    let prefabricated = cu::prefabricated(o);
    let mut open = true;
    let mut ask = None;
    egui::Window::new(i.tr("Copper rail"))
        .open(&mut open)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.strong(state.item_name_3d(id));
                if ui.button(i.tr("Properties")).clicked() {
                    ask = Some(Ask::Properties);
                }
            });
            ui.horizontal(|ui| {
                ui.label(i.tr("Copper bundle"));
                let shown = bundles.iter().find(|b| Some(b.id) == bundle);
                ui.add_enabled_ui(edit, |ui| {
                    egui::ComboBox::from_id_salt("copper_bundle")
                        .selected_text(shown.map(|b| name(b)).unwrap_or_default())
                        .show_ui(ui, |ui| {
                            for b in &bundles {
                                let chosen = Some(b.id) == bundle;
                                if ui.selectable_label(chosen, name(b)).clicked() && !chosen {
                                    ask = Some(Ask::Bundle(Some(b.id)));
                                }
                            }
                        });
                    if ui.button(i.tr("New")).clicked() {
                        ask = Some(Ask::Bundle(None));
                    }
                    if let Some(b) = bundle
                        && ui.button(i.tr("Copper bundle…")).clicked()
                    {
                        ask = Some(Ask::BundleProperties(b));
                    }
                });
            });
            ui.add_enabled_ui(edit, |ui| {
                for (key, label, on) in [
                    (cu::PREFABRICATED_KEY, "Prefabricated", prefabricated),
                    (
                        cu::MULTIPLE_KEY,
                        "Multiple cut-out possible",
                        matches!(o.get(cu::MULTIPLE_KEY), Some(Value::Bool(true))),
                    ),
                ] {
                    let mut now = on;
                    if ui.checkbox(&mut now, i.tr(label)).changed() {
                        ask = Some(Ask::Flag(key, now));
                    }
                }
            });
            let length = seized_core::bending::length(o);
            ui.label(format!(
                "{}: {}",
                i.tr("Unfolded length"),
                length.map_or_else(
                    || i.tr("not computed").to_string(),
                    |l| format!("{l:.1} mm")
                ),
            ));
            // MFG-029: the Bending positions.
            ui.strong(i.tr("Bending positions"));
            egui::Grid::new("copper_bends")
                .striped(true)
                .show(ui, |ui| {
                    for h in ["Bend", "Bending angle", "", "Bending radius", "Status"] {
                        ui.label(i.tr(h));
                    }
                    ui.end_row();
                    for (k, b) in seized_core::bending::bends(&rail, &tables)
                        .iter()
                        .enumerate()
                    {
                        ui.label(format!("{}", k + 1));
                        ui.label(format!("{:.1}°", b.angle));
                        ui.label(i.tr(match b.style {
                            Style::Flat => "Flat bending",
                            Style::Edgewise => "Edgewise bending",
                        }));
                        let mut r = b.radius;
                        let field = egui::DragValue::new(&mut r).range(0.1..=1000.0);
                        let field = field.suffix(" mm").update_while_editing(false);
                        if ui.add_enabled(edit && !prefabricated, field).changed() {
                            ask = Some(Ask::Radius(k, r));
                        }
                        ui.label(i.tr(&b.status));
                        ui.end_row();
                    }
                });
            if ui
                .add_enabled(edit, egui::Button::new(i.tr("Unite")))
                .on_hover_text(i.tr("An ordinary part placement, in no copper bundle"))
                .clicked()
            {
                ask = Some(Ask::Unite);
            }
        });
    let done = match ask {
        Some(Ask::Properties) => {
            state.open_properties(id, false);
            Ok(())
        }
        Some(Ask::BundleProperties(b)) => {
            state.block_properties(b);
            Ok(())
        }
        Some(Ask::Bundle(to)) => {
            let changes = state.session().map(|s| cu::rebind(&s.doc, id, to));
            state.commit_3d("Copper bundle", changes.unwrap_or_default())
        }
        Some(Ask::Flag(key, on)) => {
            state.commit_3d("Copper rail…", vec![Change::set(id, key, Value::Bool(on))])
        }
        Some(Ask::Radius(k, r)) => state.reshape_copper(id, |rail| rail.with_radius(k, r)),
        Some(Ask::Unite) => state.commit_3d("Unite", cu::unite(id)),
        None => Ok(()),
    };
    if let Err(e) = done {
        state.status = state.i18n.tr(&e).to_string();
    }
    if !open {
        state.copper_edit = None;
    }
}

/// The bending tables editor (MFG-028): the thickness, its radii and angles, the cells.
#[derive(Debug, Clone, PartialEq)]
pub struct TablesEdit {
    pub tables: seized_core::bending::Tables,
    pub thickness: usize,
    pub new_value: f64,
    pub error: Option<String>,
}

/// A line of a bending table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Line {
    Radius,
    Angle,
}

/// The menu of a table line (its place and value): its value typed anew, or none to delete it.
fn line_menu(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    (line, k, value): (Line, usize, f64),
    change: &mut Option<(Line, usize, Option<f64>)>,
) {
    let mut v = value;
    let field = egui::DragValue::new(&mut v).range(0.01..=1000.0);
    if ui.add(field.update_while_editing(false)).changed() {
        *change = Some((line, k, Some(v)));
    }
    let delete = match line {
        Line::Radius => "Delete bending radius",
        Line::Angle => "Delete bending angle",
    };
    if ui.button(i.tr(delete)).clicked() {
        *change = Some((line, k, None));
        ui.close();
    }
}

/// The bending tables window.
pub fn tables_window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.bending_tables_edit.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let mut save = false;
    egui::Window::new(i.tr("Bending tables"))
        .open(&mut open)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(i.tr("Material thickness"));
                let shown = d
                    .tables
                    .tables
                    .get(d.thickness)
                    .map_or_else(String::new, |t| format!("{} mm", t.thickness));
                egui::ComboBox::from_id_salt("bending_thickness")
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        for (k, t) in d.tables.tables.iter().enumerate() {
                            ui.selectable_value(&mut d.thickness, k, format!("{} mm", t.thickness));
                        }
                    });
                let l = ui.label(i.tr("Value"));
                ui.add(egui::DragValue::new(&mut d.new_value).range(0.0..=1000.0))
                    .labelled_by(l.id);
                let v = d.new_value;
                let mut result = Ok(());
                if ui.button(i.tr("New thickness")).clicked() {
                    result = d.tables.add_thickness(v);
                    d.thickness = d.tables.tables.len() - 1;
                }
                let k = d.thickness;
                if ui.button(i.tr("New bending radius")).clicked() {
                    result = d
                        .tables
                        .tables
                        .get_mut(k)
                        .ok_or_else(String::new)
                        .and_then(|t| t.add_radius(v));
                }
                if ui.button(i.tr("New bending angle")).clicked() {
                    result = d
                        .tables
                        .tables
                        .get_mut(k)
                        .ok_or_else(String::new)
                        .and_then(|t| t.add_angle(v));
                }
                if ui.button(i.tr("Delete thickness")).clicked() && k < d.tables.tables.len() {
                    d.tables.tables.remove(k);
                    d.thickness = 0;
                }
                if let Err(e) = result {
                    d.error = Some(e);
                }
            });
            if let Some(t) = d.tables.tables.get_mut(d.thickness) {
                egui::Grid::new("bending_cells").show(ui, |ui| {
                    ui.label(i.tr("Angle / radius"));
                    // A click on a heading changes or deletes its column or row.
                    let mut change = None;
                    for (k, r) in t.radii.iter().enumerate() {
                        ui.menu_button(format!("R{r}"), |ui| {
                            line_menu(ui, &i, (Line::Radius, k, *r), &mut change);
                        });
                    }
                    ui.end_row();
                    for (k, (a, row)) in t.angles.iter().zip(t.cells.iter_mut()).enumerate() {
                        ui.menu_button(format!("{a}°"), |ui| {
                            line_menu(ui, &i, (Line::Angle, k, *a), &mut change);
                        });
                        for cell in row.iter_mut() {
                            ui.add(egui::DragValue::new(cell).speed(0.05).suffix(" mm"));
                        }
                        ui.end_row();
                    }
                    let changed = match change {
                        Some((Line::Radius, k, v)) => t.change_radius(k, v),
                        Some((Line::Angle, k, v)) => t.change_angle(k, v),
                        None => Ok(()),
                    };
                    if let Err(e) = changed {
                        d.error = Some(e);
                    } else if change.is_some() {
                        d.error = None;
                    }
                });
            }
            if let Some(e) = &d.error {
                ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
            }
            if ui.button(i.tr("Save")).clicked() {
                save = true;
            }
        });
    if save {
        match state.save_bending_tables(&d.tables) {
            Ok(()) => {
                state.status = i
                    .tr("Bending tables saved: run Update part placements for placed busbars")
                    .to_string();
            }
            Err(e) => d.error = Some(e),
        }
    }
    if open {
        state.bending_tables_edit = Some(d);
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    r.register(
        seized_core::action::ActionDef::new(
            "settings.bending_tables",
            "Bending tables…",
            "Edit the bending tables: length corrections per material thickness, bending radius and angle",
        ),
        |s: &mut AppState, _| {
            s.bending_tables_edit = Some(TablesEdit {
                tables: s.bending_tables(),
                thickness: 0,
                new_value: 90.0,
                error: None,
            });
            Ok(())
        },
    );
    r.register(
        seized_core::action::ActionDef::new(
            "edit.update_copper_lengths",
            "Update part placements (copper)",
            "Recompute every bent busbar's unfolded length from the bending tables",
        ),
        |s: &mut AppState, _| {
            let missing = s
                .update_copper_lengths()
                .map_err(seized_core::action::ActionError::Failed)?;
            s.status = format!(
                "{missing} {}",
                s.i18n
                    .tr("busbars without a length: the bending table lacks entries")
            );
            Ok(())
        },
    );
    r.enabled_when("edit.update_copper_lengths", AppState::has_project);
    use seized_core::action::ActionDef;
    r.register(
        ActionDef::new(
            "insert.copper_busbar",
            "Busbar (bending)",
            "Place a bent copper busbar from a busbar part and a form on a mounting surface",
        )
        .ui_only(),
        |s: &mut AppState, _| {
            s.copper_place.open = true;
            if s.copper_place.radius <= 0.0 {
                s.copper_place.radius = 10.0;
            }
            Ok(())
        },
    );
    r.enabled_when("insert.copper_busbar", AppState::has_project);
    r.register(
        ActionDef::new(
            "edit.copper_rail",
            "Copper rail…",
            "The selected bent busbar's copper bundle, flags and bending radii",
        )
        .ui_only(),
        |s: &mut AppState, _| {
            let doc = &s
                .session()
                .ok_or(ActionError::Failed("no project is open".into()))?
                .doc;
            let mut rails = s.selection3d.iter().copied();
            let rail = rails.find(|id| doc.get(*id).is_some_and(cu::is));
            s.copper_edit = Some(rail.ok_or(ActionError::Failed("Select a bent busbar".into()))?);
            Ok(())
        },
    );
    r.enabled_when("edit.copper_rail", AppState::has_project);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pick3d_ui::Pick;
    use seized_core::copper_rail::{End, Side};
    use seized_core::outline::{Element, Outline};
    use seized_geom::pt;

    #[test]
    fn a_busbar_placed_from_a_part_and_a_form_and_reshaped() {
        // MFG-021 AC: form, placed rail, edit; MFG-023: a prefabricated rail refuses.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = crate::actions::tests::test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.macros_dir = tmp.path().join("macros");
        std::fs::create_dir_all(&s.macros_dir).unwrap();
        let mut form = Outline::new(Kind::Form);
        form.elements.push(Element::Polyline {
            points: vec![pt(0.0, 0.0), pt(300.0, 0.0), pt(300.0, 200.0)],
            closed: false,
            bulges: Vec::new(),
        });
        let path = seized_store::outline_file::path_of(&s.macros_dir, "L", Kind::Form);
        seized_store::outline_file::save(&path, &form, true).unwrap();
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let db = s.parts.as_mut().unwrap();
        let (part, c) =
            seized_core::parts::new_part(&db.session.doc, db.root, "CU-30x5", "").unwrap();
        db.session.commit("p", vec![c]).unwrap();
        db.session
            .commit(
                "d",
                vec![
                    Change::set(part, seized_core::part_data::WIDTH_KEY, Value::Dec(30.0)),
                    Change::set(part, "part.depth", Value::Dec(5.0)),
                    Change::set(part, "part.delivery_length", Value::Dec(2000.0)),
                ],
            )
            .unwrap();
        let space = s.new_layout_space().unwrap();
        s.place_free_panel(space, (800.0, 600.0, 3.0)).unwrap();
        let doc = &s.session().unwrap().doc;
        let surface = crate::devices3d_ui::surfaces(doc, space)[0].0;
        // Opening the parts database set the macros folder from the settings again.
        s.macros_dir = tmp.path().join("macros");
        s.open_layout_space(space).unwrap();
        let mut d = CopperPlace {
            part: "CU-30x5".into(),
            radius: 10.0,
            ..CopperPlace::default()
        };
        assert!(s.start_copper_busbar(&d).unwrap_err().contains("form"));
        d.form = "L".into();
        s.start_copper_busbar(&d).unwrap();
        s.tool3d_pick(Pick {
            surface: Some((surface, (100.0, 100.0))),
            ..Pick::at(seized_geom::view3d::Vec3::default())
        });
        let id = s.selection3d[0];
        let rail = |s: &AppState| cu::rail(s.session().unwrap().doc.get(id).unwrap()).unwrap();
        assert_eq!(rail(&s).bends().len(), 1);
        let before = rail(&s).unfolded_length();
        s.reshape_copper(id, |r| {
            r.insert_bend(100.0, 90.0, Side::Front, 10.0, End::Start)
        })
        .unwrap();
        assert_eq!(rail(&s).bends().len(), 2);
        assert!((rail(&s).unfolded_length() - before).abs() > 1e-6);
        let flag = |s: &mut AppState, on| {
            let c = vec![Change::set(id, cu::PREFABRICATED_KEY, Value::Bool(on))];
            s.commit_3d("Prefabricated", c).unwrap();
        };
        flag(&mut s, true);
        assert!(
            s.reshape_copper(id, |r| r.change_length(End::End, 10.0))
                .is_err()
        );
        flag(&mut s, false);
        s.reshape_copper(id, |r| r.change_length(End::End, 10.0))
            .unwrap();
        // MFG-029: the shipped tables (10 mm only) give a 5 mm rail no length; a table for
        // it and Update part placements give one.
        let len =
            |s: &AppState| seized_core::bending::length(s.session().unwrap().doc.get(id).unwrap());
        assert!(len(&s).is_none());
        let mut t = s.bending_tables();
        t.add_thickness(5.0).unwrap();
        let table = t.tables.last_mut().unwrap();
        table.add_radius(10.0).unwrap();
        table.add_angle(90.0).unwrap();
        s.save_bending_tables(&t).unwrap();
        assert_eq!(s.update_copper_lengths().unwrap(), 0);
        assert!(len(&s).is_some());
        let doc = &s.session().unwrap().doc;
        assert_eq!(cu::bundles(doc, space).len(), 1);
    }
}
