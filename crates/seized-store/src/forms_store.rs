//! Form files on disk (T5.15, ADR-0066): `<name>.sschform` in the forms folder, one file per
//! form, so editing one never touches another.

use std::fs;
use std::path::{Path, PathBuf};

use seized_core::form::{EXTENSION, Form};

/// The file of form `name` in `dir`.
pub fn file(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}.{EXTENSION}"))
}

/// The names of the forms in `dir`, sorted; none when it does not exist.
pub fn list(dir: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == EXTENSION))
        .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .collect();
    names.sort();
    names
}

/// Reads form `name` from `dir`.
pub fn load(dir: &Path, name: &str) -> Result<Form, String> {
    let path = file(dir, name);
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    Form::from_toml(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// Writes `form` to `dir` under its name, the folder made when missing.
pub fn save(dir: &Path, form: &Form) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = file(dir, &form.name);
    fs::write(&path, form.to_toml()?).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

/// Writes each delivered form whose file `dir` lacks (ADR-0191); forms there already,
/// edited or not, stay as they are. How many were written.
pub fn install_delivered(dir: &Path) -> Result<usize, String> {
    let mut n = 0;
    for f in seized_core::form_starter::delivered() {
        if !file(dir, &f.name).exists() {
            save(dir, f)?;
            n += 1;
        }
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delivered_forms_are_installed_once_and_edits_stay() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("forms");
        let all = seized_core::form_starter::delivered().len();
        assert_eq!(install_delivered(&dir).unwrap(), all);
        let mut f = load(&dir, "Parts list").unwrap();
        f.rows = 7;
        save(&dir, &f).unwrap();
        fs::remove_file(file(&dir, "Cable diagram")).unwrap();
        assert_eq!(install_delivered(&dir).unwrap(), 1, "only the missing one");
        assert_eq!(load(&dir, "Parts list").unwrap().rows, 7, "the edit stays");
    }

    #[test]
    fn forms_are_files_of_their_own() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("forms");
        assert!(list(&dir).is_empty());
        let mut f = Form::new("Parts list", "parts_list");
        save(&dir, &f).unwrap();
        f.name = "Cables".into();
        f.form_type = "cable_overview".into();
        save(&dir, &f).unwrap();
        assert_eq!(list(&dir), ["Cables", "Parts list"]);
        assert_eq!(load(&dir, "Cables").unwrap().form_type, "cable_overview");
        assert!(load(&dir, "Missing").is_err());
    }
}
