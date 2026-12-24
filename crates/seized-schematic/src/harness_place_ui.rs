//! The part navigator and placing parts in harness 3D documents (T10.7; spec HPRT-011,
//! HPRJ-028, HPRJ-062, HPRJ-037, HWS-009): the navigator over the open harness library, and
//! placing the chosen part by typed coordinates or by a click in the 3D view, which lands on
//! a placed part's face with the offset above it, or on its mounting point with a constraint.

use seized_core::harness_doc as hd;
use seized_core::harness_library::{self as hl, ItemType};
use seized_core::harness_merge::Spot;
use seized_core::harness_navigator::{self as hn, At};
use seized_core::harness_paths::PathKind;
use seized_core::harness_project as hpj;
use seized_core::object::ObjectId;
use seized_core::parts;

use crate::state::AppState;

/// A typed length in mm; a decimal comma is accepted.
pub(crate) fn length(t: &str) -> Option<f64> {
    t.trim().replace(',', ".").parse().ok()
}

/// Where a part to place is read from (HPRJ-028 … HPRJ-030).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Source {
    /// The open harness library.
    #[default]
    Library,
    /// The user's bookmarks: placed whatever library is open.
    Bookmarks,
    /// The project's copy of a part placed before: the placement history.
    Project,
    /// The rapid prototype in hand, which no library has (HPRJ-095).
    Prototype,
}

/// The navigator's state (HPRJ-028).
#[derive(Debug, Default)]
pub struct PartNavigator {
    pub finder: crate::harness_finder_ui::Finder,
    /// The part chosen to place: number and variant, read from `from`.
    pub chosen: Option<(String, String)>,
    pub from: Source,
    /// The offset above a surface, mm (HPRJ-037).
    pub offset: String,
    /// Typed coordinates.
    pub typed: [String; 3],
    /// Clicks in the 3D view place the chosen part.
    pub armed: bool,
    /// How the part in hand is held (HPRJ-062): turned with R by `angle` degrees, and by which
    /// of its points, `base` counting them with G.
    pub hold: hn::Hold,
    pub angle: f64,
    pub base: usize,
    /// Placing on mounting points (HLIB-054): the part placed onto and the mounting point
    /// shown; single slot placement skips occupied points.
    pub mount: Option<(ObjectId, Option<usize>)>,
    pub single_slot: bool,
    pub message: Option<String>,
}

impl PartNavigator {
    /// Part `key` (number and variant) of `from` taken in hand, held as it comes.
    pub fn choose(&mut self, key: (String, String), from: Source) {
        self.chosen = Some(key);
        self.from = from;
        self.hold = hn::Hold::default();
        self.base = 0;
    }

    /// The offset typed, mm.
    pub fn offset_mm(&self) -> f64 {
        length(&self.offset).unwrap_or(0.0)
    }
}

impl AppState {
    /// Places part `number`/`variant` of `from` in harness document `document` at `at`
    /// (HPRJ-062), and notes it in the placement history (HPRJ-029): the part comes into the
    /// project's parts copy with its pins first.
    pub fn place_harness_part(
        &mut self,
        document: ObjectId,
        from: Source,
        number: &str,
        variant: &str,
        at: At,
    ) -> Result<ObjectId, String> {
        self.place_held_harness_part(document, from, number, variant, at, &hn::Hold::default())
    }

    /// [`Self::place_harness_part`], the part held as `hold`.
    pub fn place_held_harness_part(
        &mut self,
        document: ObjectId,
        from: Source,
        number: &str,
        variant: &str,
        at: At,
        hold: &hn::Hold,
    ) -> Result<ObjectId, String> {
        if from == Source::Bookmarks {
            self.harness_bookmarks_db()?;
        }
        let central = self.harness_part_source(from)?;
        let project = &self.session().ok_or("No project is open")?.doc;
        let mut changes = seized_core::part_reference::store_parts(
            project,
            central,
            &[(number.to_string(), variant.to_string())],
        )?;
        let part = parts::find(central, number, variant).ok_or("The part is not in the library")?;
        // HLIB-023: a part without its mandatory harness data is listed, not placed.
        let missing = seized_core::harness_part::check_part(central, part);
        if from == Source::Library && !missing.is_empty() {
            return Err(format!(
                "{number} cannot be placed until its harness data is complete: {}",
                missing.join("; ")
            ));
        }
        let (id, placed) = hn::place_held(project, document, part, at, hold)?;
        changes.extend(placed);
        self.harness_project_commit("Place part", changes)?;
        self.selection3d = vec![id];
        if from != Source::Prototype {
            self.record_harness_placement(document, number, variant);
        }
        // HWS-017: a library part's accessories are offered.
        if from == Source::Library {
            self.offer_harness_accessories(id, number, variant);
        }
        Ok(id)
    }

    /// The part chosen in the part navigator, stored in the project from its source: what
    /// the commands placing it on something else (special components, ties, accessories,
    /// attached parts) take.
    pub(crate) fn store_navigator_part(&mut self) -> Result<(String, String), String> {
        let nav = self
            .harness_navigator
            .as_ref()
            .ok_or("Choose the part in the part navigator")?;
        let (number, variant) = nav
            .chosen
            .clone()
            .ok_or("Choose a part in the part navigator")?;
        let from = nav.from;
        if from == Source::Bookmarks {
            self.harness_bookmarks_db()?;
        }
        let stored = seized_core::part_reference::store_parts(
            self.project_doc()?,
            self.harness_part_source(from)?,
            &[(number.clone(), variant.clone())],
        )?;
        if !stored.is_empty() {
            self.harness_project_commit("Store part", stored)?;
        }
        Ok((number, variant))
    }

    /// The project's own copy of part `number` (`variant`), taken from the open library when
    /// it has none yet.
    pub(crate) fn store_harness_part(&mut self, number: &str, variant: &str) -> Result<(), String> {
        use seized_core::part_reference as pr;
        let doc = self.project_doc()?;
        if pr::stored(doc, number, variant).is_some() {
            return Ok(());
        }
        let wanted = [(number.to_string(), variant.to_string())];
        let changes = pr::store_parts(doc, self.library_doc()?, &wanted)?;
        self.harness_project_commit("Store part", changes)
    }

    /// Place connector (HPRJ-005): the part navigator with the connectors alone; Place part
    /// lists every type again.
    fn open_harness_navigator_for(&mut self, types: Vec<ItemType>) -> Result<(), String> {
        self.open_harness_navigator()?;
        if let Some(n) = &mut self.harness_navigator {
            n.finder.query.types = types;
        }
        Ok(())
    }

    /// Opens the part navigator, with the project's active library when none is open.
    pub(crate) fn open_harness_navigator(&mut self) -> Result<(), String> {
        if !self.is_harness_project() {
            return Err("Open a harness project first".into());
        }
        if self.harness_library.is_none() {
            let active = self.session().and_then(|x| hpj::active_library(&x.doc));
            if let Some(c) = active {
                self.open_harness_library(std::path::Path::new(&c), "", false, false)?;
            }
        }
        // HPRJ-030: the bookmarks are listed in the navigator.
        self.harness_bookmarks_db()?;
        self.harness_navigator.get_or_insert_with(|| PartNavigator {
            offset: "0".into(),
            typed: ["0".into(), "0".into(), "0".into()],
            angle: 90.0,
            ..PartNavigator::default()
        });
        Ok(())
    }

    /// The type of the part chosen in the part navigator.
    fn harness_kind_in_hand(&self) -> Option<ItemType> {
        let nav = self.harness_navigator.as_ref()?;
        let (number, variant) = nav.chosen.as_ref()?;
        let source = self.harness_part_source(nav.from).ok()?;
        hl::item_type(parts::find(source, number, variant)?)
    }

    /// The path clicked, and where on it, when the part to place is a special component.
    fn harness_path_to_part(
        &mut self,
        c: &crate::viewport3d::Click,
        from: Source,
        number: &str,
        variant: &str,
    ) -> Option<(ObjectId, seized_geom::view3d::Vec3)> {
        let source = self.harness_part_source(from).ok()?;
        let kind = hl::item_type(parts::find(source, number, variant)?)?;
        if !kind.is_special_component() {
            return None;
        }
        let reach = self.view3d.reach();
        let under = self.harness_objects_under(c);
        let doc = self.project_doc().ok()?;
        let path = under
            .into_iter()
            .find(|id| doc.get(*id).is_some_and(|o| o.class == hd::PATH_CLASS))?;
        match crate::harness_points_ui::on_path(doc, path, c, reach)? {
            Spot::Path { path, at } => Some((path, at)),
            Spot::Part { .. } => None,
        }
    }

    /// Places the navigator's chosen part where the 3D view was clicked, when armed.
    /// `true` when the click was taken.
    pub fn take_harness_place_click(&mut self) -> bool {
        let Some(document) = self.open_harness_document_id() else {
            return false;
        };
        let Some((from, number, variant)) = self.harness_placing() else {
            return false;
        };
        // A part that only ever goes on something is attached.
        let attached = self
            .harness_part_source(from)
            .ok()
            .and_then(|d| parts::find(d, &number, &variant))
            .and_then(seized_core::harness_library::item_type)
            .is_some_and(crate::harness_attach_ui::only_attached);
        if attached && self.view3d.clicked.is_some() {
            self.selection3d.clear();
            if let Err(e) = self.start_harness_attach(crate::harness_attach_ui::Way::Own) {
                self.view3d.clicked = None;
                if let Some(n) = &mut self.harness_navigator {
                    n.message = Some(e);
                }
                return true;
            }
            return self.take_harness_attach_click();
        }
        let Some(c) = self.view3d.clicked.take() else {
            return false;
        };
        let nav = self.harness_navigator.as_ref();
        let (offset, hold) = nav.map_or((0.0, hn::Hold::default()), |n| (n.offset_mm(), n.hold));
        // HWS-008: a special component goes onto the path clicked.
        let at = match self.harness_path_to_part(&c, from, &number, &variant) {
            Some((path, p)) => Some(At::Path {
                path,
                point: [p.x, p.y, p.z],
            }),
            None => self.harness_aim(&c, None).map(|aim| aim.placed(offset)),
        };
        let r = match at {
            Some(at) => self
                .place_held_harness_part(document, from, &number, &variant, at, &hold)
                .map(drop),
            None => Err("Nothing there to place on".to_string()),
        };
        if from == Source::Prototype {
            // The next one is a part of its own.
            let r = r.and_then(|()| self.continue_harness_prototype());
            if let (Err(e), Some(p)) = (r, &mut self.harness_prototype) {
                p.message = Some(e);
            }
            return true;
        }
        if let Some(n) = &mut self.harness_navigator {
            n.message = r.err();
        }
        true
    }
}

impl AppState {
    /// The mounting points of `target` the chosen part may go onto (HLIB-054): named in the
    /// chosen part's main handle list (all when it has none), free ones only in single slot
    /// placement.
    pub fn harness_mount_choices(&self, target: ObjectId) -> Result<Vec<usize>, String> {
        use seized_core::harness_part_logic as lg;
        let document = self.required_harness_document()?;
        let nav = self
            .harness_navigator
            .as_ref()
            .ok_or("Open the part navigator")?;
        let (number, variant) = nav.chosen.clone().ok_or("Choose a part to place")?;
        let lib = self.harness_part_source(nav.from)?;
        let part = parts::find(lib, &number, &variant).ok_or("The part is not in the library")?;
        let (_, list) = lg::main_handle(lib, part.id);
        let project = &self.session().ok_or("No project is open")?.doc;
        let o = project.get(target).ok_or("Select the part to place onto")?;
        let points = lg::placed_mounting_points(project, o);
        let occupied = lg::occupied(project, document, target);
        Ok(lg::allowed_points(
            &points,
            &list,
            &occupied,
            nav.single_slot,
        ))
    }

    /// Starts placing on the mounting points of the selected placement, or moves to the next
    /// one (`back`: the one before) it may go onto.
    pub fn cycle_harness_mount(&mut self, back: bool) -> Result<(), String> {
        let current = self.harness_navigator.as_ref().and_then(|n| n.mount);
        let target = match current {
            Some((t, _)) => t,
            None => *self
                .selection3d
                .first()
                .ok_or("Select the part to place onto")?,
        };
        let allowed = self.harness_mount_choices(target)?;
        let next =
            seized_core::harness_part_logic::cycle(&allowed, current.and_then(|c| c.1), back)
                .ok_or("The part has no free mounting point this part attaches to")?;
        if let Some(n) = &mut self.harness_navigator {
            n.mount = Some((target, Some(next)));
        }
        Ok(())
    }

    /// The part in hand is the one to place (HWS-001): it goes onto the part selected in the
    /// document, on the one mounting point that takes it or with the arrow keys where there are
    /// several; without one, clicks place it.
    ///
    /// What is not placed at a point starts the command that places it: wires, cables and
    /// ducts are drawn, protections drawn along bundles, seals, labels and the like attached
    /// (HPRJ-029).
    pub fn confirm_harness_part(&mut self) -> Result<(), String> {
        match self.harness_kind_in_hand() {
            Some(ItemType::Wire) => return self.start_harness_path(PathKind::Wire),
            Some(ItemType::Cable | ItemType::PrefabricatedCable | ItemType::RibbonCable) => {
                return self.start_harness_path(PathKind::Cable);
            }
            Some(ItemType::CableDuct) => return self.start_harness_path(PathKind::Duct),
            Some(t) if seized_core::harness_protection::is_protection(t) => {
                return self.start_harness_protection();
            }
            Some(t) if !hn::PLACEABLE.contains(&t) && !t.is_special_component() => {
                return self.start_harness_attach(crate::harness_attach_ui::Way::Own);
            }
            _ => {}
        }
        let onto = match self.selection3d.as_slice() {
            [one] => self.harness_mount_choices(*one).unwrap_or_default(),
            _ => Vec::new(),
        };
        if let Some(n) = &mut self.harness_navigator {
            n.mount = None;
            n.armed = onto.is_empty();
        }
        if onto.is_empty() {
            return Ok(());
        }
        self.cycle_harness_mount(false)?;
        match onto.len() {
            1 => self.place_harness_on_mount().map(drop),
            _ => Ok(()),
        }
    }

    /// Places the chosen part on the mounting point shown (Enter).
    pub fn place_harness_on_mount(&mut self) -> Result<ObjectId, String> {
        let document = self.required_harness_document()?;
        let nav = self
            .harness_navigator
            .as_ref()
            .ok_or("Open the part navigator")?;
        let (number, variant) = nav.chosen.clone().ok_or("Choose a part to place")?;
        let (from, hold) = (nav.from, nav.hold);
        let Some((target, Some(index))) = nav.mount else {
            return Err("Choose a mounting point with the arrow keys".into());
        };
        let at = At::MountingPoint { target, index };
        let id = self.place_held_harness_part(document, from, &number, &variant, at, &hold)?;
        if let Some(n) = &mut self.harness_navigator {
            n.mount = None;
        }
        Ok(id)
    }
}

/// Registers the navigator's action and Add to bookmarks.
pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError};
    r.register(
        ActionDef::new(
            "harness.add_bookmark",
            "Add to bookmarks",
            "Bookmark the parts of the selected placed objects",
        )
        .shortcut(Some("Ctrl+B")),
        |s: &mut AppState, _| {
            let n = s
                .bookmark_selected_harness_parts()
                .map_err(ActionError::Failed)?;
            s.status = format!("{n} bookmarked");
            Ok(())
        },
    );
    // HPRJ-005: Place part and Place connector in the 3D view (ADR-0169).
    for (id, label, text, key, types) in [
        (
            "harness.part_navigator",
            "Part navigator",
            "Find library parts and place them in the open 3D document",
            "P",
            &[][..],
        ),
        (
            "harness.place_connector",
            "Place connector",
            "Find connectors and place them in the open 3D document",
            "C",
            &[ItemType::Connector][..],
        ),
    ] {
        r.register(
            ActionDef::new(id, label, text)
                .shortcut(Some(key))
                .scope(seized_core::action::KeyScope::Harness3d)
                .ui_only(),
            move |s: &mut AppState, _| {
                s.open_harness_navigator_for(types.to_vec())
                    .map_err(ActionError::Failed)
            },
        );
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_doc as hd;
    use seized_core::harness_part as hp;
    use seized_core::harness_pins as pn;
    use seized_geom::view3d::{Vec3, v3};

    /// Connector `number` with two pins in the open harness library (its Connectors
    /// category made when missing).
    pub(crate) fn library_connector(s: &mut AppState, number: &str) {
        let l = s.harness_library.as_mut().unwrap();
        let doc = &l.db.session.doc;
        if !hl::categories(doc).iter().any(|c| c.path == ["Connectors"]) {
            let cats =
                hl::add_category(&hl::categories(doc), &[], "Connectors", ItemType::Connector)
                    .unwrap();
            let c = seized_core::command::Change::set(
                l.db.root,
                hl::CATEGORIES_KEY,
                seized_core::value::Value::Text(hl::categories_text(&cats)),
            );
            l.db.session.commit("cats", vec![c]).unwrap();
        }
        let data = hp::NewItem {
            number: number.into(),
            category: "Connectors".into(),
            ..hp::NewItem::default()
        };
        let (id, c) =
            hp::new_item(&l.db.session.doc, l.db.root, ItemType::Connector, &data).unwrap();
        l.db.session.commit("new", vec![c]).unwrap();
        let (_, g) = pn::add_group(&l.db.session.doc, id, None).unwrap();
        l.db.session.commit("group", g).unwrap();
        let p = pn::add_table_pins(&l.db.session.doc, id, 2).unwrap();
        l.db.session.commit("pins", p).unwrap();
    }

    #[test]
    fn incomplete_parts_are_not_placed_and_obsolete_goes_with_discontinued() {
        // T10.79 (HLIB-023, HLIB-027).
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let lib = s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        s.create_harness_project(
            &tmp.path().join("work"),
            "Car",
            &["A".to_string()],
            Some(&lib.display().to_string()),
            hpj::Flavour::Harness,
        )
        .unwrap();
        library_connector(&mut s, "C-1");
        let c1 = parts::find(s.library_doc().unwrap(), "C-1", "").unwrap().id;
        // HLIB-027 AC: obsolete marks it discontinued; cleared, the status before returns.
        s.set_harness_text(c1, hp::STATUS_KEY, "approved").unwrap();
        s.set_harness_text(c1, hp::STATUS_KEY, "obsolete").unwrap();
        let o = s.library_doc().unwrap().get(c1).unwrap();
        assert_eq!(
            o.get(parts::DISCONTINUED_KEY),
            Some(&seized_core::value::Value::Bool(true))
        );
        let clear = hp::set_discontinued(s.library_doc().unwrap().get(c1).unwrap(), false);
        s.library_commit("clear", clear).unwrap();
        let o = s.library_doc().unwrap().get(c1).unwrap();
        assert_eq!(hp::status(o), hp::Status::Approved);
        // HLIB-023: a part whose harness data are incomplete (made in the parts editor) is
        // listed red and not placed.
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        let l = s.harness_library.as_mut().unwrap();
        seized_core::command::apply_raw(
            &mut l.db.session.doc,
            vec![seized_core::command::Change::set(
                c1,
                hl::CATEGORY_KEY,
                seized_core::value::Value::Text(String::new()),
            )],
        );
        let err = s
            .place_harness_part(ws, Source::Library, "C-1", "", At::Free([0.0; 3]))
            .unwrap_err();
        assert!(err.contains("cannot be placed"), "{err}");
    }

    impl AppState {
        /// The part navigator with C-1 in hand.
        fn place_navigator(&mut self) {
            self.harness_navigator = Some(PartNavigator {
                chosen: Some(("C-1".into(), String::new())),
                armed: true,
                ..PartNavigator::default()
            });
        }

        fn aimed(&mut self, origin: Vec3, dir: Vec3) -> crate::harness_aim_ui::Aim {
            self.harness_aim(&crate::viewport3d::Click::along(origin, dir), None)
                .unwrap()
        }
    }

    #[test]
    fn a_click_lands_on_a_face_with_the_offset_or_on_a_mounting_point() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let lib = s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        s.create_harness_project(
            &tmp.path().join("work"),
            "Car",
            &["A".to_string()],
            Some(&lib.display().to_string()),
            hpj::Flavour::Harness,
        )
        .unwrap();
        // A connector in the library, with two pins.
        library_connector(&mut s, "C-1");
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        let x1 = s
            .place_harness_part(ws, Source::Library, "C-1", "", At::Free([0.0, 0.0, 0.0]))
            .unwrap();
        // The part came into the project with its pins.
        let doc = &s.session().unwrap().doc;
        let copy = seized_core::part_reference::stored(doc, "C-1", "").unwrap();
        assert_eq!(pn::pins(doc, copy.id).len(), 2);
        // A click from above lands on X1's top face (z = 10) and the part sits 5 above.
        s.place_navigator();
        let at = s.aimed(v3(0.0, 0.0, 100.0), v3(0.0, 0.0, -1.0)).placed(5.0);
        let x2 = s
            .place_harness_part(ws, Source::Library, "C-1", "", at)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(hd::position(doc.get(x2).unwrap()), [0.0, 0.0, 15.0]);
        // A mounting point near the click takes the part, with a constraint.
        let c = seized_core::command::Change::set(
            x1,
            hn::MOUNTING_POINTS_KEY,
            seized_core::value::Value::Text("0 -10 3".into()),
        );
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("mp", vec![c])
            .unwrap();
        let at = s.aimed(v3(0.0, -100.0, 3.0), v3(0.0, 1.0, 0.0)).placed(5.0);
        assert_eq!(
            at,
            At::MountingPoint {
                target: x1,
                index: 0
            }
        );
        let x3 = s
            .place_harness_part(ws, Source::Library, "C-1", "", at)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            seized_core::harness_manipulate::constraints_of(doc, ws, x3).len(),
            1
        );
        // Missing the parts lands on the ground.
        let at = s
            .aimed(v3(500.0, 0.0, 100.0), v3(0.0, 0.0, -1.0))
            .placed(0.0);
        assert_eq!(at, At::Free([500.0, 0.0, 0.0]));
    }

    #[test]
    fn the_arrows_cycle_the_mounting_points_of_the_parts_window_and_single_slot_skips_used_ones() {
        use seized_core::harness_window3d as w3;
        use seized_geom::design::Aux;
        use seized_geom::primitives::Placement;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let lib = s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        s.create_harness_project(
            &tmp.path().join("work"),
            "Car",
            &["A".to_string()],
            Some(&lib.display().to_string()),
            hpj::Flavour::Harness,
        )
        .unwrap();
        // A connector whose 3D window holds mounting points MP1 and MP2.
        {
            let l = s.harness_library.as_mut().unwrap();
            let doc = &l.db.session.doc;
            let cats =
                hl::add_category(&hl::categories(doc), &[], "Connectors", ItemType::Connector)
                    .unwrap();
            let c = seized_core::command::Change::set(
                l.db.root,
                hl::CATEGORIES_KEY,
                seized_core::value::Value::Text(hl::categories_text(&cats)),
            );
            l.db.session.commit("cats", vec![c]).unwrap();
            let data = hp::NewItem {
                number: "C-1".into(),
                category: "Connectors".into(),
                ..hp::NewItem::default()
            };
            let (id, c) =
                hp::new_item(&l.db.session.doc, l.db.root, ItemType::Connector, &data).unwrap();
            l.db.session.commit("new", vec![c]).unwrap();
            for (name, x) in [("MP1", 10.0), ("MP2", 20.0)] {
                let at = Placement {
                    t: v3(x, 0.0, 0.0),
                    ..Placement::default()
                };
                let (_, cs) =
                    w3::add_aux(&l.db.session.doc, id, &Aux::MountingPoint, &at, name).unwrap();
                l.db.session.commit("mp", cs).unwrap();
            }
        }
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        let x1 = s
            .place_harness_part(ws, Source::Library, "C-1", "", At::Free([0.0, 0.0, 0.0]))
            .unwrap();
        s.harness_navigator = Some(PartNavigator {
            chosen: Some(("C-1".into(), String::new())),
            ..PartNavigator::default()
        });
        s.selection3d = vec![x1];
        // T10.21 AC: the arrows cycle MP1, MP2 and back.
        let shown = |s: &AppState| s.harness_navigator.as_ref().unwrap().mount;
        s.cycle_harness_mount(false).unwrap();
        assert_eq!(shown(&s), Some((x1, Some(0))));
        s.cycle_harness_mount(false).unwrap();
        assert_eq!(shown(&s), Some((x1, Some(1))));
        s.cycle_harness_mount(false).unwrap();
        assert_eq!(shown(&s), Some((x1, Some(0))));
        // Enter places on MP1, with the window's position.
        let x2 = s.place_harness_on_mount().unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(hd::position(doc.get(x2).unwrap()), [10.0, 0.0, 0.0]);
        // Single slot placement skips the occupied MP1.
        s.harness_navigator.as_mut().unwrap().single_slot = true;
        s.selection3d = vec![x1];
        s.cycle_harness_mount(false).unwrap();
        assert_eq!(shown(&s), Some((x1, Some(1))));
        s.cycle_harness_mount(false).unwrap();
        assert_eq!(shown(&s), Some((x1, Some(1))));
    }
}
