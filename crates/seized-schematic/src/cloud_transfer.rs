//! Transfers of master data in the background (T14.31; spec MD-004): files go up to or come
//! down from a cloud scheme on a thread of their own while the work goes on. The status bar
//! shows how far it is, and the symbol libraries concerned are locked until it ends.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread::JoinHandle;

use eframe::egui;
use seized_core::cloud::SchemeFile;
use seized_store::symbol_store;

use crate::i18n::I18n;
use crate::state::AppState;

/// One file to move.
#[derive(Debug, Clone)]
pub enum Item {
    /// Into the cloud scheme of a name.
    Up {
        scheme: String,
        path: String,
        modified: i64,
        local: PathBuf,
    },
    /// Out of the cloud scheme of an id.
    Down {
        scheme: String,
        file: SchemeFile,
        local: PathBuf,
    },
}

impl Item {
    fn run(&self, client: &seized_cloud::Client) -> Result<(), String> {
        match self {
            Item::Up {
                scheme,
                path,
                modified,
                local,
            } => client
                .upload_scheme_file(scheme, path, *modified, local)
                .map(drop),
            Item::Down {
                scheme,
                file,
                local,
            } => crate::cloud_master_data::download_to(client, scheme, local, file),
        }
    }

    /// The symbol library folder the file lies in, if it does.
    fn library(&self) -> Option<PathBuf> {
        let (path, local) = match self {
            Item::Up { path, local, .. } => (path, local),
            Item::Down { file, local, .. } => (&file.path, local),
        };
        // `symbols/<library>/<file>`: up from the file to the library.
        let below = path.strip_prefix("symbols/")?.split('/').count();
        (below > 1).then(|| local.ancestors().nth(below - 1).map(PathBuf::from))?
    }
}

/// A transfer under way.
#[derive(Debug)]
pub struct Transfer {
    /// What the status says when it has ended.
    told: String,
    total: usize,
    done: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<Result<(), String>>>,
    /// The symbol libraries it reads or writes.
    _locked: symbol_store::Lock,
}

impl Transfer {
    fn finished(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }
}

impl Drop for Transfer {
    /// The file in hand is finished, the rest stays: what was moved is whole.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl AppState {
    /// Starts moving `items`; `told` is what the status says of their number afterwards. One
    /// transfer runs at a time.
    pub(crate) fn start_cloud_transfer(
        &mut self,
        client: seized_cloud::Client,
        items: Vec<Item>,
        told: String,
    ) -> Result<(), String> {
        if self.cloud_transfer.is_some() {
            return Err("Master data are being transferred already".into());
        }
        let libraries: BTreeSet<PathBuf> = items.iter().filter_map(Item::library).collect();
        let done = Arc::new(AtomicUsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let (count, halt) = (Arc::clone(&done), Arc::clone(&stop));
        self.cloud_transfer = Some(Transfer {
            told,
            total: items.len(),
            done,
            stop,
            _locked: symbol_store::lock(libraries),
            thread: Some(std::thread::spawn(move || {
                for item in &items {
                    if halt.load(Ordering::Relaxed) {
                        break;
                    }
                    item.run(&client)?;
                    count.fetch_add(1, Ordering::Relaxed);
                }
                Ok(())
            })),
        });
        Ok(())
    }

    /// Takes over a transfer that has ended: its result in the status, a new mirror among the
    /// directory schemes, the open synchronization dialog compared again. Asked every frame.
    pub fn poll_cloud_transfer(&mut self) {
        if self.cloud_transfer.as_ref().is_some_and(Transfer::finished)
            && let Err(e) = self.finish_cloud_transfer()
        {
            self.report_error(e);
        }
    }

    /// Waits for the transfer under way; how many files it moved.
    pub fn finish_cloud_transfer(&mut self) -> Result<usize, String> {
        let Some(mut t) = self.cloud_transfer.take() else {
            return Ok(0);
        };
        let result = match t.thread.take() {
            Some(thread) => thread
                .join()
                .unwrap_or_else(|_| Err("The transfer stopped unexpectedly".into())),
            None => Ok(()),
        };
        let n = t.done.load(Ordering::Relaxed);
        self.status = format!("{n} {}", t.told);
        drop(t);
        self.register_cloud_mirrors();
        self.compare_cloud_master_data();
        result.map(|()| n)
    }
}

/// How far the transfer is, in the status bar, with a way to stop it (MD-004).
pub fn status(state: &mut AppState, ui: &mut egui::Ui, i: &I18n) {
    let Some(t) = &state.cloud_transfer else {
        return;
    };
    if ui
        .small_button(i.tr("Stop"))
        .on_hover_text(i.tr("Stop the transfer after the file in hand"))
        .clicked()
    {
        t.stop.store(true, Ordering::Relaxed);
    }
    let done = t.done.load(Ordering::Relaxed);
    ui.add(
        egui::ProgressBar::new(done as f32 / t.total.max(1) as f32)
            .desired_width(120.0)
            .text(format!("{done} / {}", t.total)),
    )
    .on_hover_text(i.tr("Master data are being transferred; their symbol libraries are locked"));
    // The next look at it, also when nobody moves the mouse.
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(200));
}
