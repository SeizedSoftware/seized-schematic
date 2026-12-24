//! Copper busbars in the application (T8.26, ADR-0127; spec MFG-021…MFG-027): Busbar
//! (bending) placed from a part and a form, the copper rail window reshaping the selected
//! rail and handling its bundle.

use eframe::egui;
use seized_core::action::ActionRegistry;
use seized_core::command::Change;
use seized_core::copper::{self as cu, End, Rail, Style};
use seized_core::object::ObjectId;
use seized_core::outline::Kind;
use seized_core::value::Value;
use seized_geom::view3d::v3;

use crate::state::AppState;

/// The Busbar (bending) dialog (MFG-024).
#[derive(Debug, Clone, PartialEq)]
pub struct CopperPlace {
    pub part: String,
    /// The form file's name in the macros folder.
    pub form: String,
    pub radius: f64,
    pub style: Style,
    pub surface: Option<ObjectId>,
    pub at: (f64, f64),
}

impl Default for CopperPlace {
    fn default() -> Self {
        CopperPlace {
            part: String::new(),
            form: String::new(),
            radius: 10.0,
            style: Style::Flat,
            surface: None,
            at: (0.0, 0.0),
        }
    }
}

/// The copper rail window's inputs (MFG-026).
#[derive(Debug, Clone, PartialEq)]
pub struct CopperEdit {
    pub rail: ObjectId,
    pub length: f64,
    pub bend: usize,
    pub angle: f64,
    pub distance: f64,
}

/// A part's cross-section and delivery length from the parts database (MFG-023).
fn part_section(state: &AppState, number: &str) -> Result<(f64, f64, f64), String> {
    let db = state.parts.as_ref().ok_or("No parts database is open")?;
    let part = seized_core::parts::find(&db.session.doc, number.trim(), "")
        .ok_or_else(|| format!("The parts database has no part {number}"))?;
    let dec = |k: &str| match part.get(k) {
        Some(Value::Dec(d) | Value::Coord(d)) => *d,
        Some(Value::Int(i)) => *i as f64,
        _ => 0.0,
    };
    Ok((
        dec(seized_core::part_data::WIDTH_KEY),
        dec("part.depth"),
        dec("part.delivery_length"),
    ))
}

impl AppState {
    /// Busbar (bending) (MFG-024): the dialog's rail placed on its surface.
    pub fn place_copper_busbar(&mut self, p: &CopperPlace) -> Result<ObjectId, String> {
        let surface = p.surface.ok_or("Choose a mounting surface")?;
        let (width, thickness, delivery) = part_section(self, &p.part)?;
        let path = seized_store::outline_file::path_of(&self.macros_dir, p.form.trim(), Kind::Form);
        let form = seized_store::outline_file::load(&path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        let rail = cu::rail_of_form(&form, p.radius, p.style, (width, thickness), delivery)?;
        let number = p.part.trim().to_string();
        let tables = self.bending_tables();
        self.place_built("Busbar (bending)", |doc, store| {
            let s = doc
                .get(surface)
                .ok_or("the mounting surface no longer exists")?;
            let (id, mut changes) = cu::place(doc, s, p.at, &rail, store)?;
            // MFG-029: the corrected length with the rail.
            changes.extend(seized_core::bending::store_length(id, &rail, &tables));
            changes.extend(seized_core::part_reference::new_references(
                id,
                &[seized_core::part_reference::Row::new(&number, "")],
            )?);
            Ok((id, changes))
        })
    }

    /// Reshape the selected rail (MFG-026) by `f`.
    pub fn reshape_copper(
        &mut self,
        id: ObjectId,
        f: impl FnOnce(&Rail) -> Result<Rail, String>,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let rail = doc
            .get(id)
            .and_then(Rail::of)
            .ok_or("Select a bent busbar")?;
        let new = f(&rail)?;
        let tables = self.bending_tables();
        self.place_built("Change busbar", |doc, store| {
            let mut changes = cu::reshape(doc, id, &new, store)?;
            changes.extend(seized_core::bending::store_length(id, &new, &tables));
            Ok((id, changes))
        })?;
        Ok(())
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
        self.commit_copper("Update part placements", changes)?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        Ok(doc
            .of_class(seized_core::function::CLASS)
            .filter(|o| cu::is(o) && seized_core::bending::length(o).is_none())
            .count())
    }

    fn commit_copper(&mut self, label: &str, changes: Vec<Change>) -> Result<(), String> {
        let label = self.i18n.tr(label).to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit(&label, changes)
            .map_err(|e| e.to_string())
    }

    /// Copy (MFG-025): rails `ids` again `offset` away, in new bundles.
    pub fn copy_copper(&mut self, ids: &[ObjectId], offset: (f64, f64, f64)) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = cu::copy(doc, ids, v3(offset.0, offset.1, offset.2))?;
        self.commit_copper("Copy busbars", changes)
    }

    /// Delete the bundle of rail `id` with its rails (MFG-025).
    pub fn delete_copper_bundle(&mut self, id: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let bundle = doc
            .get(id)
            .and_then(cu::bundle_of)
            .ok_or("The busbar is in no copper bundle")?;
        let changes = cu::delete_bundle(doc, bundle);
        self.commit_copper("Delete copper bundle", changes)
    }

    /// Toggle the prefabricated flag of rail `id` (MFG-023).
    pub fn set_prefabricated(&mut self, id: ObjectId, on: bool) -> Result<(), String> {
        self.commit_copper(
            "Prefabricated",
            vec![Change::set(id, cu::PREFABRICATED_KEY, Value::Bool(on))],
        )
    }
}

/// The Busbar (bending) window.
pub fn place_window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.copper_place.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let mut go = false;
    let surfaces: Vec<(ObjectId, String)> = state
        .session()
        .map(|s| {
            seized_core::layout_space::layout_spaces(&s.doc)
                .iter()
                .flat_map(|sp| crate::devices3d_ui::surfaces(&s.doc, sp.id))
                .collect()
        })
        .unwrap_or_default();
    egui::Window::new(i.tr("Busbar (bending)"))
        .open(&mut open)
        .show(ctx, |ui| {
            egui::Grid::new("copper_place").show(ui, |ui| {
                ui.label(i.tr("Part number"));
                ui.text_edit_singleline(&mut d.part);
                ui.end_row();
                ui.label(i.tr("Form"));
                ui.text_edit_singleline(&mut d.form);
                ui.end_row();
                ui.label(i.tr("Bending radius"));
                ui.add(egui::DragValue::new(&mut d.radius).range(0.0..=1000.0));
                ui.end_row();
                ui.label("");
                ui.horizontal(|ui| {
                    ui.radio_value(&mut d.style, Style::Flat, i.tr("Flat bending"));
                    ui.radio_value(&mut d.style, Style::Edgewise, i.tr("Edgewise bending"));
                });
                ui.end_row();
                ui.label(i.tr("Mounting surface"));
                let shown = surfaces
                    .iter()
                    .find(|(id, _)| Some(*id) == d.surface)
                    .map_or_else(String::new, |(_, n)| n.clone());
                egui::ComboBox::from_id_salt("copper_surface")
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        for (id, name) in &surfaces {
                            ui.selectable_value(&mut d.surface, Some(*id), name);
                        }
                    });
                ui.end_row();
                ui.label(i.tr("Position"));
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut d.at.0));
                    ui.add(egui::DragValue::new(&mut d.at.1));
                });
                ui.end_row();
            });
            if ui.button(i.tr("Place")).clicked() {
                go = true;
            }
        });
    if go {
        match state.place_copper_busbar(&d) {
            Ok(id) => {
                state.selection3d = vec![id];
                state.status = i.tr("Busbar placed").to_string();
            }
            Err(e) => state.status = e,
        }
    }
    if open {
        state.copper_place = Some(d);
    }
}

/// A command the copper rail window asks for, run after the window is drawn.
type Ask = Box<dyn FnOnce(&mut AppState) -> Result<(), String>>;

/// The copper rail window (MFG-023, MFG-025, MFG-026) for the selected rail.
pub fn edit_window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut e) = state.copper_edit.take() else {
        return;
    };
    let i = state.i18n.clone();
    let tables = state.bending_tables();
    let Some((rail, prefab, bundle, stored)) = state.session().and_then(|s| {
        let o = s.doc.get(e.rail)?;
        let bundle = cu::bundle_of(o)
            .and_then(|b| s.doc.get(b))
            .map(|b| b.text(cu::BUNDLE_NAME_KEY).to_string())
            .unwrap_or_default();
        Some((
            Rail::of(o)?,
            cu::prefabricated(o),
            bundle,
            seized_core::bending::length(o),
        ))
    }) else {
        return;
    };
    let positions = seized_core::bending::bends(&rail, &tables);
    let mut open = true;
    let mut ask: Option<Ask> = None;
    let id = e.rail;
    egui::Window::new(i.tr("Copper rail"))
        .open(&mut open)
        .show(ctx, |ui| {
            ui.label(format!(
                "{}: {}, {} {}, {}",
                i.tr("Unfolded length"),
                stored.map_or_else(
                    || i.tr("not computed").to_string(),
                    |l| format!("{l:.1} mm")
                ),
                rail.bends().len(),
                i.tr("bends"),
                bundle
            ));
            // MFG-029: the Bending positions tab.
            egui::Grid::new("copper_bends").show(ui, |ui| {
                for (k, b) in positions.iter().enumerate() {
                    ui.label(format!("{} {}", i.tr("Bend"), k + 1));
                    ui.label(format!("{:.1}°", b.angle));
                    let mut r = b.radius;
                    let changed = ui
                        .add_enabled(!prefab, egui::DragValue::new(&mut r).range(0.1..=1000.0))
                        .changed();
                    if changed {
                        ask = Some(Box::new(move |s| {
                            s.reshape_copper(id, |rail| {
                                let mut out = rail.clone();
                                out.radii.resize(rail.bends().len(), 0.0);
                                out.radii[k] = r;
                                Ok(out)
                            })
                        }));
                    }
                    ui.label(i.tr(&b.status));
                    ui.end_row();
                }
            });
            let mut p = prefab;
            if ui.checkbox(&mut p, i.tr("Prefabricated")).changed() {
                ask = Some(Box::new(move |s| s.set_prefabricated(id, p)));
            }
            ui.add_enabled_ui(!prefab, |ui| {
                ui.horizontal(|ui| {
                    ui.label(i.tr("Change length"));
                    ui.add(egui::DragValue::new(&mut e.length).suffix(" mm"));
                    let d = e.length;
                    if ui.button(i.tr("Start")).clicked() {
                        ask = Some(Box::new(move |s| {
                            s.reshape_copper(id, |r| Ok(r.change_length(End::Start, d)))
                        }));
                    }
                    if ui.button(i.tr("End")).clicked() {
                        ask = Some(Box::new(move |s| {
                            s.reshape_copper(id, |r| Ok(r.change_length(End::End, d)))
                        }));
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(i.tr("Bend"));
                    ui.add(egui::DragValue::new(&mut e.bend).range(1..=99));
                    ui.label(i.tr("Angle"));
                    ui.add(egui::DragValue::new(&mut e.angle).range(-180.0..=180.0));
                    let (k, a) = (e.bend.saturating_sub(1), e.angle);
                    if ui.button(i.tr("Change angle")).clicked() {
                        ask = Some(Box::new(move |s| {
                            s.reshape_copper(id, |r| r.change_angle(k, a))
                        }));
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(i.tr("Distance"));
                    ui.add(egui::DragValue::new(&mut e.distance).suffix(" mm"));
                    let (k, d, a) = (e.bend.saturating_sub(1), e.distance, e.angle);
                    if ui.button(i.tr("New bending position")).clicked() {
                        ask = Some(Box::new(move |s| {
                            s.reshape_copper(id, |r| r.insert_bend(d, a))
                        }));
                    }
                    if ui.button(i.tr("Move bend forward")).clicked() {
                        ask = Some(Box::new(move |s| {
                            s.reshape_copper(id, |r| r.move_bend(k, true, d))
                        }));
                    }
                    if ui.button(i.tr("Move bend back")).clicked() {
                        ask = Some(Box::new(move |s| {
                            s.reshape_copper(id, |r| r.move_bend(k, false, d))
                        }));
                    }
                });
            });
            ui.horizontal(|ui| {
                if ui.button(i.tr("Copy bundle")).clicked() {
                    ask = Some(Box::new(move |s| {
                        let doc = &s.session().ok_or("no project is open")?.doc;
                        let ids: Vec<ObjectId> = doc
                            .get(id)
                            .and_then(cu::bundle_of)
                            .map(|b| cu::rails_of(doc, b).iter().map(|o| o.id).collect())
                            .unwrap_or_else(|| vec![id]);
                        s.copy_copper(&ids, (0.0, 0.0, 100.0))
                    }));
                }
                if ui.button(i.tr("Delete copper bundle")).clicked() {
                    ask = Some(Box::new(move |s| s.delete_copper_bundle(id)));
                }
                if ui.button(i.tr("Unite")).clicked() {
                    ask = Some(Box::new(move |s| s.commit_copper("Unite", cu::unite(id))));
                }
            });
        });
    if let Some(f) = ask
        && let Err(err) = f(state)
    {
        state.status = err;
    }
    if open {
        state.copper_edit = Some(e);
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
                ui.add(egui::DragValue::new(&mut d.new_value).range(0.0..=1000.0));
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
                d.error = result.err();
            });
            if let Some(t) = d.tables.tables.get_mut(d.thickness) {
                egui::Grid::new("bending_cells").show(ui, |ui| {
                    ui.label(i.tr("Angle / radius"));
                    for r in &t.radii {
                        ui.strong(format!("R{r}"));
                    }
                    ui.end_row();
                    for (a, row) in t.angles.iter().zip(t.cells.iter_mut()) {
                        ui.strong(format!("{a}°"));
                        for cell in row.iter_mut() {
                            ui.add(egui::DragValue::new(cell).speed(0.05).suffix(" mm"));
                        }
                        ui.end_row();
                    }
                });
            }
            if let Some(e) = &d.error {
                ui.colored_label(egui::Color32::RED, e);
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
        ),
        |s: &mut AppState, _| {
            s.copper_place = Some(CopperPlace::default());
            Ok(())
        },
    );
    r.enabled_when("insert.copper_busbar", AppState::has_project);
    r.register(
        ActionDef::new(
            "edit.copper_rail",
            "Copper rail…",
            "Change the selected bent busbar's length, angles and bends, or its copper bundle",
        ),
        |s: &mut AppState, _| {
            let doc = &s
                .session()
                .ok_or(seized_core::action::ActionError::Failed(
                    "no project is open".into(),
                ))?
                .doc;
            let rail = s
                .selection3d
                .iter()
                .copied()
                .find(|id| doc.get(*id).is_some_and(cu::is))
                .ok_or_else(|| {
                    seized_core::action::ActionError::Failed("Select a bent busbar".into())
                })?;
            s.copper_edit = Some(CopperEdit {
                rail,
                length: 50.0,
                bend: 1,
                angle: 90.0,
                distance: 100.0,
            });
            Ok(())
        },
    );
    r.enabled_when("edit.copper_rail", AppState::has_project);
}

#[cfg(test)]
mod tests {
    use super::*;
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
        let id = s
            .place_copper_busbar(&CopperPlace {
                part: "CU-30x5".into(),
                form: "L".into(),
                surface: Some(surface),
                at: (100.0, 100.0),
                ..CopperPlace::default()
            })
            .unwrap();
        let rail = |s: &AppState| Rail::of(s.session().unwrap().doc.get(id).unwrap()).unwrap();
        assert_eq!(rail(&s).bends().len(), 1);
        let before = rail(&s).unfolded_length();
        s.reshape_copper(id, |r| r.insert_bend(100.0, 90.0))
            .unwrap();
        assert_eq!(rail(&s).bends().len(), 2);
        assert!((rail(&s).unfolded_length() - before).abs() > 1e-6);
        s.set_prefabricated(id, true).unwrap();
        assert!(
            s.reshape_copper(id, |r| Ok(r.change_length(End::End, 10.0)))
                .is_err()
        );
        s.copy_copper(&[id], (0.0, 0.0, 100.0)).unwrap();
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
        assert_eq!(cu::bundles(doc, space).len(), 2);
    }
}
