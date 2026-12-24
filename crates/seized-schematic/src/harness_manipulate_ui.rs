//! Move, Rotate, Scale, Anchored and constraints in harness 3D documents (T10.35; spec
//! HPRJ-060, HPRJ-071, HPRJ-078): the document panel's Manipulate section works on the
//! objects selected in the 3D view, in global or local coordinates; Create constraint makes
//! the first selected object the master of the others; the Constraints list deletes and
//! toggles them.

use eframe::egui;
use seized_core::harness_doc as hd;
use seized_core::harness_fixed_length as fl;
use seized_core::harness_manipulate as hm;
use seized_core::object::{Object, ObjectId};

use crate::harness_library_ui::Ask;
use crate::state::AppState;
use crate::widgets;

/// What the Manipulate section holds between frames.
#[derive(Debug, Clone, PartialEq)]
pub struct ManipulateDraft {
    pub local: bool,
    pub delta: [String; 3],
    pub axis: usize,
    pub degrees: String,
    pub scale: String,
}

impl Default for ManipulateDraft {
    fn default() -> Self {
        ManipulateDraft {
            local: false,
            delta: ["0".into(), "0".into(), "0".into()],
            axis: 2,
            degrees: "90".into(),
            scale: "1".into(),
        }
    }
}

fn number(t: &str) -> Result<f64, String> {
    t.trim()
        .replace(',', ".")
        .parse()
        .map_err(|_| format!("{t} is no number"))
}

impl AppState {
    /// Move (HPRJ-078): the objects `ids` and their slaves by `delta`. A snapping
    /// fixed-length path coming within its tolerance takes exactly its required length
    /// (HPRJ-074).
    pub fn move_harness_objects(
        &mut self,
        ids: &[ObjectId],
        delta: [f64; 3],
        local: bool,
    ) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let doc = self.project_doc()?;
        let by = |t: f64| hm::move_objects(doc, document, ids, delta.map(|v| v * t), local);
        let cs = by(fl::snap(doc, document, &by))?;
        self.harness_project_commit("Move", cs)
    }

    /// Rotate (HPRJ-078): the objects `ids` and their slaves by `degrees` about `axis`,
    /// fixed lengths snapping as in Move.
    pub fn rotate_harness_objects(
        &mut self,
        ids: &[ObjectId],
        axis: usize,
        degrees: f64,
        local: bool,
    ) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let doc = self.project_doc()?;
        let by = |t: f64| hm::rotate_objects(doc, document, ids, axis, degrees * t, local);
        let cs = by(fl::snap(doc, document, &by))?;
        self.harness_project_commit("Rotate", cs)
    }

    /// Scale (HPRJ-078): imported model `id`.
    pub fn scale_harness_model(&mut self, id: ObjectId, scale: f64) -> Result<(), String> {
        let o = self.project_doc()?.get(id).ok_or("No such object")?;
        let c = hm::set_scale(o, scale)?;
        self.harness_project_commit("Scale", vec![c])
    }

    /// Anchored (HPRJ-071) for each of `ids`.
    pub fn anchor_harness_objects(&mut self, ids: &[ObjectId], on: bool) -> Result<(), String> {
        let doc = self.project_doc()?;
        let cs = ids
            .iter()
            .map(|id| hm::set_anchored(doc.get(*id).ok_or("An object is gone")?, on))
            .collect::<Result<Vec<_>, String>>()?;
        self.harness_project_commit(if on { "Anchor" } else { "Release anchor" }, cs)
    }

    /// Create simple constraint (HPRJ-060): `master` over each of `slaves`.
    pub fn constrain_harness_objects(
        &mut self,
        master: ObjectId,
        slaves: &[ObjectId],
    ) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let cs = hm::add_constraints(
            self.project_doc()?,
            document,
            master,
            slaves,
            hm::SIMPLE,
            0.0,
        )?;
        self.harness_project_commit("Create constraint", cs)
    }

    /// Delete (HPRJ-060): constraint `c` with its master's others.
    pub fn delete_harness_constraint(&mut self, c: ObjectId) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let cs = hm::delete_constraint(self.project_doc()?, document, c);
        self.harness_project_commit("Delete constraint", cs)
    }

    /// The Offset of constraint `c` (HPRJ-060).
    pub fn offset_harness_constraint(&mut self, c: ObjectId, offset: f64) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let cs = hm::set_offset(self.project_doc()?, document, c, offset)?;
        self.harness_project_commit("Offset", cs)
    }

    /// Toggle master/slave (HPRJ-060).
    pub fn toggle_harness_constraint(&mut self, c: ObjectId) -> Result<(), String> {
        let o = self.project_doc()?.get(c).ok_or("No such constraint")?;
        let cs = hm::toggle(o)?;
        self.harness_project_commit("Toggle master/slave", cs)
    }
}

/// The Offset field of constraint `c`, where it has one (HPRJ-060).
pub(crate) fn offset_field(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    c: &Object,
    asks: &mut Vec<Ask>,
) {
    let Some(offset) = hm::offset(c) else {
        ui.label("");
        return;
    };
    let id = c.id;
    let mut text = offset.to_string();
    ui.horizontal(|ui| {
        let label = ui.label(i.tr("Offset"));
        if widgets::kept(ui, ("harness_offset", id), &mut text, |ui, t| {
            ui.add(widgets::text_field(t, 60.0)).labelled_by(label.id)
        }) {
            asks.push(Box::new(move |s: &mut AppState| {
                s.offset_harness_constraint(id, number(&text)?)
            }));
        }
    });
}

/// The Manipulate section of the document panel (HPRJ-060, HPRJ-071, HPRJ-078).
pub fn section(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    document: ObjectId,
    d: &mut ManipulateDraft,
    asks: &mut Vec<Ask>,
) {
    let Ok(doc) = state.project_doc() else { return };
    let ids: Vec<ObjectId> = state
        .selection3d
        .iter()
        .copied()
        .filter(|id| doc.get(*id).is_some_and(hm::movable))
        .collect();
    egui::CollapsingHeader::new(i.tr("Manipulate"))
        .id_salt(("harness_manipulate", document))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.radio_value(&mut d.local, false, i.tr("Global"));
                ui.radio_value(&mut d.local, true, i.tr("Local"));
                ui.label(format!("{} {}", ids.len(), i.tr("selected")));
            });
            ui.horizontal(|ui| {
                for (t, axis) in d.delta.iter_mut().zip(["X", "Y", "Z"]) {
                    ui.label(axis);
                    ui.add(egui::TextEdit::singleline(t).desired_width(40.0));
                }
                if ui.button(i.tr("Move")).clicked() {
                    let (delta, local, ids) = (d.delta.clone(), d.local, ids.clone());
                    asks.push(Box::new(move |s: &mut AppState| {
                        let v = [number(&delta[0])?, number(&delta[1])?, number(&delta[2])?];
                        s.move_harness_objects(&ids, v, local)
                    }));
                }
            });
            ui.horizontal(|ui| {
                for (k, axis) in ["X", "Y", "Z"].iter().enumerate() {
                    ui.radio_value(&mut d.axis, k, *axis);
                }
                ui.add(egui::TextEdit::singleline(&mut d.degrees).desired_width(40.0));
                ui.label("°");
                if ui.button(i.tr("Rotate")).clicked() {
                    let (deg, axis, local, ids) = (d.degrees.clone(), d.axis, d.local, ids.clone());
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.rotate_harness_objects(&ids, axis, number(&deg)?, local)
                    }));
                }
            });
            // HPRJ-071: Anchored for the selection.
            let all_anchored =
                !ids.is_empty() && ids.iter().filter_map(|id| doc.get(*id)).all(hm::anchored);
            let mut on = all_anchored;
            if ui
                .add_enabled(
                    !ids.is_empty(),
                    egui::Checkbox::new(&mut on, i.tr("Anchored")),
                )
                .changed()
            {
                let ids = ids.clone();
                asks.push(Box::new(move |s: &mut AppState| {
                    s.anchor_harness_objects(&ids, on)
                }));
            }
            // HPRJ-078: Scale for one imported model.
            if let [id] = ids.as_slice()
                && doc
                    .get(*id)
                    .is_some_and(seized_core::harness_doc_exchange::is_imported)
            {
                let id = *id;
                ui.horizontal(|ui| {
                    ui.label(i.tr("Scale"));
                    ui.add(egui::TextEdit::singleline(&mut d.scale).desired_width(40.0));
                    if ui.button(i.tr("Set")).clicked() {
                        let t = d.scale.clone();
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.scale_harness_model(id, number(&t)?)
                        }));
                    }
                });
            }
            ui.separator();
            // HPRJ-060: the first selected object is the master of the others.
            if ui
                .add_enabled(ids.len() >= 2, egui::Button::new(i.tr("Create constraint")))
                .clicked()
            {
                let (master, slaves) = (ids[0], ids[1..].to_vec());
                asks.push(Box::new(move |s: &mut AppState| {
                    s.constrain_harness_objects(master, &slaves)
                }));
            }
            ui.strong(i.tr("Constraints"));
            let label = |id: ObjectId| {
                doc.get(id)
                    .map(|o| {
                        let n = o.text(hd::NAME_KEY);
                        if n.is_empty() {
                            o.class.clone()
                        } else {
                            n.to_string()
                        }
                    })
                    .unwrap_or_default()
            };
            egui::Grid::new(("harness_constraints", document))
                .striped(true)
                .show(ui, |ui| {
                    for c in hm::constraints(doc, document) {
                        let Some((m, s)) = hm::ends(c) else { continue };
                        let id = c.id;
                        ui.label(format!("{} > {}", label(m), label(s)));
                        ui.label(c.text(hm::CONSTRAINT_KIND_KEY));
                        offset_field(ui, i, c, asks);
                        if ui.small_button(i.tr("Toggle master/slave")).clicked() {
                            asks.push(Box::new(move |s: &mut AppState| {
                                s.toggle_harness_constraint(id)
                            }));
                        }
                        if ui.small_button(i.tr("Delete")).clicked() {
                            asks.push(Box::new(move |s: &mut AppState| {
                                s.delete_harness_constraint(id)
                            }));
                        }
                        ui.end_row();
                    }
                });
        });
}

#[cfg(test)]
mod tests {
    use crate::actions::tests::test_state;
    use seized_core::harness_doc as hd;
    use seized_core::harness_manipulate as hm;
    use seized_core::harness_navigator::At;
    use seized_core::harness_project as hpj;
    use seized_core::object::ObjectId;

    #[test]
    fn constraints_anchoring_and_rotation_about_local_z() {
        // T10.35 AC.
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
        crate::harness_place_ui::tests::library_connector(&mut s, "C-1");
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        let place = |s: &mut crate::state::AppState, x: f64| {
            s.place_harness_part(
                ws,
                crate::harness_place_ui::Source::Library,
                "C-1",
                "",
                At::Free([x, 0.0, 0.0]),
            )
            .unwrap()
        };
        let (a, b, c) = (
            place(&mut s, 0.0),
            place(&mut s, 100.0),
            place(&mut s, 200.0),
        );
        let at = |s: &crate::state::AppState, id: ObjectId| {
            hd::position(s.session().unwrap().doc.get(id).unwrap())
        };
        // HPRJ-060: a master with two slaves; moving the master moves both.
        s.constrain_harness_objects(a, &[b, c]).unwrap();
        s.move_harness_objects(&[a], [0.0, 10.0, 0.0], false)
            .unwrap();
        assert_eq!(at(&s, b), [100.0, 10.0, 0.0]);
        assert_eq!(at(&s, c), [200.0, 10.0, 0.0]);
        // Moving a slave moves only it.
        s.move_harness_objects(&[b], [0.0, 5.0, 0.0], false)
            .unwrap();
        assert_eq!(at(&s, a), [0.0, 10.0, 0.0]);
        // Toggled, B is the master of A: moving B takes A along, and A's slave C with it.
        let first = hm::constraints(&s.session().unwrap().doc, ws)
            .into_iter()
            .find(|k| hm::ends(k).map(|(_, sl)| sl) == Some(b))
            .unwrap()
            .id;
        s.toggle_harness_constraint(first).unwrap();
        s.move_harness_objects(&[b], [1.0, 0.0, 0.0], false)
            .unwrap();
        assert_eq!(at(&s, a), [1.0, 10.0, 0.0]);
        assert_eq!(at(&s, c), [201.0, 10.0, 0.0]);
        // HPRJ-071: Move refuses an anchored connector; a master with an anchored slave
        // stays too.
        s.anchor_harness_objects(&[c], true).unwrap();
        assert!(
            s.move_harness_objects(&[c], [1.0, 0.0, 0.0], false)
                .is_err()
        );
        assert!(
            s.move_harness_objects(&[a], [1.0, 0.0, 0.0], false)
                .is_err()
        );
        s.anchor_harness_objects(&[c], false).unwrap();
        // Deleting a constraint removes its master's others too.
        let any = hm::constraints(&s.session().unwrap().doc, ws)[0].id;
        s.delete_harness_constraint(any).unwrap();
        assert!(hm::constraints(&s.session().unwrap().doc, ws).len() < 2);
        // HPRJ-078: two connectors turned together by 90 degrees about their local Z.
        let doc = &s.session().unwrap().doc;
        for id in hm::constraints(doc, ws)
            .iter()
            .map(|k| k.id)
            .collect::<Vec<_>>()
        {
            s.delete_harness_constraint(id).unwrap();
        }
        s.rotate_harness_objects(&[b, c], 2, 90.0, true).unwrap();
        let doc = &s.session().unwrap().doc;
        for id in [b, c] {
            let o = doc.get(id).unwrap();
            let x = hm::orientation(o).rotate(seized_geom::view3d::v3(1.0, 0.0, 0.0));
            assert!(x.x.abs() < 1e-9 && (x.y - 1.0).abs() < 1e-9, "{x:?}");
        }
        // Each turned about its own origin: neither moved.
        assert_eq!(at(&s, c), [201.0, 10.0, 0.0]);
        // Only imported geometry is scaled.
        assert!(s.scale_harness_model(b, 2.0).is_err());
    }
}
