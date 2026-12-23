//! Collision checking in the application (T8.12, ADR-0123; spec P3D-037, P3D-038, P3D-041,
//! P3D-042): placing and editing commands refused where items would overlap, the colliding
//! pair coloured; updating part placements and exchanging mounting surfaces.

use seized_core::collision3d as c3;
use seized_core::command::Change;
use seized_core::object::{Document, Object, ObjectId};
use seized_geom::view3d::Vec3;

use crate::state::AppState;

impl AppState {
    /// The local bounds of item `o` (ADR-0123): its loaded model's, else its stored
    /// dimensions'.
    fn item_bounds(&self, doc: &Document, o: &Object) -> Option<(Vec3, Vec3)> {
        self.models3d
            .get(o.text(seized_core::placement3d::MODEL_KEY))
            .and_then(|m| m.bounds())
            .or_else(|| c3::stored_bounds(doc, o))
    }

    /// Refuses `changes` when they would make items collide and collision checking is on
    /// (P3D-037): the pair is kept for colouring and named in the error.
    pub(crate) fn refuse_collisions(&mut self, changes: &[Change]) -> Result<(), String> {
        self.view3d.collisions.clear();
        if !self.settings.bool(c3::CHECK_SETTING) {
            return Ok(());
        }
        let s = &self.project.as_ref().ok_or("no project is open")?.session;
        let bounds = |o: &Object| self.item_bounds(&s.doc, o);
        let pairs = c3::check_changes(&s.doc, changes, &bounds, self.view3d.clearances);
        let Some(text) = c3::refusal(s, &pairs) else {
            return Ok(());
        };
        let ids: Vec<ObjectId> = pairs.iter().flat_map(|(a, b)| [*a, *b]).collect();
        self.view3d.collisions = ids;
        Err(text)
    }

    /// A locked area (P3D-020) on mounting surface `surface` between corners `a` and `b`.
    pub fn locked_area_3d(
        &mut self,
        surface: ObjectId,
        a: (f64, f64),
        b: (f64, f64),
    ) -> Result<ObjectId, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let s = doc
            .get(surface)
            .ok_or("the mounting surface no longer exists")?;
        let o = c3::locked_area(
            s,
            a.0.min(b.0),
            a.1.min(b.1),
            (a.0 - b.0).abs(),
            (a.1 - b.1).abs(),
        )?;
        let id = o.id;
        let label = self.i18n.tr("Locked area").to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit(&label, vec![Change::Insert(o)])
            .map_err(|e| e.to_string())?;
        Ok(id)
    }

    /// Update part placement (P3D-041).
    pub fn update_part_placement(&mut self, id: ObjectId) -> Result<(), String> {
        let project = self
            .project
            .as_ref()
            .ok_or("no project is open")?
            .path
            .clone();
        let mut stored = Vec::new();
        let mut store = |m: &seized_geom::model3d::Model| -> Result<String, String> {
            let hash = seized_store::models::store(&project, m)?;
            stored.push((hash.clone(), m.clone()));
            Ok(hash)
        };
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = c3::update_placement(doc, id, &mut store)?;
        for (h, m) in stored {
            self.models3d.insert(h, std::sync::Arc::new(m));
        }
        let label = self.i18n.tr("Update part placement").to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit_system(&label, changes)
            .map_err(|e| e.to_string())
    }

    /// Exchange mounting surface (P3D-042).
    pub fn exchange_surfaces(&mut self, a: ObjectId, b: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = c3::exchange_surfaces(doc, a, b)?;
        let label = self.i18n.tr("Exchange mounting surface").to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit(&label, changes)
            .map_err(|e| e.to_string())
    }

    /// Renumber legend items (P3D-043) of the open layout space.
    pub fn renumber_legend(&mut self, start: i64, step: i64) -> Result<(), String> {
        let space = self.view3d.layout_space.ok_or("Open a layout space")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = c3::renumber_legend(doc, space, start, step);
        let label = self.i18n.tr("Renumber legend items").to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit(&label, changes)
            .map_err(|e| e.to_string())
    }
}

/// The colour of colliding items (P3D-037).
pub const COLLISION_COLOR: [f32; 4] = [0.9, 0.1, 0.1, 1.0];

#[cfg(test)]
mod tests {
    use seized_core::mechanics3d::LengthKind;

    #[test]
    fn a_rail_through_a_device_is_refused_and_both_are_coloured() {
        // P3D-037 AC through the application.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, _, _) = crate::routing3d_ui::routing_tests::wired(tmp.path());
        let space = s.view3d.layout_space.unwrap();
        let doc = &s.session().unwrap().doc;
        let surface = crate::devices3d_ui::surfaces(doc, space)[0].0;
        // The first device stands at x 100…140, y 600…680.
        let e = s
            .place_length_item(
                surface,
                LengthKind::MountingRail,
                (35.0, 7.5),
                ((0.0, 640.0), (500.0, 640.0)),
            )
            .unwrap_err();
        assert!(e.contains("collides with"), "{e}");
        assert_eq!(s.view3d.collisions.len(), 2);
        s.sync_view3d();
        // The rail was refused, so only the device it would have hit is drawn coloured.
        assert_eq!(
            s.view3d
                .scene
                .models
                .iter()
                .filter(|m| m.color == super::COLLISION_COLOR)
                .count(),
            1
        );
        // Clear of it: placed.
        s.place_length_item(
            surface,
            LengthKind::MountingRail,
            (35.0, 7.5),
            ((0.0, 300.0), (500.0, 300.0)),
        )
        .unwrap();
        assert!(s.view3d.collisions.is_empty());
        let _ = tmp;
    }

    #[test]
    fn a_device_placed_partly_in_a_locked_area_is_refused() {
        // P3D-020 AC through the application.
        use seized_core::mechanics3d::DistanceReference;
        use seized_core::object::Object;
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, _, _) = crate::routing3d_ui::routing_tests::wired(tmp.path());
        let space = s.view3d.layout_space.unwrap();
        let doc = &s.session().unwrap().doc;
        let surface = crate::devices3d_ui::surfaces(doc, space)[0].0;
        // Corners in either order.
        s.locked_area_3d(surface, (300.0, 300.0), (200.0, 200.0))
            .unwrap();
        let root = s.project.as_ref().unwrap().root;
        let mut f = Object::new(seized_core::function::CLASS);
        f.parent = Some(root);
        let k3 = f.id;
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit_system("f", vec![seized_core::command::Change::Insert(f)])
            .unwrap();
        let place = |s: &mut crate::state::AppState, at| {
            s.place_devices_3d(
                surface,
                &[k3],
                at,
                (0.0, DistanceReference::Edges),
                (40.0, 80.0, 60.0),
            )
        };
        // 180…220 overlaps the area's left edge at 200.
        let e = place(&mut s, (180.0, 250.0)).unwrap_err();
        assert!(e.contains("locked area"), "{e}");
        // Touching it is allowed.
        place(&mut s, (160.0, 250.0)).unwrap();
        let _ = tmp;
    }
}
