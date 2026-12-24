//! Part models of a project (T8.3, ADR-0120): tessellated meshes stored by content under
//! `<data dir>/models/<sha-256>.szm`, written once and never changed, so equal meshes share
//! a file and placements refer to them by hash.

use std::fs;
use std::path::{Path, PathBuf};

use seized_geom::model3d::Model;
use sha2::{Digest, Sha256};

use crate::project_file::data_dir_of;

/// Folder of stored models inside the data folder.
pub const MODELS_DIR: &str = "models";
const EXTENSION: &str = "szm";

/// The models folder of the project at `project_path`.
pub fn models_dir(project_path: &Path) -> PathBuf {
    data_dir_of(project_path).join(MODELS_DIR)
}

/// The hash a model is stored under: SHA-256 of its stored form, lower-case hex.
pub fn hash_of(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Whether `hash` looks like a stored model's name: anything else is refused before it
/// becomes a path.
pub fn is_hash(hash: &str) -> bool {
    hash.len() == 64
        && hash
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The file model `hash` has in models folder `dir`; none for what is no hash.
pub fn file_in(dir: &Path, hash: &str) -> Option<PathBuf> {
    is_hash(hash).then(|| dir.join(format!("{hash}.{EXTENSION}")))
}

/// The file model `hash` of the project at `project_path` has.
pub fn file_of(project_path: &Path, hash: &str) -> Result<PathBuf, String> {
    file_in(&models_dir(project_path), hash)
        .ok_or_else(|| format!("{hash} is not a part model reference"))
}

/// Stores `model`, returning its hash; a model already stored is not written again.
pub fn store(project_path: &Path, model: &Model) -> Result<String, String> {
    let bytes = model.encode();
    let hash = hash_of(&bytes);
    let file = file_of(project_path, &hash)?;
    if file.exists() {
        return Ok(hash);
    }
    let dir = models_dir(project_path);
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    // Written beside and renamed, so a crash never leaves a partial file under the hash.
    let tmp = dir.join(format!("{hash}.tmp"));
    fs::write(&tmp, &bytes).map_err(|e| format!("{}: {e}", tmp.display()))?;
    fs::rename(&tmp, &file).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(hash)
}

/// The model stored under `hash`.
pub fn load(project_path: &Path, hash: &str) -> Result<Model, String> {
    load_in(&models_dir(project_path), hash)
}

/// The model stored under `hash` in models folder `dir`.
pub fn load_in(dir: &Path, hash: &str) -> Result<Model, String> {
    let file = file_in(dir, hash).ok_or_else(|| format!("{hash} is not a part model reference"))?;
    let bytes = fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    if hash_of(&bytes) != hash {
        return Err(format!("{} is damaged", file.display()));
    }
    Model::decode(&bytes).map_err(|e| format!("{}: {e}", file.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_geom::view3d::v3;

    #[test]
    fn models_are_stored_once_by_content_and_damage_is_detected() {
        let tmp = tempfile::tempdir().unwrap();
        let project = tmp.path().join("P.sschproj");
        let m = Model {
            positions: vec![v3(0.0, 0.0, 0.0), v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0)],
            triangles: vec![[0, 1, 2]],
            ..Model::default()
        };
        let h = store(&project, &m).unwrap();
        assert_eq!(store(&project, &m).unwrap(), h);
        assert_eq!(fs::read_dir(models_dir(&project)).unwrap().count(), 1);
        assert_eq!(load(&project, &h).unwrap(), m);
        assert!(load(&project, "../../etc/passwd").is_err());
        let mut bytes = fs::read(file_of(&project, &h).unwrap()).unwrap();
        bytes[12] ^= 1;
        fs::write(file_of(&project, &h).unwrap(), bytes).unwrap();
        assert!(load(&project, &h).unwrap_err().contains("damaged"));
    }
}
