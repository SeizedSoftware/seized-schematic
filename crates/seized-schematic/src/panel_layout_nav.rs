//! The 2D panel layout navigator (T7.2; spec GED-073, GED-076…078): every part of the
//! project's devices with its placed and unplaced quantity, as a device-oriented list or a
//! placement-oriented tree ("All parts", one level per mounting panel, "Incorrectly
//! placed"), filtered by Find. Placing unplaced parts on the panel (a whole terminal strip
//! on request), along a rail, or a part without a schematic through New device.

use eframe::egui;
use seized_core::command::Change;
use seized_core::object::ObjectId;
use seized_core::panel_layout::{self as pl, PartRow};

use crate::i18n::I18n;
use crate::panel_layout_ui::{Ask, Extension, Pending, ToPlace};
use crate::state::AppState;

/// A row by its identity: the function holding the part and the part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowKey {
    pub function: ObjectId,
    pub number: String,
    pub variant: String,
}

impl RowKey {
    fn of(r: &PartRow) -> RowKey {
        RowKey {
            function: r.function,
            number: r.number.clone(),
            variant: r.variant.clone(),
        }
    }
}

/// New device (GED-077): a part placed without a schematic counterpart.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NewDevice {
    pub number: String,
    pub variant: String,
    pub tag: String,
}

/// The navigator's state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PanelLayoutNav {
    /// Placement-oriented tree instead of the list (GED-073).
    pub tree: bool,
    pub find: String,
    pub selected: Vec<RowKey>,
    /// GED-076: the rows waiting for the whole-strip answer, along a rail or not.
    pub ask_strip: Option<(String, Vec<RowKey>, bool)>,
    pub new_device: Option<NewDevice>,
    /// GED-086: the Extension and distance dialog of the next placement.
    pub extension: Option<Extension>,
    /// GED-084: the placements whose main elements wait for the warning's answer.
    pub confirm_main_elements: Option<Vec<ObjectId>>,
    /// GED-084: the parts whose changed dimensions wait for their answer, first asked first.
    pub dimension_updates: Vec<pl::DimensionUpdate>,
    /// GED-083: the Edit legend item dialog.
    pub legend: Option<crate::legend_ui::LegendEdit>,
}

const COLUMNS: [&str; 4] = ["Device tag", "Part number", "Quantity", "Unplaced"];

impl AppState {
    /// The navigator's rows, filtered by Find (GED-073).
    pub fn panel_layout_rows(&self) -> Vec<PartRow> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        let find = self.panel_layout_nav.find.to_lowercase();
        pl::part_rows(&s.doc, &self.completion())
            .into_iter()
            .filter(|r| {
                find.is_empty()
                    || r.dt.to_lowercase().contains(&find)
                    || r.number.to_lowercase().contains(&find)
            })
            .collect()
    }

    /// Place on mounting panel / rail (GED-076, GED-078) for the rows `keys`: their unplaced
    /// parts one per click; a strip none of which is placed asks first.
    pub fn place_rows(
        &mut self,
        keys: &[RowKey],
        rail: bool,
        whole_strip: Option<bool>,
    ) -> Result<(), String> {
        if !self.on_panel_layout() {
            return Err("Open a panel layout page with a mounting panel first".into());
        }
        let rows: Vec<PartRow> = self
            .panel_layout_rows()
            .into_iter()
            .filter(|r| keys.contains(&RowKey::of(r)))
            .collect();
        match self.pending_for(&rows, whole_strip) {
            Ok(queue) if queue.is_empty() => Err("Every selected part is placed".into()),
            Ok(queue) => {
                self.panel_layout_nav.ask_strip = None;
                self.start_placing_parts(queue, rail);
                Ok(())
            }
            Err(Ask::WholeStrip(dt)) => {
                self.panel_layout_nav.ask_strip = Some((dt, keys.to_vec(), rail));
                Ok(())
            }
            Err(Ask::Failed(e)) => Err(e),
        }
    }

    /// New device (GED-077): part `d` placed with the next click, its definition by its
    /// classification; its properties open afterwards through the navigator.
    pub fn place_new_device(&mut self, d: &NewDevice) -> Result<(), String> {
        if !self.on_panel_layout() {
            return Err("Open a panel layout page with a mounting panel first".into());
        }
        if d.number.trim().is_empty() {
            return Err("Enter the part number".into());
        }
        self.panel_layout_nav.new_device = None;
        self.start_placing_parts(
            vec![Pending::Part(ToPlace {
                number: d.number.trim().into(),
                variant: d.variant.trim().into(),
                tag: d.tag.trim().into(),
                // GED-081: a new device takes the panel's structure.
                inherit: true,
                ..ToPlace::default()
            })],
            false,
        );
        Ok(())
    }

    /// Delete (GED-073): removes placement `id` after the warning, keeping the device's
    /// parts and functions.
    pub fn delete_placement(&mut self, id: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = doc.get(id).ok_or("No such placement")?;
        if !pl::is_placement(o) {
            return Err("Only part placements are deleted here".into());
        }
        let page = o.parent.ok_or("The placement lies on no page")?;
        let mut changes: Vec<Change> = seized_core::part_reference::references(doc, id)
            .iter()
            .map(|r| Change::Remove(r.id))
            .collect();
        changes.push(Change::Remove(id));
        let label = self.i18n.tr("Delete placement").to_string();
        self.commit_on_page(page, label, changes)
    }

    /// Go to (graphic) (GED-084): opens the page of function `id` with it selected; a
    /// function on no page is refused.
    pub fn go_to_graphic(&mut self, id: ObjectId) -> Result<(), String> {
        let s = self.session().ok_or("no project is open")?;
        let o = s.doc.get(id).ok_or("No such element")?;
        let page = o
            .parent
            .filter(|p| {
                s.doc
                    .get(*p)
                    .is_some_and(|p| p.class == seized_core::props::class::PAGE)
            })
            .ok_or_else(|| {
                format!(
                    "{} is not placed",
                    seized_core::device_tag::shown(&s.doc, o, &self.completion())
                )
            })?;
        self.open_page(page);
        self.element_selection.page = Some(page);
        self.element_selection.ids = [id].into_iter().collect();
        Ok(())
    }

    /// Go to (graphic) of a navigator row (GED-084): its first placement on the panel;
    /// unplaced, the function holding the part, in the schematic.
    pub fn go_to_row(&mut self, key: &RowKey) -> Result<(), String> {
        let row = self
            .panel_layout_rows()
            .into_iter()
            .find(|r| RowKey::of(r) == *key)
            .ok_or("The part is gone")?;
        self.go_to_graphic(row.placements.first().copied().unwrap_or(row.function))
    }

    /// Go to main function (GED-084): from placement `id` to its device's main function.
    pub fn go_to_main_function(&mut self, id: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let main = pl::main_function_of(doc, &self.completion(), id)
            .ok_or("The device has no main function")?;
        self.go_to_graphic(main)
    }
}

enum Do {
    Place { keys: Vec<RowKey>, rail: bool },
    NewDevice,
    LockedArea,
    Delete(ObjectId),
    GoTo(ObjectId),
    GoToRow(RowKey),
    GoToMain(ObjectId),
    Properties(ObjectId),
    UpdateMainElements(ObjectId),
    UpdateDimensions,
    Settings,
    EditLegend(ObjectId),
    WindowLegends,
}

fn menu(
    ui: &mut egui::Ui,
    i: &I18n,
    state: &AppState,
    keys: Vec<RowKey>,
    placement: Option<ObjectId>,
    ask: &mut Option<Do>,
) {
    let mut item = |ui: &mut egui::Ui, enabled: bool, label: &str, a: Do| {
        if ui
            .add_enabled(enabled, egui::Button::new(i.tr(label)))
            .clicked()
        {
            *ask = Some(a);
            ui.close();
        }
    };
    let edit = state.can_edit() && state.on_panel_layout();
    item(
        ui,
        edit && !keys.is_empty(),
        "Place on mounting panel",
        Do::Place {
            keys: keys.clone(),
            rail: false,
        },
    );
    item(
        ui,
        edit && !keys.is_empty(),
        "Place on mounting rail",
        Do::Place {
            keys: keys.clone(),
            rail: true,
        },
    );
    item(ui, edit, "New device…", Do::NewDevice);
    item(ui, edit, "Locked area", Do::LockedArea);
    match (placement, keys.first()) {
        (_, Some(k)) => item(ui, true, "Go to (graphic)", Do::GoToRow(k.clone())),
        (Some(p), None) => item(ui, true, "Go to (graphic)", Do::GoTo(p)),
        (None, None) => {}
    }
    if let Some(p) = placement {
        item(ui, true, "Go to main function", Do::GoToMain(p));
        item(ui, state.can_edit(), "Delete", Do::Delete(p));
        item(
            ui,
            state.can_edit(),
            "Update main elements",
            Do::UpdateMainElements(p),
        );
        item(ui, true, "Properties", Do::Properties(p));
    }
    ui.separator();
    item(
        ui,
        state.can_edit(),
        "Update part dimensions",
        Do::UpdateDimensions,
    );
    item(ui, edit, "Generate window legends", Do::WindowLegends);
    item(ui, true, "Settings…", Do::Settings);
}

fn run(state: &mut AppState, a: Do) {
    let r = match a {
        Do::Place { keys, rail } => state.place_rows(&keys, rail, None),
        Do::NewDevice => {
            state.panel_layout_nav.new_device = Some(NewDevice::default());
            Ok(())
        }
        Do::LockedArea => {
            state.start_tool(crate::tools::Tool::PlaceBox {
                kind: crate::tools::BoxKind::LockedArea,
                first: None,
                existing: None,
            });
            Ok(())
        }
        Do::Delete(id) => state.delete_placement(id),
        Do::GoTo(id) => state.go_to_graphic(id),
        Do::GoToRow(k) => state.go_to_row(&k),
        Do::GoToMain(id) => state.go_to_main_function(id),
        Do::UpdateMainElements(id) => {
            state.ask_update_main_elements(vec![id]);
            Ok(())
        }
        Do::UpdateDimensions => state.start_dimension_update(),
        Do::EditLegend(panel) => state.open_legend_edit(panel),
        Do::WindowLegends => match state.panel_layout_page() {
            Some(page) => state.generate_window_legends(page).map(|n| {
                if n == 0 {
                    state.status = "No mounting panel of this page needs a window legend".into();
                }
            }),
            None => Err("Open a panel layout page first".into()),
        },
        Do::Settings => {
            state.settings_ui.open = true;
            state.settings_ui.page = SETTINGS_PAGE.into();
            Ok(())
        }
        Do::Properties(id) => {
            state.open_component(id);
            Ok(())
        }
    };
    if let Err(e) = r {
        state.status = e;
    }
}

/// The settings page of the panel layout defaults (GED-086).
pub const SETTINGS_PAGE: &str = "User/Graphical editing/2D panel layout";

/// The Extension and distance dialog (GED-086), before a placement of manual input.
pub fn extension_window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut e) = state.panel_layout_nav.extension.clone() else {
        return;
    };
    let i = state.i18n.clone();
    let (mut ok, mut cancel) = (false, false);
    egui::Window::new(i.tr("Extension and distance"))
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            ui.label(format!("{} {}", i.tr("Part number"), e.part.number));
            egui::Grid::new("panel_layout_extension")
                .num_columns(2)
                .show(ui, |ui| {
                    for (label, v) in [
                        ("Width", &mut e.width),
                        ("Height", &mut e.height),
                        ("Distance horizontal", &mut e.horizontal),
                        ("Distance vertical", &mut e.vertical),
                    ] {
                        let l = ui.label(i.tr(label));
                        ui.add(egui::DragValue::new(v).speed(0.5).suffix(" mm"))
                            .labelled_by(l.id);
                        ui.end_row();
                    }
                });
            ui.horizontal(|ui| {
                ok = ui.button(i.tr("OK")).clicked();
                cancel = ui.button(i.tr("Cancel")).clicked();
            });
        });
    if cancel {
        state.cancel_extension();
        return;
    }
    state.panel_layout_nav.extension = Some(e);
    if ok && let Err(m) = state.confirm_extension() {
        state.status = m;
    }
}

fn check(placed: bool) -> &'static str {
    if placed { "✔ " } else { "" }
}

/// The navigator panel.
pub fn show(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    if state.project.is_none() {
        ui.weak(i.tr("No project is open."));
        return;
    }
    ui.horizontal(|ui| {
        ui.selectable_value(&mut state.panel_layout_nav.tree, false, i.tr("List"));
        ui.selectable_value(&mut state.panel_layout_nav.tree, true, i.tr("Tree"));
        let l = ui.label(i.tr("Find"));
        ui.text_edit_singleline(&mut state.panel_layout_nav.find)
            .labelled_by(l.id);
    });
    let mut ask = None;
    // GED-076: the whole-strip question.
    if let Some((dt, keys, rail)) = state.panel_layout_nav.ask_strip.clone() {
        ui.horizontal(|ui| {
            ui.label(
                i.tr("Nothing of terminal strip {0} is placed. Place the whole strip?")
                    .replace("{0}", &dt),
            );
            let mut answer = None;
            if ui.button(i.tr("Yes")).clicked() {
                answer = Some(true);
            }
            if ui.button(i.tr("No")).clicked() {
                answer = Some(false);
            }
            if let Some(a) = answer
                && let Err(e) = state.place_rows(&keys, rail, Some(a))
            {
                state.status = e;
            }
        });
    }
    if let Some(mut d) = state.panel_layout_nav.new_device.clone() {
        let mut place = false;
        let mut cancel = false;
        egui::Grid::new("panel_layout_new_device")
            .num_columns(2)
            .show(ui, |ui| {
                ui.label(i.tr("Part number"));
                ui.text_edit_singleline(&mut d.number);
                ui.end_row();
                ui.label(i.tr("Variant"));
                ui.text_edit_singleline(&mut d.variant);
                ui.end_row();
                ui.label(i.tr("Device tag"));
                ui.text_edit_singleline(&mut d.tag);
                ui.end_row();
            });
        ui.horizontal(|ui| {
            place = ui.button(i.tr("Place")).clicked();
            cancel = ui.button(i.tr("Cancel")).clicked();
        });
        state.panel_layout_nav.new_device = (!cancel).then(|| d.clone());
        if place && let Err(e) = state.place_new_device(&d) {
            state.status = e;
        }
    }
    // GED-084: the warning before Update main elements.
    if let Some(ids) = state.panel_layout_nav.confirm_main_elements.clone() {
        ui.label(i.tr(
            "The parts data of the main functions of the selected devices will be deleted and replaced by their placements' parts. Continue?",
        ));
        ui.horizontal(|ui| {
            if ui.button(i.tr("Yes")).clicked() {
                state.panel_layout_nav.confirm_main_elements = None;
                if let Err(e) = state.update_main_elements(&ids) {
                    state.status = e;
                }
            }
            if ui.button(i.tr("No")).clicked() {
                state.panel_layout_nav.confirm_main_elements = None;
            }
        });
    }
    // GED-084: each part with changed dimensions, asked in turn.
    if let Some(u) = state.panel_layout_nav.dimension_updates.first().cloned() {
        ui.label(
            i.tr("Part {0}: the master data give {1} × {2} mm instead of {3} × {4} mm. Accept?")
                .replace("{0}", &u.number)
                .replace("{1}", &format!("{}", u.new.width))
                .replace("{2}", &format!("{}", u.new.height))
                .replace("{3}", &format!("{:.1}", u.old.width))
                .replace("{4}", &format!("{:.1}", u.old.height)),
        );
        ui.horizontal(|ui| {
            let mut answer = None;
            if ui.button(i.tr("Accept")).clicked() {
                answer = Some(true);
            }
            if ui.button(i.tr("Reject")).clicked() {
                answer = Some(false);
            }
            if let Some(a) = answer
                && let Err(e) = state.answer_dimension_update(a)
            {
                state.status = e;
            }
        });
    }
    ui.separator();
    let rows = state.panel_layout_rows();
    let mut pick: Option<RowKey> = None;
    egui::ScrollArea::both().show(ui, |ui| {
        if rows.is_empty() {
            ui.weak(i.tr("No parts."));
        }
        if !state.panel_layout_nav.tree {
            egui::Grid::new("panel_layout_list")
                .striped(true)
                .num_columns(4)
                .show(ui, |ui| {
                    for c in COLUMNS {
                        ui.strong(i.tr(c));
                    }
                    ui.end_row();
                    for r in &rows {
                        let key = RowKey::of(r);
                        let sel = state.panel_layout_nav.selected.contains(&key);
                        let resp = ui
                            .selectable_label(sel, format!("{}{}", check(r.unplaced() == 0), r.dt));
                        ui.label(&r.number);
                        ui.label(r.quantity.to_string());
                        ui.label(r.unplaced().to_string());
                        ui.end_row();
                        if resp.clicked() {
                            pick = Some(key.clone());
                        }
                        resp.context_menu(|ui| {
                            menu(
                                ui,
                                &i,
                                state,
                                vec![key],
                                r.placements.first().copied(),
                                &mut ask,
                            )
                        });
                    }
                });
            return;
        }
        // The tree (GED-073): All parts, one level per mounting panel, Incorrectly placed.
        egui::CollapsingHeader::new(i.tr("All parts"))
            .default_open(true)
            .show(ui, |ui| {
                let mut dts: Vec<&str> = rows.iter().map(|r| r.dt.as_str()).collect();
                dts.dedup();
                for dt in dts {
                    let of: Vec<&PartRow> = rows.iter().filter(|r| r.dt == dt).collect();
                    let all = of.iter().all(|r| r.unplaced() == 0);
                    let label = if dt.is_empty() {
                        i.tr("Without DT").to_string()
                    } else {
                        dt.to_string()
                    };
                    egui::CollapsingHeader::new(format!("{}{label}", check(all)))
                        .id_salt(("panel_layout_dt", dt))
                        .show(ui, |ui| {
                            for r in of {
                                let key = RowKey::of(r);
                                let sel = state.panel_layout_nav.selected.contains(&key);
                                let resp = ui.selectable_label(
                                    sel,
                                    format!("{}{}", check(r.unplaced() == 0), r.number),
                                );
                                if resp.clicked() {
                                    pick = Some(key.clone());
                                }
                                resp.context_menu(|ui| {
                                    menu(
                                        ui,
                                        &i,
                                        state,
                                        vec![key],
                                        r.placements.first().copied(),
                                        &mut ask,
                                    )
                                });
                            }
                        });
                }
            });
        let Some(s) = state.session() else { return };
        let doc = &s.doc;
        let c = state.completion();
        let placements: Vec<(ObjectId, Option<ObjectId>, String)> = doc
            .of_class(seized_core::function::CLASS)
            .filter(|o| pl::is_placement(o))
            .map(|o| {
                let refs = seized_core::part_reference::references(doc, o.id);
                let part = refs
                    .first()
                    .map_or("", |r| r.text(seized_core::part_reference::NUMBER_KEY));
                (
                    o.id,
                    pl::panel_of(doc, o),
                    format!("{} {part}", seized_core::device_tag::shown(doc, o, &c)),
                )
            })
            .collect();
        let panels: Vec<(ObjectId, String)> = doc
            .of_class(seized_core::function::CLASS)
            .filter(|o| pl::is_panel(o))
            .map(|o| (o.id, seized_core::device_tag::shown(doc, o, &c)))
            .collect();
        let leaf = |ui: &mut egui::Ui, id: ObjectId, label: &str, ask: &mut Option<Do>| {
            let resp = ui.selectable_label(false, label);
            if resp.double_clicked() {
                *ask = Some(Do::GoTo(id));
            }
            resp.context_menu(|ui| menu(ui, &i, state, Vec::new(), Some(id), ask));
        };
        for (panel, name) in &panels {
            let r = egui::CollapsingHeader::new(name.as_str())
                .id_salt(("panel_layout_panel", *panel))
                .show(ui, |ui| {
                    for (id, _, label) in placements.iter().filter(|p| p.1 == Some(*panel)) {
                        leaf(ui, *id, label, &mut ask);
                    }
                });
            // GED-083: a panel's legend items are edited from its node.
            r.header_response.context_menu(|ui| {
                if ui
                    .add_enabled(
                        state.can_edit(),
                        egui::Button::new(i.tr("Edit legend item…")),
                    )
                    .clicked()
                {
                    ask = Some(Do::EditLegend(*panel));
                    ui.close();
                }
            });
        }
        let wrong: Vec<&(ObjectId, Option<ObjectId>, String)> =
            placements.iter().filter(|p| p.1.is_none()).collect();
        if !wrong.is_empty() {
            egui::CollapsingHeader::new(i.tr("Incorrectly placed")).show(ui, |ui| {
                for (id, _, label) in wrong {
                    leaf(ui, *id, label, &mut ask);
                }
            });
        }
    });
    if let Some(k) = pick {
        state.panel_layout_nav.selected = vec![k];
    }
    if let Some(a) = ask {
        run(state, a);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::page::PageType;
    use seized_core::value::Value;
    use seized_geom::{Point, Shape};

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Shape {
        Shape::Rectangle {
            corner: Point::new(x0, y0),
            width: x1 - x0,
            height: y1 - y0,
            angle: 0.0,
        }
    }

    #[test]
    fn placing_from_the_navigator_lowers_the_unplaced_quantity() {
        // GED-073 acceptance: placing a part shows the check mark and lowers the unplaced
        // quantity; GED-077: New device places a part without a schematic, a contactor as
        // a "normal item".
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let db = s.parts.as_mut().unwrap();
        let (id, c) = seized_core::parts::new_part(&db.session.doc, db.root, "K", "").unwrap();
        db.session.commit("p", vec![c]).unwrap();
        for (k, v) in [
            (seized_core::part_data::WIDTH_KEY, Value::Dec(45.0)),
            (seized_core::part_data::HEIGHT_KEY, Value::Dec(80.0)),
        ] {
            db.session.commit("d", vec![Change::set(id, k, v)]).unwrap();
        }
        // A device -K1 of the schematic with two of the part.
        let sch = s
            .create_page("1", PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let k = s
            .place_symbol(
                sch,
                Point::new(100.0, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        let k = s.device_main(k);
        s.bom_add_part(&[k], "K", "").unwrap();
        let doc = &s.session().unwrap().doc;
        let mut rows = seized_core::part_reference::rows(doc, k);
        rows[0].count = 2;
        let ch = seized_core::part_reference::set_rows(doc, k, &rows).unwrap();
        s.commit_on_page(sch, "q".into(), ch).unwrap();
        let page = s
            .create_page("2", PageType::PanelLayout, "", "", "")
            .unwrap();
        s.open_page(page);
        s.insert_mounting_panel(page, &rect(0.0, 0.0, 400.0, 300.0))
            .unwrap();
        s.dialog = None;
        let row = |s: &AppState| {
            s.panel_layout_rows()
                .into_iter()
                .find(|r| r.function == k)
                .unwrap()
        };
        let before = row(&s);
        assert_eq!(before.unplaced(), before.quantity);
        let key = RowKey::of(&before);
        s.place_rows(std::slice::from_ref(&key), false, None)
            .unwrap();
        assert!(
            matches!(&s.tools.active, crate::tools::Tool::PlacePart { queue, .. } if queue.len() as i64 == before.quantity)
        );
        s.pick_with(page, Point::new(10.0, 100.0), 1.0, false)
            .unwrap();
        assert_eq!(row(&s).unplaced(), before.unplaced() - 1);
        s.pick_with(page, Point::new(100.0, 100.0), 1.0, false)
            .unwrap();
        assert_eq!(row(&s).unplaced(), 0, "the check mark");
        assert_eq!(s.tools.active, crate::tools::Tool::Idle);
        // PDAT-026: the bill of materials refuses to delete a placed part.
        let reference = seized_core::part_reference::references(&s.session().unwrap().doc, k)[0].id;
        let e = s.bom_delete(&[reference]).unwrap_err();
        assert!(e.contains("placed"), "{e}");
        // New device: a contactor without a schematic.
        s.place_new_device(&NewDevice {
            number: "K".into(),
            variant: String::new(),
            tag: "-K9".into(),
        })
        .unwrap();
        s.pick_with(page, Point::new(200.0, 100.0), 1.0, false)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let new = doc
            .children(page)
            .filter(|o| pl::is_placement(o))
            .find(|o| seized_core::device_tag::shown(doc, o, &s.completion()).ends_with("K9"))
            .unwrap();
        assert_eq!(
            seized_core::function::Function(new).definition_key(),
            pl::PLACEMENT,
            "normal item"
        );
        // Delete keeps the device and its parts.
        let id = new.id;
        s.delete_placement(id).unwrap();
        assert!(s.session().unwrap().doc.get(id).is_none());
        assert_eq!(row(&s).unplaced(), 0);
    }

    #[test]
    fn a_strip_is_placed_whole_on_request() {
        // GED-076 acceptance: nothing of strip -X1 placed, the navigator asks; yes places
        // one strip as wide as its terminals together, and every terminal counts placed.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let lib = seized_core::function_definitions::library();
        let def = lib
            .definitions
            .iter()
            .find(|d| {
                d.report == seized_core::function_definitions::ReportRole::Terminal
                    && !d.general
                    && !d.deprecated
            })
            .unwrap()
            .key
            .clone();
        let db = s.parts.as_mut().unwrap();
        let (p, c) = seized_core::parts::new_part(&db.session.doc, db.root, "T1", "").unwrap();
        db.session.commit("p", vec![c]).unwrap();
        let (_, c) = seized_core::function_template::add(&db.session.doc, p, &def).unwrap();
        db.session.commit("t", vec![c]).unwrap();
        for (k, v) in [
            (seized_core::part_data::WIDTH_KEY, 5.2),
            (seized_core::part_data::HEIGHT_KEY, 42.5),
        ] {
            db.session
                .commit("d", vec![Change::set(p, k, Value::Dec(v))])
                .unwrap();
        }
        let mut d = crate::terminal_devices_ui::NewTerminals::for_strip("-X1".into(), false);
        d.pattern = "1-3".into();
        d.number = "T1".into();
        s.generate_terminal_devices(&d).unwrap();
        let page = s
            .create_page("2", PageType::PanelLayout, "", "", "")
            .unwrap();
        s.open_page(page);
        s.insert_mounting_panel(page, &rect(0.0, 0.0, 400.0, 300.0))
            .unwrap();
        s.dialog = None;
        let rows = s.panel_layout_rows();
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().all(|r| r.unplaced() == 1));
        let key = RowKey::of(&rows[0]);
        s.place_rows(std::slice::from_ref(&key), false, None)
            .unwrap();
        let (dt, _, _) = s.panel_layout_nav.ask_strip.clone().expect("the question");
        assert!(dt.ends_with("X1"));
        s.place_rows(&[key], false, Some(true)).unwrap();
        assert!(s.panel_layout_nav.ask_strip.is_none());
        s.pick_with(page, Point::new(10.0, 100.0), 1.0, false)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let strip = doc.children(page).find(|o| pl::is_placement(o)).unwrap();
        let w = seized_core::graphics::shape_of(strip)
            .unwrap()
            .bounds()
            .width();
        assert!((w - 15.6).abs() < 1e-9, "{w}");
        assert!(s.panel_layout_rows().iter().all(|r| r.unplaced() == 0));
    }
}
