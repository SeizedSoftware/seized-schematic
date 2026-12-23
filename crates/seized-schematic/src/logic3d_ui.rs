//! Device logic in the application (T8.4, ADR-0128; spec P3D-027…033): generating mounting
//! surfaces, defining and editing placement areas, adding base points with the duplicate
//! warning, and showing the mounting aids in their colours.

use seized_core::action::ActionRegistry;
use seized_core::command::Change;
use seized_core::logic3d::{self as lg, Kind};
use seized_core::object::ObjectId;
use seized_core::placement3d as p3;
use seized_geom::model3d::Rigid;
use seized_geom::view3d::{Mesh, v3};

use crate::state::AppState;

/// How big a point-like aid is drawn, and how thick bars and slabs are (mm).
const AID_SIZE: f64 = 6.0;
const AID_THICKNESS: f64 = 1.0;
/// Grid intersections drawn at most, so a huge unlimited grid cannot stall the view.
const MAX_GRID_MARKS: usize = 2000;

/// The navigator's inputs for the device logic commands.
#[derive(Debug, Default)]
pub struct LogicUi {
    pub move_by: f64,
    pub rotate_by: f64,
    pub base_point_name: String,
    /// The duplicate warning of a base point waiting for "Place anyway" (P3D-032).
    pub warning: Option<(ObjectId, String, String)>,
    /// Placing enclosures, panels, rails and ducts (T8.5).
    pub mechanics: crate::mechanics3d_ui::MechanicsUi,
    /// Exchange mounting surface: the surface chosen first (P3D-042).
    pub exchange_source: Option<ObjectId>,
}

/// A box `min..max` in frame `f` as a mesh.
fn boxed(
    f: &Rigid,
    min: seized_geom::view3d::Vec3,
    max: seized_geom::view3d::Vec3,
    color: [f32; 4],
) -> Mesh {
    let mut m = Mesh::cuboid(min, max, color);
    for p in &mut m.positions {
        *p = f.apply(*p);
    }
    m
}

/// The meshes showing the mounting aids of layout space `space` (P3D-033).
pub fn aid_meshes(doc: &seized_core::object::Document, space: ObjectId) -> Vec<Mesh> {
    let h = AID_SIZE / 2.0;
    let t = AID_THICKNESS / 2.0;
    let mut out = Vec::new();
    for item in p3::items_in(doc, space) {
        for o in lg::of_item(doc, item.id) {
            let Some(kind) = lg::kind(o) else {
                continue;
            };
            let f = lg::world(doc, o);
            let color = kind.color();
            let num = |k: &str| match o.get(k) {
                Some(seized_core::value::Value::Dec(x)) => *x,
                _ => 0.0,
            };
            match kind {
                Kind::Handle | Kind::MountingPoint | Kind::BasePoint => {
                    out.push(boxed(&f, v3(-h, -h, -h), v3(h, h, h), color));
                }
                Kind::MountingLine => {
                    out.push(boxed(
                        &f,
                        v3(0.0, -t, -t),
                        v3(num(lg::WIDTH_KEY), t, t),
                        color,
                    ));
                }
                Kind::MountingGrid => {
                    for (x, y) in lg::grid_points(doc, o).into_iter().take(MAX_GRID_MARKS) {
                        out.push(boxed(
                            &f,
                            v3(x - h / 2.0, y - h / 2.0, 0.0),
                            v3(x + h / 2.0, y + h / 2.0, AID_THICKNESS),
                            color,
                        ));
                    }
                }
                // Slabs just off the face, so the part does not hide them.
                Kind::MountingSurface | Kind::PlacementArea => {
                    out.push(boxed(
                        &f,
                        v3(0.0, 0.0, 0.2),
                        v3(num(lg::WIDTH_KEY), num(lg::HEIGHT_KEY), 0.2 + AID_THICKNESS),
                        color,
                    ));
                }
            }
        }
    }
    out
}

impl AppState {
    fn commit_logic(&mut self, label: &str, changes: Vec<Change>) -> Result<(), String> {
        let label = self.i18n.tr(label).to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit(&label, changes)
            .map_err(|e| e.to_string())
    }

    fn item_model(
        &mut self,
        item: ObjectId,
    ) -> Result<std::sync::Arc<seized_geom::model3d::Model>, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let hash = doc
            .get(item)
            .filter(|o| p3::is_item(o))
            .ok_or("Select a 3D item")?
            .text(p3::MODEL_KEY)
            .to_string();
        if hash.is_empty() {
            return Err("The item has no 3D model".into());
        }
        self.model3d(&hash)
    }

    /// Generate mounting surfaces (P3D-027) on a door-type item; returns how many.
    pub fn generate_mounting_surfaces(&mut self, item: ObjectId) -> Result<usize, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let definition = doc
            .get(item)
            .map(|o| o.text(seized_core::function::DEFINITION_KEY).to_string())
            .unwrap_or_default();
        if !lg::generates_surfaces(&definition) {
            return Err("Set a body, mounting panel, door, panel, partition, floor sheet or flange plate function definition first".into());
        }
        let model = self.item_model(item)?;
        let surfaces = lg::generate_surfaces(item, &model);
        if surfaces.is_empty() {
            return Err("The item's model has no planar faces".into());
        }
        let n = surfaces.len();
        self.commit_logic(
            "Generate mounting surfaces",
            surfaces.into_iter().map(Change::Insert).collect(),
        )?;
        Ok(n)
    }

    /// Define placement area (P3D-031) on the item's bottom face, replacing one it has.
    pub fn define_placement_area(&mut self, item: ObjectId) -> Result<ObjectId, String> {
        let model = self.item_model(item)?;
        let area = lg::bottom_placement_area(item, &model)
            .ok_or("The item's model has no planar face facing down")?;
        let id = area.id;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut changes: Vec<Change> = lg::of_item(doc, item)
            .into_iter()
            .filter(|o| lg::kind(o) == Some(Kind::PlacementArea))
            .map(|o| Change::Remove(o.id))
            .collect();
        changes.push(Change::Insert(area));
        self.commit_logic("Define placement area", changes)?;
        Ok(id)
    }

    fn logic_element(
        &self,
        id: ObjectId,
        kind: Kind,
    ) -> Result<&seized_core::object::Object, String> {
        self.session()
            .ok_or("no project is open")?
            .doc
            .get(id)
            .filter(|o| lg::kind(o) == Some(kind))
            .ok_or_else(|| format!("Select a {}", kind.label().to_lowercase()))
    }

    /// Move placement area `id` by `v` along its normal (P3D-031).
    pub fn move_placement_area(&mut self, id: ObjectId, v: f64) -> Result<(), String> {
        let changes = lg::move_area(self.logic_element(id, Kind::PlacementArea)?, v);
        self.commit_logic("Move placement area", changes)
    }

    /// Rotate placement area `id` by `degrees` about its centre (P3D-031).
    pub fn rotate_placement_area(&mut self, id: ObjectId, degrees: f64) -> Result<(), String> {
        let changes = lg::rotate_area(self.logic_element(id, Kind::PlacementArea)?, degrees);
        self.commit_logic("Rotate placement area", changes)
    }

    /// Turn placement area `id` around (P3D-031).
    pub fn turn_placement_area(&mut self, id: ObjectId) -> Result<(), String> {
        let changes = lg::turn_area(self.logic_element(id, Kind::PlacementArea)?);
        self.commit_logic("Turn placement area around", changes)
    }

    /// Base point (P3D-032) named `name` at the item's origin. A name another base point of
    /// the macro has gives the warning instead, unless `anyway`.
    pub fn add_base_point(
        &mut self,
        item: ObjectId,
        name: &str,
        anyway: bool,
    ) -> Result<Option<String>, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("A base point needs a name".into());
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        if !doc.get(item).is_some_and(p3::is_item) {
            return Err("Select a 3D item".into());
        }
        if !anyway && let Some(w) = lg::base_point_duplicate(doc, item, name, None) {
            return Ok(Some(w));
        }
        let o = lg::new(item, Kind::BasePoint, name, &Rigid::IDENTITY);
        self.commit_logic("Base point", vec![Change::Insert(o)])?;
        Ok(None)
    }

    /// Deletes logic element `id` (and a surface's grids with it).
    pub fn delete_logic_element(&mut self, id: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        doc.get(id)
            .filter(|o| lg::kind(o).is_some())
            .ok_or("Select a mounting aid")?;
        let changes = seized_core::command::remove_subtree(doc, id);
        self.commit_logic("Delete", changes)
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    use seized_core::action::ActionDef;
    r.register(
        ActionDef::new(
            "view.mounting_aids",
            "Mounting aids",
            "Show or hide placement areas, handles, mounting surfaces, points, lines, grids and base points in the 3D view",
        )
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, _| {
            s.view3d.show_aids = !s.view3d.show_aids;
            Ok(())
        },
    );
    r.enabled_when("view.mounting_aids", |s| s.view3d.layout_space.is_some());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::macro_box as mb;
    use seized_core::value::Value;

    #[test]
    fn device_logic_through_the_app_and_aids_in_their_colours() {
        // P3D-031, P3D-032, P3D-033 AC: aids appear in their colours when toggled.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.set_setting(
            mb::PROJECT_TYPE_SETTING,
            Value::Text(mb::MACRO_PROJECT.into()),
        )
        .unwrap();
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../seized-io/tests/data/step/cylinder.step");
        let space = s
            .import_3d(&file, crate::import3d_ui::Target::LayoutSpace, "")
            .unwrap();
        let item = p3::items_in(&s.session().unwrap().doc, space)[0].id;
        // Imported items are protected: logic is added once the protection is lifted.
        assert!(s.define_placement_area(item).is_err());
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit_system(
                "lift",
                vec![seized_core::protection::set_suspended(item, true)],
            )
            .unwrap();
        let area = s.define_placement_area(item).unwrap();
        s.move_placement_area(area, -100.0).unwrap();
        s.rotate_placement_area(area, 90.0).unwrap();
        s.turn_placement_area(area).unwrap();
        assert!(
            s.generate_mounting_surfaces(item).is_err(),
            "not a door-type item"
        );
        assert_eq!(s.add_base_point(item, "Start", false).unwrap(), None);
        let w = s.add_base_point(item, "Start", false).unwrap();
        assert!(w.unwrap().contains("already has a base point"));
        assert_eq!(s.add_base_point(item, "Start", true).unwrap(), None);
        // Aids: hidden until toggled, then drawn in their colours.
        s.sync_view3d();
        let plain = s.view3d.scene.meshes.len();
        s.view3d.show_aids = true;
        s.sync_view3d();
        let colours: Vec<[f32; 4]> = s.view3d.scene.meshes[plain..]
            .iter()
            .map(|m| m.color)
            .collect();
        assert!(colours.contains(&Kind::BasePoint.color()));
        assert!(colours.contains(&Kind::PlacementArea.color()));
        assert_eq!(colours.len(), 3, "an area and two base points");
        s.delete_logic_element(area).unwrap();
        s.sync_view3d();
        assert_eq!(s.view3d.scene.meshes.len(), plain + 2);
    }
}
