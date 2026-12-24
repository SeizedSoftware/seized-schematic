//! 3D macros in the application (T8.14, ADR-0131; spec P3D-044): saving items of the open
//! layout space as a variant with its handle and picture, and placing a variant held by one
//! of its handles onto a mounting surface.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use seized_core::arrange3d as ar;
use seized_core::command::Change;
use seized_core::devices3d::Unit;
use seized_core::logic3d::{self as lg, Kind as LogicKind};
use seized_core::macro3d as m3d;
use seized_core::macros::{Kind, Variant};
use seized_core::object::{Object, ObjectId};
use seized_core::placeholder;
use seized_core::placement3d as p3;
use seized_geom::drawn::{Drawn, Placed};
use seized_geom::model3d::{Model, Rigid};
use seized_geom::view3d::{Camera, Vec3, v3};
use seized_store::macro_file::{self, NewVariant, SaveError};

use crate::macro_ui::SaveMacroDialog;
use crate::state::{AppState, Dialog};

/// What the Save as dialog of a 3D macro saves (P3D-044).
#[derive(Debug, Clone, PartialEq)]
pub struct Saved3d {
    pub space: ObjectId,
    /// All items of the layout space when none are named.
    pub items: Vec<ObjectId>,
    /// In the layout space; projected onto the area the macro is placed on when it is saved.
    pub handle: Vec3,
}

/// The variant of a 3D macro that follows the mouse until it is given up (P3D-044).
#[derive(Debug, Clone)]
pub struct MacroInHand {
    pub path: PathBuf,
    pub letter: char,
    /// Every variant of the file with its description.
    pub variants: Vec<(char, String)>,
    pub body: DeviceBody,
    /// Its handle, turn and offset.
    pub arrangement: ar::Arrangement,
}

impl MacroInHand {
    pub(crate) fn footprint(&self) -> ar::Footprint {
        ar::Footprint {
            size: (self.body.size.0, self.body.size.1),
            graphical: self.body.body.handle.as_ref().map(|h| h.at),
            clearances: [0.0; 4],
        }
    }

    /// Where the point it was saved relative to lies when it is held at `at` of a surface as
    /// `a` says, in the surface's coordinates.
    pub(crate) fn frame(&self, at: (f64, f64), a: &ar::Arrangement) -> Option<Rigid> {
        let corner = ar::row(&[self.footprint()], at, a).pop()?;
        let (x, y) = self.body.body.corner;
        Some(corner.then_inner(&seized_core::edit3d::shift(v3(-x, -y, 0.0))))
    }
}

/// A part's 3D macro read for placing its device (P3D-018).
#[derive(Debug, Clone)]
pub struct DeviceBody {
    pub body: Arc<seized_core::devices3d::Body>,
    /// The box around it, from the surface it stands on.
    pub size: (f64, f64, f64),
    pub(crate) models: Vec<(String, Arc<Model>)>,
    /// The box of each item: where it stands relative to the point the macro was saved
    /// relative to, and its corners there.
    pub(crate) boxes: Vec<(Rigid, Vec3, Vec3)>,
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
    let at = standing(&objects);
    let boxes = item_boxes(&objects, &at, &models);
    let (lo, hi) = around(&boxes).unwrap_or_default();
    if hi.x <= lo.x || hi.y <= lo.y || hi.z <= 0.0 {
        return Err(format!("{} draws nothing on its surface", path.display()));
    }
    // Always projected onto the surface it stands on (P3D-028).
    let own = objects.iter().find_map(|o| {
        let above = at
            .get(&o.parent?)
            .filter(|_| lg::kind(o) == Some(LogicKind::Handle))?;
        let p = above.apply(p3::placement(o).translation);
        Some(seized_core::devices3d::BodyHandle {
            at: (p.x - lo.x, p.y - lo.y),
            permitted: lg::permitted_points(o),
        })
    });
    // Without a handle of its own, the point it was saved relative to.
    let handle = own.unwrap_or(seized_core::devices3d::BodyHandle {
        at: (-lo.x, -lo.y),
        permitted: None,
    });
    let name = path
        .file_stem()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    Ok(DeviceBody {
        body: Arc::new(seized_core::devices3d::Body {
            elements: objects,
            corner: (lo.x, lo.y),
            handle: Some(handle),
            source: (name, letter),
        }),
        size: (hi.x - lo.x, hi.y - lo.y, hi.z),
        models,
        boxes,
    })
}

/// Where each item among stored `objects` stands relative to the handle, parents coming first.
fn standing(objects: &[Object]) -> HashMap<ObjectId, Rigid> {
    let mut at: HashMap<ObjectId, Rigid> = HashMap::new();
    for o in objects.iter().filter(|o| p3::is_item(o)) {
        let above = o.parent.and_then(|p| at.get(&p)).copied();
        let above = above.unwrap_or(Rigid::IDENTITY);
        at.insert(o.id, above.then_inner(&p3::placement(o)));
    }
    at
}

/// The boxes of the items with a model among `objects`, standing at `at`.
fn item_boxes(
    objects: &[Object],
    at: &HashMap<ObjectId, Rigid>,
    models: &[(String, Arc<Model>)],
) -> Vec<(Rigid, Vec3, Vec3)> {
    let bounds = |o: &Object| {
        let hash = o.text(p3::MODEL_KEY);
        models.iter().find(|(h, _)| h == hash)?.1.bounds()
    };
    objects
        .iter()
        .filter_map(|o| at.get(&o.id).zip(bounds(o)))
        .map(|(t, (lo, hi))| (*t, lo, hi))
        .collect()
}

/// The box around `boxes`; none without any.
fn around(boxes: &[(Rigid, Vec3, Vec3)]) -> Option<(Vec3, Vec3)> {
    let corners = boxes.iter().flat_map(|(t, a, b)| {
        (0..8).map(move |k| {
            let pick = |bit: u8, a: f64, b: f64| if k & bit == 0 { a } else { b };
            t.apply(v3(pick(1, a.x, b.x), pick(2, a.y, b.y), pick(4, a.z, b.z)))
        })
    });
    corners.fold(None, |sum, p| {
        let (lo, hi) = sum.unwrap_or((p, p));
        Some((
            v3(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z)),
            v3(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z)),
        ))
    })
}

/// How large the picture of a 3D macro is, in pixels.
const PICTURE: (u32, u32) = (560, 396);
/// The handle in the picture and in the 3D view.
const HANDLE_COLOR: [f32; 4] = [0.9, 0.47, 0.0, 1.0];

/// The picture of stored `objects` with their `models` from the south-west, the handle as an
/// orange cuboid.
fn picture(objects: &[Object], models: &[(String, Arc<Model>)]) -> Result<Vec<u8>, String> {
    let at = standing(objects);
    let boxes = item_boxes(objects, &at, models);
    let (lo, hi) = around(&boxes).ok_or("nothing to draw")?;
    let half = (hi - lo).length() / 80.0;
    let handle = Model::cuboid(v3(-half, -half, -half), v3(half, half, half));
    let mut placed = vec![Placed {
        model: Arc::new(Drawn::new(&handle)),
        at: Rigid::IDENTITY,
        color: HANDLE_COLOR,
        own_colors: false,
    }];
    for o in objects {
        let model = models.iter().find(|(h, _)| h == o.text(p3::MODEL_KEY));
        let Some((t, (_, m))) = at.get(&o.id).zip(model) else {
            continue;
        };
        placed.push(Placed {
            model: Arc::new(Drawn::new(m)),
            at: *t,
            color: crate::import3d_ui::ITEM_COLOR,
            own_colors: true,
        });
    }
    let mut camera = Camera::default();
    camera.fit(lo, hi, (f64::from(PICTURE.0), f64::from(PICTURE.1)));
    let img = seized_io::raster3d::render(&[], &placed, &camera, PICTURE, [[1.0; 4]; 2]);
    seized_io::raster3d::png(&img)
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

    /// The Save as dialog for the selected items of the open layout space, for all of them when
    /// none are selected (P3D-044): the file and the variant used last, the handle at the upper
    /// left corner of the first item.
    pub fn ask_save_3d_macro(&mut self) -> Result<(), String> {
        let space = self.mouse_space().ok_or("Open a layout space")?;
        let items = self.selected_items_3d();
        let handle = self.macro_handle_3d(space, &items, None)?.translation;
        let last = self.last_macro3d.as_ref();
        let (dir, name) = match last {
            Some((path, _)) => (path.parent(), path.file_stem()),
            None => (None, None),
        };
        self.dialog = Some(Dialog::SaveMacro(Box::new(SaveMacroDialog {
            dir: dir.unwrap_or(&self.macros_dir).display().to_string(),
            name: name.map_or(String::new(), |n| n.to_string_lossy().to_string()),
            letter: last.map_or('A', |(_, letter)| *letter),
            representation: m3d::representation(),
            space: Some(Saved3d {
                space,
                items,
                handle,
            }),
            ..SaveMacroDialog::new(Kind::Layout3d)
        })));
        Ok(())
    }

    /// The items a macro of `items` of layout space `space` holds: those, else all of it, each
    /// time with the routing paths and the placeholder objects that go with them.
    fn macro_items_3d(&self, space: ObjectId, items: &[ObjectId]) -> Vec<ObjectId> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        if items.is_empty() {
            let whole = doc.children(space).filter(|o| {
                p3::is_item(o)
                    || o.class == seized_core::routing3d::PATH_CLASS
                    || placeholder::is(o)
            });
            return whole.map(|o| o.id).collect();
        }
        let inside: std::collections::HashSet<ObjectId> =
            items.iter().flat_map(|id| doc.subtree(*id)).collect();
        let bound = doc.children(space).filter(|o| {
            let data = || placeholder::Data::of(o);
            placeholder::is(o)
                && !items.contains(&o.id)
                && data().objects.iter().any(|id| inside.contains(id))
        });
        items.iter().copied().chain(bound.map(|o| o.id)).collect()
    }

    /// The frame a macro of `items` (all of `space` without any) is saved relative to, its
    /// handle at `at` or at the first item's upper left corner (P3D-044).
    fn macro_handle_3d(
        &self,
        space: ObjectId,
        items: &[ObjectId],
        at: Option<Vec3>,
    ) -> Result<Rigid, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let items = self.macro_items_3d(space, items);
        let mut items = items.iter().filter_map(|id| doc.get(*id));
        let first = items
            .find(|o| p3::is_item(o))
            .ok_or("Select the items the macro holds")?;
        // An assembly has no shape of its own: the box around what it holds.
        let bounds = self.item_bounds(doc, first).or_else(|| {
            let here = p3::world(doc, first).inverse();
            let below = doc.subtree(first.id).into_iter().filter_map(|id| {
                let o = doc.get(id).filter(|o| p3::is_item(o))?;
                let (lo, hi) = self.item_bounds(doc, o)?;
                Some((here.then_inner(&p3::world(doc, o)), lo, hi))
            });
            around(&below.collect::<Vec<_>>())
        });
        Ok(m3d::handle_frame(
            doc,
            first,
            bounds.unwrap_or_default(),
            at,
        ))
    }

    /// Saves what the Save as dialog `d` of a 3D macro shows (P3D-044), and notes on the layout
    /// space of a macro project what it was saved as. An existing variant is replaced only with
    /// `overwrite`.
    pub(crate) fn save_3d_macro(
        &mut self,
        d: &SaveMacroDialog,
        overwrite: bool,
    ) -> Result<(), SaveError> {
        let failed = SaveError::Failed;
        let from = d
            .space
            .clone()
            .ok_or_else(|| failed("Open a layout space".into()))?;
        let path = macro_file::path_of(Path::new(d.dir.trim()), d.name.trim(), Kind::Layout3d);
        let handle = self
            .macro_handle_3d(from.space, &from.items, Some(from.handle))
            .map_err(failed)?;
        let variant = self.write_3d_macro(
            from.space,
            &from.items,
            &path,
            &handle,
            (d.letter, &d.description),
            overwrite,
        )?;
        if self.is_macro_project() {
            // As the generation of macros names it: below the macros folder.
            let name = path.strip_prefix(&self.macros_dir).unwrap_or(&path);
            let name = name.with_extension("").display().to_string();
            let changes = self.session().and_then(|s| {
                let o = s.doc.get(from.space)?;
                let name = name.replace('\\', "/");
                Some(m3d::space::note(o, &name, &variant, Some(from.handle)))
            });
            // Its source project is the program's, not a typed property.
            self.commit_sizes_3d("Save as 3D macro", changes.unwrap_or_default())
                .map_err(failed)?;
        }
        self.status = format!(
            "{} {} ({})",
            self.i18n.tr("Saved macro"),
            path.display(),
            d.letter
        );
        self.last_macro3d = Some((path, d.letter));
        Ok(())
    }

    /// Layout space `space` of a macro project as variant `letter` with `description` of macro
    /// file `path`, its handle where it was defined last (P3D-044: automatic generation), and
    /// the changes noting on it what macro `name` it is.
    pub(crate) fn generate_3d_macro(
        &mut self,
        space: ObjectId,
        path: &Path,
        name: &str,
        (letter, description): (char, &str),
        overwrite: bool,
    ) -> Result<Vec<Change>, SaveError> {
        let doc = |s: &AppState| s.session().and_then(|s| s.doc.get(space).cloned());
        let o = doc(self).ok_or_else(|| SaveError::Failed("no project is open".into()))?;
        let handle = self
            .macro_handle_3d(space, &[], m3d::space::handle(&o))
            .map_err(SaveError::Failed)?;
        let variant =
            self.write_3d_macro(space, &[], path, &handle, (letter, description), overwrite)?;
        // P3D-002: the further names of its Macro definition stay as they are.
        Ok(match m3d::space::name(&o) == name {
            true => m3d::space::note(&o, name, &variant, None),
            false => Vec::new(),
        })
    }

    /// Items `ids` of layout space `space` (all of them when none are given) as variant
    /// `variant` with `description` of macro file `path`, relative to `handle`, with their
    /// models and a picture; an existing variant replaced only with `overwrite` (P3D-044,
    /// ECM-055).
    pub fn write_3d_macro(
        &mut self,
        space: ObjectId,
        ids: &[ObjectId],
        path: &Path,
        handle: &Rigid,
        (letter, description): (char, &str),
        overwrite: bool,
    ) -> Result<Variant, SaveError> {
        let failed = |e: &str| SaveError::Failed(e.into());
        let chosen = self.macro_items_3d(space, ids);
        let p = self
            .project
            .as_ref()
            .ok_or_else(|| failed("no project is open"))?;
        let elements = m3d::elements(&p.session.doc, &chosen, handle).map_err(SaveError::Failed)?;
        let mut models = Vec::new();
        for hash in p3::models(&elements) {
            let m = match self.models3d.get(&hash) {
                Some(m) => m.clone(),
                None => {
                    Arc::new(seized_store::models::load(&p.path, &hash).map_err(SaveError::Failed)?)
                }
            };
            models.push((hash, m));
        }
        let mut variant = Variant::new(letter);
        variant.description = description.trim().to_string();
        let version = p
            .session
            .doc
            .get(space)
            .map(|o| o.text(m3d::space::VERSION_KEY));
        variant.version = version.unwrap_or_default().to_string();
        variant.source_project = p
            .path
            .file_stem()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        self.store_3d_macro(path, elements, &models, variant, overwrite)
    }

    /// Writes `elements` with their `models` and a picture as `variant` of macro file `path`;
    /// an existing variant replaced only with `overwrite`. Gives back the variant as written.
    pub(crate) fn store_3d_macro(
        &mut self,
        path: &Path,
        elements: Vec<Object>,
        models: &[(String, Arc<Model>)],
        mut variant: Variant,
        overwrite: bool,
    ) -> Result<Variant, SaveError> {
        let name = path
            .file_stem()
            .map(|n| n.to_string_lossy().to_string())
            .filter(|n| !n.is_empty() && Kind::of_path(path) == Some(Kind::Layout3d))
            .ok_or_else(|| SaveError::Failed("Enter a file name".into()))?;
        variant.representation = Some(m3d::representation());
        // As with 2D macros: saved without a picture when it cannot be drawn.
        let preview = picture(&elements, models).ok();
        macro_file::save(
            path,
            NewVariant {
                name: &name,
                kind: Kind::Layout3d,
                variant: &variant,
                elements,
                dts: &Default::default(),
                page: None,
                preview: preview.as_deref(),
            },
            overwrite,
        )?;
        macro_file::add_models(path, models).map_err(SaveError::Failed)?;
        self.macro_file_changed(path);
        Ok(variant)
    }

    /// Variant `letter` of 3D macro `path` follows the mouse over the open layout space until it
    /// is given up (P3D-044): each click on a mounting surface inserts it. Another variant of
    /// the macro in hand keeps its handle and turn.
    pub fn hold_3d_macro(&mut self, path: &Path, letter: char) -> Result<(), String> {
        self.mouse_space()
            .ok_or("Open a layout space in the layout space navigator")?;
        let body = read_body(path, Some(letter))?;
        let variants = macro_file::variants(path)?;
        let variants = variants.into_iter().map(|v| (v.letter, v.description));
        let before = self.tools3d.macro_in_hand.take();
        let arrangement = before.filter(|m| m.path == path).map_or(
            ar::Arrangement {
                graphical: true,
                ..Default::default()
            },
            |m| m.arrangement,
        );
        let m = MacroInHand {
            path: path.to_path_buf(),
            letter,
            variants: variants.collect(),
            body,
            arrangement,
        };
        self.last_macro3d = Some((path.to_path_buf(), letter));
        self.place_in_hand_3d(m);
        Ok(())
    }

    /// Inserts the 3D macro in hand onto mounting surface `surface`, the point it was saved
    /// relative to at `frame` there (P3D-044): its models stored in the project first, its
    /// devices numbered in the insertion mode, refused where it would collide (P3D-037). A
    /// value set is asked for its placeholder objects as on a page (MAC-004).
    pub(crate) fn insert_3d_macro(
        &mut self,
        surface: ObjectId,
        frame: &Rigid,
    ) -> Result<Vec<ObjectId>, String> {
        let m = self.tools3d.macro_in_hand.as_ref();
        let body = m.ok_or("no macro is being placed")?.body.clone();
        self.store_body(&body)?;
        let mode = self.copy_mode();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let s = doc
            .get(surface)
            .ok_or("the mounting surface no longer exists")?;
        let (name, letter) = &body.body.source;
        let (ids, changes) = m3d::place_at(doc, &body.body.elements, s, frame, (name, *letter))?;
        let mut objects: Vec<Object> = changes
            .into_iter()
            .filter_map(|c| match c {
                Change::Insert(o) => Some(o),
                _ => None,
            })
            .collect();
        seized_core::layout_space::renumber(doc, &[], &mut objects, mode);
        let with_sets = objects
            .iter()
            .filter(|o| placeholder::is(o) && !placeholder::Data::of(o).sets.is_empty());
        let placeholders: Vec<ObjectId> = with_sets.map(|o| o.id).collect();
        let mut changes: Vec<Change> = objects.into_iter().map(Change::Insert).collect();
        // MFG-025: the macro's busbars make copper bundles of their own.
        if let Some(space) = self.view3d.layout_space {
            seized_core::copper::rebundle(doc, space, &mut changes);
        }
        self.refuse_collisions(&changes)?;
        self.commit_3d("Insert 3D macro", changes)?;
        let asks = seized_core::macro_box::VALUE_SETS_WINDOW_SETTING;
        if !placeholders.is_empty() && self.settings.bool(asks) {
            self.ask_assign_value_set(placeholders)?;
        }
        Ok(ids)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use seized_core::mechanics3d::{EnclosureType, LengthKind};

    /// Saves items `ids` of the open layout space as variant `letter` of 3D macro `file`,
    /// relative to `handle` as it is.
    pub(crate) fn save_as(
        s: &mut crate::state::AppState,
        ids: &[ObjectId],
        file: &std::path::Path,
        letter: char,
        handle: Vec3,
    ) {
        let space = s.view3d.layout_space.unwrap();
        let handle = seized_core::edit3d::shift(handle);
        s.write_3d_macro(space, ids, file, &handle, (letter, ""), false)
            .unwrap();
    }

    #[test]
    fn two_variants_under_one_name_and_b_placed_in_another_project() {
        // P3D-044 AC through the application: variants A and B saved under one name from the
        // Save as dialog, an existing variant overwritten only when confirmed, B held by its
        // handle and turned twice in a second project, which gets the model.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = crate::actions::tests::test_state(tmp.path());
        let a = tmp.path().join("a");
        std::fs::create_dir_all(&a).unwrap();
        s.create_project(&a, "A").unwrap();
        s.macros_dir = tmp.path().join("macros");
        let space = s.new_layout_space().unwrap();
        s.place_free_panel(space, (600.0, 800.0, 3.0)).unwrap();
        let surface = crate::devices3d_ui::surfaces(&s.session().unwrap().doc, space)[0].0;
        s.open_layout_space(space).unwrap();
        let ask = |s: &mut crate::state::AppState| {
            s.ask_save_3d_macro().unwrap();
            let Some(Dialog::SaveMacro(d)) = s.dialog.take() else {
                panic!("no dialog");
            };
            d
        };
        let mut handles = Vec::new();
        for (letter, end) in [('A', (300.0, 100.0)), ('B', (100.0, 250.0))] {
            let ends = ((100.0, 100.0), end);
            let kind = LengthKind::MountingRail;
            let rail = s.place_length_item(surface, kind, (35.0, 7.5), ends);
            let rail = rail.unwrap();
            s.selection3d = vec![rail];
            let mut d = ask(&mut s);
            // The folder and the name of the last one.
            assert_eq!(d.name, if letter == 'A' { "" } else { "Rail" });
            // Define handle: the dialog waits, and returns with the point or without one.
            let own = d.space.as_ref().unwrap().handle;
            s.define_macro_handle((*d).clone());
            assert!(s.macro_dialog_pending.is_some() && s.dialog.is_none());
            s.macro_handle_picked_3d(v3(1.0, 2.0, 3.0));
            let Some(Dialog::SaveMacro(picked)) = s.dialog.take() else {
                panic!("no dialog");
            };
            assert_eq!(picked.space.unwrap().handle, v3(1.0, 2.0, 3.0));
            s.define_macro_handle((*d).clone());
            s.cancel_tool3d();
            let Some(Dialog::SaveMacro(kept)) = s.dialog.take() else {
                panic!("no dialog");
            };
            assert_eq!(kept.space.unwrap().handle, own);
            d.name = "Rail".into();
            d.letter = letter;
            handles.push(d.space.as_ref().unwrap().handle);
            s.save_macro(&d, false).unwrap();
            if letter == 'B' {
                let again = s.save_macro(&d, false).unwrap_err();
                assert_eq!(again, SaveError::Exists('B'));
                s.save_macro(&d, true).unwrap();
            }
            s.delete_items_3d(&[rail]).unwrap();
        }
        let file = tmp.path().join("macros").join("Rail.sschlm");
        let letters = macro_file::variants(&file).unwrap();
        let letters: Vec<char> = letters.iter().map(|v| v.letter).collect();
        assert_eq!(letters, ['A', 'B']);
        // With a picture, the handle at the upper left corner on the panel's front.
        assert!(macro_file::preview(&file, 'A').is_some_and(|png| png.starts_with(b"\x89PNG")));
        let front = |p: Vec3| (p.x.round(), p.y.round(), p.z.round());
        assert_eq!(
            handles.into_iter().map(front).collect::<Vec<_>>(),
            [(100.0, 118.0, 3.0), (83.0, 250.0, 3.0)]
        );
        // Into project B.
        let b = tmp.path().join("b");
        std::fs::create_dir_all(&b).unwrap();
        s.create_project(&b, "B").unwrap();
        s.models3d.clear();
        let space_b = s.new_layout_space().unwrap();
        s.place_enclosure(space_b, (800.0, 300.0, 1000.0), EnclosureType::Component)
            .unwrap();
        let surface_b = crate::devices3d_ui::surfaces(&s.session().unwrap().doc, space_b)[0].0;
        s.open_layout_space(space_b).unwrap();
        s.insert_macro(&file, 'B').unwrap();
        s.rotate_quarter_3d().unwrap();
        s.rotate_quarter_3d().unwrap();
        let m = s.tools3d.macro_in_hand.clone().unwrap();
        assert_eq!(m.arrangement.angle, 180.0);
        let frame = m.frame((300.0, 400.0), &m.arrangement).unwrap();
        // Held by the point it was saved relative to.
        let p = frame.translation;
        assert!((p.x - 300.0).abs() < 1e-6 && (p.y - 400.0).abs() < 1e-6);
        // Held by its middle, that lies where the mouse is.
        let middle = ar::Arrangement {
            handle: ar::Handle { column: 1, row: 1 },
            graphical: false,
            ..m.arrangement
        };
        let by_middle = m.frame((300.0, 400.0), &middle).unwrap();
        let (x, y) = m.body.body.corner;
        let c = by_middle.apply(v3(x + m.body.size.0 / 2.0, y + m.body.size.1 / 2.0, 0.0));
        assert!((c.x - 300.0).abs() < 1e-6 && (c.y - 400.0).abs() < 1e-6);
        let placed = s.insert_3d_macro(surface_b, &frame).unwrap();
        assert_eq!(placed.len(), 1);
        let doc = &s.session().unwrap().doc;
        let hash = doc.get(placed[0]).unwrap().text(p3::MODEL_KEY).to_string();
        let project = s.project.as_ref().unwrap().path.clone();
        assert!(seized_store::models::load(&project, &hash).is_ok());
    }

    #[test]
    fn a_macro_projects_layout_space_notes_what_it_was_saved_as() {
        // P3D-044: the placeholder object of an item goes with it, and the values its set
        // gives are asked for once the macro is placed; the layout space of a macro project
        // knows its macro.
        use seized_core::placeholder::{self as ph, Data};
        let tmp = tempfile::tempdir().unwrap();
        let mut s = crate::actions::tests::test_state(tmp.path());
        s.create_project(tmp.path(), "M").unwrap();
        s.macros_dir = tmp.path().join("macros");
        let kind = seized_core::macro_box::PROJECT_TYPE_SETTING;
        s.set_setting(kind, seized_core::value::Value::Text("macro".into()))
            .unwrap();
        let space = s.new_layout_space().unwrap();
        s.place_free_panel(space, (600.0, 800.0, 3.0)).unwrap();
        let surface = crate::devices3d_ui::surfaces(&s.session().unwrap().doc, space)[0].0;
        let ends = ((100.0, 100.0), (300.0, 100.0));
        let kind = LengthKind::MountingRail;
        let rail = s.place_length_item(surface, kind, (35.0, 7.5), ends);
        let rail = rail.unwrap();
        s.open_layout_space(space).unwrap();
        let mut data = Data::default();
        data.objects.push(rail);
        data.sets.push(ph::ValueSet {
            name: "Short".into(),
            ..Default::default()
        });
        let at = seized_geom::Point::new(0.0, 0.0);
        let (_, change) = ph::new(space, at, "Lengths", &data);
        s.commit_3d("p", vec![change]).unwrap();
        s.selection3d = vec![rail];
        s.ask_save_3d_macro().unwrap();
        let Some(Dialog::SaveMacro(mut d)) = s.dialog.take() else {
            panic!("no dialog");
        };
        (d.name, d.letter, d.description) = ("Rail".into(), 'C', "A rail".into());
        s.save_macro(&d, false).unwrap();
        let o = s.session().unwrap().doc.get(space).unwrap();
        assert_eq!((m3d::space::name(o), m3d::space::letter(o)), ("Rail", 'C'));
        let file = s.last_macro3d.clone().unwrap().0;
        s.insert_macro(&file, 'C').unwrap();
        s.insert_3d_macro(surface, &seized_core::edit3d::shift(v3(100.0, 500.0, 0.0)))
            .unwrap();
        let placeholders = s.session().unwrap().doc.of_class(ph::CLASS).count();
        assert_eq!(placeholders, 2);
        assert!(matches!(s.dialog, Some(Dialog::AssignValueSet(_))));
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
        save_as(
            s,
            &rails,
            &file,
            'A',
            Vec3 {
                x: 140.0,
                y: 230.0,
                z: 3.0,
            },
        );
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
