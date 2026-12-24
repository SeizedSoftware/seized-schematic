//! Enclosures, mounting panels, rails and ducts in the application (T8.5; spec P3D-013…016):
//! placed from the layout space navigator with typed dimensions and points.

use seized_core::mechanics3d::{self as m3, EnclosureType, LengthHandle, LengthKind};
use seized_core::object::ObjectId;
use seized_core::outline::Outline;
use seized_core::profile3d::Profile;
use seized_geom::model3d::Rigid;

use crate::state::AppState;

/// The options for placing mechanical items.
#[derive(Debug, Clone)]
pub struct MechanicsUi {
    /// Width, depth, height of an enclosure (mm).
    pub enclosure: (f64, f64, f64),
    pub component_type: bool,
    /// Width, height, depth of a free mounting panel (mm).
    pub panel: (f64, f64, f64),
    /// Profile width and height of each kind of length-variable item (mm).
    profiles: [(f64, f64); LengthKind::ALL.len()],
    /// The extrusion outline user-defined rails and wiring combs are drawn from (MD-054,
    /// MD-057), with its file's name; none for a box of the profile's size.
    outlines: [Option<(String, Outline)>; LengthKind::ALL.len()],
    /// Where a length-variable item hangs on its start and end point.
    pub length_handle: LengthHandle,
}

impl MechanicsUi {
    pub fn enclosure_type(&self) -> EnclosureType {
        if self.component_type {
            EnclosureType::Component
        } else {
            EnclosureType::Body
        }
    }

    fn index(kind: LengthKind) -> usize {
        LengthKind::ALL.iter().position(|k| *k == kind).unwrap_or(0)
    }

    pub fn profile_of(&self, kind: LengthKind) -> (f64, f64) {
        self.profiles[Self::index(kind)]
    }

    pub fn set_profile(&mut self, kind: LengthKind, profile: (f64, f64)) {
        self.profiles[Self::index(kind)] = profile;
    }

    /// Whether items of `kind` can be drawn from an outline.
    pub fn takes_outline(kind: LengthKind) -> bool {
        matches!(kind, LengthKind::UserRail | LengthKind::WiringComb)
    }

    pub fn outline_of(&self, kind: LengthKind) -> Option<&(String, Outline)> {
        self.outlines[Self::index(kind)].as_ref()
    }

    /// Draws items of `kind` from `outline`; the profile's size becomes the outline's.
    pub fn set_outline(
        &mut self,
        kind: LengthKind,
        outline: Option<(String, Outline)>,
    ) -> Result<(), String> {
        if let Some((_, o)) = &outline {
            self.set_profile(kind, Profile::new(o)?.size());
        }
        self.outlines[Self::index(kind)] = outline;
        Ok(())
    }

    /// Where the low edge of an item of `kind` lies across the line it is placed on.
    pub fn low_edge(&self, kind: LengthKind) -> f64 {
        let width = self.profile_of(kind).0;
        let origin = self
            .outline_of(kind)
            .and_then(|(_, o)| Some(Profile::new(o).ok()?.origin_across()));
        match self.length_handle {
            LengthHandle::Center => -origin.unwrap_or(width / 2.0),
            LengthHandle::Top => -width,
            LengthHandle::Bottom => 0.0,
        }
    }
}

impl Default for MechanicsUi {
    fn default() -> Self {
        const RAIL: (f64, f64) = (35.0, 7.5);
        MechanicsUi {
            enclosure: (800.0, 300.0, 1000.0),
            component_type: true,
            panel: (600.0, 800.0, 3.0),
            profiles: LengthKind::ALL.map(|k| match k {
                LengthKind::WireDuct => (40.0, 60.0),
                LengthKind::CRail => (30.0, 15.0),
                _ => RAIL,
            }),
            outlines: Default::default(),
            length_handle: LengthHandle::Center,
        }
    }
}

/// Upright at `at` in the layout space.
impl AppState {
    /// Enclosure (P3D-014) in layout space `space` at its origin.
    #[cfg(test)]
    pub fn place_enclosure(
        &mut self,
        space: ObjectId,
        size: (f64, f64, f64),
        kind: EnclosureType,
    ) -> Result<ObjectId, String> {
        self.place_enclosure_at(space, &Rigid::IDENTITY, size, kind)
    }

    /// Enclosure (P3D-014) below `parent`, a layout space or an item, its base's front left
    /// at `t` there.
    pub fn place_enclosure_at(
        &mut self,
        parent: ObjectId,
        t: &Rigid,
        size: (f64, f64, f64),
        kind: EnclosureType,
    ) -> Result<ObjectId, String> {
        self.place_built("Enclosure", |doc, store| {
            m3::enclosure(doc, parent, t, size, kind, store).map(|(id, _, c)| (id, c))
        })
    }

    /// Free mounting panel (P3D-015) in layout space `space` at its origin.
    #[cfg(test)]
    pub fn place_free_panel(
        &mut self,
        space: ObjectId,
        size: (f64, f64, f64),
    ) -> Result<ObjectId, String> {
        self.place_free_panel_at(space, &Rigid::IDENTITY, size)
    }

    /// Free mounting panel (P3D-015) below `parent`, a layout space or an item, its lower
    /// left at `t` there.
    pub fn place_free_panel_at(
        &mut self,
        parent: ObjectId,
        t: &Rigid,
        size: (f64, f64, f64),
    ) -> Result<ObjectId, String> {
        self.place_built("Free mounting panel", |doc, store| {
            m3::mounting_panel(doc, &[], parent, t, size, store)
        })
    }

    /// A length-variable item (P3D-016) on mounting surface `surface` by two points: a
    /// user-defined rail or wiring comb from the outline chosen for its kind, a wiring comb
    /// with its cut-out (MD-057).
    pub fn place_length_item(
        &mut self,
        surface: ObjectId,
        kind: LengthKind,
        profile: (f64, f64),
        points: ((f64, f64), (f64, f64)),
    ) -> Result<ObjectId, String> {
        let handle = self.logic_ui.mechanics.length_handle;
        let outline = self
            .logic_ui
            .mechanics
            .outline_of(kind)
            .map(|(_, o)| o.clone());
        self.place_built(kind.label(), |doc, store| {
            let s = doc
                .get(surface)
                .ok_or("the mounting surface no longer exists")?;
            let outline = outline.as_ref();
            match outline {
                _ if kind == LengthKind::WiringComb => seized_core::routing_aids3d::wiring_comb(
                    doc, s, profile, outline, points, handle, store,
                ),
                Some(o) => m3::outlined_item(s, kind, o, points, handle, store),
                None => m3::length_item(s, kind, profile, points, handle, store),
            }
        })
    }

    /// Resizes free mounting panel `panel` (DEV-058); a panel with a part keeps its size.
    pub fn resize_panel(&mut self, panel: ObjectId, size: (f64, f64, f64)) -> Result<(), String> {
        let changes = self.with_store(|doc, store| m3::resize_panel(doc, panel, size, store))?;
        // The size properties are read-only to editing: only this command writes them.
        self.commit_sizes_3d("Resize mounting panel", changes)
    }

    /// Adopt length (P3D-016): a parallel copy of length-variable item `item`.
    pub fn adopt_length(&mut self, item: ObjectId, offset: f64) -> Result<ObjectId, String> {
        self.place_built("Adopt length", |doc, store| {
            let o = doc.get(item).ok_or("the item no longer exists")?;
            m3::adopt_length(o, offset, store)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::command::Change;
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
