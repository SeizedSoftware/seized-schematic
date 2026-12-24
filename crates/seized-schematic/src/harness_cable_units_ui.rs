//! Cable units in the app (T10.50, T14.23; spec HWS-033, HPRJ-091). Add to cable unit puts the
//! selection into the only unit directly when nothing else comes with it; else its window
//! chooses the unit and ticks the candidates (a cable's or wire's connectable objects, labels,
//! ties and protections), and shows the unit's content with Remove from cable unit. The
//! document panel's Cable units section starts it, makes empty units, shows a selected unit's
//! content and free properties, and makes one unit per selected cable with the ticked types.

use eframe::egui;
use seized_core::harness_cable_units::{self as cu, Include};
use seized_core::harness_doc as hd;
use seized_core::harness_part_extras as px;
use seized_core::harness_project as hpj;
use seized_core::object::{Document, Object, ObjectId};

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

/// Add to cable unit waiting for OK: the unit, and what of the candidates is left out. The
/// candidates are those of what is selected in the meantime.
#[derive(Debug, Clone, Default)]
pub struct Adding {
    unit: Option<ObjectId>,
    unticked: Vec<ObjectId>,
    message: Option<String>,
}

/// The candidates of the selected objects that are not in `unit` yet.
fn candidates(
    state: &AppState,
    doc: &Document,
    document: ObjectId,
    unit: Option<ObjectId>,
) -> Vec<ObjectId> {
    let mut out: Vec<ObjectId> = Vec::new();
    for id in &state.selection3d {
        if !doc.get(*id).is_some_and(|o| o.class != cu::CLASS) {
            continue;
        }
        for c in cu::candidates(doc, document, *id, Include::ALL) {
            let there = unit.is_some() && cu::unit_of(doc, document, c) == unit;
            if !there && !out.contains(&c) {
                out.push(c);
            }
        }
    }
    out
}

impl AppState {
    /// Add to cable unit (HWS-033, HPRJ-091) with the selection: directly into the only unit
    /// when nothing else comes with the object, else in a window. A selected unit is the one
    /// added to.
    pub fn start_harness_cable_unit(&mut self) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let doc = self.project_doc()?;
        let units = cu::units(doc, document);
        let chosen = units.iter().find(|u| self.selection3d.contains(&u.id));
        let unit = chosen
            .or(units.first().filter(|_| units.len() == 1))
            .map(|u| u.id);
        let candidates = candidates(self, doc, document, unit);
        if let (Some(u), [one], true) = (unit, candidates.as_slice(), units.len() == 1) {
            let one = *one;
            return self.add_to_harness_cable_unit(Some(u), &[one]).map(drop);
        }
        self.harness_cable_unit = Some(Adding {
            unit,
            ..Default::default()
        });
        Ok(())
    }
}

/// A unit's content, each item below what it runs through, with Remove from cable unit.
fn content(
    doc: &Document,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    unit: ObjectId,
    asks: &mut Vec<Ask>,
) {
    /// Each parent before its children, in the order added.
    fn visit(
        items: &[cu::Item],
        parent: Option<ObjectId>,
        depth: u8,
        out: &mut Vec<(ObjectId, u8)>,
    ) {
        for it in items.iter().filter(|it| it.parent == parent) {
            out.push((it.object, depth));
            visit(items, Some(it.object), depth + 1, out);
        }
    }
    let Some(u) = doc.get(unit) else { return };
    let mut rows = Vec::new();
    visit(&cu::content(u), None, 0, &mut rows);
    for (obj, depth) in rows {
        ui.horizontal(|ui| {
            ui.add_space(16.0 * f32::from(depth));
            ui.label(name(doc, obj));
            if ui.small_button(i.tr("Remove from cable unit")).clicked() {
                asks.push(Box::new(move |s: &mut AppState| {
                    s.remove_from_harness_cable_unit(unit, &[obj])
                }));
            }
        });
    }
}

/// The window of Add to cable unit: the unit with its content, and the candidates with check
/// boxes.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut a) = state.harness_cable_unit.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut asks: Vec<Ask> = Vec::new();
    let (mut open, mut add, mut done) = (true, None, false);
    {
        let (Ok(doc), Some(document)) = (state.project_doc(), state.open_harness_document_id())
        else {
            return;
        };
        let units = cu::units(doc, document);
        a.unit = a.unit.filter(|u| units.iter().any(|x| x.id == *u));
        let by_hand = hpj::groups_by_hand(doc, document).is_ok();
        let candidates = candidates(state, doc, document, a.unit);
        egui::Window::new(i.tr("Add to cable unit"))
            .id(egui::Id::unique("harness_cable_unit"))
            .open(&mut open)
            .resizable(false)
            .anchor(egui::Align2::LEFT_BOTTOM, [12.0, -40.0])
            .show(ctx, |ui| {
                let new = i.tr("New cable unit").to_string();
                egui::ComboBox::from_label(i.tr("Cable unit"))
                    .selected_text(a.unit.map_or(new.clone(), |u| name(doc, u)))
                    .show_ui(ui, |ui| {
                        if by_hand {
                            ui.selectable_value(&mut a.unit, None, new);
                        }
                        for u in &units {
                            ui.selectable_value(&mut a.unit, Some(u.id), u.text(hd::NAME_KEY));
                        }
                    });
                if let Some(u) = a.unit {
                    content(doc, ui, &i, u, &mut asks);
                    ui.separator();
                }
                if candidates.is_empty() {
                    ui.label(i.tr("Select the objects to add"));
                }
                ui.horizontal(|ui| {
                    if ui.small_button(i.tr("Check all")).clicked() {
                        a.unticked.clear();
                    }
                    if ui.small_button(i.tr("Uncheck all")).clicked() {
                        a.unticked = candidates.clone();
                    }
                });
                for c in &candidates {
                    let mut on = !a.unticked.contains(c);
                    let label = match cu::unit_of(doc, document, *c) {
                        Some(u) => format!("{} ({})", name(doc, *c), name(doc, u)),
                        None => name(doc, *c),
                    };
                    if ui.checkbox(&mut on, label).changed() {
                        if on {
                            a.unticked.retain(|x| x != c);
                        } else {
                            a.unticked.push(*c);
                        }
                    }
                }
                ui.horizontal(|ui| {
                    if ui.button(i.tr("OK")).clicked() {
                        let ticked = candidates.iter().filter(|c| !a.unticked.contains(c));
                        add = Some(ticked.copied().collect::<Vec<_>>());
                    }
                    done = ui.button(i.tr("Cancel")).clicked();
                });
                if let Some(m) = &a.message {
                    ui.colored_label(ui.visuals().warn_fg_color, m);
                }
            });
    }
    for ask in asks {
        let r = ask(state);
        state.harness_report(r);
    }
    if let Some(ticked) = add {
        // OK with nothing ticked makes an empty unit, and changes an existing one no more.
        let r = match (a.unit, ticked.is_empty()) {
            (Some(_), true) => Ok(()),
            (None, true) => state.create_harness_cable_unit().map(drop),
            (unit, false) => state.add_to_harness_cable_unit(unit, &ticked).map(drop),
        };
        done = r.is_ok();
        a.message = r.err();
    }
    if open && !done {
        state.harness_cable_unit = Some(a);
    }
}

/// The types Generate cable units brings along, kept between frames.
type Panel = (Include, crate::free_ui::FreeDraft);

/// The document panel's Cable units section.
pub fn section(state: &AppState, ui: &mut egui::Ui, i: &crate::i18n::I18n, asks: &mut Vec<Ask>) {
    let Ok(doc) = state.project_doc() else { return };
    let Some(document) = state.open_harness_document_id() else {
        return;
    };
    let salt = egui::Id::unique("harness_cable_units");
    let (mut include, mut free): Panel = ui.data_mut(|x| x.get_temp(salt)).unwrap_or_default();
    egui::CollapsingHeader::new(i.tr("Cable units"))
        .id_salt("harness_cable_units_section")
        .show(ui, |ui| {
            let selected = &state.selection3d;
            let of = |id: &ObjectId| doc.get(*id).filter(|o| o.class == cu::CLASS);
            // A selected unit: its content tree and its free properties.
            if let Some(u) = selected.first().and_then(of) {
                let unit = u.id;
                content(doc, ui, i, unit, asks);
                if ui.button(i.tr("Modify cable unit")).clicked() {
                    asks.push(Box::new(|s: &mut AppState| s.start_harness_cable_unit()));
                }
                let own = px::free_list(u.text(hpj::FREE_KEY));
                let names = hpj::used_free_names(doc);
                let salt = ("harness_unit_free", unit);
                if let Some(all) =
                    crate::free_ui::editor(ui, i, salt, &own, &mut free, &names, false)
                {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.set_harness_node_free(unit, &all)
                    }));
                }
                return;
            }
            if !selected.is_empty() && ui.button(i.tr("Add to cable unit")).clicked() {
                asks.push(Box::new(|s: &mut AppState| s.start_harness_cable_unit()));
            }
            let by_hand = hpj::groups_by_hand(doc, document);
            if by_hand.is_ok() && ui.button(i.tr("Create cable unit")).clicked() {
                asks.push(Box::new(|s: &mut AppState| {
                    s.create_harness_cable_unit().map(drop)
                }));
            }
            // Automatic creation for the selected cables.
            let cable =
                |o: &Object| o.class == hd::PATH_CLASS && o.text(hd::PATH_KIND_KEY) == "cable";
            let cables: Vec<ObjectId> = selected
                .iter()
                .copied()
                .filter(|id| doc.get(*id).is_some_and(cable))
                .collect();
            if !cables.is_empty() && by_hand.is_ok() {
                ui.separator();
                ui.checkbox(&mut include.connectable, i.tr("Connectable objects"));
                ui.checkbox(&mut include.labels, i.tr("Labels"));
                ui.checkbox(&mut include.ties, i.tr("Cable ties"));
                ui.checkbox(&mut include.protections, i.tr("Surface protections"));
                if ui.button(i.tr("Generate cable units")).clicked() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.generate_harness_cable_units(&cables, include).map(drop)
                    }));
                }
            }
        });
    ui.data_mut(|x| x.insert_temp(salt, (include, free)));
}

pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError, KeyScope};
    r.register(
        ActionDef::new(
            "harness.add_to_cable_unit",
            "Add to cable unit",
            "Put the selected objects and what belongs to them into a cable unit",
        )
        .scope(KeyScope::View3d),
        |s: &mut AppState, _| s.start_harness_cable_unit().map_err(ActionError::Failed),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_paths::PathKind;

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
        // HPRJ-091: with one unit and one candidate directly, with several units by choice.
        s.selection3d = vec![a];
        s.start_harness_cable_unit().unwrap();
        assert!(
            s.harness_cable_unit
                .take()
                .is_some_and(|w| w.unit.is_none())
        );
        s.selection3d = vec![second];
        s.delete_harness_selection().unwrap();
        s.selection3d = vec![a];
        s.start_harness_cable_unit().unwrap();
        assert!(s.harness_cable_unit.is_none());
        assert_eq!(cu::unit_of(&s.session().unwrap().doc, ws, a), Some(u));
        let row = crate::free_ui::new_row("Bench", px::FreeType::Text);
        s.set_harness_node_free(u, &[row]).unwrap();
        // Generating needs cables.
        assert!(s.generate_harness_cable_units(&[a], Include::ALL).is_err());
    }
}
