//! Cable units in the app (T10.50; spec HWS-033, HPRJ-091): the document panel's Cable
//! units section. With objects selected, their candidates (a cable's or wire's connectable
//! objects, labels, ties and protections) with check boxes, Check all and Uncheck all, and
//! Add to cable unit into the chosen unit or a new one; Create cable unit makes an empty
//! one. With a unit selected, its content tree with Remove from cable unit per item.
//! Generate cable units makes one unit per selected cable with the ticked object types.

use eframe::egui;
use seized_core::harness_cable_units::{self as cu, Include};
use seized_core::harness_doc as hd;
use seized_core::object::{Document, ObjectId};

use crate::harness_library_ui::Ask;
use crate::state::AppState;

impl AppState {
    /// Create (HWS-033): an empty unit, selected.
    pub fn create_harness_cable_unit(&mut self) -> Result<ObjectId, String> {
        let document = self.required_harness_document()?;
        let (id, c) = cu::create(self.project_doc()?, document, None)?;
        self.harness_project_commit("Create cable unit", vec![c])?;
        self.selection3d = vec![id];
        Ok(id)
    }

    /// Add to cable unit (HWS-033, HPRJ-091): `objects` into `unit`, or a new unit.
    pub fn add_to_harness_cable_unit(
        &mut self,
        unit: Option<ObjectId>,
        objects: &[ObjectId],
    ) -> Result<ObjectId, String> {
        let document = self.required_harness_document()?;
        let doc = self.project_doc()?;
        let mut work = doc.clone();
        let mut changes = Vec::new();
        let unit = match unit {
            Some(u) => u,
            None => {
                let (u, c) = cu::create(doc, document, None)?;
                seized_core::command::apply_raw(&mut work, vec![c.clone()]);
                changes.push(c);
                u
            }
        };
        changes.push(cu::add(&work, document, unit, objects)?);
        self.harness_project_commit("Add to cable unit", changes)?;
        Ok(unit)
    }

    /// Remove from cable unit (HWS-033).
    pub fn remove_from_harness_cable_unit(
        &mut self,
        unit: ObjectId,
        objects: &[ObjectId],
    ) -> Result<(), String> {
        let c = cu::remove(self.project_doc()?, unit, objects)?;
        self.harness_project_commit("Remove from cable unit", vec![c])
    }

    /// Automatic cable unit creation (HWS-033): one unit per cable of `cables`.
    pub fn generate_harness_cable_units(
        &mut self,
        cables: &[ObjectId],
        include: Include,
    ) -> Result<Vec<ObjectId>, String> {
        let document = self.required_harness_document()?;
        let (ids, cs) = cu::generate(self.project_doc()?, document, cables, include)?;
        self.harness_project_commit("Generate cable units", cs)?;
        Ok(ids)
    }
}

fn name(doc: &Document, id: ObjectId) -> String {
    doc.get(id)
        .map_or(String::new(), |o| o.text(hd::NAME_KEY).to_string())
}

/// The panel's state between frames: the ticked candidates, the chosen unit and the
/// types generation brings along.
#[derive(Debug, Clone, Default)]
struct Panel {
    unticked: Vec<ObjectId>,
    unit: Option<ObjectId>,
    include: Include,
}

/// The document panel's Cable units section.
pub fn section(state: &AppState, ui: &mut egui::Ui, i: &crate::i18n::I18n, asks: &mut Vec<Ask>) {
    let Ok(doc) = state.project_doc() else { return };
    let Some(document) = state.open_harness_document_id() else {
        return;
    };
    let salt = egui::Id::unique("harness_cable_units");
    let mut p: Panel = ui.data_mut(|x| x.get_temp(salt)).unwrap_or_default();
    egui::CollapsingHeader::new(i.tr("Cable units"))
        .id_salt("harness_cable_units_section")
        .show(ui, |ui| {
            let selected = &state.selection3d;
            // A selected unit: its content tree.
            if let Some(u) = selected
                .first()
                .and_then(|id| doc.get(*id))
                .filter(|o| o.class == cu::CLASS)
            {
                let unit = u.id;
                let items = cu::content(u);
                fn depth(items: &[cu::Item], k: usize) -> usize {
                    let mut d = 0;
                    let mut parent = items[k].parent;
                    while let Some(p) = parent {
                        d += 1;
                        parent = items.iter().find(|i| i.object == p).and_then(|i| i.parent);
                    }
                    d
                }
                // Each parent before its children, in the order added.
                let mut order: Vec<usize> = Vec::new();
                fn visit(items: &[cu::Item], parent: Option<ObjectId>, order: &mut Vec<usize>) {
                    for (k, it) in items.iter().enumerate() {
                        if it.parent == parent {
                            order.push(k);
                            visit(items, Some(it.object), order);
                        }
                    }
                }
                visit(&items, None, &mut order);
                for k in order {
                    let obj = items[k].object;
                    ui.horizontal(|ui| {
                        ui.add_space(16.0 * depth(&items, k) as f32);
                        ui.label(name(doc, obj));
                        if ui.small_button(i.tr("Remove from cable unit")).clicked() {
                            asks.push(Box::new(move |s: &mut AppState| {
                                s.remove_from_harness_cable_unit(unit, &[obj])
                            }));
                        }
                    });
                }
                return;
            }
            // Candidates of the selected objects.
            let mut candidates: Vec<ObjectId> = Vec::new();
            for id in selected {
                for c in cu::candidates(doc, document, *id, Include::ALL) {
                    if !candidates.contains(&c) {
                        candidates.push(c);
                    }
                }
            }
            if !candidates.is_empty() {
                ui.horizontal(|ui| {
                    if ui.small_button(i.tr("Check all")).clicked() {
                        p.unticked.clear();
                    }
                    if ui.small_button(i.tr("Uncheck all")).clicked() {
                        p.unticked = candidates.clone();
                    }
                });
                for c in &candidates {
                    let mut on = !p.unticked.contains(c);
                    let label = match cu::unit_of(doc, document, *c) {
                        Some(u) => format!("{} ({})", name(doc, *c), name(doc, u)),
                        None => name(doc, *c),
                    };
                    if ui.checkbox(&mut on, label).changed() {
                        if on {
                            p.unticked.retain(|x| x != c);
                        } else {
                            p.unticked.push(*c);
                        }
                    }
                }
                let units = cu::units(doc, document);
                if p.unit.is_some_and(|u| !units.iter().any(|x| x.id == u)) {
                    p.unit = None;
                }
                egui::ComboBox::from_label(i.tr("Cable unit"))
                    .selected_text(
                        p.unit
                            .map_or(i.tr("New cable unit").to_string(), |u| name(doc, u)),
                    )
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut p.unit, None, i.tr("New cable unit"));
                        for u in &units {
                            ui.selectable_value(&mut p.unit, Some(u.id), u.text(hd::NAME_KEY));
                        }
                    });
                let chosen: Vec<ObjectId> = candidates
                    .iter()
                    .copied()
                    .filter(|c| !p.unticked.contains(c))
                    .collect();
                let unit = p.unit;
                if ui
                    .add_enabled(
                        !chosen.is_empty(),
                        egui::Button::new(i.tr("Add to cable unit")),
                    )
                    .clicked()
                {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.add_to_harness_cable_unit(unit, &chosen).map(drop)
                    }));
                }
            }
            let by_hand = seized_core::harness_project::groups_by_hand(doc, document);
            if by_hand.is_ok() && ui.button(i.tr("Create cable unit")).clicked() {
                asks.push(Box::new(|s: &mut AppState| {
                    s.create_harness_cable_unit().map(drop)
                }));
            }
            // Automatic creation for the selected cables.
            let cables: Vec<ObjectId> = selected
                .iter()
                .copied()
                .filter(|id| {
                    doc.get(*id).is_some_and(|o| {
                        o.class == hd::PATH_CLASS && o.text(hd::PATH_KIND_KEY) == "cable"
                    })
                })
                .collect();
            if !cables.is_empty() && by_hand.is_ok() {
                ui.separator();
                ui.checkbox(&mut p.include.connectable, i.tr("Connectable objects"));
                ui.checkbox(&mut p.include.labels, i.tr("Labels"));
                ui.checkbox(&mut p.include.ties, i.tr("Cable ties"));
                ui.checkbox(&mut p.include.protections, i.tr("Surface protections"));
                let include = p.include;
                if ui.button(i.tr("Generate cable units")).clicked() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.generate_harness_cable_units(&cables, include).map(drop)
                    }));
                }
            }
        });
    ui.data_mut(|x| x.insert_temp(salt, p));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_paths::PathKind;
    use seized_core::harness_project as hpj;

    #[test]
    fn units_created_added_to_and_generated_from_the_app() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_project(
            &tmp.path().join("work"),
            "Car",
            &["A".to_string()],
            None,
            hpj::Flavour::Harness,
        )
        .unwrap();
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        let bundle = |s: &mut AppState, y: f64| {
            s.start_harness_path(PathKind::Bundle).unwrap();
            for p in [[0.0, y, 0.0], [100.0, y, 0.0]] {
                s.harness_path_point(p).unwrap();
            }
            s.finish_harness_path(None).unwrap()
        };
        let a = bundle(&mut s, 0.0);
        let b = bundle(&mut s, 50.0);
        // Into a new unit, then refused by a second.
        let u = s.add_to_harness_cable_unit(None, &[a]).unwrap();
        let second = s.create_harness_cable_unit().unwrap();
        assert_eq!(s.selection3d, vec![second]);
        assert!(s.add_to_harness_cable_unit(Some(second), &[a]).is_err());
        s.add_to_harness_cable_unit(Some(u), &[b]).unwrap();
        s.remove_from_harness_cable_unit(u, &[a]).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(cu::unit_of(doc, ws, a), None);
        assert_eq!(cu::unit_of(doc, ws, b), Some(u));
        // Units are listed in the tree with the wire harnesses.
        let groups = hd::tree(doc, ws);
        assert_eq!(groups[0].category, hd::Category::WireHarnesses);
        assert_eq!(groups[0].rows.len(), 2);
        // Generating needs cables.
        assert!(s.generate_harness_cable_units(&[a], Include::ALL).is_err());
    }
}
