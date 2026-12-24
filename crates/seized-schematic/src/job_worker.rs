//! A job server's worker (T11.54, T11.56, ADR-0199; spec ECC-038, ECC-041, ECC-043,
//! ECA-011, ECA-012, ECA-030, ECA-063, ECT-036, ECT-037): it registers with the server and
//! the definitions of its definitions folder (unreadable ones with their errors), reports
//! every second while it runs, takes a job whenever the server gives it one, runs it on a
//! headless [`Engine`] of its own (one thread per running job), stops a job the server asks
//! it to stop at its next safe point, submits the jobs its definitions' file triggers start,
//! and reports each job finished. It connects out to the server, so it needs no listening
//! port, and it runs in a process of its own or beside the server in one.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use seized_cloud::Client;
use seized_core::cloud::{
    JobDefinitionInfo, JobFinished, JobOrder, JobProgress, NewJob, WorkerRegistration,
};
use seized_core::config_job::{self as cj, Priority};
use sha2::{Digest, Sha256};

use crate::config_jobs::{JobIdentity, JobStart, JobUpdate, ServerFolders};
use crate::engine::Engine;

/// How a worker is set up (ECA-030, ECA-063).
#[derive(Debug, Clone)]
pub struct WorkerOptions {
    /// The name the server lists the worker under; registering again under it updates it.
    pub alias: String,
    /// Jobs run at once: 1 to 99.
    pub slots: u32,
    /// The job definitions folder.
    pub definitions: PathBuf,
    /// Where jobs without a trigger of their own are filed.
    pub folders: ServerFolders,
    /// The configuration folder of the slots' engines; none for the user's.
    pub config: Option<PathBuf>,
    /// How long the worker waits between reports.
    pub poll: Duration,
    /// The base of the definitions' relative folders, models and status pages (ECA-030);
    /// none: each definition's own folder.
    pub repository: Option<PathBuf>,
}

impl WorkerOptions {
    /// The folder `definition`'s relative paths are resolved against.
    fn base(&self, definition: &Path) -> PathBuf {
        self.repository
            .clone()
            .unwrap_or_else(|| definition.parent().unwrap_or(Path::new(".")).to_path_buf())
    }
}

fn resolve(base: &Path, p: &str) -> PathBuf {
    let p = Path::new(p);
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        base.join(p)
    }
}

/// The job definition files of folder `dir`, by name.
fn definition_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|r| {
            r.filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("jmx")))
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    files
}

/// The definitions in the definitions folder as the worker reports them (ECC-038, ECC-043,
/// ECT-036), by file name: each with a digest of its content, the details its expanded view
/// shows and its status page's HTML; one that does not read with its error.
pub fn read_definitions(o: &WorkerOptions) -> Vec<JobDefinitionInfo> {
    definition_files(&o.definitions)
        .into_iter()
        .map(|f| {
            let file = f
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let digest: String = std::fs::read(&f)
                .map(|b| {
                    Sha256::digest(&b)
                        .iter()
                        .map(|x| format!("{x:02x}"))
                        .collect()
                })
                .unwrap_or_default();
            let unreadable = |error: String| JobDefinitionInfo {
                file: file.clone(),
                name: file.clone(),
                priority: Priority::Normal.key().to_string(),
                worker_mutex: None,
                global_mutex: None,
                web: false,
                json_alias: None,
                digest: digest.clone(),
                error: Some(error),
                status_page: None,
                details: BTreeMap::new(),
                success_mail: Vec::new(),
                failed_mail: Vec::new(),
            };
            let j = match seized_io::job_definition::parse_file(&f) {
                Ok(j) => j,
                Err(e) => return unreadable(e),
            };
            let base = o.base(&f);
            let mut details = BTreeMap::new();
            // What a definition says besides its places, so that two that differ show where.
            for (k, v) in [
                ("name", Some(j.name.clone())),
                ("priority", j.priority.clone()),
                ("worker mutex", j.worker_mutex.clone()),
                ("global mutex", j.global_mutex.clone()),
                (
                    "file filter",
                    j.file_trigger.as_ref().map(|t| t.filter.clone()),
                ),
                (
                    "actions",
                    Some(
                        j.actions
                            .iter()
                            .map(|a| format!("{}({})", a.name, a.arguments))
                            .collect::<Vec<_>>()
                            .join("\n"),
                    ),
                ),
            ] {
                if let Some(v) = v.filter(|v| !v.is_empty()) {
                    details.insert(k.to_string(), v);
                }
            }
            let mut put = |k: &str, v: &str| {
                // A formula names its file when the job runs.
                let shown = if v.starts_with('=') {
                    v.to_string()
                } else {
                    resolve(&base, v).display().to_string()
                };
                details.insert(k.to_string(), shown);
            };
            put("model", &j.model);
            if let Some(t) = &j.file_trigger {
                put("incoming folder", &t.incoming);
                if let Some(x) = &t.output {
                    put("output folder", x);
                }
                if let Some(x) = &t.failed {
                    put("failed folder", x);
                }
            }
            if let Some(w) = &j.web_trigger {
                if let Some(x) = &w.output {
                    put("output folder", x);
                }
                if let Some(x) = &w.failed {
                    put("failed folder", x);
                }
            }
            // ECS-049: the status page lies in the repository folder and must read.
            let status_page = match &j.status_page {
                None => None,
                Some(p) => {
                    let path = resolve(&base, p);
                    put("status page", p);
                    match std::fs::read_to_string(&path) {
                        Ok(html) => Some(html),
                        Err(e) => return unreadable(format!("{}: {e}", path.display())),
                    }
                }
            };
            JobDefinitionInfo {
                file,
                name: j.name,
                priority: Priority::of(j.priority.as_deref()).key().to_string(),
                web: j.web_trigger.is_some(),
                json_alias: j.web_trigger.map(|w| w.json_alias),
                worker_mutex: j.worker_mutex,
                global_mutex: j.global_mutex,
                digest,
                error: None,
                status_page,
                details,
                success_mail: j.success_mail,
                failed_mail: j.failed_mail,
            }
        })
        .collect()
}

/// Registers with the server; the worker's id.
fn register(client: &Client, o: &WorkerOptions) -> Result<String, String> {
    client
        .register_worker(&WorkerRegistration {
            alias: o.alias.clone(),
            slots: o.slots.clamp(1, 99),
            definitions: read_definitions(o),
        })
        .map(|w| w.id)
}

/// A run's update as the server takes it.
fn progress(u: &JobUpdate) -> JobProgress {
    JobProgress {
        message: u.message.clone(),
        result: u.result.clone(),
        downloads: u.downloads.clone(),
    }
}

/// Runs `order` on a new engine and reports it to the server; `stop` stops it between two
/// actions.
fn run_order(
    client: &Client,
    worker: &str,
    o: &WorkerOptions,
    order: &JobOrder,
    stop: Arc<AtomicBool>,
) {
    let identity = JobIdentity {
        id: order.id.clone(),
        suffix: order.suffix.clone(),
    };
    let definition = o.definitions.join(&order.definition);
    let engine = match &o.config {
        Some(dir) => Ok(Engine::init_in(dir)),
        None => Engine::init(""),
    };
    let file = order.file.as_deref().map(Path::new);
    let allowed = file.map_or(Ok(()), |f| may_start(o, &definition, f));
    let report = allowed.and(engine).and_then(|mut e| {
        e.run_server_job(
            &definition,
            file,
            &o.folders,
            JobStart {
                identity: Some(identity),
                params: order.params.clone(),
                json: order.json.clone(),
                // ECU-086: what the job's commands set reaches the server at once.
                on_update: Some(Box::new({
                    let (c, w, id) = (client.clone(), worker.to_string(), order.id.clone());
                    move |u: &JobUpdate| {
                        let _ = c.job_progress(&w, &id, &progress(u));
                    }
                })),
                stop: Some(stop),
                repository: o.repository.clone(),
            },
        )
    });
    let finished = match report {
        Ok(r) => JobFinished {
            ok: r.ok,
            name: r.name,
            folder: r.folder.map(|f| f.display().to_string()),
            log: r.log,
            progress: progress(&r.update),
        },
        Err(e) => JobFinished {
            ok: false,
            name: format!("{}{}", order.definition, order.suffix),
            folder: None,
            log: vec![e],
            progress: JobProgress::default(),
        },
    };
    // A report that does not arrive leaves the job running in the server's list until the
    // worker counts as unavailable; the server then queues the job again.
    let _ = client.finish_job(worker, &order.id, &finished);
}

/// Refuses file `f` as what started a job of `definition`, unless the definition's file trigger
/// waits for it: whoever may start jobs names the file, and the job files it with its results
/// or deletes it.
fn may_start(o: &WorkerOptions, definition: &Path, f: &Path) -> Result<(), String> {
    let refused = || format!("{}: no file this job waits for", f.display());
    let job = seized_io::job_definition::parse_file(definition)?;
    let t = job.file_trigger.ok_or_else(refused)?;
    let incoming = resolve(&o.base(definition), &t.incoming).canonicalize();
    let folder = f.parent().and_then(|p| p.canonicalize().ok());
    let name = f.file_name().ok_or_else(refused)?.to_string_lossy();
    if incoming.is_ok_and(|i| Some(i) == folder) && cj::matches_filter(&t.filter, &name) {
        Ok(())
    } else {
        Err(refused())
    }
}

/// The files that started a job and are still waiting in their incoming folder.
type Submitted = HashSet<PathBuf>;

/// Submits a job for each ready file of the incoming folders of the definitions with a
/// file trigger (ECT-037), oldest first; a file stays submitted until its job has moved it.
fn scan_incoming(client: &Client, o: &WorkerOptions, submitted: &mut Submitted) {
    submitted.retain(|p| p.exists());
    for d in definition_files(&o.definitions) {
        let Ok(job) = seized_io::job_definition::parse_file(&d) else {
            continue;
        };
        let Some(t) = job.file_trigger else {
            continue;
        };
        let incoming = resolve(&o.base(&d), &t.incoming);
        let files: Vec<(PathBuf, std::time::SystemTime)> = std::fs::read_dir(&incoming)
            .map(|r| {
                r.filter_map(Result::ok)
                    .map(|e| e.path())
                    .filter(|p| {
                        p.file_name()
                            .is_some_and(|n| cj::matches_filter(&t.filter, &n.to_string_lossy()))
                            && crate::config_jobs::ready(p)
                            && !submitted.contains(p)
                    })
                    .filter_map(|p| {
                        let m = std::fs::metadata(&p).and_then(|m| m.modified()).ok()?;
                        Some((p, m))
                    })
                    .collect()
            })
            .unwrap_or_default();
        for f in cj::arrival_order(files) {
            let new = NewJob {
                definition: d
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                file: Some(f.display().to_string()),
            };
            if client.submit_job(&new).is_ok() {
                submitted.insert(f);
            }
        }
    }
}

/// Runs the worker until `stop` is set (ECA-011): registers, then every `poll` reports to the
/// server (which counts it unavailable when it falls silent, ECC-042), takes the jobs the
/// server gives it, stops the ones the server asks it to stop, and submits the jobs its file
/// triggers start. Registration is repeated every minute, so changed definitions are reported
/// and a restarted server learns of the worker again. Running jobs are finished before it
/// returns.
pub fn run(client: Client, options: WorkerOptions, stop: Arc<AtomicBool>) -> Result<(), String> {
    run_counting(client, options, stop, Arc::default())
}

/// [`run`], keeping `busy` at the number of jobs it runs.
fn run_counting(
    client: Client,
    options: WorkerOptions,
    stop: Arc<AtomicBool>,
    busy: Arc<AtomicUsize>,
) -> Result<(), String> {
    let options = Arc::new(options);
    let mut id = register(&client, &options)?;
    let mut running: Vec<(String, Arc<AtomicBool>, JoinHandle<()>)> = Vec::new();
    let mut submitted = Submitted::new();
    let mut since_register = Duration::ZERO;
    while !stop.load(Ordering::Relaxed) {
        running.retain(|(_, _, h)| !h.is_finished());
        busy.store(running.len(), Ordering::Relaxed);
        scan_incoming(&client, &options, &mut submitted);
        // ECC-041: the jobs to stop at their next safe point.
        if let Ok(ids) = client.job_stops(&id) {
            let ids: HashSet<String> = ids.into_iter().collect();
            for (job, flag, _) in &running {
                if ids.contains(job) {
                    flag.store(true, Ordering::Relaxed);
                }
            }
        }
        // Asked every round, busy or not: the request is the worker's sign of life.
        let mut took = false;
        match client.take_job(&id) {
            Ok(Some(order)) => {
                took = true;
                let flag = Arc::new(AtomicBool::new(false));
                let (c, o, w, f) = (
                    client.clone(),
                    Arc::clone(&options),
                    id.clone(),
                    Arc::clone(&flag),
                );
                let job = order.id.clone();
                running.push((
                    job,
                    flag,
                    std::thread::spawn(move || run_order(&c, &w, &o, &order, f)),
                ));
            }
            Ok(None) => {}
            // The server is away or forgot the worker: register again when it answers.
            Err(_) => {
                if let Ok(new) = register(&client, &options) {
                    id = new;
                }
            }
        }
        if !took {
            std::thread::sleep(options.poll);
            since_register += options.poll;
        }
        if since_register >= Duration::from_secs(60) {
            since_register = Duration::ZERO;
            if let Ok(new) = register(&client, &options) {
                id = new;
            }
        }
    }
    for (_, _, h) in running {
        let _ = h.join();
    }
    Ok(())
}

/// A worker running on a thread of its own (the joint process, ECA-012, and tests): stopped
/// when dropped, after its running jobs finish.
pub struct Background {
    stop: Arc<AtomicBool>,
    busy: Arc<AtomicUsize>,
    thread: Option<JoinHandle<Result<(), String>>>,
}

impl Background {
    pub fn start(client: Client, options: WorkerOptions) -> Background {
        let stop = Arc::new(AtomicBool::new(false));
        let busy = Arc::new(AtomicUsize::new(0));
        let (s, b) = (Arc::clone(&stop), Arc::clone(&busy));
        Background {
            stop,
            busy,
            thread: Some(std::thread::spawn(move || {
                run_counting(client, options, s, b)
            })),
        }
    }

    /// How many jobs it runs now.
    pub fn busy(&self) -> usize {
        self.busy.load(Ordering::Relaxed)
    }

    /// Stops the worker; what its loop ended with.
    pub fn stop(mut self) -> Result<(), String> {
        self.halt()
    }

    fn halt(&mut self) -> Result<(), String> {
        self.stop.store(true, Ordering::Relaxed);
        match self.thread.take() {
            Some(t) => t
                .join()
                .map_err(|_| "the worker stopped unexpectedly".to_string())?,
            None => Ok(()),
        }
    }
}

impl Drop for Background {
    fn drop(&mut self) {
        let _ = self.halt();
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::config_jobs::tests::{model_file, value};
    use seized_core::cloud::{JobInfo, JobState, NewJob, Transport};
    use seized_core::config_component::Datum;

    const HEADER: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n";

    struct Setup {
        tmp: tempfile::TempDir,
        client: Client,
        jobs: PathBuf,
    }

    /// A job server in-process, a definitions folder with the model `m.sscm` and the
    /// definition `update.jmx`, whose actions include the fragment `parts/three.xml`.
    fn setup() -> Setup {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("server");
        let token = seized_server::init(&data, "Acme", "a@example.com", "Ada")
            .unwrap()
            .secret;
        let server: Arc<dyn Transport> = Arc::new(seized_server::InProcess::new(&data).unwrap());
        let jobs = tmp.path().join("jobs");
        std::fs::create_dir_all(jobs.join("parts")).unwrap();
        model_file(&jobs.join("m.sscm"));
        std::fs::write(
            jobs.join("parts/three.xml"),
            "<actions>
  <action name=\"config.set_value\" arguments=\"'P.M1', 'A', '1'\"/>
  <action name=\"config.set_value\" arguments=\"'P.M1', 'B', '2'\"/>
  <action name=\"config.set_value\" arguments=\"'P.M1', 'A', '3'\"/>
</actions>",
        )
        .unwrap();
        std::fs::write(
            jobs.join("update.jmx"),
            format!(
                "{HEADER}<jobdefinition name=\"Update\" model=\"m.sscm\" xmlns:xi=\"http://www.w3.org/2001/XInclude\">
  <actions>
    <action name=\"config.set_value\" arguments=\"'P.M1', 'A', '9'\"/>
    <xi:include href=\"parts/three.xml\"/>
    <action name=\"config.save\" arguments=\"\"/>
  </actions>
</jobdefinition>"
            ),
        )
        .unwrap();
        Setup {
            client: Client::with(server, &token),
            jobs,
            tmp,
        }
    }

    fn options(s: &Setup) -> WorkerOptions {
        WorkerOptions {
            alias: "local".into(),
            slots: 2,
            definitions: s.jobs.clone(),
            folders: ServerFolders {
                success: s.tmp.path().join("success"),
                failed: s.tmp.path().join("failed"),
            },
            config: Some(s.tmp.path().join("config")),
            poll: Duration::from_millis(50),
            repository: None,
        }
    }

    fn submit(c: &Client) -> String {
        c.submit_job(&NewJob {
            definition: "update.jmx".into(),
            file: None,
        })
        .unwrap()
        .id
    }

    /// Job `id` once finished (within a minute).
    pub(crate) fn finished(c: &Client, id: &str) -> JobInfo {
        for _ in 0..1200 {
            let j = c.job(id).unwrap();
            if matches!(j.state, JobState::Succeeded | JobState::Failed) {
                return j;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("job {id} did not finish: {:?}", c.job(id));
    }

    #[test]
    fn an_autostarted_worker_takes_queued_jobs_with_their_fragments() {
        // ECA-012 AC: a started worker processes a queued job without user action.
        // ECS-034 AC: the fragment's actions run in place, in order. ECS-036: the job's name.
        let s = setup();
        let defs = read_definitions(&options(&s));
        assert_eq!(defs.len(), 1);
        assert_eq!(defs[0].error, None);
        let id = {
            // Registered first, so the server knows the definition when the job comes.
            let worker = Background::start(s.client.clone(), options(&s));
            while s.client.workers().unwrap().is_empty() {
                std::thread::sleep(Duration::from_millis(20));
            }
            let id = submit(&s.client);
            let j = finished(&s.client, &id);
            assert_eq!(j.state, JobState::Succeeded, "{:?}", j.log);
            worker.stop().unwrap();
            id
        };
        let j = s.client.job(&id).unwrap();
        assert!(j.name.starts_with("Update_"), "{}", j.name);
        let folder = PathBuf::from(j.folder.unwrap());
        assert_eq!(folder, s.tmp.path().join("success").join(&j.name));
        assert!(folder.join("update.jmx").is_file());
        // 9, then the fragment's 1, 2 and 3 in place, then the save.
        let model = s.jobs.join("m.sscm");
        assert_eq!(value(&model, "A"), Datum::Int(3));
        assert_eq!(value(&model, "B"), Datum::Int(2));
    }

    #[test]
    fn a_job_takes_no_file_its_trigger_does_not_wait_for() {
        let s = setup();
        let trigger = |name: &str, output: &str| {
            std::fs::write(
                s.jobs.join(name),
                format!(
                    "{HEADER}<jobdefinition name=\"Feed\" model=\"m.sscm\">
  <fileTrigger><incomingFolder value=\"in\"/>{output}<filter value=\"*.txt\"/></fileTrigger>
  <actions><action name=\"config.save\" arguments=\"\"/></actions>
</jobdefinition>"
                ),
            )
            .unwrap();
        };
        trigger("deletes.jmx", "");
        trigger("files.jmx", "<outputFolder value=\"out\"/>");
        let incoming = s.jobs.join("in");
        std::fs::create_dir(&incoming).unwrap();
        let other = s.tmp.path().join("other");
        std::fs::create_dir(&other).unwrap();
        let file = |p: PathBuf| {
            std::fs::write(&p, "x").unwrap();
            p
        };
        let elsewhere = [
            file(other.join("a.txt")),
            incoming.join("../../other/a.txt"),
            // In the folder, but not what the trigger looks for.
            file(incoming.join("a.key")),
        ];
        let worker = register(&s.client, &options(&s)).unwrap();
        let run = |definition: &str, f: &Path| {
            let new = NewJob {
                definition: definition.into(),
                file: Some(f.display().to_string()),
            };
            let id = s.client.submit_job(&new).unwrap().id;
            let order = s.client.take_job(&worker).unwrap().unwrap();
            run_order(&s.client, &worker, &options(&s), &order, Arc::default());
            s.client.job(&id).unwrap()
        };
        for definition in ["update.jmx", "deletes.jmx", "files.jmx"] {
            for f in &elsewhere {
                let j = run(definition, f);
                assert_eq!(j.state, JobState::Failed, "{definition} {}", f.display());
                assert!(f.is_file(), "{definition} {}", f.display());
                assert!(
                    j.log[0].contains("no file this job waits for"),
                    "{:?}",
                    j.log
                );
            }
        }
        for definition in ["deletes.jmx", "files.jmx"] {
            let f = file(incoming.join("b.txt"));
            let j = run(definition, &f);
            assert_eq!(j.state, JobState::Succeeded, "{:?}", j.log);
            assert!(!f.exists());
        }
    }

    /// A model with class L.Motor (the OrderedMap parameter Order) and instance P.M1, and
    /// the model variable naming Order as the parameter a job's JSON goes into (ECA-034).
    fn order_model(path: &Path) {
        use seized_core::config_component as cc;
        use seized_core::config_model::{self as cm, AssemblyKind};
        use seized_store::config_model_store::ModelDb;
        let mut m = ModelDb::create(path).unwrap();
        let commit = |m: &mut ModelDb, cs| m.session.commit("t", cs).unwrap();
        let (l, cs) =
            cm::add_assembly(&m.session.doc, AssemblyKind::Library, "L", &["Base".into()]).unwrap();
        commit(&mut m, cs);
        let (motor, c) = cc::add_class(&m.session.doc, l, "Motor", cc::MECHATRONIC, &[]).unwrap();
        commit(&mut m, vec![c]);
        let mut cs = cc::set_levels(motor, &[], true);
        cs.push(
            cc::add_parameter(&m.session.doc, motor, "Order", "OrderedMap", "", "")
                .unwrap()
                .1,
        );
        let root = cm::root(&m.session.doc).unwrap().id;
        cs.push(seized_core::command::Change::set(
            root,
            seized_core::config_job::JSON_PARAMETER_KEY,
            seized_core::value::Value::Text("Order".into()),
        ));
        commit(&mut m, cs);
        let (p, cs) =
            cm::add_assembly(&m.session.doc, AssemblyKind::Project, "P", &["L".into()]).unwrap();
        commit(&mut m, cs);
        let root = cm::mechatronic_root_of(&m.session.doc, p).unwrap();
        let (_, cs) = cc::instantiate(&m.session.doc, root, "L.Motor", "M1", None).unwrap();
        commit(&mut m, cs);
        m.save().unwrap();
    }

    #[test]
    fn a_web_request_writes_json_and_returns_documents() {
        // ECC-021 AC: a request to the job server returns generated documents without the UI.
        // ECU-081 AC, ECA-034 AC: the posted JSON lands in the map parameter the model
        // variable names, and each order position gives its part name. ECU-086 AC: the
        // status returns the message and the key. ECS-042: the JSON under its alias.
        let s = setup();
        order_model(&s.jobs.join("order.sscm"));
        let model = s.jobs.join("order.sscm");
        std::fs::write(
            s.jobs.join("order.jmx"),
            format!(
                "{HEADER}<jobdefinition name=\"Order\" model=\"order.sscm\">
  <webServiceTrigger><jsonAlias value=\"order\"/><outputFolder value=\"out\"/><port value=\"8686\"/></webServiceTrigger>
  <actions>
    <action name=\"jobserver.set_progress_message\" arguments=\"'Writing ' + trigger.params.customer\"/>
    <action name=\"config.write_json\" arguments=\"trigger.order\"/>
    <action name=\"jobserver.put_result\" arguments=\"'customer', trigger.params.customer\"/>
    <action name=\"config.save\" arguments=\"\"/>
    <action name=\"jobserver.mark_file_for_download\" arguments=\"{}\"/>
  </actions>
</jobdefinition>",
                crate::actions::tests::path_literal(&model)
            ),
        )
        .unwrap();
        let worker = Background::start(s.client.clone(), options(&s));
        while s.client.workers().unwrap().is_empty() {
            std::thread::sleep(Duration::from_millis(20));
        }
        let j = s
            .client
            .request_job(
                "order.jmx",
                &serde_json::json!({
                    "params": {"customer": "Acme"},
                    "order": {"positions": [{"part": "Motor 3kW"}, {"part": "Contactor"}]}
                }),
            )
            .unwrap();
        let j = finished(&s.client, &j.id);
        drop(worker);
        assert_eq!(j.state, JobState::Succeeded, "{:?}", j.log);
        assert_eq!(j.message, "Writing Acme");
        assert_eq!(j.result.get("customer"), Some(&serde_json::json!("Acme")));
        assert_eq!(
            j.downloads
                .iter()
                .map(|d| d.title.as_str())
                .collect::<Vec<_>>(),
            ["order.sscm"]
        );
        let folder = PathBuf::from(j.folder.unwrap());
        assert!(folder.starts_with(s.jobs.join("out")));
        assert!(
            folder.join("order.sscm").is_file(),
            "the document is in the job's folder"
        );
        // The JSON in the saved model, read through formulas.
        let m = seized_store::config_model_store::ModelDb::open(&model, true).unwrap();
        let m1 = seized_core::config_action::named(&m.session.doc, "P.M1")
            .unwrap()
            .id;
        let parts = seized_core::config_formula::evaluate(
            &m.session.doc,
            m1,
            "=$Order.value('positions').collect(p | p.value('part'))",
        );
        assert_eq!(
            parts,
            Ok(Datum::List(vec![
                Datum::Str("Motor 3kW".into()),
                Datum::Str("Contactor".into())
            ]))
        );
    }

    #[test]
    fn scenario_a_web_request_sets_the_feeders_map_parameter() {
        // ECT-038 AC (T11.63), the tutorial's fifth job test: a web request's five key-value
        // pairs (a URL query reaches the job as trigger.params, seized-server's tests show the
        // query) end up as the entries of the station's Map parameter.
        let s = setup();
        let model = s.jobs.join("feeder.sscm");
        order_model(&model);
        std::fs::write(
            s.jobs.join("feeder.jmx"),
            format!(
                "{HEADER}<jobdefinition name=\"Feeder\" model=\"feeder.sscm\">
  <webServiceTrigger><outputFolder value=\"out\"/><port value=\"8686\"/></webServiceTrigger>
  <actions>
    <action name=\"config.write_json\" arguments=\"trigger.params\"/>
    <action name=\"config.save\" arguments=\"\"/>
  </actions>
</jobdefinition>"
            ),
        )
        .unwrap();
        let worker = Background::start(s.client.clone(), options(&s));
        while s.client.workers().unwrap().is_empty() {
            std::thread::sleep(Duration::from_millis(20));
        }
        let pairs = [
            ("EAN", "4006381333931"),
            ("Weight", "12.5"),
            ("MaxSpeed", "0.8"),
            ("MaxFunctiongroups", "5"),
            ("Option", "Inspection"),
        ];
        let params: serde_json::Map<String, serde_json::Value> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), serde_json::json!(v)))
            .collect();
        let j = s
            .client
            .request_job("feeder.jmx", &serde_json::json!({ "params": params }))
            .unwrap();
        let j = finished(&s.client, &j.id);
        drop(worker);
        assert_eq!(j.state, JobState::Succeeded, "{:?}", j.log);
        let m = seized_store::config_model_store::ModelDb::open(&model, true).unwrap();
        let m1 = seized_core::config_action::named(&m.session.doc, "P.M1")
            .unwrap()
            .id;
        for (k, v) in pairs {
            let got = seized_core::config_formula::evaluate(
                &m.session.doc,
                m1,
                &format!("=$Order.value('{k}')"),
            );
            assert_eq!(got, Ok(Datum::Str(v.into())), "{k}");
        }
    }

    #[test]
    fn a_dropped_file_gives_a_green_job_and_malformed_definitions_are_reported() {
        // ECT-035, ECT-036 AC: the worker lists its definitions, a malformed one with its
        // error. ECT-037 AC: a file dropped into the incoming folder gives a green job and an
        // exported file. ECS-049: the status page is read from the repository folder.
        let s = setup();
        std::fs::write(s.jobs.join("broken.jmx"), "<jobdefinition").unwrap();
        let repo = s.tmp.path().join("repo");
        std::fs::create_dir_all(repo.join("in")).unwrap();
        std::fs::write(repo.join("page.html"), "<p>{{state}}</p>").unwrap();
        model_file(&repo.join("m.sscm"));
        std::fs::write(
            s.jobs.join("drop.jmx"),
            format!(
                "{HEADER}<jobdefinition name=\"Drop\" model=\"m.sscm\">
  <fileTrigger><incomingFolder value=\"in\"/><outputFolder value=\"out\"/><filter value=\"*.txt\"/></fileTrigger>
  <custom><statusPage value=\"page.html\"/></custom>
  <actions>
    <action name=\"config.set_value\" arguments=\"'P.M1', 'A', trigger.fullFileName.size\"/>
    <action name=\"config.save\" arguments=\"\"/>
    <action name=\"config.zip\" arguments=\"'', {}, trigger.outputFolder + 'export'\"/>
  </actions>
</jobdefinition>",
                crate::actions::tests::path_literal(&repo.join("m.sscm"))
            ),
        )
        .unwrap();
        let options = WorkerOptions {
            repository: Some(repo.clone()),
            ..options(&s)
        };
        let defs = read_definitions(&options);
        let broken = defs.iter().find(|d| d.file == "broken.jmx").unwrap();
        assert!(broken.error.is_some(), "{broken:?}");
        let dropped = defs.iter().find(|d| d.file == "drop.jmx").unwrap();
        assert_eq!(dropped.error, None);
        assert_eq!(dropped.status_page.as_deref(), Some("<p>{{state}}</p>"));
        assert_eq!(
            dropped.details.get("incoming folder").map(String::as_str),
            Some(repo.join("in").display().to_string().as_str())
        );
        let worker = Background::start(s.client.clone(), options);
        std::fs::write(repo.join("in").join("order.txt"), "x").unwrap();
        let mut job = None;
        for _ in 0..1200 {
            if let Some(j) = s.client.jobs().unwrap().into_iter().find(|j| {
                j.definition == "drop.jmx"
                    && matches!(j.state, JobState::Succeeded | JobState::Failed)
            }) {
                job = Some(j);
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        drop(worker);
        let j = job.expect("the dropped file started a job");
        assert_eq!(j.state, JobState::Succeeded, "{:?}", j.log);
        let folder = PathBuf::from(j.folder.unwrap());
        assert!(folder.starts_with(repo.join("out")));
        assert!(folder.join("export.zip").is_file(), "the exported file");
        assert!(
            folder.join("order.txt").is_file(),
            "the trigger file is filed"
        );
        assert!(!repo.join("in").join("order.txt").exists());
        assert_eq!(value(&repo.join("m.sscm"), "A"), Datum::Int(9));
        assert_eq!(s.client.jobs().unwrap().len(), 1, "submitted once");
    }

    #[test]
    fn the_worker_settings_are_closed_while_it_runs() {
        // ECA-030 AC: the worker's settings cannot change while it runs.
        let s = setup();
        let mut app = crate::actions::tests::test_state(s.tmp.path());
        app.job_worker = Some(Background::start(s.client.clone(), options(&s)));
        let e = app
            .set_setting(
                "user.jobserver.worker.slots",
                seized_core::value::Value::Int(3),
            )
            .unwrap_err();
        assert!(e.contains("Stop the worker"), "{e}");
        assert!(
            app.set_setting("user.gui.recent_count", seized_core::value::Value::Int(3))
                .is_ok(),
            "other settings stay open"
        );
        app.stop_job_worker().unwrap();
        app.set_setting(
            "user.jobserver.worker.slots",
            seized_core::value::Value::Int(3),
        )
        .unwrap();
    }

    #[test]
    fn restarting_the_worker_leaves_the_server_running() {
        // ECA-011 AC: the worker stops and starts again; the server keeps its queue and the
        // worker its registration.
        let s = setup();
        let first = Background::start(s.client.clone(), options(&s));
        while s.client.workers().unwrap().is_empty() {
            std::thread::sleep(Duration::from_millis(20));
        }
        first.stop().unwrap();
        let queued = submit(&s.client);
        assert_eq!(s.client.job(&queued).unwrap().state, JobState::Queued);
        let again = Background::start(s.client.clone(), options(&s));
        assert_eq!(finished(&s.client, &queued).state, JobState::Succeeded);
        drop(again);
        assert_eq!(s.client.workers().unwrap().len(), 1, "the same worker");
    }
}
