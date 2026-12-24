//! Usage reports of the seat server (T14.32, ADR-0308; spec SYS-032 to SYS-034): what the
//! usage log holds of a period, written as a table by a definition the administrator makes in
//! XML. `docs/seat-server.md` describes the definition.

use std::path::{Path, PathBuf};

use chrono::{DateTime, Datelike, FixedOffset, Local, NaiveDate, NaiveDateTime, TimeZone, Utc};
use regex::Regex;
use seized_core::seats::{Action, Counts, Event, Excerpt, Kind, Record, Role};

use crate::seat_log;

mod names;

use names::Names;

/// The clock a report's period and times are read by (SYS-033).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Zone {
    #[default]
    Utc,
    /// The one this computer is set to.
    Computer,
    Fixed(FixedOffset),
}

impl Zone {
    pub fn parse(text: &str) -> Result<Zone, String> {
        match text {
            "UTC" => Ok(Zone::Utc),
            "Computer" => Ok(Zone::Computer),
            o => Err(format!("the time zone is UTC or Computer, not '{o}'")),
        }
    }

    fn at(self, secs: i64) -> DateTime<FixedOffset> {
        let utc = DateTime::<Utc>::from_timestamp(secs, 0).unwrap_or_default();
        match self {
            Zone::Utc => utc.fixed_offset(),
            Zone::Computer => utc.with_timezone(&Local).fixed_offset(),
            Zone::Fixed(o) => utc.with_timezone(&o),
        }
    }

    /// The second clock time `t` is. When the clock is set back a time comes twice: the first
    /// one counts; when it is set forward some never come: the hour after them counts.
    fn second(self, t: NaiveDateTime) -> i64 {
        match self {
            Zone::Utc => t.and_utc().timestamp(),
            Zone::Fixed(o) => (t - o).and_utc().timestamp(),
            Zone::Computer => Local
                .from_local_datetime(&t)
                .earliest()
                .or_else(|| {
                    Local
                        .from_local_datetime(&(t + chrono::Duration::hours(1)))
                        .earliest()
                })
                .map_or(t.and_utc().timestamp(), |t| t.timestamp()),
        }
    }
}

/// What a report covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Period {
    /// The last so many whole days, whatever the time is now.
    FullDays(u32),
    /// So many times 24 hours back from now.
    Days(u32),
    Hours(u32),
    /// Clock times, both included.
    Between(NaiveDateTime, NaiveDateTime),
}

impl Period {
    /// Its first and last second.
    pub fn seconds(self, zone: Zone, now: i64) -> Result<(i64, i64), String> {
        let (from, to) = match self {
            Period::FullDays(n) => {
                let today = zone.at(now).date_naive();
                let first = today
                    .checked_sub_days(chrono::Days::new(u64::from(n)))
                    .ok_or("the period is too long")?;
                let midnight = |d: NaiveDate| zone.second(d.and_time(Default::default()));
                (midnight(first), midnight(today) - 1)
            }
            Period::Days(n) => (now - i64::from(n) * 86_400, now),
            Period::Hours(n) => (now - i64::from(n) * 3600, now),
            Period::Between(a, b) => (zone.second(a), zone.second(b)),
        };
        if from > to {
            return Err("the period ends before it begins".into());
        }
        Ok((from, to))
    }

    /// A time as the command line takes it: `DD.MM.YYYY HH:MM:SS`.
    pub fn time(text: &str) -> Result<NaiveDateTime, String> {
        NaiveDateTime::parse_from_str(text.trim(), "%d.%m.%Y %H:%M:%S")
            .map_err(|_| format!("'{text}' is no time as DD.MM.YYYY HH:MM:SS"))
    }
}

/// The language of a report's month and weekday names: `1031`, `de-DE` or `de`.
pub fn language(text: &str) -> Result<&'static str, String> {
    Names::of(text)
        .map(|l| l.code)
        .ok_or_else(|| format!("there is no language '{text}'"))
}

/// Time `t` in strftime format `format`, with names in `language`.
fn formatted(t: DateTime<FixedOffset>, format: &str, language: &str) -> String {
    let l = Names::of(language).unwrap_or(&names::ALL[0]);
    let (day, month) = (t.weekday().num_days_from_monday(), t.month0());
    let date = l.date;
    let mut out = String::new();
    let mut rest = format.chars();
    while let Some(c) = rest.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        match rest.next() {
            Some('a') => out.push_str(l.day(day, true)),
            Some('A') => out.push_str(l.day(day, false)),
            Some('b') => out.push_str(l.month(month, true)),
            Some('B') => out.push_str(l.month(month, false)),
            Some('c') => out.push_str(&t.format(&format!("{date} %H:%M:%S")).to_string()),
            Some('x') => out.push_str(&t.format(date).to_string()),
            Some('X') => out.push_str(&t.format("%H:%M:%S").to_string()),
            // The others are the same in every language.
            Some(c) if "dHIjmMpSUWwyYZ".contains(c) => {
                out.push_str(&t.format(&format!("%{c}")).to_string());
            }
            Some('%') => out.push('%'),
            Some(c) => out.extend(['%', c]),
            None => out.push('%'),
        }
    }
    out
}

/// A report asked for on a command line (SYS-034), the same way at the server and at the
/// monitor. The names are case-sensitive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arguments {
    /// `--server`: the reporting service; the server's own command does without.
    pub server: String,
    /// `--definition`
    pub definition: PathBuf,
    /// `--time-zone`: `UTC` or `Computer`
    pub zone: Zone,
    /// `--last-full-days`, `--last-days`, `--last-hours`, or `--from` with `--to`
    pub period: Period,
    /// `--language`
    pub language: String,
    /// `--read-directly`: the folder of the daily files, instead of the service.
    pub logs: Option<PathBuf>,
    /// `--password-file`
    pub password: Option<PathBuf>,
    /// `--silent`
    pub silent: bool,
}

impl Arguments {
    pub fn parse(args: &[String]) -> Result<Arguments, String> {
        const WITH_VALUE: [&str; 11] = [
            "--server",
            "--definition",
            "--time-zone",
            "--last-full-days",
            "--from",
            "--to",
            "--last-days",
            "--last-hours",
            "--language",
            "--read-directly",
            "--password-file",
        ];
        let mut given = std::collections::BTreeMap::new();
        let mut silent = false;
        let mut rest = args.iter();
        while let Some(a) = rest.next() {
            if a == "--silent" {
                silent = true;
            } else if WITH_VALUE.contains(&a.as_str()) {
                let v = rest.next().ok_or_else(|| format!("{a} needs a value"))?;
                given.insert(a.as_str(), v.as_str());
            } else {
                return Err(format!("a report has no parameter {a}"));
            }
        }
        let count = |name: &str| -> Result<Option<u32>, String> {
            given
                .get(name)
                .map(|v| {
                    v.parse::<u32>()
                        .ok()
                        .filter(|n| *n > 0)
                        .ok_or_else(|| format!("{name} is a number from 1 on, not '{v}'"))
                })
                .transpose()
        };
        // A period back from now wins over one between two times.
        let period = if let Some(n) = count("--last-full-days")? {
            Period::FullDays(n)
        } else if let Some(n) = count("--last-days")? {
            Period::Days(n)
        } else if let Some(n) = count("--last-hours")? {
            Period::Hours(n)
        } else if let (Some(a), Some(b)) = (given.get("--from"), given.get("--to")) {
            Period::Between(Period::time(a)?, Period::time(b)?)
        } else {
            return Err(
                "a report needs --last-full-days, --last-days, --last-hours, or --from and --to"
                    .into(),
            );
        };
        let path = |name: &str| given.get(name).map(PathBuf::from);
        Ok(Arguments {
            server: given.get("--server").unwrap_or(&"").to_string(),
            definition: path("--definition").ok_or("a report needs --definition")?,
            zone: given
                .get("--time-zone")
                .map_or(Ok(Zone::Utc), |z| Zone::parse(z))?,
            period,
            language: language(given.get("--language").unwrap_or(&"en"))?.to_string(),
            logs: path("--read-directly"),
            password: path("--password-file"),
            silent,
        })
    }

    /// Makes the report as `user` and writes it; the file and its number of rows. The log is
    /// read directly, or `ask`ed for with the period's first and last second. A definition
    /// without a directory writes beside itself.
    pub fn make(
        &self,
        user: String,
        now: i64,
        ask: impl FnOnce(i64, i64) -> Result<Excerpt, String>,
    ) -> Result<(PathBuf, usize), String> {
        let wrong = |e: String| format!("{}: {e}", self.definition.display());
        let xml = std::fs::read(&self.definition).map_err(|e| wrong(e.to_string()))?;
        let xml = seized_core::config_source::decode(&xml, "").map_err(wrong)?;
        let d = Definition::parse(&xml).map_err(wrong)?;
        let (from, to) = self.period.seconds(self.zone, now)?;
        let e = match &self.logs {
            Some(dir) => {
                if !dir.is_dir() {
                    return Err(format!("{} is no folder", dir.display()));
                }
                Excerpt {
                    records: seat_log::read(dir, from, to)?,
                    ..Default::default()
                }
            }
            None => ask(from, to)?,
        };
        let c = Context {
            server: e.server,
            version: e.version,
            scope_end: e.until,
            user,
            language: self.language.clone(),
            zone: self.zone,
            now,
        };
        let r = d.report(&e.records, (from, to), &c)?;
        let beside = self.definition.parent().unwrap_or(Path::new(""));
        Ok((r.write(beside)?, r.rows))
    }
}

/// Who and what a report's macros name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Context {
    /// The server's name, with its domain.
    pub server: String,
    pub version: String,
    /// The last day the modules are given out on.
    pub scope_end: String,
    /// Who makes the report, on Windows with the domain.
    pub user: String,
    pub language: String,
    pub zone: Zone,
    /// When the report was asked for.
    pub now: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Column {
    User,
    UserId,
    Computer,
    Logged,
    Time,
    Action,
    State,
    Reason,
    Bundle,
    BundleId,
    Module,
    EventId,
    Changing,
    Server,
    Expiry,
    Issued,
    Used,
    BorrowIssued,
    Borrowed,
    Free,
}

/// The columns by the names a definition gives them, and whether lists and summaries have
/// them.
const COLUMNS: [(&str, Column, bool, bool); 20] = [
    ("username", Column::User, true, false),
    ("userid", Column::UserId, true, false),
    ("computer", Column::Computer, true, false),
    ("loggedtime", Column::Logged, true, false),
    ("time", Column::Time, true, true),
    ("action", Column::Action, true, false),
    ("state", Column::State, true, false),
    ("reason", Column::Reason, true, false),
    ("bundle", Column::Bundle, true, true),
    ("bundleid", Column::BundleId, true, true),
    ("module", Column::Module, true, true),
    ("eventid", Column::EventId, true, true),
    ("changing", Column::Changing, true, true),
    ("server", Column::Server, true, true),
    ("expiry", Column::Expiry, true, false),
    ("totalissued", Column::Issued, false, true),
    ("totalinuse", Column::Used, false, true),
    ("totalborrowissued", Column::BorrowIssued, false, true),
    ("totalborrowed", Column::Borrowed, false, true),
    ("totalfree", Column::Free, false, true),
];

#[derive(Debug, Clone)]
enum Filter {
    All,
    Text(Regex),
    /// Numbers and ranges of them, ends included.
    Numbers(Vec<(u32, u32)>),
}

impl Filter {
    fn parse(value: &str, number: bool) -> Result<Filter, String> {
        if value == "all" || value.is_empty() {
            return Ok(Filter::All);
        }
        if !number {
            return Regex::new(value)
                .map(Filter::Text)
                .map_err(|e| format!("'{value}': {e}"));
        }
        let wrong = || format!("'{value}' is no list of numbers such as 0;2-4");
        value
            .split(';')
            .map(|p| {
                let (a, b) = p.split_once('-').unwrap_or((p, p));
                let n = |t: &str| t.trim().parse::<u32>().map_err(|_| wrong());
                Ok((n(a)?, n(b)?))
            })
            .collect::<Result<_, String>>()
            .map(Filter::Numbers)
    }

    fn takes(&self, text: &str) -> bool {
        match self {
            Filter::All => true,
            Filter::Text(r) => r.is_match(text),
            Filter::Numbers(all) => text
                .parse::<u32>()
                .is_ok_and(|n| all.iter().any(|(a, b)| (*a..=*b).contains(&n))),
        }
    }
}

#[derive(Debug, Clone)]
struct Wanted {
    column: Column,
    header: String,
    filter: Filter,
    format: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum What {
    List,
    /// The bundles somebody defined.
    Summary,
    DefaultSummary,
}

#[derive(Debug, Clone)]
struct Block {
    what: What,
    /// Also what nobody used.
    complete: bool,
    columns: Vec<Wanted>,
}

/// An output definition.
#[derive(Debug, Clone)]
pub struct Definition {
    name: String,
    extension: String,
    directory: String,
    utf8: bool,
    date: String,
    time: String,
    separator: char,
    head: Vec<String>,
    spacing: usize,
    blocks: Vec<Block>,
}

/// A report that is made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// Where the definition wants it; empty for where the caller likes.
    pub directory: PathBuf,
    pub file: String,
    pub data: Vec<u8>,
    pub rows: usize,
}

impl Report {
    /// Writes it to its directory, or to `other` when the definition names none.
    pub fn write(&self, other: &Path) -> Result<PathBuf, String> {
        let dir = if self.directory.as_os_str().is_empty() {
            other
        } else {
            &self.directory
        };
        let to = dir.join(&self.file);
        std::fs::create_dir_all(dir)
            .and_then(|()| std::fs::write(&to, &self.data))
            .map_err(|e| format!("{}: {e}", to.display()))?;
        Ok(to)
    }
}

/// A definition to begin with: a list of what happened.
pub const SAMPLE: &str = include_str!("seat_report.xml");

impl Definition {
    pub fn parse(xml: &str) -> Result<Definition, String> {
        let doc = roxmltree::Document::parse(xml).map_err(|e| e.to_string())?;
        let root = doc.root_element();
        if root.tag_name().name() != "logfile" {
            return Err("The output definition has no logfile".into());
        }
        let text = |name: &str, or: &str| root.attribute(name).unwrap_or(or).to_string();
        let mut d = Definition {
            name: text("name", "seats-{from:%Y%m%d}"),
            extension: text("extension", "txt"),
            directory: text("directory", ""),
            utf8: match root.attribute("encoding") {
                None | Some("utf16") => false,
                Some("utf8") => true,
                Some(o) => return Err(format!("the encoding is utf8 or utf16, not '{o}'")),
            },
            date: text("dateformat", "%x"),
            time: text("timeformat", "%X"),
            separator: match root.attribute("separator") {
                None | Some("tab") => '\t',
                Some("comma") => ',',
                Some("semicolon") => ';',
                Some(o) => {
                    return Err(format!(
                        "the separator is tab, comma or semicolon, not '{o}'"
                    ));
                }
            },
            head: Vec::new(),
            spacing: 0,
            blocks: Vec::new(),
        };
        for n in root.children().filter(|n| n.is_element()) {
            let what = match n.tag_name().name() {
                "head" => {
                    d.spacing = match n.attribute("linespacing") {
                        None => 0,
                        Some(s) => s
                            .parse()
                            .ok()
                            .filter(|n| *n <= 100)
                            .ok_or_else(|| format!("'{s}' is no number of lines"))?,
                    };
                    d.head.extend(
                        n.children()
                            .filter(|l| l.has_tag_name("line"))
                            .map(|l| l.text().unwrap_or("").trim().to_string()),
                    );
                    continue;
                }
                "list" => What::List,
                "summary" => What::Summary,
                "defaultsummary" => What::DefaultSummary,
                o => return Err(format!("the output definition has an unknown part '{o}'")),
            };
            d.blocks.push(block(what, n)?);
        }
        let lists = d.blocks.iter().filter(|b| b.what == What::List).count();
        if lists > 0 && lists < d.blocks.len() {
            return Err("The output definition contains different reports".into());
        }
        if d.blocks.is_empty() {
            return Err("The output definition contains no report".into());
        }
        Ok(d)
    }

    /// `text` with its macros: `{from:%Y-%m-%d}` and the like.
    fn expanded(&self, text: &str, c: &Context, period: (i64, i64)) -> Result<String, String> {
        let (mut out, mut rest) = (String::new(), text);
        while let Some((before, after)) = rest.split_once('{') {
            let (inner, after) = after
                .split_once('}')
                .ok_or_else(|| format!("'{text}': a macro has no }}"))?;
            out.push_str(before);
            rest = after;
            let (name, format) = match inner.split_once(':') {
                Some((n, f)) => (n, Some(f)),
                None => (inner, None),
            };
            let time =
                |secs: i64, or: &str| formatted(c.zone.at(secs), format.unwrap_or(or), &c.language);
            let account = c.user.split_once('\\');
            out.push_str(&match name {
                "from" => time(period.0, &self.date),
                "to" => time(period.1, &self.date),
                "now" | "date" => time(c.now, &self.date),
                "time" => time(c.now, &self.time),
                "zone" => match c.zone {
                    Zone::Utc => "UTC".to_string(),
                    z => z.at(c.now).format("UTC%:z").to_string(),
                },
                "server" => c.server.clone(),
                "version" => c.version.clone(),
                "scopeend" => c.scope_end.clone(),
                "creator" => c.user.clone(),
                "user" => account.map_or(&*c.user, |(_, u)| u).to_string(),
                "domain" => account.map_or("", |(d, _)| d).to_string(),
                // The program has neither (SYS-017); a definition made elsewhere still works.
                "serial" | "dongle" => String::new(),
                o => return Err(format!("there is no macro '{o}'")),
            });
        }
        out.push_str(rest);
        Ok(out)
    }

    /// The report on `records`, which the log holds of `period` (first and last second).
    pub fn report(
        &self,
        records: &[Record],
        period: (i64, i64),
        c: &Context,
    ) -> Result<Report, String> {
        let used = |r: &Record| {
            records.iter().any(|o| {
                o.id > 0
                    && o.event.bundle_id == r.event.bundle_id
                    && o.event.module == r.event.module
            })
        };
        let mut lines: Vec<String> = Vec::new();
        for l in &self.head {
            lines.push(self.expanded(l, c, period)?);
        }
        if !self.head.is_empty() {
            lines.extend(std::iter::repeat_n(String::new(), self.spacing));
        }
        // The columns' names come from the first block only.
        let header = self.blocks[0].columns.iter().map(|w| w.header.as_str());
        lines.push(self.line(header));
        let above = lines.len();
        for b in &self.blocks {
            let modules = b.columns.iter().any(|w| w.column == Column::Module);
            let (mut last, mut stood) = (None, std::collections::BTreeSet::new());
            for r in records {
                let e = &r.event;
                let server = matches!(e.action, Action::ServerStart | Action::ServerStop);
                let fits = match b.what {
                    What::List => true,
                    What::Summary => e.bundle_id > 0,
                    What::DefaultSummary => e.bundle_id == 0 && !server,
                };
                let standing = r.id == 0;
                if !fits
                    || (standing
                        && (!b.complete
                            || used(r)
                            // Each day's log begins with all of them: one is enough.
                            || !stood.insert((e.bundle_id, e.module.as_str()))))
                {
                    continue;
                }
                let values: Vec<String> = b
                    .columns
                    .iter()
                    .map(|w| self.value(w, r, modules, c))
                    .collect();
                if !values
                    .iter()
                    .zip(&b.columns)
                    .all(|(v, w)| w.filter.takes(v))
                {
                    continue;
                }
                let line = self.line(values.iter().map(String::as_str));
                // Without the module, what a bundle's modules did together is one line.
                let now = Some((e.time, e.action, line.clone()));
                if b.what != What::List && !modules && last == now {
                    continue;
                }
                last = now;
                lines.push(line);
            }
        }
        let rows = lines.len() - above;
        let text: String = lines.iter().flat_map(|l| [l.as_str(), "\r\n"]).collect();
        let data = if self.utf8 {
            text.into_bytes()
        } else {
            std::iter::once(0xFEFF)
                .chain(text.encode_utf16())
                .flat_map(u16::to_le_bytes)
                .collect()
        };
        let name = |t: &str| -> Result<String, String> {
            // What a macro brings in does not lead to another folder.
            Ok(self
                .expanded(t, c, period)?
                .replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "-"))
        };
        Ok(Report {
            directory: self.expanded(&self.directory, c, period)?.into(),
            file: format!("{}.{}", name(&self.name)?, name(&self.extension)?),
            data,
            rows,
        })
    }

    fn line<'a>(&self, values: impl Iterator<Item = &'a str>) -> String {
        let fields: Vec<String> = values
            .map(|v| {
                let v = v.replace(['\r', '\n'], " ");
                // A spreadsheet takes what begins like this for a formula, and names come from
                // other people's computers.
                let v =
                    if v.starts_with(['=', '+', '-', '@']) && v.parse::<f64>().is_err() && v != "-"
                    {
                        format!("'{v}")
                    } else {
                        v
                    };
                if v.contains([self.separator, '"']) {
                    format!("\"{}\"", v.replace('"', "\"\""))
                } else {
                    v
                }
            })
            .collect();
        fields.join(&self.separator.to_string())
    }

    /// The text of column `w` for `r`. Without a column for the `modules` a static bundle has
    /// no number of its own: `-` stands there.
    fn value(&self, w: &Wanted, r: &Record, modules: bool, c: &Context) -> String {
        let e: &Event = &r.event;
        let standing = r.id == 0;
        let time = |secs: i64| {
            let default = format!("{} {}", self.date, self.time);
            let format = w.format.as_deref().unwrap_or(&default);
            formatted(c.zone.at(secs), format, &c.language)
        };
        let count = |of: fn(&Counts) -> Option<u32>| {
            if !modules && e.kind == Kind::Static {
                return "-".into();
            }
            of(&e.counts).map_or("-".into(), |n| n.to_string())
        };
        match w.column {
            Column::User => e.user.clone(),
            Column::UserId => e.user_id.to_string(),
            Column::Computer => e.computer.clone(),
            Column::Logged if !standing => time(e.logged),
            Column::Time if !standing => time(e.time),
            Column::Logged | Column::Time => String::new(),
            Column::Action => e.action.key().into(),
            Column::State if standing => String::new(),
            Column::State => match e.refused {
                None => "OK".into(),
                Some(_) => "FAILURE".into(),
            },
            Column::Reason => e.text.clone(),
            Column::Bundle => e.bundle.clone(),
            Column::BundleId => e.bundle_id.to_string(),
            Column::Module => e.module.clone(),
            Column::EventId => r.id.to_string(),
            Column::Changing => u8::from(e.changing).to_string(),
            Column::Server => match r.server {
                Role::Primary => "primary".into(),
                Role::Standby => "standby".into(),
            },
            Column::Expiry => e.until.map(time).unwrap_or_default(),
            Column::Issued => count(|c| c.issued),
            Column::Used => count(|c| Some(c.used)),
            Column::BorrowIssued => count(|c| c.borrowable),
            Column::Borrowed => count(|c| Some(c.borrowed)),
            Column::Free => count(|c| c.free),
        }
    }
}

fn block(what: What, n: roxmltree::Node<'_, '_>) -> Result<Block, String> {
    let complete = match n.attribute("value") {
        None | Some("action") => false,
        Some("action_complete") => true,
        Some(o) => {
            return Err(format!(
                "'{o}' is no longer supported: use action or action_complete"
            ));
        }
    };
    let columns = n
        .children()
        .filter(|c| c.is_element())
        .map(|c| {
            let name = c.tag_name().name();
            let (_, column, ..) = COLUMNS
                .iter()
                .find(|(k, _, list, summary)| {
                    *k == name && if what == What::List { *list } else { *summary }
                })
                .ok_or_else(|| format!("this report has no column '{name}'"))?;
            let number = matches!(
                column,
                Column::UserId
                    | Column::BundleId
                    | Column::EventId
                    | Column::Changing
                    | Column::Issued
                    | Column::Used
                    | Column::BorrowIssued
                    | Column::Borrowed
                    | Column::Free
            );
            Ok(Wanted {
                column: *column,
                header: c.attribute("header").unwrap_or(name).to_string(),
                filter: Filter::parse(c.attribute("value").unwrap_or("all"), number)?,
                format: c.attribute("format").map(String::from),
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    if columns.is_empty() {
        return Err("A report needs a column".into());
    }
    Ok(Block {
        what,
        complete,
        columns,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::features::{BASE, HARNESS};
    use seized_core::seats::{Configuration, Person, Seats};

    const PLUS2: Zone = Zone::Fixed(FixedOffset::east_opt(7200).unwrap());

    fn time(text: &str) -> i64 {
        Period::time(text).unwrap().and_utc().timestamp()
    }

    fn context(zone: Zone, now: i64) -> Context {
        Context {
            server: "seats.plant.example".into(),
            user: "PLANT\\ann".into(),
            language: "de".into(),
            zone,
            now,
            ..Default::default()
        }
    }

    /// A day on which Ann uses the harness module at WS-1 and Ben starts at WS-10.
    fn records() -> Vec<Record> {
        let mut c = Configuration::default();
        c.modules.insert(BASE.into(), Some(3));
        let b = c.add("Team", Kind::Static).unwrap();
        c.set_count(b, BASE, 1).unwrap();
        let mut s = Seats::new(c, Vec::new());
        let standing = s.standing(0);
        let who = |user: &str, computer: &str| Person {
            user: user.into(),
            computer: computer.into(),
            ..Default::default()
        };
        let none = Default::default();
        s.start("a", &who("ann", "WS-1"), "1", 0, &none, 100)
            .unwrap();
        s.occupy("a", HARNESS, 110).unwrap();
        s.start("b", &who("=ben;x", "WS-10"), "1", b, &none, 120)
            .unwrap();
        s.start("c", &who("cem", "WS-2"), "1", b, &none, 130)
            .unwrap_err();
        s.release("a", 200);
        let record = |(id, event)| Record {
            id,
            server: Role::Primary,
            event,
        };
        standing
            .into_iter()
            .map(|e| record((0, e)))
            .chain(
                s.take_events()
                    .into_iter()
                    .zip(1..)
                    .map(|(e, id)| record((id, e))),
            )
            .collect()
    }

    fn lines(d: &str, zone: Zone) -> Vec<String> {
        let d = Definition::parse(d).unwrap();
        let r = d.report(&records(), (0, 300), &context(zone, 300)).unwrap();
        String::from_utf8(r.data)
            .unwrap()
            .lines()
            .map(String::from)
            .collect()
    }

    #[test]
    fn a_report_of_three_full_days_begins_and_ends_at_the_computers_midnight() {
        // SYS-033 AC: started at 21.05.2015 02:00:00 in a zone at UTC+2.
        let now = time("21.05.2015 00:00:00");
        let (from, to) = Period::FullDays(3).seconds(PLUS2, now).unwrap();
        let shown = |s| formatted(PLUS2.at(s), "%d.%m.%Y %H:%M:%S", "en");
        assert_eq!(shown(from), "18.05.2015 00:00:00");
        assert_eq!(shown(to), "20.05.2015 23:59:59");
        let (from, to) = Period::Days(1).seconds(PLUS2, now).unwrap();
        assert_eq!((now - from, to), (86_400, now));
        let t = Period::time("20.05.2015 10:00:00").unwrap();
        let (a, b) = Period::Between(t, t).seconds(PLUS2, now).unwrap();
        assert_eq!((a, b), (time("20.05.2015 08:00:00"), a));
        assert!(Period::time("2015-05-20").is_err());
    }

    #[test]
    fn a_list_holds_the_rows_of_one_computer_in_the_chosen_form() {
        // SYS-032 AC.
        let d = r#"<logfile encoding="utf8" separator="semicolon" dateformat="%d.%m.%Y">
            <head linespacing="1"><line>{server}, {from} {creator}</line></head>
            <list value="action">
              <username header="User"/><computer header="Computer" value="^WS-1$"/>
              <time format="%H:%M"/><action/><state/><module/><eventid/>
            </list></logfile>"#;
        assert_eq!(
            lines(d, PLUS2),
            [
                "seats.plant.example, 01.01.1970 PLANT\\ann",
                "",
                "User;Computer;time;action;state;module;eventid",
                "ann;WS-1;02:01;in;OK;schematics;1",
                "ann;WS-1;02:01;in;OK;harness;2",
                "ann;WS-1;02:03;out;OK;harness;5",
                "ann;WS-1;02:03;out;OK;schematics;6",
            ]
        );
        // The same without the filter's anchors takes WS-10 too, and a name cannot become a
        // formula or two columns.
        let l = lines(&d.replace("^WS-1$", "WS-1"), Zone::Utc);
        assert_eq!(l[5], "\"'=ben;x\";WS-10;00:02;in;OK;schematics;3");
        // By default it is UTF-16, little endian, with tabs.
        let d = Definition::parse(&d.replace("encoding=\"utf8\" separator=\"semicolon\"", ""));
        let r = d
            .unwrap()
            .report(&records(), (0, 300), &context(Zone::Utc, 300))
            .unwrap();
        assert_eq!(r.data[..4], [0xFF, 0xFE, b's', 0]);
        assert_eq!(r.rows, 4);
        assert!(r.data.windows(2).any(|w| w == [b'\t', 0]));
    }

    #[test]
    fn a_summary_counts_bundles_and_shows_what_nobody_used() {
        let d = r#"<logfile encoding="utf8" separator="comma">
            <summary value="action"><bundle/><module/><totalissued/><totalinuse/><totalfree value="0-1"/></summary>
            <defaultsummary value="action_complete"><bundle/><module value="harness|fluid"/><totalissued/><totalinuse/><totalfree/></defaultsummary>
            </logfile>"#;
        assert_eq!(
            lines(d, Zone::Utc),
            [
                "bundle,module,totalissued,totalinuse,totalfree",
                "Team,schematics,1,1,0",
                "Team,schematics,1,1,0",
                "Default,fluid_power,-,0,-",
                "Default,harness,-,1,-",
                "Default,harness,-,0,-",
            ]
        );
        // Without the modules a static bundle has no numbers.
        let d = r#"<logfile encoding="utf8"><summary><bundle/><totalfree/></summary></logfile>"#;
        assert_eq!(lines(d, Zone::Utc)[1..], ["Team\t-", "Team\t-"]);
    }

    #[test]
    fn a_wrong_definition_says_what_is_wrong() {
        let e = |d: &str| Definition::parse(d).unwrap_err();
        assert_eq!(
            e("<logfile><list><module/></list><summary><module/></summary></logfile>"),
            "The output definition contains different reports"
        );
        assert!(e("<logfile><list value='all'><module/></list></logfile>").contains("no longer"));
        assert!(e("<logfile><list><totalfree/></list></logfile>").contains("totalfree"));
        assert!(e("<logfile><list><eventid value='x'/></list></logfile>").contains("0;2-4"));
        assert!(e("<logfile/>").contains("no report"));
        assert!(e("<log/>").contains("logfile"));
        Definition::parse(SAMPLE).unwrap();
    }

    #[test]
    fn names_take_macros_and_stay_in_their_folder() {
        // SYS-034 AC: yesterday's file with its date in its name.
        let d = Definition::parse(
            r#"<logfile name="{user}_{from:%Y-%m-%d}_{to:%H%M}_{now:%B}{server}" extension="csv" directory="/logs/{from:%Y}"><list><module/></list></logfile>"#,
        )
        .unwrap();
        let now = time("01.03.2026 03:00:00");
        let period = Period::FullDays(1).seconds(Zone::Utc, now).unwrap();
        let mut c = context(Zone::Utc, now);
        c.server = "../x".into();
        let r = d.report(&[], period, &c).unwrap();
        assert_eq!(r.file, "ann_2026-02-28_2359_März..-x.csv");
        assert_eq!(r.directory, PathBuf::from("/logs/2026"));
        let bad = Definition::parse(
            "<logfile name='{serial}{dongle}{oops}'><list><module/></list></logfile>",
        );
        assert!(bad.unwrap().report(&[], period, &c).is_err());
    }

    #[test]
    fn times_are_written_as_strftime_does_in_the_reports_language() {
        let t = Zone::Utc.at(time("05.03.2026 14:07:09"));
        assert_eq!(
            formatted(t, "%a %A %b %B %d %H %I %j %m %M %p %S %w %y %Y %%", "en"),
            "Thu Thursday Mar March 05 14 02 064 03 07 PM 09 4 26 2026 %"
        );
        assert_eq!(
            formatted(t, "%a %b %c %U %W %Q %", "de"),
            "Do Mär 05.03.2026 14:07:09 09 09 %Q %"
        );
        assert_eq!(formatted(t, "%x %X", "en"), "2026-03-05 14:07:09");
        assert_eq!(language("1031"), Ok("de"));
        assert_eq!(language("pt-BR"), Ok("pt"));
        assert!(language("xx").is_err());
    }

    #[test]
    fn a_command_line_names_one_period_and_nothing_unknown() {
        let parse = |line: &str| {
            let args: Vec<String> = line.split(' ').map(String::from).collect();
            Arguments::parse(&args)
        };
        // SYS-034: a period back from now wins over one between two times.
        let a = parse(
            "--definition d.xml --from x --to y --last-hours 3 --last-full-days 2 --language 1031 --silent",
        )
        .unwrap();
        assert_eq!(a.period, Period::FullDays(2));
        assert_eq!(
            (a.zone, a.language.as_str(), a.silent),
            (Zone::Utc, "de", true)
        );
        for (line, why) in [
            ("--last-days 1", "--definition"),
            ("--definition d.xml", "--last-full-days"),
            ("--definition d.xml --last-days 0", "from 1 on"),
            ("--definition d.xml --Last-Days 1", "--Last-Days"),
            ("--definition d.xml --last-days", "needs a value"),
            (
                "--definition d.xml --last-days 1 --time-zone utc",
                "UTC or Computer",
            ),
        ] {
            let e = parse(line).unwrap_err();
            assert!(e.contains(why), "{line}: {e}");
        }
    }
}
