//! 3D macros in the application (T8.14, ADR-0131; spec P3D-044): saving the selected items of
//! the open layout space as a variant, and placing a variant onto a mounting surface turned
//! in 90° steps.

use std::path::Path;
use std::sync::Arc;

use seized_core::macro3d as m3d;
use seized_core::macros::{Kind, Variant};
use seized_core::object::ObjectId;
use seized_core::placement3d as p3;
use seized_geom::model3d::{Quat, Rigid};
use seized_geom::view3d::v3;
use seized_store::macro_file::{self, NewVariant, SaveError};

use crate::state::AppState;

/// The navigator's inputs for 3D macros.
#[derive(Debug, Clone, PartialEq)]
pub struct Macro3dUi {
    /// The macro file (`.sschlm`).
    pub file: String,
    pub variant: char,
    pub description: String,
    /// The handle in the layout space (P3D-044), by default its origin.
    pub handle: (f64, f64, f64),
    pub overwrite: bool,
    /// Where the handle goes on the mounting surface.
    pub point: (f64, f64),
    /// Change rotation angle: 90° counter-clockwise steps, 0…3.
    pub steps: u8,
}

impl Default for Macro3dUi {
    fn default() -> Self {
        Macro3dUi {
            file: String::new(),
            variant: 'A',
            description: String::new(),
            handle: (0.0, 0.0, 0.0),
            overwrite: false,
            point: (0.0, 0.0),
            steps: 0,
        }
    }
}

impl AppState {
    /// Save as 3D macro (P3D-044): items `ids` of the open layout space (all of them when
    /// none are given) as variant `ui.variant` of the macro file `ui.file`, relative to the
    /// handle, with their models embedded. An existing variant is replaced only with
    /// `ui.overwrite`.
    pub fn save_3d_macro(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let ui = self.macro3d_ui.clone();
        let space = self.view3d.layout_space.ok_or("Open a layout space")?;
        let handle = Rigid {
            translation: v3(ui.handle.0, ui.handle.1, ui.handle.2),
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
                .filter(|o| p3::is_item(o))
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
    /// `surface` with its handle at `ui.point`, turned `ui.steps` × 90°; its models stored in
    /// the project first, refused where it would collide (P3D-037).
    pub fn place_3d_macro(&mut self, surface: ObjectId) -> Result<Vec<ObjectId>, String> {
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
        let (ids, changes) = m3d::place(
            doc,
            &loaded.objects,
            s,
            ui.point,
            ui.steps,
            (&name, ui.variant),
        )?;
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
mod tests {
    use seized_core::mechanics3d::{EnclosureType, LengthKind};
    use seized_core::placement3d as p3;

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
            s.save_3d_macro(&[rail]).unwrap();
            s.delete_item_3d(rail).unwrap();
        }
        let letters: Vec<char> = seized_store::macro_file::variants(&file)
            .unwrap()
            .iter()
            .map(|v| v.letter)
            .collect();
        assert_eq!(letters, ['A', 'B']);
        // Saving B again asks first.
        s.macro3d_ui.variant = 'B';
        let e = s.save_3d_macro(&[panel]).unwrap_err();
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
        s.macro3d_ui.point = (100.0, 200.0);
        s.macro3d_ui.steps = 2;
        let placed = s.place_3d_macro(surface_b).unwrap();
        assert_eq!(placed.len(), 1);
        let doc = &s.session().unwrap().doc;
        let hash = doc.get(placed[0]).unwrap().text(p3::MODEL_KEY).to_string();
        let project = s.project.as_ref().unwrap().path.clone();
        assert!(seized_store::models::load(&project, &hash).is_ok());
    }
}
