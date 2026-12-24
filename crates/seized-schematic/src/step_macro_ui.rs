//! 3D macros made of STEP files without opening them in a layout space (P3D-044): each file
//! becomes variant A of a macro of its name, read in the background.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui;
use seized_core::macros::{Kind, Variant};
use seized_core::object::{Document, ObjectId};
use seized_core::{macro3d, placement3d as p3};
use seized_geom::model3d::{Model, Rigid};
use seized_io::step::{self, Progress};
use seized_store::macro_file::{self, SaveError};
use seized_store::models;

use crate::state::AppState;

/// The Macros from STEP dialog.
#[derive(Debug)]
pub struct StepMacroDialog {
    pub files: Vec<PathBuf>,
    pub options: Options,
    job: Option<Job>,
    error: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    /// Where the macros go.
    pub dir: PathBuf,
    /// Degree of detailing, 1 (coarse) to 5 (fine).
    pub detail: u8,
    /// All solids of a file become one item.
    pub unite: bool,
    /// A macro of the same name gets a new variant A.
    pub overwrite: bool,
}

/// The files being read, one after another.
#[derive(Debug)]
struct Job {
    options: Options,
    progress: Vec<Arc<Progress>>,
    thread: std::thread::JoinHandle<Result<Vec<Read>, String>>,
}

/// A file that was read.
#[derive(Debug)]
struct Read {
    name: String,
    file: PathBuf,
    items: Vec<step::Item>,
    missing: Vec<String>,
}

fn read(file: &Path, options: &Options, progress: &Progress) -> Result<Read, String> {
    let of_file = |e: String| match e.as_str() {
        step::CANCELLED => e,
        _ => format!("{}: {e}", file.display()),
    };
    let bytes = std::fs::read(file).map_err(|e| of_file(e.to_string()))?;
    let settings = step::Settings {
        detail: options.detail,
        separate: !options.unite,
        ..step::Settings::default()
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut read = step::import_with(&text, &settings, progress).map_err(of_file)?;
    let name = file.file_stem().unwrap_or_default().to_string_lossy();
    if options.unite && read.items.len() > 1 {
        let mut model = Model::default();
        for i in &read.items {
            model.append(&i.model.transformed(&i.placement));
        }
        read.items = vec![step::Item {
            name: name.to_string(),
            model,
            placement: Rigid::IDENTITY,
            node: None,
            surface: false,
        }];
    }
    Ok(Read {
        name: name.to_string(),
        file: file.to_path_buf(),
        items: read.items,
        missing: read.missing,
    })
}

impl AppState {
    /// Asks for STEP files, then the dialog.
    fn ask_step_macros(&mut self) {
        let start = self.projects_dir.clone();
        let files = self
            .picker
            .open_files(&start, crate::picker::FileKind::Step);
        if files.is_empty() {
            return;
        }
        self.step_macros = Some(StepMacroDialog {
            files,
            options: Options {
                dir: self.macros_dir.clone(),
                detail: step::Settings::default().detail,
                unite: true,
                overwrite: false,
            },
            job: None,
            error: None,
        });
    }

    /// Makes the macro of a file that was read; its path. The handle is the upper left corner
    /// of the first item (P3D-044), which stands on the bottom of its box.
    fn write_step_macro(&mut self, read: Read, options: &Options) -> Result<PathBuf, SaveError> {
        let failed = |e: String| SaveError::Failed(format!("{}: {e}", read.file.display()));
        let definition = self.settings.text(p3::IMPORT_DEFINITION_SETTING);
        let mut parts = Vec::new();
        let mut items = Vec::new();
        for i in read.items {
            let hash = models::hash_of(&i.model.encode());
            items.push(p3::Imported {
                name: i.name,
                hash: hash.clone(),
                placement: i.placement,
            });
            parts.push((hash, Arc::new(i.model)));
        }
        let mut doc = Document::new();
        let (space, changes) =
            p3::import(&doc, ObjectId::new(), &read.name, &items, &definition).map_err(failed)?;
        seized_core::command::apply_raw(&mut doc, changes);
        let ids: Vec<ObjectId> = doc.children(space).map(|o| o.id).collect();
        let first = ids.first().and_then(|id| doc.get(*id));
        let first = first.ok_or_else(|| failed("The file has nothing to import".into()))?;
        let bounds = parts[0].1.bounds().unwrap_or_default();
        let handle = macro3d::handle_frame(&doc, first, bounds, None);
        let elements = macro3d::elements(&doc, &ids, &handle).map_err(failed)?;
        let mut variant = Variant::new('A');
        variant.source_format = "STEP".into();
        variant.source_project = read.file.display().to_string();
        variant.description = read.name.clone();
        let path = macro_file::path_of(&options.dir, &read.name, Kind::Layout3d);
        parts.sort_by(|a, b| a.0.cmp(&b.0));
        parts.dedup_by(|a, b| a.0 == b.0);
        self.store_3d_macro(&path, elements, &parts, variant, options.overwrite)
            .map_err(|e| failed(e.to_string()))?;
        Ok(path)
    }

    /// The macros of the files read; those that cannot be made are named in the error, the
    /// others are there.
    fn finish_step_macros(&mut self, read: Vec<Read>, options: &Options) -> Result<(), String> {
        let missing: Vec<String> = read.iter().flat_map(|r| r.missing.clone()).collect();
        let mut made = 0;
        let mut errors = Vec::new();
        for r in read {
            match self.write_step_macro(r, options) {
                Ok(_) => made += 1,
                Err(e) => errors.push(e.to_string()),
            }
        }
        self.status = format!("{made} {}", self.i18n.tr("macro(s) created"));
        self.report_missing_faces(&missing);
        match errors.is_empty() {
            true => Ok(()),
            false => Err(errors.join("\n")),
        }
    }
}

/// The dialog and its running job.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.step_macros.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let mut run = false;
    egui::Window::new(i.tr("Macros from STEP"))
        .id(egui::Id::unique("step_macros"))
        .open(&mut open)
        .show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .max_height(120.0)
                .show(ui, |ui| {
                    for f in &d.files {
                        ui.weak(f.display().to_string());
                    }
                });
            let o = &mut d.options;
            ui.add_enabled_ui(d.job.is_none(), |ui| {
                ui.horizontal(|ui| {
                    ui.label(i.tr("Target directory"));
                    ui.label(o.dir.display().to_string());
                    if ui.button(i.tr("Browse…")).clicked()
                        && let Some(dir) = state.picker.pick_folder(&o.dir)
                    {
                        o.dir = dir;
                    }
                });
                crate::import3d_ui::detail_ui(ui, &i, &mut o.detail);
                ui.checkbox(&mut o.unite, i.tr("Unite the items of a file"));
                ui.checkbox(&mut o.overwrite, i.tr("Overwrite existing macros"));
            });
            if let Some(job) = &d.job {
                let done: f64 = job.progress.iter().map(|p| f64::from(p.share())).sum();
                let share = (done / job.progress.len().max(1) as f64) as f32;
                ui.add(egui::ProgressBar::new(share).show_percentage());
                if ui.button(i.tr("Cancel")).clicked() {
                    job.progress.iter().for_each(|p| p.cancel());
                }
            } else {
                run = ui.button(i.tr("Create macros")).clicked();
            }
            crate::backstage::show_error(ui, &d.error);
        });
    if !open {
        if let Some(job) = &d.job {
            job.progress.iter().for_each(|p| p.cancel());
        }
        return;
    }
    if run {
        d.error = None;
        let progress: Vec<Arc<Progress>> = d.files.iter().map(|_| Arc::default()).collect();
        let (files, shared, options) = (d.files.clone(), progress.clone(), d.options.clone());
        d.job = Some(Job {
            options: options.clone(),
            progress,
            thread: std::thread::spawn(move || {
                let files = files.iter().zip(&shared);
                files.map(|(f, p)| read(f, &options, p)).collect()
            }),
        });
    }
    if let Some(job) = d.job.take_if(|j| j.thread.is_finished()) {
        let read = job
            .thread
            .join()
            .unwrap_or_else(|_| Err("The import ended unexpectedly".into()));
        match read.and_then(|read| state.finish_step_macros(read, &job.options)) {
            Ok(()) => return,
            Err(e) if e == step::CANCELLED => {}
            Err(e) => d.error = Some(e),
        }
    }
    if d.job.is_some() {
        // Nothing else redraws the window while the thread reads.
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }
    state.step_macros = Some(d);
}

pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    r.register(
        seized_core::action::ActionDef::new(
            "macros.from_step",
            "Macros from STEP…",
            "Make 3D macros of STEP files, one per file, without opening them in a layout space",
        )
        .ui_only(),
        |s: &mut AppState, _| {
            s.ask_step_macros();
            Ok(())
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_file_becomes_a_3d_macro_without_a_project() {
        // P3D-044: united or with its solids as items; the bottom at the handle's height; a
        // macro that exists is replaced only when asked to.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = crate::actions::tests::test_state(tmp.path());
        let file = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../seized-io/tests/data/step/two_solids.step");
        let mut options = Options {
            dir: tmp.path().join("macros"),
            detail: 3,
            unite: true,
            overwrite: false,
        };
        let path = macro_file::path_of(&options.dir, "two_solids", Kind::Layout3d);
        for (unite, items) in [(true, 1), (false, 2)] {
            options.unite = unite;
            let make = |s: &mut AppState, options: &Options| {
                let read = read(&file, options, &Progress::default()).unwrap();
                s.finish_step_macros(vec![read], options)
            };
            if !unite {
                assert!(make(&mut s, &options).is_err());
                options.overwrite = true;
            }
            make(&mut s, &options).unwrap();
            let loaded = macro_file::load(&path, 'A').unwrap();
            assert_eq!(loaded.objects.len(), items);
            assert_eq!(loaded.variant.source_format, "STEP");
            assert!(macro_file::preview(&path, 'A').is_some());
            let body = crate::macro3d_ui::read_body(&path, None).unwrap();
            let (t, lo, _) = body.boxes[0];
            assert!(t.apply(lo).z.abs() < 1e-6);
            // The upper left corner.
            let handle = body.body.handle.as_ref().unwrap().at;
            assert!(handle.0.abs() < 1e-6 && handle.1 > 0.0);
        }
    }
}
