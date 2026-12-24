//! What harness parts take from their master data, in the application (ADR-0286; spec
//! HLIB-023, HLIB-028, HLIB-029, HLIB-031, HLIB-032): pins and wires from function
//! definitions, the 3D macro and connection point pattern, and the categories.

use std::collections::HashMap;

use seized_core::command::Change;
use seized_core::harness_library_ops as lo;
use seized_core::harness_master as hm;
use seized_core::macros::Kind;
use seized_core::object::{Object, ObjectId};
use seized_core::{harness_part_logic as pl, harness_pins as pn, harness_window3d as w3};
use seized_core::{part_macro, parts};
use seized_geom::model3d::Model;

use crate::macro3d_ui::{Stored, read_macro};
use crate::state::AppState;

impl AppState {
    /// Completes parts `ids` from their function definitions and the other way round
    /// (HLIB-028, HLIB-029); how many changed.
    pub fn complete_harness_parts(&mut self, ids: &[ObjectId]) -> Result<usize, String> {
        let doc = self.library_doc()?;
        let changed: Vec<Vec<Change>> = ids
            .iter()
            .map(|id| hm::complete(doc, *id))
            .filter(|c| !c.is_empty())
            .collect();
        if !changed.is_empty() {
            self.library_commit("Complete from function definitions", changed.concat())?;
        }
        Ok(changed.len())
    }

    /// [`Self::complete_harness_parts`] for every part of the library.
    pub fn complete_harness_library(&mut self) -> Result<usize, String> {
        let ids = self.harness_part_ids()?;
        self.complete_harness_parts(&ids)
    }

    fn harness_part_ids(&self) -> Result<Vec<ObjectId>, String> {
        Ok(parts::parts(self.library_doc()?).map(|o| o.id).collect())
    }

    /// The 3D macro part `part` names in its mounting data; nothing for a part without one or
    /// with a 2D macro.
    fn harness_macro(&self, part: ObjectId) -> Option<Result<Stored, String>> {
        let m = part_macro::graphical(self.library_doc().ok()?.get(part)?)?;
        let (path, letter) = self.macro_location(&m);
        (Kind::of_path(&path) == Some(Kind::Layout3d)).then(|| read_macro(&path, letter))
    }

    /// Import 3D macro (HLIB-031): the macro's body, handles and mounting points replace what
    /// an earlier import brought, and the pins go to the places it has for them.
    pub fn import_harness_macro(&mut self, part: ObjectId) -> Result<(), String> {
        let stored = self
            .harness_macro(part)
            .ok_or("The part names no 3D macro in its mounting data")??;
        let doc = self.library_doc()?;
        let models: HashMap<String, Model> = stored
            .models
            .iter()
            .map(|(h, m)| (h.clone(), (**m).clone()))
            .collect();
        let name = doc
            .get(part)
            .map(|o| parts::Part(o).number().to_string())
            .unwrap_or_default();
        let mut changes = hm::import_macro(doc, part, &name, &stored.objects, &models)?;
        // A macro without places for the pins leaves them where they are.
        if let Ok(c) = self.harness_pattern(part, &stored.objects) {
            changes.extend(c);
        }
        let mut after = doc.clone();
        seized_core::command::apply_raw(&mut after, changes.clone());
        changes.extend(pl::width_handle(&after, part));
        self.library_commit("Import 3D macro", changes)
    }

    /// A part without a 3D body shows the one of its macro when its window opens (HLIB-031:
    /// the macro comes in by itself the first time only). A macro that cannot be read is
    /// named in the status line.
    pub(crate) fn first_harness_macro(&mut self, part: ObjectId) {
        let bare = self.harness_library.as_ref().is_some_and(|l| {
            !l.read_only
                && l.db
                    .session
                    .doc
                    .get(part)
                    .is_some_and(|o| part_macro::graphical(o).is_some())
                && !hm::has_body(&l.db.session.doc, part)
        });
        if bare
            && self.harness_macro(part).is_some()
            && let Err(e) = self.import_harness_macro(part)
        {
            self.status = e;
        }
    }

    /// Where the pattern of part `part` has its pins: the local one of its macro `objects`,
    /// else the one it names.
    fn harness_pattern(&self, part: ObjectId, objects: &[Object]) -> Result<Vec<Change>, String> {
        let size = w3::PIN_SIZE / 2.0;
        hm::update_pattern(self.library_doc()?, part, &hm::local_pattern(objects), size)
    }

    /// Update connection point pattern (HLIB-031) of part `part`.
    pub fn update_harness_pattern(&mut self, part: ObjectId) -> Result<(), String> {
        let stored = self.harness_macro(part).transpose()?;
        let objects = stored.map(|s| s.objects).unwrap_or_default();
        let changes = self.harness_pattern(part, &objects)?;
        self.library_commit("Update connection point pattern", changes)
    }

    /// The batch action Import 3D macros (HLIB-032): every part with a macro and no 3D body;
    /// how many got one. Macros that cannot be read are listed in the system messages.
    pub fn import_harness_macros(&mut self) -> Result<usize, String> {
        self.for_harness_parts(
            |s, id| {
                s.library_doc().is_ok_and(|d| !hm::has_body(d, id)) && s.harness_macro(id).is_some()
            },
            Self::import_harness_macro,
        )
    }

    /// The batch action Update connection point pattern (HLIB-032): every part with pins and
    /// a pattern; how many there were.
    pub fn update_harness_patterns(&mut self) -> Result<usize, String> {
        self.for_harness_parts(
            |s, id| {
                s.library_doc().is_ok_and(|d| {
                    !pn::pins(d, id).is_empty()
                        && d.get(id).is_some_and(|o| {
                            part_macro::graphical(o).is_some()
                                || !o.text(seized_core::part_data::PATTERN_KEY).is_empty()
                        })
                })
            },
            Self::update_harness_pattern,
        )
    }

    /// Does `act` to every part `wanted`, as one undo step; how many it was done to. What
    /// fails is reported and the others go on.
    fn for_harness_parts(
        &mut self,
        wanted: impl Fn(&AppState, ObjectId) -> bool,
        act: impl Fn(&mut AppState, ObjectId) -> Result<(), String>,
    ) -> Result<usize, String> {
        let ids: Vec<ObjectId> = self
            .harness_part_ids()?
            .into_iter()
            .filter(|id| wanted(self, *id))
            .collect();
        let mark = self
            .harness_library
            .as_ref()
            .map(|l| l.db.session.history.mark());
        let mut n = 0;
        for id in ids {
            match act(self, id) {
                Ok(()) => n += 1,
                Err(e) => {
                    let number = self
                        .library_doc()?
                        .get(id)
                        .map(|o| parts::Part(o).number().to_string())
                        .unwrap_or_default();
                    self.report_error(format!("{number}: {}", self.i18n.tr(&e)));
                }
            }
        }
        if let (Some(l), Some(m)) = (&mut self.harness_library, mark) {
            l.db.session.history.squash_since(m, "Batch actions");
        }
        Ok(n)
    }

    /// Reload categories (HLIB-023): what others changed, and the parts without a category
    /// filed under their type and supplier.
    pub fn reload_harness_categories(&mut self) -> Result<(), String> {
        self.refresh_harness_library();
        let (n, changes) = lo::file_parts(self.library_doc()?);
        if n > 0 {
            self.library_commit("Reload categories", changes)?;
        }
        self.status = format!("{}: {n}", self.i18n.tr("Parts filed"));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::harness_library::{self as hl, ItemType};
    use seized_core::harness_part::{self as hp, NewItem};
    use seized_core::mechanics3d::LengthKind;
    use seized_core::value::Value;
    use seized_geom::view3d::Vec3;

    #[test]
    fn a_macro_comes_in_once_by_itself_and_then_on_request() {
        // HLIB-031, HLIB-032 through the application.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = crate::actions::tests::test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let space = s.new_layout_space().unwrap();
        s.place_free_panel(space, (100.0, 100.0, 3.0)).unwrap();
        let doc = &s.session().unwrap().doc;
        let surface = crate::devices3d_ui::surfaces(doc, space)[0].0;
        let rail = s
            .place_length_item(
                surface,
                LengthKind::MountingRail,
                (35.0, 7.5),
                ((0.0, 0.0), (50.0, 0.0)),
            )
            .unwrap();
        let file = tmp.path().join("macros").join("Body.sschlm");
        s.macro3d_ui.file = file.display().to_string();
        s.open_layout_space(space).unwrap();
        s.save_3d_macro(&[rail], Vec3::default()).unwrap();

        s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        let mut made = Vec::new();
        for number in ["A", "B", "C"] {
            let data = NewItem {
                number: number.into(),
                category: "Plugs".into(),
                ..NewItem::default()
            };
            made.push(s.create_harness_item(ItemType::Connector, &data).unwrap());
        }
        let [a, b, c] = made[..] else { unreachable!() };
        let name = |s: &mut AppState, id: ObjectId, file: &str| {
            let v = Value::Text(file.into());
            let set = Change::set(id, part_macro::GRAPHICAL_KEY, v);
            s.library_commit("Macro", vec![set]).unwrap();
        };
        name(&mut s, a, &file.display().to_string());
        name(&mut s, b, &file.display().to_string());
        let bodies = |s: &AppState, id: ObjectId| {
            let doc = s.library_doc().unwrap();
            let has = |o: &&Object| hm::from_macro(o);
            w3::objects(doc, id).iter().copied().filter(has).count()
        };
        s.open_part_window3d(a).unwrap();
        let n = bodies(&s, a);
        assert!(n >= 3, "the group, its body and the main handle: {n}");
        // Opened again it stays as it is; Import 3D macro replaces it.
        s.open_part_window3d(a).unwrap();
        s.import_harness_macro(a).unwrap();
        assert_eq!(bodies(&s, a), n);
        assert!(s.import_harness_macro(c).is_err());
        assert!(s.update_harness_pattern(c).is_err());
        // The batch action takes the part that has none yet, as one undo step.
        assert_eq!(s.import_harness_macros().unwrap(), 1);
        assert_eq!(bodies(&s, b), n);
        s.harness_library
            .as_mut()
            .unwrap()
            .db
            .session
            .undo()
            .unwrap();
        assert_eq!(bodies(&s, b), 0);
        // A macro that is gone is named, and the window opens all the same.
        name(&mut s, b, "gone.sschlm");
        s.open_part_window3d(b).unwrap();
        assert!(s.status.contains("gone.sschlm"), "{}", s.status);
    }

    #[test]
    fn categories_are_made_from_type_and_supplier() {
        // HLIB-023: the default tree is type and supplier; a part without either number is
        // directly under its type.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = crate::actions::tests::test_state(tmp.path());
        s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        let mut ids = Vec::new();
        for number in ["A", "B", "C"] {
            let data = NewItem {
                number: number.into(),
                category: "Old".into(),
                ..NewItem::default()
            };
            ids.push(s.create_harness_item(ItemType::Connector, &data).unwrap());
        }
        let mut changes: Vec<Change> = [(0, hp::NumberType::Supplier, "Sup/Co")]
            .into_iter()
            .chain([(1, hp::NumberType::Manufacturer, "Maker")])
            .map(|(k, t, c)| hp::new_external_number(ids[k], t, c, "1").1)
            .collect();
        // The parts management knows a classification, no item type and no category.
        for id in &ids {
            changes.extend([hl::TYPE_KEY, hl::CATEGORY_KEY].map(|k| Change::SetProp {
                id: *id,
                key: k.into(),
                slot: 0,
                value: None,
            }));
        }
        s.library_commit("As the parts management makes them", changes)
            .unwrap();
        s.reload_harness_categories().unwrap();
        let of = |s: &AppState| -> Vec<String> {
            let doc = s.library_doc().unwrap();
            ids.iter()
                .map(|id| doc.get(*id).unwrap().text(hl::CATEGORY_KEY).to_string())
                .collect()
        };
        let want = ["Connector/Sup-Co", "Connector/Maker", "Connector"];
        assert_eq!(of(&s), want);
        s.reload_harness_categories().unwrap();
        assert_eq!(of(&s), want);
    }
}
