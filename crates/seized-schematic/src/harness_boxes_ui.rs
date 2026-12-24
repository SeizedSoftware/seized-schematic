//! Boxes in the app (T10.51; spec HWS-031): the document panel's Boxes section. Create
//! device box and Create PLC box; with placements (or a box, to nest it) selected, Add to
//! the chosen box and Remove from; with a box selected, its members, its part number and
//! Main part (the part chosen in the part navigator, placed at the box's centre). Move,
//! Rotate and Delete take a selected box as the other objects.

use eframe::egui;
use seized_core::harness_boxes::{self as bx, Kind};
use seized_core::harness_doc as hd;
use seized_core::object::ObjectId;

use crate::harness_library_ui::Ask;
use crate::state::AppState;

impl AppState {
    /// Create (HWS-031): an empty box of `kind`, selected.
    pub fn create_harness_box(&mut self, kind: Kind) -> Result<ObjectId, String> {
        let document = self.required_harness_document()?;
        let (id, c) = bx::create(self.project_doc()?, document, kind);
        self.harness_project_commit(kind.label(), vec![c])?;
        self.selection3d = vec![id];
        Ok(id)
    }

    /// Add to (HWS-031): `objects` into box `b`.
    pub fn add_to_harness_box(&mut self, b: ObjectId, objects: &[ObjectId]) -> Result<(), String> {
        let cs = bx::add(self.project_doc()?, b, objects)?;
        self.harness_project_commit("Add to box", cs)
    }

    /// Remove from (HWS-031): `objects` out of their boxes.
    pub fn remove_from_harness_box(&mut self, objects: &[ObjectId]) -> Result<(), String> {
        let cs = bx::remove(self.project_doc()?, objects)?;
        self.harness_project_commit("Remove from box", cs)
    }

    /// Main part (HWS-031): the navigator's part placed as box `b`'s main part at the
    /// centre of its members.
    pub fn set_harness_box_main_part(&mut self, b: ObjectId) -> Result<ObjectId, String> {
        let document = self.required_harness_document()?;
        let (n, v) = self.store_navigator_part()?;
        let doc = self.project_doc()?;
        let part = seized_core::part_reference::stored(doc, &n, &v)
            .ok_or("The part is not in the project")?;
        let at = doc.get(b).map_or([0.0; 3], |o| {
            seized_core::harness_manipulate::origin(doc, o)
        });
        let (id, cs) = bx::set_main_part(doc, document, b, part, at)?;
        self.harness_project_commit("Main part", cs)?;
        Ok(id)
    }
}

/// The document panel's Boxes section.
pub fn section(state: &AppState, ui: &mut egui::Ui, i: &crate::i18n::I18n, asks: &mut Vec<Ask>) {
    let Ok(doc) = state.project_doc() else { return };
    let Some(document) = state.open_harness_document_id() else {
        return;
    };
    let salt = egui::Id::unique("harness_boxes_target");
    let mut target: Option<ObjectId> = ui.data_mut(|x| x.get_temp(salt)).flatten();
    egui::CollapsingHeader::new(i.tr("Boxes"))
        .id_salt("harness_boxes_section")
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                for kind in [Kind::Device, Kind::Plc] {
                    if ui.button(i.tr(kind.label())).clicked() {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.create_harness_box(kind).map(drop)
                        }));
                    }
                }
            });
            let selected = state.selection3d.clone();
            if let Some(b) = selected
                .first()
                .and_then(|id| doc.get(*id))
                .filter(|o| o.class == bx::CLASS)
            {
                let id = b.id;
                ui.label(format!(
                    "{}: {}",
                    i.tr("Part number"),
                    bx::part_number(doc, document, id)
                ));
                if ui
                    .button(i.tr("Main part"))
                    .on_hover_text(i.tr("The part chosen in the part navigator"))
                    .clicked()
                {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.set_harness_box_main_part(id).map(drop)
                    }));
                }
                for m in bx::members(doc, document, id) {
                    ui.horizontal(|ui| {
                        ui.label(doc.get(m).map_or("", |o| o.text(hd::NAME_KEY)));
                        if doc
                            .get(m)
                            .is_some_and(|o| o.text(bx::MAIN_OF_KEY).is_empty())
                            && ui.small_button(i.tr("Remove from box")).clicked()
                        {
                            asks.push(Box::new(move |s: &mut AppState| {
                                s.remove_from_harness_box(&[m])
                            }));
                        }
                    });
                }
            }
            let boxes = bx::boxes(doc, document);
            if selected.is_empty() || boxes.is_empty() {
                return;
            }
            // HWS-031: chosen automatically when there is only one box.
            if boxes.len() == 1 || target.is_some_and(|t| !boxes.iter().any(|b| b.id == t)) {
                target = Some(boxes[0].id);
            }
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("harness_box_target")
                    .selected_text(
                        target
                            .and_then(|t| doc.get(t))
                            .map_or("", |b| b.text(hd::NAME_KEY)),
                    )
                    .show_ui(ui, |ui| {
                        for b in &boxes {
                            ui.selectable_value(&mut target, Some(b.id), b.text(hd::NAME_KEY));
                        }
                    })
                    .response
                    .accessible_name(i.tr("Box"));
                if let Some(t) = target {
                    let ids = selected.clone();
                    if ui.button(i.tr("Add to box")).clicked() {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.add_to_harness_box(t, &ids)
                        }));
                    }
                }
                if selected
                    .iter()
                    .any(|id| doc.get(*id).and_then(bx::box_of).is_some())
                {
                    let ids = selected.clone();
                    if ui.button(i.tr("Remove from box")).clicked() {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.remove_from_harness_box(&ids)
                        }));
                    }
                }
            });
        });
    ui.data_mut(|x| x.insert_temp(salt, target));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use crate::harness_place_ui::{PartNavigator, Source, tests::library_connector};
    use seized_core::harness_navigator::At;
    use seized_core::harness_project as hpj;

    #[test]
    fn a_box_with_a_main_part_moves_and_deletes_from_the_app() {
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
        library_connector(&mut s, "C-1");
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        let x1 = s
            .place_harness_part(ws, Source::Library, "C-1", "", At::Free([0.0; 3]))
            .unwrap();
        let x2 = s
            .place_harness_part(ws, Source::Library, "C-1", "", At::Free([100.0, 0.0, 0.0]))
            .unwrap();
        let b = s.create_harness_box(Kind::Device).unwrap();
        s.add_to_harness_box(b, &[x1, x2]).unwrap();
        s.harness_navigator = Some(PartNavigator {
            chosen: Some(("C-1".into(), String::new())),
            ..Default::default()
        });
        let main = s.set_harness_box_main_part(b).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(hd::position(doc.get(main).unwrap()), [50.0, 0.0, 0.0]);
        assert_eq!(bx::part_number(doc, ws, b), "C-1");
        s.move_harness_objects(&[b], [0.0, 0.0, 10.0], false)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(hd::position(doc.get(x2).unwrap()), [100.0, 0.0, 10.0]);
        s.selection3d = vec![b];
        s.delete_harness_selection().unwrap();
        let doc = &s.session().unwrap().doc;
        assert!(doc.get(main).is_none());
        assert!(doc.get(x1).is_some_and(|o| bx::box_of(o).is_none()));
    }
}
