//! Panel layout import (T10.60; spec HWS-051): the hub's layout spaces import, the
//! document panel's Panel layout section (each layout space with its enclosures, Select to
//! move one, the Advanced visibility toggles, Remove), and the imported geometry's meshes.

use std::collections::BTreeSet;

use eframe::egui;
use seized_core::command::{Change, apply_raw};
use seized_core::harness_hub_place::Placer;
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

/// The Layout spaces tab of the data filter (HWS-051).
#[derive(Debug, Clone, PartialEq)]
pub struct ImportDraft {
    /// The keys and names of the source's layout spaces.
    pub spaces: Vec<(String, String)>,
    pub all: bool,
    pub chosen: BTreeSet<String>,
    pub options: Options,
}

impl ImportDraft {
    /// The layout spaces of `source`: those the open document has already are chosen again.
    pub fn new(state: &AppState, source: &[SourceSpace]) -> ImportDraft {
        let there: BTreeSet<String> = match (state.project_doc(), state.open_harness_document_id())
        {
            (Ok(doc), Some(d)) => hpl::spaces(doc, d)
                .iter()
                .map(|s| s.text(hpl::SOURCE_KEY).to_string())
                .collect(),
            _ => BTreeSet::new(),
        };
        ImportDraft {
            spaces: source
                .iter()
                .map(|s| (s.key.clone(), s.name.clone()))
                .collect(),
            all: false,
            chosen: there,
            options: Options::default(),
        }
    }

    /// Whether any layout space is to be imported.
    pub fn any(&self) -> bool {
        !self.spaces.is_empty() && (self.all || !self.chosen.is_empty())
    }
}

impl AppState {
    /// Import panel layout (HWS-051) into the open 3D document; the models the items show are
    /// copied into this project (ADR-0120), and the parts of the devices from the open library.
    /// The devices get what the source says of them, and the wires between them are placed when
    /// Auto place connections is on.
    pub fn import_panel_layout(&mut self, d: &ImportDraft) -> Result<Summary, String> {
        let document = self.required_harness_document()?;
        let hub = self
            .harness_hub
            .clone()
            .ok_or("Import a schematic project in the hub first")?;
        let from = hub
            .folder
            .as_ref()
            .ok_or("An exchange file has no layout spaces")?;
        let to = &self.project.as_ref().ok_or("No project is open")?.path;
        let mut o = d.options.clone();
        o.spaces = (!d.all).then(|| d.chosen.clone());
        let source = &hub.source.layout;
        let wanted: Vec<&hpl::SourceItem> = source
            .iter()
            .filter(|s| o.spaces.as_ref().is_none_or(|k| k.contains(&s.key)))
            .flat_map(|s| &s.items)
            .collect();
        let mut copied = BTreeSet::new();
        for i in &wanted {
            if i.model.is_empty() || !copied.insert(&i.model) {
                continue;
            }
            // A model the source lacks is drawn as a marker; the import goes on.
            if let Ok(m) = seized_store::models::load(from, &i.model) {
                seized_store::models::store(to, &m)?;
            }
        }
        let library = self.library_doc().ok();
        let doc = self.project_doc()?;
        let mut work = doc.clone();
        let mut changes = Vec::new();
        if let Some(library) = library.filter(|_| o.devices) {
            let lacking: BTreeSet<(String, String)> = wanted
                .iter()
                .filter(|i| i.kind == Kind::Device && !i.part.is_empty())
                .map(|i| (i.part.clone(), i.variant.clone()))
                .filter(|(n, v)| seized_core::part_reference::stored(doc, n, v).is_none())
                .filter(|(n, v)| seized_core::parts::find(library, n, v).is_some())
                .collect();
            let lacking: Vec<(String, String)> = lacking.into_iter().collect();
            if !lacking.is_empty() {
                changes = seized_core::part_reference::store_parts(doc, library, &lacking)?;
                apply_raw(&mut work, changes.clone());
            }
        }
        let (cs, summary) = hpl::import(&work, document, source, &o);
        let placed: Vec<ObjectId> = cs
            .iter()
            .filter_map(|c| match c {
                Change::Insert(x) if x.class == seized_core::harness_doc::PLACEMENT_CLASS => {
                    Some(x.id)
                }
                _ => None,
            })
            .collect();
        apply_raw(&mut work, cs.clone());
        changes.extend(cs);
        let mut p = Placer::new(&work, document, &hub.source, &hub.filter, library);
        p.settle_layout(&placed);
        if !placed.is_empty() && seized_core::harness_hub::auto_place_on(doc, document) {
            p.auto_place();
        }
        changes.extend(p.changes());
        if !changes.is_empty() {
            self.harness_project_commit_system("Import panel layout", changes)?;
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

/// The Layout spaces tab of the data filter (HWS-051).
pub fn import_options(ui: &mut egui::Ui, i: &crate::i18n::I18n, d: &mut ImportDraft) {
    if d.spaces.is_empty() {
        ui.weak(i.tr("The project has no layout spaces"));
        return;
    }
    ui.checkbox(&mut d.all, i.tr("All layout spaces"));
    if !d.all {
        for (key, name) in &d.spaces {
            crate::harness_hub_sources_ui::member(ui, &mut d.chosen, key, name);
        }
    }
    ui.separator();
    ui.checkbox(
        &mut d.options.devices,
        i.tr("Import and place terminals, connectable objects and special components"),
    )
    .on_hover_text(i.tr("Those whose part is in the project or the open library"));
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
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_project as hpj;
    use seized_core::object::Object;
    use seized_core::placement3d as p3;
    use seized_core::value::Value;
    use seized_geom::model3d::{Quat, Rigid};

    /// Schematic project Machine: enclosure S1 of layout space 1 with its model at x 1000, and
    /// terminal X1 whose part no harness project has. Its folder.
    fn machine(s: &mut AppState, dir: &Path) -> PathBuf {
        s.create_project(dir, "Machine").unwrap();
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
        p.path.clone()
    }

    #[test]
    fn a_layout_space_comes_in_with_its_models_and_reports_parts_it_cannot_place() {
        // T10.60.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let schematic = machine(&mut s, tmp.path());
        s.new_harness_project_from_schematic(&tmp.path().join("work"), "Car", &schematic)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        let mut d = ImportDraft::new(&s, &s.harness_hub.as_ref().unwrap().source.layout);
        assert_eq!(d.spaces.len(), 1);
        assert!(!d.any());
        d.all = true;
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

    #[test]
    fn layout_spaces_come_with_the_harnesses_and_an_enclosure_is_picked_in_the_view() {
        // HWS-051: the Layout spaces tab of the hub's data filter.
        use egui_kittest::kittest::Queryable;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let schematic = machine(&mut s, tmp.path());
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
        s.harness_hub_window = Some(Default::default());
        let mut h = egui_kittest::Harness::builder()
            .with_size([1600.0, 1100.0])
            .build_ui_state(
                |ui: &mut egui::Ui, s: &mut crate::actions::tests::Checked| {
                    crate::harness_hub_ui::window(s, ui.ctx())
                },
                s,
            );
        h.run_steps(4);
        h.get_by_label("Import project").click();
        h.run_steps(8);
        h.get_by_label("Project or exchange file").focus();
        h.run_steps(2);
        h.get_by_label("Project or exchange file")
            .type_text(&schematic.display().to_string());
        h.run_steps(4);
        for label in ["Continue", "Layout spaces", "All layout spaces", "Finish"] {
            h.get_by_label(label).click();
            h.run_steps(12);
        }
        let shapes = h.state_mut().harness_shapes().unwrap();
        let doc = &h.state().session().unwrap().doc;
        let space = hpl::spaces(doc, ws)[0].id;
        let e = hpl::items(doc, space)[0].id;
        assert!(
            shapes.all.iter().any(|x| x.id == e),
            "picked in the 3D view"
        );
    }
}
