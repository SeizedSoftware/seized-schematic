//! Editing 3D objects in the application (T8.11; spec P3D-022…025, P3D-036, P3D-039,
//! P3D-040): the navigator's duplicate, rotate, change length, group, line up, fit,
//! auxiliary line and measure commands with typed values.

use std::sync::Arc;

use seized_core::command::Change;
use seized_core::edit3d as e3;
use seized_core::logic3d::{self as lg, Kind};
use seized_core::mechanics3d as m3;
use seized_core::object::ObjectId;
use seized_core::placement3d as p3;
use seized_geom::model3d::Model;
use seized_geom::view3d::{Vec3, v3};

use crate::state::AppState;

/// The navigator's inputs for editing (T8.11).
#[derive(Debug, Clone)]
pub struct EditUi {
    pub total: u32,
    pub spacing: (f64, f64, f64),
    pub axis_from: (f64, f64, f64),
    pub axis_to: (f64, f64, f64),
    pub angle: f64,
    pub length_delta: f64,
    pub point: (f64, f64, f64),
    pub point2: (f64, f64, f64),
    pub ignore_z: bool,
}

impl Default for EditUi {
    fn default() -> Self {
        EditUi {
            total: 2,
            spacing: (0.0, 100.0, 0.0),
            axis_from: (0.0, 0.0, 0.0),
            axis_to: (0.0, 0.0, 100.0),
            angle: 90.0,
            length_delta: -50.0,
            point: (0.0, 0.0, 0.0),
            point2: (100.0, 0.0, 0.0),
            ignore_z: true,
        }
    }
}

pub fn v((x, y, z): (f64, f64, f64)) -> Vec3 {
    v3(x, y, z)
}

impl AppState {
    /// Attach (P3D-005): item `id` below `target` in a macro project, where it is.
    pub fn attach_3d(&mut self, id: ObjectId, target: ObjectId) -> Result<(), String> {
        let macro_project = seized_core::macro_box::is_macro_project(&self.settings);
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = e3::attach(doc, id, target, macro_project)?;
        let label = self.i18n.tr("Attach to selection").to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit(&label, changes)
            .map_err(|e| e.to_string())
    }

    /// Output in mounting list (P3D-046) of placement `id`.
    pub fn flag_mounting_list(&mut self, id: ObjectId, on: bool) -> Result<(), String> {
        let label = self.i18n.tr("Output in mounting list").to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit(
                &label,
                vec![seized_core::command::Change::set(
                    id,
                    seized_core::mounting_list::OUTPUT_KEY,
                    seized_core::value::Value::Bool(on),
                )],
            )
            .map_err(|e| e.to_string())
    }

    fn commit_edit(
        &mut self,
        label: &str,
        changes: Vec<Change>,
        system: bool,
    ) -> Result<(), String> {
        // P3D-037: refused where items would overlap.
        self.refuse_collisions(&changes)?;
        let label = self.i18n.tr(label).to_string();
        let s = &mut self.project.as_mut().ok_or("no project is open")?.session;
        if system {
            s.commit_system(&label, changes)
        } else {
            s.commit(&label, changes)
        }
        .map_err(|e| e.to_string())
    }

    /// Runs `f` with a store writing to the project's model folder.
    fn with_store<T>(
        &mut self,
        f: impl FnOnce(&seized_core::object::Document, &mut m3::Store<'_>) -> Result<T, String>,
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
        let out = f(doc, &mut store)?;
        for (h, m) in stored {
            self.models3d.insert(h, Arc::new(m));
        }
        Ok(out)
    }

    /// Duplicate (P3D-022).
    pub fn duplicate_3d(&mut self, id: ObjectId, total: u32, spacing: Vec3) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let c = e3::duplicate(doc, id, total, spacing)?;
        self.commit_edit("Duplicate", c, false)
    }

    /// Rotate around axis (P3D-025).
    pub fn rotate_3d(
        &mut self,
        id: ObjectId,
        a: Vec3,
        b: Vec3,
        degrees: f64,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let c = e3::rotate(doc, id, a, b, degrees)?;
        self.commit_edit("Rotate around axis", c, false)
    }

    /// Change length (P3D-024): by `delta`, negative shortening.
    pub fn change_length_3d(&mut self, id: ObjectId, delta: f64) -> Result<(), String> {
        let c = self.with_store(|doc, store| {
            let o = doc.get(id).ok_or("the item no longer exists")?;
            let now = match o.get(m3::LENGTH_KEY) {
                Some(seized_core::value::Value::Dec(x)) => *x,
                _ => return Err("Select a length-variable item".to_string()),
            };
            m3::set_length(doc, id, now + delta, store)
        })?;
        // The length is written by this command only (read-only to editing).
        self.commit_edit("Change length", c, true)
    }

    /// Fit (P3D-024): the selected items to `edge`.
    pub fn fit_3d(&mut self, ids: &[ObjectId], edge: Vec3) -> Result<(), String> {
        let c = self.with_store(|doc, store| e3::fit(doc, ids, edge, store))?;
        self.commit_edit("Fit", c, true)
    }

    /// Group (P3D-023) the selected items.
    pub fn group_3d(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let c = e3::group(ids)?;
        self.commit_edit("Group", c, false)
    }

    /// Ungroup (P3D-023) item `id`'s group.
    pub fn ungroup_3d(&mut self, id: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = doc.get(id).ok_or("the item no longer exists")?;
        let c = e3::ungroup(doc, o);
        self.commit_edit("Ungroup", c, false)
    }

    /// Line up (P3D-036): the selected items leftward along X without gaps, sized by their
    /// placement areas.
    pub fn line_up_3d(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let sizes: Vec<f64> = ids
            .iter()
            .map(|id| {
                lg::of_item(doc, *id)
                    .into_iter()
                    .find(|o| lg::kind(o) == Some(Kind::PlacementArea))
                    .and_then(|a| match a.get(lg::WIDTH_KEY) {
                        Some(seized_core::value::Value::Dec(w)) => Some(*w),
                        _ => None,
                    })
                    .unwrap_or(0.0)
            })
            .collect();
        let c = e3::line_up(doc, ids, &sizes, v3(1.0, 0.0, 0.0))?;
        self.commit_edit("Line up", c, false)
    }

    /// Auxiliary line (P3D-039) in the open layout space.
    pub fn auxiliary_line_3d(&mut self, a: Vec3, b: Vec3) -> Result<(), String> {
        let space = self.view3d.layout_space.ok_or("Open a layout space")?;
        self.commit_edit(
            "Auxiliary line",
            vec![Change::Insert(e3::auxiliary_line(space, a, b))],
            false,
        )
    }

    /// Measure (P3D-040): the result in the status line.
    pub fn measure_3d(&mut self, a: Vec3, b: Vec3, ignore_z: bool) -> e3::Measure {
        let m = e3::measure(a, b, ignore_z);
        self.status = format!(
            "{} {:.1} mm (dx {:.1}, dy {:.1}, dz {:.1})",
            self.i18n.tr("Distance"),
            m.distance,
            m.dx,
            m.dy,
            m.dz
        );
        m
    }
}

/// The ids the selection stands for, groups expanded (P3D-023).
pub fn with_groups(doc: &seized_core::object::Document, ids: &[ObjectId]) -> Vec<ObjectId> {
    let mut out: Vec<ObjectId> = Vec::new();
    for id in ids {
        if let Some(o) = doc.get(*id).filter(|o| p3::is_item(o)) {
            for m in e3::group_members(doc, o) {
                if !out.contains(&m) {
                    out.push(m);
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    #[test]
    fn a_rail_is_duplicated_shortened_and_measured_through_the_app() {
        // P3D-022, P3D-024, P3D-040 through the application.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let space = s.new_layout_space().unwrap();
        s.place_free_panel(space, (600.0, 800.0, 3.0)).unwrap();
        let doc = &s.session().unwrap().doc;
        let surface = crate::devices3d_ui::surfaces(doc, space)[0].0;
        let rail = s
            .place_length_item(
                surface,
                m3::LengthKind::MountingRail,
                (35.0, 7.5),
                ((0.0, 100.0), (400.0, 100.0)),
            )
            .unwrap();
        s.duplicate_3d(rail, 3, v3(0.0, 100.0, 0.0)).unwrap();
        s.change_length_3d(rail, -50.0).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            doc.get(rail).unwrap().get(m3::LENGTH_KEY),
            Some(&seized_core::value::Value::Dec(350.0))
        );
        let rails = p3::items_in(doc, space)
            .into_iter()
            .filter(|o| m3::length_kind(o).is_some())
            .count();
        assert_eq!(rails, 3);
        let m = s.measure_3d(v3(0.0, 0.0, 0.0), v3(30.0, 40.0, 5.0), true);
        assert!((m.distance - 50.0).abs() < 1e-9);
        assert!(s.status.contains("50.0"));
        s.auxiliary_line_3d(v3(0.0, 0.0, 0.0), v3(100.0, 0.0, 0.0))
            .unwrap();
    }

    #[test]
    fn a_panel_is_attached_in_a_macro_project_and_flagged_for_a_mounting_list() {
        // P3D-005 and P3D-046 through the application.
        use seized_core::mechanics3d::EnclosureType;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let space = s.new_layout_space().unwrap();
        let enc = s
            .place_enclosure(space, (800.0, 300.0, 1000.0), EnclosureType::Component)
            .unwrap();
        let other = s.new_layout_space().unwrap();
        let free = s.place_free_panel(other, (600.0, 800.0, 3.0)).unwrap();
        let doc = &s.session().unwrap().doc;
        let door = p3::items_in(doc, space)
            .into_iter()
            .find(|o| o.text(seized_core::function::DEFINITION_KEY) == m3::DOOR_DEFINITION)
            .unwrap()
            .id;
        let body = p3::items_in(doc, space)
            .into_iter()
            .find(|o| o.text(seized_core::function::DEFINITION_KEY) == m3::BODY_DEFINITION)
            .unwrap()
            .id;
        // A schematic project keeps its structure.
        let e = s.attach_3d(door, body).unwrap_err();
        assert!(e.contains("macro projects"), "{e}");
        s.set_setting(
            seized_core::macro_box::PROJECT_TYPE_SETTING,
            seized_core::value::Value::Text(seized_core::macro_box::MACRO_PROJECT.into()),
        )
        .unwrap();
        s.attach_3d(door, body).unwrap();
        assert_eq!(
            s.session().unwrap().doc.get(door).unwrap().parent,
            Some(body)
        );
        // Items stay in their layout space.
        assert!(s.attach_3d(free, body).is_err());
        s.flag_mounting_list(enc, true).unwrap();
        assert!(seized_core::mounting_list::flagged(
            s.session().unwrap().doc.get(enc).unwrap()
        ));
    }
}
