//! Configurator model files (T11.1, ADR-0172; spec ECM-002, ECA-058): a database in the project
//! format whose root is a `config_model`, opened as a session whose edits are buffered in a
//! unit of work: Save writes them in one transaction, Discard drops them and reads the file
//! again.

use std::path::{Path, PathBuf};

use seized_core::command::{Change, ChangeSink, Session, SinkError, Unit};
use seized_core::config_model as cm;
use seized_core::object::{Document, ObjectId};
use seized_core::props::PropertyRegistry;

use crate::{ProjectDb, Result, StoreError};

/// The unit of work: the changes made since the last save, in order (ADR-0172). Undo and
/// redo hand over their applied changes too, so replaying the list on the saved file gives
/// the current model.
#[derive(Default)]
pub struct Pending {
    pub changes: Vec<Change>,
}

impl ChangeSink for Pending {
    fn persist(&mut self, unit: &Unit<'_>) -> std::result::Result<(), SinkError> {
        self.changes.extend(unit.applied.iter().cloned());
        Ok(())
    }
}

/// An open model: its session, root, and file (none for an `empty` model).
pub struct ModelDb {
    pub session: Session,
    pub root: ObjectId,
    pub path: Option<PathBuf>,
    db: Option<ProjectDb>,
}

fn session(doc: Document) -> Session {
    Session::new(doc, PropertyRegistry::standard()).with_sink(Box::new(Pending::default()))
}

impl ModelDb {
    /// Creates model file `path` (fails if it exists).
    pub fn create(path: &Path) -> Result<ModelDb> {
        let mut db = ProjectDb::create(path)?;
        db.write(&[Change::Insert(cm::new_model())])?;
        Self::from_db(path, db)
    }

    /// Opens model file `path`; refused when the file is a database of something else.
    pub fn open(path: &Path, read_only: bool) -> Result<ModelDb> {
        let mut m = Self::from_db(path, ProjectDb::open(path, read_only)?)?;
        m.session.read_only = read_only;
        Ok(m)
    }

    fn from_db(path: &Path, db: ProjectDb) -> Result<ModelDb> {
        let doc = db.load()?;
        let root = cm::root(&doc).map(|o| o.id).ok_or_else(|| {
            StoreError::Corrupt(format!("{} is not a configurator model", path.display()))
        })?;
        Ok(ModelDb {
            session: session(doc),
            root,
            path: Some(path.to_path_buf()),
            db: Some(db),
        })
    }

    /// The `empty` model (ECA-058): in memory, holding only the system libraries.
    pub fn empty() -> ModelDb {
        let mut doc = Document::new();
        let r = cm::new_model();
        let root = r.id;
        doc.insert(r);
        ModelDb {
            session: session(doc),
            root,
            path: None,
            db: None,
        }
    }

    fn pending(&mut self) -> &mut Pending {
        self.session
            .sink_mut::<Pending>()
            .expect("a model session buffers its changes")
    }

    /// Whether there are changes Save would write.
    pub fn is_dirty(&mut self) -> bool {
        !self.pending().changes.is_empty()
    }

    /// Save: the changes since the last save written in one transaction.
    pub fn save(&mut self) -> Result<()> {
        if self.session.read_only {
            return Err(StoreError::Corrupt(
                "the model is open read-only; export it to keep the changes".into(),
            ));
        }
        let changes = std::mem::take(&mut self.pending().changes);
        let Some(db) = self.db.as_mut() else {
            return Err(StoreError::Corrupt(
                "the empty model has no file; export it to keep the changes".into(),
            ));
        };
        if let Err(e) = db.write(&changes) {
            // Kept, so a second Save tries again.
            self.pending().changes = changes;
            return Err(e);
        }
        Ok(())
    }

    /// Writes the model as last saved to a new file `to`, whole and in one piece, while this one
    /// stays open.
    pub fn copy_to(&self, to: &Path) -> Result<()> {
        match &self.db {
            Some(db) => db.copy_to(to),
            None => Err(StoreError::Corrupt("the empty model has no file".into())),
        }
    }

    /// Discard: the changes since the last save dropped and the model read again.
    pub fn discard(&mut self) -> Result<()> {
        let doc = match &self.db {
            Some(db) => db.load()?,
            None => {
                let mut d = Document::new();
                let mut r = cm::new_model();
                r.id = self.root;
                d.insert(r);
                d
            }
        };
        let read_only = self.session.read_only;
        self.session = session(doc);
        self.session.read_only = read_only;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::config_model::AssemblyKind;

    #[test]
    fn a_model_of_an_older_version_is_upgraded_by_opening_it() {
        // ECA-066: a database from an older version is updated before its use; read-only it
        // cannot be, and says so.
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("old.sscm");
        let mut m = ModelDb::create(&file).unwrap();
        let (_, cs) =
            cm::add_assembly(&m.session.doc, AssemblyKind::Library, "Feeder", &[]).unwrap();
        m.session.commit("New library", cs).unwrap();
        m.save().unwrap();
        drop(m);
        crate::downgrade(&file, 1).unwrap();
        let e = ModelDb::open(&file, true).err().unwrap().to_string();
        assert!(e.contains("needs an upgrade"), "{e}");
        ModelDb::open(&file, false).unwrap();
        let m = ModelDb::open(&file, true).unwrap();
        assert_eq!(
            cm::assemblies(&m.session.doc, AssemblyKind::Library).len(),
            1
        );
    }

    #[test]
    fn edits_reach_the_file_on_save_and_discard_drops_them() {
        // ADR-0172: the unit of work.
        let tmp = tempfile::tempdir().unwrap();
        let a = tmp.path().join("a.sscm");
        let mut m = ModelDb::create(&a).unwrap();
        let (_, cs) = cm::add_assembly(
            &m.session.doc,
            AssemblyKind::Library,
            "Feeder",
            &["Schematic".into()],
        )
        .unwrap();
        m.session.commit("New library", cs).unwrap();
        assert!(m.is_dirty());
        // Not written yet.
        let other = ModelDb::open(&a, true).unwrap();
        assert!(cm::assemblies(&other.session.doc, AssemblyKind::Library).is_empty());
        m.save().unwrap();
        assert!(!m.is_dirty());
        let other = ModelDb::open(&a, true).unwrap();
        assert_eq!(
            cm::assemblies(&other.session.doc, AssemblyKind::Library).len(),
            1
        );
        // An undone edit, saved, is gone from the file too.
        let (_, cs) = cm::add_assembly(&m.session.doc, AssemblyKind::Project, "P1", &[]).unwrap();
        m.session.commit("New project", cs).unwrap();
        m.session.undo().unwrap();
        m.save().unwrap();
        let other = ModelDb::open(&a, true).unwrap();
        assert!(cm::assemblies(&other.session.doc, AssemblyKind::Project).is_empty());
        // Discard.
        let (_, cs) = cm::add_assembly(&m.session.doc, AssemblyKind::Project, "P2", &[]).unwrap();
        m.session.commit("New project", cs).unwrap();
        m.discard().unwrap();
        assert!(cm::assemblies(&m.session.doc, AssemblyKind::Project).is_empty());
        assert!(!m.is_dirty());
        // Read-only models and the empty model refuse Save.
        let mut ro = ModelDb::open(&a, true).unwrap();
        assert!(ro.save().is_err());
        let mut e = ModelDb::empty();
        assert!(cm::assemblies(&e.session.doc, AssemblyKind::Library).is_empty());
        assert!(e.save().is_err());
        // ADR-0173: classes, parameters and instances go through the session and the file.
        {
            use seized_core::config_component as cc;
            let mut m = ModelDb::open(&a, false).unwrap();
            let lib = cm::assemblies(&m.session.doc, AssemblyKind::Library)[0].id;
            let (c, ch) = cc::add_class(&m.session.doc, lib, "Box", cc::MECHATRONIC, &[]).unwrap();
            m.session.commit("Class", vec![ch]).unwrap();
            let (_, ch) = cc::add_parameter(&m.session.doc, c, "Size", "Integer", "", "5").unwrap();
            m.session.commit("Parameter", vec![ch]).unwrap();
            m.session
                .commit("Levels", cc::set_levels(c, &[], true))
                .unwrap();
            let (p, cs) = cm::add_assembly(
                &m.session.doc,
                AssemblyKind::Project,
                "Q",
                &["Feeder".into()],
            )
            .unwrap();
            m.session.commit("Project", cs).unwrap();
            let root = cm::mechatronic_root_of(&m.session.doc, p).unwrap();
            let (b, cs) = cc::instantiate(&m.session.doc, root, "Feeder.Box", "B", None).unwrap();
            m.session.commit("Instance", cs).unwrap();
            let ch = cc::set_value(&m.session.doc, b, "Size", &cc::Datum::Int(9)).unwrap();
            m.session.commit("Value", vec![ch]).unwrap();
            m.save().unwrap();
            let again = ModelDb::open(&a, true).unwrap();
            assert_eq!(
                cc::value(&again.session.doc, b, "Size").unwrap(),
                cc::Datum::Int(9)
            );
        }
        // A project database is no model.
        let p = tmp.path().join("p.ssch");
        ProjectDb::create(&p).unwrap();
        assert!(ModelDb::open(&p, false).is_err());
    }
}
