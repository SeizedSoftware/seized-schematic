//! What a job server's workers may make it serve and delete (ADR-0311). A worker names its
//! job's result folder, so without limits it names any folder the server process reaches.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use seized_cloud::Client;
use seized_core::cloud::{
    JobDefinitionInfo, JobFinished, JobProgress, NewAccount, Transport, WorkerRegistration,
};
use seized_core::cloud_access::Role;
use seized_server::{InProcess, Options};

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
        results: results.to_vec(),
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
        seized_server::cleanup_jobs(&self.data, &self.results, 30, now + 365 * 86_400).unwrap();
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
        assert!(e.contains("run a worker"), "{role:?}: {e}");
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
