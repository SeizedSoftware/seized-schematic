//! The user library of function definitions (FDEF-002, ADR-0254): one file beside the symbol
//! libraries, so whoever shares that folder shares the definitions.

use seized_core::function_definitions::Definition;
use seized_core::own_definitions;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    /// The definitions' texts.
    #[serde(default)]
    definitions: Vec<String>,
}

pub fn path(symbols_dir: &Path) -> PathBuf {
    symbols_dir.join("function_definitions.toml")
}

/// The definitions of the library in `symbols_dir`; none when it has no file.
pub fn load(symbols_dir: &Path) -> Result<Vec<&'static Definition>, String> {
    let path = path(symbols_dir);
    let failed = |e: String| format!("{}: {e}", path.display());
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(failed(e.to_string())),
    };
    let file: File = toml::from_str(&text).map_err(|e| failed(e.to_string()))?;
    file.definitions
        .iter()
        .map(|t| own_definitions::register(t).map_err(failed))
        .collect()
}

/// Puts definition `add` into the library and takes `remove` out, in whatever version the
/// library has them. The file is read again
/// first: what somebody else added meanwhile stays, and a file that cannot be read is not
/// written over.
pub fn change(symbols_dir: &Path, remove: Option<&str>, add: Option<&str>) -> Result<(), String> {
    let mut keys: Vec<&str> = load(symbols_dir)?.iter().map(|d| d.key.as_str()).collect();
    keys.retain(|k| {
        ![remove, add]
            .into_iter()
            .flatten()
            .any(|x| own_definitions::same(k, x))
    });
    keys.extend(add);
    let definitions = keys
        .iter()
        .filter_map(|k| own_definitions::text(k))
        .map(String::from)
        .collect();
    let text = toml::to_string(&File { definitions }).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(symbols_dir).map_err(|e| format!("{}: {e}", symbols_dir.display()))?;
    crate::symbol_store::write_atomic(&path(symbols_dir), &text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::function_definitions::library;
    use seized_core::own_definitions::{OwnDefinition, register};

    fn key(name: &str) -> &'static str {
        let mut d = OwnDefinition::copy_of(&library().definitions[0]);
        d.path[4] = name.into();
        &register(&d.to_text().unwrap()).unwrap().key
    }

    #[test]
    fn the_library_keeps_what_others_added_and_a_damaged_file() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path().join("symbols");
        assert!(load(&dir).unwrap().is_empty());
        let (a, b, c) = (key("Library a"), key("Library b"), key("Library c"));
        change(&dir, None, Some(a)).unwrap();
        change(&dir, None, Some(b)).unwrap();
        change(&dir, None, Some(b)).unwrap();
        change(&dir, Some(a), Some(c)).unwrap();
        let keys = |dir: &Path| -> Vec<&str> {
            let v = load(dir).unwrap();
            v.iter().map(|d| d.key.as_str()).collect()
        };
        assert_eq!(keys(&dir), [b, c]);
        change(&dir, Some(b), None).unwrap();
        assert_eq!(keys(&dir), [c]);
        std::fs::write(path(&dir), "definitions = 3").unwrap();
        assert!(change(&dir, None, Some(a)).is_err());
        assert_eq!(
            std::fs::read_to_string(path(&dir)).unwrap(),
            "definitions = 3"
        );
    }
}
