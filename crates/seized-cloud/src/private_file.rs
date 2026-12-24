//! Files that hold a secret of the user: a sign-in, the password of a proxy.

use std::path::Path;

/// Writes `text` to `file`, readable and writable by the user only, making its folder.
pub fn write(file: &Path, text: &str) -> Result<(), String> {
    let wrong = |e: std::io::Error| format!("{}: {e}", file.display());
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder).map_err(wrong)?;
    }
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(file)
            .map_err(wrong)?;
        // One that is there already keeps the rights it had.
        f.set_permissions(std::fs::Permissions::from_mode(0o600))
            .and_then(|()| f.write_all(text.as_bytes()))
            .map_err(wrong)
    }
    #[cfg(not(unix))]
    std::fs::write(file, text).map_err(wrong)
}
