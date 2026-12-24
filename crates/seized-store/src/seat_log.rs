//! The seat server's usage log (T14.32, ADR-0308; spec SYS-031): a file of JSON lines for each
//! day (UTC) on which something happened. The files are the server's own and may change with
//! its version; reports (`seat_report`) are for people.

use std::collections::BTreeSet;
use std::io::Write;
use std::path::{Path, PathBuf};

use seized_core::datetime::{iso_date, parse_date};
use seized_core::seats::{Action, Event, Keep, Record, Role};

const PREFIX: &str = "seats-";
const SUFFIX: &str = ".jsonl";
const DAY: i64 = 86_400;

fn file(dir: &Path, day: &str) -> PathBuf {
    dir.join(format!("{PREFIX}{day}{SUFFIX}"))
}

/// The days there are files of in `dir`.
fn days(dir: &Path) -> Result<BTreeSet<String>, String> {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeSet::new()),
        Err(e) => return Err(format!("{}: {e}", dir.display())),
    };
    Ok(entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let day = name.strip_prefix(PREFIX)?.strip_suffix(SUFFIX)?;
            // Nothing else in the folder is touched.
            (day.len() == 10 && parse_date(day).is_some()).then(|| day.to_string())
        })
        .collect())
}

fn read_day(dir: &Path, day: &str) -> Result<Vec<Record>, String> {
    let path = file(dir, day);
    let data = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    // A line the server was stopped in the middle of is left out.
    Ok(String::from_utf8_lossy(&data)
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect())
}

/// Writes `events` below `dir`, each to its day. A day's file begins with `standing`.
pub fn append(
    dir: &Path,
    server: Role,
    events: Vec<Event>,
    standing: impl Fn() -> Vec<Event>,
) -> Result<(), String> {
    let mut events = events.into_iter().peekable();
    while let Some(first) = events.peek() {
        let day = iso_date(first.logged);
        let path = file(dir, &day);
        let wrong = |e: std::io::Error| format!("{}: {e}", path.display());
        std::fs::create_dir_all(dir).map_err(wrong)?;
        let mut next = 1;
        let mut out = Vec::new();
        let put = |out: &mut Vec<u8>, id: u32, event: Event| -> Result<(), String> {
            let r = Record { id, server, event };
            serde_json::to_writer(&mut *out, &r).map_err(|e| e.to_string())?;
            out.push(b'\n');
            Ok(())
        };
        if path.is_file() {
            // Also after a restart the day's numbers go on, on a line of their own.
            let there = std::fs::read(&path).map_err(wrong)?;
            next += read_day(dir, &day)?.iter().map(|r| r.id).max().unwrap_or(0);
            if there.last().is_some_and(|b| *b != b'\n') {
                out.push(b'\n');
            }
        } else {
            for s in standing() {
                put(&mut out, 0, s)?;
            }
        }
        while let Some(e) = events.next_if(|e| iso_date(e.logged) == day) {
            put(&mut out, next, e)?;
            next += 1;
        }
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .and_then(|mut f| f.write_all(&out))
            .map_err(wrong)?;
    }
    Ok(())
}

/// What was logged in `dir` from second `from` to second `to`, both included, in the order it
/// was written, with how things stood on the days of the period.
pub fn read(dir: &Path, from: i64, to: i64) -> Result<Vec<Record>, String> {
    let (first, last) = (iso_date(from), iso_date(to));
    let days = days(dir)?;
    let mut out = Vec::new();
    // Before the period's first event things stood as at the last log before it.
    if !days.contains(&first)
        && let Some(before) = days.range(..first.clone()).next_back()
    {
        out.extend(
            read_day(dir, before)?
                .into_iter()
                .filter(|r| r.event.action == Action::Standing),
        );
    }
    for day in days.range(first..=last) {
        out.extend(read_day(dir, day)?.into_iter().filter(|r| {
            r.event.action == Action::Standing || (from..=to).contains(&r.event.logged)
        }));
    }
    Ok(out)
}

/// Deletes the days' files that `keep` no longer wants at `now`.
pub fn clean(dir: &Path, keep: &Keep, now: i64) -> Result<(), String> {
    let today = iso_date(now);
    let oldest = match keep {
        Keep::Forever => return Ok(()),
        Keep::Until(d) if today < *d => return Ok(()),
        Keep::Until(d) => d.clone(),
        Keep::Days(n) => iso_date(now - i64::from(*n) * DAY),
    };
    for day in days(dir)?.range(..oldest) {
        let path = file(dir, day);
        std::fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::seats::{Configuration, Person, Seats};

    fn seats() -> Seats {
        Seats::new(Configuration::default(), Vec::new())
    }

    fn session(s: &mut Seats, user: &str, from: i64, to: i64) {
        let who = Person {
            user: user.into(),
            computer: "PC".into(),
            ..Default::default()
        };
        s.start(user, &who, "1", 0, &Default::default(), from)
            .unwrap();
        s.release(user, to);
    }

    #[test]
    fn a_day_of_sessions_is_one_file_and_old_files_go() {
        // SYS-031 AC.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = seats();
        for day in 0..12 {
            session(&mut s, "ann", day * DAY + 10, day * DAY + 20);
        }
        let events = s.take_events();
        append(tmp.path(), Role::Primary, events, || s.standing(0)).unwrap();
        assert_eq!(days(tmp.path()).unwrap().len(), 12);
        let day = read_day(tmp.path(), "1970-01-03").unwrap();
        let real: Vec<_> = day.iter().filter(|r| r.id > 0).collect();
        assert_eq!(
            real.iter()
                .map(|r| (r.id, r.event.action, r.event.refused))
                .collect::<Vec<_>>(),
            [(1, Action::Occupied, None), (2, Action::Released, None)]
        );
        assert!(day.len() > real.len(), "how things stood comes first");
        // N = 10 on the twelfth day: the eleventh oldest and older go.
        std::fs::write(tmp.path().join("notes.txt"), "mine").unwrap();
        clean(tmp.path(), &Keep::Days(10), 11 * DAY).unwrap();
        let left = days(tmp.path()).unwrap();
        assert_eq!(left.len(), 11);
        assert_eq!(left.first().unwrap(), "1970-01-02");
        clean(tmp.path(), &Keep::Until("1970-01-13".into()), 11 * DAY).unwrap();
        assert_eq!(days(tmp.path()).unwrap().len(), 11, "not yet that day");
        clean(tmp.path(), &Keep::Forever, 99 * DAY).unwrap();
        clean(tmp.path(), &Keep::Until("1970-01-13".into()), 12 * DAY).unwrap();
        assert_eq!(days(tmp.path()).unwrap().len(), 0);
        assert!(tmp.path().join("notes.txt").is_file());
    }

    #[test]
    fn numbers_go_on_after_a_restart_and_a_torn_line_harms_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = seats();
        session(&mut s, "ann", 1, 2);
        append(tmp.path(), Role::Primary, s.take_events(), Vec::new).unwrap();
        let path = file(tmp.path(), "1970-01-01");
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, format!("{text}{{\"id\":3,\"ser")).unwrap();
        session(&mut s, "ben", 3, 4);
        append(tmp.path(), Role::Standby, s.take_events(), Vec::new).unwrap();
        let all = read(tmp.path(), 0, 3).unwrap();
        let ids: Vec<_> = all.iter().map(|r| r.id).collect();
        assert_eq!(ids, [1, 2, 3], "ben's end lies after the period");
        assert_eq!(all[2].server, Role::Standby);
    }
}
