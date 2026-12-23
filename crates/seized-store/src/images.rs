//! Image files of a project (T2.20; spec GED-043, PAGE-026).
//!
//! An image element refers to its file by a path relative to the project's images folder
//! (`<name>.sschdata/images/`, which backups and basic projects carry) when the image was
//! copied into the project, and by its full path when it is only referenced. Copies go to a
//! sub-folder named after the folder they came from.

use std::fs;
use std::path::{Path, PathBuf};

use seized_core::settings::PathVars;

use crate::documents::free_name;
use crate::project_file::{Result, data_dir_of};

/// Folder of stored images inside the data folder.
pub const IMAGES_DIR: &str = "images";

/// The file extensions images may have (GED-043).
pub const EXTENSIONS: &[&str] = &["jpg", "jpeg", "bmp", "ico", "png", "tif", "tiff", "gif"];

/// Whether `file` has an image extension.
pub fn is_image(file: &Path) -> bool {
    file.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

/// The images folder of the project at `project_path`.
pub fn images_dir(project_path: &Path) -> PathBuf {
    data_dir_of(project_path).join(IMAGES_DIR)
}

/// Whether a reference points into the images folder (a stored image); one with path
/// variables points elsewhere.
pub fn is_stored(reference: &str) -> bool {
    !reference.trim().is_empty() && !reference.contains("$(") && Path::new(reference).is_relative()
}

/// The file a reference points to, its path variables replaced.
pub fn resolve(project_path: &Path, reference: &str, vars: &PathVars) -> PathBuf {
    if is_stored(reference) {
        images_dir(project_path).join(reference)
    } else {
        PathBuf::from(vars.expand_reference(reference))
    }
}

/// Copies `file` into the images folder, in a sub-folder named after the folder it came
/// from (GED-043), under its own name or a free variant; with `overwrite` an image of the
/// same name there is replaced. Returns the reference: the path below the images folder.
pub fn store(project_path: &Path, file: &Path, overwrite: bool) -> Result<String> {
    let sub = sub_folder_of(file);
    let dir = images_dir(project_path).join(&sub);
    fs::create_dir_all(&dir)?;
    let name = if overwrite {
        file.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "image".into())
    } else {
        free_name(file, |n| dir.join(n).exists())
    };
    fs::copy(file, dir.join(&name))?;
    Ok(format!("{sub}/{name}"))
}

/// The sub-folder of the images folder a copy of `file` goes to: named after the folder
/// `file` is in (GED-043).
pub fn sub_folder_of(file: &Path) -> String {
    file.parent()
        .and_then(Path::file_name)
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "images".into())
}

/// Whether the images folder already has an image of `file`'s name in its sub-folder: copying
/// asks before overwriting it (GED-043).
pub fn already_stored(project_path: &Path, file: &Path) -> bool {
    match (file.parent().and_then(Path::file_name), file.file_name()) {
        (Some(sub), Some(name)) => images_dir(project_path).join(sub).join(name).exists(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project_file::{FixedEnv, create};

    #[test]
    fn copied_images_land_in_a_folder_named_after_their_source() {
        // GED-043 acceptance: a PNG inserted with Copy exists under the project's images.
        let tmp = tempfile::tempdir().unwrap();
        let env = FixedEnv {
            user: "u".into(),
            host: "h".into(),
        };
        let p = create(tmp.path(), "P", &env).unwrap();
        let src = tmp.path().join("photos");
        fs::create_dir_all(&src).unwrap();
        let png = src.join("pump.png");
        fs::write(&png, b"png").unwrap();
        assert!(is_image(&png) && !is_image(&tmp.path().join("a.pdf")));
        assert!(!already_stored(&p.path, &png));
        let r = store(&p.path, &png, false).unwrap();
        assert_eq!(r, "photos/pump.png");
        assert!(is_stored(&r));
        assert_eq!(
            fs::read(resolve(&p.path, &r, &PathVars::new())).unwrap(),
            b"png"
        );
        assert!(already_stored(&p.path, &png));
        assert_eq!(store(&p.path, &png, false).unwrap(), "photos/pump (2).png");
        assert_eq!(store(&p.path, &png, true).unwrap(), "photos/pump.png");
        let referenced = png.to_string_lossy().into_owned();
        assert!(!is_stored(&referenced));
        assert_eq!(resolve(&p.path, &referenced, &PathVars::new()), png);
    }
}
