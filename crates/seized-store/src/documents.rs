//! External documents of a project (T1.23; spec PAGE-011, PRJ-003).
//!
//! An external document page refers to its file by a bare file name when the file lies in
//! the project's documents folder (`<name>.sschdata/documents/`, which backups and basic
//! projects carry), and by its full path otherwise.

use std::fs;
use std::path::{Path, PathBuf};

use seized_core::settings::PathVars;

use crate::project_file::{Result, data_dir_of};

/// Folder of stored documents inside the data folder.
pub const DOCUMENTS_DIR: &str = "documents";
/// Page property holding the reference.
pub const REFERENCE_KEY: &str = seized_core::page::EXTERNAL_DOCUMENT_KEY;

/// The documents folder of the project at `project_path`.
pub fn documents_dir(project_path: &Path) -> PathBuf {
    data_dir_of(project_path).join(DOCUMENTS_DIR)
}

/// Whether a reference is a bare file name (a stored document); one with path variables
/// points elsewhere.
pub fn is_stored(reference: &str) -> bool {
    let p = Path::new(reference);
    !reference.trim().is_empty()
        && !reference.contains("$(")
        && !p.is_absolute()
        && p.components().count() == 1
}

/// The file a reference points to, its path variables replaced.
pub fn resolve(project_path: &Path, reference: &str, vars: &PathVars) -> PathBuf {
    if is_stored(reference) {
        documents_dir(project_path).join(reference)
    } else {
        PathBuf::from(vars.expand_reference(reference))
    }
}

/// The reference to store for `file` (PAGE-011): its bare name when it lies directly in the
/// documents folder, else its full path.
pub fn reference_for(project_path: &Path, file: &Path) -> String {
    let docs = documents_dir(project_path);
    match (file.parent(), file.file_name()) {
        (Some(dir), Some(name)) if same_path(dir, &docs) => name.to_string_lossy().into_owned(),
        _ => file.to_string_lossy().into_owned(),
    }
}

/// Whether both paths lead to the same place, whatever links are on the way.
pub fn same_path(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// Copies `file` into the project's documents folder under its own name, or a free variant
/// of it (`manual (2).pdf`), and returns the bare reference.
pub fn store(project_path: &Path, file: &Path) -> Result<String> {
    let docs = documents_dir(project_path);
    fs::create_dir_all(&docs)?;
    let name = free_name(file, |n| docs.join(n).exists());
    fs::copy(file, docs.join(&name))?;
    Ok(name)
}

/// A name for `file` that `taken` does not reject: its own, else `stem (2).ext` and so on.
pub fn free_name(file: &Path, taken: impl Fn(&str) -> bool) -> String {
    let stem = file
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "document".into());
    let ext = file
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    let mut name = format!("{stem}{ext}");
    let mut n = 2;
    while taken(&name) {
        name = format!("{stem} ({n}){ext}");
        n += 1;
    }
    name
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project_file::{FixedEnv, create};

    #[test]
    fn references_are_bare_names_inside_and_paths_outside() {
        // PAGE-011 acceptance: a file outside the project, copied in, lands in the
        // documents folder and is referred to by name.
        let tmp = tempfile::tempdir().unwrap();
        let env = FixedEnv {
            user: "u".into(),
            host: "h".into(),
        };
        let p = create(tmp.path(), "P", &env).unwrap();
        let outside = tmp.path().join("manual.pdf");
        fs::write(&outside, b"%PDF").unwrap();
        assert_eq!(reference_for(&p.path, &outside), outside.to_string_lossy());
        assert!(!is_stored(&reference_for(&p.path, &outside)));
        let r = store(&p.path, &outside).unwrap();
        assert_eq!(r, "manual.pdf");
        assert!(is_stored(&r));
        assert_eq!(
            fs::read(resolve(&p.path, &r, &PathVars::new())).unwrap(),
            b"%PDF"
        );
        assert_eq!(
            reference_for(&p.path, &documents_dir(&p.path).join("manual.pdf")),
            "manual.pdf"
        );
        assert_eq!(
            store(&p.path, &outside).unwrap(),
            "manual (2).pdf",
            "free name"
        );
        assert_eq!(
            resolve(&p.path, "/x/y.pdf", &PathVars::new()),
            PathBuf::from("/x/y.pdf")
        );
        assert!(!is_stored(""));

        // PAGE-011: a reference written with a path variable resolves where it points now;
        // an unknown variable stays as written.
        let mut vars = PathVars::new();
        vars.set("MANUALS", tmp.path().display().to_string());
        assert!(!is_stored("$(MANUALS)"));
        assert!(!crate::images::is_stored("$(MANUALS)/pump.png"));
        assert_eq!(
            fs::read(resolve(&p.path, "$(MANUALS)/manual.pdf", &vars)).unwrap(),
            b"%PDF"
        );
        assert_eq!(
            resolve(&p.path, "$(NONE)/a.pdf", &vars),
            PathBuf::from("$(NONE)/a.pdf")
        );
    }
}
