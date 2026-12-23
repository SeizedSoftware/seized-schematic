//! Copying layout spaces in the application (T8.13, ADR-0129; spec P3D-007).

use std::sync::Arc;

use seized_core::layout_space::{self as ls, LayoutSpaceCopy, Paste};
use seized_core::object::ObjectId;
use seized_geom::model3d::Model;

use crate::state::AppState;

/// A cut or copied layout space with the models it draws, so it pastes into another project
/// too (ADR-0129).
#[derive(Debug, Clone)]
pub struct LayoutClipboard {
    pub copy: LayoutSpaceCopy,
    pub models: Vec<(String, Arc<Model>)>,
}

/// The navigator's inputs for pasting.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutCopyUi {
    /// The target name; with `automatic` the next number is used instead.
    pub target: String,
    pub automatic: bool,
    pub overwrite: bool,
    pub number: bool,
    /// The navigator's items as a sorted list rather than the tree (P3D-003), with its
    /// preselection (P3D-004).
    pub mode: crate::nav_commands::ListMode,
}

impl Default for LayoutCopyUi {
    fn default() -> Self {
        LayoutCopyUi {
            target: String::new(),
            automatic: true,
            overwrite: false,
            number: true,
            mode: Default::default(),
        }
    }
}

impl AppState {
    fn layout_clipboard_of(&self, id: ObjectId) -> Result<LayoutClipboard, String> {
        let p = self.project.as_ref().ok_or("no project is open")?;
        let copy = ls::copy(&p.session.doc, id).ok_or("the layout space no longer exists")?;
        let mut models = Vec::new();
        for hash in copy.models() {
            let m = match self.models3d.get(&hash) {
                Some(m) => m.clone(),
                None => Arc::new(seized_store::models::load(&p.path, &hash)?),
            };
            models.push((hash, m));
        }
        Ok(LayoutClipboard { copy, models })
    }

    /// Copy (P3D-007): layout space `id` onto the layout space clipboard.
    pub fn copy_layout_space(&mut self, id: ObjectId) -> Result<(), String> {
        self.layout_clipboard = Some(self.layout_clipboard_of(id)?);
        Ok(())
    }

    /// Cut (P3D-007): copied, then deleted.
    pub fn cut_layout_space(&mut self, id: ObjectId) -> Result<(), String> {
        let clip = self.layout_clipboard_of(id)?;
        self.delete_layout_space(id)?;
        self.layout_clipboard = Some(clip);
        Ok(())
    }

    /// Paste (P3D-007): the clipboard's layout space into the open project as the navigator's
    /// options say, its models stored there first.
    pub fn paste_layout_space(&mut self) -> Result<ObjectId, String> {
        let clip = self
            .layout_clipboard
            .clone()
            .ok_or("Copy a layout space first")?;
        let ui = &self.layout_copy_ui;
        let how = Paste {
            name: (!ui.automatic).then(|| ui.target.clone()),
            overwrite: ui.overwrite,
            number: ui.number,
        };
        let p = self.project.as_ref().ok_or("no project is open")?;
        for (hash, m) in &clip.models {
            seized_store::models::store(&p.path, m)?;
            self.models3d.insert(hash.clone(), m.clone());
        }
        let p = self.project.as_ref().ok_or("no project is open")?;
        let (id, changes) = ls::paste(&p.session.doc, p.root, &clip.copy, &how)?;
        let label = self.i18n.tr("Paste layout space").to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit(&label, changes)
            .map_err(|e| e.to_string())?;
        // Overwriting may have replaced the layout space the view showed.
        if let Some(open) = self.view3d.layout_space
            && self.session().is_some_and(|s| s.doc.get(open).is_none())
        {
            self.view3d.close();
        }
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use crate::actions::tests::test_state;
    use seized_core::layout_space as ls;
    use seized_core::mechanics3d::EnclosureType;
    use seized_core::placement3d as p3;

    #[test]
    fn a_layout_space_copied_into_another_project_draws_there() {
        // P3D-007 through the application: copied with its models, pasted as the next number.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let a = tmp.path().join("a");
        std::fs::create_dir_all(&a).unwrap();
        s.create_project(&a, "A").unwrap();
        let space = s.new_layout_space().unwrap();
        s.place_enclosure(space, (800.0, 300.0, 1000.0), EnclosureType::Component)
            .unwrap();
        s.copy_layout_space(space).unwrap();
        // Pasted into the same project: "2".
        let same = s.paste_layout_space().unwrap();
        assert_eq!(
            s.session()
                .unwrap()
                .doc
                .get(same)
                .unwrap()
                .text(ls::NAME_KEY),
            "2"
        );
        let b = tmp.path().join("b");
        std::fs::create_dir_all(&b).unwrap();
        s.create_project(&b, "B").unwrap();
        s.models3d.clear();
        s.layout_copy_ui.automatic = false;
        s.layout_copy_ui.target = "Cabinet".into();
        let other = s.paste_layout_space().unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(doc.get(other).unwrap().text(ls::NAME_KEY), "Cabinet");
        let project = s.project.as_ref().unwrap().path.clone();
        let hashes: Vec<&str> = p3::items_in(doc, other)
            .iter()
            .map(|o| o.text(p3::MODEL_KEY))
            .filter(|h| !h.is_empty())
            .collect();
        assert!(!hashes.is_empty());
        for h in hashes {
            let r = seized_store::models::load(&project, h);
            assert!(r.is_ok(), "{h} stored in B: {r:?}");
        }
        s.open_layout_space(other).unwrap();
        s.sync_view3d();
        // Body, door, panel.
        assert_eq!(s.view3d.scene.models.len(), 3);
        // Cut: gone from the project, still pasteable.
        s.cut_layout_space(other).unwrap();
        assert!(s.session().unwrap().doc.get(other).is_none());
        s.paste_layout_space().unwrap();
    }
}
