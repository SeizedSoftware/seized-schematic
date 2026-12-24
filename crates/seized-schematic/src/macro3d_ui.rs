//! 3D macros in the application (T8.14, ADR-0131; spec P3D-044): saving the selected items of
//! the open layout space as a variant, and placing a variant onto a mounting surface turned
//! in 90° steps.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use seized_core::devices3d::Unit;
use seized_core::logic3d::{self as lg, Kind as LogicKind};
use seized_core::macro3d as m3d;
use seized_core::macros::{Kind, Variant};
use seized_core::object::{Object, ObjectId};
use seized_core::placement3d as p3;
use seized_geom::model3d::{Model, Quat, Rigid};
use seized_geom::view3d::{Vec3, v3};
use seized_store::macro_file::{self, NewVariant, SaveError};

use crate::state::AppState;

/// The inputs for 3D macros.
#[derive(Debug, Clone, PartialEq)]
pub struct Macro3dUi {
    /// The macro file (`.sschlm`).
    pub file: String,
    pub variant: char,
    pub description: String,
    pub overwrite: bool,
    /// Change rotation angle: 90° counter-clockwise steps, 0…3.
    pub steps: u8,
}

impl Default for Macro3dUi {
    fn default() -> Self {
        Macro3dUi {
            file: String::new(),
            variant: 'A',
            description: String::new(),
            overwrite: false,
            steps: 0,
        }
    }
}

/// A part's 3D macro read for placing its device (P3D-018).
#[derive(Debug, Clone)]
pub struct DeviceBody {
    pub body: Arc<seized_core::devices3d::Body>,
    /// The box around it, from the surface it stands on.
    pub size: (f64, f64, f64),
    pub(crate) models: Vec<(String, Arc<Model>)>,
}

impl DeviceBody {
    pub(crate) fn drawing(&self) -> seized_core::catalogue3d::Drawing<'_> {
        seized_core::catalogue3d::Drawing {
            body: &self.body,
            size: self.size,
        }
    }
}

/// A 3D macro variant as stored: its letter, its objects and the models they name.
pub(crate) struct Stored {
    pub letter: char,
    pub objects: Vec<seized_core::object::Object>,
    pub models: Vec<(String, Arc<Model>)>,
}

/// Reads variant `letter` (else the first one) of 3D macro `path`.
pub(crate) fn read_macro(path: &Path, letter: Option<char>) -> Result<Stored, String> {
    let letter = match letter {
        Some(l) => l,
        None => {
            let all = macro_file::variants(path)?;
            all.first().ok_or("The macro has no variant")?.letter
        }
    };
    let loaded = macro_file::load(path, letter)?;
    if loaded.variant.representation != Some(m3d::representation()) {
        return Err(format!("{} is no 3D macro", path.display()));
    }
    let mut models = Vec::new();
    for hash in p3::models(&loaded.objects) {
        let m = Arc::new(macro_file::model(path, &hash)?);
        models.push((hash, m));
    }
    Ok(Stored {
        letter,
        objects: loaded.objects,
        models,
    })
}

/// Reads variant `letter` (else the first one) of 3D macro `path` as a device's body.
pub(crate) fn read_body(path: &Path, letter: Option<char>) -> Result<DeviceBody, String> {
    let Stored {
        letter,
        objects,
        models,
    } = read_macro(path, letter)?;
    // Where each item stands relative to the handle, parents coming first.
    let mut at: HashMap<ObjectId, Rigid> = HashMap::new();
    let (mut lo, mut hi) = (
        v3(f64::MAX, f64::MAX, f64::MAX),
        v3(f64::MIN, f64::MIN, f64::MIN),
    );
    for o in objects.iter().filter(|o| p3::is_item(o)) {
        let above = o.parent.and_then(|p| at.get(&p)).copied();
        let t = above
            .unwrap_or(Rigid::IDENTITY)
            .then_inner(&p3::placement(o));
        at.insert(o.id, t);
        let hash = o.text(p3::MODEL_KEY);
        let Some((a, b)) = models
            .iter()
            .find(|(h, _)| h == hash)
            .and_then(|(_, m)| m.bounds())
        else {
            continue;
        };
        for k in 0..8 {
            let pick = |bit: u8, a: f64, b: f64| if k & bit == 0 { a } else { b };
            let p = t.apply(v3(pick(1, a.x, b.x), pick(2, a.y, b.y), pick(4, a.z, b.z)));
            lo = v3(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z));
            hi = v3(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z));
        }
    }
    if hi.x <= lo.x || hi.y <= lo.y || hi.z <= 0.0 {
        return Err(format!("{} draws nothing on its surface", path.display()));
    }
    // Always projected onto the surface it stands on (P3D-028).
    let handle = objects.iter().find_map(|o| {
        let above = at
            .get(&o.parent?)
            .filter(|_| lg::kind(o) == Some(LogicKind::Handle))?;
        let p = above.apply(p3::placement(o).translation);
        Some(seized_core::devices3d::BodyHandle {
            at: (p.x - lo.x, p.y - lo.y),
            permitted: lg::permitted_points(o),
        })
    });
    let name = path
        .file_stem()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    Ok(DeviceBody {
        body: Arc::new(seized_core::devices3d::Body {
            elements: objects,
            corner: (lo.x, lo.y),
            handle,
            source: (name, letter),
        }),
        size: (hi.x - lo.x, hi.y - lo.y, hi.z),
        models,
    })
}

impl AppState {
    /// The bodies of devices or parts `units` whose part has a 3D macro (P3D-018). One that cannot
    /// be read is named in the status line, and its device is a cuboid.
    pub fn device_bodies(&mut self, units: &[Unit]) -> HashMap<Unit, DeviceBody> {
        let mut out = HashMap::new();
        let Some(s) = self.session() else { return out };
        let macros: Vec<(Unit, (std::path::PathBuf, Option<char>))> = units
            .iter()
            .filter_map(|u| {
                let m = seized_core::part_macro::graphical(u.part(&s.doc)?)?;
                Some((*u, self.macro_location(&m)))
            })
            // The graphical macro of a part can be a 2D one, for the panel layout.
            .filter(|(_, (path, _))| Kind::of_path(path) == Some(Kind::Layout3d))
            .collect();
        let mut read: HashMap<_, Option<DeviceBody>> = HashMap::new();
        for (unit, at) in macros {
            let body = read
                .entry(at.clone())
                .or_insert_with(|| match read_body(&at.0, at.1) {
                    Ok(b) => Some(b),
                    Err(e) => {
                        self.status = e;
                        None
                    }
                });
            if let Some(b) = body {
                out.insert(unit, b.clone());
            }
        }
        out
    }

    /// The body of part `part` from its 3D macro; none without one that can be read.
    pub(crate) fn part_body(&self, part: &Object) -> Option<DeviceBody> {
        let m = seized_core::part_macro::graphical(part)?;
        let (path, letter) = self.macro_location(&m);
        let is_3d = Kind::of_path(&path) == Some(Kind::Layout3d);
        read_body(&path, letter).ok().filter(|_| is_3d)
    }

    /// Stores the models of `body` with the project.
    pub(crate) fn store_body(&mut self, body: &DeviceBody) -> Result<(), String> {
        let project = self.project_file()?;
        for (_, m) in &body.models {
            let hash = seized_store::models::store(&project, m)?;
            self.models3d.insert(hash, m.clone());
        }
        Ok(())
    }

    /// Save as 3D macro (P3D-044): items `ids` of the open layout space (all of them when
    /// none are given) as variant `ui.variant` of the macro file `ui.file`, relative to
    /// `handle`, with their models embedded. An existing variant is replaced only with
    /// `ui.overwrite`.
    pub fn save_3d_macro(&mut self, ids: &[ObjectId], handle: Vec3) -> Result<(), String> {
        let ui = self.macro3d_ui.clone();
        let space = self.view3d.layout_space.ok_or("Open a layout space")?;
        let handle = Rigid {
            translation: handle,
            rotation: Quat::IDENTITY,
        };
        self.write_3d_macro(
            space,
            ids,
            Path::new(ui.file.trim()),
            &handle,
            (ui.variant, &ui.description),
            ui.overwrite,
        )
    }

    /// Items `ids` of layout space `space` (all of them when none are given) as variant
    /// `variant` with `description` of macro file `path`, relative to `handle`, their models
    /// embedded; an existing variant replaced only with `overwrite` (P3D-044, ECM-055).
    pub fn write_3d_macro(
        &mut self,
        space: ObjectId,
        ids: &[ObjectId],
        path: &Path,
        handle: &Rigid,
        (letter, description): (char, &str),
        overwrite: bool,
    ) -> Result<(), String> {
        let name = path
            .file_stem()
            .map(|n| n.to_string_lossy().to_string())
            .filter(|n| !n.is_empty())
            .ok_or("Enter the macro file")?;
        if Kind::of_path(path) != Some(Kind::Layout3d) {
            return Err(format!(
                "A 3D macro file ends in .{}",
                Kind::Layout3d.extension()
            ));
        }
        let p = self.project.as_ref().ok_or("no project is open")?;
        let doc = &p.session.doc;
        let chosen: Vec<ObjectId> = if ids.is_empty() {
            doc.children(space)
                .filter(|o| p3::is_item(o) || o.class == seized_core::routing3d::PATH_CLASS)
                .map(|o| o.id)
                .collect()
        } else {
            ids.to_vec()
        };
        let elements = m3d::elements(doc, &chosen, handle)?;
        let mut models = Vec::new();
        for hash in p3::models(&elements) {
            let m = match self.models3d.get(&hash) {
                Some(m) => m.clone(),
                None => Arc::new(seized_store::models::load(&p.path, &hash)?),
            };
            models.push((hash, m));
        }
        let mut variant = Variant::new(letter);
        variant.representation = Some(m3d::representation());
        variant.description = description.trim().to_string();
        variant.source_project = p
            .path
            .file_stem()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let r = macro_file::save(
            path,
            NewVariant {
                name: &name,
                kind: Kind::Layout3d,
                variant: &variant,
                elements,
                dts: &Default::default(),
                page: None,
                preview: None,
            },
            overwrite,
        );
        match r {
            Ok(()) => macro_file::add_models(path, &models),
            Err(SaveError::Exists(l)) => {
                Err(format!("Variant {l} exists: tick Overwrite to replace it"))
            }
            Err(SaveError::Failed(e)) => Err(e),
        }
    }

    /// Insert 3D macro (P3D-044): variant `ui.variant` of `ui.file` onto mounting surface
    /// `surface` with its handle at `at`, turned `ui.steps` × 90°; its models stored in
    /// the project first, refused where it would collide (P3D-037).
    pub fn place_3d_macro(
        &mut self,
        surface: ObjectId,
        at: (f64, f64),
    ) -> Result<Vec<ObjectId>, String> {
        let ui = self.macro3d_ui.clone();
        let path = Path::new(ui.file.trim());
        let loaded = macro_file::load(path, ui.variant)?;
        if loaded.variant.representation != Some(m3d::representation()) {
            return Err(format!("{} is no 3D macro", path.display()));
        }
        let project = self
            .project
            .as_ref()
            .ok_or("no project is open")?
            .path
            .clone();
        for hash in p3::models(&loaded.objects) {
            if self.models3d.contains_key(&hash)
                || seized_store::models::load(&project, &hash).is_ok()
            {
                continue;
            }
            let m = macro_file::model(path, &hash)?;
            seized_store::models::store(&project, &m)?;
            self.models3d.insert(hash, Arc::new(m));
        }
        let name = path
            .file_stem()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let s = doc
            .get(surface)
            .ok_or("the mounting surface no longer exists")?;
        let (ids, mut changes) =
            m3d::place(doc, &loaded.objects, s, at, ui.steps, (&name, ui.variant))?;
        // MFG-025: the macro's busbars make copper bundles of their own.
        if let Some(space) = self.view3d.layout_space {
            seized_core::copper::rebundle(doc, space, &mut changes);
        }
        self.refuse_collisions(&changes)?;
        let label = self.i18n.tr("Insert 3D macro").to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit(&label, changes)
            .map_err(|e| e.to_string())?;
        Ok(ids)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use seized_core::logic3d as lg;
    use seized_core::mechanics3d::{EnclosureType, LengthKind};
    use seized_core::object::ObjectId;
    use seized_core::placement3d as p3;
    use seized_geom::view3d::Vec3;

    #[test]
    fn two_variants_under_one_name_and_b_placed_in_another_project() {
        // P3D-044 AC through the application: variants A and B saved under one name, an
        // existing variant refused without Overwrite, B placed turned twice into a second
        // project, which gets the model.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = crate::actions::tests::test_state(tmp.path());
        let a = tmp.path().join("a");
        std::fs::create_dir_all(&a).unwrap();
        s.create_project(&a, "A").unwrap();
        let space = s.new_layout_space().unwrap();
        let panel = s.place_free_panel(space, (600.0, 800.0, 3.0)).unwrap();
        let doc = &s.session().unwrap().doc;
        let surface = crate::devices3d_ui::surfaces(doc, space)[0].0;
        let file = tmp.path().join("macros").join("Rail.sschlm");
        s.macro3d_ui.file = file.display().to_string();
        s.open_layout_space(space).unwrap();
        for (letter, end) in [('A', (300.0, 0.0)), ('B', (0.0, 150.0))] {
            let rail = s
                .place_length_item(
                    surface,
                    LengthKind::MountingRail,
                    (35.0, 7.5),
                    ((0.0, 0.0), end),
                )
                .unwrap();
            s.macro3d_ui.variant = letter;
            s.save_3d_macro(&[rail], Vec3::default()).unwrap();
            s.delete_items_3d(&[rail]).unwrap();
        }
        let letters: Vec<char> = seized_store::macro_file::variants(&file)
            .unwrap()
            .iter()
            .map(|v| v.letter)
            .collect();
        assert_eq!(letters, ['A', 'B']);
        // Saving B again asks first.
        s.macro3d_ui.variant = 'B';
        let e = s.save_3d_macro(&[panel], Vec3::default()).unwrap_err();
        assert!(e.contains("Overwrite"), "{e}");
        // Into project B: its own panel, the macro placed turned twice.
        let b = tmp.path().join("b");
        std::fs::create_dir_all(&b).unwrap();
        s.create_project(&b, "B").unwrap();
        s.models3d.clear();
        let space_b = s.new_layout_space().unwrap();
        s.place_enclosure(space_b, (800.0, 300.0, 1000.0), EnclosureType::Component)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let surface_b = crate::devices3d_ui::surfaces(doc, space_b)[0].0;
        s.macro3d_ui.steps = 2;
        let placed = s.place_3d_macro(surface_b, (100.0, 200.0)).unwrap();
        assert_eq!(placed.len(), 1);
        let doc = &s.session().unwrap().doc;
        let hash = doc.get(placed[0]).unwrap().text(p3::MODEL_KEY).to_string();
        let project = s.project.as_ref().unwrap().path.clone();
        assert!(seized_store::models::load(&project, &hash).is_ok());
    }

    /// A device whose part has a 3D macro of two rails saved round their middle, with a
    /// handle at the middle of the lower one that may go to the mounting point "Clip" only;
    /// and the macro's file.
    pub(crate) fn device_with_macro(
        s: &mut crate::state::AppState,
        dir: &std::path::Path,
        on: ObjectId,
    ) -> (ObjectId, std::path::PathBuf) {
        use seized_core::command::Change;
        use seized_core::value::Value;
        use seized_core::{function_template as ft, part_macro as pm, parts};
        let rails = [0.0, 60.0].map(|y| {
            s.place_length_item(
                on,
                LengthKind::MountingRail,
                (35.0, 7.5),
                ((100.0, 200.0 + y), (180.0, 200.0 + y)),
            )
            .unwrap()
        });
        let file = dir.join("macros").join("Relay.sschlm");
        s.macro3d_ui.file = file.display().to_string();
        // The panel is 3 mm thick; the rails lie at 182.5 to 277.5 across.
        // A handle of its own at the middle of the lower rail, for one mounting point only.
        let half = Vec3 {
            x: 40.0,
            y: 17.5,
            z: 7.5,
        };
        let handle = lg::handle(rails[0], "", &seized_core::edit3d::shift(half));
        let mut c = vec![Change::Insert(handle.clone())];
        c.extend(lg::set_permitted_points(
            handle.id,
            Some(&["Clip".to_string()]),
        ));
        s.commit_3d("handle", c).unwrap();
        s.save_3d_macro(
            &rails,
            Vec3 {
                x: 140.0,
                y: 230.0,
                z: 3.0,
            },
        )
        .unwrap();
        s.delete_items_3d(&rails).unwrap();
        s.create_parts_database(&dir.join("Parts")).unwrap();
        let db = s.parts.as_mut().unwrap();
        let (part, c) = parts::new_part(&db.session.doc, db.root, "K", "").unwrap();
        db.session.commit("p", vec![c]).unwrap();
        let definition = seized_core::panel_layout::PLACEMENT;
        let (_, c) = ft::add(&db.session.doc, part, definition).unwrap();
        let macro_file = Value::Text(file.display().to_string());
        db.session
            .commit(
                "t",
                vec![c, Change::set(part, pm::GRAPHICAL_KEY, macro_file)],
            )
            .unwrap();
        let device = s.generate_device("K", "", &[], false).unwrap()[0];
        (device, file)
    }

    #[test]
    fn a_device_is_placed_as_the_3d_macro_of_its_part_draws_it() {
        // P3D-018, PART-014: two items saved round a handle in their middle.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = crate::actions::tests::test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let space = s.new_layout_space().unwrap();
        s.place_free_panel(space, (600.0, 800.0, 3.0)).unwrap();
        let surface = |s: &crate::state::AppState| {
            crate::devices3d_ui::surfaces(&s.session().unwrap().doc, space)[0].0
        };
        let on = surface(&s);
        let (device, file) = device_with_macro(&mut s, tmp.path(), on);
        let bodies = s.device_bodies(&[device.into()]);
        assert_eq!(
            bodies[&device.into()].size,
            (80.0, 95.0, 7.5),
            "{}",
            s.status
        );
        let at = (300.0, 400.0);
        let none = (0.0, 0.0, 0.0);
        let placed = s
            .place_devices_3d(on, &[device], at, &Default::default(), |_| none)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let item = doc.get(placed[0]).unwrap();
        let below: Vec<_> = doc.children(item.id).filter(|o| p3::is_item(o)).collect();
        assert_eq!((placed.len(), below.len()), (1, 1), "one device");
        let tag = seized_core::identifier::Block::Device.key();
        assert!(!item.text(tag).is_empty());
        assert_eq!(item.text(tag), doc.get(device).unwrap().text(tag));
        // Its lower left corner is where it was put.
        let mut corners: Vec<Vec3> = [item, below[0]]
            .map(|o| p3::world(doc, o).translation)
            .to_vec();
        corners.sort_by(|a, b| a.y.total_cmp(&b.y));
        let want = [(300.0, 400.0), (300.0, 460.0)];
        for (c, (x, y)) in corners.iter().zip(want) {
            assert!((c.x - x).abs() < 1e-6 && (c.y - y).abs() < 1e-6, "{c:?}");
        }
        // Held by the handle of the macro.
        let held = bodies[&device.into()].body.handle.clone().unwrap();
        assert_eq!(
            (held.at, held.permitted),
            ((40.0, 17.5), Some(vec!["Clip".into()]))
        );
        let a = seized_core::arrange3d::Arrangement {
            graphical: true,
            ..Default::default()
        };
        let other = s
            .place_devices_3d(on, &[device], (140.0, 617.5), &a, |_| none)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let lowest = doc
            .subtree(other[0])
            .into_iter()
            .filter_map(|id| doc.get(id).filter(|o| p3::is_item(o)))
            .map(|o| p3::world(doc, o).translation)
            .min_by(|a, b| a.y.total_cmp(&b.y))
            .unwrap();
        assert!((lowest.x - 100.0).abs() < 1e-6 && (lowest.y - 600.0).abs() < 1e-6);
        // P3D-041: turned and drawn anew, it keeps its place and stays one device.
        let corner = |s: &crate::state::AppState, id: ObjectId| {
            let doc = &s.session().unwrap().doc;
            let o = doc.get(id).unwrap();
            let c = p3::world(doc, o).then_inner(&p3::corner(o).unwrap());
            (c.translation, doc.subtree(id).len())
        };
        let at = corner(&s, placed[0]).0;
        let axis = at + seized_geom::view3d::v3(0.0, 0.0, 1.0);
        s.rotate_3d(&placed, &[], at, axis, 90.0).unwrap();
        let before = corner(&s, placed[0]);
        s.update_placements(&placed).unwrap();
        let after = corner(&s, placed[0]);
        assert!((after.0 - before.0).length() < 1e-6 && after.1 == before.1);
        // Without its macro file it is a cuboid of the given dimensions, and that is said.
        let bytes = std::fs::read(&file).unwrap();
        std::fs::remove_file(&file).unwrap();
        s.status.clear();
        let cuboid = s
            .place_devices_3d(on, &[device], (50.0, 50.0), &Default::default(), |_| {
                (40.0, 60.0, 50.0)
            })
            .unwrap();
        assert!(s.status.contains("Relay"), "{}", s.status);
        let doc = &s.session().unwrap().doc;
        let bounds = s.item_bounds(doc, doc.get(cuboid[0]).unwrap()).unwrap();
        assert_eq!(bounds.1.x, 40.0);
        assert!(s.update_placements(&cuboid).unwrap_err().contains("(K)"));
        // With the macro back, the update draws it.
        std::fs::write(&file, bytes).unwrap();
        let before = corner(&s, cuboid[0]).0;
        s.ask_update_placements(&cuboid).unwrap();
        let asked = s.tools3d.updating.take().unwrap();
        s.update_placements(&asked).unwrap();
        let (after, drawn) = corner(&s, cuboid[0]);
        assert!((after - before).length() < 1e-6);
        assert_eq!(drawn, corner(&s, placed[0]).1);
    }
}
