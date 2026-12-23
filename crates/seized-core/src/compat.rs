//! The compatibility table shipped with every release (T14.5, ADR-0228; spec SYS-002, SYS-011,
//! SYS-012): the operating system builds a release was tested on with their known issues, the
//! companion tools and other systems it works with, and the releases an online service answers.

use std::collections::BTreeMap;

use serde::Deserialize;

/// The table of this release.
const SHIPPED: &str = include_str!("../defs/compatibility.toml");

/// How many of the newest series the parts data service answers (SYS-012).
pub const SERVED_SERIES: usize = 3;

/// A known issue and what to do about it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Issue {
    pub text: String,
    pub fix: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OsState {
    Approved,
    /// Newer than what was tested.
    NotApproved,
    /// Its vendor no longer supports it; the row is kept (SYS-002).
    Ended,
}

impl OsState {
    pub fn label(self) -> &'static str {
        match self {
            OsState::Approved => "Approved",
            OsState::NotApproved => "Not currently approved",
            OsState::Ended => "No longer supported by its vendor",
        }
    }
}

/// An operating system build (SYS-002).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OsRow {
    /// `windows`, `macos` or a Linux distribution's id.
    pub system: String,
    pub name: String,
    /// The build's leading numbers.
    pub build: String,
    /// The update's identifier and the date it became available, where one matters.
    #[serde(default)]
    pub update: String,
    #[serde(default)]
    pub available: String,
    /// The series tested on it.
    pub tested: Vec<String>,
    pub state: OsState,
    /// The key of its known issue.
    #[serde(default)]
    pub issue: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PartnerState {
    /// Part of the program.
    Included,
    /// Exchanged through a file format; no release of the system itself was tested.
    Format,
    Tested,
    NotApplicable,
}

impl PartnerState {
    pub fn label(self) -> &'static str {
        match self {
            PartnerState::Included => "Included",
            PartnerState::Format => "Through its file format, not tested with the system",
            PartnerState::Tested => "Tested",
            PartnerState::NotApplicable => "Not applicable",
        }
    }
}

/// A companion tool or another company's system (SYS-011).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartnerRow {
    pub family: String,
    pub name: String,
    pub versions: Vec<String>,
    /// The series the row holds for.
    pub releases: Vec<String>,
    pub state: PartnerState,
    #[serde(default)]
    pub remark: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Table {
    /// The released series, oldest first.
    pub releases: Vec<String>,
    pub issues: BTreeMap<String, Issue>,
    #[serde(default)]
    pub os: Vec<OsRow>,
    #[serde(default)]
    pub partner: Vec<PartnerRow>,
}

/// The operating system a program runs on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Os {
    pub system: String,
    pub build: String,
}

/// The series (major.minor) of version `version`.
pub fn series(version: &str) -> String {
    version.splitn(3, '.').take(2).collect::<Vec<_>>().join(".")
}

/// The numbers a version starts with, for comparing: `1.10.2-rc.1` is `[1, 10, 2]`.
fn numbers(version: &str) -> Vec<u64> {
    version
        .split(['-', '+'])
        .next()
        .unwrap_or_default()
        .split('.')
        .map_while(|n| n.parse().ok())
        .collect()
}

impl Table {
    /// Reads a table; every issue a row names must exist.
    pub fn parse(text: &str) -> Result<Table, String> {
        let t: Table = toml::from_str(text).map_err(|e| e.to_string())?;
        for key in t.os.iter().filter_map(|r| r.issue.as_ref()) {
            if !t.issues.contains_key(key) {
                return Err(format!("there is no issue '{key}'"));
            }
        }
        Ok(t)
    }

    pub fn shipped() -> Table {
        Table::parse(SHIPPED).expect("the shipped table is tested")
    }

    /// The row of `os`: of the rows its build starts with, the most exact one.
    pub fn os_row(&self, os: &Os) -> Option<&OsRow> {
        let build = numbers(&os.build);
        self.os
            .iter()
            .filter(|r| r.system == os.system && build.starts_with(&numbers(&r.build)))
            .max_by_key(|r| numbers(&r.build).len())
    }

    /// Whether `os` is newer than every build of its system in the table.
    pub fn is_newer(&self, os: &Os) -> bool {
        let mut known = self.os.iter().filter(|r| r.system == os.system).peekable();
        known.peek().is_some() && known.all(|r| numbers(&r.build) < numbers(&os.build))
    }

    pub fn issue(&self, row: &OsRow) -> Option<&Issue> {
        self.issues.get(row.issue.as_ref()?)
    }

    /// The partner rows of the series of `version` (SYS-011).
    pub fn partners(&self, version: &str) -> Vec<&PartnerRow> {
        let s = series(version);
        self.partner
            .iter()
            .filter(|r| r.releases.contains(&s))
            .collect()
    }

    /// The series the parts data service answers: the newest [`SERVED_SERIES`] (SYS-012).
    pub fn served(&self) -> &[String] {
        &self.releases[self.releases.len().saturating_sub(SERVED_SERIES)..]
    }

    /// Whether the parts data service answers a program of `version`: one of a served series,
    /// or one newer than the service knows, which must not lock out a trial of a new release.
    pub fn serves(&self, version: &str) -> bool {
        let s = series(version);
        self.served().contains(&s)
            || self
                .releases
                .last()
                .is_none_or(|newest| numbers(&s) > numbers(newest))
    }
}

/// This computer's operating system, as far as it says; none where it does not.
pub fn this_os() -> Option<Os> {
    #[cfg(target_os = "windows")]
    {
        // "Microsoft Windows [Version 10.0.26100.1742]", whatever the language.
        let mut c = std::process::Command::new("cmd");
        c.args(["/C", "ver"]);
        let text = output(&mut c)?;
        let build = text
            .split(|c: char| !c.is_ascii_digit() && c != '.')
            .find(|w| w.matches('.').count() >= 2)?
            .to_string();
        Some(Os {
            system: "windows".into(),
            build,
        })
    }
    #[cfg(target_os = "macos")]
    {
        let mut c = std::process::Command::new("/usr/bin/sw_vers");
        c.arg("-productVersion");
        Some(Os {
            system: "macos".into(),
            build: output(&mut c)?.trim().to_string(),
        })
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        linux(&std::fs::read_to_string("/etc/os-release").ok()?)
    }
}

/// What a system command prints, without a console window flashing up.
#[cfg(any(target_os = "windows", target_os = "macos"))]
fn output(c: &mut std::process::Command) -> Option<String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    let out = c.output().ok()?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The distribution an `os-release` file names.
#[cfg_attr(any(target_os = "windows", target_os = "macos"), allow(dead_code))]
fn linux(os_release: &str) -> Option<Os> {
    let value = |key: &str| {
        os_release.lines().find_map(|l| {
            let (k, v) = l.split_once('=')?;
            (k == key).then(|| v.trim_matches('"').to_string())
        })
    };
    Some(Os {
        system: value("ID")?,
        // A rolling distribution has no version.
        build: value("VERSION_ID").unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(system: &str, build: &str) -> Os {
        Os {
            system: system.into(),
            build: build.into(),
        }
    }

    #[test]
    fn the_shipped_table_lists_this_release_and_names_its_issues() {
        // SYS-002 and SYS-011 acceptance: the file parses, holds a row with a remark, and a
        // row for every family.
        let t = Table::shipped();
        assert_eq!(t.releases.last(), Some(&series(crate::APP_VERSION)));
        assert!(t.os.iter().any(|r| t.issue(r).is_some()));
        for family in [
            "Wire harness and cable design",
            "Production guidance",
            "Online services",
            "Terminal marking",
            "Configuration engine",
            "Configuration engine, web server",
            "PLC engineering",
            "Office",
            "ERP, PDM and PLM",
            "Browsers",
        ] {
            assert!(
                t.partners(crate::APP_VERSION)
                    .iter()
                    .any(|r| r.family == family),
                "{family}"
            );
        }
        for r in &t.partner {
            assert!(r.releases.iter().all(|s| t.releases.contains(s)), "{r:?}");
            let none = r.state == PartnerState::NotApplicable;
            assert_eq!(none, r.versions.is_empty(), "{r:?}");
        }
    }

    const TWO: &str = r#"
        releases = ["1.0", "1.1"]
        [issues.colours]
        text = "Colours in some dialogs are wrong"
        fix = "Install KB5"
        [[os]]
        system = "windows"
        name = "Windows 11"
        build = "10.0.26100"
        tested = ["1.1"]
        state = "approved"
        [[os]]
        system = "windows"
        name = "Windows 11 before KB5"
        build = "10.0.26100.17"
        update = "KB4"
        available = "2026-10-13"
        tested = ["1.0"]
        state = "approved"
        issue = "colours"
        [[partner]]
        family = "PLM"
        name = "X"
        versions = ["12.0"]
        releases = ["1.0"]
        state = "tested"
        [[partner]]
        family = "PLM"
        name = "X"
        versions = ["12.0", "13.0"]
        releases = ["1.1"]
        state = "tested"
    "#;

    #[test]
    fn a_build_finds_its_most_exact_row() {
        let t = Table::parse(TWO).unwrap();
        let row = t.os_row(&os("windows", "10.0.26100.17")).unwrap();
        assert_eq!(t.issue(row).unwrap().fix, "Install KB5");
        // 1742 is not 17: numbers are compared, not text.
        let row = t.os_row(&os("windows", "10.0.26100.1742")).unwrap();
        assert_eq!(row.name, "Windows 11");
        assert_eq!(t.os_row(&os("windows", "10.0.19045")), None);
        assert_eq!(t.os_row(&os("macos", "26.1")), None);
        assert!(t.is_newer(&os("windows", "10.0.27000")));
        assert!(!t.is_newer(&os("windows", "10.0.19045")));
        assert!(!t.is_newer(&os("arch", "")), "nothing known of the system");
    }

    #[test]
    fn a_release_gets_exactly_its_partner_versions() {
        let t = Table::parse(TWO).unwrap();
        let versions = |v| t.partners(v)[0].versions.clone();
        assert_eq!(t.partners("1.0.4").len(), 1);
        assert_eq!(versions("1.0.4"), ["12.0"]);
        assert_eq!(versions("1.1.0-rc.1"), ["12.0", "13.0"]);
        assert!(t.partners("2.0.0").is_empty());
    }

    #[test]
    fn the_oldest_of_three_series_loses_access_when_a_fourth_is_published() {
        // SYS-012 acceptance.
        let mut t = Table::parse(TWO).unwrap();
        t.releases.push("1.2".into());
        assert!(["1.0.9", "1.1.0", "1.2.3"].iter().all(|v| t.serves(v)));
        t.releases.push("1.10".into());
        assert_eq!(t.served(), ["1.1", "1.2", "1.10"]);
        assert!(!t.serves("1.0.9"));
        assert!(t.serves("1.11.0"), "newer than the service");
        assert!(!t.serves("1.3.0"), "never published");
    }

    #[test]
    fn an_unknown_issue_is_refused() {
        let e = Table::parse(&TWO.replace("issue = \"colours\"", "issue = \"x\"")).unwrap_err();
        assert!(e.contains("'x'"), "{e}");
    }

    #[test]
    fn a_distribution_names_itself() {
        let text = "NAME=\"Ubuntu\"\nVERSION_ID=\"24.04\"\nID=ubuntu\nID_LIKE=debian\n";
        assert_eq!(linux(text), Some(os("ubuntu", "24.04")));
        assert_eq!(linux("ID=arch\n"), Some(os("arch", "")));
        assert_eq!(linux("NAME=x\n"), None);
    }
}
