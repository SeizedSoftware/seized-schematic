//! Complex entities in the app (T10.51; spec HWS-034): the document panel's Complex
//! entities section. Create from the selection (with its mandatory dependencies) named
//! after the document, the first object or by index; Add to and Remove from the chosen
//! entity; Copy a selected entity and Paste it into any open 3D document of this or
//! another project; Export to and Import from a complex entity file.

use std::path::Path;

use eframe::egui;
use seized_core::harness_complex::{self as cx, Naming};
use seized_core::harness_doc as hd;
use seized_core::object::ObjectId;

use crate::harness_library_ui::Ask;
use crate::picker::FileKind;
use crate::state::AppState;

impl AppState {
    /// Create (HWS-034): an entity of the selection with its dependencies, selected.
    pub fn create_harness_entity(
        &mut self,
        objects: &[ObjectId],
        naming: Naming,
    ) -> Result<ObjectId, String> {
        let document = self.required_harness_document()?;
        let (id, c) = cx::create(self.project_doc()?, document, objects, naming)?;
        self.harness_project_commit("Create complex entity", vec![c])?;
        self.selection3d = vec![id];
        Ok(id)
    }

    /// Add to (HWS-034).
    pub fn add_to_harness_entity(
        &mut self,
        e: ObjectId,
        objects: &[ObjectId],
    ) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let c = cx::add(self.project_doc()?, document, e, objects)?;
        self.harness_project_commit("Add to complex entity", vec![c])
    }

    /// Remove from (HWS-034).
    pub fn remove_from_harness_entity(
        &mut self,
        e: ObjectId,
        objects: &[ObjectId],
    ) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let c = cx::remove(self.project_doc()?, document, e, objects)?;
        self.harness_project_commit("Remove from complex entity", vec![c])
    }

    /// Copy (HWS-034): entity `e` onto the app's clipboard.
    pub fn copy_harness_entity(&mut self, e: ObjectId) -> Result<(), String> {
        let document = self.required_harness_document()?;
        self.harness_entity_clipboard = Some(cx::export(self.project_doc()?, document, e)?);
        Ok(())
    }

    fn paste_fragment(&mut self, f: &cx::Fragment) -> Result<ObjectId, String> {
        let document = self.required_harness_document()?;
        let (id, cs) = cx::paste(self.project_doc()?, document, f)?;
        self.harness_project_commit("Paste complex entity", cs)?;
        self.selection3d = vec![id];
        Ok(id)
    }

    /// Paste (HWS-034): the clipboard's entity into the open 3D document.
    pub fn paste_harness_entity(&mut self) -> Result<ObjectId, String> {
        let f = self
            .harness_entity_clipboard
            .clone()
            .ok_or("Copy a complex entity first")?;
        self.paste_fragment(&f)
    }

    /// Export (HWS-034): entity `e` to file `path`.
    pub fn export_harness_entity(&mut self, e: ObjectId, path: &Path) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let f = cx::export(self.project_doc()?, document, e)?;
        std::fs::write(path, cx::to_file(&f)).map_err(|err| format!("{}: {err}", path.display()))
    }

    /// Export (HWS-034): entity `e` into a file the user names.
    pub(crate) fn save_harness_entity(&mut self, e: ObjectId) -> Result<(), String> {
        let name = self
            .project_doc()?
            .get(e)
            .ok_or("No such complex entity")?
            .text(hd::NAME_KEY)
            .to_string();
        let file = format!("{name}.{}", cx::FILE_EXTENSION);
        let folder = self.projects_dir.clone();
        match self
            .picker
            .save_file(&folder, &file, FileKind::ComplexEntity)
        {
            Some(f) => self.export_harness_entity(e, &f),
            None => Ok(()),
        }
    }

    /// Import (HWS-034): the entity of file `path` into the open 3D document.
    pub fn import_harness_entity(&mut self, path: &Path) -> Result<ObjectId, String> {
        let text =
            std::fs::read_to_string(path).map_err(|err| format!("{}: {err}", path.display()))?;
        self.paste_fragment(&cx::from_file(&text)?)
    }
}

/// The document panel's Complex entities section.
pub fn section(state: &AppState, ui: &mut egui::Ui, i: &crate::i18n::I18n, asks: &mut Vec<Ask>) {
    let Ok(doc) = state.project_doc() else { return };
    let Some(document) = state.open_harness_document_id() else {
        return;
    };
    let salt = egui::Id::unique("harness_complex_panel");
    let (mut naming, mut target): (Naming, Option<ObjectId>) = ui
        .data_mut(|x| x.get_temp(salt))
        .unwrap_or((Naming::Index, None));
    egui::CollapsingHeader::new(i.tr("Complex entities"))
        .id_salt("harness_complex_section")
        .show(ui, |ui| {
            let selected = state.selection3d.clone();
            ui.horizontal(|ui| {
                ui.label(i.tr("Name after"));
                ui.radio_value(&mut naming, Naming::Document, i.tr("Document"));
                ui.radio_value(&mut naming, Naming::FirstObject, i.tr("First object"));
                ui.radio_value(&mut naming, Naming::Index, i.tr("Index"));
            });
            ui.horizontal(|ui| {
                let objs: Vec<ObjectId> = selected
                    .iter()
                    .copied()
                    .filter(|id| doc.get(*id).is_some_and(|o| o.class != cx::CLASS))
                    .collect();
                if ui.button(i.tr("Create complex entity")).clicked() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.create_harness_entity(&objs, naming).map(drop)
                    }));
                }
                if ui
                    .add_enabled(
                        state.harness_entity_clipboard.is_some(),
                        egui::Button::new(i.tr("Paste")),
                    )
                    .clicked()
                {
                    asks.push(Box::new(|s: &mut AppState| {
                        s.paste_harness_entity().map(drop)
                    }));
                }
                if ui.button(i.tr("Import…")).clicked() {
                    asks.push(Box::new(|s: &mut AppState| {
                        let Some(f) = s
                            .picker
                            .open_file(&s.projects_dir.clone(), FileKind::ComplexEntity)
                        else {
                            return Ok(());
                        };
                        s.import_harness_entity(&f).map(drop)
                    }));
                }
            });
            // A selected entity: copy, export, its members.
            if let Some(e) = selected
                .first()
                .and_then(|id| doc.get(*id))
                .filter(|o| o.class == cx::CLASS)
            {
                let id = e.id;
                ui.horizontal(|ui| {
                    if ui.button(i.tr("Copy")).clicked() {
                        asks.push(Box::new(move |s: &mut AppState| s.copy_harness_entity(id)));
                    }
                    if ui.button(i.tr("Export…")).clicked() {
                        asks.push(Box::new(move |s: &mut AppState| s.save_harness_entity(id)));
                    }
                });
                for m in cx::members(e) {
                    ui.horizontal(|ui| {
                        ui.label(doc.get(m).map_or("", |o| o.text(hd::NAME_KEY)));
                        if ui
                            .small_button(i.tr("Remove from complex entity"))
                            .clicked()
                        {
                            asks.push(Box::new(move |s: &mut AppState| {
                                s.remove_from_harness_entity(id, &[m])
                            }));
                        }
                    });
                }
                return;
            }
            let entities = cx::entities(doc, document);
            if selected.is_empty() || entities.is_empty() {
                return;
            }
            if entities.len() == 1 || target.is_some_and(|t| !entities.iter().any(|e| e.id == t)) {
                target = Some(entities[0].id);
            }
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("harness_entity_target")
                    .selected_text(
                        target
                            .and_then(|t| doc.get(t))
                            .map_or("", |e| e.text(hd::NAME_KEY)),
                    )
                    .show_ui(ui, |ui| {
                        for e in &entities {
                            ui.selectable_value(&mut target, Some(e.id), e.text(hd::NAME_KEY));
                        }
                    })
                    .response
                    .accessible_name(i.tr("Complex entity"));
                if let Some(t) = target {
                    let ids = selected.clone();
                    if ui.button(i.tr("Add to complex entity")).clicked() {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.add_to_harness_entity(t, &ids)
                        }));
                    }
                    let ids = selected.clone();
                    if ui.button(i.tr("Remove from complex entity")).clicked() {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.remove_from_harness_entity(t, &ids)
                        }));
                    }
                }
            });
        });
    ui.data_mut(|x| x.insert_temp(salt, (naming, target)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use crate::harness_place_ui::{Source, tests::library_connector};
    use seized_core::harness_navigator::At;
    use seized_core::harness_paths::PathKind;
    use seized_core::harness_project as hpj;

    #[test]
    fn an_entity_copied_pasted_exported_and_imported_from_the_app() {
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
        let desk = hpj::documents(doc, v, hpj::DocKind::Workdesk)[0].id;
        s.open_harness_document(ws).unwrap();
        let x1 = s
            .place_harness_part(ws, Source::Library, "C-1", "", At::Free([0.0; 3]))
            .unwrap();
        s.start_harness_path(PathKind::Bundle).unwrap();
        for p in [[0.0; 3], [100.0, 0.0, 0.0]] {
            s.harness_path_point(p).unwrap();
        }
        let b = s.finish_harness_path(None).unwrap();
        let e = s.create_harness_entity(&[x1, b], Naming::Document).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(doc.get(e).unwrap().text(hd::NAME_KEY), "Workspace 1");
        s.copy_harness_entity(e).unwrap();
        let pasted = s.paste_harness_entity().unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(cx::members(doc.get(pasted).unwrap()).len(), 2);
        assert_eq!(cx::entities(doc, ws).len(), 2);
        // A workspace entity is refused by the workdesk.
        s.open_harness_document(desk).unwrap();
        assert!(s.paste_harness_entity().is_err());
        // Through a file into the workspace again.
        s.open_harness_document(ws).unwrap();
        let file = tmp.path().join("entity.sscx");
        s.export_harness_entity(e, &file).unwrap();
        let imported = s.import_harness_entity(&file).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(cx::members(doc.get(imported).unwrap()).len(), 2);
        // Moved as a whole.
        s.move_harness_objects(&[imported], [0.0, 50.0, 0.0], false)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let m = cx::members(doc.get(imported).unwrap());
        let placed = m
            .iter()
            .find(|x| doc.get(**x).is_some_and(|o| o.class == hd::PLACEMENT_CLASS))
            .unwrap();
        assert_eq!(hd::position(doc.get(*placed).unwrap()), [0.0, 50.0, 0.0]);
    }
}
