//! Cable trays and ducts in the app (T10.49; spec HWS-026, HWS-027): the drawing window's
//! tray width, height, bending radius and horizontal or vertical mode; a selected tray's
//! dimensions, opacity, routing direction, Currently filled and Straighten path in the
//! document panel (Split is on each control point in the Organizers section); a selected
//! duct's fill ratios and connected ducts; trays drawn as see-through boxes, their
//! junctions as boxes of the tallest and widest tray, ducts as boxes of their part.

use eframe::egui;
use seized_core::harness_ducts as du;
use seized_core::harness_paths::{self as hpa, PathKind};
use seized_core::harness_trays::{self as ct, Direction, Mode};
use seized_core::object::{Document, Object, ObjectId};
use seized_geom::view3d::{Mesh, v3};

use crate::harness_draw_ui::Drawing;
use crate::harness_library_ui::Ask;
use crate::state::AppState;

pub(crate) const TRAY_COLOR: [f32; 4] = [0.55, 0.6, 0.65, 1.0];
pub(crate) const DUCT_COLOR: [f32; 4] = [0.75, 0.75, 0.7, 1.0];

impl AppState {
    /// Straighten path (HWS-026) on tray `id`.
    pub fn straighten_harness_tray(&mut self, id: ObjectId) -> Result<(), String> {
        let cs = ct::straighten(self.project_doc()?, id)?;
        self.harness_project_commit("Straighten path", cs)
    }

    /// Tray `id`'s routing direction (HWS-026).
    pub fn set_harness_tray_direction(&mut self, id: ObjectId, d: Direction) -> Result<(), String> {
        let c = ct::set_direction(self.project_doc()?, id, d)?;
        self.harness_project_commit("Routing direction", vec![c])
    }
}

/// The drawing window's tray and duct settings: dimensions (a duct's for a rapid prototype,
/// while no part is chosen), the angle of the next segment, and a tray's mode once there is a
/// first point (HWS-026: switchable after it).
pub fn draw_bar(ui: &mut egui::Ui, i: &crate::i18n::I18n, d: &mut Drawing) {
    let tray = d.draft.kind == PathKind::Tray;
    let started = d.draft.start.is_some();
    let t = &mut d.tray;
    let sizes = [
        ("Width", &mut t.width, tray || d.part.0.is_empty()),
        ("Height", &mut t.height, tray || d.part.0.is_empty()),
        ("Bending radius", &mut t.radius, tray),
    ];
    egui::Grid::new("harness_tray_draw").show(ui, |ui| {
        for (label, v, on) in sizes {
            if on {
                ui.label(i.tr(label));
                ui.add(egui::DragValue::new(v).range(0.0..=10_000.0).suffix(" mm"));
                ui.end_row();
            }
        }
        if started {
            let mut held = d.angle.is_some();
            ui.checkbox(&mut held, i.tr("Angle"))
                .on_hover_text(i.tr("Of the next segment to the one before it"));
            let mut angle = d.angle.unwrap_or(90.0);
            ui.add_enabled(
                held,
                egui::DragValue::new(&mut angle)
                    .range(-180.0..=180.0)
                    .suffix("\u{b0}"),
            );
            d.angle = held.then_some(angle);
            ui.end_row();
        }
    });
    if tray {
        ui.add_enabled_ui(started, |ui| {
            ui.horizontal(|ui| {
                ui.radio_value(&mut d.mode, Mode::Horizontal, i.tr("Horizontal"));
                ui.radio_value(&mut d.mode, Mode::Vertical, i.tr("Vertical"));
            });
        });
        // Back from vertical, one point levels the curve out before it may turn.
        if d.mode == Mode::Vertical {
            d.levelling = true;
        } else if d.levelling {
            ui.label(i.tr("The next point levels the tray out"));
        }
    }
}

fn up(o: &Object) -> seized_geom::view3d::Vec3 {
    let u = ct::dimensions(o).up;
    v3(u[0], u[1], u[2])
}

/// Tray `o` drawn along `polyline` as its look says, at its opacity.
pub fn tray_mesh(
    doc: &Document,
    o: &Object,
    polyline: &[seized_geom::view3d::Vec3],
    looks: &crate::harness_visibility_ui::Looks,
) -> Option<Mesh> {
    let mut color = looks
        .of(o)
        .color(crate::harness_draw_ui::path_color(doc, o))?;
    color[3] = color[3].min(ct::opacity(o) as f32);
    let mut m = seized_core::harness_doc_exchange::path_mesh(doc, o, polyline);
    m.color = color;
    Some(m)
}

/// Duct `o` drawn along `polyline` with its part's width and height.
pub fn duct_mesh(
    doc: &Document,
    o: &Object,
    polyline: &[seized_geom::view3d::Vec3],
    looks: &crate::harness_visibility_ui::Looks,
) -> Option<Mesh> {
    let mut m = seized_core::harness_doc_exchange::path_mesh(doc, o, polyline);
    m.color = looks
        .of(o)
        .color(crate::harness_draw_ui::path_color(doc, o))?;
    Some(m)
}

/// The junctions of `document` (HWS-026): boxes as wide and tall as their largest trays.
pub fn junction_meshes(doc: &Document, document: ObjectId) -> Vec<(ObjectId, Mesh)> {
    doc.children(document)
        .filter(|j| j.class == ct::JUNCTION_CLASS)
        .map(|j| {
            let (w, h) = ct::junction_size(doc, j);
            let [x, y, z] = ct::junction_at(j);
            let up = ct::junction_trays(j)
                .first()
                .and_then(|t| doc.get(*t))
                .map_or(v3(0.0, 0.0, 1.0), up);
            // Upright on the point: along the up axis from it to the height, across it the
            // width either way (a box of the scene's axes, as up is one of them).
            let p = [x, y, z];
            let u = [up.x, up.y, up.z];
            let span = |k: usize| {
                if u[k].abs() > 0.5 {
                    let e = p[k] + h * u[k].signum();
                    (p[k].min(e), p[k].max(e))
                } else {
                    (p[k] - w / 2.0, p[k] + w / 2.0)
                }
            };
            let (sx, sy, sz) = (span(0), span(1), span(2));
            let m = Mesh::cuboid(
                v3(sx.0, sy.0, sz.0),
                v3(sx.1, sy.1, sz.1),
                [0.45, 0.5, 0.55, 0.8],
            );
            (j.id, m)
        })
        .collect()
}

/// What the pointer shows over a tray or duct (HWS-026, HWS-027): the name and the length of
/// the segment nearest to `at`.
pub fn hint(doc: &Document, id: ObjectId, ray: &crate::viewport3d::Click) -> Option<String> {
    let o = doc.get(id).filter(|o| ct::is_tray(o) || du::is_duct(o))?;
    let ray = ray.ray();
    let points = hpa::points(doc, o);
    let far = |w: &[seized_geom::harness_path::ControlPoint]| {
        (0..=20)
            .map(|k| {
                ray.beside(w[0].at + (w[1].at - w[0].at) * (k as f64 / 20.0))
                    .1
            })
            .fold(f64::MAX, f64::min)
    };
    let (k, _) = points
        .windows(2)
        .enumerate()
        .min_by(|a, b| far(a.1).total_cmp(&far(b.1)))?;
    let long = seized_core::harness_routing::span(doc, o, k);
    let name = o.text(seized_core::harness_doc::NAME_KEY);
    Some(match points.len() {
        2 => format!("{name}: {long:.1} mm"),
        _ => format!("{name}.{}: {long:.1} mm", k + 1),
    })
}

/// The document panel's Cable tray section, for a selected tray or duct.
pub fn section(state: &AppState, ui: &mut egui::Ui, i: &crate::i18n::I18n, asks: &mut Vec<Ask>) {
    let Ok(doc) = state.project_doc() else { return };
    let Some(document) = state.open_harness_document_id() else {
        return;
    };
    let Some(o) = state.selection3d.first().and_then(|id| doc.get(*id)) else {
        return;
    };
    if du::is_duct(o) {
        duct_section(doc, document, o, ui, i, asks);
    }
    if !ct::is_tray(o) {
        return;
    }
    let id = o.id;
    let t = ct::dimensions(o);
    egui::CollapsingHeader::new(i.tr("Cable tray"))
        .id_salt(("harness_tray", id))
        .default_open(true)
        .show(ui, |ui| {
            egui::Grid::new(("harness_tray_grid", id)).show(ui, |ui| {
                for (label, key, value, max) in [
                    ("Width", ct::WIDTH_KEY, t.width, 10_000.0),
                    ("Height", ct::HEIGHT_KEY, t.height, 10_000.0),
                    ("Opacity", ct::OPACITY_KEY, ct::opacity(o), 1.0),
                ] {
                    ui.label(i.tr(label));
                    let mut v = value;
                    let r = ui.add(
                        egui::DragValue::new(&mut v)
                            .range(0.0..=max)
                            .speed(if max > 1.0 { 1.0 } else { 0.05 }),
                    );
                    if (r.drag_stopped() || r.lost_focus()) && v != value {
                        let text = v.to_string();
                        asks.push(Box::new(move |s: &mut AppState| {
                            if key == ct::HEIGHT_KEY {
                                let cs = ct::set_height(s.project_doc()?, id, v)?;
                                return s.harness_project_commit("Height", cs);
                            }
                            s.set_harness_object_text(id, key, &text)
                        }));
                    }
                    ui.end_row();
                }
                ui.label(i.tr("Routing direction"));
                let current = Direction::of(o.text(ct::DIRECTION_KEY));
                egui::ComboBox::from_id_salt(("harness_tray_direction", id))
                    .selected_text(i.tr(current.label()))
                    .show_ui(ui, |ui| {
                        for d in Direction::ALL {
                            if ui.selectable_label(d == current, i.tr(d.label())).clicked()
                                && d != current
                            {
                                asks.push(Box::new(move |s: &mut AppState| {
                                    s.set_harness_tray_direction(id, d)
                                }));
                            }
                        }
                    });
                ui.end_row();
                ui.label(i.tr("Currently filled"));
                ui.label(format!("{:.0} %", ct::filled(doc, document, o)));
                ui.end_row();
            });
            if ui.button(i.tr("Straighten path")).clicked() {
                asks.push(Box::new(move |s: &mut AppState| {
                    s.straighten_harness_tray(id)
                }));
            }
        });
}

/// The Cable duct section (HWS-027): its size and slots, which are its part's, whether the
/// slots are shown, how full it is and what it is connected to.
fn duct_section(
    doc: &Document,
    document: ObjectId,
    o: &Object,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    asks: &mut Vec<Ask>,
) {
    let id = o.id;
    egui::CollapsingHeader::new(i.tr("Cable duct"))
        .id_salt(("harness_duct", id))
        .default_open(true)
        .show(ui, |ui| {
            let (w, h) = du::dimensions(doc, o);
            let fingers = du::fingers(doc, o);
            egui::Grid::new(("harness_duct_grid", id)).show(ui, |ui| {
                let mut row = |label: &str, text: String| {
                    ui.label(i.tr(label));
                    ui.label(text);
                    ui.end_row();
                };
                row("Width", format!("{w:.1} mm"));
                row("Height", format!("{h:.1} mm"));
                if let Some((finger, slot)) = fingers {
                    row("Finger width", format!("{finger:.1} mm"));
                    row("Slot width", format!("{slot:.1} mm"));
                    row("Finger pitch", format!("{:.1} mm", finger + slot));
                }
                if let Some((least, most)) = du::fill(doc, document, o) {
                    row("Minimum fill ratio", format!("{least:.0} %"));
                    row("Maximum fill ratio", format!("{most:.0} %"));
                }
                let names: Vec<&str> = du::connected(o)
                    .iter()
                    .filter_map(|d| doc.get(*d))
                    .map(|d| d.text(seized_core::harness_doc::NAME_KEY))
                    .collect();
                if !names.is_empty() {
                    row("Connected ducts", names.join(", "));
                }
            });
            if fingers.is_some() {
                let mut on = du::shows_slots(o);
                if ui.checkbox(&mut on, i.tr("Show slots")).changed() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        let v = seized_core::value::Value::Bool(on);
                        let c = seized_core::command::Change::set(id, du::SHOW_SLOTS_KEY, v);
                        s.harness_project_commit("Show slots", vec![c])
                    }));
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_paths::{self as hpa, PathKind};
    use seized_core::harness_project as hpj;

    #[test]
    fn placing_trays_from_the_app_with_a_junction_and_a_vertical_point() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let lib = s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        s.create_harness_project(
            &tmp.path().join("work"),
            "Car",
            &["A".to_string()],
            Some(&lib.display().to_string()),
            hpj::Flavour::Harness,
        )
        .unwrap();
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        s.start_harness_path(PathKind::Tray).unwrap();
        // Horizontal: the second point is held at the first's height.
        for p in [[0.0; 3], [600.0, 0.0, 90.0]] {
            s.harness_path_point(p).unwrap();
        }
        let first = s.finish_harness_path(None).unwrap();
        let doc = &s.session().unwrap().doc;
        let pts = hpa::points(doc, doc.get(first).unwrap());
        assert_eq!(pts[1].at.z, 0.0);
        // A second tray started inside the first, its last point placed vertically.
        s.start_harness_path(PathKind::Tray).unwrap();
        for p in [[300.0, 0.0, 0.0], [300.0, 400.0, 0.0]] {
            s.harness_path_point(p).unwrap();
        }
        s.harness_drawing.as_mut().unwrap().mode = Mode::Vertical;
        s.harness_path_point([310.0, 400.0, 200.0]).unwrap();
        let second = s.finish_harness_path(None).unwrap();
        let doc = &s.session().unwrap().doc;
        let pts = hpa::points(doc, doc.get(second).unwrap());
        assert_eq!(pts.last().unwrap().at, v3(300.0, 400.0, 200.0));
        assert_eq!(doc.children(ws).filter(|o| ct::is_tray(o)).count(), 3);
        assert_eq!(junction_meshes(doc, ws).len(), 1);
        s.straighten_harness_tray(second).unwrap();
        s.set_harness_tray_direction(second, Direction::TopRight)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            Direction::of(doc.get(second).unwrap().text(ct::DIRECTION_KEY)),
            Direction::TopRight
        );
        // Deleting the junction leaves the trays.
        let j = doc
            .children(ws)
            .find(|o| o.class == ct::JUNCTION_CLASS)
            .unwrap()
            .id;
        s.selection3d = vec![j];
        s.delete_harness_selection().unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(doc.children(ws).filter(|o| ct::is_tray(o)).count(), 3);
    }

    #[test]
    fn placing_ducts_from_the_app_by_one_and_two_points() {
        use seized_core::command::Change;
        use seized_core::harness_ducts as du;
        use seized_core::harness_library::ItemType;
        use seized_core::value::Value;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let lib = s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        s.create_harness_project(
            &tmp.path().join("work"),
            "Car",
            &["A".to_string()],
            Some(&lib.display().to_string()),
            hpj::Flavour::Harness,
        )
        .unwrap();
        let duct = s
            .create_harness_item(
                ItemType::CableDuct,
                &seized_core::harness_part::NewItem {
                    number: "D-1".into(),
                    category: "Ducts".into(),
                    ..Default::default()
                },
            )
            .unwrap();
        s.library_commit(
            "size",
            vec![
                Change::set(duct, seized_core::part_data::WIDTH_KEY, Value::Dec(40.0)),
                Change::set(duct, seized_core::part_data::HEIGHT_KEY, Value::Dec(60.0)),
                Change::set(
                    duct,
                    seized_core::harness_special::DELIVERY_LENGTH_KEY,
                    Value::Quantity(seized_core::units::Quantity::in_base(
                        seized_core::units::UnitGroup::Length,
                        500.0,
                    )),
                ),
            ],
        )
        .unwrap();
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        s.start_harness_path(PathKind::Duct).unwrap();
        s.harness_path_point([0.0; 3]).unwrap();
        s.harness_drawing.as_mut().unwrap().part = ("D-1".into(), String::new());
        let d1 = s.finish_harness_path(None).unwrap();
        s.start_harness_path(PathKind::Duct).unwrap();
        s.harness_drawing.as_mut().unwrap().part = ("D-1".into(), String::new());
        for p in [[520.0, 0.0, 0.0], [1020.0, 0.0, 0.0]] {
            s.harness_path_point(p).unwrap();
        }
        let d2 = s.finish_harness_path(None).unwrap();
        let doc = &s.session().unwrap().doc;
        let o1 = doc.get(d1).unwrap();
        assert_eq!(hpa::points(doc, o1)[1].at, v3(500.0, 0.0, 0.0));
        assert_eq!(du::dimensions(doc, o1), (40.0, 60.0));
        assert!(du::is_duct(doc.get(d2).unwrap()));
        let looks = crate::harness_visibility_ui::Looks::default();
        let e = hpa::evaluate(doc, o1);
        assert!(duct_mesh(doc, o1, &e.polyline, &looks).is_some());
    }
}
