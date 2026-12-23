//! The release list (T14.5, ADR-0228; spec UI-002, CLD-014, ECA-016): one JSON file naming the
//! product's releases, tools and add-ons with their files and checksums. The release workflow
//! writes it, a web server or `seized-server` serves it, and the program reads it to say that a
//! newer version exists.

use std::cmp::Ordering;

use serde::{Deserialize, Serialize};

/// The product a list must be for.
pub const PRODUCT: &str = "seized-schematic";

/// The company setting switching the check at start on (UI-002).
pub const CHECK_SETTING: &str = "company.updates.check";

/// The company setting with the list's address.
pub const ADDRESS_SETTING: &str = "company.updates.address";

/// The list the check reads unless a company sets another address.
pub const DEFAULT_ADDRESS: &str =
    "https://seizedsoftware.com/downloads/seized-schematic/releases.json";

/// How many releases before the latest the archive offers (CLD-014).
pub const ARCHIVE: usize = 3;

/// One downloadable file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct File {
    /// `windows`, `macos` or `linux`; empty for one that runs everywhere.
    #[serde(default)]
    pub system: String,
    #[serde(default)]
    pub arch: String,
    pub name: String,
    /// Absolute, or relative to the list's address.
    pub url: String,
    pub size: u64,
    /// Lower-case hexadecimal.
    pub sha256: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Release {
    pub version: String,
    /// `YYYY-MM-DD`.
    pub date: String,
    /// What changed, as text.
    #[serde(default)]
    pub notes: String,
    pub files: Vec<File>,
}

/// A helper program beside the product.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tool {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub version: String,
    pub files: Vec<File>,
}

/// An add-on (ADR-0096) installed from the list: a ZIP archive with its `addon.toml`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddOn {
    /// Its folder's name: letters, digits, `-` and `_`.
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub version: String,
    /// The licence text the user accepts; empty for none beyond the product's.
    #[serde(default)]
    pub licence: String,
    pub file: File,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct List {
    pub product: String,
    #[serde(default)]
    pub releases: Vec<Release>,
    #[serde(default)]
    pub tools: Vec<Tool>,
    #[serde(default)]
    pub addons: Vec<AddOn>,
}

fn version(text: &str) -> Result<semver::Version, String> {
    semver::Version::parse(text).map_err(|e| format!("'{text}' is no version: {e}"))
}

/// Compares two versions; one that is none sorts first.
fn compare(a: &str, b: &str) -> Ordering {
    version(a).ok().cmp(&version(b).ok())
}

impl File {
    fn check(&self) -> Result<(), String> {
        // The name becomes a file in the user's folder: never a path out of it.
        let plain = !self.name.is_empty()
            && !self.name.starts_with('.')
            && self
                .name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_.~+ ".contains(c));
        if !plain {
            return Err(format!("'{}' is no file name", self.name));
        }
        let hash = self.sha256.len() == 64
            && self
                .sha256
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        if !hash {
            return Err(format!("{}: the checksum is no SHA-256", self.name));
        }
        Ok(())
    }

    /// Whether it runs on `system` and `arch`.
    pub fn runs_on(&self, system: &str, arch: &str) -> bool {
        (self.system.is_empty() || self.system == system)
            && (self.arch.is_empty() || self.arch == arch)
    }

    /// Its address, for a list read from `list`.
    pub fn address(&self, list: &str) -> String {
        if self.url.contains("://") {
            self.url.clone()
        } else {
            let folder = list.rsplit_once('/').map_or(list, |(f, _)| f);
            format!("{folder}/{}", self.url.trim_start_matches("./"))
        }
    }
}

impl List {
    /// Reads a list, refusing one of another product or with a version, file name or checksum
    /// that is none; releases come newest first whatever the file's order.
    pub fn parse(json: &[u8]) -> Result<List, String> {
        let mut l: List =
            serde_json::from_slice(json).map_err(|e| format!("This is no release list: {e}"))?;
        if l.product != PRODUCT {
            return Err(format!("The release list is for '{}'", l.product));
        }
        for r in &l.releases {
            version(&r.version)?;
            r.files.iter().try_for_each(File::check)?;
        }
        for t in &l.tools {
            t.files.iter().try_for_each(File::check)?;
        }
        for a in &l.addons {
            a.file.check()?;
            let plain = !a.id.is_empty()
                && a.id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
            if !plain {
                return Err(format!("'{}' is no add-on id", a.id));
            }
        }
        l.releases.sort_by(|a, b| compare(&b.version, &a.version));
        Ok(l)
    }

    /// The releases a user of `current` is offered: pre-releases only to one who runs one.
    fn offered<'a>(&'a self, current: &str) -> impl Iterator<Item = &'a Release> {
        let pre = version(current).is_ok_and(|v| !v.pre.is_empty());
        self.releases
            .iter()
            .filter(move |r| pre || version(&r.version).is_ok_and(|v| v.pre.is_empty()))
    }

    /// The latest release.
    pub fn latest(&self, current: &str) -> Option<&Release> {
        self.offered(current).next()
    }

    /// The latest release, when it is newer than `current` (UI-002).
    pub fn newer(&self, current: &str) -> Option<&Release> {
        self.latest(current)
            .filter(|r| compare(&r.version, current) == Ordering::Greater)
    }

    /// The releases before the latest that are still offered (CLD-014).
    pub fn archive(&self, current: &str) -> Vec<&Release> {
        self.offered(current).skip(1).take(ARCHIVE).collect()
    }

    /// Every file of the list.
    pub fn files(&self) -> impl Iterator<Item = &File> {
        self.releases
            .iter()
            .flat_map(|r| &r.files)
            .chain(self.tools.iter().flat_map(|t| &t.files))
            .chain(self.addons.iter().map(|a| &a.file))
    }
}

/// This computer's system and processor as the list names them.
pub fn this_computer() -> (&'static str, &'static str) {
    (std::env::consts::OS, std::env::consts::ARCH)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(versions: &[&str]) -> List {
        let releases: Vec<_> = versions
            .iter()
            .map(|v| {
                serde_json::json!({"version": v, "date": "2027-01-01", "files": [
                    {"system": "linux", "arch": "x86_64", "name": "a.deb", "url": "f/a.deb",
                     "size": 1, "sha256": "0".repeat(64)}]})
            })
            .collect();
        let json = serde_json::json!({"product": PRODUCT, "releases": releases});
        List::parse(json.to_string().as_bytes()).unwrap()
    }

    #[test]
    fn only_a_newer_release_is_announced() {
        let l = list(&["0.9.0", "0.10.0", "0.2.0"]);
        let newer = |v: &str| l.newer(v).map(|r| r.version.as_str());
        assert_eq!(newer("0.9.0"), Some("0.10.0"), "by number, not by text");
        assert_eq!(newer("0.10.0"), None);
        assert_eq!(newer("1.0.0"), None);
        assert_eq!(newer("0.10.0-rc.1"), Some("0.10.0"));
        assert_eq!(list(&[]).newer("0.1.0"), None);
    }

    #[test]
    fn a_pre_release_is_offered_only_to_who_runs_one() {
        let l = list(&["1.0.0", "1.1.0-rc.1"]);
        assert_eq!(l.newer("1.0.0"), None);
        assert_eq!(l.latest("1.0.0").unwrap().version, "1.0.0");
        assert_eq!(l.newer("1.0.0-rc.2").unwrap().version, "1.1.0-rc.1");
    }

    #[test]
    fn the_archive_holds_the_three_releases_before_the_latest() {
        let l = list(&["1.0.0", "1.1.0", "1.2.0", "1.3.0", "1.4.0"]);
        let archive: Vec<_> = l
            .archive("1.4.0")
            .iter()
            .map(|r| r.version.clone())
            .collect();
        assert_eq!(archive, ["1.3.0", "1.2.0", "1.1.0"]);
    }

    #[test]
    fn a_relative_address_starts_at_the_list() {
        let l = list(&["1.0.0"]);
        let mut f = l.releases[0].files[0].clone();
        assert_eq!(
            f.address("https://x.example/d/releases.json"),
            "https://x.example/d/f/a.deb"
        );
        f.url = "https://cdn.example/a".into();
        assert_eq!(f.address("https://x.example/d/r.json"), f.url);
        assert!(f.runs_on("linux", "x86_64") && !f.runs_on("linux", "aarch64"));
    }

    #[test]
    fn a_list_that_would_write_elsewhere_or_has_no_checksum_is_refused() {
        let good = serde_json::to_value(list(&["1.0.0"])).unwrap();
        for (key, value) in [
            ("name", "../../.bashrc"),
            ("name", ".profile"),
            ("name", "a/b"),
            ("name", ""),
            ("sha256", "abc"),
        ] {
            let mut bad = good.clone();
            bad["releases"][0]["files"][0][key] = value.into();
            assert!(List::parse(bad.to_string().as_bytes()).is_err(), "{value}");
        }
        let mut other = good.clone();
        other["product"] = "x".into();
        assert!(List::parse(other.to_string().as_bytes()).is_err());
        let mut addon = good;
        addon["addons"] = serde_json::json!([{"id": "../x", "name": "X", "version": "1",
            "file": {"name": "x.zip", "url": "x.zip", "size": 1, "sha256": "0".repeat(64)}}]);
        assert!(List::parse(addon.to_string().as_bytes()).is_err());
        assert!(List::parse(b"<html>").is_err());
    }
}
