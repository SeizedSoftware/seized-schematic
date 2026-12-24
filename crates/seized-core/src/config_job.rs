//! Job definitions (T11.8, ADR-0178; spec ECS-033, ECS-035, ECS-040, ECS-041, ECS-048, ECC-039):
//! what a `.jmx` file says a worker does, the file trigger's filter and arrival order, and
//! the `trigger.*` variables its formulas see. The XML is read by `seized_io::job_definition`;
//! the run is the application's.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::config_component::Datum;

/// A job definition.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Job {
    /// Text, or a formula with `=`.
    pub name: String,
    /// The model file: a path, or a formula with `=` (`=trigger.filePath`).
    pub model: String,
    pub priority: Option<String>,
    /// ECS-037: jobs with the same worker mutex never run at once on one worker.
    pub worker_mutex: Option<String>,
    /// ECS-037: jobs with the same global mutex never run at once anywhere.
    pub global_mutex: Option<String>,
    /// ECS-038: who is mailed when the job succeeds, and when it fails.
    pub success_mail: Vec<String>,
    pub failed_mail: Vec<String>,
    /// ECS-035: whether the actions after a failing one still run (default false).
    pub continue_on_error: bool,
    pub file_trigger: Option<FileTrigger>,
    /// ECS-042: started by a web request instead of a file.
    pub web_trigger: Option<WebTrigger>,
    /// ECS-049: the HTML page showing the job's status, relative to the repository folder.
    pub status_page: Option<String>,
    /// The actions, nested blocks flattened, in document order (ECS-048).
    pub actions: Vec<Action>,
}

/// The file trigger (ECS-040, ECS-041).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FileTrigger {
    pub incoming: String,
    pub output: Option<String>,
    pub failed: Option<String>,
    /// Wildcard patterns separated by `|`.
    pub filter: String,
}

/// The web service trigger (ECS-042): the key of the request body holding the job's JSON,
/// the result folders, and the listening port the definition names.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WebTrigger {
    /// `json` unless the definition's alias renames it.
    pub json_alias: String,
    pub output: Option<String>,
    pub failed: Option<String>,
    pub port: u16,
}

/// The key of the request body holding a web job's JSON when the definition renames none.
pub const DEFAULT_JSON_KEY: &str = "json";

/// One action: a command and its argument list (a formula list).
#[derive(Debug, Clone, PartialEq)]
pub struct Action {
    pub name: String,
    pub arguments: String,
}

/// Whether file name `name` matches filter `filter` (`*.xlsx|*.xls`, ECS-040): `*` any run of
/// characters, `?` one, compared case-insensitively.
pub fn matches_filter(filter: &str, name: &str) -> bool {
    let name: Vec<char> = name.to_lowercase().chars().collect();
    filter
        .split('|')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .any(|p| wildcard(&p.to_lowercase().chars().collect::<Vec<_>>(), &name))
}

fn wildcard(p: &[char], s: &[char]) -> bool {
    match p.split_first() {
        None => s.is_empty(),
        Some(('*', rest)) => (0..=s.len()).any(|k| wildcard(rest, &s[k..])),
        Some(('?', rest)) => !s.is_empty() && wildcard(rest, &s[1..]),
        Some((c, rest)) => s.first() == Some(c) && wildcard(rest, &s[1..]),
    }
}

/// Files in arrival order (ECC-039): oldest modification first, then by name.
pub fn arrival_order(mut files: Vec<(PathBuf, SystemTime)>) -> Vec<PathBuf> {
    files.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
    files.into_iter().map(|f| f.0).collect()
}

/// What started a run, as its formulas see it (ECS-039): the trigger file or the web
/// request, the job's identity and its folders.
#[derive(Debug, Clone, Default)]
pub struct Trigger<'a> {
    pub file: Option<&'a Path>,
    pub job_id: &'a str,
    /// The job's name (the definition's with its suffix); none before it is known.
    pub job_name: Option<&'a str>,
    /// Where the job's data is collected and filed from (ADR-0178).
    pub output_folder: Option<&'a Path>,
    pub failed_folder: Option<&'a Path>,
    /// Where extra result data goes, a folder inside the output folder.
    pub additional_results: Option<&'a Path>,
    /// A web request's parameters.
    pub params: Option<&'a BTreeMap<String, String>>,
    /// A web request's JSON, as text, and the alias it is known by.
    pub json: Option<(&'a str, &'a str)>,
}

/// The `trigger.*` variables of a run (ECS-039, ADR-0178), each also in its getter form
/// (`trigger.getFileName`): the trigger file's path, name without and with extension and
/// extension; the web request's parameters (`trigger.params` as a map and each one as
/// `trigger.params.<key>`) and its JSON under its alias; the job's id and name; the output,
/// failed and additional results folders. A folder ends with a separator, so a file name can
/// be added to it.
pub fn trigger_vars(t: &Trigger) -> BTreeMap<String, Datum> {
    let text = |s: &str| Datum::Str(s.to_string());
    let folder = |p: Option<&Path>| {
        p.map_or(Datum::Null, |p| {
            let mut s = p.display().to_string();
            if !s.ends_with(std::path::MAIN_SEPARATOR) {
                s.push(std::path::MAIN_SEPARATOR);
            }
            Datum::Str(s)
        })
    };
    let os = |s: Option<&std::ffi::OsStr>| {
        s.map_or(Datum::Null, |n| Datum::Str(n.to_string_lossy().into()))
    };
    let mut v: BTreeMap<String, Datum> = BTreeMap::new();
    let mut put = |k: &str, d: Datum| {
        v.insert(format!("trigger.{k}"), d);
    };
    put("currentJobId", text(t.job_id));
    put("jobName", t.job_name.map_or(Datum::Null, text));
    put(
        "filePath",
        t.file
            .map_or(Datum::Null, |p| Datum::Str(p.display().to_string())),
    );
    put("fileName", os(t.file.and_then(Path::file_stem)));
    put("fullFileName", os(t.file.and_then(Path::file_name)));
    put("fileExtension", os(t.file.and_then(Path::extension)));
    put("outputFolder", folder(t.output_folder));
    put("failedFolder", folder(t.failed_folder));
    put("additionalResultsDir", folder(t.additional_results));
    let params = t.params.cloned().unwrap_or_default();
    for (k, val) in &params {
        put(&format!("params.{k}"), text(val));
    }
    put(
        "params",
        Datum::Map(
            crate::config_component::MapKind::OrderedMap,
            params
                .into_iter()
                .map(|(k, val)| (Datum::Str(k), Datum::Str(val)))
                .collect(),
        ),
    );
    if let Some((alias, json)) = t.json {
        put(alias, text(json));
    }
    // The getter forms: `trigger.getX` for every `trigger.x`.
    let getters: Vec<(String, Datum)> = v
        .iter()
        .filter_map(|(k, d)| {
            let name = k.strip_prefix("trigger.")?;
            (!name.contains('.')).then(|| {
                let mut c = name.chars();
                let first = c
                    .next()
                    .map(|f| f.to_uppercase().to_string())
                    .unwrap_or_default();
                (format!("trigger.get{first}{}", c.as_str()), d.clone())
            })
        })
        .collect();
    v.extend(getters);
    v
}

/// A JSON value as formula data (ECU-081): objects become maps of kind `kind`, their keys
/// sorted (the JSON reader keeps no order), arrays lists, numbers integers where they are
/// whole and fit.
pub fn json_datum(v: &serde_json::Value, kind: crate::config_component::MapKind) -> Datum {
    use serde_json::Value as J;
    match v {
        J::Null => Datum::Null,
        J::Bool(b) => Datum::Bool(*b),
        J::Number(n) => n
            .as_i128()
            .map_or_else(|| Datum::Real(n.as_f64().unwrap_or(f64::NAN)), Datum::whole),
        J::String(s) => Datum::Str(s.clone()),
        J::Array(a) => Datum::List(a.iter().map(|x| json_datum(x, kind)).collect()),
        J::Object(o) => Datum::Map(
            kind,
            o.iter()
                .map(|(k, x)| (Datum::Str(k.clone()), json_datum(x, kind)))
                .collect(),
        ),
    }
}

/// Formula data as JSON, the inverse of [`json_datum`] (ECT-038): maps become objects
/// (keys as text), lists, sets and bags arrays, components their absolute names.
pub fn datum_json(doc: &crate::object::Document, d: &Datum) -> serde_json::Value {
    use serde_json::Value as J;
    match d {
        Datum::Null => J::Null,
        Datum::Bool(b) => J::Bool(*b),
        Datum::Int(i) => J::from(*i),
        // Past 64 bits JSON readers lose digits: as text.
        Datum::Whole(i) => u64::try_from(*i)
            .map(J::from)
            .or_else(|_| i64::try_from(*i).map(J::from))
            .unwrap_or_else(|_| J::String(i.to_string())),
        Datum::Real(r) => serde_json::Number::from_f64(*r).map_or(J::Null, J::Number),
        Datum::Str(s) => J::String(s.clone()),
        Datum::List(l) | Datum::Set(l) | Datum::Bag(l) => {
            J::Array(l.iter().map(|x| datum_json(doc, x)).collect())
        }
        Datum::Map(_, entries) => J::Object(
            entries
                .iter()
                .map(|(k, v)| {
                    (
                        crate::config_discipline::text_of(doc, k),
                        datum_json(doc, v),
                    )
                })
                .collect(),
        ),
        Datum::Component(c) => J::String(crate::config_model::absolute_name(doc, *c)),
        other => J::String(crate::config_discipline::text_of(doc, other)),
    }
}

/// The model variable naming the parameter a job's JSON is written into when the command
/// names none (ECA-034).
pub const JSON_PARAMETER_KEY: &str = "config_model.job_json_parameter";

/// The changes writing JSON `json` into parameter `parameter` of component `target`
/// (ECU-081, ECA-034): the parameter given, else the one the model variable names. A Map,
/// OrderedMap or BidiMap parameter takes an object (and an array, keyed by position); a List
/// parameter takes an array.
pub fn write_json(
    doc: &crate::object::Document,
    target: crate::object::ObjectId,
    parameter: Option<&str>,
    json: &str,
) -> Result<Vec<crate::command::Change>, String> {
    use crate::config_component::{self as cc, MapKind};
    let name = match parameter.map(str::trim).filter(|p| !p.is_empty()) {
        Some(p) => p.to_string(),
        None => crate::config_model::root(doc)
            .map(|r| r.text(JSON_PARAMETER_KEY).trim().to_string())
            .filter(|p| !p.is_empty())
            .ok_or("Name the parameter, or set the model variable of the JSON parameter")?,
    };
    let value: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("The JSON does not read: {e}"))?;
    let o = doc.get(target).ok_or("The component is gone")?;
    let class = cc::class_named(doc, o.text(cc::OF_KEY)).ok_or("The component's class is gone")?;
    let p = cc::parameters(doc, class)
        .into_iter()
        .find(|p| crate::config_model::name(p) == name)
        .ok_or_else(|| format!("{} has no parameter {name}", crate::config_model::name(o)))?;
    let ty = cc::param_type(doc, p);
    let kind = match ty.as_str() {
        "Map" => Some(MapKind::Map),
        "OrderedMap" => Some(MapKind::OrderedMap),
        "BidiMap" => Some(MapKind::BidiMap),
        _ => None,
    };
    let d = match (kind, &value) {
        (Some(k), serde_json::Value::Array(items)) => Datum::Map(
            k,
            items
                .iter()
                .zip(0..)
                .map(|(x, i)| (Datum::Int(i), json_datum(x, k)))
                .collect(),
        ),
        (Some(k), _) => json_datum(&value, k),
        (None, serde_json::Value::Array(_)) if ty == "List" => {
            json_datum(&value, MapKind::OrderedMap)
        }
        _ => {
            return Err(format!(
                "{name} is a {ty}; JSON goes into a Map, OrderedMap, BidiMap or List parameter"
            ));
        }
    };
    cc::set_value(doc, target, &name, &d).map(|c| vec![c])
}

impl Job {
    /// Where a run's data goes (ECS-041, ECS-042): the trigger's output folder on success;
    /// its failed folder on error, else the output folder; no trigger or neither folder,
    /// nowhere.
    pub fn result_folder(&self, ok: bool) -> Option<&str> {
        let (output, failed) = match (&self.file_trigger, &self.web_trigger) {
            (Some(t), _) => (t.output.as_deref(), t.failed.as_deref()),
            (None, Some(w)) => (w.output.as_deref(), w.failed.as_deref()),
            (None, None) => return None,
        };
        if ok { output } else { failed.or(output) }
    }
}

/// A job's priority (ECS-037): highest and high are taken from the queue first; none given
/// is normal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Priority {
    Low,
    #[default]
    Normal,
    High,
    Highest,
}

impl Priority {
    pub const ALL: [Priority; 4] = [
        Priority::Low,
        Priority::Normal,
        Priority::High,
        Priority::Highest,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Priority::Low => "low",
            Priority::Normal => "normal",
            Priority::High => "high",
            Priority::Highest => "highest",
        }
    }

    /// The priority named `text` (any case); an unknown or empty one is normal.
    pub fn of(text: Option<&str>) -> Priority {
        let t = text.unwrap_or("").trim().to_lowercase();
        Self::ALL
            .into_iter()
            .find(|p| p.key() == t)
            .unwrap_or_default()
    }
}

/// A queued job as the scheduler sees it (ADR-0199).
#[derive(Debug, Clone, PartialEq)]
pub struct Queued {
    pub id: String,
    /// The definition's file name; only a worker that has it takes the job.
    pub definition: String,
    pub priority: Priority,
    /// Submission order: lower first among equal priorities.
    pub seq: i64,
    pub worker_mutex: Option<String>,
    pub global_mutex: Option<String>,
}

/// A running job as the scheduler sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct Running {
    pub worker: String,
    pub worker_mutex: Option<String>,
    pub global_mutex: Option<String>,
}

/// The job worker `worker`, which has the definitions `definitions`, takes next (ECS-037,
/// ADR-0199): the highest priority, then the oldest, among the queued jobs whose definition
/// it has and whose mutexes are free. A worker mutex is held by a job running on the same
/// worker, a global mutex by one running anywhere. The caller checks the worker's free slots.
pub fn next_job<'q>(
    queue: &'q [Queued],
    running: &[Running],
    worker: &str,
    definitions: &[String],
) -> Option<&'q Queued> {
    let held = |m: &Option<String>, f: &dyn Fn(&Running) -> &Option<String>, here: bool| {
        m.as_ref().is_some_and(|m| {
            running
                .iter()
                .any(|r| (!here || r.worker == worker) && f(r).as_ref() == Some(m))
        })
    };
    queue
        .iter()
        .filter(|q| definitions.contains(&q.definition))
        .filter(|q| !held(&q.worker_mutex, &|r| &r.worker_mutex, true))
        .filter(|q| !held(&q.global_mutex, &|r| &r.global_mutex, false))
        .min_by_key(|q| (std::cmp::Reverse(q.priority), q.seq))
}

/// The suffix making a job's name unique (ECS-036): `_yyMMdd_HHmm_ssSSS` of `at`.
pub fn name_suffix(at: chrono::NaiveDateTime) -> String {
    at.format("_%y%m%d_%H%M_%S%3f").to_string()
}

/// The suffix for now, in local time.
pub fn name_suffix_now() -> String {
    name_suffix(chrono::Local::now().naive_local())
}

/// How long a worker may stay silent before it is unavailable (ECC-042): it reports every
/// second, so this is one missed report and three retries a second apart.
pub const UNAVAILABLE_AFTER_SECS: i64 = 4;

/// A worker's state as the job server shows it (ECC-042).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkerStatus {
    /// Not heard from for longer than [`UNAVAILABLE_AFTER_SECS`].
    Unavailable,
    Idle,
    Working,
    /// Working with every slot busy: it takes no new jobs.
    Full,
}

impl WorkerStatus {
    pub fn key(self) -> &'static str {
        match self {
            WorkerStatus::Unavailable => "unavailable",
            WorkerStatus::Idle => "idle",
            WorkerStatus::Working => "working",
            WorkerStatus::Full => "full",
        }
    }

    /// The state of a worker last heard from at `last_seen`, at `now` (seconds), running
    /// `running` of its `slots` jobs.
    pub fn of(last_seen: i64, now: i64, running: u32, slots: u32) -> WorkerStatus {
        if now - last_seen > UNAVAILABLE_AFTER_SECS {
            WorkerStatus::Unavailable
        } else if running == 0 {
            WorkerStatus::Idle
        } else if running >= slots {
            WorkerStatus::Full
        } else {
            WorkerStatus::Working
        }
    }
}

/// The parameter of a web request that names its job while it is queued (ECC-044).
pub const QUEUED_NAME: &str = "queuedName";

/// The severity of line `line` of a job's log (ECC-045), as the server's log has them: what a
/// worker writes for an action done, one failed, a stop and the outcome.
pub fn line_severity(line: &str) -> &'static str {
    if line == "failed" || line.starts_with("FAILED") || line.starts_with("model") {
        "error"
    } else if line == "stopped" {
        "warning"
    } else if line.starts_with("ok ") {
        "detail"
    } else {
        "info"
    }
}

/// Time `t` (seconds since 1970) as the job server's views show it, by the computer's clock.
pub fn time_text(t: i64) -> String {
    chrono::DateTime::from_timestamp(t, 0).map_or(String::new(), |d| {
        d.with_timezone(&chrono::Local)
            .format("%Y-%m-%d %H:%M:%S")
            .to_string()
    })
}

/// How old a line of the server's log is (ECC-045): the groups it is shown in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LogAge {
    Today,
    Week,
    Older,
}

impl LogAge {
    pub const ALL: [LogAge; 3] = [LogAge::Today, LogAge::Week, LogAge::Older];

    pub fn label(self) -> &'static str {
        match self {
            LogAge::Today => "Today",
            LogAge::Week => "This week",
            LogAge::Older => "Older than a week",
        }
    }

    /// The age now of a line written at `at` (seconds since 1970).
    pub fn now(at: i64) -> LogAge {
        LogAge::of(at, chrono::Utc::now().timestamp())
    }

    /// The age at `now` of a line written at `at`: today by the computer's calendar, else
    /// within the last seven days.
    pub fn of(at: i64, now: i64) -> LogAge {
        let day = |t: i64| {
            chrono::DateTime::from_timestamp(t, 0)
                .map(|d| d.with_timezone(&chrono::Local).date_naive())
        };
        if day(at) == day(now) {
            LogAge::Today
        } else if now - at < 7 * 86_400 {
            LogAge::Week
        } else {
            LogAge::Older
        }
    }
}

/// The address of `path` when it names a place in the network (ECC-043), a UNC path; the
/// folders of a worker's own disks are reachable on that computer only.
pub fn network_link(path: &str) -> Option<String> {
    let path = path.replace('\\', "/");
    let rest = path.strip_prefix("//").filter(|r| {
        // `//?/C:/…` and `//./…` are devices of the computer itself.
        r.split('/').filter(|p| !p.is_empty()).count() >= 2 && !r.starts_with(['/', '?', '.'])
    })?;
    let mut out = String::from("file://");
    for b in rest.bytes() {
        if b.is_ascii_alphanumeric() || b"/-._~$".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    Some(out)
}

/// The details (ECC-043) in which `details` differ from the reference's, with what the
/// reference has.
pub fn expected(
    reference: &std::collections::BTreeMap<String, String>,
    details: &std::collections::BTreeMap<String, String>,
) -> std::collections::BTreeMap<String, String> {
    reference
        .keys()
        .chain(details.keys())
        .filter(|k| reference.get(*k) != details.get(*k))
        .map(|k| (k.clone(), reference.get(k).cloned().unwrap_or_default()))
        .collect()
}

/// How a same-named definition on one worker compares with the others (ECC-043).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Consistency {
    Same,
    /// Its content differs from the reference, the first worker's (yellow).
    Differs {
        reference_worker: String,
    },
    /// It does not read, so it cannot run (red).
    Error(String),
}

/// The consistency of each worker's definition of each name (ECC-043): `reports` are
/// (worker, file, digest of its content or its error); the first worker reporting a readable
/// definition of a name is the reference.
pub fn consistency(
    reports: &[(String, String, Result<String, String>)],
) -> Vec<(String, String, Consistency)> {
    reports
        .iter()
        .map(|(worker, file, digest)| {
            let c = match digest {
                Err(e) => Consistency::Error(e.clone()),
                Ok(d) => match reports.iter().find(|(_, f, r)| f == file && r.is_ok()) {
                    Some((w, _, Ok(reference))) if reference != d => Consistency::Differs {
                        reference_worker: w.clone(),
                    },
                    _ => Consistency::Same,
                },
            };
            (worker.clone(), file.clone(), c)
        })
        .collect()
}

/// The groups of job server URLs a deployment opens or closes (ECC-046), so a reverse proxy
/// (or the server's own allow-list) can expose job creation without administration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum UrlGroup {
    /// Requests creating jobs: `/jobs/request/…` and `/api/v1/jobs/request/…`.
    Create,
    /// A job's status page, its downloads and its status by API: reached by the job's id.
    Status,
    /// Everything else: the API, the workers' calls, the administration page.
    Admin,
}

impl UrlGroup {
    pub const ALL: [UrlGroup; 3] = [UrlGroup::Create, UrlGroup::Status, UrlGroup::Admin];

    pub fn key(self) -> &'static str {
        match self {
            UrlGroup::Create => "create",
            UrlGroup::Status => "status",
            UrlGroup::Admin => "admin",
        }
    }

    pub fn of_key(k: &str) -> Option<UrlGroup> {
        Self::ALL.into_iter().find(|g| g.key() == k.trim())
    }

    /// The group of URL path `path`.
    pub fn of_path(path: &str) -> UrlGroup {
        let p = path.split('?').next().unwrap_or(path);
        if p.starts_with("/jobs/request/") || p.starts_with("/api/v1/jobs/request/") {
            UrlGroup::Create
        } else if p.starts_with("/jobs/status/")
            || (p.starts_with("/jobs/") && p.contains("/downloads/"))
        {
            UrlGroup::Status
        } else {
            UrlGroup::Admin
        }
    }
}

/// The days finished jobs are kept (ECC-040, ECA-063): 1 to 99; anything else, unset
/// included, is the default 30.
pub fn cleanup_days(text: Option<&str>) -> u32 {
    text.and_then(|t| t.trim().parse::<u32>().ok())
        .filter(|d| (1..=99).contains(d))
        .unwrap_or(30)
}

/// A file or folder name made from job name `name`: path separators and characters that
/// are invalid on Windows replaced.
pub fn folder_name(name: &str) -> String {
    let s: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    match s.trim_matches('.') {
        "" => "job".to_string(),
        t => t.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config_formula as cf;
    use crate::object::{Document, ObjectId};
    use std::time::Duration;

    #[test]
    fn network_places_are_links_and_log_lines_have_a_severity() {
        assert_eq!(
            network_link(r"\\files\Jobs\in box").as_deref(),
            Some("file://files/Jobs/in%20box")
        );
        assert_eq!(
            network_link("//files/jobs").as_deref(),
            Some("file://files/jobs")
        );
        for own in ["/srv/jobs", r"C:\jobs", r"\\?\C:\jobs", r"\\files", ""] {
            assert_eq!(network_link(own), None, "{own}");
        }
        let lines = [
            "ok config.save",
            "FAILED x: y",
            "stopped",
            "failed",
            "succeeded",
        ];
        assert_eq!(
            lines.map(line_severity),
            ["detail", "error", "warning", "error", "info"]
        );
        let now = 1_800_000_000;
        assert_eq!(LogAge::of(now, now), LogAge::Today);
        assert_eq!(LogAge::of(now - 2 * 86_400, now), LogAge::Week);
        assert_eq!(LogAge::of(now - 8 * 86_400, now), LogAge::Older);
        let map = |v: &[(&str, &str)]| -> std::collections::BTreeMap<String, String> {
            v.iter()
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect()
        };
        assert_eq!(
            expected(
                &map(&[("model", "a"), ("priority", "high"), ("name", "N")]),
                &map(&[("model", "b"), ("mutex", "m"), ("name", "N")]),
            ),
            map(&[("model", "a"), ("mutex", ""), ("priority", "high")])
        );
    }

    #[test]
    fn data_and_json_convert_both_ways() {
        // ECT-038: a map argument reaches a command as JSON and reads back as the same map.
        use crate::config_component::MapKind;
        let doc = crate::object::Document::new();
        let v = serde_json::json!({"EAN": "4006381333931", "Weight": 12.5, "Max": 5, "On": true, "L": [1, "x"]});
        let d = json_datum(&v, MapKind::Map);
        assert_eq!(datum_json(&doc, &d), v);
        assert_eq!(crate::config_action::argument_text(&doc, &d), v.to_string());
    }

    #[test]
    fn filters_order_and_folders() {
        // ECS-040: wildcards, several patterns, case.
        assert!(matches_filter("*.xlsx|*.xls", "Order.XLS"));
        assert!(matches_filter("order_??.imx", "order_12.imx"));
        assert!(!matches_filter("*.xlsx|*.xls", "order.xlsm"));
        assert!(!matches_filter("", "a"));
        // ECC-039 AC: arrival order.
        let t0 = SystemTime::UNIX_EPOCH;
        let files = vec![
            (PathBuf::from("b"), t0 + Duration::from_secs(5)),
            (PathBuf::from("a"), t0 + Duration::from_secs(9)),
            (PathBuf::from("c"), t0 + Duration::from_secs(5)),
        ];
        assert_eq!(
            arrival_order(files),
            [PathBuf::from("b"), "c".into(), "a".into()]
        );
        // ECS-041 AC: a failing job without a failed folder keeps its data in the output.
        let mut j = Job {
            file_trigger: Some(FileTrigger {
                output: Some("out".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(j.result_folder(false), Some("out"));
        j.file_trigger.as_mut().unwrap().failed = Some("bad".into());
        assert_eq!(j.result_folder(false), Some("bad"));
        assert_eq!(j.result_folder(true), Some("out"));
        let web = Job {
            web_trigger: Some(WebTrigger {
                output: Some("w".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(web.result_folder(false), Some("w"));
        assert_eq!(Job::default().result_folder(true), None);
        assert_eq!(folder_name("Belt/1: A?"), "Belt_1_ A_");
        assert_eq!(folder_name(".."), "job");
    }

    #[test]
    fn scheduling_by_priority_definition_and_mutex() {
        let q = |id: &str, p: Priority, seq: i64, wm: Option<&str>, gm: Option<&str>| Queued {
            id: id.into(),
            definition: "d.jmx".into(),
            priority: p,
            seq,
            worker_mutex: wm.map(Into::into),
            global_mutex: gm.map(Into::into),
        };
        let defs = vec!["d.jmx".to_string()];
        let next = |queue: &[Queued], running: &[Running], w: &str| {
            next_job(queue, running, w, &defs).map(|j| j.id.clone())
        };
        // Priority first, then age.
        let queue = vec![
            q("a", Priority::Normal, 1, None, None),
            q("b", Priority::High, 2, None, None),
            q("c", Priority::High, 3, None, None),
            q("d", Priority::Low, 0, None, None),
        ];
        assert_eq!(next(&queue, &[], "w1").as_deref(), Some("b"));
        assert_eq!(Priority::of(Some("HIGHEST")), Priority::Highest);
        assert_eq!(Priority::of(None), Priority::Normal);
        assert_eq!(Priority::of(Some("urgent")), Priority::Normal);
        // ECS-037 AC: two "ecad" jobs on one worker run one after the other; a third
        // without a mutex runs alongside; the mutex is per worker.
        let queue = vec![
            q("e2", Priority::Normal, 2, Some("ecad"), None),
            q("free", Priority::Normal, 3, None, None),
        ];
        let running = vec![Running {
            worker: "w1".into(),
            worker_mutex: Some("ecad".into()),
            global_mutex: None,
        }];
        assert_eq!(next(&queue, &running, "w1").as_deref(), Some("free"));
        assert_eq!(next(&queue, &running, "w2").as_deref(), Some("e2"));
        // A global mutex holds everywhere.
        let queue = vec![q("g2", Priority::Highest, 1, None, Some("db"))];
        let running = vec![Running {
            worker: "w1".into(),
            worker_mutex: None,
            global_mutex: Some("db".into()),
        }];
        assert_eq!(next(&queue, &running, "w2"), None);
        // Only a worker with the definition takes the job.
        assert_eq!(next_job(&queue, &[], "w2", &[]), None);
    }

    #[test]
    fn worker_states_consistency_and_url_groups() {
        // ECC-042 AC: silent for longer than a report and three retries: unavailable.
        assert_eq!(WorkerStatus::of(100, 104, 0, 1), WorkerStatus::Idle);
        assert_eq!(WorkerStatus::of(100, 105, 0, 1), WorkerStatus::Unavailable);
        assert_eq!(WorkerStatus::of(100, 100, 1, 2), WorkerStatus::Working);
        assert_eq!(WorkerStatus::of(100, 100, 2, 2), WorkerStatus::Full);
        // ECC-043 AC: differing same-name definitions: yellow on the second worker.
        let r = |w: &str, f: &str, d: Result<&str, &str>| {
            (
                w.to_string(),
                f.to_string(),
                d.map(str::to_string).map_err(str::to_string),
            )
        };
        let c = consistency(&[
            r("w1", "a.jmx", Ok("x")),
            r("w2", "a.jmx", Ok("y")),
            r("w3", "a.jmx", Ok("x")),
            r("w2", "b.jmx", Err("line 3: bad")),
        ]);
        assert_eq!(c[0].2, Consistency::Same);
        assert_eq!(
            c[1].2,
            Consistency::Differs {
                reference_worker: "w1".into()
            }
        );
        assert_eq!(c[2].2, Consistency::Same);
        assert_eq!(c[3].2, Consistency::Error("line 3: bad".into()));
        // ECC-046: the URL groups.
        assert_eq!(
            UrlGroup::of_path("/jobs/request/a.jmx?x=1"),
            UrlGroup::Create
        );
        assert_eq!(
            UrlGroup::of_path("/api/v1/jobs/request/a.jmx"),
            UrlGroup::Create
        );
        assert_eq!(UrlGroup::of_path("/jobs/status/1"), UrlGroup::Status);
        assert_eq!(UrlGroup::of_path("/jobs/1/downloads/0"), UrlGroup::Status);
        assert_eq!(UrlGroup::of_path("/jobs/admin"), UrlGroup::Admin);
        assert_eq!(UrlGroup::of_path("/api/v1/jobs"), UrlGroup::Admin);
        assert_eq!(UrlGroup::of_key("create"), Some(UrlGroup::Create));
    }

    #[test]
    fn names_and_clean_up_days() {
        // ECS-036 AC: two jobs a second apart get different names.
        let at = chrono::NaiveDate::from_ymd_opt(2026, 3, 4)
            .unwrap()
            .and_hms_milli_opt(5, 6, 7, 89)
            .unwrap();
        assert_eq!(name_suffix(at), "_260304_0506_07089");
        let later = at + chrono::Duration::seconds(1);
        assert_ne!(name_suffix(at), name_suffix(later));
        // ECA-063 AC: 0 falls back to 30.
        assert_eq!(cleanup_days(Some("0")), 30);
        assert_eq!(cleanup_days(Some("100")), 30);
        assert_eq!(cleanup_days(Some("x")), 30);
        assert_eq!(cleanup_days(None), 30);
        assert_eq!(cleanup_days(Some(" 7 ")), 7);
    }

    #[test]
    fn job_formulas_see_the_trigger() {
        // ECS-035, ECS-039: name and model formulas over trigger.*, plain and getter forms.
        let doc = Document::new();
        let params: BTreeMap<String, String> = [("order".to_string(), "4711".to_string())].into();
        let vars = trigger_vars(&Trigger {
            file: Some(Path::new("/in/order.xlsx")),
            job_id: "7",
            job_name: Some("Feed_261202_0101_01001"),
            output_folder: Some(Path::new("/out/7")),
            failed_folder: None,
            additional_results: Some(Path::new("/out/7/results")),
            params: Some(&params),
            json: Some(("order", r#"{"a":1}"#)),
        });
        let eval = |text: &str| {
            cf::Context::new(&doc)
                .with_vars(vars.clone())
                .eval(&cf::parse(text).unwrap(), ObjectId::new())
        };
        let s = |t: &str| Ok(Datum::Str(t.into()));
        assert_eq!(eval("=trigger.filePath"), s("/in/order.xlsx"));
        assert_eq!(
            eval("='Job ' + trigger.fileName + ' ' + trigger.currentJobId"),
            s("Job order 7")
        );
        assert_eq!(eval("=trigger.fullFileName"), s("order.xlsx"));
        assert_eq!(eval("=trigger.getFullFileName"), s("order.xlsx"));
        assert_eq!(eval("=trigger.fileExtension"), s("xlsx"));
        assert_eq!(eval("=trigger.jobName"), s("Feed_261202_0101_01001"));
        assert_eq!(eval("=trigger.failedFolder"), Ok(Datum::Null));
        // ECS-039 AC: the additional results folder plus a file name.
        let sep = std::path::MAIN_SEPARATOR;
        assert_eq!(
            eval("=List{trigger.additionalResultsDir + 'proj.px', true}"),
            Ok(Datum::List(vec![
                Datum::Str(format!("/out/7/results{sep}proj.px")),
                Datum::Bool(true)
            ]))
        );
        // Web parameters, one by one and as a map; the JSON under its alias (ECS-042).
        assert_eq!(eval("=trigger.params.order"), s("4711"));
        assert_eq!(eval("=trigger.params.value('order')"), s("4711"));
        assert_eq!(eval("=trigger.params.length"), Ok(Datum::Null));
        assert_eq!(eval("=trigger.order"), s(r#"{"a":1}"#));
        assert!(eval("=trigger.nope").is_err());
        // A method on a variable's value, not a longer variable name.
        assert_eq!(eval("=trigger.fileName.size"), Ok(Datum::Int(5)));
        assert_eq!(cf::parse_list("List{'a', 1 + 1}").unwrap().len(), 2);
        assert_eq!(cf::parse_list("=List{trigger.fileName}").unwrap().len(), 1);
        // ECU-081: JSON as formula data.
        let j: serde_json::Value =
            serde_json::from_str(r#"{"pos":[{"part":"A"},{"part":"B"}],"n":2,"r":1.5}"#).unwrap();
        let d = json_datum(&j, crate::config_component::MapKind::OrderedMap);
        let Datum::Map(_, e) = &d else { panic!() };
        let keys: Vec<&Datum> = e.iter().map(|(k, _)| k).collect();
        assert_eq!(
            keys,
            [
                &Datum::Str("n".into()),
                &Datum::Str("pos".into()),
                &Datum::Str("r".into())
            ]
        );
        assert_eq!(e[0].1, Datum::Int(2));
        assert_eq!(e[2].1, Datum::Real(1.5));
    }
}
