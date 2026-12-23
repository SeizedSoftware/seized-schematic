//! The job server in the desktop (T11.56, ADR-0199; spec ECC-041, ECA-030): the worker
//! started and stopped from the program (and at start when its setting says so), its
//! settings closed to changes while it runs, and the job server's administration page opened
//! in the browser.

use std::path::PathBuf;
use std::time::Duration;

use seized_core::action::{ActionDef, ActionError, ActionRegistry};

use crate::config_jobs::ServerFolders;
use crate::job_worker::{Background, WorkerOptions};
use crate::state::AppState;

/// The prefix of the worker's settings, closed while it runs (ECA-030).
pub const WORKER_SETTINGS: &str = "user.jobserver.";

impl AppState {
    /// The worker's options from the settings (ECA-030).
    fn job_worker_options(&self) -> Result<WorkerOptions, String> {
        let text = |k: &str| {
            self.settings
                .text(&format!("{WORKER_SETTINGS}{k}"))
                .trim()
                .to_string()
        };
        let folder = |k: &str| -> Result<PathBuf, String> {
            let t = text(k);
            if t.is_empty() {
                Err(format!(
                    "Set the worker's {} in the settings (Job server)",
                    k.replace("worker.", "")
                ))
            } else {
                Ok(PathBuf::from(t))
            }
        };
        let slots = match self
            .settings
            .get_at(&format!("{WORKER_SETTINGS}worker.slots"), 0)
        {
            Ok(seized_core::value::Value::Int(n)) => u32::try_from(*n).unwrap_or(1),
            _ => 1,
        };
        let repository = text("worker.repository");
        Ok(WorkerOptions {
            alias: self.env.host(),
            slots,
            definitions: folder("worker.definitions")?,
            folders: ServerFolders {
                success: folder("worker.success")?,
                failed: folder("worker.failed")?,
            },
            // The worker's engines read this program's settings.
            config: Some(self.config.root.clone()),
            poll: Duration::from_secs(1),
            repository: (!repository.is_empty()).then(|| PathBuf::from(repository)),
        })
    }

    /// Starts the worker (ECC-041): it registers with the job server of the settings and
    /// takes jobs. The token is the environment's `SEIZED_TOKEN`.
    pub fn start_job_worker(&mut self) -> Result<(), String> {
        if self.job_worker.is_some() {
            return Err("The worker runs already".into());
        }
        let server = self
            .settings
            .text("user.jobserver.server")
            .trim()
            .to_string();
        if server.is_empty() {
            return Err("Set the job server in the settings (Job server)".into());
        }
        let token = std::env::var("SEIZED_TOKEN")
            .ok()
            .filter(|t| !t.trim().is_empty())
            .ok_or("Give the job server's token in the environment variable SEIZED_TOKEN")?;
        let options = self.job_worker_options()?;
        self.job_worker = Some(Background::start(
            seized_cloud::Client::new(&server, &token),
            options,
        ));
        Ok(())
    }

    /// Stops the worker (ECC-041) once its running jobs are done.
    pub fn stop_job_worker(&mut self) -> Result<(), String> {
        match self.job_worker.take() {
            Some(w) => w.stop(),
            None => Err("The worker does not run".into()),
        }
    }

    /// Why setting `path` cannot change now (ECA-030): the worker's settings stay as they are
    /// while it runs.
    pub(crate) fn setting_locked(&self, path: &str) -> Option<String> {
        let w = self.job_worker.as_ref()?;
        path.starts_with(WORKER_SETTINGS).then(|| {
            format!(
                "Stop the worker before changing its settings ({} job(s) running)",
                w.busy()
            )
        })
    }

    /// Starts the worker at program start when its setting says so (ECA-030); a failure goes
    /// to the system messages.
    pub(crate) fn autostart_job_worker(&mut self) {
        if self.settings.bool("user.jobserver.worker.autostart")
            && self.feature_on(seized_core::features::JOB_SERVER)
            && let Err(e) = self.start_job_worker()
        {
            self.report_error(format!("Job server worker: {e}"));
        }
    }
}

pub(crate) fn register(r: &mut ActionRegistry<AppState>) {
    let failed = |e: String| ActionError::Failed(e);
    r.register(
        ActionDef::new(
            "JobWorkerStart",
            "Start worker",
            "Start the job server worker of the settings (ECC-041)",
        ),
        move |s: &mut AppState, _| s.start_job_worker().map_err(failed),
    );
    r.register(
        ActionDef::new(
            "JobWorkerStop",
            "Stop worker",
            "Stop the job server worker once its running jobs are done (ECC-041)",
        ),
        move |s: &mut AppState, _| s.stop_job_worker().map_err(failed),
    );
    r.register(
        ActionDef::new(
            "JobServerOpen",
            "Job server",
            "Open the job server's workers, jobs and logs in the browser (ECC-042)",
        )
        .effect(seized_core::action::Effect::External),
        move |s: &mut AppState, _| {
            let server = s.settings.text("user.jobserver.server").trim().to_string();
            if server.is_empty() {
                return Err(failed(
                    "Set the job server in the settings (Job server)".into(),
                ));
            }
            s.launch = Some(format!("{}/jobs/admin", server.trim_end_matches('/')));
            Ok(())
        },
    );
}
