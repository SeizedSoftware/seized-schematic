//! Enclosures, mounting panels, rails and ducts in the application (T8.5; spec P3D-013…016):
//! placed from the layout space navigator with typed dimensions and points.

use std::sync::Arc;

use seized_core::command::Change;
use seized_core::mechanics3d::{self as m3, EnclosureType, LengthHandle, LengthKind};
use seized_core::object::{Document, ObjectId};
use seized_geom::model3d::{Model, Rigid};

use crate::state::AppState;

/// The navigator's inputs for placing mechanical items.
#[derive(Debug, Clone)]
pub struct MechanicsUi {
    /// Width, depth, height of an enclosure (mm).
    pub enclosure: (f64, f64, f64),
    pub component_type: bool,
    /// Width, height, depth of a free mounting panel (mm).
    pub panel: (f64, f64, f64),
    pub length_kind: usize,
    /// Profile width and height of a length-variable item (mm).
    pub profile: (f64, f64),
    pub start: (f64, f64),
    pub end: (f64, f64),
    pub adopt_offset: f64,
}

impl Default for MechanicsUi {
    fn default() -> Self {
        MechanicsUi {
            enclosure: (800.0, 300.0, 1000.0),
            component_type: true,
            panel: (600.0, 800.0, 3.0),
            length_kind: 0,
            profile: (35.0, 7.5),
            start: (0.0, 50.0),
            end: (500.0, 50.0),
            adopt_offset: -100.0,
        }
    }
}

/// The length-variable kinds offered, in order.
pub const LENGTH_KINDS: [LengthKind; 5] = LengthKind::ALL;

type Built = (ObjectId, Vec<Change>);

impl AppState {
    /// Builds mechanical items with `build`, storing their models, and commits them as
    /// `label`.
    pub(crate) fn place_mechanics(
        &mut self,
        label: &str,
        build: impl FnOnce(&Document, &mut m3::Store<'_>) -> Result<Built, String>,
    ) -> Result<ObjectId, String> {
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
        let (id, changes) = build(doc, &mut store)?;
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
        Ok(id)
    }

    /// Enclosure (P3D-014) in layout space `space` at its origin.
    pub fn place_enclosure(
        &mut self,
        space: ObjectId,
        size: (f64, f64, f64),
        kind: EnclosureType,
    ) -> Result<ObjectId, String> {
        self.place_mechanics("Enclosure", |doc, store| {
            m3::enclosure(doc, space, &Rigid::IDENTITY, size, kind, store).map(|(id, _, c)| (id, c))
        })
    }

    /// Free mounting panel (P3D-015) in layout space `space` at its origin.
    pub fn place_free_panel(
        &mut self,
        space: ObjectId,
        size: (f64, f64, f64),
    ) -> Result<ObjectId, String> {
        self.place_mechanics("Free mounting panel", |doc, store| {
            m3::mounting_panel(doc, &[], space, &Rigid::IDENTITY, size, store)
        })
    }

    /// A length-variable item (P3D-016) on mounting surface `surface` by two points.
    pub fn place_length_item(
        &mut self,
        surface: ObjectId,
        kind: LengthKind,
        profile: (f64, f64),
        points: ((f64, f64), (f64, f64)),
    ) -> Result<ObjectId, String> {
        self.place_mechanics(kind.label(), |doc, store| {
            let s = doc
                .get(surface)
                .ok_or("the mounting surface no longer exists")?;
            m3::length_item(s, kind, profile, points, LengthHandle::Center, store)
        })
    }

    /// Resizes free mounting panel `panel` (DEV-058); a panel with a part keeps its size.
    pub fn resize_panel(&mut self, panel: ObjectId, size: (f64, f64, f64)) -> Result<(), String> {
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
        let changes = m3::resize_panel(doc, panel, size, &mut store)?;
        for (hash, m) in stored {
            self.models3d.insert(hash, Arc::new(m));
        }
        let label = self.i18n.tr("Resize mounting panel").to_string();
        // The size properties are read-only to editing: only this command writes them.
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit_system(&label, changes)
            .map_err(|e| e.to_string())
    }

    /// Adopt length (P3D-016): a parallel copy of length-variable item `item`.
    pub fn adopt_length(&mut self, item: ObjectId, offset: f64) -> Result<ObjectId, String> {
        self.place_mechanics("Adopt length", |doc, store| {
            let o = doc.get(item).ok_or("the item no longer exists")?;
            m3::adopt_length(o, offset, store)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::logic3d as lg;
    use seized_core::placement3d as p3;

    #[test]
    fn an_enclosure_with_a_rail_and_a_free_panel_through_the_app() {
        // P3D-014, P3D-015, P3D-016 through the application: models stored and drawn.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let space = s.new_layout_space().unwrap();
        let enc = s
            .place_enclosure(space, (800.0, 300.0, 1000.0), EnclosureType::Component)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let panel = p3::items_in(doc, space)
            .into_iter()
            .find(|o| o.text(p3::NAME_KEY) == "Mounting panel")
            .unwrap()
            .id;
        let surface = lg::of_item(doc, panel)
            .into_iter()
            .find(|o| lg::kind(o) == Some(lg::Kind::MountingSurface))
            .unwrap()
            .id;
        let rail = s
            .place_length_item(
                surface,
                LengthKind::MountingRail,
                (35.0, 7.5),
                ((0.0, 100.0), (500.0, 100.0)),
            )
            .unwrap();
        let second = s.adopt_length(rail, -100.0).unwrap();
        // In a layout space of its own: at the origin it would lie inside the enclosure.
        let other = s.new_layout_space().unwrap();
        let free = s.place_free_panel(other, (600.0, 800.0, 3.0)).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(doc.get(free).unwrap().text(m3::GROUPING_KEY), "MP2");
        assert_eq!(m3::groupings(doc, doc.get(second).unwrap()), ["MP1", "S1"]);
        assert_eq!(doc.get(enc).unwrap().text(m3::GROUPING_KEY), "S1");
        s.open_layout_space(space).unwrap();
        s.sync_view3d();
        // Body, door, panel, two rails.
        assert_eq!(s.view3d.scene.models.len(), 5);
        s.open_layout_space(other).unwrap();
        s.sync_view3d();
        assert_eq!(s.view3d.scene.models.len(), 1, "the free panel");
        // DEV-058: the free panel resizes; fully transparent, it is not drawn.
        s.resize_panel(free, (400.0, 500.0, 2.0)).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            m3::panel_size(doc.get(free).unwrap()),
            Some((400.0, 500.0, 2.0))
        );
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit(
                "t",
                vec![Change::set(
                    free,
                    m3::TRANSPARENCY_KEY,
                    seized_core::value::Value::Int(100),
                )],
            )
            .unwrap();
        s.sync_view3d();
        assert_eq!(s.view3d.scene.models.len(), 0);
    }
}
