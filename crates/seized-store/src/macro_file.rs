//! Macro files (T6.1, ADR-0086; spec MAC-001, MAC-013): a macro's variants in a file of the
//! project database format, `<name>.sschwm` (window), `.sschsm` (symbol) or `.sschpm`
//! (page), the preview image of variant X as the embedded file `previews/X.png`.

use std::path::{Path, PathBuf};

use seized_core::adoption::Snapshot;
use seized_core::macros::{self, Kind, Loaded, Variant};
use seized_core::object::{Document, Object};

use crate::ProjectDb;

/// The file of macro `name` of `kind` in `dir`.
pub fn path_of(dir: &Path, name: &str, kind: Kind) -> PathBuf {
    dir.join(format!("{}.{}", name.trim(), kind.extension()))
}

/// The document of the macro file at `path`, read-only.
pub fn read(path: &Path) -> Result<Document, String> {
    let db = ProjectDb::open(path, true).map_err(|e| format!("{}: {e}", path.display()))?;
    db.load().map_err(|e| e.to_string())
}

/// The variants of the macro file at `path`.
pub fn variants(path: &Path) -> Result<Vec<Variant>, String> {
    Ok(macros::variants(&read(path)?))
}

/// Variant `letter` of the macro file at `path`.
pub fn load(path: &Path, letter: char) -> Result<Loaded, String> {
    macros::load_variant(&read(path)?, letter)
        .ok_or_else(|| format!("{} has no variant {letter}", path.display()))
}

/// The preview image of variant `letter`, if the file holds one.
pub fn preview(path: &Path, letter: char) -> Option<Vec<u8>> {
    let db = ProjectDb::open(path, true).ok()?;
    db.basic_file(&preview_file(letter)).ok()?
}

/// The embedded preview of variant `letter`.
fn preview_file(letter: char) -> String {
    format!("previews/{letter}.png")
}

/// The embedded file of model `hash` in a 3D macro file (ADR-0131).
fn model_file(hash: &str) -> String {
    format!("models/{hash}.szm")
}

/// Embeds `models` (hash, model) into the macro file at `path` (ADR-0131): a 3D macro
/// carries its meshes into every project it is placed in. Models it holds are kept.
pub fn add_models(
    path: &Path,
    models: &[(String, std::sync::Arc<seized_geom::model3d::Model>)],
) -> Result<(), String> {
    let mut db = ProjectDb::open(path, false).map_err(|e| format!("{}: {e}", path.display()))?;
    for (hash, m) in models {
        let name = model_file(hash);
        if db.basic_file(&name).map_err(|e| e.to_string())?.is_none() {
            db.add_basic_file(&name, &m.encode())
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Model `hash` embedded in the macro file at `path`.
pub fn model(path: &Path, hash: &str) -> Result<seized_geom::model3d::Model, String> {
    let db = ProjectDb::open(path, true).map_err(|e| format!("{}: {e}", path.display()))?;
    let bytes = db
        .basic_file(&model_file(hash))
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("{} lacks the model {hash}", path.display()))?;
    seized_geom::model3d::Model::decode(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}

/// Why a variant was not saved.
#[derive(Debug, Clone, PartialEq)]
pub enum SaveError {
    /// The variant exists; saving again needs the user's confirmation (MAC-001).
    Exists(char),
    Failed(String),
}

impl std::fmt::Display for SaveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SaveError::Exists(l) => write!(f, "Variant {l} exists; overwrite it?"),
            SaveError::Failed(e) => f.write_str(e),
        }
    }
}

/// What a saved variant holds.
pub struct NewVariant<'a> {
    pub name: &'a str,
    pub kind: Kind,
    pub variant: &'a Variant,
    /// The copies to store, relative to the handle.
    pub elements: Vec<Object>,
    pub dts: &'a Snapshot,
    pub page: Option<&'a Object>,
    pub preview: Option<&'a [u8]>,
}

/// Saves variant `v` into the macro file at `path`, creating it or joining its other
/// variants; an existing variant of the letter is replaced only with `overwrite`.
pub fn save(path: &Path, v: NewVariant<'_>, overwrite: bool) -> Result<(), SaveError> {
    let failed = |e: String| SaveError::Failed(e);
    let mut db = if path.exists() {
        ProjectDb::open(path, false).map_err(|e| failed(e.to_string()))?
    } else {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| failed(e.to_string()))?;
        }
        ProjectDb::create(path).map_err(|e| failed(e.to_string()))?
    };
    let doc = db.load().map_err(|e| failed(e.to_string()))?;
    if !overwrite
        && macros::variants(&doc)
            .iter()
            .any(|x| x.letter == v.variant.letter)
    {
        return Err(SaveError::Exists(v.variant.letter));
    }
    let changes = macros::store_variant(&doc, v.name, v.kind, v.variant, v.elements, v.dts, v.page)
        .map_err(failed)?;
    db.write(&changes).map_err(|e| failed(e.to_string()))?;
    if let Some(png) = v.preview {
        db.add_basic_file(&preview_file(v.variant.letter), png)
            .map_err(|e| failed(e.to_string()))?;
    }
    Ok(())
}

/// Deletes variant `letter` of the macro file at `path` with its preview; its other variants
/// stay.
pub fn delete_variant(path: &Path, letter: char) -> Result<(), String> {
    let failed = |e: String| format!("{}: {e}", path.display());
    let mut db = ProjectDb::open(path, false).map_err(|e| failed(e.to_string()))?;
    let doc = db.load().map_err(|e| failed(e.to_string()))?;
    let changes = macros::delete_variant(&doc, letter)?;
    db.write(&changes).map_err(|e| failed(e.to_string()))?;
    db.remove_basic_file(&preview_file(letter))
        .map_err(|e| failed(e.to_string()))
}

/// Copies the macro file at `path` into `dir` without its variants of representation type
/// `representation` (a code, AUTO-044); whether it was written: a macro without another
/// variant is not.
pub fn copy_without(path: &Path, dir: &Path, representation: i64) -> Result<bool, String> {
    let (_, stays) = macros::without_representation(&read(path)?, representation);
    if !stays {
        return Ok(false);
    }
    let target = dir.join(path.file_name().unwrap_or_default());
    if target.exists() {
        return Err(format!("{} exists already", target.display()));
    }
    let failed = |e: String| format!("{}: {e}", target.display());
    std::fs::create_dir_all(dir).map_err(|e| failed(e.to_string()))?;
    std::fs::copy(path, &target).map_err(|e| failed(e.to_string()))?;
    let mut db = ProjectDb::open(&target, false).map_err(|e| failed(e.to_string()))?;
    let doc = db.load().map_err(|e| failed(e.to_string()))?;
    let (changes, _) = macros::without_representation(&doc, representation);
    db.write(&changes).map_err(|e| failed(e.to_string()))?;
    Ok(true)
}

/// Removes the variants `letters` from the macro file at `path`.
pub fn remove_variants(path: &Path, letters: &[char]) -> Result<(), String> {
    if letters.is_empty() {
        return Ok(());
    }
    let failed = |e: String| format!("{}: {e}", path.display());
    let mut db = ProjectDb::open(path, false).map_err(|e| failed(e.to_string()))?;
    let doc = db.load().map_err(|e| failed(e.to_string()))?;
    db.write(&macros::without_letters(&doc, letters))
        .map_err(|e| failed(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::value::Value;

    #[test]
    fn variants_join_one_file_and_an_existing_one_asks_first() {
        // MAC-001 AC: variants A and B under one name; the file lists both; saving A again
        // prompts for overwrite.
        let tmp = tempfile::tempdir().unwrap();
        let path = path_of(tmp.path(), "Motor", Kind::Window);
        let mut text = Object::new(seized_core::props::class::TEXT);
        text.props.insert_raw(
            seized_core::graphics::GEOMETRY_KEY,
            0,
            Value::Shape(seized_geom::Shape::Point {
                at: seized_geom::pt(0.0, 0.0),
            }),
        );
        let dts = Snapshot::default();
        for letter in ['A', 'B'] {
            let v = Variant::new(letter);
            save(
                &path,
                NewVariant {
                    name: "Motor",
                    kind: Kind::Window,
                    variant: &v,
                    elements: vec![Object {
                        id: seized_core::object::ObjectId::new(),
                        ..text.clone()
                    }],
                    dts: &dts,
                    page: None,
                    preview: Some(b"png"),
                },
                false,
            )
            .unwrap();
        }
        let letters: Vec<char> = variants(&path).unwrap().iter().map(|v| v.letter).collect();
        assert_eq!(letters, ['A', 'B']);
        let again = NewVariant {
            name: "Motor",
            kind: Kind::Window,
            variant: &Variant::new('A'),
            elements: Vec::new(),
            dts: &dts,
            page: None,
            preview: None,
        };
        assert_eq!(save(&path, again, false), Err(SaveError::Exists('A')));
        assert_eq!(load(&path, 'B').unwrap().objects.len(), 1);
        assert_eq!(preview(&path, 'B').as_deref(), Some(&b"png"[..]));
        // One variant goes with its preview; the last one stays.
        assert!(delete_variant(&path, 'C').is_err());
        delete_variant(&path, 'B').unwrap();
        assert!(load(&path, 'B').is_err());
        assert_eq!(preview(&path, 'B'), None);
        assert!(delete_variant(&path, 'A').is_err());
        assert_eq!(load(&path, 'A').unwrap().objects.len(), 1);
    }
}
