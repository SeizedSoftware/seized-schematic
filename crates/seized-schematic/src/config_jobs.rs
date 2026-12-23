//! Running job definitions without a window (T11.8, ADR-0178; spec ECS-033, ECS-035,
//! ECS-040, ECS-041, ECS-048, ECC-039, ECA-010): one job opened on its model, its actions run
//! in document order, its data filed into the output or failed folder; and one scan of a
//! definitions folder, starting the jobs whose trigger files arrived, oldest first.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use seized_core::config_component::Datum;
use seized_core::config_formula as cf;
use seized_core::config_job::{self as cj, Job};
use seized_core::object::Document;

use crate::state::AppState;

/// The log file a job's folder receives.
pub const LOG_FILE: &str = "job.log";

/// The folder inside a job's folder for extra result data (`trigger.additionalResultsDir`).
pub const RESULTS_DIR: &str = "results";

/// What a run did.
#[derive(Debug, Clone, PartialEq)]
pub struct JobReport {
    pub name: String,
    pub ok: bool,
    /// The folder the job's data was filed into, if any.
    pub folder: Option<PathBuf>,
    /// One line per action, and the reason a run could not start.
    pub log: Vec<String>,
    /// The progress message, result data and downloads the job's commands set (ECU-086).
    pub update: JobUpdate,
}

/// What a job's commands tell its job server while it runs (ECU-086, ECS-047): the progress
/// message, the result data, and the files marked for download, relative to the job's
/// folder (or URLs).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct JobUpdate {
    pub message: String,
    pub result: serde_json::Map<String, serde_json::Value>,
    pub downloads: Vec<String>,
}

/// A listener for a job's updates.
pub type OnUpdate = Box<dyn FnMut(&JobUpdate)>;

/// What a run is given besides its definition (ADR-0199, ECS-042): the identity a job
/// server gave it, a web request's parameters and JSON, and whom to tell of its updates.
#[derive(Default)]
pub struct JobStart {
    pub identity: Option<JobIdentity>,
    pub params: BTreeMap<String, String>,
    pub json: Option<String>,
    pub on_update: Option<OnUpdate>,
    /// Set to stop the job at its next safe point, between two actions (ECC-041).
    pub stop: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    /// The base of the definition's relative folders and model (ECA-030); none: the
    /// definition's own folder.
    pub repository: Option<PathBuf>,
}

/// The job being run (ECU-086): where its data is collected and what its commands set.
pub struct RunningJob {
    pub staging: PathBuf,
    pub update: JobUpdate,
    on_update: Option<OnUpdate>,
}

impl RunningJob {
    fn changed(&mut self) {
        if let Some(f) = self.on_update.as_mut() {
            f(&self.update);
        }
    }
}

/// Who a job is (ECS-036): the id and name suffix a job server gave it.
#[derive(Debug, Clone, PartialEq)]
pub struct JobIdentity {
    pub id: String,
    /// `_yyMMdd_HHmm_ssSSS`, appended to the definition's name.
    pub suffix: String,
}

impl JobIdentity {
    /// An identity for a job started here: a process-unique id and the suffix for now.
    pub fn local() -> JobIdentity {
        // Unique within the process too: jobs started in the same millisecond (two
        // watchers, parallel tests) must not share a staging folder.
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        JobIdentity {
            id: format!(
                "{}-{}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_millis()),
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ),
            suffix: cj::name_suffix_now(),
        }
    }
}

/// The success and failed folders of a job server (ECA-010): where definitions without a
/// file trigger are filed.
#[derive(Debug, Clone)]
pub struct ServerFolders {
    pub success: PathBuf,
    pub failed: PathBuf,
}

fn resolve(base: &Path, p: &str) -> PathBuf {
    let p = Path::new(p);
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        base.join(p)
    }
}

/// A folder under `parent` named `name`, numbered when taken.
fn free_folder(parent: &Path, name: &str) -> PathBuf {
    let first = parent.join(name);
    if !first.exists() {
        return first;
    }
    (2..)
        .map(|n| parent.join(format!("{name}-{n}")))
        .find(|p| !p.exists())
        .expect("a free folder")
}

/// Moves `from` to `to`: a rename, or a copy and delete across file systems.
fn move_path(from: &Path, to: &Path) -> std::io::Result<()> {
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    if from.is_dir() {
        std::fs::create_dir_all(to)?;
        for e in std::fs::read_dir(from)? {
            let e = e?;
            move_path(&e.path(), &to.join(e.file_name()))?;
        }
        std::fs::remove_dir(from)
    } else {
        std::fs::copy(from, to)?;
        std::fs::remove_file(from)
    }
}

/// Whether incoming file `p` may start a job (ECS-040): not hidden, and not held by another
/// process (an exclusive lock must be free).
pub fn ready(p: &Path) -> bool {
    let hidden_name = p
        .file_name()
        .is_some_and(|n| n.to_string_lossy().starts_with('.'));
    #[cfg(windows)]
    let hidden_attr = {
        use std::os::windows::fs::MetadataExt;
        // FILE_ATTRIBUTE_HIDDEN.
        std::fs::metadata(p).is_ok_and(|m| m.file_attributes() & 0x2 != 0)
    };
    #[cfg(not(windows))]
    let hidden_attr = false;
    if hidden_name || hidden_attr || !p.is_file() {
        return false;
    }
    match std::fs::OpenOptions::new().read(true).write(true).open(p) {
        // The lock is released when the file is closed at the end of this block.
        Ok(f) => f.try_lock().is_ok(),
        Err(_) => false,
    }
}

impl AppState {
    /// Runs job definition `definition` (ADR-0178), started by incoming file `file` if a
    /// file trigger fired; `server` files a definition without a file trigger. `identity` is
    /// the one a job server gave the job, else a local one; the job's name is the
    /// definition's followed by its suffix (ECS-036). The configurator's open model is put
    /// back afterwards.
    pub fn run_job(
        &mut self,
        definition: &Path,
        file: Option<&Path>,
        server: Option<&ServerFolders>,
        start: JobStart,
    ) -> Result<JobReport, String> {
        let job = seized_io::job_definition::parse_file(definition)?;
        let base = start
            .repository
            .clone()
            .unwrap_or_else(|| definition.parent().unwrap_or(Path::new(".")).to_path_buf());
        let identity = start.identity.clone().unwrap_or_else(JobIdentity::local);
        let id = identity.id.clone();
        let json = start.json.as_deref().map(|j| {
            let alias = job
                .web_trigger
                .as_ref()
                .map_or(cj::DEFAULT_JSON_KEY, |w| w.json_alias.as_str());
            (alias, j)
        });
        // The name is read before the model is open: only the trigger is in scope.
        let empty = Document::new();
        let pre = cj::trigger_vars(&cj::Trigger {
            file,
            job_id: &id,
            params: Some(&start.params),
            json,
            ..Default::default()
        });
        let eval_text = |text: &str| -> Result<String, String> {
            if cf::is_formula(text) {
                let d = cf::Context::new(&empty)
                    .with_vars(pre.clone())
                    .eval(&cf::parse(text)?, seized_core::object::ObjectId::new())?;
                Ok(seized_core::config_discipline::text_of(&empty, &d))
            } else {
                Ok(text.to_string())
            }
        };
        let base_name = eval_text(&job.name).unwrap_or_else(|_| job.name.clone());
        let name = format!("{base_name}{}", identity.suffix);
        // Data is collected in a staging folder and filed once the outcome is known.
        let staging = self
            .config_temp_dir()
            .join(format!("seized-job-{id}-{}", std::process::id()));
        let additional = staging.join(RESULTS_DIR);
        std::fs::create_dir_all(&additional).map_err(|e| e.to_string())?;
        // A definition without a trigger of its own is filed into the server's folders.
        let dest_of = |ok: bool| -> Option<PathBuf> {
            if job.file_trigger.is_some() || job.web_trigger.is_some() {
                job.result_folder(ok).map(|f| resolve(&base, f))
            } else {
                server.map(|s| {
                    if ok {
                        s.success.clone()
                    } else {
                        s.failed.clone()
                    }
                })
            }
        };
        let failed_folder = dest_of(false);
        let vars = cj::trigger_vars(&cj::Trigger {
            file,
            job_id: &id,
            job_name: Some(&name),
            output_folder: Some(&staging),
            failed_folder: failed_folder.as_deref(),
            additional_results: Some(&additional),
            params: Some(&start.params),
            json,
        });
        let mut log = Vec::new();
        self.running_job = Some(RunningJob {
            staging: staging.clone(),
            update: JobUpdate::default(),
            on_update: start.on_update,
        });
        let ok = match eval_text(&job.model) {
            Ok(model) => self.run_job_actions(
                &job,
                &resolve(&base, &model),
                vars,
                start.stop.as_deref(),
                &mut log,
            ),
            Err(e) => {
                log.push(format!("model: {e}"));
                false
            }
        };
        let update = self
            .running_job
            .take()
            .map(|r| r.update)
            .unwrap_or_default();
        log.push(if ok { "succeeded" } else { "failed" }.to_string());
        let dest = dest_of(ok);
        let folder = file_job(
            &dest,
            &name,
            &staging,
            definition,
            file,
            job.file_trigger.is_none() && job.web_trigger.is_none(),
            &log,
        )?;
        Ok(JobReport {
            name,
            ok,
            folder,
            log,
            update,
        })
    }

    /// Opens the job's model and runs its actions in order (ECS-048); false once one failed
    /// (and the rest are skipped, unless `continueOnError`).
    fn run_job_actions(
        &mut self,
        job: &Job,
        model: &Path,
        vars: BTreeMap<String, Datum>,
        stop: Option<&std::sync::atomic::AtomicBool>,
        log: &mut Vec<String>,
    ) -> bool {
        let before = self.config_workbench.take();
        let mut ok = true;
        match self.open_config_model(model) {
            Err(e) => {
                log.push(format!("model {}: {e}", model.display()));
                ok = false;
            }
            Ok(()) => {
                let root = self
                    .config_workbench
                    .as_ref()
                    .and_then(|w| w.model.as_ref())
                    .map(|m| m.root)
                    .expect("opened");
                for a in &job.actions {
                    // ECC-041: stopped between two actions, never in the middle of one.
                    if stop.is_some_and(|s| s.load(std::sync::atomic::Ordering::Relaxed)) {
                        log.push("stopped".to_string());
                        ok = false;
                        break;
                    }
                    let r = cf::parse_list(&a.arguments).and_then(|args| {
                        let args = args
                            .iter()
                            .map(|e| self.evaluate_config_expr_with(root, e, vars.clone()))
                            .collect::<Result<Vec<Datum>, String>>()?;
                        match a.name.split_once(':') {
                            Some((owner, method)) => self.run_static_method(owner, method, args),
                            None => self.run_config_command(&a.name, &args),
                        }
                    });
                    match r {
                        Ok(()) => log.push(format!("ok {}", a.name)),
                        Err(e) => {
                            log.push(format!("FAILED {}: {e}", a.name));
                            ok = false;
                            if !job.continue_on_error {
                                break;
                            }
                        }
                    }
                }
            }
        }
        // Unsaved changes of the job's model are dropped with it: a job saves explicitly.
        self.config_workbench = before;
        ok
    }

    /// Runs static method `method` of class or command `owner` (ADR-0178's `Class:method`
    /// actions, ADR-0181) with `args`, on the class or command itself.
    fn run_static_method(
        &mut self,
        owner: &str,
        method: &str,
        args: Vec<Datum>,
    ) -> Result<(), String> {
        use seized_core::config_method as cmeth;
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let o = seized_core::config_component::class_named(doc, owner)
            .or_else(|| cmeth::command_named(doc, owner))
            .ok_or_else(|| format!("There is no class or command {owner}"))?;
        let m = cmeth::class_method(doc, o, method)
            .or_else(|| {
                cmeth::methods(doc, o.id)
                    .into_iter()
                    .find(|m| seized_core::config_model::name(m) == method)
            })
            .ok_or_else(|| format!("{owner} has no method {method}"))?
            .id;
        let id = o.id;
        self.run_config_method(m, id, &[id], args).map(drop)
    }

    /// The running job (ECU-086), for the job server's commands; an error outside a job.
    pub(crate) fn running_job(&mut self) -> Result<&mut RunningJob, String> {
        self.running_job
            .as_mut()
            .ok_or_else(|| "This command runs inside a job of the job server".to_string())
    }

    /// `jobserver.set_progress_message` (ECU-086): the message a status query returns.
    pub fn set_job_message(&mut self, message: &str) -> Result<(), String> {
        let j = self.running_job()?;
        j.update.message = message.to_string();
        j.changed();
        Ok(())
    }

    /// `jobserver.put_result` (ECU-086): key `key` of the result data, set to `data` (read
    /// as JSON when it is, else as text).
    pub fn put_job_result(&mut self, key: &str, data: &str) -> Result<(), String> {
        let value = serde_json::from_str(data)
            .unwrap_or_else(|_| serde_json::Value::String(data.to_string()));
        let j = self.running_job()?;
        j.update.result.insert(key.to_string(), value);
        j.changed();
        Ok(())
    }

    /// `jobserver.mark_file_for_download` (ECS-047, ECU-086): a URL is passed on as it is; a
    /// file outside the job's output folder is copied into it; the job's downloads list
    /// gains it.
    pub fn mark_job_download(&mut self, path_or_url: &str) -> Result<(), String> {
        let j = self.running_job()?;
        let t = path_or_url.trim();
        let entry = if t.starts_with("http://") || t.starts_with("https://") {
            t.to_string()
        } else {
            let p = Path::new(t);
            let p = if p.is_absolute() {
                p.to_path_buf()
            } else {
                j.staging.join(p)
            };
            if !p.is_file() {
                return Err(format!("{}: no such file to download", p.display()));
            }
            match p.strip_prefix(&j.staging) {
                Ok(rel) => rel.display().to_string(),
                Err(_) => {
                    let name = p.file_name().ok_or("The file has no name")?;
                    std::fs::copy(&p, j.staging.join(name)).map_err(|e| e.to_string())?;
                    name.to_string_lossy().into_owned()
                }
            }
        };
        if !j.update.downloads.contains(&entry) {
            j.update.downloads.push(entry);
        }
        j.changed();
        Ok(())
    }

    /// One scan of definitions folder `dir` (ECC-039, ECA-010): each definition with a file
    /// trigger runs once per ready incoming file, oldest first; each without one runs once
    /// and is filed into `server`'s folders. Definitions that do not read are reported, not run.
    pub fn scan_jobs(
        &mut self,
        dir: &Path,
        server: &ServerFolders,
    ) -> Vec<Result<JobReport, String>> {
        let mut defs: Vec<PathBuf> = std::fs::read_dir(dir)
            .map(|r| {
                r.filter_map(Result::ok)
                    .map(|e| e.path())
                    .filter(|p| {
                        p.extension().is_some_and(|x| x.eq_ignore_ascii_case("jmx")) && ready(p)
                    })
                    .collect()
            })
            .unwrap_or_default();
        defs.sort();
        let mut out = Vec::new();
        for d in defs {
            let job = match seized_io::job_definition::parse_file(&d) {
                Ok(j) => j,
                Err(e) => {
                    out.push(Err(e));
                    continue;
                }
            };
            let Some(t) = job.file_trigger else {
                out.push(self.run_job(&d, None, Some(server), JobStart::default()));
                continue;
            };
            let incoming = resolve(d.parent().unwrap_or(Path::new(".")), &t.incoming);
            let files: Vec<(PathBuf, std::time::SystemTime)> = std::fs::read_dir(&incoming)
                .map(|r| {
                    r.filter_map(Result::ok)
                        .map(|e| e.path())
                        .filter(|p| {
                            p.file_name().is_some_and(|n| {
                                cj::matches_filter(&t.filter, &n.to_string_lossy())
                            }) && ready(p)
                        })
                        .filter_map(|p| {
                            let m = std::fs::metadata(&p).and_then(|m| m.modified()).ok()?;
                            Some((p, m))
                        })
                        .collect()
                })
                .unwrap_or_default();
            for f in cj::arrival_order(files) {
                out.push(self.run_job(&d, Some(&f), Some(server), JobStart::default()));
            }
        }
        out
    }
}

/// Files a finished job (ECS-041): its staged data, the definition (moved when it was
/// itself the trigger, ECA-010, else copied), the trigger file (moved out of the incoming
/// folder) and the log, into `dest/<name>`; with no destination nothing is kept and the
/// trigger file is removed so it does not start the job again.
#[allow(clippy::too_many_arguments)]
fn file_job(
    dest: &Option<PathBuf>,
    name: &str,
    staging: &Path,
    definition: &Path,
    file: Option<&Path>,
    definition_is_trigger: bool,
    log: &[String],
) -> Result<Option<PathBuf>, String> {
    let io = |e: std::io::Error| e.to_string();
    let Some(dest) = dest else {
        std::fs::remove_dir_all(staging).map_err(io)?;
        if let Some(f) = file {
            std::fs::remove_file(f).map_err(io)?;
        }
        return Ok(None);
    };
    std::fs::create_dir_all(dest).map_err(io)?;
    let folder = free_folder(dest, &cj::folder_name(name));
    move_path(staging, &folder).map_err(io)?;
    let def_name = definition
        .file_name()
        .ok_or("The definition has no file name")?;
    if definition_is_trigger {
        move_path(definition, &folder.join(def_name)).map_err(io)?;
    } else {
        std::fs::copy(definition, folder.join(def_name)).map_err(io)?;
    }
    if let Some(f) = file
        && let Some(n) = f.file_name()
    {
        move_path(f, &folder.join(n)).map_err(io)?;
    }
    std::fs::write(folder.join(LOG_FILE), log.join("\n") + "\n").map_err(io)?;
    Ok(Some(folder))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Job name `name` without its time suffix (ECS-036), which it must have.
    fn base_name(name: &str) -> &str {
        let (base, suffix) = name.split_at(name.len() - "_yyMMdd_HHmm_ssSSS".len());
        let shape = suffix
            .chars()
            .map(|c| if c.is_ascii_digit() { 'd' } else { c })
            .collect::<String>();
        assert_eq!(shape, "_dddddd_dddd_ddddd", "{name}");
        base
    }
    use crate::actions::tests::test_state;
    use seized_core::config_component as cc;
    use seized_core::config_model::{self as cm, AssemblyKind};
    use seized_store::config_model_store::ModelDb;

    /// A model file with class L.Motor (parameters A and B) and instance P.M1.
    pub(crate) fn model_file(path: &Path) {
        let mut m = ModelDb::create(path).unwrap();
        let commit = |m: &mut ModelDb, cs| {
            m.session.commit("t", cs).unwrap();
        };
        let (l, cs) =
            cm::add_assembly(&m.session.doc, AssemblyKind::Library, "L", &["Base".into()]).unwrap();
        commit(&mut m, cs);
        let (motor, c) = cc::add_class(&m.session.doc, l, "Motor", cc::MECHATRONIC, &[]).unwrap();
        commit(&mut m, vec![c]);
        let mut cs = cc::set_levels(motor, &[], true);
        for n in ["A", "B"] {
            cs.push(
                cc::add_parameter(&m.session.doc, motor, n, "Integer", "", "0")
                    .unwrap()
                    .1,
            );
        }
        commit(&mut m, cs);
        let (p, cs) =
            cm::add_assembly(&m.session.doc, AssemblyKind::Project, "P", &["L".into()]).unwrap();
        commit(&mut m, cs);
        let root = cm::mechatronic_root_of(&m.session.doc, p).unwrap();
        let (_, cs) = cc::instantiate(&m.session.doc, root, "L.Motor", "M1", None).unwrap();
        commit(&mut m, cs);
        m.save().unwrap();
    }

    pub(crate) fn value(path: &Path, p: &str) -> Datum {
        let m = ModelDb::open(path, true).unwrap();
        let id = seized_core::config_action::named(&m.session.doc, "P.M1")
            .unwrap()
            .id;
        cc::value(&m.session.doc, id, p).unwrap()
    }

    const HEADER: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n";

    fn server(dir: &Path) -> ServerFolders {
        ServerFolders {
            success: dir.join("success"),
            failed: dir.join("failed"),
        }
    }

    fn touch_at(p: &Path, secs: u64) {
        let f = std::fs::File::options().write(true).open(p).unwrap();
        f.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs))
            .unwrap();
    }

    #[test]
    fn a_stopped_job_ends_before_its_next_action() {
        // ECC-041: stopped at a safe point, between two actions.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        model_file(&tmp.path().join("m.sscm"));
        let def = tmp.path().join("stop.jmx");
        std::fs::write(
            &def,
            format!(
                "{HEADER}<jobdefinition name=\"Stop\" model=\"m.sscm\"><actions>
  <action name=\"config.set_value\" arguments=\"'P.M1', 'A', '1'\"/>
  <action name=\"config.save\" arguments=\"\"/>
</actions></jobdefinition>"
            ),
        )
        .unwrap();
        let r = s
            .run_job(
                &def,
                None,
                None,
                JobStart {
                    stop: Some(std::sync::Arc::new(std::sync::atomic::AtomicBool::new(
                        true,
                    ))),
                    ..JobStart::default()
                },
            )
            .unwrap();
        assert!(!r.ok);
        assert_eq!(r.log[0], "stopped");
        assert_eq!(value(&tmp.path().join("m.sscm"), "A"), Datum::Int(0));
    }

    #[test]
    fn incoming_models_run_in_arrival_order_and_are_filed() {
        // ECS-035 AC (=trigger.filePath), ECC-039 AC (arrival order), ECS-040 AC (hidden
        // and locked files wait), ECS-048 AC (order).
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let defs = tmp.path().join("defs");
        let incoming = tmp.path().join("in");
        std::fs::create_dir_all(&defs).unwrap();
        std::fs::create_dir_all(&incoming).unwrap();
        std::fs::write(
            defs.join("order.jmx"),
            format!(
                "{HEADER}<jobdefinition name=\"='Order ' + trigger.fullFileName\" model=\"=trigger.filePath\">
  <fileTrigger><incomingFolder value=\"../in\"/><outputFolder value=\"../out\"/><filter value=\"*.sscm\"/></fileTrigger>
  <actions>
    <action name=\"config.set_value\" arguments=\"List{{'P.M1', 'A', '1'}}\"/>
    <!-- <action name=\"config.set_value\" arguments=\"List{{'P.M1', 'A', '9'}}\"/> -->
    <action name=\"config.set_value\" arguments=\"'P.M1', 'B', trigger.fullFileName.size\"/>
    <action name=\"config.save\" arguments=\"\"/>
  </actions>
</jobdefinition>"
            ),
        )
        .unwrap();
        for (n, t) in [
            ("late.sscm", 200),
            ("early.sscm", 100),
            (".hidden.sscm", 50),
            ("held.sscm", 10),
        ] {
            model_file(&incoming.join(n));
            touch_at(&incoming.join(n), t);
        }
        std::fs::write(incoming.join("note.txt"), "not a model").unwrap();
        let held = std::fs::File::options()
            .read(true)
            .write(true)
            .open(incoming.join("held.sscm"))
            .unwrap();
        held.lock().unwrap();
        let reports: Vec<JobReport> = s
            .scan_jobs(&defs, &server(tmp.path()))
            .into_iter()
            .map(Result::unwrap)
            .collect();
        // ECS-036: the definition's name and the start time, `_yyMMdd_HHmm_ssSSS`.
        let names: Vec<&str> = reports.iter().map(|r| base_name(&r.name)).collect();
        assert_eq!(names, ["Order early.sscm", "Order late.sscm"]);
        assert!(reports.iter().all(|r| r.ok), "{reports:?}");
        let out = tmp.path().join("out").join(&reports[0].name);
        assert_eq!(value(&out.join("early.sscm"), "A"), Datum::Int(1));
        assert_eq!(value(&out.join("early.sscm"), "B"), Datum::Int(10));
        assert!(out.join("order.jmx").is_file(), "the definition is copied");
        let log = std::fs::read_to_string(out.join(LOG_FILE)).unwrap();
        assert_eq!(
            log.lines().count(),
            4,
            "three actions and the outcome: {log}"
        );
        assert!(!incoming.join("early.sscm").exists());
        assert!(incoming.join(".hidden.sscm").exists() && incoming.join("note.txt").exists());
        assert!(incoming.join("held.sscm").exists(), "locked: not started");
        drop(held);
        let again = s.scan_jobs(&defs, &server(tmp.path()));
        assert_eq!(again.len(), 1);
        assert_eq!(
            base_name(&again[0].as_ref().unwrap().name),
            "Order held.sscm"
        );
        assert!(
            defs.join("order.jmx").is_file(),
            "a triggered definition stays"
        );
        assert!(s.config_workbench.is_none(), "nothing was left open");
    }

    #[test]
    fn a_failing_job_keeps_its_data_in_the_output_folder() {
        // ECS-041 AC; the first failure ends the run without continueOnError.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        model_file(&tmp.path().join("m.sscm"));
        std::fs::create_dir_all(tmp.path().join("in")).unwrap();
        std::fs::write(tmp.path().join("in").join("go.txt"), "go").unwrap();
        let def = tmp.path().join("fail.jmx");
        std::fs::write(
            &def,
            format!(
                "{HEADER}<jobdefinition name=\"Fail\" model=\"m.sscm\">
  <fileTrigger><incomingFolder value=\"in\"/><outputFolder value=\"out\"/><filter value=\"*.txt\"/></fileTrigger>
  <actions>
    <action name=\"config.set_value\" arguments=\"'P.M1', 'Nope', '1'\"/>
    <action name=\"config.save\" arguments=\"\"/>
  </actions>
</jobdefinition>"
            ),
        )
        .unwrap();
        let r = s
            .run_job(
                &def,
                Some(&tmp.path().join("in").join("go.txt")),
                None,
                JobStart::default(),
            )
            .unwrap();
        assert!(!r.ok);
        let folder = r.folder.unwrap();
        assert_eq!(folder, tmp.path().join("out").join(&r.name));
        assert_eq!(base_name(&r.name), "Fail");
        assert!(folder.join("go.txt").is_file() && folder.join("fail.jmx").is_file());
        assert_eq!(
            r.log.len(),
            2,
            "the save after the failure did not run: {:?}",
            r.log
        );
        assert!(r.log[0].starts_with("FAILED config.set_value"));
        // A definition without a header is refused, not run.
        let bad = tmp.path().join("bad.jmx");
        std::fs::write(
            &bad,
            "<jobdefinition name='n' model='m'><actions/></jobdefinition>",
        )
        .unwrap();
        assert!(
            s.run_job(&bad, None, None, JobStart::default())
                .unwrap_err()
                .contains("XML declaration")
        );
    }

    #[test]
    fn a_definition_dropped_into_the_server_folder_runs_once() {
        // ECA-010 AC: output in the success folder; the definition is consumed.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let defs = tmp.path().join("defs");
        std::fs::create_dir_all(&defs).unwrap();
        model_file(&tmp.path().join("m.sscm"));
        std::fs::write(
            defs.join("once.jmx"),
            format!(
                "{HEADER}<jobdefinition name=\"Once\" model=\"../m.sscm\"><actions>
  <action name=\"config.set_value\" arguments=\"'P.M1', 'A', '5'\"/>
  <action name=\"config.save\" arguments=\"\"/>
</actions></jobdefinition>"
            ),
        )
        .unwrap();
        let r = s.scan_jobs(&defs, &server(tmp.path()));
        assert_eq!(r.len(), 1);
        let r = r[0].as_ref().unwrap();
        assert!(r.ok, "{r:?}");
        assert_eq!(base_name(&r.name), "Once");
        assert_eq!(
            r.folder.as_deref(),
            Some(tmp.path().join("success").join(&r.name).as_path())
        );
        assert!(!defs.join("once.jmx").exists(), "consumed");
        assert_eq!(value(&tmp.path().join("m.sscm"), "A"), Datum::Int(5));
        assert!(s.scan_jobs(&defs, &server(tmp.path())).is_empty());
    }
}
