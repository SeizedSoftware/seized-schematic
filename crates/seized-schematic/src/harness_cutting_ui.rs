//! Cutting planes in the 3D document panel (T10.82; spec HPRJ-069): the switch, a slider and
//! Remove per plane, Add by direction, the default planes again, and Shift+C over the 3D view.

use eframe::egui;
use seized_core::harness_cutting::{self as hc, Plane};
use seized_core::object::ObjectId;
use seized_core::value::Value;

use crate::harness_library_ui::Ask;
use crate::state::AppState;

/// What is typed for a new plane.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CuttingDraft {
    pub name: String,
    pub direction: [String; 3],
}

impl AppState {
    /// Document `document`'s cutting planes become `planes` (HPRJ-069).
    pub fn set_cutting_planes(
        &mut self,
        document: ObjectId,
        planes: &[Plane],
    ) -> Result<(), String> {
        self.harness_project_commit(
            "Cutting planes",
            vec![hc::store(document, hc::PLANES_KEY, planes)],
        )
    }

    /// Turns document `document`'s cutting planes on or off, keeping them (HPRJ-069).
    pub fn set_cutting_on(&mut self, document: ObjectId, on: bool) -> Result<(), String> {
        self.harness_project_commit(
            "Cutting planes",
            vec![seized_core::command::Change::set(
                document,
                hc::ON_KEY,
                Value::Bool(on),
            )],
        )
    }

    /// Shift+C (HPRJ-069): the open document's cutting planes on or off.
    pub fn toggle_cutting(&mut self) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let on = self.project_doc()?.get(document).is_some_and(hc::is_on);
        self.set_cutting_on(document, !on)
    }
}

/// The panel section for document `document`.
pub fn section(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    document: ObjectId,
    d: &mut CuttingDraft,
    asks: &mut Vec<Ask>,
) {
    let Some(o) = state.session().and_then(|s| s.doc.get(document)) else {
        return;
    };
    let planes = hc::planes(o, hc::PLANES_KEY);
    egui::CollapsingHeader::new(i.tr("Cutting planes"))
        .id_salt("harness_cutting_planes")
        .show(ui, |ui| {
            let mut on = hc::is_on(o);
            if ui.checkbox(&mut on, i.tr("Cutting planes")).changed() {
                asks.push(Box::new(move |s: &mut AppState| {
                    s.set_cutting_on(document, on)
                }));
            }
            ui.weak(i.tr("Only objects that allow cutting are cut."));
            for (k, p) in planes.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(&p.name);
                    let mut at = p.at;
                    let r = ui.add(egui::Slider::new(&mut at, -1.0..=1.0));
                    if r.drag_stopped() || (r.changed() && !r.dragged()) {
                        let mut next = planes.clone();
                        next[k].at = at;
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.set_cutting_planes(document, &next)
                        }));
                    }
                    if ui.small_button(i.tr("Remove")).clicked() {
                        let mut next = planes.clone();
                        next.remove(k);
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.set_cutting_planes(document, &next)
                        }));
                    }
                });
            }
            ui.horizontal(|ui| {
                ui.label(i.tr("Name"));
                ui.add(egui::TextEdit::singleline(&mut d.name).desired_width(70.0));
                for (axis, t) in ["X", "Y", "Z"].iter().zip(d.direction.iter_mut()) {
                    ui.label(*axis);
                    ui.add(egui::TextEdit::singleline(t).desired_width(36.0));
                }
                if ui.button(i.tr("Add")).clicked() {
                    let (name, dir) = (d.name.clone(), d.direction.clone());
                    let planes = planes.clone();
                    asks.push(Box::new(move |s: &mut AppState| {
                        let num =
                            |t: &str| t.trim().replace(',', ".").parse::<f64>().unwrap_or(0.0);
                        let next =
                            hc::add(&planes, &name, [num(&dir[0]), num(&dir[1]), num(&dir[2])])?;
                        s.set_cutting_planes(document, &next)
                    }));
                }
            });
            if ui.button(i.tr("Default cutting planes")).clicked() {
                asks.push(Box::new(move |s: &mut AppState| {
                    s.set_cutting_planes(document, &hc::defaults())
                }));
            }
        });
}

/// Registers Shift+C (HPRJ-069) for the 3D view (ADR-0169).
pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError, KeyScope};
    r.register(
        ActionDef::new(
            "harness.toggle_cutting",
            "Cutting planes on or off",
            "Turn the open 3D document's cutting planes on or off",
        )
        .shortcut(Some("Shift+C"))
        .scope(KeyScope::View3d),
        |s: &mut AppState, _| s.toggle_cutting().map_err(ActionError::Failed),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_project as hpj;

    #[test]
    fn planes_are_kept_switched_and_restored_by_a_saved_view() {
        // HPRJ-069, HPRJ-066.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_project(
            &tmp.path().join("w"),
            "Car",
            &["A".to_string()],
            None,
            hpj::Flavour::Harness,
        )
        .unwrap();
        let doc = s.project_doc().unwrap();
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        let mut planes = hc::defaults();
        planes[0].at = 0.2;
        s.set_cutting_planes(ws, &planes).unwrap();
        s.toggle_cutting().unwrap();
        let o = s.project_doc().unwrap().get(ws).unwrap();
        assert!(hc::is_on(o));
        assert_eq!(hc::planes(o, hc::PLANES_KEY)[0].at, 0.2);
        // A view saved now restores them after they changed.
        let doc = s.project_doc().unwrap();
        let (view, cs) = seized_core::saved_views3d::save(doc, ws, 1, &s.view3d.camera).unwrap();
        s.harness_project_commit("view", cs).unwrap();
        s.harness_project_commit(
            "cut on",
            vec![seized_core::command::Change::set(
                view,
                seized_core::saved_views3d::USE_CUTTING_KEY,
                Value::Bool(true),
            )],
        )
        .unwrap();
        s.toggle_cutting().unwrap();
        s.set_cutting_planes(ws, &hc::defaults()).unwrap();
        let view_o = s.project_doc().unwrap().get(view).unwrap().clone();
        s.harness_project_commit("apply", hc::view_changes(&view_o))
            .unwrap();
        let o = s.project_doc().unwrap().get(ws).unwrap();
        assert!(hc::is_on(o));
        assert_eq!(hc::planes(o, hc::PLANES_KEY)[0].at, 0.2);
    }
}
