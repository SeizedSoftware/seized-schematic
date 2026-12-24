//! Organizer edits in the document panel (T10.42; spec HPRJ-074, HPRJ-076, HPRJ-077,
//! HPRJ-082): the selected path's fixed length with its annotation, Split bundle at one of
//! the selected bundle's control points, Merge bundles and Merge control points for two
//! selected organizers, loops on a selected path's control points; and the shared points and
//! loops drawn in the 3D view.

use eframe::egui;
use seized_core::harness_doc as hd;
use seized_core::harness_fixed_length as fl;
use seized_core::harness_loops as lp;
use seized_core::harness_organizers::{self as ho, PointRef};
use seized_core::harness_path_parts as pp;
use seized_core::harness_paths as hpa;
use seized_core::object::ObjectId;
use seized_core::value::Value;
use seized_geom::view3d::{Mesh, Vec3, v3};

use crate::harness_library_ui::Ask;
use crate::state::AppState;

/// A new loop's diameter, mm, until changed.
const LOOP_DIAMETER: f64 = 20.0;
const LOOP_COLOR: [f32; 4] = [0.2, 0.45, 0.8, 1.0];

impl AppState {
    fn harness_organizer_commit(
        &mut self,
        what: &str,
        f: impl FnOnce(
            &seized_core::object::Document,
            ObjectId,
        ) -> Result<Vec<seized_core::command::Change>, String>,
    ) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let changes = f(self.project_doc()?, document)?;
        self.harness_project_commit(what, changes)
    }

    /// Deletes the selected objects of the open document (HWS-004: a prefabricated cable
    /// as a whole).
    pub fn delete_harness_selection(&mut self) -> Result<(), String> {
        let ids = self.selection3d.clone();
        if ids.is_empty() {
            return Err("Select what to delete".into());
        }
        self.harness_organizer_commit("Delete", |doc, d| {
            Ok(seized_core::harness_delete::delete(doc, d, &ids))
        })?;
        self.selection3d.clear();
        Ok(())
    }

    /// Split bundle (HPRJ-076) or Split cable tray (HWS-026: with a junction) at control
    /// point `cp`: the new organizer is selected with it.
    pub fn split_harness_organizer(
        &mut self,
        bundle: ObjectId,
        cp: ObjectId,
    ) -> Result<ObjectId, String> {
        let document = self.required_harness_document()?;
        let doc = self.project_doc()?;
        let (id, cs) = if doc
            .get(bundle)
            .is_some_and(seized_core::harness_trays::is_tray)
        {
            seized_core::harness_trays::split(doc, document, bundle, cp)?
        } else {
            ho::split(doc, document, bundle, cp)?
        };
        self.harness_project_commit("Split", cs)?;
        self.selection3d = vec![bundle, id];
        Ok(id)
    }

    /// Merge bundles (HPRJ-076): `b` into `a`.
    pub fn merge_harness_bundles(&mut self, a: ObjectId, b: ObjectId) -> Result<(), String> {
        self.harness_organizer_commit("Merge bundles", |doc, d| ho::merge(doc, d, a, b))?;
        self.selection3d = vec![a];
        Ok(())
    }

    /// Merge control points (HPRJ-077): `from` onto `to`.
    pub fn merge_harness_points(&mut self, from: PointRef, to: PointRef) -> Result<(), String> {
        self.harness_organizer_commit("Merge control points", |doc, d| {
            ho::merge_points(doc, d, from, to)
        })
    }

    /// Loop (HPRJ-082) on control point `cp`: one turn of the default diameter.
    pub fn add_harness_loop(&mut self, cp: ObjectId) -> Result<ObjectId, String> {
        let document = self.required_harness_document()?;
        let (id, c) = lp::add(self.project_doc()?, document, cp, LOOP_DIAMETER, 1)?;
        self.harness_project_commit("Loop", vec![c])?;
        Ok(id)
    }

    /// Path `id`'s fixed length (HPRJ-074): `required` (none: no fixed length), snapping,
    /// and its own tolerance (none: the document's).
    pub fn set_harness_fixed_length(
        &mut self,
        id: ObjectId,
        required: Option<f64>,
        snap: bool,
        tolerance: Option<f64>,
    ) -> Result<(), String> {
        let doc = self.project_doc()?;
        let cs = fl::set(
            doc.get(id).ok_or("No such path")?,
            required,
            snap,
            tolerance,
        )?;
        self.harness_project_commit("Fixed length", cs)
    }

    /// Place a special component (HWS-008): the part chosen in the part navigator on control
    /// point `cp`, or `offset` (forward, mm) from it along its segment.
    pub fn place_harness_special(
        &mut self,
        cp: ObjectId,
        offset: Option<(bool, f64)>,
    ) -> Result<ObjectId, String> {
        let document = self.required_harness_document()?;
        let (number, variant) = self.store_navigator_part()?;
        let doc = self.project_doc()?;
        let part = seized_core::part_reference::stored(doc, &number, &variant)
            .ok_or("The part is not in the project")?;
        let (id, cs) = pp::place_on_path(doc, document, part, cp, offset)?;
        self.harness_project_commit("Special component", cs)?;
        self.selection3d = vec![id];
        Ok(id)
    }

    /// Remove special component from bundle (HWS-008): it stays where it is, off the path.
    pub fn remove_harness_special(&mut self, id: ObjectId) -> Result<(), String> {
        let doc = self.project_doc()?;
        let at = hd::position(doc.get(id).ok_or("No such part")?);
        let cs = pp::remove_from_path(doc, id, at)?;
        self.harness_project_commit("Remove special component", cs)
    }

    /// Merge control points with a clip (HWS-010): `cp` onto `clip`'s clip point, or with
    /// `clip_moves` the clip onto `cp`.
    pub fn merge_harness_clip(
        &mut self,
        cp: ObjectId,
        clip: ObjectId,
        clip_moves: bool,
    ) -> Result<(), String> {
        self.harness_organizer_commit("Merge with clip", |doc, d| {
            if clip_moves {
                pp::clip_onto_point(doc, d, clip, cp)
            } else {
                pp::point_onto_clip(doc, cp, clip)
            }
        })
    }

    /// A ribbon cable control point's fold (HWS-005).
    pub fn set_harness_fold(
        &mut self,
        point: ObjectId,
        fold: seized_core::harness_ribbon::Fold,
    ) -> Result<(), String> {
        let c = seized_core::harness_ribbon::set_fold(self.project_doc()?, point, fold)?;
        self.harness_project_commit("Fold", vec![c])
    }

    /// Branch (HWS-005): `wires` wires of ribbon cable `ribbon` leave it at `point`; the
    /// branch is selected.
    pub fn branch_harness_ribbon(
        &mut self,
        ribbon: ObjectId,
        point: ObjectId,
        wires: usize,
    ) -> Result<ObjectId, String> {
        let document = self.required_harness_document()?;
        let (id, cs) = seized_core::harness_ribbon::branch(
            self.project_doc()?,
            document,
            ribbon,
            point,
            wires,
        )?;
        self.harness_project_commit("Branch", cs)?;
        self.selection3d = vec![id];
        Ok(id)
    }

    /// A loop's diameter and turns (HPRJ-082), its length following.
    pub fn set_harness_loop(
        &mut self,
        id: ObjectId,
        diameter: f64,
        turns: i64,
    ) -> Result<(), String> {
        let doc = self.project_doc()?;
        let cs = lp::set_turns(doc.get(id).ok_or("No such loop")?, diameter, turns)?;
        self.harness_project_commit("Loop", cs)
    }
}

/// Document `document`'s shared points (HPRJ-077): where, how large (half, mm), in its
/// shared point colour.
pub fn shared_marks(
    doc: &seized_core::object::Document,
    document: ObjectId,
) -> impl Iterator<Item = (Vec3, f64, [f32; 4])> {
    let [r, g, b] = ho::shared_color(doc, document).map(|c| f32::from(c) / 255.0);
    ho::shared_points(doc, document)
        .into_iter()
        .map(move |p| (p, 2.0, [r, g, b, 1.0]))
}

/// The meshes of its loops (HPRJ-082): rings around their control points.
pub fn loop_meshes(
    doc: &seized_core::object::Document,
    document: ObjectId,
) -> Vec<(ObjectId, Mesh)> {
    let mut out = Vec::new();
    for l in doc.children(document).filter(|o| o.class == lp::CLASS) {
        let Some(cp) = ObjectId::parse(l.text(lp::AT_KEY)).and_then(|id| doc.get(id)) else {
            continue;
        };
        let at = hpa::CP_POSITION_KEYS.map(|k| cp.get(k).and_then(Value::as_dec).unwrap_or(0.0));
        let r = l
            .get(lp::DIAMETER_KEY)
            .and_then(Value::as_dec)
            .unwrap_or(LOOP_DIAMETER)
            / 2.0;
        // The ring stands upright above its point.
        let ring: Vec<_> = (0..=24)
            .map(|k| {
                let a = std::f64::consts::TAU * k as f64 / 24.0;
                v3(at[0] + r * a.sin(), at[1], at[2] + r - r * a.cos())
            })
            .collect();
        out.push((l.id, Mesh::tube(&ring, 0.8, 6, LOOP_COLOR)));
    }
    out
}

/// A typed length in mm; a decimal comma is accepted, empty is none.
fn mm(t: &str) -> Result<Option<f64>, String> {
    let t = t.trim().replace(',', ".");
    if t.is_empty() {
        return Ok(None);
    }
    t.parse()
        .map(Some)
        .map_err(|_| format!("{t} is no length in mm"))
}

/// Path `o`'s fixed length (HPRJ-074): Fixed length, Required length, Snap and Customized
/// tolerance, and the annotation of its Length against the required one.
fn fixed_length(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    doc: &seized_core::object::Document,
    o: &seized_core::object::Object,
    asks: &mut Vec<Ask>,
) {
    let id = o.id;
    let f = fl::fixed(doc, o);
    let salt = egui::Id::unique(("harness_fixed_length", id));
    let mut draft: (bool, String, bool, String) =
        ui.data_mut(|x| x.get_temp(salt)).unwrap_or_else(|| {
            (
                f.is_some(),
                f.map(|f| f.required.to_string()).unwrap_or_default(),
                f.is_some_and(|f| f.snap),
                o.get(fl::TOLERANCE_KEY)
                    .and_then(Value::as_dec)
                    .map(|t| t.to_string())
                    .unwrap_or_default(),
            )
        });
    ui.horizontal_wrapped(|ui| {
        ui.checkbox(&mut draft.0, i.tr("Fixed length"));
        ui.add_enabled(
            draft.0,
            egui::TextEdit::singleline(&mut draft.1).desired_width(50.0),
        )
        .on_hover_text(i.tr("Required length"));
        ui.add_enabled(draft.0, egui::Checkbox::new(&mut draft.2, i.tr("Snap")));
        ui.add_enabled(
            draft.0,
            egui::TextEdit::singleline(&mut draft.3).desired_width(40.0),
        )
        .on_hover_text(i.tr("Customized tolerance; empty for the document's"));
        if ui.button(i.tr("Set")).clicked() {
            let d = draft.clone();
            asks.push(Box::new(move |s: &mut AppState| {
                let required = if d.0 {
                    Some(mm(&d.1)?.ok_or("Enter the required length")?)
                } else {
                    None
                };
                s.set_harness_fixed_length(id, required, d.2, mm(&d.3)?)
            }));
        }
    });
    ui.data_mut(|x| x.insert_temp(salt, draft));
    if let Some(a) = fl::annotation(doc, o) {
        let ok = fl::within(doc, o) == Some(true);
        let color = if ok {
            ui.visuals().text_color()
        } else {
            ui.visuals().warn_fg_color
        };
        ui.colored_label(color, a);
    }
}

/// The organizers section (HPRJ-074, HPRJ-076, HPRJ-077, HPRJ-082).
pub fn section(state: &AppState, ui: &mut egui::Ui, i: &crate::i18n::I18n, asks: &mut Vec<Ask>) {
    let Ok(doc) = state.project_doc() else { return };
    let paths: Vec<&seized_core::object::Object> = state
        .selection3d
        .iter()
        .filter_map(|id| doc.get(*id))
        .filter(|o| o.class == hd::PATH_CLASS)
        .collect();
    if paths.is_empty() {
        return;
    }
    egui::CollapsingHeader::new(i.tr("Organizers"))
        .id_salt("harness_organizers")
        .show(ui, |ui| {
            let o = paths[0];
            let id = o.id;
            let is_bundle = matches!(o.text(hd::PATH_KIND_KEY), "bundle" | "tray");
            let ribbon = seized_core::harness_ribbon::is_ribbon(doc, o);
            // HWS-010: a clip among the selection.
            let clip = state
                .selection3d
                .iter()
                .filter_map(|id| doc.get(*id))
                .find(|p| {
                    p.class == hd::PLACEMENT_CLASS
                        && hd::item_type(p) == Some(seized_core::harness_library::ItemType::Clip)
                })
                .map(|p| p.id);
            // HWS-008: the offset of a special component placed from a point.
            let salt = egui::Id::unique(("harness_special_offset", id));
            let (mut forward, mut distance): (bool, f64) =
                ui.data_mut(|x| x.get_temp(salt)).unwrap_or((true, 0.0));
            ui.horizontal(|ui| {
                ui.label(i.tr("Offset"));
                ui.add(
                    egui::DragValue::new(&mut distance)
                        .range(0.0..=100_000.0)
                        .suffix(" mm"),
                );
                ui.checkbox(&mut forward, i.tr("Towards the end"));
            });
            ui.data_mut(|x| x.insert_temp(salt, (forward, distance)));
            let offset = Some((forward, distance));
            fixed_length(ui, i, doc, o, asks);
            // Each control point: Split (bundles) and Loop.
            for (k, c) in hpa::control_points(doc, id).iter().enumerate() {
                let cp = c.id;
                ui.horizontal(|ui| {
                    ui.label(format!("{} {}", i.tr("Point"), k + 1));
                    if is_bundle && ui.button(i.tr("Split")).clicked() {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.split_harness_organizer(id, cp).map(drop)
                        }));
                    }
                    if ui.button(i.tr("Loop")).clicked() {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.add_harness_loop(cp).map(drop)
                        }));
                    }
                    // HWS-008: the navigator's special component here, or offset.
                    if ui
                        .button(i.tr("Special component"))
                        .on_hover_text(i.tr("The part chosen in the part navigator"))
                        .clicked()
                    {
                        let off = offset.filter(|(_, d)| *d > 0.0);
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.place_harness_special(cp, off).map(drop)
                        }));
                    }
                    // HWS-010: with a clip selected too.
                    if let Some(clip) = clip {
                        if ui.button(i.tr("Onto clip")).clicked() {
                            asks.push(Box::new(move |s: &mut AppState| {
                                s.merge_harness_clip(cp, clip, false)
                            }));
                        }
                        if ui.button(i.tr("Clip here")).clicked() {
                            asks.push(Box::new(move |s: &mut AppState| {
                                s.merge_harness_clip(cp, clip, true)
                            }));
                        }
                    }
                    // HWS-005: a ribbon cable's fold and branches.
                    if ribbon {
                        use seized_core::harness_ribbon::Fold;
                        let now = Fold::of(c);
                        egui::ComboBox::from_id_salt(("harness_fold", cp))
                            .selected_text(i.tr(now.label()))
                            .show_ui(ui, |ui| {
                                for f in Fold::ALL {
                                    if ui.selectable_label(f == now, i.tr(f.label())).clicked() {
                                        asks.push(Box::new(move |s: &mut AppState| {
                                            s.set_harness_fold(cp, f)
                                        }));
                                    }
                                }
                            })
                            .response
                            .accessible_name(i.tr("Fold"));
                        let salt = egui::Id::unique(("harness_branch_wires", cp));
                        let mut n: usize = ui.data_mut(|x| x.get_temp(salt)).unwrap_or(1);
                        ui.add(egui::DragValue::new(&mut n).range(1..=64))
                            .on_hover_text(i.tr("Wires in branch"));
                        ui.data_mut(|x| x.insert_temp(salt, n));
                        if ui.button(i.tr("Branch")).clicked() {
                            asks.push(Box::new(move |s: &mut AppState| {
                                s.branch_harness_ribbon(id, cp, n).map(drop)
                            }));
                        }
                    }
                });
            }
            // The path's loops: diameter and number of loops; the length follows.
            for l in lp::of_path(doc, o) {
                let lid = l.id;
                let salt = egui::Id::unique(("harness_loop", lid));
                let d0 = l
                    .get(lp::DIAMETER_KEY)
                    .and_then(Value::as_dec)
                    .unwrap_or(0.0);
                let n0 = l.get(lp::TURNS_KEY).and_then(Value::as_int).unwrap_or(1);
                let (mut d, mut n): (f64, i64) =
                    ui.data_mut(|x| x.get_temp(salt)).unwrap_or((d0, n0));
                ui.horizontal(|ui| {
                    ui.label(l.text(hd::NAME_KEY));
                    ui.add(
                        egui::DragValue::new(&mut d)
                            .range(0.1..=1000.0)
                            .suffix(" mm"),
                    );
                    ui.add(egui::DragValue::new(&mut n).range(1..=100));
                    ui.label(format!(
                        "{} {:.1} mm",
                        i.tr("Length"),
                        l.get(lp::LENGTH_KEY).and_then(Value::as_dec).unwrap_or(0.0)
                    ));
                    if (d, n) != (d0, n0) && ui.button(i.tr("Set")).clicked() {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.set_harness_loop(lid, d, n)
                        }));
                    }
                });
                ui.data_mut(|x| x.insert_temp(salt, (d, n)));
            }
            // Two organizers: Merge bundles, and a point of the first onto one of the
            // second.
            if let [a, b, ..] = paths.as_slice() {
                let (a, b) = (a.id, b.id);
                if ui.button(i.tr("Merge bundles")).clicked() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.merge_harness_bundles(a, b)
                    }));
                }
                let salt = egui::Id::unique(("harness_merge_points", a, b));
                let (mut from, mut to): (usize, usize) =
                    ui.data_mut(|x| x.get_temp(salt)).unwrap_or((0, 0));
                let count = |id: ObjectId| doc.get(id).map_or(0, |o| hpa::points(doc, o).len());
                ui.horizontal(|ui| {
                    ui.label(i.tr("Merge control points"));
                    ui.add(egui::DragValue::new(&mut from).range(0..=count(a).saturating_sub(1)));
                    ui.label(">");
                    ui.add(egui::DragValue::new(&mut to).range(0..=count(b).saturating_sub(1)));
                    if ui.button(i.tr("Merge")).clicked() {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.merge_harness_points(
                                PointRef {
                                    path: a,
                                    index: from,
                                },
                                PointRef { path: b, index: to },
                            )
                        }));
                    }
                });
                ui.data_mut(|x| x.insert_temp(salt, (from, to)));
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_paths::PathKind;
    use seized_core::harness_project as hpj;

    #[test]
    fn split_merge_and_a_loop_from_the_app() {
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
        s.start_harness_path(PathKind::Bundle).unwrap();
        for p in [[0.0; 3], [50.0, 0.0, 0.0], [100.0, 0.0, 0.0]] {
            s.harness_path_point(p).unwrap();
        }
        let b = s.finish_harness_path(None).unwrap();
        let cp = hpa::control_points(&s.session().unwrap().doc, b)[0].id;
        let n = s.split_harness_organizer(b, cp).unwrap();
        assert_eq!(s.selection3d, vec![b, n]);
        // The split point is shared and drawn.
        let doc = &s.session().unwrap().doc;
        assert_eq!(ho::shared_points(doc, ws).len(), 1);
        assert_eq!(shared_marks(doc, ws).count(), 1);
        s.merge_harness_bundles(b, n).unwrap();
        let doc = &s.session().unwrap().doc;
        assert!(doc.get(n).is_none());
        assert_eq!(hpa::points(doc, doc.get(b).unwrap()).len(), 3);
        // A loop on the merged bundle's point, then three turns.
        let cp = hpa::control_points(doc, b)[0].id;
        let l = s.add_harness_loop(cp).unwrap();
        s.set_harness_loop(l, 20.0, 3).unwrap();
        // HPRJ-074: a fixed length on the bundle, refused at 0.
        assert!(
            s.set_harness_fixed_length(b, Some(0.0), true, None)
                .is_err()
        );
        s.set_harness_fixed_length(b, Some(400.0), true, Some(2.0))
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let f = fl::fixed(doc, doc.get(b).unwrap()).unwrap();
        assert_eq!((f.required, f.tolerance, f.snap), (400.0, 2.0, true));
        let doc = &s.session().unwrap().doc;
        let o = doc.get(b).unwrap();
        assert!((lp::embedded(doc, o) - lp::turns_length(20.0, 3)).abs() < 1e-9);
        assert_eq!(loop_meshes(doc, ws).len(), 1);
    }

    #[test]
    fn a_fuse_from_the_navigator_placed_off_a_point_and_removed() {
        use seized_core::harness_library::ItemType;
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
        s.create_harness_item(
            ItemType::Fuse,
            &seized_core::harness_part::NewItem {
                number: "F-1".into(),
                category: "Fuses".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        s.start_harness_path(PathKind::Bundle).unwrap();
        for p in [[0.0; 3], [100.0, 0.0, 0.0], [200.0, 0.0, 0.0]] {
            s.harness_path_point(p).unwrap();
        }
        let b = s.finish_harness_path(None).unwrap();
        let cp = hpa::control_points(&s.session().unwrap().doc, b)[0].id;
        // Nothing chosen in the navigator yet.
        assert!(s.place_harness_special(cp, None).is_err());
        s.harness_navigator = Some(crate::harness_place_ui::PartNavigator {
            chosen: Some(("F-1".into(), String::new())),
            ..Default::default()
        });
        // HWS-008 AC: 50 mm back from the point, then off the path again.
        let f = s.place_harness_special(cp, Some((false, 50.0))).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(hd::position(doc.get(f).unwrap()), [50.0, 0.0, 0.0]);
        assert_eq!(hpa::control_points(doc, b).len(), 2);
        s.remove_harness_special(f).unwrap();
        let doc = &s.session().unwrap().doc;
        assert!(pp::on_point(doc.get(f).unwrap()).is_none());
        assert_eq!(hpa::control_points(doc, b).len(), 2);
        assert_eq!(pp::bill_of_materials(doc, ws)[0].number, "F-1");
    }
}
