//! Files a project refers to (T2.20; spec PAGE-026, PAGE-011, PRJ-003; ADR-0013): external
//! document pages, hyperlinks to files and images. Listing them, copying them into the project
//! or updating a stored copy from its original, carrying stored copies along when pages move to
//! another project, and embedding unstored files when a basic project or backup is written.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use seized_core::command::Change;
use seized_core::files::{self, FileRef, Storage};
use seized_core::object::{Document, Object, ObjectId};
use seized_core::props::class;
use seized_core::text::{self, Link};

use seized_core::settings::PathVars;

use crate::project_file::{Result, data_dir_of};
use crate::{ProjectDb, documents, images};

/// What kind of file a reference is, and so where a copy is stored (PAGE-026).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    /// External document pages and hyperlinks: the documents folder.
    Document,
    /// Images: the images folder.
    Image,
}

impl Kind {
    /// English name (the "reference type" column).
    pub fn name(self) -> &'static str {
        match self {
            Kind::Document => "Document",
            Kind::Image => "Image file",
        }
    }
}

/// Where on its object a reference sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// A property holding the reference with its storage (ADR-0013).
    Property(&'static str),
    /// Image `n` of a project's plot frame copy (PAGE-026): the file in its definition; a
    /// stored one counts as manually copied.
    FrameImage(usize),
}

/// One object's reference to a file.
#[derive(Debug, Clone, PartialEq)]
pub struct Reference {
    pub id: ObjectId,
    pub place: Place,
    pub kind: Kind,
    pub file: FileRef,
}

impl Reference {
    /// Points `o`, the referring object, at `stored` instead.
    pub fn apply(&self, o: &mut Object, stored: &FileRef) {
        match self.place {
            Place::Property(key) => stored.apply(o, key),
            Place::FrameImage(_) => {
                let text = with_frame_images(o, &[(self, stored)]);
                if let Some(text) = text {
                    o.props.insert_raw(
                        seized_core::plot_frame::DEFINITION_KEY,
                        0,
                        seized_core::value::Value::Text(text),
                    );
                }
            }
        }
    }

    /// Whether the reference points into the project's data folder.
    pub fn is_stored(&self) -> bool {
        is_stored(self.kind, &self.file.reference)
    }

    /// The file the reference opens in the project at `project_path`.
    pub fn path(&self, project_path: &Path, vars: &PathVars) -> PathBuf {
        match self.kind {
            Kind::Document => documents::resolve(project_path, &self.file.reference, vars),
            Kind::Image => images::resolve(project_path, &self.file.reference, vars),
        }
    }

    /// The original file: the reference itself when not stored, else the file the copy was
    /// made from, if known; path variables replaced.
    pub fn original(&self, vars: &PathVars) -> Option<PathBuf> {
        if !self.is_stored() {
            Some(PathBuf::from(vars.expand_reference(&self.file.reference)))
        } else if self.file.source.is_empty() {
            None
        } else {
            Some(PathBuf::from(vars.expand_reference(&self.file.source)))
        }
    }
}

fn is_stored(kind: Kind, reference: &str) -> bool {
    match kind {
        Kind::Document => documents::is_stored(reference),
        Kind::Image => images::is_stored(reference),
    }
}

/// The definition of plot frame copy `o` with the images of `stored` pointed at their new
/// files; none when it does not parse.
fn with_frame_images(o: &Object, stored: &[(&Reference, &FileRef)]) -> Option<String> {
    let mut frame = seized_core::plot_frame::PlotFrame::from_toml(
        o.text(seized_core::plot_frame::DEFINITION_KEY),
    )
    .ok()?;
    for (r, f) in stored {
        if let Place::FrameImage(n) = r.place
            && let Some(img) = frame.images.get_mut(n)
        {
            img.file = f.reference.clone();
        }
    }
    frame.to_toml().ok()
}

/// The changes pointing each reference of `stored` at its new file (PAGE-026), the images
/// of one plot frame in one change of its definition.
pub fn store_changes(doc: &Document, stored: &[(Reference, FileRef)]) -> Vec<Change> {
    let mut out = Vec::new();
    let mut frames: Vec<ObjectId> = Vec::new();
    for (r, f) in stored {
        match r.place {
            Place::Property(key) => out.extend(f.changes(r.id, key)),
            Place::FrameImage(_) if !frames.contains(&r.id) => frames.push(r.id),
            Place::FrameImage(_) => {}
        }
    }
    for id in frames {
        let Some(o) = doc.get(id) else { continue };
        let mine: Vec<(&Reference, &FileRef)> = stored
            .iter()
            .filter(|(r, _)| r.id == id)
            .map(|(r, f)| (r, f))
            .collect();
        if let Some(text) = with_frame_images(o, &mine) {
            out.push(Change::set(
                id,
                seized_core::plot_frame::DEFINITION_KEY,
                seized_core::value::Value::Text(text),
            ));
        }
    }
    out
}

/// The files `o` refers to: one for a page, image or text; a plot frame copy's images.
/// Web and mail hyperlinks are not files.
pub fn references_of(o: &Object) -> Vec<Reference> {
    if o.class == seized_core::plot_frame::CLASS {
        // The plot frame editor's editing copies (ADR-0076) are no frames of the project.
        if o.text(seized_core::plot_frame::NAME_KEY)
            .starts_with(seized_core::frame_page::EDIT_PREFIX)
        {
            return Vec::new();
        }
        let Ok(frame) = seized_core::plot_frame::PlotFrame::from_toml(
            o.text(seized_core::plot_frame::DEFINITION_KEY),
        ) else {
            return Vec::new();
        };
        return frame
            .images
            .iter()
            .enumerate()
            .filter(|(_, img)| !img.file.trim().is_empty())
            .map(|(n, img)| {
                let reference = img.file.trim();
                let file = if is_stored(Kind::Image, reference) {
                    FileRef {
                        reference: reference.to_string(),
                        storage: Storage::Manual,
                        source: String::new(),
                    }
                } else {
                    FileRef::referenced(reference)
                };
                Reference {
                    id: o.id,
                    place: Place::FrameImage(n),
                    kind: Kind::Image,
                    file,
                }
            })
            .collect();
    }
    reference_of(o).into_iter().collect()
}

/// The file page, image or text `o` refers to, if any. Web and mail hyperlinks are not files.
pub fn reference_of(o: &Object) -> Option<Reference> {
    let (key, kind, reference) = match o.class.as_str() {
        class::PAGE => {
            let r = o.text(documents::REFERENCE_KEY);
            (documents::REFERENCE_KEY, Kind::Document, r)
        }
        class::IMAGE => (
            seized_core::image::FILE_KEY,
            Kind::Image,
            seized_core::image::file_of(o),
        ),
        class::TEXT => {
            let d = text::hyperlink_of(o)?;
            if !matches!(Link::of(d), Link::File(_)) {
                return None;
            }
            (text::HYPERLINK_KEY, Kind::Document, d)
        }
        _ => return None,
    };
    let reference = reference.trim();
    if reference.is_empty() {
        return None;
    }
    // Whether the file is stored follows from the reference (it may have been typed into
    // the property); the recorded storage only tells manual from automatic copies. Stored
    // before storage was recorded: manually copied, the original unknown.
    let file = if is_stored(kind, reference) {
        FileRef {
            reference: reference.to_string(),
            storage: match files::storage_of(o) {
                Some(Storage::Automatic) => Storage::Automatic,
                _ => Storage::Manual,
            },
            source: files::source_of(o).to_string(),
        }
    } else {
        FileRef::referenced(reference)
    };
    Some(Reference {
        id: o.id,
        place: Place::Property(key),
        kind,
        file,
    })
}

/// Every file reference in `doc`, in object order.
pub fn references(doc: &Document) -> Vec<Reference> {
    doc.iter().flat_map(references_of).collect()
}

/// The stored documents and images of the project at `project_path` that no reference in
/// `doc` names (PRJ-041, GED-043): what compression deletes.
pub fn unused_stored(project_path: &Path, doc: &Document) -> Vec<PathBuf> {
    let vars = PathVars::new();
    let used: std::collections::BTreeSet<PathBuf> = references(doc)
        .iter()
        .filter(|r| r.is_stored())
        .map(|r| r.path(project_path, &vars))
        .collect();
    fn files(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                files(&p, out);
            } else {
                out.push(p);
            }
        }
    }
    let mut all = Vec::new();
    files(&documents::documents_dir(project_path), &mut all);
    files(&images::images_dir(project_path), &mut all);
    all.retain(|f| !used.contains(f));
    all.sort();
    all
}

/// Copies the file of `r` into the project (PAGE-026): an unstored or automatically copied
/// file becomes manually copied; a stored copy is updated from its original. Fails when the
/// original is not known or cannot be read.
pub fn store(project_path: &Path, r: &Reference, vars: &PathVars) -> Result<FileRef> {
    let original = r.original(vars).ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("the original of {} is not known", r.file.reference),
        )
    })?;
    let reference = if r.is_stored() {
        let target = r.path(project_path, vars);
        if let Some(dir) = target.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::copy(&original, &target)?;
        r.file.reference.clone()
    } else {
        match r.kind {
            Kind::Document => documents::store(project_path, &original)?,
            Kind::Image => images::store(project_path, &original, false)?,
        }
    };
    Ok(FileRef::manual(reference, original.to_string_lossy()))
}

/// When `objects` move from the project at `from` to the one at `to` (pasting pages,
/// PAGE-011): stored files they refer to are copied into `to`, each once, and the objects point
/// at the copies. Stored files that are missing stay as they are.
pub fn carry_over(from: &Path, to: &Path, objects: &mut [Object], vars: &PathVars) -> Result<()> {
    if data_dir_of(from) == data_dir_of(to) {
        return Ok(());
    }
    let mut copied: HashMap<PathBuf, String> = HashMap::new();
    for o in objects.iter_mut() {
        for r in references_of(o).into_iter().filter(Reference::is_stored) {
            carry(from, to, o, &r, vars, &mut copied)?;
        }
    }
    Ok(())
}

/// [`carry_over`] for reference `r` of `o`.
fn carry(
    from: &Path,
    to: &Path,
    o: &mut Object,
    r: &Reference,
    vars: &PathVars,
    copied: &mut HashMap<PathBuf, String>,
) -> Result<()> {
    {
        let source = r.path(from, vars);
        if !source.is_file() {
            return Ok(());
        }
        let reference = match copied.get(&source) {
            Some(c) => c.clone(),
            None => {
                let c = match r.kind {
                    Kind::Document => documents::store(to, &source)?,
                    Kind::Image => images::store(to, &source, false)?,
                };
                copied.insert(source, c.clone());
                c
            }
        };
        r.apply(
            o,
            &FileRef {
                reference,
                ..r.file.clone()
            },
        );
    }
    Ok(())
}

/// Embeds every unstored file the package's objects refer to (PRJ-003: referenced data
/// travels with a basic project or backup), each once, and points the objects at the
/// embedded copies, automatically copied. `carried` lists the data-folder files the package
/// already holds (`documents/...`, `images/...`). Files that cannot be read stay referenced.
pub(crate) fn embed(package: &mut ProjectDb, carried: &[String], vars: &PathVars) -> Result<()> {
    let mut taken: HashSet<String> = carried.iter().cloned().collect();
    let mut embedded: HashMap<(Kind, PathBuf), String> = HashMap::new();
    let doc = package.load()?;
    let mut stored_all: Vec<(Reference, FileRef)> = Vec::new();
    for r in references(&doc) {
        if r.is_stored() {
            continue;
        }
        let file = PathBuf::from(vars.expand_reference(&r.file.reference));
        let reference = match embedded.get(&(r.kind, file.clone())) {
            Some(e) => e.clone(),
            None => {
                let Ok(bytes) = fs::read(&file) else { continue };
                let (dir, prefix) = match r.kind {
                    Kind::Document => (documents::DOCUMENTS_DIR.to_string(), String::new()),
                    Kind::Image => {
                        let sub = images::sub_folder_of(&file);
                        (format!("{}/{sub}", images::IMAGES_DIR), format!("{sub}/"))
                    }
                };
                let name = documents::free_name(&file, |n| taken.contains(&format!("{dir}/{n}")));
                let entry = format!("{dir}/{name}");
                package.add_basic_file(&entry, &bytes)?;
                taken.insert(entry);
                let e = format!("{prefix}{name}");
                embedded.insert((r.kind, file.clone()), e.clone());
                e
            }
        };
        let stored = FileRef {
            reference,
            storage: Storage::Automatic,
            source: file.to_string_lossy().into_owned(),
        };
        stored_all.push((r, stored));
    }
    package.write(&store_changes(&doc, &stored_all))?;
    Ok(())
}

/// When `file` was last modified (seconds since the Unix epoch), if it exists.
pub fn modified(file: &Path) -> Option<i64> {
    let t = fs::metadata(file).ok()?.modified().ok()?;
    let secs = t.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    i64::try_from(secs).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project_file::{FixedEnv, create};
    use seized_core::image::new_image;
    use seized_geom::{Shape, pt};

    fn image_object(file: FileRef) -> Object {
        let (_, change) = new_image(
            ObjectId::new(),
            Shape::rect(pt(0.0, 0.0), pt(5.0, 5.0)),
            &file,
            (5.0, 5.0),
        );
        let Change::Insert(o) = change else { panic!() };
        o
    }

    #[test]
    fn storing_copies_once_and_then_updates_from_the_original() {
        // PAGE-026 acceptance: a not-stored image, copied, is in the images folder and
        // manually copied; copying it again updates the stored copy.
        let tmp = tempfile::tempdir().unwrap();
        let env = FixedEnv {
            user: "u".into(),
            host: "h".into(),
        };
        let p = create(tmp.path(), "P", &env).unwrap();
        let photos = tmp.path().join("photos");
        fs::create_dir_all(&photos).unwrap();
        let png = photos.join("pump.png");
        fs::write(&png, b"v1").unwrap();
        let o = image_object(FileRef::referenced(png.to_string_lossy()));
        let r = reference_of(&o).unwrap();
        assert_eq!((r.kind, r.is_stored()), (Kind::Image, false));
        assert_eq!(r.original(&PathVars::new()), Some(png.clone()));

        let stored = store(&p.path, &r, &PathVars::new()).unwrap();
        assert_eq!(
            stored,
            FileRef::manual("photos/pump.png", png.to_string_lossy())
        );
        let mut o = o;
        r.apply(&mut o, &stored);
        let r = reference_of(&o).unwrap();
        assert!(r.is_stored());
        assert_eq!(fs::read(r.path(&p.path, &PathVars::new())).unwrap(), b"v1");
        assert!(modified(&r.path(&p.path, &PathVars::new())).is_some());

        fs::write(&png, b"v2").unwrap();
        assert_eq!(
            store(&p.path, &r, &PathVars::new()).unwrap(),
            stored,
            "the same copy"
        );
        assert_eq!(
            fs::read(r.path(&p.path, &PathVars::new())).unwrap(),
            b"v2",
            "updated"
        );

        // PRJ-041: a stored file nothing names is unused; the referenced one is not.
        let spare = crate::images::images_dir(&p.path).join("spare.png");
        fs::write(&spare, b"x").unwrap();
        let mut doc = Document::new();
        doc.insert(o.clone());
        assert_eq!(unused_stored(&p.path, &doc), [spare]);

        // A stored copy whose original is not known cannot be updated.
        let mut unknown = r.clone();
        unknown.file.source.clear();
        assert!(store(&p.path, &unknown, &PathVars::new()).is_err());
    }

    #[test]
    fn a_plot_frames_images_are_listed_and_stored_in_one_change() {
        // PAGE-026 (T5.35): the images of a project's plot frame copy are referenced files;
        // stored, both point into the images folder through one change of the definition.
        let tmp = tempfile::tempdir().unwrap();
        let env = FixedEnv {
            user: "u".into(),
            host: "h".into(),
        };
        let mut p = create(tmp.path(), "P", &env).unwrap();
        let photos = tmp.path().join("logos");
        fs::create_dir_all(&photos).unwrap();
        let mut frame = seized_core::plot_frame::built_in()[0].clone();
        frame.name = "Logo frame".into();
        for name in ["a.png", "b.png"] {
            let png = photos.join(name);
            fs::write(&png, name).unwrap();
            frame.images.push(seized_core::plot_frame::FrameImage {
                file: png.to_string_lossy().into_owned(),
                min: pt(0.0, 0.0),
                max: pt(10.0, 10.0),
            });
        }
        let c = seized_core::plot_frame::store_copy(&p.session.doc, &frame).unwrap();
        p.session.commit("frame", c).unwrap();
        let refs: Vec<Reference> = references(&p.session.doc)
            .into_iter()
            .filter(|r| matches!(r.place, Place::FrameImage(_)))
            .collect();
        assert_eq!(refs.len(), 2);
        assert!(refs.iter().all(|r| r.kind == Kind::Image && !r.is_stored()));
        let stored: Vec<(Reference, FileRef)> = refs
            .iter()
            .map(|r| (r.clone(), store(&p.path, r, &PathVars::new()).unwrap()))
            .collect();
        let changes = store_changes(&p.session.doc, &stored);
        assert_eq!(changes.len(), 1, "one definition change");
        p.session.commit("store", changes).unwrap();
        let after = seized_core::plot_frame::project_copy(&p.session.doc, "Logo frame").unwrap();
        assert!(after.images.iter().all(|i| images::is_stored(&i.file)));
        let refs = references(&p.session.doc);
        let frame_refs: Vec<&Reference> = refs
            .iter()
            .filter(|r| matches!(r.place, Place::FrameImage(_)))
            .collect();
        assert!(frame_refs.iter().all(|r| r.is_stored()));
        assert_eq!(
            fs::read(frame_refs[1].path(&p.path, &PathVars::new())).unwrap(),
            b"b.png"
        );
    }

    #[test]
    fn pasted_objects_bring_their_stored_files() {
        // PAGE-011: copying between projects copies stored files into the target project.
        let tmp = tempfile::tempdir().unwrap();
        let env = FixedEnv {
            user: "u".into(),
            host: "h".into(),
        };
        let a = create(tmp.path(), "A", &env).unwrap();
        let b = create(tmp.path(), "B", &env).unwrap();
        let dir = images::images_dir(&a.path).join("photos");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("pump.png"), b"png").unwrap();
        let stored = FileRef::manual("photos/pump.png", "/elsewhere/photos/pump.png");
        let mut objects = vec![image_object(stored.clone()), image_object(stored.clone())];
        carry_over(&a.path, &a.path, &mut objects, &PathVars::new()).unwrap();
        assert!(
            !images::images_dir(&b.path).exists(),
            "same project: nothing"
        );
        carry_over(&a.path, &b.path, &mut objects, &PathVars::new()).unwrap();
        for o in &objects {
            let r = reference_of(o).unwrap();
            assert_eq!(r.file, stored, "same reference, storage and original");
            assert_eq!(fs::read(r.path(&b.path, &PathVars::new())).unwrap(), b"png");
        }
        let copies = fs::read_dir(images::images_dir(&b.path).join("photos"))
            .unwrap()
            .count();
        assert_eq!(copies, 1, "copied once");
    }
}
