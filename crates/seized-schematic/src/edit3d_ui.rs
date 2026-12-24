//! Editing 3D objects in the application (T8.11; spec P3D-022…025, P3D-036, P3D-039,
//! P3D-040): move, duplicate, rotate, change length, group, line up, fit,
//! auxiliary line and measure commands.

use std::sync::Arc;

use seized_core::arrange3d as ar;
use seized_core::collision3d as c3;
use seized_core::command::Change;
use seized_core::copper as cu;
use seized_core::edit3d as e3;
use seized_core::logic3d as lg;
use seized_core::mechanics3d as m3;
use seized_core::object::{Document, ObjectId};
use seized_core::placement3d as p3;
use seized_geom::model3d::{Model, Rigid};
use seized_geom::view3d::{Vec3, v3};

use crate::pick3d_ui::Pick;
use crate::state::AppState;

/// The options of the editing commands (T8.11).
#[derive(Debug, Clone)]
pub struct EditUi {
    /// Duplicate: how many there are in all.
    pub total: u32,
    /// Rotate around axis: by how many degrees.
    pub angle: f64,
    /// Measure parallel to the mounting surface both elements share (P3D-040).
    pub on_surface: bool,
}

impl Default for EditUi {
    fn default() -> Self {
        EditUi {
            total: 2,
            angle: 90.0,
            on_surface: false,
        }
    }
}

/// What Duplicate copies and where to (P3D-022).
#[derive(Debug, Clone, PartialEq)]
pub struct Items3d {
    pub ids: Vec<ObjectId>,
    pub aids: Vec<ObjectId>,
    pub base: Vec3,
    pub target: ar::Target,
    pub total: u32,
}

impl AppState {
    /// Attach (P3D-005): items `ids` below `target`, an item or their layout space, in a macro
    /// project, where they are.
    pub fn attach_3d(&mut self, ids: &[ObjectId], target: ObjectId) -> Result<(), String> {
        let changes = self.attached_3d(ids, target)?;
        self.commit_3d("Attach to selection", changes)
    }

    /// The changes [`Self::attach_3d`] makes; an item below another of `ids` comes with that.
    pub(crate) fn attached_3d(
        &self,
        ids: &[ObjectId],
        target: ObjectId,
    ) -> Result<Vec<Change>, String> {
        let macro_project = self.is_macro_project();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut changes = Vec::new();
        for id in ar::roots(doc, ids) {
            changes.extend(e3::attach(doc, id, target, macro_project)?);
        }
        Ok(changes)
    }

    /// Create assembly (P3D-044): items `ids` below an assembly node, which is selected.
    pub fn create_assembly(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let name = self.i18n.tr("Assembly").to_string();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let (id, changes) =
            seized_core::assembly3d::create(doc, ids, &name, self.is_macro_project())?;
        self.commit_sizes_3d("Create assembly", changes)?;
        self.selection3d = vec![id];
        Ok(())
    }

    /// Break up assembly (P3D-044): the node goes, its items stay and are selected.
    pub fn break_up_assembly(&mut self, id: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let items = doc
            .children(id)
            .filter(|o| seized_core::placement3d::is_item(o));
        let items: Vec<ObjectId> = items.map(|o| o.id).collect();
        let changes = seized_core::assembly3d::break_up(doc, id)?;
        self.commit_3d("Break up assembly", changes)?;
        self.selection3d = items;
        Ok(())
    }

    /// Output in mounting list (P3D-046) of placement `id`.
    pub fn flag_mounting_list(&mut self, id: ObjectId, on: bool) -> Result<(), String> {
        self.commit_3d(
            "Output in mounting list",
            vec![Change::set(
                id,
                seized_core::mounting_list::OUTPUT_KEY,
                seized_core::value::Value::Bool(on),
            )],
        )
    }

    /// Commits changes to the 3D layout as `label`; nothing to change is no step to undo.
    pub(crate) fn commit_3d(
        &mut self,
        label: &str,
        mut changes: Vec<Change>,
    ) -> Result<(), String> {
        if changes.is_empty() {
            return Ok(());
        }
        // ADR-0307: also for the mouse and the dialogs, which run no command.
        self.need_module(seized_core::features::PANEL3D)?;
        // P3D-042: with the last placement put right, the entry that listed them goes.
        if let Some(s) = self.session() {
            changes.extend(seized_core::exchange3d::emptied(&s.doc, &changes));
        }
        let label = self.i18n.tr(label).to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit(&label, changes)
            .map_err(|e| e.to_string())
    }

    /// As [`Self::commit_3d`] for changes to properties only commands write: the sizes of
    /// length-variable items, panels and devices.
    pub(crate) fn commit_sizes_3d(
        &mut self,
        label: &str,
        changes: Vec<Change>,
    ) -> Result<(), String> {
        if changes.is_empty() {
            return Ok(());
        }
        self.need_module(seized_core::features::PANEL3D)?;
        let label = self.i18n.tr(label).to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit_system(&label, changes)
            .map_err(|e| e.to_string())
    }

    /// Runs `build` with a store writing to the project's model folder and keeps the models
    /// loaded.
    pub(crate) fn with_store<T>(
        &mut self,
        build: impl FnOnce(&Document, &mut m3::Store<'_>) -> Result<T, String>,
    ) -> Result<T, String> {
        let project = self.project_file()?;
        let mut stored: Vec<(String, Model)> = Vec::new();
        let mut store = |m: &Model| -> Result<String, String> {
            let hash = seized_store::models::store(&project, m)?;
            stored.push((hash.clone(), m.clone()));
            Ok(hash)
        };
        let doc = &self.session().ok_or("no project is open")?.doc;
        let out = build(doc, &mut store)?;
        for (h, m) in stored {
            self.models3d.insert(h, Arc::new(m));
        }
        Ok(out)
    }

    /// Builds items with `build` and commits them as `label`, refused where they would
    /// overlap others (P3D-037).
    pub(crate) fn place_built<T>(
        &mut self,
        label: &str,
        build: impl FnOnce(&Document, &mut m3::Store<'_>) -> Result<(T, Vec<Change>), String>,
    ) -> Result<T, String> {
        let (out, changes) = self.with_store(build)?;
        self.refuse_collisions(&changes)?;
        self.commit_3d(label, changes)?;
        Ok(out)
    }

    /// Move (P3D-022): items `ids` and aids `aids` picked up at `base` and put
    /// down at `target`.
    pub fn move_3d(
        &mut self,
        ids: &[ObjectId],
        aids: &[ObjectId],
        base: Vec3,
        target: ar::Target,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut c = ar::move_items(doc, ids, base, target)?;
        let by = e3::shift(target.from(doc, base)?);
        c.extend(e3::carry_aids(doc, aids, &by)?);
        c.extend(cu::moved(doc, ids));
        self.refuse_collisions(&c)?;
        self.commit_3d("Move", c)
    }

    /// Duplicate (P3D-022): `total` of items `ids` and aids `aids` in all, the first copy as a move from
    /// `base` to `target` puts it, each next one as much farther; numbered in the project's
    /// insertion mode, "with prompt" after asking.
    pub fn duplicate_3d(
        &mut self,
        ids: &[ObjectId],
        aids: &[ObjectId],
        base: Vec3,
        target: ar::Target,
        total: u32,
    ) -> Result<(), String> {
        self.duplicate(crate::element_edit::Copying::Items(Items3d {
            ids: ids.to_vec(),
            aids: aids.to_vec(),
            base,
            target,
            total,
        }))
    }

    /// The copies of [`Self::duplicate_3d`], once their insertion mode is known.
    pub(crate) fn copy_items_3d(&mut self, copy: &Items3d) -> Result<(), String> {
        let Items3d {
            ids,
            aids,
            base,
            target,
            total,
        } = copy;
        let (base, target, total) = (*base, *target, *total);
        let mode = self.copy_mode();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut c = ar::copy_items(doc, ids, base, target, total, mode)?;
        c.extend(e3::copy_aids(doc, aids, target.from(doc, base)?, total)?);
        if let Some(space) = self.view3d.layout_space {
            cu::duplicated(doc, space, ids, &mut c);
        }
        self.refuse_collisions(&c)?;
        self.commit_3d("Duplicate", c)
    }

    /// Rotate around axis (P3D-025): items `ids` and aids `aids` about the axis from `a` to `b`.
    pub fn rotate_3d(
        &mut self,
        ids: &[ObjectId],
        aids: &[ObjectId],
        a: Vec3,
        b: Vec3,
        degrees: f64,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut c = Vec::new();
        for id in ar::roots(doc, ids) {
            c.extend(e3::rotate(doc, id, a, b, degrees)?);
        }
        c.extend(e3::carry_aids(
            doc,
            aids,
            &e3::axis_rotation(a, b, degrees)?,
        )?);
        self.refuse_collisions(&c)?;
        self.commit_3d("Rotate around axis", c)
    }

    /// Change length (P3D-024): length-variable item `id` made `length` long at its start or
    /// its end.
    pub fn change_length_3d(
        &mut self,
        id: ObjectId,
        length: f64,
        at_start: bool,
    ) -> Result<(), String> {
        let c =
            self.with_store(|doc, store| e3::change_length(doc, id, length, at_start, store))?;
        self.refuse_collisions(&c)?;
        // The length is written by this command only (read-only to editing).
        self.commit_sizes_3d("Change length", c)
    }

    /// Fit (P3D-024): the selected items to `edge`.
    pub fn fit_3d(&mut self, ids: &[ObjectId], edge: Vec3) -> Result<(), String> {
        let c = self.with_store(|doc, store| e3::fit(doc, ids, edge, store))?;
        self.refuse_collisions(&c)?;
        self.commit_sizes_3d("Fit", c)
    }

    /// Group (P3D-023) the selected items.
    pub fn group_3d(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let c = e3::group(ids)?;
        self.refuse_collisions(&c)?;
        self.commit_3d("Group", c)
    }

    /// Ungroup (P3D-023) item `id`'s group.
    pub fn ungroup_3d(&mut self, id: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = doc.get(id).ok_or("the item no longer exists")?;
        let c = e3::ungroup(doc, o);
        self.refuse_collisions(&c)?;
        self.commit_3d("Ungroup", c)
    }

    /// Runs one of the commands arranging items on their surface (P3D-036); the drawn models
    /// give the sizes, with the mounting clearances when they count.
    fn arrange_3d(
        &mut self,
        label: &str,
        arrange: impl FnOnce(&Document, &ar::Bounds<'_>) -> Result<Vec<Change>, String>,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let clearances = self.view3d.clearances;
        let c = arrange(doc, &|o| {
            let b = self.item_bounds(doc, o)?;
            Some(if clearances {
                c3::with_clearance(doc, o, b)
            } else {
                b
            })
        })?;
        self.refuse_collisions(&c)?;
        self.commit_3d(label, c)
    }

    /// Line up (P3D-036): the selected items closed up without gaps towards `direction`.
    pub fn line_up_3d(
        &mut self,
        ids: &[ObjectId],
        direction: ar::PlacingMode,
    ) -> Result<(), String> {
        self.arrange_3d("Line up", |doc, b| {
            ar::line_up(doc, ids, b, direction, false)
        })
    }

    /// The rail, or the pole of a busbar system, that items `ids` stand on, and its left and
    /// its right end (P3D-036).
    pub(crate) fn rail_ends(&self, ids: &[ObjectId]) -> Option<[Vec3; 2]> {
        let doc = &self.session()?.doc;
        let rail = ar::carrier(doc, doc.get(*ids.first()?)?)?;
        let y = ar::centre_line(doc, rail)?;
        let w = lg::world(doc, rail);
        Some([0.0, ar::size_of(rail).0].map(|x| w.apply(v3(x, y, 0.0))))
    }

    /// Line up against a rail end (P3D-036): the selected items closed up at the end of their
    /// rail nearer to `at`.
    pub(crate) fn line_up_at_end(&mut self, ids: &[ObjectId], at: Vec3) -> Result<(), String> {
        let [left, right] = self
            .rail_ends(ids)
            .ok_or("Select items on a mounting rail or busbar")?;
        let direction = if (at - left).length() < (at - right).length() {
            ar::PlacingMode::RightToLeft
        } else {
            ar::PlacingMode::LeftToRight
        };
        self.arrange_3d("Line up", |doc, b| {
            ar::line_up(doc, ids, b, direction, true)
        })
    }

    /// Align (P3D-036): the selected items' centres on one line.
    pub fn align_3d(&mut self, ids: &[ObjectId], horizontal: bool) -> Result<(), String> {
        self.arrange_3d("Align", |doc, b| ar::align(doc, ids, b, horizontal))
    }

    /// Space (P3D-036): equal gaps between the selected items.
    pub fn distribute_3d(&mut self, ids: &[ObjectId], horizontal: bool) -> Result<(), String> {
        self.arrange_3d("Space evenly", |doc, b| {
            ar::distribute(doc, ids, b, horizontal)
        })
    }

    /// Align on grid (P3D-036): the selected items on the 3D grid.
    pub fn align_on_grid_3d(&mut self, ids: &[ObjectId], step: f64) -> Result<(), String> {
        self.arrange_3d("Align on grid", |doc, b| {
            ar::align_on_grid(doc, ids, b, step)
        })
    }

    /// Auxiliary line (P3D-039) in the open layout space.
    pub fn auxiliary_line_3d(&mut self, a: Vec3, b: Vec3) -> Result<(), String> {
        let space = self.view3d.layout_space.ok_or("Open a layout space")?;
        self.commit_3d(
            "Auxiliary line",
            vec![Change::Insert(e3::auxiliary_line(space, a, b))],
        )
    }

    /// Measure (P3D-040): the result is drawn and stands in a window and the status line.
    pub(crate) fn measure_3d(&mut self, a: Pick, b: Pick) {
        let (m, _) = self.measurement_3d(&a, &b);
        self.tools3d.measured = Some((a, b));
        self.status = format!(
            "{} {:.1} mm (dx {:.1}, dy {:.1}, dz {:.1})",
            self.i18n.tr("Distance"),
            m.distance(),
            m.by().x,
            m.by().y,
            m.by().z
        );
    }

    /// The measurement between two picks, and the frame of the mounting surface both share:
    /// it counts there while Parallel to mounting surface is on.
    pub(crate) fn measurement_3d(&self, a: &Pick, b: &Pick) -> (e3::Measure, Option<Rigid>) {
        let shared = self.session().and_then(|s| {
            let on = |p: &Pick| p.item.filter(|id| s.doc.get(*id).is_some());
            let surface = e3::common_surface(&s.doc, (on(a)?, a.at), (on(b)?, b.at))?;
            Some(lg::world(&s.doc, s.doc.get(surface)?))
        });
        let span = |p: &Pick| p.edge.unwrap_or((p.at, p.at));
        let frame = shared.as_ref().filter(|_| self.edit3d_ui.on_surface);
        (e3::measure(span(a), span(b), frame), shared)
    }
}

/// The ids the selection stands for, groups expanded (P3D-023).
pub fn with_groups(doc: &Document, ids: &[ObjectId]) -> Vec<ObjectId> {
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
    use crate::element_edit::Copying;

    #[test]
    fn copies_in_3d_are_numbered_as_the_insertion_mode_says() {
        // P3D-022 and P3D-007: with prompt the dialog asks, else the project's mode counts.
        use crate::state::Dialog;
        use seized_core::numbering::{COPY_MODE_SETTING, CopyMode};
        use seized_core::value::Value;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let space = s.new_layout_space().unwrap();
        s.place_free_panel(space, (600.0, 800.0, 3.0)).unwrap();
        let signs = |s: &AppState| -> Vec<String> {
            let doc = &s.session().unwrap().doc;
            let mut all: Vec<String> = doc
                .iter()
                .map(|o| o.text(m3::GROUPING_KEY).to_string())
                .filter(|t| !t.is_empty())
                .collect();
            all.sort();
            all
        };
        let panel = |s: &AppState| {
            let doc = &s.session().unwrap().doc;
            p3::items_in(doc, space)[0].id
        };
        let id = panel(&s);
        let beside = |x| ar::Target::By(v3(x, 0.0, 0.0));
        s.duplicate_3d(&[id], &[], Vec3::default(), beside(700.0), 3)
            .unwrap();
        assert_eq!(signs(&s), ["MP1", "MP2", "MP3"]);

        let mode = |s: &mut AppState, m: &str| {
            s.set_setting(COPY_MODE_SETTING, Value::Text(m.into()))
                .unwrap()
        };
        mode(&mut s, "keep");
        s.duplicate_3d(&[id], &[], Vec3::default(), beside(-700.0), 2)
            .unwrap();
        assert_eq!(signs(&s), ["MP1", "MP1", "MP2", "MP3"]);

        mode(&mut s, "prompt");
        s.duplicate_3d(&[id], &[], Vec3::default(), beside(-1400.0), 2)
            .unwrap();
        assert_eq!(signs(&s).len(), 4, "nothing before the answer");
        let Some(Dialog::InsertionMode { copy, .. }) = s.dialog.take() else {
            panic!("no dialog")
        };
        s.choose_insertion_mode(CopyMode::Number, false, false, false)
            .unwrap();
        s.make_copy(copy).unwrap();
        assert_eq!(signs(&s), ["MP1", "MP1", "MP2", "MP3", "MP4"]);

        s.copy_layout_spaces(&[space]).unwrap();
        s.ask_paste_layout_spaces().unwrap();
        let d = s.layout_copy_ui.pasting.take().unwrap();
        s.duplicate(Copying::LayoutSpaces(d)).unwrap();
        assert!(matches!(&s.dialog, Some(Dialog::InsertionMode { copy, .. })
            if matches!(copy, Copying::LayoutSpaces(_))));
    }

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
        let up = ar::Target::By(v3(0.0, 100.0, 0.0));
        s.duplicate_3d(&[rail], &[], Vec3::default(), up, 3)
            .unwrap();
        s.change_length_3d(rail, 350.0, false).unwrap();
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
        s.measure_3d(Pick::at(v3(0.0, 0.0, 0.0)), Pick::at(v3(30.0, 40.0, 0.0)));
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
        let e = s.attach_3d(&[door], body).unwrap_err();
        assert!(e.contains("macro projects"), "{e}");
        s.set_setting(
            seized_core::macro_box::PROJECT_TYPE_SETTING,
            seized_core::value::Value::Text(seized_core::macro_box::MACRO_PROJECT.into()),
        )
        .unwrap();
        s.attach_3d(&[door], body).unwrap();
        assert_eq!(
            s.session().unwrap().doc.get(door).unwrap().parent,
            Some(body)
        );
        // Items stay in their layout space.
        assert!(s.attach_3d(&[free], body).is_err());
        s.flag_mounting_list(enc, true).unwrap();
        assert!(seized_core::mounting_list::flagged(
            s.session().unwrap().doc.get(enc).unwrap()
        ));
    }
}
