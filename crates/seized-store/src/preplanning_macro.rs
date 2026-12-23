//! Pre-planning macro files (T7.28, ADR-0113; spec PRE-019): a segment with its whole
//! sub-structure in a file of the project database format, `<name>.sschppm`, with its
//! description. They hold no graphics; they are created and inserted in the pre-planning
//! navigator only.

use std::path::Path;

use seized_core::command::Change;
use seized_core::object::Object;
use seized_core::own_definitions;
use seized_core::value::Value;

use crate::ProjectDb;

/// The extension of pre-planning macro files.
pub const EXTENSION: &str = "sschppm";
/// The object holding the file's description.
const HEADER_CLASS: &str = "preplanning_macro";
const DESCRIPTION_KEY: &str = "ppm.description";

/// Why a save did not happen.
#[derive(Debug, Clone, PartialEq)]
pub enum SaveError {
    /// The file exists: overwrite only when confirmed (PRE-019).
    Exists,
    Failed(String),
}

/// Saves `objects` (from [`seized_core::segment_tree::contents`]) with `description` as the
/// macro at `path`; an existing file is replaced only with `overwrite`.
pub fn save(
    path: &Path,
    description: &str,
    objects: &[Object],
    overwrite: bool,
) -> Result<(), SaveError> {
    let failed = |e: String| SaveError::Failed(e);
    if path.exists() {
        if !overwrite {
            return Err(SaveError::Exists);
        }
        std::fs::remove_file(path).map_err(|e| failed(e.to_string()))?;
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| failed(e.to_string()))?;
    }
    let mut db = ProjectDb::create(path).map_err(|e| failed(e.to_string()))?;
    let mut header = Object::new(HEADER_CLASS);
    header
        .props
        .insert_raw(DESCRIPTION_KEY, 0, Value::Text(description.trim().into()));
    let mut changes = vec![Change::Insert(header)];
    // The user's own function definitions travel with the templates that name them.
    let empty = seized_core::object::Document::new();
    changes.extend(own_definitions::companions(&empty, objects, None));
    changes.extend(objects.iter().cloned().map(Change::Insert));
    db.write(&changes).map_err(|e| failed(e.to_string()))
}

/// The description and the objects of the macro at `path`; the definitions it holds are known
/// once it is read.
pub fn read(path: &Path) -> Result<(String, Vec<Object>), String> {
    let db = ProjectDb::open(path, true).map_err(|e| format!("{}: {e}", path.display()))?;
    let doc = db.load().map_err(|e| e.to_string())?;
    let description = doc
        .of_class(HEADER_CLASS)
        .next()
        .map(|o| o.text(DESCRIPTION_KEY).to_string())
        .unwrap_or_default();
    let objects = doc
        .iter()
        .filter(|o| o.class != HEADER_CLASS && o.class != own_definitions::CLASS)
        .cloned()
        .collect();
    Ok((description, objects))
}
