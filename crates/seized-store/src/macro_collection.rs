//! The macro collection (T6.2; spec DEV-013): an index of the macros below the macro
//! directory, feeding the insert center and, with its page macros, the macro choice.
//!
//! The directories to include and the exceptions are folders below the macro root; none
//! included means the whole root. A macro in an excluded folder is left out even when an
//! included folder holds it. The index is rebuilt from the files: reading a macro file reads
//! only its variants' descriptions (ADR-0086).

use std::path::{Path, PathBuf};

use seized_core::macros::Kind;

/// One macro of the collection.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub kind: Kind,
    /// The folder holding it, relative to the macro root ('/'-separated; empty: the root).
    pub dir: String,
    /// Its variants: letter and description.
    pub variants: Vec<(char, String)>,
    /// The CAD format it was converted from (MAC-016); empty: drawn in a project.
    pub source_format: String,
}

/// Which folders the collection covers.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Spec {
    pub root: PathBuf,
    /// Folders to include, relative to the root or absolute below it; empty: the root.
    pub include: Vec<String>,
    /// Folders to leave out, the same way.
    pub exclude: Vec<String>,
}

impl Spec {
    /// The folder `entry` names: relative to the root, or absolute; none outside the root.
    fn folder(&self, entry: &str) -> Option<PathBuf> {
        let entry = entry.trim();
        if entry.is_empty() {
            return None;
        }
        let p = Path::new(entry);
        let full = if p.is_absolute() {
            p.to_path_buf()
        } else {
            self.root.join(p)
        };
        full.starts_with(&self.root).then_some(full)
    }
}

/// The index of `spec`: its macros by folder and name, and the problems met (folders
/// outside the root, files that do not read).
pub fn scan(spec: &Spec) -> (Vec<Entry>, Vec<String>) {
    let mut problems = Vec::new();
    let mut roots: Vec<PathBuf> = Vec::new();
    for i in &spec.include {
        match spec.folder(i) {
            Some(f) => roots.push(f),
            None if i.trim().is_empty() => {}
            None => problems.push(format!("{i} is not below the macro directory")),
        }
    }
    if roots.is_empty() {
        roots.push(spec.root.clone());
    }
    // NEWS-032: exceptions, like specified folders, lie below the macro directory.
    let mut excluded: Vec<PathBuf> = Vec::new();
    for e in &spec.exclude {
        match spec.folder(e) {
            Some(f) => excluded.push(f),
            None if e.trim().is_empty() => {}
            None => problems.push(format!("{e} is not below the macro directory")),
        }
    }
    let mut files: Vec<PathBuf> = Vec::new();
    for r in &roots {
        walk(r, &excluded, &mut files);
    }
    files.sort();
    files.dedup();
    let mut out = Vec::new();
    for path in files {
        let Some(kind) = Kind::of_path(&path) else {
            continue;
        };
        match crate::macro_file::variants(&path) {
            Ok(v) => out.push(Entry {
                name: path
                    .file_stem()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default(),
                kind,
                dir: path
                    .parent()
                    .and_then(|d| d.strip_prefix(&spec.root).ok())
                    .map(|d| {
                        d.components()
                            .map(|c| c.as_os_str().to_string_lossy().to_string())
                            .collect::<Vec<_>>()
                            .join("/")
                    })
                    .unwrap_or_default(),
                source_format: v
                    .iter()
                    .map(|v| v.source_format.clone())
                    .find(|f| !f.is_empty())
                    .unwrap_or_default(),
                variants: v.into_iter().map(|v| (v.letter, v.description)).collect(),
                path,
            }),
            Err(e) => problems.push(e),
        }
    }
    (out, problems)
}

fn walk(dir: &Path, excluded: &[PathBuf], out: &mut Vec<PathBuf>) {
    if excluded.iter().any(|e| dir.starts_with(e)) {
        return;
    }
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    for e in read.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, excluded, out);
        } else if Kind::of_path(&p).is_some() {
            out.push(p);
        }
    }
}

/// The sub-folders of `dir` (relative, '/'-separated) among `entries` of `kind`, and the
/// macros directly in it.
pub fn folder<'a>(entries: &'a [Entry], kind: Kind, dir: &str) -> (Vec<String>, Vec<&'a Entry>) {
    let mut subs: Vec<String> = Vec::new();
    let mut here = Vec::new();
    for e in entries.iter().filter(|e| e.kind == kind) {
        if e.dir == dir {
            here.push(e);
            continue;
        }
        let rest = if dir.is_empty() {
            Some(e.dir.as_str())
        } else {
            e.dir.strip_prefix(dir).and_then(|r| r.strip_prefix('/'))
        };
        if let Some(first) = rest.and_then(|r| r.split('/').next())
            && !subs.iter().any(|s| s == first)
        {
            subs.push(first.to_string());
        }
    }
    subs.sort();
    here.sort_by(|a, b| a.name.cmp(&b.name));
    (subs, here)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::macro_file::{NewVariant, path_of, save};
    use seized_core::macros::Variant;

    fn macro_at(dir: &Path, name: &str, kind: Kind) {
        let v = Variant::new('A');
        save(
            &path_of(dir, name, kind),
            NewVariant {
                name,
                kind,
                variant: &v,
                elements: Vec::new(),
                dts: &Default::default(),
                page: None,
                preview: None,
            },
            false,
        )
        .unwrap();
    }

    #[test]
    fn excluded_folders_leave_the_collection() {
        // DEV-013 AC: a subfolder in Exceptions no longer shows its macros.
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        macro_at(root, "Motor", Kind::Window);
        macro_at(&root.join("drives"), "Inverter", Kind::Window);
        macro_at(&root.join("generated"), "Auto", Kind::Window);
        macro_at(root, "Coil", Kind::Symbol);
        macro_at(root, "Sheet", Kind::Page);
        let mut spec = Spec {
            root: root.to_path_buf(),
            ..Default::default()
        };
        let (all, problems) = scan(&spec);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(all.len(), 5);
        assert_eq!(folder(&all, Kind::Page, "").1[0].name, "Sheet");
        let (subs, here) = folder(&all, Kind::Window, "");
        assert_eq!(subs, ["drives", "generated"]);
        assert_eq!(
            here.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
            ["Motor"]
        );
        assert_eq!(folder(&all, Kind::Window, "drives").1[0].name, "Inverter");
        spec.exclude = vec!["generated".into()];
        let (some, _) = scan(&spec);
        assert!(some.iter().all(|e| e.name != "Auto"));
        assert_eq!(folder(&some, Kind::Window, "").0, ["drives"]);
        // Only included folders, never outside the root.
        spec.include = vec!["drives".into(), "/elsewhere".into()];
        let (only, problems) = scan(&spec);
        assert_eq!(
            only.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
            ["Inverter"]
        );
        assert_eq!(problems.len(), 1);
        // NEWS-032: an exception outside the macro directory is reported too.
        spec.exclude = vec!["/elsewhere/too".into()];
        let (_, problems) = scan(&spec);
        assert_eq!(problems.len(), 2, "{problems:?}");
    }
}
