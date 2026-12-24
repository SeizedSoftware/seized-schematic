//! Enclosures, mounting panels, rails and ducts in the application (T8.5; spec P3D-013…016):
//! placed from the layout space navigator with typed dimensions and points.

use std::path::PathBuf;

use seized_core::command::Change;
use seized_core::mechanics3d::{self as m3, EnclosureType, LengthHandle, LengthKind};
use seized_core::object::{Document, ObjectId};
use seized_core::outline::{self, Comb};
use seized_geom::model3d::Rigid;
use seized_store::outline_file;

use crate::i18n::I18n;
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
    /// The outline of the wiring combs placed next, with their cut-out (MD-057).
    comb_outline: Option<PathBuf>,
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
            comb_outline: None,
            length_handle: LengthHandle::Center,
        }
    }
}

/// The outline of the wiring combs placed next, among the options of the command: with one,
/// comb and cut-out have its measures.
pub(crate) fn comb_options(state: &mut AppState, ui: &mut egui::Ui, i: &I18n) {
    let name = |p: &PathBuf| {
        let stem = p.file_stem().unwrap_or_default();
        stem.to_string_lossy().into_owned()
    };
    let none = i.tr("None");
    let now = state.logic_ui.mechanics.comb_outline.clone();
    let mut chosen = None;
    egui::ComboBox::from_label(i.tr("Outline"))
        .selected_text(now.as_ref().map_or(none.to_string(), name))
        .show_ui(ui, |ui| {
            if ui.selectable_label(now.is_none(), none).clicked() {
                chosen = Some(None);
            }
            for p in state.comb_outlines() {
                let on = now.as_ref() == Some(&p);
                if ui.selectable_label(on, name(&p)).clicked() {
                    chosen = Some(Some(p));
                }
            }
        });
    if let Some(path) = chosen {
        state.choose_comb_outline(path);
    }
}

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

    /// A length-variable item (P3D-016) on mounting surface `surface` by two points.
    pub fn place_length_item(
        &mut self,
        surface: ObjectId,
        kind: LengthKind,
        profile: (f64, f64),
        points: ((f64, f64), (f64, f64)),
    ) -> Result<ObjectId, String> {
        let handle = self.logic_ui.mechanics.length_handle;
        let comb = self
            .comb_outline()
            .filter(|_| kind == LengthKind::WiringComb);
        self.place_combs(kind.label(), |doc, store| {
            let s = doc
                .get(surface)
                .ok_or("the mounting surface no longer exists")?;
            match &comb {
                Some(comb) => m3::wiring_comb(s, comb, points, handle, store),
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
        self.place_combs("Adopt length", |doc, store| {
            let o = doc.get(item).ok_or("the item no longer exists")?;
            m3::adopt_length(doc, o, offset, store)
        })
    }

    /// [`Self::place_built`], a wiring comb's cut-out as a device of its own (RTE-011).
    fn place_combs(
        &mut self,
        label: &str,
        build: impl FnOnce(&Document, &mut m3::Store<'_>) -> Result<(ObjectId, Vec<Change>), String>,
    ) -> Result<ObjectId, String> {
        let c = self.completion();
        self.place_built(label, |doc, store| {
            let (id, mut changes) = build(doc, store)?;
            changes.extend(seized_core::routing_aids3d::tag_cutouts(doc, &changes, &c)?);
            Ok((id, changes))
        })
    }

    /// The comb that the outline chosen for wiring combs describes (MD-057).
    fn comb_outline(&self) -> Option<Comb> {
        let path = self.logic_ui.mechanics.comb_outline.as_ref()?;
        outline::comb(&outline_file::load(path).ok()?)
    }

    /// The outlines that describe a wiring comb.
    fn comb_outlines(&self) -> Vec<PathBuf> {
        let mut out = self.outline_files();
        out.retain(|p| outline_file::load(p).is_ok_and(|o| outline::comb(&o).is_some()));
        out
    }

    /// Takes outline `path` for the wiring combs placed next, with its size as their profile.
    fn choose_comb_outline(&mut self, path: Option<PathBuf>) {
        self.logic_ui.mechanics.comb_outline = path;
        if let Some(comb) = self.comb_outline() {
            let m = &mut self.logic_ui.mechanics;
            m.set_profile(LengthKind::WiringComb, comb.profile);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::logic3d as lg;
    use seized_core::placement3d as p3;

    #[test]
    fn a_comb_takes_its_cut_out_from_an_outline() {
        // RTE-011, MD-057: the outline chosen in the options gives both their measures.
        use seized_core::outline::{Element, Kind, Outline, PointKind, add_point};
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.macros_dir = tmp.path().join("macros");
        std::fs::create_dir_all(&s.macros_dir).unwrap();
        s.create_project(tmp.path(), "P").unwrap();
        let mut o = Outline::new(Kind::Extrusion);
        o.elements = vec![Element::Rectangle {
            corner: pt(0.0, 0.0),
            width: 30.0,
            height: 40.0,
        }];
        for (kind, x, y) in [
            (PointKind::WiringCombFront, 5.0, 40.0),
            (PointKind::WiringCombFront, 25.0, 40.0),
            (PointKind::WiringCombRear, 15.0, 0.0),
        ] {
            add_point(&mut o, kind, pt(x, y), None).unwrap();
        }
        let path = outline_file::path_of(&s.macros_dir, "Comb 30", Kind::Extrusion);
        outline_file::save(&path, &o, false).unwrap();
        assert_eq!(s.comb_outlines(), std::slice::from_ref(&path));
        s.choose_comb_outline(Some(path));
        let space = s.new_layout_space().unwrap();
        let panel = s.place_free_panel(space, (600.0, 800.0, 3.0)).unwrap();
        let surface = lg::of_item(&s.session().unwrap().doc, panel)
            .into_iter()
            .find(|o| o.text(lg::NAME_KEY) == "Front")
            .unwrap()
            .id;
        let profile = s.logic_ui.mechanics.profile_of(LengthKind::WiringComb);
        assert_eq!(profile, (30.0, 40.0));
        let points = ((50.0, 700.0), (250.0, 700.0));
        s.place_length_item(surface, LengthKind::WiringComb, profile, points)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let aids = seized_core::routing_aids3d::aids_in(doc, space);
        assert_eq!(aids.len(), 1);
        let cut = seized_core::routing_aids3d::Cuboid::of(aids[0]).unwrap();
        assert_eq!((cut.size.x, cut.size.y, cut.size.z), (200.0, 20.0, 40.0));
        let tag = seized_core::routing_aids3d::tag_of(doc, aids[0]);
        assert_eq!(tag, Some("U1"));
        let id = aids[0].id;
        s.delete_logic_element(id).unwrap();
    }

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
        let mut drawn = |percent| {
            let t = seized_core::value::Value::Int(percent);
            let c = vec![Change::set(free, m3::TRANSPARENCY_KEY, t)];
            s.commit_3d("t", c).unwrap();
            s.sync_view3d();
            let models = s.view3d.scene.models.iter();
            models.map(|m| m.color[3]).collect::<Vec<f32>>()
        };
        assert_eq!(drawn(0), [1.0]);
        assert_eq!(drawn(25), [0.75], "in part it shows through");
        assert_eq!(drawn(100), [0.0; 0]);
    }
}
