//! Placing devices in the application (T8.6; spec P3D-003, P3D-004, P3D-006, P3D-017,
//! P3D-018): the 3D mounting layout navigator listing the project's devices and placing the
//! selected ones one after another onto a mounting surface, the layout space navigator's
//! Hide, Show and Delete, and busbar systems.

use std::sync::Arc;

use seized_core::command::Change;
use seized_core::devices3d::{self as d3, Busbars, ToPlace};
use seized_core::logic3d::{self as lg, Kind};
use seized_core::mechanics3d::DistanceReference;
use seized_core::object::{Document, ObjectId};
use seized_core::placement3d as p3;
use seized_geom::model3d::Model;

use crate::state::AppState;

/// The 3D mounting layout navigator's inputs.
#[derive(Debug, Clone)]
pub struct PlaceUi {
    /// The devices ticked for placing, by their main function.
    pub chosen: Vec<ObjectId>,
    /// The mounting surface they go onto.
    pub surface: Option<ObjectId>,
    pub start: (f64, f64),
    pub gap: f64,
    pub centres: bool,
    /// The Dimensions dialog's values for devices whose part has none (P3D-018).
    pub dimensions: (f64, f64, f64),
    /// Busbar systems (P3D-017).
    pub busbars: Busbars,
    pub supports: u32,
}

impl Default for PlaceUi {
    fn default() -> Self {
        PlaceUi {
            chosen: Vec::new(),
            surface: None,
            start: (20.0, 20.0),
            gap: 10.0,
            centres: false,
            dimensions: (45.0, 90.0, 70.0),
            busbars: Busbars {
                poles: 3,
                length: 500.0,
                spacing: 60.0,
                profile: (30.0, 10.0),
                support_height: 40.0,
            },
            supports: 2,
        }
    }
}

/// The project's devices to place (P3D-006): main functions with a device tag, with whether
/// the device already has a 3D placement.
pub fn devices(
    doc: &Document,
    c: &seized_core::device_tag::Completion,
) -> Vec<(ObjectId, String, bool)> {
    let placed: std::collections::HashSet<String> = doc
        .of_class(seized_core::function::CLASS)
        .filter(|o| p3::is_item(o))
        .map(|o| seized_core::function::Function(o).device_key(c))
        .filter(|k| !k.is_empty())
        .collect();
    seized_core::function::devices(doc, c)
        .into_iter()
        .filter(|d| !d.tag.is_empty())
        .filter_map(|d| {
            let id = d.main.or_else(|| {
                d.functions
                    .iter()
                    .copied()
                    .find(|f| doc.get(*f).is_some_and(|o| !p3::is_item(o)))
            })?;
            Some((id, d.tag.clone(), placed.contains(&d.tag)))
        })
        .collect()
}

/// The mounting surfaces of layout space `space`, labelled by item and surface.
pub fn surfaces(doc: &Document, space: ObjectId) -> Vec<(ObjectId, String)> {
    let mut out = Vec::new();
    for item in p3::items_in(doc, space) {
        for o in lg::of_item(doc, item.id) {
            if lg::kind(o) == Some(Kind::MountingSurface) {
                out.push((
                    o.id,
                    format!("{} / {}", d3::label(doc, item), o.text(lg::NAME_KEY)),
                ));
            }
        }
    }
    out
}

impl AppState {
    /// Runs `build` with a store writing to the project's model folder, keeps the models
    /// loaded and commits the changes as `label`.
    fn commit_built<T>(
        &mut self,
        label: &str,
        build: impl FnOnce(
            &Document,
            &mut seized_core::mechanics3d::Store<'_>,
        ) -> Result<(T, Vec<Change>), String>,
    ) -> Result<T, String> {
        let project = self
            .project
            .as_ref()
            .ok_or("no project is open")?
            .path
            .clone();
        let mut stored: Vec<(String, Model)> = Vec::new();
        let mut store = |m: &Model| -> Result<String, String> {
            let hash = seized_store::models::store(&project, m)?;
            stored.push((hash.clone(), m.clone()));
            Ok(hash)
        };
        let doc = &self.session().ok_or("no project is open")?.doc;
        let (out, changes) = build(doc, &mut store)?;
        for (hash, m) in stored {
            self.models3d.insert(hash, Arc::new(m));
        }
        // P3D-037: refused where items would overlap.
        self.refuse_collisions(&changes)?;
        let label = self.i18n.tr(label).to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit(&label, changes)
            .map_err(|e| e.to_string())?;
        Ok(out)
    }

    /// Place (P3D-006): devices `functions` onto mounting surface `surface` one after
    /// another, each a cuboid of its part's dimensions or of `fallback`, the Dimensions
    /// dialog's values (P3D-018).
    pub fn place_devices_3d(
        &mut self,
        surface: ObjectId,
        functions: &[ObjectId],
        start: (f64, f64),
        gap: (f64, DistanceReference),
        fallback: (f64, f64, f64),
    ) -> Result<Vec<ObjectId>, String> {
        self.commit_built("Place devices", |doc, store| {
            let s = doc
                .get(surface)
                .ok_or("the mounting surface no longer exists")?;
            let devices: Vec<ToPlace> = functions
                .iter()
                .map(|f| ToPlace {
                    function: *f,
                    size: d3::part_dimensions(doc, *f).unwrap_or(fallback),
                })
                .collect();
            d3::place_devices(doc, s, start, &devices, gap, store)
        })
    }

    /// A busbar system (P3D-017) on mounting surface `surface`.
    pub fn place_busbar_system(
        &mut self,
        surface: ObjectId,
        start: (f64, f64),
        b: Busbars,
        supports: u32,
    ) -> Result<ObjectId, String> {
        self.commit_built("Busbar system", |doc, store| {
            let s = doc
                .get(surface)
                .ok_or("the mounting surface no longer exists")?;
            d3::busbar_system(s, start, &b, supports, store)
        })
    }

    /// Changes busbar system `system`'s supports to `count` (P3D-017).
    pub fn set_busbar_supports(&mut self, system: ObjectId, count: u32) -> Result<(), String> {
        self.commit_built("Supports", |doc, store| {
            d3::set_supports(doc, system, count, store).map(|c| ((), c))
        })
    }

    fn commit_3d(&mut self, label: &str, changes: Vec<Change>) -> Result<(), String> {
        if changes.is_empty() {
            return Ok(());
        }
        let label = self.i18n.tr(label).to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit(&label, changes)
            .map_err(|e| e.to_string())
    }

    /// Delete (P3D-004): item `id` with everything beneath it.
    pub fn delete_item_3d(&mut self, id: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = d3::delete_with_subordinates(doc, id);
        self.selection3d.retain(|s| *s != id);
        self.commit_3d("Delete", changes)
    }

    /// Hide (P3D-004): items or whole layout spaces.
    pub fn hide_3d(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = d3::hide(doc, ids);
        self.commit_3d("Hide", changes)
    }

    /// Show > Selection (P3D-004): node `id` and everything below it.
    pub fn show_selection_3d(&mut self, id: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = d3::show_selection(doc, id);
        self.commit_3d("Show", changes)
    }
}

/// The 3D mounting layout navigator (P3D-006): the project's devices, placed ones marked;
/// ticked ones are placed onto the chosen surface of the open layout space.
pub fn show(state: &mut AppState, ui: &mut eframe::egui::Ui) {
    use eframe::egui;
    let i = state.i18n.clone();
    let Some(space) = state.view3d.layout_space else {
        ui.label(i.tr("Open a layout space in the layout space navigator"));
        return;
    };
    let c = state.completion();
    let edit = state.can_edit();
    let Some(s) = state.session() else {
        return;
    };
    let list = devices(&s.doc, &c);
    let targets = surfaces(&s.doc, space);
    let mut p = std::mem::take(&mut state.place_ui);
    p.chosen.retain(|id| list.iter().any(|(f, _, _)| f == id));
    if p.surface
        .is_none_or(|t| !targets.iter().any(|(id, _)| *id == t))
    {
        p.surface = targets.first().map(|(id, _)| *id);
    }
    let mut place = false;
    let mut busbars = false;
    // MFG-034: devices and connections from lists, for placing here afterwards.
    let mut import = None;
    ui.horizontal(|ui| {
        for (kind, label) in [
            (
                seized_core::list_import::Kind::Devices,
                "Import device data",
            ),
            (
                seized_core::list_import::Kind::Connections,
                "Import connection data",
            ),
        ] {
            if ui
                .add_enabled(edit, egui::Button::new(i.tr(label)))
                .clicked()
            {
                import = Some(kind);
            }
        }
    });
    egui::ComboBox::from_label(i.tr("Mounting surface"))
        .selected_text(
            p.surface
                .and_then(|t| targets.iter().find(|(id, _)| *id == t))
                .map_or_else(|| i.tr("(none)").to_string(), |(_, l)| l.clone()),
        )
        .show_ui(ui, |ui| {
            for (id, l) in &targets {
                ui.selectable_value(&mut p.surface, Some(*id), l);
            }
        });
    ui.horizontal(|ui| {
        ui.label(i.tr("From"));
        ui.add(egui::DragValue::new(&mut p.start.0));
        ui.add(egui::DragValue::new(&mut p.start.1));
        ui.label(i.tr("Distance"));
        ui.add(egui::DragValue::new(&mut p.gap).range(0.0..=1000.0));
        ui.checkbox(&mut p.centres, i.tr("Centre to centre"));
    });
    ui.horizontal(|ui| {
        ui.label(i.tr("Dimensions"));
        ui.add(egui::DragValue::new(&mut p.dimensions.0).range(1.0..=5000.0));
        ui.add(egui::DragValue::new(&mut p.dimensions.1).range(1.0..=5000.0));
        ui.add(egui::DragValue::new(&mut p.dimensions.2).range(1.0..=5000.0));
    })
    .response
    .on_hover_text(i.tr("Width, height and depth of devices whose part has none"));
    if ui
        .add_enabled(
            edit && p.surface.is_some() && !p.chosen.is_empty(),
            egui::Button::new(i.tr("Place")),
        )
        .clicked()
    {
        place = true;
    }
    ui.separator();
    egui::ScrollArea::vertical()
        .max_height(300.0)
        .show(ui, |ui| {
            if list.is_empty() {
                ui.label(i.tr("No devices"));
            }
            for (id, tag, placed) in &list {
                let mut on = p.chosen.contains(id);
                let text = if *placed {
                    format!("{tag}  ({})", i.tr("placed"))
                } else {
                    tag.clone()
                };
                if ui.checkbox(&mut on, text).changed() {
                    if on {
                        p.chosen.push(*id);
                    } else {
                        p.chosen.retain(|x| x != id);
                    }
                }
            }
        });
    ui.separator();
    ui.label(i.tr("Busbar system"));
    ui.horizontal(|ui| {
        ui.label(i.tr("Poles"));
        ui.add(egui::DragValue::new(&mut p.busbars.poles).range(1..=8));
        ui.label(i.tr("Length"));
        ui.add(egui::DragValue::new(&mut p.busbars.length).range(10.0..=5000.0));
        ui.label(i.tr("Supports"));
        ui.add(egui::DragValue::new(&mut p.supports).range(0..=20));
    });
    if ui
        .add_enabled(
            edit && p.surface.is_some(),
            egui::Button::new(i.tr("Busbar system")),
        )
        .clicked()
    {
        busbars = true;
    }
    let r = match (place, busbars, p.surface) {
        (true, _, Some(t)) => {
            let reference = if p.centres {
                DistanceReference::Centers
            } else {
                DistanceReference::Edges
            };
            let chosen = p.chosen.clone();
            state
                .place_devices_3d(t, &chosen, p.start, (p.gap, reference), p.dimensions)
                .map(|_| p.chosen.clear())
        }
        (_, true, Some(t)) => state
            .place_busbar_system(t, p.start, p.busbars, p.supports)
            .map(|_| ()),
        _ => Ok(()),
    };
    state.place_ui = p;
    if let Some(kind) = import {
        state.open_list_import(kind);
    }
    if let Err(e) = r {
        state.status = e;
    }
}

pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::ActionDef;
    r.register(
        ActionDef::new(
            "data.mounting_layout_3d_navigator",
            "3D mounting layout",
            "Open the 3D mounting layout navigator: the project's devices, placed onto a mounting surface one after another",
        )
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, _| {
            crate::dock::toggle_panel(&mut s.dock, &mut s.flyouts, crate::dock::Tab::MountingLayout3d);
            Ok(())
        },
    );
    r.enabled_when("data.mounting_layout_3d_navigator", AppState::has_project);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::identifier::Block;
    use seized_core::object::Object;
    use seized_core::value::Value;

    #[test]
    fn three_unplaced_devices_are_placed_and_hidden_ones_shown_again() {
        // P3D-006 AC through the application; P3D-004 Hide and Show > Selection.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let space = s.new_layout_space().unwrap();
        let panel = s.place_free_panel(space, (600.0, 800.0, 3.0)).unwrap();
        let root = s.project.as_ref().unwrap().root;
        let mut fs = Vec::new();
        for dt in ["K1", "K2", "K3"] {
            let mut f = Object::new(seized_core::function::CLASS);
            f.parent = Some(root);
            f.props
                .insert_raw(Block::Device.key(), 0, Value::Text(dt.into()));
            f.props.insert_raw(
                seized_core::function::DEFINITION_KEY,
                0,
                Value::Text(seized_core::panel_layout::PLACEMENT.into()),
            );
            fs.push(f.id);
            s.project
                .as_mut()
                .unwrap()
                .session
                .commit_system("f", vec![Change::Insert(f)])
                .unwrap();
        }
        let c = s.completion();
        let doc = &s.session().unwrap().doc;
        let listed = devices(doc, &c);
        assert!(listed.iter().all(|(_, _, placed)| !placed), "{listed:?}");
        assert_eq!(listed.len(), 3);
        let (surface, label) = surfaces(doc, space).into_iter().next().unwrap();
        assert_eq!(label, "MP1 Mounting panel / Front");
        let chosen: Vec<ObjectId> = listed.iter().map(|(f, _, _)| *f).collect();
        let ids = s
            .place_devices_3d(
                surface,
                &chosen,
                (20.0, 20.0),
                (10.0, DistanceReference::Edges),
                (45.0, 90.0, 70.0),
            )
            .unwrap();
        assert_eq!(ids.len(), 3);
        let c = s.completion();
        assert!(
            devices(&s.session().unwrap().doc, &c)
                .iter()
                .all(|(_, _, placed)| *placed)
        );
        s.sync_view3d();
        let drawn = s.view3d.scene.models.len();
        s.hide_3d(&[panel]).unwrap();
        s.sync_view3d();
        assert_eq!(
            s.view3d.scene.models.len(),
            drawn - 4,
            "the panel and its devices"
        );
        s.show_selection_3d(panel).unwrap();
        s.sync_view3d();
        assert_eq!(s.view3d.scene.models.len(), drawn);
        s.delete_item_3d(panel).unwrap();
        assert!(p3::items_in(&s.session().unwrap().doc, space).is_empty());
    }
}
