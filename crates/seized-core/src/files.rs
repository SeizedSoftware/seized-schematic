//! Files that objects refer to (T2.20; spec PAGE-011, PAGE-026, PRJ-003; ADR-0013): external
//! document pages, hyperlinks and images keep, next to their reference, how the file is stored
//! and, for a stored copy, the file it was copied from.

use crate::command::Change;
use crate::format::Choice;
use crate::object::{Object, ObjectId};
use crate::value::Value;

/// How the file is kept (PAGE-026).
pub const STORAGE_KEY: &str = "file_storage";
/// The full path a stored copy was made from; empty when not stored or unknown.
pub const SOURCE_KEY: &str = "file_source";

crate::format::choice_enum!(
    /// How a referenced file is kept (PAGE-026).
    Storage {
        Referenced = 0 => "Not stored",
        Manual = 1 => "Manually copied",
        Automatic = 2 => "Automatically copied",
    }
);

/// A file reference as an object stores it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileRef {
    /// Relative: below the project's data folder; absolute: the file itself.
    pub reference: String,
    pub storage: Storage,
    pub source: String,
}

impl FileRef {
    /// A file kept where it is.
    pub fn referenced(reference: impl Into<String>) -> Self {
        FileRef {
            reference: reference.into(),
            storage: Storage::Referenced,
            source: String::new(),
        }
    }

    /// A stored copy of `source`, made by the user.
    pub fn manual(reference: impl Into<String>, source: impl Into<String>) -> Self {
        FileRef {
            reference: reference.into(),
            storage: Storage::Manual,
            source: source.into(),
        }
    }

    /// The property values: `key` (the object's reference property), storage and source.
    pub fn values(&self, key: &'static str) -> [(&'static str, Value); 3] {
        [
            (key, Value::Text(self.reference.clone())),
            (STORAGE_KEY, Value::Int(self.storage.code())),
            (SOURCE_KEY, Value::Text(self.source.clone())),
        ]
    }

    /// Changes setting the values on object `id`.
    pub fn changes(&self, id: ObjectId, key: &'static str) -> Vec<Change> {
        self.values(key)
            .into_iter()
            .map(|(k, v)| Change::set(id, k, v))
            .collect()
    }

    /// Sets the values on `o` directly (objects not yet in a document).
    pub fn apply(&self, o: &mut Object, key: &'static str) {
        for (k, v) in self.values(key) {
            o.props.insert_raw(k, 0, v);
        }
    }
}

/// How `o`'s file is stored, if recorded.
pub fn storage_of(o: &Object) -> Option<Storage> {
    o.get(STORAGE_KEY)
        .and_then(Value::as_int)
        .map(Storage::from_code)
}

/// The file `o`'s stored copy was made from ("" if not known).
pub fn source_of(o: &Object) -> &str {
    o.get(SOURCE_KEY).and_then(Value::as_text).unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reference_is_written_with_its_storage() {
        let mut o = Object::new(crate::props::class::IMAGE);
        assert_eq!(storage_of(&o), None);
        FileRef::manual("photos/pump.png", "/home/a/photos/pump.png").apply(&mut o, "image_file");
        assert_eq!(o.text("image_file"), "photos/pump.png");
        assert_eq!(storage_of(&o), Some(Storage::Manual));
        assert_eq!(source_of(&o), "/home/a/photos/pump.png");
        FileRef::referenced("/x/y.png").apply(&mut o, "image_file");
        assert_eq!(storage_of(&o), Some(Storage::Referenced));
        assert_eq!(source_of(&o), "", "a referenced file has no stored copy");
    }
}
