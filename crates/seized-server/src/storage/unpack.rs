//! The documents and images of an uploaded project as files beside it (CLD-030): below a folder
//! named after the project, in `Documents` and `Images`, with the folders they have in it.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};
use seized_core::cloud::ItemKind;
use seized_store::project_file::ProjectError;

use super::{Incoming, Received, bad, check_name, hash_file, put_item};
use crate::{ApiError, Caller, internal};

/// A file taken out of a project, with the folders it goes to below the project's.
pub(crate) struct Unpacked {
    folders: Vec<String>,
    name: String,
    file: Received,
}

impl Unpacked {
    pub(crate) fn size(&self) -> u64 {
        self.file.size
    }
}

struct Failed(ApiError);

impl From<ProjectError> for Failed {
    fn from(e: ProjectError) -> Failed {
        Failed(bad(format!("The project cannot be unpacked: {e}")))
    }
}

/// The folder `path` in a project's data folder goes to, and its name there. None for a path
/// this program never writes: the project may come from anywhere.
fn place(path: &str) -> Option<(Vec<String>, String)> {
    let mut parts: Vec<&str> = path.split('/').collect();
    let name = parts.pop()?;
    let label = match *parts.first()? {
        seized_store::documents::DOCUMENTS_DIR => "Documents",
        seized_store::images::IMAGES_DIR => "Images",
        _ => return None,
    };
    parts[0] = label;
    let good = |n: &str| check_name(n).ok().map(str::to_string);
    let folders = parts.into_iter().map(good).collect::<Option<Vec<_>>>()?;
    Some((folders, good(name)?))
}

/// The documents and images in the backup at `archive`, as temporary files.
pub(crate) fn read(dir: &Path, archive: &Path) -> Result<Vec<Unpacked>, ApiError> {
    let mut out = Vec::new();
    seized_store::backup::each_document(archive, |path, data| {
        let Some((folders, name)) = place(path) else {
            return Ok(());
        };
        let incoming = Incoming::new(dir).map_err(Failed)?;
        std::fs::write(&incoming.path, data).map_err(|e| Failed(internal(e)))?;
        let (sha, size) = hash_file(&incoming.path).map_err(Failed)?;
        out.push(Unpacked {
            folders,
            name,
            file: Received {
                incoming,
                sha,
                size,
            },
        });
        Ok(())
    })
    .map_err(|Failed(e)| e)?;
    Ok(out)
}

/// The folder `name` in `parent`, made when it is missing.
fn folder(c: &Connection, who: &Caller, parent: &str, name: &str) -> Result<String, ApiError> {
    let there: Option<String> = c
        .query_row(
            "SELECT id FROM folders WHERE organization = ?1 AND parent = ?2 AND name = ?3",
            params![who.organization, parent, name],
            |r| r.get(0),
        )
        .optional()
        .map_err(internal)?;
    if let Some(id) = there {
        return Ok(id);
    }
    let id = uuid::Uuid::new_v4().to_string();
    c.execute(
        "INSERT INTO folders (id, organization, parent, name, owner) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![id, who.organization, parent, name, who.account.id],
    )
    .map_err(internal)?;
    Ok(id)
}

/// Puts `files` below the folder of project `name` in `parent`, replacing those of the same
/// name.
pub(crate) fn store(
    c: &Connection,
    dir: &Path,
    who: &Caller,
    parent: &str,
    name: &str,
    files: Vec<Unpacked>,
    replaced: &mut Vec<String>,
) -> Result<(), ApiError> {
    if files.is_empty() {
        return Ok(());
    }
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let project = folder(c, who, parent, stem)?;
    for f in files {
        let mut at = project.clone();
        for name in &f.folders {
            at = folder(c, who, &at, name)?;
        }
        put_item(
            c,
            dir,
            who,
            (&at, ItemKind::File, &f.name),
            f.file,
            replaced,
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::place;

    #[test]
    fn a_file_goes_below_its_label_and_never_elsewhere() {
        let (folders, name) = place("documents/pumps/manual.pdf").unwrap();
        assert_eq!(
            (folders, name.as_str()),
            (vec!["Documents".into(), "pumps".into()], "manual.pdf")
        );
        assert_eq!(place("images/a.png").unwrap().0, ["Images"]);
        for path in [
            "documents",
            "documents/../x",
            "images//x",
            "images/",
            "private/x",
            "images/a\\b",
        ] {
            assert_eq!(place(path), None, "{path}");
        }
    }
}
