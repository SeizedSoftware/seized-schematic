//! Plot frame files on disk (T5.17, ADR-0076): `<name>.sschframe` in the plot frames folder,
//! one file per frame. The delivered frames are written into the folder when it lacks them.

use std::fs;
use std::path::{Path, PathBuf};

use seized_core::plot_frame::{EXTENSION, PlotFrame};

/// The file of frame `name` in `dir`.
pub fn file(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}.{EXTENSION}"))
}

/// The names of the frames in `dir`, sorted; none when it does not exist.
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

/// Reads frame `name` from `dir`.
pub fn load(dir: &Path, name: &str) -> Result<PlotFrame, String> {
    let path = file(dir, name);
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    PlotFrame::from_toml(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// Writes `frame` to `dir` under its name, the folder made when missing.
pub fn save(dir: &Path, frame: &PlotFrame) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = file(dir, &frame.name);
    fs::write(&path, frame.to_toml()?).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

/// Writes each delivered frame whose file `dir` lacks (ADR-0076); frames there already,
/// edited or not, stay as they are. How many were written.
pub fn install_delivered(dir: &Path) -> Result<usize, String> {
    let mut n = 0;
    for f in seized_core::plot_frame::built_in() {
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
    fn delivered_frames_are_installed_once_and_edits_stay() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("frames");
        assert!(list(&dir).is_empty());
        let delivered = seized_core::plot_frame::built_in();
        assert_eq!(install_delivered(&dir).unwrap(), delivered.len());
        let mut names: Vec<_> = delivered.iter().map(|f| f.name.clone()).collect();
        names.sort();
        assert_eq!(list(&dir), names);
        let mut a3 = load(&dir, "A3 landscape").unwrap();
        assert_eq!(&a3, &seized_core::plot_frame::built_in()[0]);
        a3.columns.count = 12;
        save(&dir, &a3).unwrap();
        assert_eq!(install_delivered(&dir).unwrap(), 0);
        assert_eq!(load(&dir, "A3 landscape").unwrap().columns.count, 12);
        assert!(load(&dir, "Missing").is_err());
    }
}
