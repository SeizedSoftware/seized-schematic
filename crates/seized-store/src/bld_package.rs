//! A generator library with the files its typicals use, in one ZIP archive (ADR-0309; spec
//! BLD-001, BLD-006): how the program shares it on the organization's server, and how the
//! server and other members read it. `library.sbldx` is the library file, what lies below
//! `files/` are the files as they lie below the macro folder.

use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

use seized_core::bld::Library;
use seized_core::bld_share::{check, files};
use zip::ZipArchive;
use zip::write::{SimpleFileOptions, ZipWriter};

use crate::bld_store::{library_text, read_library};

const LIBRARY: &str = "library.sbldx";
const FILES: &str = "files/";

/// The longest library file that is read, in bytes: everybody who answers a questionnaire has
/// the server read it.
const LONGEST_LIBRARY: u64 = 16 << 20;
/// What the files may come to when they are unpacked.
const LONGEST_FILES: u64 = 1 << 30;

fn failed(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// A file as the package names it: with `/` on every system.
fn entry(file: &str) -> String {
    format!("{FILES}{}", file.replace('\\', "/"))
}

/// Every file the versions of `lib` use.
fn all_files(lib: &Library) -> std::collections::BTreeSet<String> {
    let contents = std::iter::once(&lib.editing).chain(lib.versions.iter().map(|v| &v.content));
    contents.flat_map(files).map(|f| entry(&f)).collect()
}

/// Writes library `lib` with the files its versions use, from macro folder `macros`, to `out`.
pub fn pack(lib: &Library, macros: &Path, out: &Path) -> Result<(), String> {
    check(lib)?;
    let mut zip = ZipWriter::new(File::create(out).map_err(failed)?);
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    zip.start_file(LIBRARY, options).map_err(failed)?;
    zip.write_all(library_text(lib).map_err(failed)?.as_bytes())
        .map_err(failed)?;
    for name in all_files(lib) {
        let file = macros.join(&name[FILES.len()..]);
        let mut from = File::open(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        zip.start_file(&*name, options).map_err(failed)?;
        std::io::copy(&mut from, &mut zip).map_err(failed)?;
    }
    zip.finish().map_err(failed)?.sync_all().map_err(failed)
}

fn open(package: File) -> Result<ZipArchive<File>, String> {
    ZipArchive::new(package).map_err(|_| "This is no shared generator library".to_string())
}

fn library(zip: &mut ZipArchive<File>) -> Result<Library, String> {
    let f = zip
        .by_name(LIBRARY)
        .map_err(|_| "This is no shared generator library")?;
    let mut text = String::new();
    f.take(LONGEST_LIBRARY + 1)
        .read_to_string(&mut text)
        .map_err(failed)?;
    if text.len() as u64 > LONGEST_LIBRARY {
        return Err("The library is too large to be shared".into());
    }
    read_library(&text).map_err(failed)
}

/// The library in `package`.
pub fn read(package: File) -> Result<Library, String> {
    library(&mut open(package)?)
}

/// The library in `package`, which somebody else made: it can be evaluated and has its files.
pub fn read_checked(package: File) -> Result<Library, String> {
    checked(&mut open(package)?)
}

fn checked(zip: &mut ZipArchive<File>) -> Result<Library, String> {
    let lib = library(zip)?;
    check(&lib)?;
    match all_files(&lib)
        .iter()
        .find(|f| zip.index_for_name(f).is_none())
    {
        Some(f) => Err(format!("{} is missing in the library", &f[FILES.len()..])),
        None => Ok(lib),
    }
}

/// Unpacks the files the library in `package` uses into macro folder `macros`; a file that is
/// there stays unless `overwrite`. The library, and the files that stayed though they differ.
pub fn unpack(
    package: File,
    macros: &Path,
    overwrite: bool,
) -> Result<(Library, Vec<String>), String> {
    let mut zip = open(package)?;
    let lib = checked(&mut zip)?;
    let mut room = LONGEST_FILES;
    let mut kept = Vec::new();
    // Only what the library names, which `check` found below the folder.
    for name in all_files(&lib) {
        let mut data = Vec::new();
        zip.by_name(&name)
            .map_err(failed)?
            .take(room + 1)
            .read_to_end(&mut data)
            .map_err(failed)?;
        room = room
            .checked_sub(data.len() as u64)
            .ok_or("The files of the library are too large")?;
        let file = macros.join(&name[FILES.len()..]);
        if !overwrite && file.exists() {
            if std::fs::read(&file).map_err(failed)? != data {
                kept.push(name[FILES.len()..].to_string());
            }
            continue;
        }
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir).map_err(failed)?;
        }
        std::fs::write(&file, data).map_err(|e| format!("{}: {e}", file.display()))?;
    }
    Ok((lib, kept))
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::bld::TypicalKind;
    use seized_core::bld_layout::Script;
    use seized_core::bld_typicals::create;

    #[test]
    fn a_library_goes_with_its_files_and_nothing_lands_beside_the_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let (here, there) = (tmp.path().join("here"), tmp.path().join("there"));
        std::fs::create_dir_all(here.join("sub")).unwrap();
        std::fs::write(here.join("sub/run.rhai"), "one").unwrap();
        let mut lib = Library::new("Machines").unwrap();
        create(&mut lib.editing, TypicalKind::Script, "Run").unwrap();
        let script = |lib: &mut Library, file: &str| {
            lib.editing.typicals[0].script = Some(Script {
                file: file.into(),
                status: Default::default(),
                parameters: Vec::new(),
            });
        };
        script(&mut lib, "sub\\run.rhai");
        let package = tmp.path().join("p.zip");
        let shared = || File::open(&package).unwrap();
        pack(&lib, &here, &package).unwrap();
        assert_eq!(read_checked(shared()).unwrap(), lib);
        assert_eq!(
            unpack(shared(), &there, false).unwrap(),
            (lib.clone(), vec![])
        );
        let copy = there.join("sub/run.rhai");
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), "one");
        // What is there already stays, and is named when it differs.
        std::fs::write(&copy, "two").unwrap();
        assert_eq!(unpack(shared(), &there, false).unwrap().1, ["sub/run.rhai"]);
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), "two");
        unpack(shared(), &there, true).unwrap();
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), "one");
        // Neither a file outside nor one that is not there.
        script(&mut lib, "../run.rhai");
        assert!(
            pack(&lib, &here, &package)
                .unwrap_err()
                .contains("macro folder")
        );
        script(&mut lib, "gone.rhai");
        assert!(pack(&lib, &here, &package).is_err());
        let mut zip = ZipWriter::new(File::create(&package).unwrap());
        zip.start_file(LIBRARY, SimpleFileOptions::default())
            .unwrap();
        zip.write_all(library_text(&lib).unwrap().as_bytes())
            .unwrap();
        zip.finish().unwrap();
        assert_eq!(
            unpack(shared(), &there, true).unwrap_err(),
            "gone.rhai is missing in the library"
        );
    }
}
