//! Configurator file and library commands and the command browser (T11.49; spec ECU-048,
//! ECU-064, ECU-075, ECU-078, ECU-079, ECU-085): copying files and folders, zipping, removing
//! libraries (with what their extension points inserted), opening a form page by
//! `#Page:` or a file of the project, running an external script, and the browser listing
//! the command catalogue with each command's signature.

use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::action::{ActionContext, ActionDef, ActionError, Channels, Param};
use seized_core::config_action as ca;
use seized_core::config_component as cc;
use seized_core::config_model as cm;
use seized_core::object::ObjectId;

use crate::state::AppState;

fn failed(e: impl std::fmt::Display) -> ActionError {
    ActionError::Failed(e.to_string())
}

/// A comma-separated list argument.
pub(crate) fn list(text: &str) -> Vec<String> {
    text.split(',')
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .map(String::from)
        .collect()
}

/// Every file below folder `dir`, with its path relative to `dir` (`/`-separated), sorted.
pub(crate) fn files_below(dir: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let mut out = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).map_err(|e| format!("{}: {e}", d.display()))? {
            let p = e.map_err(|e| e.to_string())?.path();
            if p.is_dir() {
                todo.push(p);
            } else {
                let rel = p
                    .strip_prefix(dir)
                    .map_err(|e| e.to_string())?
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/");
                out.push((rel, p));
            }
        }
    }
    out.sort();
    Ok(out)
}

/// Copies file or folder `from` to `to`, replacing what is there only with `overwrite`.
fn copy_one(from: &Path, to: &Path, overwrite: bool) -> Result<(), String> {
    if to.exists() && !overwrite {
        return Err(format!(
            "{} exists; copy with overwrite true to replace it",
            to.display()
        ));
    }
    if from.is_dir() {
        for (rel, file) in files_below(from)? {
            copy_one(&file, &to.join(rel), true)?;
        }
        std::fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
        return Ok(());
    }
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::copy(from, to)
        .map(drop)
        .map_err(|e| format!("Copying {}: {e}", from.display()))
}

impl AppState {
    /// A path argument: absolute, or relative to the model's folder.
    fn config_path(&self, name: &str) -> PathBuf {
        let p = Path::new(name.trim());
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            self.config_base_dir().join(p)
        }
    }

    /// Copies files or folders `sources` to `destination` (ECU-064): into it when it is a
    /// folder or there are several sources, else onto it; an existing target is replaced
    /// only with `overwrite`, and then without asking.
    pub fn copy_config_files(
        &mut self,
        sources: &[String],
        destination: &str,
        overwrite: bool,
    ) -> Result<(), String> {
        if sources.is_empty() {
            return Err("Name the files or folders to copy".into());
        }
        let dest = self.config_path(destination);
        let into = dest.is_dir() || sources.len() > 1;
        for s in sources {
            let from = self.config_path(s);
            if !from.exists() {
                return Err(format!("There is no {}", from.display()));
            }
            let to = if into {
                dest.join(from.file_name().ok_or("A source has no name")?)
            } else {
                dest.clone()
            };
            copy_one(&from, &to, overwrite)?;
        }
        Ok(())
    }

    /// Zips file or folder `source` into `target` (ECU-085): a folder with itself, or only
    /// its contents when the name ends with a slash or backslash; `.zip` is appended to the
    /// target, and a relative target lies in the model's folder, which needs a context
    /// component.
    pub fn zip_config_files(
        &mut self,
        context: Option<&str>,
        source: &str,
        target: &str,
    ) -> Result<PathBuf, String> {
        let contents_only = source.ends_with('/') || source.ends_with('\\');
        let from = self.config_path(source.trim_end_matches(['/', '\\']));
        let mut to = PathBuf::from(target.trim());
        if to.is_relative() {
            if context.is_none_or(|c| c.trim().is_empty()) {
                return Err("A relative target needs a context object".into());
            }
            to = self.config_base_dir().join(to);
        }
        to.set_extension("zip");
        let entries: Vec<(String, PathBuf)> = if from.is_dir() {
            let name = from
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            files_below(&from)?
                .into_iter()
                .map(|(rel, p)| {
                    if contents_only {
                        (rel, p)
                    } else {
                        (format!("{name}/{rel}"), p)
                    }
                })
                .collect()
        } else if from.is_file() {
            let name = from.file_name().ok_or("The source has no name")?;
            vec![(name.to_string_lossy().to_string(), from.clone())]
        } else {
            return Err(format!("There is no {}", from.display()));
        };
        let mut data = Vec::new();
        for (name, p) in &entries {
            data.push((
                name.as_str(),
                std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?,
            ));
        }
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        std::fs::write(&to, seized_io::list_file::zip(&data))
            .map_err(|e| format!("{}: {e}", to.display()))?;
        Ok(to)
    }

    /// Removes `libraries` from the imports of the project `root` names (ECU-075); one not
    /// imported is left alone, one that does not exist is an error. With `extensions`, the
    /// components its extension points inserted from those libraries, or from libraries they
    /// import, go first.
    pub fn remove_config_libraries(
        &mut self,
        root: &str,
        libraries: &[String],
        extensions: bool,
    ) -> Result<(), String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let known: Vec<String> = cm::assemblies(doc, cm::AssemblyKind::Library)
            .iter()
            .map(|a| cm::name(a).to_string())
            .collect();
        if let Some(l) = libraries.iter().find(|l| !known.contains(l)) {
            return Err(format!("There is no library {l}"));
        }
        let o =
            ca::named(doc, root.trim()).ok_or_else(|| format!("There is nothing named {root}"))?;
        let project =
            cm::assembly_of(doc, o.id).ok_or_else(|| format!("{root} is in no project"))?;
        let mut changes = Vec::new();
        if extensions {
            // The libraries named and those they import, directly or not.
            let mut gone: Vec<String> = libraries.to_vec();
            for l in libraries {
                if let Some(a) = cm::assemblies(doc, cm::AssemblyKind::Library)
                    .into_iter()
                    .find(|a| cm::name(a) == l)
                {
                    gone.extend(cm::reachable(doc, a.id));
                }
            }
            let library_of = |class: &str| class.split('.').next().unwrap_or("").to_string();
            let inserted = |i: &seized_core::object::Object| -> bool {
                let ph = i.text(cc::PLACEHOLDER_KEY);
                !ph.is_empty()
                    && i.parent
                        .and_then(|p| doc.get(p))
                        .and_then(|p| cc::class_named(doc, p.text(cc::OF_KEY)))
                        .is_some_and(|k| {
                            cc::placeholders(doc, k).iter().any(|x| {
                                cm::name(x) == ph
                                    && x.get(cc::EXTENSION_KEY)
                                        .and_then(seized_core::value::Value::as_bool)
                                        == Some(true)
                            })
                        })
            };
            let doomed: Vec<ObjectId> = doc
                .subtree(project.id)
                .into_iter()
                .filter_map(|id| doc.get(id))
                .filter(|i| i.class == cc::INSTANCE_CLASS)
                .filter(|i| inserted(i) && gone.contains(&library_of(i.text(cc::OF_KEY))))
                .map(|i| i.id)
                .collect();
            for id in doomed {
                // A component below one already removed went with it.
                if changes
                    .iter()
                    .any(|c| matches!(c, seized_core::command::Change::Remove(x) if *x == id))
                {
                    continue;
                }
                changes.extend(cc::remove_instance(doc, id));
            }
        }
        let imports: Vec<String> = cm::imports(project)
            .into_iter()
            .filter(|i| !libraries.contains(i))
            .collect();
        changes.push(cm::set_imports(doc, project.id, &imports)?);
        self.config_commit("Remove libraries", changes)
    }

    /// Opens `name` (ECU-078): an object by absolute name or relative to the selection; with
    /// `#Page:<id>` appended (to nothing for the selection), that form page of the
    /// component.
    pub fn open_config_target(&mut self, name: &str) -> Result<(), String> {
        match name.split_once("#Page:") {
            None => self.open_config_object(name).map(drop),
            Some((path, page)) => {
                let target = if path.trim().is_empty() {
                    self.config_workbench
                        .as_ref()
                        .and_then(|w| w.selected)
                        .ok_or("Select the component whose page opens")?
                } else {
                    self.open_config_object(path)?
                };
                self.open_config_form(target, page.trim())
            }
        }
    }

    /// Opens file `path` of the project (ECU-078), relative to the model's folder, with the
    /// program the system has for it.
    pub fn open_config_resource(&mut self, path: &str) -> Result<(), String> {
        let file = self.config_path(path);
        if !file.exists() {
            return Err(format!("There is no {}", file.display()));
        }
        self.launch = Some(crate::state::file_url(&file));
        Ok(())
    }
}

/// The file and library commands (ECU-048, ECU-064, ECU-075, ECU-078, ECU-079, ECU-085).
pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    let off_ribbon = Channels::new(true, true, false);
    const COPY: &[Param] = &[
        Param::required("Sources", "The files or folders, comma-separated"),
        Param::required("Destination", "The target file or folder"),
        Param::optional(
            "Overwrite",
            "Replace an existing target without asking (true or false)",
            "false",
        ),
    ];
    r.register(
        ActionDef::new(
            "config.copy_files",
            "Copy files",
            "Copy files or folders to a target (ECU-064)",
        )
        .params(COPY)
        .channels(off_ribbon),
        |s: &mut AppState, ctx| {
            let sources = list(ctx.get("Sources").unwrap_or_default());
            let overwrite = ctx.get("Overwrite").unwrap_or_default().trim() == "true";
            s.copy_config_files(
                &sources,
                ctx.get("Destination").unwrap_or_default(),
                overwrite,
            )
            .map_err(failed)
        },
    );
    const ZIP: &[Param] = &[
        Param::optional(
            "Context",
            "The component whose project folder a relative target lies in",
            "",
        ),
        Param::required(
            "Source",
            "The file or folder; a trailing slash zips a folder's contents only",
        ),
        Param::required("Target", "The archive's name, without .zip"),
    ];
    r.register(
        ActionDef::new(
            "config.zip",
            "Zip files",
            "Pack a file or folder into a ZIP (ECU-085)",
        )
        .params(ZIP)
        .channels(off_ribbon),
        |s: &mut AppState, ctx| {
            s.zip_config_files(
                ctx.get("Context"),
                ctx.get("Source").unwrap_or_default(),
                ctx.get("Target").unwrap_or_default(),
            )
            .map(drop)
            .map_err(failed)
        },
    );
    const LIBRARIES: &[Param] = &[
        Param::required(
            "Root",
            "The project, or a component in it, by absolute name",
        ),
        Param::required("Libraries", "The libraries, comma-separated"),
    ];
    for (id, label, description, extensions) in [
        (
            "config.remove_libraries",
            "Remove libraries",
            "Remove libraries from a project's imports (ECU-075)",
            false,
        ),
        (
            "config.remove_libraries_and_extensions",
            "Remove libraries and extensions",
            "Remove what extension points inserted from libraries, then the libraries (ECU-075)",
            true,
        ),
    ] {
        r.register(
            ActionDef::new(id, label, description)
                .params(LIBRARIES)
                .channels(off_ribbon),
            move |s: &mut AppState, ctx| {
                let libraries = list(ctx.get("Libraries").unwrap_or_default());
                s.remove_config_libraries(
                    ctx.get("Root").unwrap_or_default(),
                    &libraries,
                    extensions,
                )
                .map_err(failed)
            },
        );
    }
    const RESOURCE: &[Param] = &[
        Param::optional("Project", "The project, by absolute name", ""),
        Param::required("Path", "The file, relative to the model's folder"),
    ];
    r.register(
        ActionDef::new(
            "config.open_resource",
            "Open project file",
            "Open a file created in the project (ECU-078)",
        )
        .params(RESOURCE)
        .channels(off_ribbon),
        |s: &mut AppState, ctx| {
            s.open_config_resource(ctx.get("Path").unwrap_or_default())
                .map_err(failed)
        },
    );
    const SCRIPT: &[Param] = &[Param::required("ScriptFile", "The script file")];
    r.register(
        ActionDef::new(
            "config.run_external_script",
            "Run script file",
            "Run a script file's @start function and return when it is done (ECU-048)",
        )
        .params(SCRIPT)
        .channels(off_ribbon),
        |s: &mut AppState, ctx| {
            let file = s.config_path(ctx.get("ScriptFile").unwrap_or_default());
            let mut c = ActionContext::new().with("ScriptFile", file.display().to_string());
            s.execute_script(&mut c).map_err(failed)
        },
    );
}

/// The command browser (ECU-048): the catalogue's commands under the reference's id and
/// Seized Schematic's, with their parameters, filtered by what is typed.
pub fn command_browser(state: &mut AppState, ctx: &egui::Context) {
    let Some(w) = state.config_workbench.as_mut() else {
        return;
    };
    let Some(mut filter) = w.command_browser.clone() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    egui::Window::new(i.tr("Command browser"))
        .open(&mut open)
        .default_size([760.0, 480.0])
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(i.tr("Filter"));
                let r = ui.text_edit_singleline(&mut filter);
                r.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::TextInput, true, "Command filter")
                });
            });
            ui.separator();
            let needle = filter.to_lowercase();
            egui::ScrollArea::vertical().show(ui, |ui| {
                egui::Grid::new("config_command_browser")
                    .striped(true)
                    .num_columns(4)
                    .show(ui, |ui| {
                        for h in ["Reference id", "Command", "Signature", "Requirement"] {
                            ui.strong(i.tr(h));
                        }
                        ui.end_row();
                        for l in ca::CATALOGUE {
                            let def = l.id.and_then(|id| state.actions.get(id));
                            let signature = match &def {
                                Some(d) => signature(d),
                                None => i.tr("planned").to_string(),
                            };
                            let row =
                                format!("{} {} {}", l.reference, l.id.unwrap_or(""), signature);
                            if !needle.is_empty() && !row.to_lowercase().contains(&needle) {
                                continue;
                            }
                            ui.monospace(l.reference);
                            match &def {
                                Some(d) => {
                                    ui.monospace(d.id).on_hover_text(d.description);
                                }
                                None => {
                                    ui.weak("—");
                                }
                            }
                            ui.label(signature);
                            ui.label(l.requirement);
                            ui.end_row();
                        }
                    });
            });
        });
    if let Some(w) = state.config_workbench.as_mut() {
        w.command_browser = open.then_some(filter);
    }
}

/// A command's signature: its parameters in order, optional ones in brackets with their
/// defaults.
pub fn signature(d: &ActionDef) -> String {
    let parts: Vec<String> = d
        .params
        .iter()
        .map(|p| {
            if !p.optional {
                p.name.to_string()
            } else if p.default.is_empty() {
                format!("[{}]", p.name)
            } else {
                format!("[{} = {}]", p.name, p.default)
            }
        })
        .collect();
    format!("({})", parts.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use crate::config_workbench_ui::CONNECTION_SETTING;
    use crate::dock::{self, Tab};
    use seized_core::config_component::Datum;
    use seized_core::config_form as cfm;
    use seized_core::config_model::AssemblyKind;
    use seized_core::value::Value;

    fn configurator(dir: &Path) -> crate::actions::tests::Checked {
        let mut s = test_state(dir);
        s.settings
            .set(CONNECTION_SETTING, Value::Text(String::new()))
            .unwrap();
        s.open_configurator().unwrap();
        s.switch_model(&dir.join("m.sscm"), false).unwrap();
        s
    }

    fn str(t: &str) -> Datum {
        Datum::Str(t.into())
    }

    #[test]
    fn the_browser_lists_the_catalogue_with_signatures() {
        // ECU-048 AC: every id of the catalogue, with its signature.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = configurator(tmp.path());
        for l in ca::CATALOGUE {
            if let Some(id) = l.id {
                assert!(s.actions.get(id).is_some(), "{} is not registered", id);
                assert!(ca::is_command(id), "{id} is no command");
            }
        }
        let copy = s.actions.get("config.copy_files").unwrap();
        assert_eq!(
            signature(copy),
            "(Sources, Destination, [Overwrite = false])"
        );
        s.config_workbench.as_mut().unwrap().command_browser = Some(String::new());
        let mut h = egui_kittest::Harness::<crate::actions::tests::Checked>::builder()
            .with_size(egui::vec2(900.0, 2400.0))
            .build_ui_state(
                |ui: &mut egui::Ui, s: &mut crate::actions::tests::Checked| {
                    command_browser(s, ui.ctx())
                },
                s,
            );
        h.run();
        use egui_kittest::kittest::Queryable;
        for l in ca::CATALOGUE {
            assert!(
                h.query_all_by_label(l.reference).count() >= 1,
                "{} listed",
                l.reference
            );
        }
        assert!(
            h.query_by_label("(Sources, Destination, [Overwrite = false])")
                .is_some()
        );
        assert!(h.query_all_by_label("planned").count() >= 1);
    }

    #[test]
    fn copy_zip_libraries_open_and_save() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = configurator(tmp.path());
        let d = tmp.path();
        // ECU-064 AC: two files onto existing copies, replaced without asking.
        std::fs::create_dir_all(d.join("out")).unwrap();
        for (n, old) in [("a.txt", "old a"), ("b.txt", "old b")] {
            std::fs::write(d.join(n), format!("new {n}")).unwrap();
            std::fs::write(d.join("out").join(n), old).unwrap();
        }
        let files = |n: &str| d.join(n).display().to_string();
        let sources = Datum::List(vec![str(&files("a.txt")), str(&files("b.txt"))]);
        let refused =
            s.run_config_command("config.copy_files", &[sources.clone(), str(&files("out"))]);
        assert!(refused.unwrap_err().contains("overwrite"));
        s.run_config_command(
            "config.copy_files",
            &[sources, str(&files("out")), Datum::Bool(true)],
        )
        .unwrap();
        assert_eq!(
            std::fs::read_to_string(d.join("out/a.txt")).unwrap(),
            "new a.txt"
        );
        assert_eq!(
            std::fs::read_to_string(d.join("out/b.txt")).unwrap(),
            "new b.txt"
        );
        // A folder is copied with what it holds.
        s.run_config_command(
            "config.copy_files",
            &[str(&files("out")), str(&files("copy"))],
        )
        .unwrap();
        assert!(d.join("copy/b.txt").is_file());
        // ECU-085 AC: a trailing slash zips the folder's contents only.
        let names = |zip: &Path| -> Vec<String> {
            let mut v: Vec<String> = seized_io::list_file::unzip(&std::fs::read(zip).unwrap())
                .unwrap()
                .into_iter()
                .map(|(n, _)| n)
                .collect();
            v.sort();
            v
        };
        s.run_config_command(
            "config.zip",
            &[
                Datum::Null,
                str(&format!("{}/", files("out"))),
                str(&files("contents")),
            ],
        )
        .unwrap();
        assert_eq!(names(&d.join("contents.zip")), ["a.txt", "b.txt"]);
        s.run_config_command("config.zip", &[str("P"), str(&files("out")), str("whole")])
            .unwrap();
        assert_eq!(names(&d.join("whole.zip")), ["out/a.txt", "out/b.txt"]);
        assert!(
            s.run_config_command("config.zip", &[Datum::Null, str(&files("out")), str("rel")])
                .unwrap_err()
                .contains("context")
        );

        // ECU-075 AC: removing a library not imported is no error, a missing one is.
        for (n, im) in [
            ("L", vec!["Base".to_string()]),
            ("M", vec!["Base".to_string()]),
        ] {
            s.new_config_assembly(AssemblyKind::Library, n, &im)
                .unwrap();
        }
        let l = cc::class_named(s.config_doc().unwrap(), "L.Motor")
            .map(|c| c.id)
            .unwrap_or_else(|| {
                let lib = cm::assemblies(s.config_doc().unwrap(), AssemblyKind::Library)
                    .into_iter()
                    .find(|a| cm::name(a) == "L")
                    .unwrap()
                    .id;
                s.new_config_class(lib, "Motor", cc::MECHATRONIC).unwrap()
            });
        s.config_commit("top", cc::set_levels(l, &[], true))
            .unwrap();
        s.config_commit(
            "form",
            vec![cfm::set_form_ui(
                l,
                "<uis><form id='main' title='Main'/><form id='info' title='Info'/></uis>",
            )],
        )
        .unwrap();
        let p = s
            .new_config_assembly(AssemblyKind::Project, "P", &["L".into()])
            .unwrap();
        let root = cm::mechatronic_root_of(s.config_doc().unwrap(), p).unwrap();
        let m1 = s.drop_config_class(root, "L.Motor").unwrap();
        s.run_config_command("config.remove_libraries", &[str("P"), str("M")])
            .unwrap();
        assert!(
            s.run_config_command("config.remove_libraries", &[str("P"), str("Nowhere")])
                .unwrap_err()
                .contains("There is no library Nowhere")
        );
        // Base stays: L needs it (ECM-004).
        assert_eq!(
            cm::imports(s.config_doc().unwrap().get(p).unwrap()),
            ["L", "Base"]
        );
        // ECU-078 AC: #Page: opens that page.
        let name = cm::absolute_name(s.config_doc().unwrap(), m1);
        s.run_config_command("config.open", &[str(&format!("{name}#Page:info"))])
            .unwrap();
        assert!(dock::contains(
            &s.dock,
            Tab::ConfigForm(m1, cfm::page_key("info"))
        ));
        assert!(
            s.run_config_command("config.open", &[str(&format!("{name}#Page:nope"))])
                .is_err()
        );
        // ECU-078: a file of the project opens with the system's program.
        s.run_config_command("config.open_resource", &[str("P"), str("out/a.txt")])
            .unwrap();
        assert!(s.launch.take().unwrap().ends_with("out/a.txt"));
        // ECU-079: saving for an object saves the model.
        s.run_config_command("config.save", &[str(&name)]).unwrap();
        assert!(!s.config_model_dirty());
        s.config_workbench = None;

        // ECU-079 AC: a job chains save, then export.
        let export = d.join("export.sscmx");
        let def = d.join("chain.jmx");
        std::fs::write(
            &def,
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<jobdefinition name=\"Chain\" model=\"m.sscm\"><actions>
  <action name=\"config.save\" arguments=\"List{{'{name}'}}\"/>
  <action name=\"config.export_model\" arguments=\"List{{{}}}\"/>
</actions></jobdefinition>",
                crate::actions::tests::path_literal(&export)
            ),
        )
        .unwrap();
        let mut s = test_state(d);
        let r = s
            .run_job(&def, None, None, crate::config_jobs::JobStart::default())
            .unwrap();
        assert!(r.ok, "{r:?}");
        assert!(export.is_file(), "the export ran after the save");
    }
}
