//! Folder archives (ADR-0200, ADR-0187; spec ECA-052, ECA-053, ECA-066, ECA-067, ECA-070): a
//! folder as one ZIP file with a manifest naming what it holds and where it came from.
//!
//! The configuration archive (every user's, station's and company's settings, the rights
//! database, the drop-ins) is how an installation moves to a new version, how a shared
//! installation is reinstalled with every user's settings, and how a shared configuration
//! folder a wrongly started client changed is repaired. A resource archive backs up one
//! discipline's resource folder; it comes back with its full path, below a chosen folder, or
//! flat.
//!
//! An archive can also hold only what changed since another one (ECA-066): since the full one,
//! which makes a differential backup, or since the one before, an incremental backup. It names
//! the archive it builds on and every file the folder had, so restoring the archives in order
//! gives the folder exactly, or is refused.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use crate::list_file::{unzip, zip};

/// The entry naming the archive's kind, source folder and the version that wrote it.
pub const MANIFEST: &str = "seized-archive.txt";

/// What an archive holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Configuration,
    Resources,
}

impl Kind {
    fn key(self) -> &'static str {
        match self {
            Kind::Configuration => "configuration",
            Kind::Resources => "resources",
        }
    }
}

/// Where restored files go (ECA-067).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paths {
    /// Into the folder the archive was made from.
    Full,
    /// Below the target folder, keeping the tree.
    Relative,
    /// Into the target folder, every file by its name alone.
    None,
}

impl Paths {
    /// `full`, `relative` or `none`.
    pub fn of(text: &str) -> Result<Paths, String> {
        match text {
            "full" => Ok(Paths::Full),
            "relative" => Ok(Paths::Relative),
            "none" => Ok(Paths::None),
            other => Err(format!("paths are full, relative or none, not {other}")),
        }
    }
}

/// What an archive's manifest says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub kind: Kind,
    /// The folder it was made from, absolute.
    pub source: PathBuf,
    pub version: String,
    /// The archive this one holds the changes since, by [`digest`]; none in a full archive.
    pub since: Option<String>,
}

/// The SHA-256 of `bytes` in hexadecimal digits.
fn digest(bytes: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The files below `dir`, by their path relative to it with `/` separators, in name order.
fn files_below(dir: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let mut out = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        let entries = std::fs::read_dir(&d).map_err(|e| format!("{}: {e}", d.display()))?;
        for e in entries {
            let p = e.map_err(|e| format!("{}: {e}", d.display()))?.path();
            if p.is_dir() {
                todo.push(p);
            } else {
                let rel = p
                    .strip_prefix(dir)
                    .map_err(|e| e.to_string())?
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                out.push((rel, p));
            }
        }
    }
    out.sort();
    Ok(out)
}

/// The archive of folder `dir` of kind `kind`, written by program version `version`; with
/// `since`, an archive of the same folder, of the files that changed after that one only.
pub fn backup(
    dir: &Path,
    kind: Kind,
    version: &str,
    since: Option<&[u8]>,
) -> Result<Vec<u8>, String> {
    if !dir.is_dir() {
        return Err(format!("{}: no folder", dir.display()));
    }
    let source = std::path::absolute(dir).map_err(|e| e.to_string())?;
    let mut manifest = format!(
        "Seized Schematic archive\nkind {}\nsource {}\nversion {version}\n",
        kind.key(),
        source.display()
    );
    let mut before = BTreeMap::new();
    if let Some(bytes) = since {
        let entries = unzip(bytes)?;
        let m = self::manifest(&entries)?;
        if m.kind != kind || m.source != source {
            return Err(format!(
                "The earlier archive is a {} archive of {}",
                m.kind.key(),
                m.source.display()
            ));
        }
        before = held(&entries, &m)?;
        manifest.push_str(&format!("since {}\n", digest(bytes)));
    }
    let mut files = Vec::new();
    for (rel, p) in files_below(dir)? {
        let bytes = std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        if since.is_some() {
            if rel.contains('\n') {
                return Err(format!("{}: a line break in the name", p.display()));
            }
            let d = digest(&bytes);
            manifest.push_str(&format!("file {d} {rel}\n"));
            if before.get(&rel) == Some(&d) {
                continue;
            }
        }
        files.push((rel, bytes));
    }
    files.insert(0, (MANIFEST.to_string(), manifest.into_bytes()));
    let refs: Vec<(&str, Vec<u8>)> = files.iter().map(|(n, b)| (n.as_str(), b.clone())).collect();
    Ok(zip(&refs))
}

/// The files the folder had when the archive with `entries` and manifest `m` was made, by name
/// with their [`digest`]: a full archive holds them all, a later one lists them.
fn held(entries: &[(String, Vec<u8>)], m: &Manifest) -> Result<BTreeMap<String, String>, String> {
    if m.since.is_none() {
        return Ok(entries
            .iter()
            .filter(|(n, _)| n != MANIFEST)
            .map(|(n, b)| (n.clone(), digest(b)))
            .collect());
    }
    manifest_text(entries)?
        .lines()
        .filter_map(|l| l.strip_prefix("file "))
        .map(|l| {
            l.split_once(' ')
                .map(|(d, n)| (n.to_string(), d.to_string()))
                .ok_or_else(|| "The archive's list of files is damaged".to_string())
        })
        .collect()
}

/// An archive's kind, source and files.
type Contents = (Manifest, Vec<(String, Vec<u8>)>);

/// What the folder held when the last of `archives` was made. They are a full archive and those
/// made since, in order; each has to build on one of those before it.
fn contents(archives: &[Vec<u8>]) -> Result<Contents, String> {
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut last = None;
    let mut known: Vec<String> = Vec::new();
    for (k, bytes) in archives.iter().enumerate() {
        let entries = unzip(bytes)?;
        let m = manifest(&entries)?;
        match &m.since {
            None if k > 0 => return Err(format!("Archive {} is a full one", k + 1)),
            Some(_) if k == 0 => {
                return Err(
                    "The first archive holds only changes: name the full one before it".into(),
                );
            }
            Some(d) if !known.contains(d) => {
                return Err(format!(
                    "Archive {} builds on one that is missing before it",
                    k + 1
                ));
            }
            _ => {}
        }
        let list = held(&entries, &m)?;
        files.extend(entries.into_iter().filter(|(n, _)| n != MANIFEST));
        files.retain(|n, _| list.contains_key(n));
        if let Some((n, _)) = list
            .iter()
            .find(|(n, d)| files.get(*n).is_none_or(|b| digest(b) != **d))
        {
            return Err(format!("{n}: missing in the archives or damaged"));
        }
        known.push(digest(bytes));
        last = Some(m);
    }
    let m = last.ok_or("No archive")?;
    Ok((m, files.into_iter().collect()))
}

/// The text of an archive's manifest.
fn manifest_text(entries: &[(String, Vec<u8>)]) -> Result<String, String> {
    entries
        .iter()
        .find(|(n, _)| n == MANIFEST)
        .map(|(_, b)| String::from_utf8_lossy(b).into_owned())
        .ok_or_else(|| "This is no Seized Schematic archive".into())
}

/// The manifest of archive entries `entries`.
fn manifest(entries: &[(String, Vec<u8>)]) -> Result<Manifest, String> {
    let text = manifest_text(entries)?;
    let field = |k: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(&format!("{k} ")))
            .map(str::to_string)
    };
    let kind = match field("kind").as_deref() {
        Some("configuration") => Kind::Configuration,
        Some("resources") => Kind::Resources,
        _ => return Err("The archive names no kind".into()),
    };
    Ok(Manifest {
        kind,
        source: PathBuf::from(field("source").ok_or("The archive names no source")?),
        version: field("version").unwrap_or_default(),
        since: field("since"),
    })
}

/// The manifest of archive `bytes`.
pub fn read_manifest(bytes: &[u8]) -> Result<Manifest, String> {
    manifest(&unzip(bytes)?)
}

/// The path of archive entry `name` below `dir`; refused when it would leave it.
fn target(dir: &Path, name: &str) -> Result<PathBuf, String> {
    let rel = Path::new(name);
    if rel.components().any(|c| !matches!(c, Component::Normal(_))) {
        return Err(format!("{name}: not a path inside the folder"));
    }
    Ok(dir.join(rel))
}

/// Writes `files` (names and contents of an unpacked archive) into `dir`, which holds exactly
/// them afterwards. Every name is checked before anything is touched.
pub fn unpack(files: &[(String, Vec<u8>)], dir: &Path) -> Result<(), String> {
    let targets = files
        .iter()
        // A folder's own entry holds nothing.
        .filter(|(n, _)| !n.ends_with('/'))
        .map(|(n, b)| Ok((target(dir, n)?, b)))
        .collect::<Result<Vec<_>, String>>()?;
    if dir.exists() {
        std::fs::remove_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    write_all(&targets)
}

fn write_all(files: &[(PathBuf, &Vec<u8>)]) -> Result<(), String> {
    for (p, b) in files {
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        std::fs::write(p, b).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    Ok(())
}

/// Restores `archives`, a full one and those made since in order (ECA-066, ECA-067): with `Paths::Full` into the folder it was made from,
/// else into `dir` (made when missing) with its tree or flat; with `replace`, what the target
/// held before is removed first, so it holds exactly the archive (the repair of ECA-053). The
/// archives must be of kind `kind`. The number of files written.
pub fn restore(
    archives: &[Vec<u8>],
    kind: Kind,
    dir: &Path,
    paths: Paths,
    replace: bool,
) -> Result<usize, String> {
    let (m, entries) = contents(archives)?;
    if m.kind != kind {
        return Err(format!(
            "This is a {} archive, not a {} archive",
            m.kind.key(),
            kind.key()
        ));
    }
    let dir = match paths {
        Paths::Full => m.source.clone(),
        Paths::Relative | Paths::None => dir.to_path_buf(),
    };
    // Every name is checked before anything is touched.
    let mut files: Vec<(PathBuf, &Vec<u8>)> = Vec::new();
    for (n, b) in &entries {
        let p = target(&dir, n)?;
        let p = match paths {
            Paths::None => dir.join(p.file_name().ok_or_else(|| format!("{n}: no file name"))?),
            _ => p,
        };
        if files.iter().any(|(q, _)| *q == p) {
            return Err(format!(
                "{}: two files of the archive have this name",
                p.display()
            ));
        }
        files.push((p, b));
    }
    if replace && dir.exists() {
        for e in std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))? {
            let p = e.map_err(|e| e.to_string())?.path();
            if p.is_dir() {
                std::fs::remove_dir_all(&p)
            } else {
                std::fs::remove_file(&p)
            }
            .map_err(|e| format!("{}: {e}", p.display()))?;
        }
    }
    write_all(&files)?;
    Ok(files.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unpacking_replaces_the_folder_and_never_leaves_it() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("a");
        let file = |n: &str| (n.to_string(), b"x".to_vec());
        unpack(&[file("old"), file("sub/")], &dir).unwrap();
        for bad in ["../b", "/b", "sub/../../b"] {
            assert!(unpack(&[file("new"), file(bad)], &dir).is_err(), "{bad}");
        }
        assert!(dir.join("old").is_file(), "refused before anything changed");
        unpack(&[file("sub/new")], &dir).unwrap();
        assert!(dir.join("sub/new").is_file() && !dir.join("old").exists());
    }

    #[test]
    fn a_configuration_comes_back_and_a_repair_removes_what_was_added() {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("configuration");
        std::fs::create_dir_all(config.join("user")).unwrap();
        std::fs::create_dir_all(config.join("company")).unwrap();
        std::fs::write(config.join("user/ada.toml"), "a = 1\n").unwrap();
        std::fs::write(config.join("user/bob.toml"), "b = 2\n").unwrap();
        std::fs::write(config.join("company/basic.toml"), "c = 3\n").unwrap();
        let archive = backup(&config, Kind::Configuration, "1.0", None).unwrap();
        let m = read_manifest(&archive).unwrap();
        assert_eq!((m.kind, m.version.as_str()), (Kind::Configuration, "1.0"));
        let restore = |dir: &Path, replace| {
            super::restore(
                std::slice::from_ref(&archive),
                Kind::Configuration,
                dir,
                Paths::Relative,
                replace,
            )
        };
        // ECA-070 AC: after a reinstall, every user's settings are back.
        let fresh = tmp.path().join("new");
        assert_eq!(restore(&fresh, false), Ok(3));
        assert_eq!(
            std::fs::read_to_string(fresh.join("user/ada.toml")).unwrap(),
            "a = 1\n"
        );
        assert_eq!(
            std::fs::read_to_string(fresh.join("user/bob.toml")).unwrap(),
            "b = 2\n"
        );
        // ECA-053 AC: a client started without its own folders wrote into the shared one;
        // the repair restores it exactly.
        std::fs::write(config.join("user/bob.toml"), "polluted\n").unwrap();
        std::fs::create_dir_all(config.join("stray")).unwrap();
        std::fs::write(config.join("stray/cache.bin"), "x").unwrap();
        restore(&config, true).unwrap();
        assert_eq!(
            std::fs::read_to_string(config.join("user/bob.toml")).unwrap(),
            "b = 2\n"
        );
        assert!(!config.join("stray").exists());
        // Not an archive of ours, the wrong kind, and names leaving the folder, are refused
        // untouched.
        let none = super::restore(
            &[zip(&[("x.toml", b"x".to_vec())])],
            Kind::Configuration,
            &fresh,
            Paths::Relative,
            true,
        );
        assert!(none.is_err());
        assert!(
            super::restore(
                std::slice::from_ref(&archive),
                Kind::Resources,
                &fresh,
                Paths::Relative,
                true
            )
            .is_err()
        );
        let manifest = format!("kind configuration\nsource {}\n", fresh.display());
        let evil = zip(&[
            (MANIFEST, manifest.into_bytes()),
            ("../escape.txt", b"x".to_vec()),
        ]);
        assert!(
            super::restore(&[evil], Kind::Configuration, &fresh, Paths::Relative, true).is_err()
        );
        assert!(fresh.join("user/ada.toml").exists(), "nothing removed");
        assert!(!tmp.path().join("escape.txt").exists());
        assert!(
            backup(
                &tmp.path().join("nowhere"),
                Kind::Configuration,
                "1.0",
                None
            )
            .is_err()
        );
    }

    #[test]
    fn a_resource_folder_comes_back_with_full_relative_or_no_paths() {
        // ECA-067 AC: restore reproduces the folder tree.
        let tmp = tempfile::tempdir().unwrap();
        let res = tmp.path().join("resources").join("ECAD");
        for (p, t) in [
            ("Page/Motors.sschpm", "m"),
            ("Window/Valve.sschwm", "v"),
            ("readme.txt", "r"),
        ] {
            let f = res.join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, t).unwrap();
        }
        let archive = backup(&res, Kind::Resources, "1.0", None).unwrap();
        // Full path: the original folder, cleared first (the demo model's files gone).
        std::fs::write(res.join("demo.sschpm"), "demo").unwrap();
        std::fs::remove_file(res.join("Page/Motors.sschpm")).unwrap();
        assert_eq!(
            restore(
                std::slice::from_ref(&archive),
                Kind::Resources,
                Path::new("ignored"),
                Paths::Full,
                true
            ),
            Ok(3)
        );
        assert_eq!(
            std::fs::read_to_string(res.join("Page/Motors.sschpm")).unwrap(),
            "m"
        );
        assert!(!res.join("demo.sschpm").exists());
        // Relative: the same tree below another folder.
        let other = tmp.path().join("other");
        restore(
            std::slice::from_ref(&archive),
            Kind::Resources,
            &other,
            Paths::Relative,
            false,
        )
        .unwrap();
        assert!(other.join("Window/Valve.sschwm").exists() && other.join("readme.txt").exists());
        // No paths: every file directly in the folder.
        let flat = tmp.path().join("flat");
        restore(&[archive], Kind::Resources, &flat, Paths::None, false).unwrap();
        assert!(flat.join("Motors.sschpm").exists() && flat.join("Valve.sschwm").exists());
        assert_eq!(Paths::of("relative"), Ok(Paths::Relative));
        assert!(Paths::of("deep").is_err());
    }

    #[test]
    fn differential_and_incremental_backups_restore_the_folder_of_their_day() {
        // ECA-066: a differential backup needs the full one and itself, an incremental one
        // every one before it.
        let tmp = tempfile::tempdir().unwrap();
        let res = tmp.path().join("res");
        std::fs::create_dir_all(res.join("a")).unwrap();
        let write = |n: &str, t: &str| std::fs::write(res.join(n), t).unwrap();
        write("a/one", "1");
        write("two", "2");
        write("three", "3");
        let make = |since: Option<&Vec<u8>>| {
            backup(&res, Kind::Resources, "1.0", since.map(Vec::as_slice)).unwrap()
        };
        let full = make(None);
        write("two", "2b");
        write("four", "4");
        let monday = make(Some(&full));
        std::fs::remove_file(res.join("three")).unwrap();
        write("a/one", "1b");
        let incremental = make(Some(&monday));
        let differential = make(Some(&full));
        let names = |b: &[u8]| -> Vec<String> {
            unzip(b)
                .unwrap()
                .into_iter()
                .map(|(n, _)| n)
                .filter(|n| n != MANIFEST)
                .collect()
        };
        assert_eq!(names(&monday), ["four", "two"]);
        assert_eq!(names(&incremental), ["a/one"]);
        assert_eq!(names(&differential), ["a/one", "four", "two"]);
        let into = tmp.path().join("into");
        let restored = |chain: &[&Vec<u8>]| {
            let chain: Vec<Vec<u8>> = chain.iter().map(|b| b.to_vec()).collect();
            restore(&chain, Kind::Resources, &into, Paths::Relative, true)?;
            Ok::<_, String>(
                files_below(&into)?
                    .into_iter()
                    .map(|(n, p)| (n, std::fs::read_to_string(p).unwrap()))
                    .collect::<BTreeMap<_, _>>(),
            )
        };
        let day = |files: &[(&str, &str)]| -> Result<BTreeMap<String, String>, String> {
            Ok(files
                .iter()
                .map(|(n, t)| (n.to_string(), t.to_string()))
                .collect())
        };
        let tuesday = day(&[("a/one", "1b"), ("four", "4"), ("two", "2b")]);
        assert_eq!(
            restored(&[&full, &monday]),
            day(&[("a/one", "1"), ("four", "4"), ("three", "3"), ("two", "2b")])
        );
        assert_eq!(restored(&[&full, &monday, &incremental]), tuesday);
        assert_eq!(restored(&[&full, &differential]), tuesday);
        // Named with a gap, in the wrong order or without the full one, nothing is touched.
        for wrong in [
            &[&full, &incremental][..],
            &[&full, &incremental, &monday],
            &[&monday, &incremental],
            &[&full, &full],
            &[],
        ] {
            assert!(restored(wrong).is_err());
        }
        assert_eq!(files_below(&into).unwrap().len(), 3);
        // An archive of another folder is nothing to build on.
        let other = tmp.path().join("other");
        std::fs::create_dir_all(&other).unwrap();
        assert!(backup(&other, Kind::Resources, "1.0", Some(&full)).is_err());
    }
}
