//! Replacing and updating parts in the app (T10.52; spec HPRJ-063, HPRJ-064): the document
//! panel's Replace and update section. Replace puts the part chosen in the part navigator
//! in the place of the selected objects of one kind, refused with what the new part lacks
//! (the data mismatch). Update parts from library lists the parts the library holds newer,
//! takes the ticked ones with Start and lists the replaced ones and, struck through in the
//! error colour with their reasons, the ones not replaced.

use eframe::egui;
use seized_core::harness_doc as hd;
use seized_core::harness_replace::{self as rp, Updated};

use crate::harness_library_ui::Ask;
use crate::state::AppState;

impl AppState {
    /// Replace (HPRJ-063): the selected objects by the navigator's part, all or none.
    pub fn replace_harness_selection(&mut self) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let ids = self.selection3d.clone();
        if ids.is_empty() {
            return Err("Select what to replace".into());
        }
        let (n, v) = self.store_navigator_part()?;
        let doc = self.project_doc()?;
        let kinds: Vec<Option<seized_core::harness_library::ItemType>> = ids
            .iter()
            .filter_map(|i| doc.get(*i))
            .map(hd::item_type)
            .collect();
        if kinds.windows(2).any(|w| w[0] != w[1]) {
            return Err("Replace objects of one kind at a time".into());
        }
        let part = seized_core::part_reference::stored(doc, &n, &v)
            .ok_or("The part is not in the project")?
            .clone();
        let mut work = doc.clone();
        let mut changes = Vec::new();
        for id in &ids {
            let cs = rp::replace(&work, document, *id, &part).map_err(|m| {
                let name = work
                    .get(*id)
                    .map_or("", |o| o.text(hd::NAME_KEY))
                    .to_string();
                format!("Data mismatch for {name}: {n} needs {}", m.join(", "))
            })?;
            seized_core::command::apply_raw(&mut work, cs.clone());
            changes.extend(cs);
        }
        self.harness_project_commit_system("Replace", changes)
    }

    /// Update parts from library (HPRJ-064): the parts `wanted`, each with its objects or
    /// not at all.
    pub fn update_harness_parts(
        &mut self,
        wanted: &[(String, String)],
    ) -> Result<Vec<Updated>, String> {
        let library = self.library_doc()?.clone();
        let (result, cs) = rp::update(self.project_doc()?, &library, wanted)?;
        if !cs.is_empty() {
            self.harness_project_commit_system("Update parts from library", cs)?;
        }
        Ok(result)
    }
}

/// The section's state: parts left unticked and the last update's outcome.
#[derive(Debug, Clone, Default)]
struct Panel {
    unticked: Vec<(String, String)>,
    result: Vec<Updated>,
}

/// The document panel's Replace and update section.
pub fn section(state: &AppState, ui: &mut egui::Ui, i: &crate::i18n::I18n, asks: &mut Vec<Ask>) {
    let Ok(doc) = state.project_doc() else { return };
    let salt = egui::Id::unique("harness_replace_panel");
    let mut p: Panel = ui.data_mut(|x| x.get_temp(salt)).unwrap_or_default();
    egui::CollapsingHeader::new(i.tr("Replace and update"))
        .id_salt("harness_replace_section")
        .show(ui, |ui| {
            if ui
                .add_enabled(
                    !state.selection3d.is_empty(),
                    egui::Button::new(i.tr("Replace")),
                )
                .on_hover_text(i.tr("The part chosen in the part navigator"))
                .clicked()
            {
                asks.push(Box::new(|s: &mut AppState| s.replace_harness_selection()));
            }
            ui.separator();
            ui.label(i.tr("Update parts from library"));
            let Ok(library) = state.library_doc() else {
                ui.label(i.tr("Open the harness library first"));
                return;
            };
            let outdated = rp::outdated(doc, library);
            for key in &outdated {
                let mut on = !p.unticked.contains(key);
                if ui
                    .checkbox(&mut on, format!("{} {}", key.0, key.1))
                    .changed()
                {
                    if on {
                        p.unticked.retain(|k| k != key);
                    } else {
                        p.unticked.push(key.clone());
                    }
                }
            }
            if outdated.is_empty() {
                ui.label(i.tr("Every part is up to date"));
            }
            let wanted: Vec<(String, String)> = outdated
                .iter()
                .filter(|k| !p.unticked.contains(k))
                .cloned()
                .collect();
            if ui
                .add_enabled(!wanted.is_empty(), egui::Button::new(i.tr("Start")))
                .clicked()
            {
                // The outcome comes back through the panel's memory.
                let id = egui::Id::unique("harness_update_result");
                let ctx = ui.ctx().clone();
                asks.push(Box::new(move |s: &mut AppState| {
                    let r = s.update_harness_parts(&wanted)?;
                    ctx.data_mut(|x| x.insert_temp(id, r));
                    Ok(())
                }));
            }
            let id = egui::Id::unique("harness_update_result");
            if let Some(r) = ui.data_mut(|x| x.remove_temp::<Vec<Updated>>(id)) {
                p.result = r;
            }
            for u in &p.result {
                let text = egui::RichText::new(format!("{} {}", u.number, u.variant));
                if u.replaced() {
                    ui.label(text);
                } else {
                    ui.label(text.strikethrough().color(ui.visuals().error_fg_color))
                        .on_hover_text(u.problems.join("\n"));
                }
            }
        });
    ui.data_mut(|x| x.insert_temp(salt, p));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use crate::harness_place_ui::{PartNavigator, Source, tests::library_connector};
    use seized_core::harness_navigator::At;
    use seized_core::harness_project as hpj;

    #[test]
    fn a_connector_replaced_from_the_navigator_and_nothing_to_update() {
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
        library_connector(&mut s, "C-2");
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        let x1 = s
            .place_harness_part(ws, Source::Library, "C-1", "", At::Free([0.0; 3]))
            .unwrap();
        assert!(s.replace_harness_selection().is_err());
        s.selection3d = vec![x1];
        s.harness_navigator = Some(PartNavigator {
            chosen: Some(("C-2".into(), String::new())),
            ..Default::default()
        });
        s.replace_harness_selection().unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(doc.get(x1).unwrap().text(hd::PART_KEY), "C-2");
        assert!(rp::outdated(doc, s.library_doc().unwrap()).is_empty());
        assert!(s.update_harness_parts(&[]).unwrap().is_empty());
    }
}
