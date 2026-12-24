//! The document panel's Schematic platform properties (spec HWS-046): the values the selected
//! object has of the electrical project, read-only, and which properties are read.

use std::path::Path;

use eframe::egui;
use seized_core::harness_platform as hp;

use crate::harness_library_ui::Ask;
use crate::i18n::I18n;
use crate::state::AppState;

/// What the section keeps between frames: the property to be added.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Draft {
    add: String,
}

impl AppState {
    /// Reload (HWS-046): the values of every placed object from electrical project `path`.
    pub fn reload_harness_platform(&mut self, path: &Path) -> Result<(), String> {
        let (source, settings) = self.open_electrical_project(path)?;
        let format = seized_core::value::DisplayFormat::from_settings(&settings, self.lang.clone());
        let ctx = seized_core::derived::Context::new(&source.session.doc, &settings, format);
        let doc = self.project_doc()?;
        let read = hp::read(&ctx, &hp::rows(doc));
        let cs = hp::fill(doc, &read);
        if cs.is_empty() {
            return Ok(());
        }
        self.harness_project_commit("Reload schematic platform properties", cs)
    }

    fn set_platform_rows(&mut self, rows: &[String]) -> Result<(), String> {
        let c = hp::set_rows(self.project_doc()?, rows)?;
        self.harness_project_commit("Schematic platform properties", vec![c])
    }
}

pub fn section(state: &AppState, ui: &mut egui::Ui, i: &I18n, d: &mut Draft, asks: &mut Vec<Ask>) {
    let Ok(doc) = state.project_doc() else { return };
    egui::CollapsingHeader::new(i.tr("Schematic platform properties"))
        .id_salt("harness_platform_section")
        .show(ui, |ui| {
            let rows = hp::rows(doc);
            let selected = match state.selection3d.as_slice() {
                [id] => doc.get(*id),
                _ => None,
            };
            let values = selected.map(hp::values).unwrap_or_default();
            egui::Grid::new("harness_platform")
                .striped(true)
                .show(ui, |ui| {
                    for r in &rows {
                        ui.label(i.tr(hp::name(r)));
                        ui.label(values.get(r).map_or("", String::as_str));
                        if ui
                            .add_enabled(rows.len() > 1, egui::Button::new(i.tr("Remove")).small())
                            .clicked()
                        {
                            let to = hp::toggled(&rows, r, false);
                            asks.push(Box::new(move |s: &mut AppState| s.set_platform_rows(&to)));
                        }
                        ui.end_row();
                    }
                });
            if selected.is_none() {
                ui.weak(i.tr("Select one object to see its values"));
            }
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("harness_platform_add")
                    .selected_text(i.tr(hp::name(&d.add)))
                    .show_ui(ui, |ui| {
                        for (key, name) in hp::offered() {
                            if !rows.contains(&key) {
                                ui.selectable_value(&mut d.add, key, i.tr(&name));
                            }
                        }
                    })
                    .response
                    .accessible_name(i.tr("Property"));
                let new = !d.add.is_empty() && !rows.contains(&d.add);
                if ui
                    .add_enabled(new, egui::Button::new(i.tr("Add property")))
                    .clicked()
                {
                    let to = hp::toggled(&rows, &d.add, true);
                    asks.push(Box::new(move |s: &mut AppState| s.set_platform_rows(&to)));
                }
                if ui.button(i.tr("Restore default")).clicked() {
                    asks.push(Box::new(|s: &mut AppState| s.set_platform_rows(&[])));
                }
            });
            ui.horizontal(|ui| {
                if ui
                    .button(i.tr("Reload"))
                    .on_hover_text(i.tr("Reads the values from a schematic project"))
                    .clicked()
                    && let Some(f) = state
                        .picker
                        .open_file(&state.projects_dir, crate::picker::FileKind::HubSource)
                {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.reload_harness_platform(&f)
                    }));
                }
                if ui
                    .button(i.tr("Disconnect"))
                    .on_hover_text(i.tr("Takes the properties away from every object"))
                    .clicked()
                {
                    asks.push(Box::new(|s: &mut AppState| {
                        let cs = hp::disconnect(s.project_doc()?);
                        s.harness_project_commit("Disconnect", cs)
                    }));
                }
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;
    use seized_core::command::Change;
    use seized_core::harness_doc as hd;
    use seized_core::harness_project as hpj;
    use seized_core::value::Value;

    #[test]
    fn the_section_shows_what_the_schematic_says_until_it_is_disconnected() {
        // HWS-046.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = crate::actions::tests::test_state(tmp.path());
        s.create_project(tmp.path(), "Machine").unwrap();
        let p = s.project.as_mut().unwrap();
        let mut f = seized_core::object::Object::new(seized_core::function::CLASS);
        f.parent = Some(p.root);
        for (key, text) in [
            (seized_core::identifier::Block::Device.key(), "X1"),
            (seized_core::function::FUNCTION_TEXT_KEY, "Head lamp"),
        ] {
            f.props.insert_raw(key, 0, Value::Text(text.into()));
        }
        f.props
            .insert_raw(seized_core::function::MAIN_KEY, 0, Value::Bool(true));
        p.session.commit("f", vec![Change::Insert(f)]).unwrap();
        let schematic = p.path.clone();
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
        let (id, c) = hd::new_placement(
            ws,
            "P",
            "",
            seized_core::harness_library::ItemType::Connector,
            "-X1",
            [0.0; 3],
        );
        let of = Change::set(
            id,
            seized_core::harness_hub::PLACEMENT_SOURCE_KEY,
            Value::Text("-X1".into()),
        );
        s.harness_project_commit("place", vec![c, of]).unwrap();
        s.open_harness_document(ws).unwrap();
        s.reload_harness_platform(&schematic).unwrap();
        s.selection3d = vec![id];
        let mut h = egui_kittest::Harness::builder()
            .with_size([900.0, 700.0])
            .build_ui_state(
                |ui: &mut egui::Ui, s: &mut crate::actions::tests::Checked| {
                    let i = s.i18n.clone();
                    let mut asks = Vec::new();
                    section(s, ui, &i, &mut Draft::default(), &mut asks);
                    for a in asks {
                        a(s).unwrap();
                    }
                },
                s,
            );
        h.run_steps(3);
        h.get_by_label("Schematic platform properties").click();
        h.run_steps(12);
        assert!(h.query_by_label("Head lamp").is_some());
        h.get_by_label("Disconnect").click();
        h.run_steps(4);
        assert!(h.query_by_label("Head lamp").is_none());
        h.state_mut().undo(1).unwrap();
        h.run_steps(4);
        assert!(h.query_by_label("Head lamp").is_some());
    }
}
