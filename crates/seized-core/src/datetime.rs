//! Date and time output formats (spec PRJ-015).
//!
//! A project either uses the operating system's format or its own: a date pattern such as
//! `DDMMYYYY` or `DMYY` with two separators, and a time pattern such as `HHMMSS` or `hmm` (a
//! lower-case `h` means a 12-hour clock with AM/PM symbols). All times are UTC.
//!
//! The operating system's format is taken as ISO 8601 (`2026-11-04 17:03`): the standard
//! library cannot read the locale, and ISO is unambiguous in every country.

/// Date patterns offered in the project settings.
pub const DATE_PATTERNS: &[&str] = &[
    "DDMMYYYY", "DMYYYY", "DDMMYY", "DMYY", "MMDDYYYY", "MDYYYY", "MMDDYY", "MDYY", "YYYYMMDD",
    "YYMMDD",
];
/// Time patterns offered in the project settings.
pub const TIME_PATTERNS: &[&str] = &[
    "HHMMSS", "HHMM", "HMMSS", "HMM", "hhmmss", "hhmm", "hmmss", "hmm",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Day { padded: bool },
    Month { padded: bool },
    Year { four: bool },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DateTimeFormat {
    /// `None`: the operating system's format (ISO 8601).
    custom: Option<Custom>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Custom {
    date: [Part; 3],
    separators: [String; 2],
    hour_padded: bool,
    twelve_hour: bool,
    seconds: bool,
    time_separator: String,
    am: String,
    pm: String,
}

impl Default for DateTimeFormat {
    fn default() -> Self {
        Self::os()
    }
}

/// The settings that describe a project-specific format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatSpec<'a> {
    pub date: &'a str,
    pub separators: [&'a str; 2],
    pub time: &'a str,
    pub time_separator: &'a str,
    pub am: &'a str,
    pub pm: &'a str,
}

impl DateTimeFormat {
    /// The operating system's format.
    pub fn os() -> Self {
        Self { custom: None }
    }

    /// A project-specific format; `None` if a pattern is not one of [`DATE_PATTERNS`] and
    /// [`TIME_PATTERNS`].
    pub fn custom(spec: &FormatSpec<'_>) -> Option<Self> {
        Some(Self {
            custom: Some(Custom {
                date: parse_date_pattern(spec.date)?,
                separators: spec.separators.map(str::to_string),
                hour_padded: spec.time.starts_with("HH") || spec.time.starts_with("hh"),
                twelve_hour: spec.time.starts_with('h'),
                seconds: match spec.time {
                    t if !TIME_PATTERNS.contains(&t) => return None,
                    t => t.ends_with("SS") || t.ends_with("ss"),
                },
                time_separator: spec.time_separator.to_string(),
                am: spec.am.to_string(),
                pm: spec.pm.to_string(),
            }),
        })
    }

    /// The date of `secs` (seconds since the epoch, UTC).
    pub fn date(&self, secs: i64) -> String {
        let (y, m, d) = civil(secs.div_euclid(86_400));
        let Some(c) = &self.custom else {
            return format!("{y:04}-{m:02}-{d:02}");
        };
        let text = |p: Part| match p {
            Part::Day { padded: true } => format!("{d:02}"),
            Part::Day { padded: false } => d.to_string(),
            Part::Month { padded: true } => format!("{m:02}"),
            Part::Month { padded: false } => m.to_string(),
            Part::Year { four: true } => format!("{y:04}"),
            Part::Year { four: false } => format!("{:02}", y.rem_euclid(100)),
        };
        format!(
            "{}{}{}{}{}",
            text(c.date[0]),
            c.separators[0],
            text(c.date[1]),
            c.separators[1],
            text(c.date[2])
        )
    }

    /// The time of day of `secs`.
    pub fn time(&self, secs: i64) -> String {
        let rem = secs.rem_euclid(86_400);
        let (h, min, s) = (rem / 3600, rem % 3600 / 60, rem % 60);
        let Some(c) = &self.custom else {
            return format!("{h:02}:{min:02}");
        };
        let (hour, suffix) = if c.twelve_hour {
            let h12 = if h % 12 == 0 { 12 } else { h % 12 };
            (h12, format!(" {}", if h < 12 { &c.am } else { &c.pm }))
        } else {
            (h, String::new())
        };
        let sep = &c.time_separator;
        let mut out = if c.hour_padded {
            format!("{hour:02}{sep}{min:02}")
        } else {
            format!("{hour}{sep}{min:02}")
        };
        if c.seconds {
            out.push_str(&format!("{sep}{s:02}"));
        }
        out + &suffix
    }

    pub fn date_time(&self, secs: i64) -> String {
        format!("{} {}", self.date(secs), self.time(secs))
    }
}

fn parse_date_pattern(p: &str) -> Option<[Part; 3]> {
    if !DATE_PATTERNS.contains(&p) {
        return None;
    }
    let mut parts = Vec::new();
    let mut rest = p;
    while let Some(c) = rest.chars().next() {
        let run = rest.chars().take_while(|x| *x == c).count();
        parts.push(match (c, run) {
            ('D', n) => Part::Day { padded: n == 2 },
            ('M', n) => Part::Month { padded: n == 2 },
            ('Y', n) => Part::Year { four: n == 4 },
            _ => return None,
        });
        rest = &rest[run..];
    }
    parts.try_into().ok()
}

/// Year, month, day, hour, minute and second (UTC) of `secs` since the Unix epoch.
pub fn utc(secs: i64) -> (i64, i64, i64, i64, i64, i64) {
    let (y, m, d) = civil(secs.div_euclid(86_400));
    let s = secs.rem_euclid(86_400);
    (y, m, d, s / 3600, s / 60 % 60, s % 60)
}

/// `secs` as a date `YYYY-MM-DD` (UTC), how date properties are typed (EDT-057).
pub fn iso_date(secs: i64) -> String {
    let (y, m, d, ..) = utc(secs);
    format!("{y:04}-{m:02}-{d:02}")
}

/// `secs` as an ISO 8601 time `YYYY-MM-DDThh:mm:ssZ` (UTC), as other programs read it.
pub fn iso(secs: i64) -> String {
    let (y, m, d, h, min, s) = utc(secs);
    format!("{y:04}-{m:02}-{d:02}T{h:02}:{min:02}:{s:02}Z")
}

/// The midnight (UTC) of date `YYYY-MM-DD`; none for anything else or an impossible date.
pub fn parse_date(text: &str) -> Option<i64> {
    let mut it = text.trim().split('-');
    let (y, m, d) = (
        it.next()?.parse::<i64>().ok()?,
        it.next()?.parse::<i64>().ok()?,
        it.next()?.parse::<i64>().ok()?,
    );
    if it.next().is_some() || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // Days from the civil date (H. Hinnant's algorithm), checked by converting back.
    let yy = if m <= 2 { y - 1 } else { y };
    let era = yy.div_euclid(400);
    let yoe = yy.rem_euclid(400);
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    (civil(days) == (y, m, d)).then_some(days * 86_400)
}

/// Year, month, day of a day number (days since 1970-01-01; H. Hinnant's algorithm).
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_typed_as_iso_dates() {
        let t = parse_date("2026-11-05").unwrap();
        assert_eq!(iso_date(t), "2026-11-05");
        assert_eq!(parse_date("1970-01-01"), Some(0));
        assert_eq!(iso_date(parse_date("2024-02-29").unwrap()), "2024-02-29");
        for bad in ["2023-02-29", "2026-13-01", "2026-11", "x", "2026-11-05-1"] {
            assert_eq!(parse_date(bad), None, "{bad}");
        }
    }

    /// 2007-01-05 07:05:51 UTC.
    const T: i64 = 1_167_980_751;

    fn custom(date: &str, sep: &str, time: &str) -> DateTimeFormat {
        DateTimeFormat::custom(&FormatSpec {
            date,
            separators: [sep, sep],
            time,
            time_separator: ":",
            am: "AM",
            pm: "PM",
        })
        .unwrap()
    }

    #[test]
    fn spec_examples() {
        // PRJ-015: DDMMYYYY gives 05.01.2007, DMYY gives 5.1.07; HHMMSS gives 07:05:51,
        // HMM gives 7:05; lower-case h is a 12-hour clock (13:05 shows 1:05).
        assert_eq!(custom("DDMMYYYY", ".", "HHMMSS").date(T), "05.01.2007");
        assert_eq!(custom("DMYY", ".", "HHMMSS").date(T), "5.1.07");
        assert_eq!(custom("DDMMYYYY", ".", "HHMMSS").time(T), "07:05:51");
        assert_eq!(custom("DDMMYYYY", ".", "HMM").time(T), "7:05");
        let afternoon = T + 6 * 3600; // 13:05:51
        assert_eq!(custom("DDMMYYYY", ".", "hmm").time(afternoon), "1:05 PM");
        assert_eq!(
            custom("DDMMYYYY", ".", "hmm").time(T - 7 * 3600),
            "12:05 AM"
        );
        assert_eq!(
            custom("YYYYMMDD", "-", "HHMM").date_time(T),
            "2007-01-05 07:05"
        );
    }

    #[test]
    fn os_format_is_iso_and_unknown_patterns_are_refused() {
        assert_eq!(DateTimeFormat::os().date_time(T), "2007-01-05 07:05");
        let bad = FormatSpec {
            date: "DDXX",
            separators: [".", "."],
            time: "HHMM",
            time_separator: ":",
            am: "AM",
            pm: "PM",
        };
        assert!(DateTimeFormat::custom(&bad).is_none());
        assert!(
            DateTimeFormat::custom(&FormatSpec {
                date: "DMYY",
                time: "XX",
                ..bad
            })
            .is_none()
        );
    }
}
