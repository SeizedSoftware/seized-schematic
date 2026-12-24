//! What a job server's workers may make it serve and delete (ADR-0311). A worker names its
//! job's result folder, so without limits it names any folder the server process reaches. And
//! where a request may make it call (ADR-0294).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use seized_cloud::Client;
use seized_core::cloud::{
    JobDefinitionInfo, JobFinished, JobProgress, NewAccount, Transport, WorkerRegistration,
};
use seized_core::cloud_access::Role;
use seized_server::{InProcess, Options, Origin};

struct Server {
    tmp: tempfile::TempDir,
    data: PathBuf,
    results: [PathBuf; 1],
    server: Arc<InProcess>,
    admin: Client,
}

/// A server with the result folder `results`.
fn server() -> Server {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("server");
    let token = seized_server::init(&data, "Acme", "a@example.com", "Ada")
        .unwrap()
        .secret;
    let results = [tmp.path().join("results")];
    std::fs::create_dir(&results[0]).unwrap();
    let options = Options {
        results: vec![results[0].clone().into()],
        ..Default::default()
    };
    let server = Arc::new(InProcess::with(&data, options).unwrap());
    let transport: Arc<dyn Transport> = server.clone();
    Server {
        tmp,
        data,
        results,
        server,
        admin: Client::with(transport, &token),
    }
}

impl Server {
    fn client_of(&self, role: Role) -> Client {
        let account = self
            .admin
            .add_account(&NewAccount {
                email: format!("{}@example.com", role.label()),
                name: role.label().into(),
                role,
            })
            .unwrap();
        let token = self.admin.token_for(&account.id, None).unwrap().secret;
        let transport: Arc<dyn Transport> = self.server.clone();
        Client::with(transport, &token)
    }

    /// The status of a download without a token.
    fn download(&self, job: &str, n: usize) -> u16 {
        self.server
            .raw(
                "GET",
                &format!("/jobs/{job}/downloads/{n}"),
                "text/plain",
                Vec::new(),
            )
            .unwrap()
            .0
    }

    /// The clean-up as it runs a year from now.
    fn clean_up(&self) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        seized_server::cleanup_jobs(
            &self.data,
            &[self.results[0].clone().into()],
            30,
            now + 365 * 86_400,
        )
        .unwrap();
    }
}

fn registration() -> WorkerRegistration {
    WorkerRegistration {
        alias: "worker".into(),
        slots: 1,
        definitions: vec![JobDefinitionInfo {
            file: "any.jmx".into(),
            name: "any".into(),
            priority: String::new(),
            worker_mutex: None,
            global_mutex: None,
            web: true,
            json_alias: None,
            digest: String::new(),
            error: None,
            status_page: None,
            details: Default::default(),
            success_mail: Vec::new(),
            failed_mail: Vec::new(),
        }],
    }
}

/// Has `c` run a job as a worker and report `folder` and `downloads` as its results; the
/// job's id.
fn finish(c: &Client, folder: &Path, downloads: &[&str]) -> Result<String, String> {
    let worker = c.register_worker(&registration())?.id;
    c.request_job("any.jmx", &serde_json::json!({}))?;
    let job = c.take_job(&worker)?.expect("the job just queued").id;
    c.finish_job(
        &worker,
        &job,
        &JobFinished {
            ok: true,
            name: "any_1".into(),
            folder: Some(folder.display().to_string()),
            log: Vec::new(),
            progress: JobProgress {
                downloads: downloads.iter().map(|d| (*d).to_string()).collect(),
                ..Default::default()
            },
        },
    )?;
    Ok(job)
}

fn secret_folder(s: &Server) -> PathBuf {
    let private = s.tmp.path().join("private");
    std::fs::create_dir_all(&private).unwrap();
    std::fs::write(private.join("key"), "secret").unwrap();
    private
}

#[test]
fn only_an_administrators_token_runs_a_worker() {
    let s = server();
    let private = secret_folder(&s);
    for role in [Role::Guest, Role::User, Role::Designer] {
        let e = finish(&s.client_of(role), &private, &["key"]).unwrap_err();
        assert!(e.contains("no role in Job worker"), "{role:?}: {e}");
    }
    assert!(s.admin.workers().unwrap().is_empty());
}

#[test]
fn files_outside_the_result_folders_are_neither_served_nor_deleted() {
    let s = server();
    let private = secret_folder(&s);
    let key = private.join("key").display().to_string();
    let job = finish(&s.admin, &private, &["key", &key]).unwrap();
    assert_eq!(s.download(&job, 0), 404);
    assert_eq!(s.download(&job, 1), 404);
    s.clean_up();
    assert!(s.admin.job(&job).is_err(), "the job is gone");
    assert!(private.join("key").is_file(), "the folder is not");
}

#[test]
fn a_jobs_own_folder_is_served_and_cleaned_up_and_nothing_beside_it() {
    let s = server();
    let folder = s.results[0].join("any_1");
    let other = s.results[0].join("other");
    for (dir, file) in [(&folder, "list.txt"), (&other, "theirs.txt")] {
        std::fs::create_dir(dir).unwrap();
        std::fs::write(dir.join(file), "x").unwrap();
    }
    let job = finish(&s.admin, &folder, &["list.txt", "../other/theirs.txt"]).unwrap();
    assert_eq!(s.download(&job, 0), 200);
    assert_eq!(s.download(&job, 1), 404, "another job's file");
    s.clean_up();
    assert!(!folder.exists());
    assert!(other.is_dir());
}

#[test]
fn the_result_folder_itself_is_no_jobs_folder() {
    let s = server();
    std::fs::write(s.results[0].join("list.txt"), "x").unwrap();
    let job = finish(&s.admin, &s.results[0], &["list.txt"]).unwrap();
    assert_eq!(s.download(&job, 0), 404);
    s.clean_up();
    assert!(s.results[0].join("list.txt").is_file());
}

#[cfg(unix)]
#[test]
fn links_out_of_the_result_folder_are_not_followed() {
    let s = server();
    let private = secret_folder(&s);
    let folder = s.results[0].join("any_1");
    std::fs::create_dir(&folder).unwrap();
    std::os::unix::fs::symlink(private.join("key"), folder.join("key")).unwrap();
    let linked = s.results[0].join("linked");
    std::os::unix::fs::symlink(&private, &linked).unwrap();
    let job = finish(&s.admin, &folder, &["key"]).unwrap();
    assert_eq!(s.download(&job, 0), 404);
    let job = finish(&s.admin, &linked, &["key"]).unwrap();
    assert_eq!(s.download(&job, 0), 404);
    s.clean_up();
    assert!(private.join("key").is_file());
}

/// The server over `data` allowing callbacks to `allowed`, and the callbacks it delivers.
fn calling(
    data: &Path,
    token: &str,
    allowed: &[&str],
) -> (Arc<InProcess>, Client, std::sync::mpsc::Receiver<String>) {
    let (tx, calls) = std::sync::mpsc::channel();
    let tx = std::sync::Mutex::new(tx);
    let options = Options {
        callbacks: allowed.iter().map(|a| Origin::parse(a).unwrap()).collect(),
        ..Default::default()
    };
    let deliver = Arc::new(move |href: &str, _: Vec<u8>| {
        let _ = tx.lock().unwrap().send(href.to_string());
    });
    let server = Arc::new(InProcess::with_callback(data, options, deliver).unwrap());
    let transport: Arc<dyn Transport> = server.clone();
    let client = Client::with(transport, token);
    (server, client, calls)
}

fn run_queued(c: &Client) {
    let worker = c.register_worker(&registration()).unwrap().id;
    while let Some(job) = c.take_job(&worker).unwrap() {
        let finished = JobFinished {
            ok: true,
            name: "any_1".into(),
            folder: None,
            log: Vec::new(),
            progress: JobProgress::default(),
        };
        c.finish_job(&worker, &job.id, &finished).unwrap();
    }
}

#[test]
fn a_request_cannot_choose_where_the_server_calls() {
    let tmp = tempfile::tempdir().unwrap();
    let token = seized_server::init(tmp.path(), "Acme", "a@example.com", "Ada")
        .unwrap()
        .secret;
    // Cloud metadata, the server's own computer, its network, and a host that only begins
    // like the allowed one.
    let hrefs = [
        "http://169.254.169.254/latest/meta-data/",
        "http://127.0.0.1:8650/",
        "http://10.0.0.1/",
        "https://erp.example.com@10.0.0.1/",
    ];
    for allowed in [&[][..], &["https://erp.example.com"]] {
        let (server, c, calls) = calling(tmp.path(), &token, allowed);
        c.register_worker(&registration()).unwrap();
        for href in hrefs {
            for key in ["callback", "portalCallback"] {
                let body = serde_json::json!({key: {"href": href}});
                // With a token, and without one: the definition has a web service trigger.
                let refused = c.request_job("any.jmx", &body).is_err();
                let (status, _) = server
                    .raw(
                        "POST",
                        "/jobs/request/any.jmx",
                        "application/json",
                        body.to_string().into_bytes(),
                    )
                    .unwrap();
                assert!(refused && status == 403, "{href}: {refused} {status}");
            }
        }
        run_queued(&c);
        assert_eq!(calls.try_iter().collect::<Vec<_>>(), [""; 0]);
    }
}

#[test]
fn a_callback_no_longer_allowed_is_not_sent() {
    let tmp = tempfile::tempdir().unwrap();
    let token = seized_server::init(tmp.path(), "Acme", "a@example.com", "Ada")
        .unwrap()
        .secret;
    let href = "https://erp.example.com/done";
    let body = serde_json::json!({"callback": {"href": href}});
    let queue = || {
        let (_, c, calls) = calling(tmp.path(), &token, &["https://erp.example.com"]);
        c.register_worker(&registration()).unwrap();
        c.request_job("any.jmx", &body).unwrap();
        (c, calls)
    };
    let (c, calls) = queue();
    run_queued(&c);
    assert_eq!(calls.try_iter().collect::<Vec<_>>(), [href]);
    queue();
    let (_, c, calls) = calling(tmp.path(), &token, &[]);
    run_queued(&c);
    assert_eq!(calls.try_iter().collect::<Vec<_>>(), [""; 0]);
}

#[test]
fn several_organizations_name_their_own_result_folders() {
    let s = server();
    let folder = s.results[0].join("any_1");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("list.txt"), "Acme's").unwrap();
    let company = |name: &str| {
        let provide = seized_server::CompanyCommand::Provide {
            customer: name.into(),
        };
        seized_server::company_command(&s.data, name, &provide).unwrap();
    };
    company("Globex");
    // Whose a folder is that names nobody is not known any more.
    let job = finish(&s.admin, &folder, &["list.txt"]).unwrap();
    assert_eq!(s.download(&job, 0), 404);
    s.clean_up();
    assert!(folder.join("list.txt").is_file());
    let me = s.admin.me().unwrap().account.id;
    let token = s.admin.token_for(&me, None).unwrap().secret;
    let served = |results: &str| {
        let results = format!("{results}={}", s.results[0].display());
        let options = Options {
            results: vec![seized_server::Results::parse(&results)],
            ..Default::default()
        };
        let named = Arc::new(InProcess::with(&s.data, options).unwrap());
        let job = finish(&Client::with(named.clone(), &token), &folder, &["list.txt"]).unwrap();
        let path = format!("/jobs/{job}/downloads/0");
        named.get(&path, &[]).unwrap().0
    };
    assert_eq!(served("Acme"), 200);
    assert_eq!(served("Globex"), 404, "another organization's");
}

/// The address may hold a key of the program that waits for the result.
#[test]
fn a_guest_does_not_see_where_a_result_goes() {
    let tmp = tempfile::tempdir().unwrap();
    let token = seized_server::init(tmp.path(), "Acme", "a@example.com", "Ada")
        .unwrap()
        .secret;
    let (server, admin, _) = calling(tmp.path(), &token, &["https://erp.example.com"]);
    admin.register_worker(&registration()).unwrap();
    let href = "https://erp.example.com/done?key=1";
    let body = serde_json::json!({"callback": {"href": href}});
    let job = admin.request_job("any.jmx", &body).unwrap().id;
    for (role, seen) in [(Role::Guest, None), (Role::User, Some(href))] {
        let account = admin
            .add_account(&NewAccount {
                email: format!("{}@example.com", role.label()),
                name: role.label().into(),
                role,
            })
            .unwrap();
        let token = admin.token_for(&account.id, None).unwrap().secret;
        let c = Client::with(server.clone(), &token);
        assert_eq!(c.job(&job).unwrap().callback.as_deref(), seen);
        assert_eq!(c.jobs().unwrap()[0].callback.as_deref(), seen);
    }
}

#[test]
fn one_client_does_not_fill_the_queue_without_a_sign_in() {
    let s = server();
    s.admin.register_worker(&registration()).unwrap();
    let ask = |address: &str| {
        s.server
            .browse(
                "GET",
                "/jobs/request/any.jmx?a=1",
                &[("x-forwarded-for", address)],
                Vec::new(),
            )
            .unwrap()
            .status
    };
    for _ in 0..300 {
        assert_eq!(ask("192.0.2.1"), 200);
    }
    assert_eq!(ask("192.0.2.1"), 429);
    assert_eq!(ask("192.0.2.2"), 200);
}
