//! Outline files (T8.22, ADR-0125; spec MD-054, MD-056): `<name>.sscho2` (extrusion) or
//! `.sscho1` (NC record generation) in the macros folder, TOML text; the type fixed by both
//! the extension and the content.

use std::path::{Path, PathBuf};

use seized_core::outline::{Kind, Outline};

/// The file of outline `name` of `kind` in `dir`.
pub fn path_of(dir: &Path, name: &str, kind: Kind) -> PathBuf {
    dir.join(format!("{}.{}", name.trim(), kind.extension()))
}

/// The outline in the file at `path`.
pub fn load(path: &Path) -> Result<Outline, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    Outline::from_text(&text, ext).map_err(|e| format!("{}: {e}", path.display()))
}

/// Writes `o` to `path`, whose extension must be its type's; an existing file only with
/// `overwrite`.
pub fn save(path: &Path, o: &Outline, overwrite: bool) -> Result<(), String> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    if Kind::from_extension(ext) != Some(o.kind()) {
        return Err(format!(
            "{}: an {} is saved as .{}",
            path.display(),
            o.kind().label(),
            o.kind().extension()
        ));
    }
    if path.exists() && !overwrite {
        return Err(format!("{} exists already", path.display()));
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::write(path, o.to_text()?).map_err(|e| format!("{}: {e}", path.display()))
}

/// Copy (MD-056): the outline at `from` as `name` in `dir`, of the same type. The new path.
pub fn copy(from: &Path, dir: &Path, name: &str) -> Result<PathBuf, String> {
    let o = load(from)?;
    let to = path_of(dir, name, o.kind());
    save(&to, &o, false)?;
    Ok(to)
}

/// The outline files in `dir`, by name.
pub fn list(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .and_then(Kind::from_extension)
                .is_some()
        })
        .collect();
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outlines_are_saved_copied_and_keep_their_type() {
        // MD-054 AC: a file renamed to the other type does not load; MD-056: copy.
        let tmp = tempfile::tempdir().unwrap();
        let path = path_of(tmp.path(), "Rail 35", Kind::Extrusion);
        let o = Outline::new(Kind::Extrusion);
        save(&path, &o, false).unwrap();
        assert!(save(&path, &o, false).is_err(), "exists");
        assert_eq!(load(&path).unwrap(), o);
        let wrong = tmp.path().join("Rail 35.sscho1");
        std::fs::copy(&path, &wrong).unwrap();
        assert!(load(&wrong).is_err());
        assert!(save(&wrong, &o, true).is_err());
        let copied = copy(&path, tmp.path(), "Rail 35 copy").unwrap();
        assert_eq!(load(&copied).unwrap().kind(), Kind::Extrusion);
        assert_eq!(list(tmp.path()).len(), 3);
    }
}
