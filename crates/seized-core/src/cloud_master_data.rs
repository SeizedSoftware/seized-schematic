//! Master data in the cloud (T9.10, ADR-0149; spec CLD-040, MD-004, MD-006): which local
//! directories a scheme may upload, and the comparison of a local mirror with a cloud scheme
//! behind the synchronization dialog.
//!
//! A scheme's files are addressed by `<category>/<path below the category's directory>`, the
//! same on both sides, so a mirror's structure is the cloud's.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::cloud::SchemeFile;

/// The master data categories a scheme carries (MD-004: never projects), by the setting
/// holding the directory and the first path segment in the cloud.
pub const CATEGORIES: [(&str, &str); 5] = [
    ("user.templates_dir", "templates"),
    ("user.symbols_dir", "symbols"),
    ("user.forms_dir", "forms"),
    ("user.plot_frames_dir", "plot_frames"),
    ("user.macros_dir", "macros"),
];

/// Whether `path` is a network path (`\\server\share` or `//server/share`).
pub fn is_network_path(path: &str) -> bool {
    let p = path.trim();
    p.starts_with("\\\\") || p.starts_with("//")
}

/// The directories `(category, directory)` of a scheme to upload, checked (MD-004): none a
/// network path, all below one master data root that is not a drive's or the file system's
/// root. Returns that root.
pub fn check_upload(dirs: &[(&str, &str)]) -> Result<String, String> {
    if dirs.is_empty() {
        return Err("The scheme names no master data directories".into());
    }
    for (category, dir) in dirs {
        if dir.trim().is_empty() {
            return Err(format!("The scheme has no {category} directory"));
        }
        if is_network_path(dir) {
            return Err(format!(
                "{dir} is a network path: only local directories are uploaded"
            ));
        }
    }
    let split = |d: &str| -> Vec<String> {
        d.trim()
            .replace('\\', "/")
            .split('/')
            .map(str::to_string)
            .collect()
    };
    let mut root = split(dirs[0].1);
    for (_, d) in &dirs[1..] {
        let parts = split(d);
        let common = root
            .iter()
            .zip(&parts)
            .take_while(|(a, b)| a.eq_ignore_ascii_case(b))
            .count();
        root.truncate(common);
    }
    while root.last().is_some_and(String::is_empty) {
        root.pop();
    }
    // The root must name a folder: "" (`/`) and "C:" are a file system's root.
    let named = root
        .iter()
        .filter(|p| !p.is_empty() && !p.ends_with(':'))
        .count();
    if named == 0 {
        return Err("The master data directories share no root below the drive".into());
    }
    Ok(root.join("/"))
}

/// How a file stands, seen from this machine (MD-006).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Status {
    Identical,
    /// The local file is newer.
    LocalNewer,
    /// The cloud's file is newer.
    CloudNewer,
    OnlyLocal,
    /// An extension: only in the cloud.
    OnlyCloud,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Identical => "Identical",
            Status::LocalNewer => "Local newer",
            Status::CloudNewer => "Cloud newer",
            Status::OnlyLocal => "Only local",
            Status::OnlyCloud => "Only in the cloud",
        }
    }
}

/// One item on both sides (MD-006).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub local: Option<SchemeFile>,
    pub cloud: Option<SchemeFile>,
    pub status: Status,
}

impl Row {
    fn any(&self) -> &SchemeFile {
        self.local
            .as_ref()
            .or(self.cloud.as_ref())
            .expect("a row has a side")
    }

    /// The item's path below the scheme, as the side that has it spells it.
    pub fn path(&self) -> &str {
        &self.any().path
    }

    /// The file name without extension (MD-006 "Name").
    pub fn name(&self) -> &str {
        let file = self.path().rsplit('/').next().unwrap_or("");
        file.rsplit_once('.').map_or(file, |(stem, _)| stem)
    }

    /// The item's type: its category (MD-006 "Type").
    pub fn kind(&self) -> &str {
        let first = self.path().split('/').next().unwrap_or("");
        match first {
            "templates" => "Basic project",
            "symbols" => "Symbol library",
            "forms" => "Form",
            "plot_frames" => "Plot frame",
            "macros" => "Macro",
            _ => "File",
        }
    }
}

/// The local and cloud files compared by path, case-insensitively (MD-006): the same content
/// is identical whatever the dates; otherwise the later modification wins.
pub fn compare(local: &[SchemeFile], cloud: &[SchemeFile]) -> Vec<Row> {
    let key = |f: &SchemeFile| f.path.to_lowercase();
    let theirs: HashMap<String, &SchemeFile> = cloud.iter().map(|c| (key(c), c)).collect();
    let mut rows: Vec<Row> = Vec::new();
    for l in local {
        let c = theirs.get(&key(l)).copied();
        let status = match c {
            None => Status::OnlyLocal,
            Some(c) if c.sha256 == l.sha256 => Status::Identical,
            Some(c) if c.modified > l.modified => Status::CloudNewer,
            Some(_) => Status::LocalNewer,
        };
        rows.push(Row {
            local: Some(l.clone()),
            cloud: c.cloned(),
            status,
        });
    }
    let ours: HashSet<String> = local.iter().map(key).collect();
    for c in cloud {
        if !ours.contains(&key(c)) {
            rows.push(Row {
                local: None,
                cloud: Some(c.clone()),
                status: Status::OnlyCloud,
            });
        }
    }
    sort(&mut rows);
    rows
}

fn sort(rows: &mut [Row]) {
    rows.sort_by(|a, b| {
        a.name()
            .to_lowercase()
            .cmp(&b.name().to_lowercase())
            .then_with(|| a.path().cmp(b.path()))
    });
}

/// `symbols/<library>` of a file in a symbol library's folder.
fn library(path: &str) -> Option<&str> {
    let rest = path.strip_prefix("symbols/")?;
    rest.find('/').map(|n| &path[.."symbols/".len() + n])
}

/// The rows people work with (MD-006): a symbol library, a folder of files, is one item; any
/// other file is an item itself. A library is as new as its newest file that differs.
pub fn items(rows: &[Row]) -> Vec<Row> {
    let mut out = Vec::new();
    let mut libraries: BTreeMap<String, Vec<&Row>> = BTreeMap::new();
    for r in rows {
        match library(r.path()) {
            Some(l) => libraries.entry(l.to_lowercase()).or_default().push(r),
            None => out.push(r.clone()),
        }
    }
    for files in libraries.into_values() {
        let side = |of: fn(&Row) -> Option<&SchemeFile>| {
            let own: Vec<&SchemeFile> = files.iter().filter_map(|r| of(r)).collect();
            Some(SchemeFile {
                path: library(&own.first()?.path)?.to_string(),
                sha256: String::new(),
                size: own.iter().map(|f| f.size).sum(),
                modified: own.iter().map(|f| f.modified).max()?,
            })
        };
        let (local, cloud) = (side(|r| r.local.as_ref()), side(|r| r.cloud.as_ref()));
        let newest = |of: fn(&Row) -> Option<&SchemeFile>| {
            files
                .iter()
                .filter(|r| r.status != Status::Identical)
                .filter_map(|r| of(r))
                .map(|f| f.modified)
                .max()
        };
        let status = match (&local, &cloud) {
            (_, None) => Status::OnlyLocal,
            (None, _) => Status::OnlyCloud,
            _ if files.iter().all(|r| r.status == Status::Identical) => Status::Identical,
            _ if newest(|r| r.cloud.as_ref()) > newest(|r| r.local.as_ref()) => Status::CloudNewer,
            _ => Status::LocalNewer,
        };
        out.push(Row {
            local,
            cloud,
            status,
        });
    }
    sort(&mut out);
    out
}

/// The files of item `item` to move `up` or down: those the giving side has and that differ.
pub fn files<'a>(rows: &'a [Row], item: &str, up: bool) -> Vec<&'a str> {
    rows.iter()
        .filter(|r| r.status != Status::Identical)
        .filter(|r| {
            let path = r.path();
            path.eq_ignore_ascii_case(item)
                || library(path).is_some_and(|l| l.eq_ignore_ascii_case(item))
        })
        .filter_map(|r| {
            if up {
                r.local.as_ref()
            } else {
                r.cloud.as_ref()
            }
        })
        .map(|f| f.path.as_str())
        .collect()
}

/// The filters of the synchronization dialog (MD-006).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Filter {
    /// Not activated: everything.
    #[default]
    All,
    /// On both sides and not identical.
    Differences,
    LocalOlder,
    CloudOlder,
    /// Only in the cloud.
    Extensions,
    LocalOlderAndExtensions,
}

impl Filter {
    pub const ALL: [Filter; 6] = [
        Filter::All,
        Filter::Differences,
        Filter::LocalOlder,
        Filter::CloudOlder,
        Filter::Extensions,
        Filter::LocalOlderAndExtensions,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Filter::All => "Not activated",
            Filter::Differences => "Show differences",
            Filter::LocalOlder => "Local older",
            Filter::CloudOlder => "Cloud older",
            Filter::Extensions => "Extensions",
            Filter::LocalOlderAndExtensions => "Local older and extensions",
        }
    }

    pub fn shows(self, s: Status) -> bool {
        match self {
            Filter::All => true,
            Filter::Differences => matches!(s, Status::LocalNewer | Status::CloudNewer),
            Filter::LocalOlder => s == Status::CloudNewer,
            Filter::CloudOlder => s == Status::LocalNewer,
            Filter::Extensions => s == Status::OnlyCloud,
            Filter::LocalOlderAndExtensions => matches!(s, Status::CloudNewer | Status::OnlyCloud),
        }
    }
}

/// The rows the start-up check downloads on "Yes" (MD-006): newer in the cloud, or missing
/// here.
pub fn to_download(rows: &[Row]) -> Vec<&Row> {
    rows.iter()
        .filter(|r| matches!(r.status, Status::CloudNewer | Status::OnlyCloud))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(path: &str, sha: &str, modified: i64) -> SchemeFile {
        SchemeFile {
            path: path.into(),
            sha256: sha.into(),
            size: 1,
            modified,
        }
    }

    #[test]
    fn a_scheme_with_a_network_path_is_refused() {
        // MD-004 AC: a scheme containing a UNC path is not uploaded.
        let refused = check_upload(&[
            ("symbols", "C:/Data/Master/Symbols"),
            ("forms", "\\\\server\\share\\Forms"),
        ])
        .unwrap_err();
        assert!(refused.contains("network path"), "{refused}");
        assert!(check_upload(&[("forms", "//server/share/Forms")]).is_err());
        assert_eq!(
            check_upload(&[
                ("symbols", "C:\\Data\\Master\\Symbols"),
                ("forms", "c:/data/master/Forms"),
            ])
            .unwrap(),
            "C:/Data/Master"
        );
        // Directories on different drives share no master data root.
        assert!(check_upload(&[("symbols", "C:/A"), ("forms", "D:/B")]).is_err());
        assert!(check_upload(&[("symbols", "/A"), ("forms", "/B")]).is_err());
        assert_eq!(
            check_upload(&[("symbols", "/home/u/md/s"), ("forms", "/home/u/md/f")]).unwrap(),
            "/home/u/md"
        );
    }

    #[test]
    fn a_symbol_library_is_one_item() {
        // MD-006: the type column names a symbol library, not its files.
        let local = [
            f("symbols/Mine.sschsym/library.toml", "a", 10),
            f("symbols/Mine.sschsym/1.toml", "b", 20),
            f("symbols/Own.sschsym/library.toml", "c", 5),
        ];
        let cloud = [
            f("symbols/mine.sschsym/library.toml", "a", 10),
            f("symbols/mine.sschsym/1.toml", "x", 30),
            f("symbols/mine.sschsym/2.toml", "y", 30),
        ];
        let rows = compare(&local, &cloud);
        let shown = items(&rows);
        let of = |n: &str| shown.iter().find(|r| r.name() == n).unwrap();
        assert_eq!(shown.len(), 2);
        assert_eq!(
            (of("Mine").status, of("Mine").kind()),
            (Status::CloudNewer, "Symbol library")
        );
        assert_eq!(of("Own").status, Status::OnlyLocal);
        assert_eq!(
            files(&rows, "symbols/Mine.sschsym", false),
            ["symbols/mine.sschsym/1.toml", "symbols/mine.sschsym/2.toml"]
        );
        assert_eq!(
            files(&rows, "symbols/Mine.sschsym", true),
            ["symbols/Mine.sschsym/1.toml"]
        );
    }

    #[test]
    fn items_compare_by_name_case_insensitively_and_filter() {
        let local = vec![
            f("symbols/SPECIAL/lib.toml", "a", 10),
            f("forms/Terminal.fmt", "b", 20),
            f("forms/Cable.fmt", "c", 30),
            f("plot_frames/Mine.pfr", "d", 5),
        ];
        let cloud = vec![
            f("symbols/special/lib.toml", "a", 99),
            f("forms/Terminal.fmt", "x", 25),
            f("forms/Cable.fmt", "y", 25),
            f("templates/Basic.sschb", "z", 1),
        ];
        let rows = compare(&local, &cloud);
        let status = |name: &str| rows.iter().find(|r| r.name() == name).unwrap().status;
        assert_eq!(status("lib"), Status::Identical, "same content, any date");
        assert_eq!(status("Terminal"), Status::CloudNewer);
        assert_eq!(status("Cable"), Status::LocalNewer);
        assert_eq!(status("Mine"), Status::OnlyLocal);
        assert_eq!(status("Basic"), Status::OnlyCloud);
        let basic = rows.iter().find(|r| r.name() == "Basic").unwrap();
        assert_eq!(basic.kind(), "Basic project");
        // Sorted by name by default.
        let names: Vec<&str> = rows.iter().map(Row::name).collect();
        assert_eq!(names, vec!["Basic", "Cable", "lib", "Mine", "Terminal"]);
        let shown = |filter: Filter| {
            rows.iter()
                .filter(|r| filter.shows(r.status))
                .map(Row::name)
                .collect::<Vec<_>>()
        };
        assert_eq!(shown(Filter::Differences), vec!["Cable", "Terminal"]);
        assert_eq!(shown(Filter::LocalOlder), vec!["Terminal"]);
        assert_eq!(shown(Filter::CloudOlder), vec!["Cable"]);
        assert_eq!(shown(Filter::Extensions), vec!["Basic"]);
        assert_eq!(
            shown(Filter::LocalOlderAndExtensions),
            vec!["Basic", "Terminal"]
        );
        assert_eq!(shown(Filter::All).len(), 5);
        let down: Vec<&str> = to_download(&rows).iter().map(|r| r.name()).collect();
        assert_eq!(down, vec!["Basic", "Terminal"]);
    }
}
