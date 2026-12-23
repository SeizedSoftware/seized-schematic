//! Recently used and pinned projects (T1.8, spec PRJ-009, UI-048).
//!
//! Stored in hidden user settings as one entry per line:
//! `path \t mode \t opened \t closed` (times in seconds since the epoch, 0 = unknown).

use std::path::{Path, PathBuf};

use seized_store::project_file::OpenMode;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecentEntry {
    pub path: PathBuf,
    pub mode: OpenMode,
    pub opened: i64,
    pub closed: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Recent {
    pub entries: Vec<RecentEntry>,
    pub pinned: Vec<PathBuf>,
}

impl Recent {
    pub fn parse(entries: &str, pinned: &str) -> Self {
        let entries = entries
            .lines()
            .filter_map(|l| {
                let mut f = l.split('\t');
                let path = PathBuf::from(f.next()?.trim());
                if path.as_os_str().is_empty() {
                    return None;
                }
                Some(RecentEntry {
                    path,
                    mode: OpenMode::from_key(f.next().unwrap_or("")).unwrap_or(OpenMode::Default),
                    opened: f.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                    closed: f.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                })
            })
            .collect();
        let pinned = pinned
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(PathBuf::from)
            .collect();
        Self { entries, pinned }
    }

    pub fn entries_text(&self) -> String {
        self.entries
            .iter()
            .map(|e| {
                format!(
                    "{}\t{}\t{}\t{}",
                    e.path.display(),
                    e.mode.key(),
                    e.opened,
                    e.closed
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn pinned_text(&self) -> String {
        self.pinned
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Moves `path` to the top with the mode it was opened in (PRJ-005: reopen in last mode).
    pub fn opened(&mut self, path: &Path, mode: OpenMode, now: i64, max: usize) {
        let closed = self
            .entries
            .iter()
            .find(|e| e.path == path)
            .map(|e| e.closed)
            .unwrap_or(0);
        self.entries.retain(|e| e.path != path);
        self.entries.insert(
            0,
            RecentEntry {
                path: path.to_path_buf(),
                mode,
                opened: now,
                closed,
            },
        );
        self.entries.truncate(max);
    }

    pub fn closed(&mut self, path: &Path, now: i64) {
        if let Some(e) = self.entries.iter_mut().find(|e| e.path == path) {
            e.closed = now;
        }
    }

    pub fn is_pinned(&self, path: &Path) -> bool {
        self.pinned.iter().any(|p| p == path)
    }

    /// Pins or unpins. Pinning beyond `max` is refused (PRJ-009 acceptance).
    pub fn toggle_pin(&mut self, path: &Path, max: usize) -> Result<bool, String> {
        if self.is_pinned(path) {
            self.pinned.retain(|p| p != path);
            return Ok(false);
        }
        if self.pinned.len() >= max {
            return Err(format!("At most {max} projects can be pinned."));
        }
        self.pinned.push(path.to_path_buf());
        Ok(true)
    }

    /// Drops entries whose project file no longer exists.
    pub fn prune_missing(&mut self) {
        self.entries.retain(|e| e.path.exists());
    }

    pub fn mode_of(&self, path: &Path) -> Option<OpenMode> {
        self.entries.iter().find(|e| e.path == path).map(|e| e.mode)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn most_recent_first_and_limited() {
        let mut r = Recent::default();
        for (i, p) in ["a", "b", "c", "a"].iter().enumerate() {
            r.opened(Path::new(p), OpenMode::Default, i as i64, 3);
        }
        let order: Vec<_> = r
            .entries
            .iter()
            .map(|e| e.path.display().to_string())
            .collect();
        assert_eq!(order, ["a", "c", "b"]);
        r.opened(Path::new("d"), OpenMode::ReadOnly, 9, 3);
        assert_eq!(r.entries.len(), 3);
        assert_eq!(r.mode_of(Path::new("d")), Some(OpenMode::ReadOnly));
        r.closed(Path::new("d"), 12);
        let back = Recent::parse(&r.entries_text(), &r.pinned_text());
        assert_eq!(back, r);
    }

    #[test]
    fn pin_limit_is_enforced() {
        // PRJ-009 acceptance: pin three projects with max 2: the third pin is refused.
        let mut r = Recent::default();
        assert_eq!(r.toggle_pin(Path::new("a"), 2), Ok(true));
        assert_eq!(r.toggle_pin(Path::new("b"), 2), Ok(true));
        assert!(r.toggle_pin(Path::new("c"), 2).is_err());
        assert_eq!(r.toggle_pin(Path::new("a"), 2), Ok(false));
        assert_eq!(r.toggle_pin(Path::new("c"), 2), Ok(true));
    }
}
