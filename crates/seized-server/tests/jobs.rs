//! The job server driven through the client, in-process (T11.54, ADR-0199).

use std::sync::Arc;

use seized_cloud::Client;
use seized_core::cloud::{
    JobDefinitionInfo, JobFinished, JobProgress, JobState, NewJob, Transport, WorkerRegistration,
};
use seized_server::InProcess;

fn server() -> (tempfile::TempDir, std::path::PathBuf, Client) {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("server");
    let token = seized_server::init(&data, "Acme", "a@example.com", "Ada")
        .unwrap()
        .secret;
    let options = seized_server::Options {
        callbacks: vec![seized_server::Origin::parse("http://127.0.0.1:9").unwrap()],
        ..Default::default()
    };
    let server: Arc<dyn Transport> = Arc::new(InProcess::with(&data, options).unwrap());
    (tmp, data, Client::with(server, &token))
}

fn def(file: &str, priority: &str, worker_mutex: Option<&str>) -> JobDefinitionInfo {
    JobDefinitionInfo {
        file: file.into(),
        name: file.trim_end_matches(".jmx").into(),
        priority: priority.into(),
        worker_mutex: worker_mutex.map(Into::into),
        global_mutex: None,
        web: false,
        json_alias: None,
        digest: String::new(),
        error: None,
        status_page: None,
        details: Default::default(),
        success_mail: Vec::new(),
        failed_mail: Vec::new(),
    }
}

/// A definition with a web service trigger whose JSON comes under `alias`.
fn web_def(file: &str, alias: &str) -> JobDefinitionInfo {
    JobDefinitionInfo {
        web: true,
        json_alias: Some(alias.into()),
        ..def(file, "", None)
    }
}

fn worker(c: &Client, alias: &str, slots: u32, defs: Vec<JobDefinitionInfo>) -> String {
    c.register_worker(&WorkerRegistration {
        alias: alias.into(),
        slots,
        definitions: defs,
    })
    .unwrap()
    .id
}

fn submit(c: &Client, definition: &str) -> String {
    c.submit_job(&NewJob {
        definition: definition.into(),
        file: None,
    })
    .unwrap()
    .id
}

fn done(c: &Client, worker: &str, job: &str, ok: bool, folder: Option<String>) {
    c.finish_job(
        worker,
        job,
        &JobFinished {
            ok,
            name: format!("{job}-name"),
            folder,
            log: vec!["ok config.save".into()],
            progress: Default::default(),
        },
    )
    .unwrap();
}

#[test]
fn two_queued_jobs_go_to_two_workers() {
    // ECC-038 AC: with a second worker registered, two queued jobs go one to each.
    let (_tmp, _, c) = server();
    let w1 = worker(&c, "local", 1, vec![def("feed.jmx", "", None)]);
    let w2 = worker(&c, "remote", 1, vec![def("feed.jmx", "", None)]);
    let a = submit(&c, "feed.jmx");
    let b = submit(&c, "feed.jmx");
    let first = c.take_job(&w1).unwrap().unwrap();
    assert_eq!(first.id, a, "the oldest first");
    assert!(c.take_job(&w1).unwrap().is_none(), "w1's one slot is busy");
    assert_eq!(c.take_job(&w2).unwrap().unwrap().id, b);
    assert_eq!(c.workers().unwrap().len(), 2);
    // Registering again under the same alias updates the worker.
    assert_eq!(worker(&c, "local", 2, vec![def("feed.jmx", "", None)]), w1);
    assert_eq!(c.workers().unwrap().len(), 2);
    // A definition no worker has is refused; a finished job reports its outcome and log.
    assert!(
        c.submit_job(&NewJob {
            definition: "nope.jmx".into(),
            file: None
        })
        .is_err()
    );
    done(&c, &w1, &a, true, None);
    let j = c.job(&a).unwrap();
    assert_eq!(j.state, JobState::Succeeded);
    assert_eq!(j.name, format!("{a}-name"));
    assert_eq!(
        j.log.last().map(String::as_str),
        Some("Results are kept for 30 day(s)")
    );
    // Only the worker running a job reports it.
    assert!(
        c.finish_job(
            &w1,
            &b,
            &JobFinished {
                ok: true,
                name: "x".into(),
                folder: None,
                log: vec![],
                progress: Default::default(),
            }
        )
        .is_err()
    );
}

#[test]
fn worker_mutexes_and_priorities() {
    // ECS-037 AC: two "ecad" jobs on a 2-slot worker run one after the other; a third
    // without a mutex runs alongside. Priorities go first.
    let (_tmp, _, c) = server();
    let w = worker(
        &c,
        "local",
        2,
        vec![
            def("ecad.jmx", "", Some("ecad")),
            def("free.jmx", "", None),
            def("urgent.jmx", "highest", None),
        ],
    );
    let e1 = submit(&c, "ecad.jmx");
    let e2 = submit(&c, "ecad.jmx");
    let free = submit(&c, "free.jmx");
    assert_eq!(c.take_job(&w).unwrap().unwrap().id, e1);
    assert_eq!(c.take_job(&w).unwrap().unwrap().id, free, "e2 waits for e1");
    assert!(c.take_job(&w).unwrap().is_none(), "both slots busy");
    done(&c, &w, &free, true, None);
    assert!(c.take_job(&w).unwrap().is_none(), "e1 still holds ecad");
    done(&c, &w, &e1, true, None);
    let urgent = submit(&c, "urgent.jmx");
    assert_eq!(
        c.take_job(&w).unwrap().unwrap().id,
        urgent,
        "the highest priority before the older e2"
    );
    assert_eq!(c.take_job(&w).unwrap().unwrap().id, e2);
}

#[test]
fn jobs_get_unique_names_and_old_ones_are_cleaned_up() {
    // ECS-036 AC: two jobs of one definition a second apart get different names.
    let (tmp, data, c) = server();
    let w = worker(&c, "local", 2, vec![def("feed.jmx", "", None)]);
    let a = submit(&c, "feed.jmx");
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let b = submit(&c, "feed.jmx");
    let oa = c.take_job(&w).unwrap().unwrap();
    let ob = c.take_job(&w).unwrap().unwrap();
    assert_ne!(oa.suffix, ob.suffix);
    assert_ne!(oa.id, ob.id);
    // ECC-040 AC: a 31-day-old job's folder and log entries are deleted; a newer one stays.
    let folder = tmp.path().join("results/feed_old");
    let results = [seized_server::Results::from(tmp.path().join("results"))];
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("job.log"), "ok").unwrap();
    done(&c, &w, &a, true, Some(folder.display().to_string()));
    done(&c, &w, &b, true, None);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let removed = seized_server::cleanup_jobs(&data, &results, 30, now + 29 * 86_400).unwrap();
    assert_eq!(removed, 0, "29 days old: kept");
    let removed = seized_server::cleanup_jobs(&data, &results, 30, now + 31 * 86_400).unwrap();
    assert_eq!(removed, 2);
    assert!(!folder.exists());
    assert!(c.job(&a).is_err(), "its log went with it");
    assert!(c.jobs().unwrap().is_empty());
}

#[test]
fn rest_requests_status_priorities_and_removal() {
    // ECS-044 AC: submit, poll until complete; deleting a queued job removes it.
    // ECS-042 AC: the JSON under a custom alias reaches the worker. ECS-045 AC: a running
    // job reports its message, a completed one its duration. ECU-086: message and result.
    let (_tmp, _, c) = server();
    let w = worker(&c, "local", 1, vec![web_def("order.jmx", "order")]);
    let j = c
        .request_job(
            "order.jmx",
            &serde_json::json!({
                "params": {"customer": "Acme", "n": 5},
                "order": {"positions": [{"part": "A"}]},
                "json": {"ignored": true},
                "callback": {"href": "http://127.0.0.1:9/done"}
            }),
        )
        .unwrap();
    assert_eq!(j.state, JobState::Queued);
    assert_eq!(j.params.get("n").map(String::as_str), Some("5"));
    assert_eq!(j.callback.as_deref(), Some("http://127.0.0.1:9/done"));
    assert_eq!(j.link, format!("/api/v1/jobs/{}", j.id));
    let second = c.request_job("order.jmx", &serde_json::json!({})).unwrap();
    let third = c.request_job("order.jmx", &serde_json::json!({})).unwrap();
    // To the head of the queue; then removed while queued.
    assert_eq!(c.prioritise_job(&third.id).unwrap().priority, "highest");
    c.remove_job(&second.id).unwrap();
    assert!(c.job(&second.id).is_err());
    let order = c.take_job(&w).unwrap().unwrap();
    assert_eq!(order.id, third.id, "moved to the head");
    assert!(c.remove_job(&third.id).is_err(), "running: stays");
    done(&c, &w, &third.id, true, None);
    let order = c.take_job(&w).unwrap().unwrap();
    assert_eq!(order.id, j.id);
    assert_eq!(
        order.json.as_deref(),
        Some(r#"{"positions":[{"part":"A"}]}"#)
    );
    assert_eq!(
        order.params.get("customer").map(String::as_str),
        Some("Acme")
    );
    c.job_progress(
        &w,
        &j.id,
        &JobProgress {
            message: "Generating".into(),
            result: serde_json::Map::from_iter([("key".to_string(), serde_json::json!(7))]),
            downloads: vec![],
        },
    )
    .unwrap();
    let running = c.job(&j.id).unwrap();
    assert_eq!(running.state, JobState::Running);
    assert_eq!(running.message, "Generating");
    assert_eq!(running.result.get("key"), Some(&serde_json::json!(7)));
    assert_eq!(running.duration_ms, None);
    done(&c, &w, &j.id, true, None);
    assert!(c.job(&j.id).unwrap().duration_ms.is_some());
    // A definition without a web trigger is no request target without a token's org; a
    // malformed callback is refused.
    assert!(
        c.request_job(
            "order.jmx",
            &serde_json::json!({"callback": {"href": "ftp://x"}})
        )
        .is_err()
    );
}

/// A server in-process with its raw transport for the pages, form requests and downloads,
/// and the callbacks it delivers.
struct Raw {
    _tmp: tempfile::TempDir,
    data: std::path::PathBuf,
    c: Client,
    server: Arc<InProcess>,
    calls: std::sync::mpsc::Receiver<(String, Vec<u8>)>,
}

fn raw_server(mut options: seized_server::Options) -> Raw {
    let tmp = tempfile::tempdir().unwrap();
    options.results.push(tmp.path().join("results").into());
    let data = tmp.path().join("server");
    let token = seized_server::init(&data, "Acme", "a@example.com", "Ada")
        .unwrap()
        .secret;
    let (tx, rx) = std::sync::mpsc::channel();
    let tx = std::sync::Mutex::new(tx);
    let server = Arc::new(
        InProcess::with_callback(
            &data,
            options,
            Arc::new(move |href: &str, body: Vec<u8>| {
                let _ = tx.lock().unwrap().send((href.to_string(), body));
            }),
        )
        .unwrap(),
    );
    let transport: Arc<dyn Transport> = server.clone();
    Raw {
        _tmp: tmp,
        data,
        c: Client::with(transport, &token),
        server,
        calls: rx,
    }
}

impl Raw {
    fn get(&self, path: &str) -> (u16, String) {
        let (status, body) = self
            .server
            .raw("GET", path, "text/plain", Vec::new())
            .unwrap();
        (status, String::from_utf8(body).unwrap())
    }
}

#[test]
fn web_requests_forms_downloads_and_callbacks() {
    // ECS-043 AC: the sample form's 5 inputs give 5 keys (a repeated one merged with a tab).
    // ECS-046 AC: the callback receives one POST. ECS-047 AC: two marked files are listed
    // with working links.
    let r = raw_server(seized_server::Options {
        callbacks: vec![seized_server::Origin::parse("http://hooks.example").unwrap()],
        ..Default::default()
    });
    let c = &r.c;
    let w = worker(
        c,
        "local",
        1,
        vec![web_def("form.jmx", "json"), def("plain.jmx", "", None)],
    );
    let (status, page) = r
        .server
        .raw(
            "POST",
            "/jobs/request/form.jmx",
            "application/x-www-form-urlencoded",
            b"a=1&b=2&c=3&d=4&e=5&e=6".to_vec(),
        )
        .unwrap();
    let page = String::from_utf8(page).unwrap();
    assert_eq!(status, 200, "{page}");
    assert!(page.contains("queued"), "{page}");
    let order = c.take_job(&w).unwrap().unwrap();
    assert_eq!(order.params.len(), 5);
    assert_eq!(order.params.get("e").map(String::as_str), Some("5\t6"));
    // A URL request: its query parameters.
    assert_eq!(r.get("/jobs/request/form.jmx?x=1&y=2").0, 200);
    // A definition without a web service trigger is not open to token-less requests.
    assert_eq!(r.get("/jobs/request/plain.jmx").0, 404);
    // Finished with two downloads.
    let folder = r.data.parent().unwrap().join("results").join("job");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("a.pdf"), "pdf").unwrap();
    std::fs::write(folder.join("b.xml"), "<b/>").unwrap();
    c.finish_job(
        &w,
        &order.id,
        &JobFinished {
            ok: true,
            name: "form_1".into(),
            folder: Some(folder.display().to_string()),
            log: vec![],
            progress: JobProgress {
                downloads: vec!["a.pdf".into(), "b.xml".into()],
                ..Default::default()
            },
        },
    )
    .unwrap();
    let listed = c.job_downloads(&order.id).unwrap();
    assert_eq!(
        listed.iter().map(|d| d.title.as_str()).collect::<Vec<_>>(),
        ["a.pdf", "b.xml"]
    );
    assert_eq!(r.get(&listed[1].href), (200, "<b/>".to_string()));
    let (_, status) = r.get(&format!("/jobs/status/{}", order.id));
    assert!(
        status.contains("succeeded") && status.contains("a.pdf"),
        "{status}"
    );
    // The URL request's job: its query parameters.
    let url_job = c.take_job(&w).unwrap().unwrap();
    assert_eq!(
        url_job
            .params
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["x", "y"]
    );
    done(c, &w, &url_job.id, true, None);
    assert!(r.calls.try_recv().is_err(), "no callback was asked for");
    // A REST request with a callback: one POST of the finished job.
    let j = c
        .request_job(
            "form.jmx",
            &serde_json::json!({"callback": {"href": "http://hooks.example/done"}}),
        )
        .unwrap();
    assert_eq!(c.take_job(&w).unwrap().unwrap().id, j.id);
    done(c, &w, &j.id, true, None);
    let (href, body) = r.calls.try_recv().unwrap();
    assert_eq!(href, "http://hooks.example/done");
    let called: seized_core::cloud::JobInfo = serde_json::from_slice(&body).unwrap();
    assert_eq!(called.id, j.id);
    assert_eq!(called.state, JobState::Succeeded);
    assert!(r.calls.try_recv().is_err(), "one POST");
}

fn def_with(file: &str, digest: &str, error: Option<&str>) -> JobDefinitionInfo {
    JobDefinitionInfo {
        digest: digest.into(),
        error: error.map(Into::into),
        ..def(file, "", None)
    }
}

#[test]
fn unavailable_workers_lose_their_jobs_and_stopped_jobs_start_again() {
    // ECC-042 AC: a worker silent for a report and three retries shows unavailable, and its
    // job is queued again. ECC-041 AC: a stopped job starts again from its first step.
    let (_tmp, _, c) = server();
    let w1 = worker(&c, "one", 1, vec![def("feed.jmx", "", None)]);
    let a = submit(&c, "feed.jmx");
    assert_eq!(c.take_job(&w1).unwrap().unwrap().id, a);
    assert_eq!(c.workers().unwrap()[0].status, "full");
    std::thread::sleep(std::time::Duration::from_secs(
        seized_core::config_job::UNAVAILABLE_AFTER_SECS as u64 + 1,
    ));
    let w2 = worker(&c, "two", 1, vec![def("feed.jmx", "", None)]);
    let ws = c.workers().unwrap();
    let one = ws.iter().find(|w| w.alias == "one").unwrap();
    assert_eq!(one.status, "unavailable");
    assert_eq!(c.job(&a).unwrap().state, JobState::Queued, "queued again");
    assert!(
        c.job_log()
            .unwrap()
            .iter()
            .any(|l| l.severity == "warning" && l.text.contains("one is unavailable"))
    );
    // Stopped while it runs on w2: the worker learns of it, reports, and the job is queued.
    assert_eq!(c.take_job(&w2).unwrap().unwrap().id, a);
    assert!(c.job_stops(&w2).unwrap().is_empty());
    c.stop_job(&a).unwrap();
    assert_eq!(c.job_stops(&w2).unwrap(), std::slice::from_ref(&a));
    done(&c, &w2, &a, false, None);
    let j = c.job(&a).unwrap();
    assert_eq!(j.state, JobState::Queued);
    assert_eq!(j.worker, None);
    assert_eq!(c.take_job(&w2).unwrap().unwrap().id, a, "from the start");
}

#[test]
fn jobs_are_cancelled_named_while_queued_and_keep_a_note() {
    // ECC-044: a queued job goes by its file or the name its request gives, a running one by
    // its definition and time; a user's cancelling ends either for good.
    let (_tmp, _, c) = server();
    let w = worker(&c, "one", 1, vec![web_def("feed.jmx", "json")]);
    let by_file = c
        .submit_job(&NewJob {
            definition: "feed.jmx".into(),
            file: Some(r"C:\in\order 7.xml".into()),
        })
        .unwrap();
    assert_eq!(by_file.name, "order 7.xml");
    let request = |body: serde_json::Value| c.request_job("feed.jmx", &body).unwrap();
    let named = request(serde_json::json!({"params": {"queuedName": "Plant 3"}}));
    assert_eq!(named.name, "Plant 3");
    let plain = request(serde_json::json!({}));
    assert_eq!(plain.name, "feed", "the definition's without one");

    assert_eq!(c.take_job(&w).unwrap().unwrap().id, by_file.id);
    let running = c.job(&by_file.id).unwrap();
    assert!(running.name.starts_with("feed_"), "{}", running.name);
    // Stopped, it waits under its first name again.
    c.stop_job(&by_file.id).unwrap();
    done(&c, &w, &by_file.id, false, None);
    assert_eq!(c.job(&by_file.id).unwrap().name, "order 7.xml");

    assert_eq!(c.take_job(&w).unwrap().unwrap().id, by_file.id);
    c.cancel_job(&by_file.id).unwrap();
    assert_eq!(c.job_stops(&w).unwrap(), std::slice::from_ref(&by_file.id));
    done(&c, &w, &by_file.id, false, None);
    let over = c.job(&by_file.id).unwrap();
    assert_eq!(over.state, JobState::Cancelled);
    assert!(over.finished.is_some());
    // Queued, it never runs.
    let cancelled = c.cancel_job(&named.id).unwrap();
    assert_eq!(cancelled.state, JobState::Cancelled);
    assert_eq!(c.take_job(&w).unwrap().unwrap().id, plain.id);
    done(&c, &w, &plain.id, true, None);
    assert!(c.cancel_job(&plain.id).is_err(), "it is over");

    c.set_job_note(&plain.id, "for Ada").unwrap();
    assert_eq!(c.job(&plain.id).unwrap().note, "for Ada");
    assert!(c.set_job_note(&plain.id, &"x".repeat(2001)).is_err());
}

#[test]
fn a_differing_definition_names_what_the_reference_has() {
    // ECC-043: the tooltip's expected value, and the network places as links.
    let (_tmp, _, c) = server();
    let with = |model: &str, digest: &str| JobDefinitionInfo {
        details: [
            ("model", model),
            ("incoming folder", "//files/jobs/in"),
            ("priority", "high"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect(),
        ..def_with("a.jmx", digest, None)
    };
    worker(&c, "one", 1, vec![with("/srv/a.sscm", "x")]);
    worker(&c, "two", 1, vec![with("/srv/b.sscm", "y")]);
    let states = c.job_definitions().unwrap();
    assert!(states[0].expected.is_empty());
    let expected: Vec<(&str, &str)> = states[1]
        .expected
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    assert_eq!(expected, [("model", "/srv/a.sscm")]);
    let links: Vec<(&str, &str)> = states[1]
        .links
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    assert_eq!(links, [("incoming folder", "file://files/jobs/in")]);
}

#[test]
fn definitions_moves_logs_and_url_groups() {
    // ECC-043 AC: differing same-name definitions on two workers show a yellow marker; one
    // that does not read is red and logged as an error.
    let (_tmp, _, c) = server();
    let w1 = worker(
        &c,
        "one",
        1,
        vec![
            def_with("a.jmx", "x", None),
            def_with("bad.jmx", "", Some("line 2: no model")),
        ],
    );
    worker(&c, "two", 1, vec![def_with("a.jmx", "y", None)]);
    let states = c.job_definitions().unwrap();
    let marker = |alias: &str, file: &str| {
        states
            .iter()
            .find(|d| d.alias == alias && d.file == file)
            .map(|d| d.marker.clone())
            .unwrap()
    };
    assert_eq!(marker("one", "a.jmx"), "same");
    assert_eq!(marker("two", "a.jmx"), "differs");
    assert_eq!(marker("one", "bad.jmx"), "error");
    assert!(
        c.job_log()
            .unwrap()
            .iter()
            .any(|l| l.severity == "error" && l.text.contains("no model"))
    );
    // A definition that does not read takes no jobs.
    assert!(
        c.submit_job(&NewJob {
            definition: "bad.jmx".into(),
            file: None
        })
        .is_err()
    );
    // ECC-044 AC: moved to highest while another runs, it is next; the running job goes on.
    let running = submit(&c, "a.jmx");
    assert_eq!(c.take_job(&w1).unwrap().unwrap().id, running);
    let first = submit(&c, "a.jmx");
    let second = submit(&c, "a.jmx");
    let third = submit(&c, "a.jmx");
    c.move_job(&third, "highestPriority").unwrap();
    c.move_job(&second, "nextHighest").unwrap();
    c.move_job(&first, "lowest").unwrap();
    assert_eq!(c.job(&running).unwrap().state, JobState::Running);
    done(&c, &w1, &running, true, None);
    let order: Vec<String> = (0..3)
        .map(|_| {
            let j = c.take_job(&w1).unwrap().unwrap().id;
            done(&c, &w1, &j, true, None);
            j
        })
        .collect();
    assert_eq!(order, [third, second, first]);
    assert!(c.move_job(&running, "sideways").is_err());
    // ECC-046 AC: with only job creation open, administration paths are denied.
    let open = raw_server(seized_server::Options {
        exposed: seized_server::Exposed::parse("create").unwrap(),
        ..Default::default()
    });
    assert_eq!(open.get("/jobs/admin").0, 403);
    assert_eq!(open.get("/api/v1/jobs").0, 403);
    assert_eq!(open.get("/api/v1/me").0, 403);
    assert_eq!(open.get("/jobs/status/x").0, 403);
    assert_ne!(
        open.get("/jobs/request/a.jmx").0,
        403,
        "creation stays open"
    );
    assert!(seized_server::Exposed::parse("everything").is_err());
}

#[test]
fn a_custom_status_page_and_the_administration_page() {
    // ECS-049 AC: a job with a custom page shows that page in the monitor.
    let r = raw_server(seized_server::Options::default());
    let c = &r.c;
    let page = JobDefinitionInfo {
        status_page: Some("<h1>Order {{name}}: {{state}}</h1>{{message}}".into()),
        ..def("order.jmx", "", None)
    };
    let w = worker(c, "one", 1, vec![page]);
    let j = submit(c, "order.jmx");
    c.take_job(&w).unwrap();
    c.job_progress(
        &w,
        &j,
        &JobProgress {
            message: "<b>half</b>".into(),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        r.get(&format!("/jobs/status/{j}")).1,
        format!(
            "<h1>Order {}: running</h1>&lt;b&gt;half&lt;/b&gt;",
            c.job(&j).unwrap().name
        )
    );
    // ECC-041, ECC-045: the administration page with its views and severity filters.
    let (status, admin) = r.get("/jobs/admin");
    assert_eq!(status, 200);
    assert!(admin.contains("/web/jobs.js"));
    let admin = r.get("/web/jobs.js").1;
    for part in [
        "/jobs/workers",
        "/jobs/log",
        "[\"warning\", L(\"Warnings\")]",
        "\"Highest\"",
        "\"Stop\"",
    ] {
        assert!(admin.contains(part), "{part}");
    }
}

#[cfg(unix)]
#[test]
fn a_failing_job_mails_its_recipients_through_the_relay() {
    // ECS-038 AC, ECA-031 AC: with failure mails on and a relay configured, a failing job
    // mails all listed recipients with the failure template; a success mails nobody here.
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("server");
    let token = seized_server::init(&data, "Acme", "a@example.com", "Ada")
        .unwrap()
        .secret;
    let templates = tmp.path().join("templates");
    std::fs::create_dir_all(&templates).unwrap();
    std::fs::write(templates.join("failure.subject"), "FAILED {{name}}\n").unwrap();
    let options = seized_server::Options {
        mail: seized_server::JobMails::from_options(
            false,
            true,
            Some("jobs@acme.example"),
            Some(&templates),
        )
        .unwrap(),
        ..Default::default()
    };
    let server: Arc<dyn Transport> = Arc::new(InProcess::with(&data, options).unwrap());
    let c = Client::with(server, &token);
    let d = JobDefinitionInfo {
        failed_mail: vec!["ops@acme.example".into(), "lead@acme.example".into()],
        success_mail: vec!["ops@acme.example".into()],
        ..def("feed.jmx", "", None)
    };
    let w = worker(&c, "one", 1, vec![d]);
    let ok = submit(&c, "feed.jmx");
    c.take_job(&w).unwrap();
    done(&c, &w, &ok, true, None);
    let bad = submit(&c, "feed.jmx");
    c.take_job(&w).unwrap();
    done(&c, &w, &bad, false, None);
    // The relay: a script keeping each message it is handed.
    let out = tmp.path().join("relayed");
    std::fs::create_dir_all(&out).unwrap();
    let relay = tmp.path().join("relay.sh");
    std::fs::write(
        &relay,
        format!("#!/bin/sh\ncat > {}/mail-$$.eml\n", out.display()),
    )
    .unwrap();
    std::fs::set_permissions(&relay, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (sent, errors) =
        seized_server::relay_mails(&data, &[relay.display().to_string()], "x@y").unwrap();
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(sent, 1, "only the failure mails");
    let mail = std::fs::read_dir(&out)
        .unwrap()
        .map(|e| std::fs::read_to_string(e.unwrap().path()).unwrap())
        .next()
        .unwrap();
    assert!(
        mail.contains("From: x@y\r\nReply-To: jobs@acme.example\r\n"),
        "{mail}"
    );
    assert!(
        mail.contains("To: ops@acme.example, lead@acme.example\r\n"),
        "{mail}"
    );
    assert!(
        mail.contains(&format!("Subject: FAILED {bad}-name\r\n")),
        "{mail}"
    );
    // Relayed once: nothing is pending any more.
    assert_eq!(
        seized_server::relay_mails(&data, &[relay.display().to_string()], "x@y")
            .unwrap()
            .0,
        0
    );
    // A relay that fails keeps the mail pending for the next run.
    let again = submit(&c, "feed.jmx");
    c.take_job(&w).unwrap();
    done(&c, &w, &again, false, None);
    let (sent, errors) = seized_server::relay_mails(&data, &["false".into()], "x@y").unwrap();
    assert_eq!((sent, errors.len()), (0, 1));
    // Not at once: a mail nobody takes must not hold up the others.
    let relay = [relay.display().to_string()];
    assert_eq!(
        seized_server::relay_mails(&data, &relay, "x@y").unwrap().0,
        0
    );
    rusqlite::Connection::open(data.join("server.db"))
        .unwrap()
        .execute("UPDATE mail_outbox SET later = 0", [])
        .unwrap();
    let (sent, _) = seized_server::relay_mails(&data, &relay, "x@y").unwrap();
    assert_eq!(sent, 1);
}
