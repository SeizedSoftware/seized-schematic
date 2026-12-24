//! Panel layout import (T10.60; spec HWS-051): the hub's layout spaces import, the
//! document panel's Panel layout section (each layout space with its enclosures, Select to
//! move one, the Advanced visibility toggles, Remove), and the imported geometry's meshes.

use std::collections::BTreeSet;
use std::path::Path;

use eframe::egui;
use seized_core::harness_panel_layout::{self as hpl, Kind, Options, SourceSpace, Summary};
use seized_core::object::{Document, ObjectId};
use seized_geom::model3d::Model;
use seized_geom::view3d::{Mesh, v3};

use crate::harness_library_ui::Ask;
use crate::state::AppState;

const ENCLOSURE_COLOR: [f32; 4] = [0.62, 0.64, 0.68, 1.0];
const PANEL_COLOR: [f32; 4] = [0.78, 0.74, 0.62, 1.0];
const ITEM_COLOR: [f32; 4] = [0.55, 0.58, 0.62, 1.0];
const BUSBAR_COLOR: [f32; 4] = [0.80, 0.52, 0.25, 1.0];
const WIRE_COLOR: [f32; 4] = [0.25, 0.45, 0.80, 1.0];
/// An item without a stored model: a marker cube of this half size (mm).
const MARKER: f64 = 10.0;

/// The hub's panel layout import while it is being set up (HWS-051's Layout spaces tab
/// and options).
#[derive(Debug, Clone, PartialEq)]
pub struct ImportDraft {
    pub spaces: Vec<(String, String)>,
    pub all: bool,
    pub chosen: BTreeSet<String>,
    pub options: Options,
}

impl AppState {
    /// The layout spaces of the hub's source project (HWS-051: a project only; the exchange
    /// file carries no layout).
    fn panel_source(&self) -> Result<(Vec<SourceSpace>, std::path::PathBuf), String> {
        let doc = self.project_doc()?;
        let root = doc
            .of_class(seized_core::props::class::PROJECT)
            .next()
            .ok_or("No project")?;
        let path = root.text(seized_core::harness_hub::SOURCE_KEY).to_string();
        if path.is_empty() || root.text(seized_core::harness_hub::SOURCE_KIND_KEY) != "project" {
            return Err("Import a schematic project in the hub first".into());
        }
        let (source, settings) = self.open_source_project(Path::new(&path))?;
        let structure = seized_core::page::PageStructure::from_settings(&settings)?;
        let c = seized_core::device_tag::Completion::new(structure.syntax.clone(), &settings);
        Ok((hpl::read(&source.session.doc, &c), source.path.clone()))
    }

    /// The import's start: the source's layout spaces, all chosen.
    pub fn panel_import_draft(&self) -> Result<ImportDraft, String> {
        let (spaces, _) = self.panel_source()?;
        Ok(ImportDraft {
            spaces: spaces.into_iter().map(|s| (s.key, s.name)).collect(),
            all: true,
            chosen: BTreeSet::new(),
            options: Options::default(),
        })
    }

    /// Import panel layout (HWS-051) into the open 3D document; the models the items show
    /// are copied into this project (ADR-0120).
    pub fn import_panel_layout(&mut self, d: &ImportDraft) -> Result<Summary, String> {
        let document = self
            .open_harness_document_id()
            .ok_or("Open a workspace or workdesk first")?;
        let (source, from) = self.panel_source()?;
        let to = self
            .project
            .as_ref()
            .ok_or("No project is open")?
            .path
            .clone();
        let mut copied = BTreeSet::new();
        for i in source.iter().flat_map(|s| &s.items) {
            if i.model.is_empty() || !copied.insert(i.model.clone()) {
                continue;
            }
            // A model the source lacks is drawn as a marker; the import goes on.
            if let Ok(m) = seized_store::models::load(&from, &i.model) {
                seized_store::models::store(&to, &m)?;
            }
        }
        let mut o = d.options.clone();
        o.spaces = (!d.all).then(|| d.chosen.clone());
        let (changes, summary) = hpl::import(self.project_doc()?, document, &source, &o);
        if !changes.is_empty() {
            self.harness_project_commit("Import panel layout", changes)?;
        }
        Ok(summary)
    }

    /// The Advanced section's toggle (HWS-051): kind `k` shown in enclosure `e`, or not.
    pub fn set_panel_kind_shown(
        &mut self,
        e: ObjectId,
        k: Kind,
        shown: bool,
    ) -> Result<(), String> {
        let c = {
            let o = self.project_doc()?.get(e).ok_or("The enclosure is gone")?;
            hpl::set_kind_shown(o, k, shown)
        };
        self.harness_project_commit(if shown { "Show" } else { "Hide" }, vec![c])
    }

    /// Remove a layout space from the document: its geometry and the parts it placed.
    pub fn remove_panel_space(&mut self, space: ObjectId) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let doc = self.project_doc()?;
        let key = doc
            .get(space)
            .ok_or("The layout space is gone")?
            .text(hpl::SOURCE_KEY)
            .to_string();
        let placed: Vec<ObjectId> = doc
            .children(document)
            .filter(|p| p.text(hpl::SPACE_KEY) == key)
            .map(|p| p.id)
            .collect();
        let mut changes = seized_core::harness_delete::delete(doc, document, &placed);
        changes.extend(seized_core::command::remove_subtree(doc, space));
        self.harness_project_commit("Remove layout space", changes)
    }
}

/// The imported geometry of `document` that shows.
pub fn meshes(
    doc: &Document,
    document: ObjectId,
    model: &dyn Fn(&str) -> Option<std::sync::Arc<Model>>,
) -> Vec<(ObjectId, Mesh)> {
    let mut out = Vec::new();
    for space in hpl::spaces(doc, document) {
        for o in hpl::items(doc, space.id) {
            if !hpl::shown(doc, o) || seized_core::harness_doc::hidden(o) {
                continue;
            }
            let Some(k) = hpl::kind(o) else { continue };
            if k == Kind::Wire {
                let pts = hpl::world_points(doc, o);
                if pts.len() >= 2 {
                    out.push((o.id, Mesh::tube(&pts, 1.0, 6, WIRE_COLOR)));
                }
                continue;
            }
            let color = match k {
                Kind::Enclosure | Kind::EnclosurePart => ENCLOSURE_COLOR,
                Kind::MountingPanel => PANEL_COLOR,
                Kind::Busbar => BUSBAR_COLOR,
                _ => ITEM_COLOR,
            };
            let t = hpl::world(doc, o);
            let mesh = match model(o.text(hpl::MODEL_KEY)) {
                Some(m) => m.to_mesh(&t, color),
                None => Model::cuboid(v3(-MARKER, -MARKER, -MARKER), v3(MARKER, MARKER, MARKER))
                    .to_mesh(&t, color),
            };
            out.push((o.id, mesh));
        }
    }
    out
}

/// The hub window's import dialog body.
pub fn import_dialog(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    d: &mut ImportDraft,
    ask: &mut Option<Ask>,
    close: &mut bool,
) {
    ui.checkbox(&mut d.all, i.tr("All layout spaces"));
    if !d.all {
        for (key, name) in &d.spaces {
            let mut on = d.chosen.contains(key);
            if ui.checkbox(&mut on, name).changed() {
                if on {
                    d.chosen.insert(key.clone());
                } else {
                    d.chosen.remove(key);
                }
            }
        }
    }
    ui.checkbox(
        &mut d.options.devices,
        i.tr("Import and place terminals, connectable objects and special components"),
    );
    // Enclosures always come: they hold the rest.
    for k in Kind::GEOMETRY.into_iter().filter(|k| *k != Kind::Enclosure) {
        let mut on = d.options.kinds.contains(&k);
        if ui.checkbox(&mut on, i.tr(k.label())).changed() {
            if on {
                d.options.kinds.insert(k);
            } else {
                d.options.kinds.remove(&k);
            }
        }
    }
    ui.horizontal(|ui| {
        if ui.button(i.tr("Import")).clicked() {
            let draft = d.clone();
            *ask = Some(Box::new(move |s: &mut AppState| {
                let sum = s.import_panel_layout(&draft)?;
                s.status = format!(
                    "{} {} / {}",
                    s.i18n.tr("Panel layout: added / removed"),
                    sum.added,
                    sum.removed
                );
                if !sum.unplaced.is_empty() {
                    return Err(format!(
                        "{} {}",
                        s.i18n.tr("Not in the project's parts, not placed:"),
                        sum.unplaced.join(", ")
                    ));
                }
                Ok(())
            }));
            *close = true;
        }
        if ui.button(i.tr("Cancel")).clicked() {
            *close = true;
        }
    });
}

/// The document panel's Panel layout section.
pub fn section(state: &AppState, ui: &mut egui::Ui, i: &crate::i18n::I18n, asks: &mut Vec<Ask>) {
    let Ok(doc) = state.project_doc() else { return };
    let Some(document) = state.open_harness_document_id() else {
        return;
    };
    let spaces = hpl::spaces(doc, document);
    if spaces.is_empty() {
        return;
    }
    egui::CollapsingHeader::new(i.tr("Panel layout"))
        .id_salt("harness_panel_layout_section")
        .show(ui, |ui| {
            for space in spaces {
                let sid = space.id;
                ui.horizontal(|ui| {
                    ui.strong(format!(
                        "{} {}",
                        i.tr("Layout space"),
                        space.text(seized_core::harness_doc::NAME_KEY)
                    ));
                    if ui.small_button(i.tr("Remove")).clicked() {
                        asks.push(Box::new(move |s: &mut AppState| s.remove_panel_space(sid)));
                    }
                });
                for e in hpl::items(doc, sid)
                    .into_iter()
                    .filter(|o| hpl::is_enclosure(o))
                {
                    let eid = e.id;
                    ui.horizontal(|ui| {
                        ui.label(e.text(seized_core::harness_doc::NAME_KEY));
                        // The Manipulate section moves what is selected.
                        if ui.small_button(i.tr("Select")).clicked() {
                            asks.push(Box::new(move |s: &mut AppState| {
                                s.selection3d = vec![eid];
                                Ok(())
                            }));
                        }
                    });
                    // HWS-051: the enclosure's Advanced section.
                    egui::CollapsingHeader::new(i.tr("Advanced"))
                        .id_salt(("harness_panel_advanced", eid))
                        .show(ui, |ui| {
                            let hidden = hpl::hidden_kinds(e);
                            for k in Kind::GEOMETRY.into_iter().filter(|k| *k != Kind::Enclosure) {
                                let mut on = !hidden.contains(&k);
                                if ui.checkbox(&mut on, i.tr(k.label())).changed() {
                                    asks.push(Box::new(move |s: &mut AppState| {
                                        s.set_panel_kind_shown(eid, k, on)
                                    }));
                                }
                            }
                        });
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_project as hpj;
    use seized_core::object::Object;
    use seized_core::placement3d as p3;
    use seized_core::value::Value;
    use seized_geom::model3d::{Quat, Rigid};

    #[test]
    fn a_layout_space_comes_in_with_its_models_and_reports_parts_it_cannot_place() {
        // T10.60: enclosure S1 of layout space 1 with its model at x 1000, and terminal X1
        // whose part the harness project lacks.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "Machine").unwrap();
        let p = s.project.as_mut().unwrap();
        let hash = seized_store::models::store(
            &p.path,
            &Model::cuboid(v3(0.0, 0.0, 0.0), v3(600.0, 300.0, 800.0)),
        )
        .unwrap();
        let mut space = Object::new(seized_core::layout_space::CLASS);
        space.parent = Some(p.root);
        space.props.insert_raw(
            seized_core::layout_space::NAME_KEY,
            0,
            Value::Text("1".into()),
        );
        let at = |x| Rigid {
            translation: v3(x, 0.0, 0.0),
            rotation: Quat::IDENTITY,
        };
        let e = p3::new_item(
            space.id,
            "S1",
            &hash,
            &at(1000.0),
            seized_core::mechanics3d::ENCLOSURE_DEFINITION,
        );
        let mut t = p3::new_item(
            e.id,
            "X1",
            "",
            &at(50.0),
            "electrical_engineering/terminals/terminal",
        );
        t.props.insert_raw(
            seized_core::identifier::Block::Device.key(),
            0,
            Value::Text("X1".into()),
        );
        let changes = [space, e, t]
            .into_iter()
            .map(seized_core::command::Change::Insert)
            .collect();
        p.session.commit("layout", changes).unwrap();
        let schematic = p.path.clone();
        s.new_harness_project_from_schematic(&tmp.path().join("work"), "Car", &schematic)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        let d = s.panel_import_draft().unwrap();
        assert_eq!(d.spaces.len(), 1);
        let sum = s.import_panel_layout(&d).unwrap();
        assert_eq!(sum.added, 1);
        assert_eq!(sum.unplaced, ["-X1"]);
        // The model came along; the enclosure draws it where the layout has it.
        let doc = &s.session().unwrap().doc;
        let ms = meshes(doc, ws, &|h| s.model_by_hash(h));
        assert_eq!(ms.len(), 1);
        let (lo, hi) = ms[0].1.bounds().unwrap();
        assert_eq!((lo.x, hi.x), (1000.0, 1600.0));
        // Hiding the enclosure parts hides its body; Remove takes the layout space away.
        let e = hpl::items(doc, hpl::spaces(doc, ws)[0].id)[0].id;
        s.set_panel_kind_shown(e, Kind::EnclosurePart, false)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        assert!(meshes(doc, ws, &|h| s.model_by_hash(h)).is_empty());
        let space = hpl::spaces(doc, ws)[0].id;
        s.remove_panel_space(space).unwrap();
        assert!(hpl::spaces(&s.session().unwrap().doc, ws).is_empty());
    }
}
