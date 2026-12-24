//! Discipline resources in the application (T11.31; spec ECM-009, ECM-010, ECT-024,
//! ECA-036, ECA-042, ECT-027): a resource's interface read from its file (a macro, a text
//! template), "create model from resources" on a library or unit, synchronizing with changed
//! resources in a view that compares the parameters, internal resources, and capsules'
//! interface parameters.

use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::config_component as cc;
use seized_core::config_model as cm;
use seized_core::config_prefs as cp;
use seized_core::config_resource::{self as cr, Diff, Interface, Resolution, Row};
use seized_core::object::ObjectId;

use crate::state::AppState;

/// The component this module logs as (ECA-032).
const LOG_COMPONENT: &str = "ResourceSynchronizer";

pub const GLOBAL_UNIT_VAR: &str = "config_model.global_parameter_unit";
pub const DISCIPLINE_UNIT_VAR: &str = "config_model.discipline_parameter_unit";
pub const CREATE_PARAMETERS_VAR: &str = "config_model.create_parameters";
pub const CREATE_UNITS_VAR: &str = "config_model.create_parameter_units";
pub const INTERNAL_VAR: &str = "config_model.internal_resources";
pub const STRUCTURE_VAR: &str = "config_model.macro_structure_parameter";

/// The resources part of the workbench.
#[derive(Debug, Clone, Default)]
pub struct ResourceState {
    /// The folder "create model from resources" reads.
    pub folder: String,
    /// Its rows, each with whether it is selected.
    pub rows: Vec<(bool, Row)>,
    /// Only the selected rows are created.
    pub selection_only: bool,
    /// The class the selected rows are changed to.
    pub class: String,
    /// The synchronization view: what changed per class.
    pub diffs: Vec<Diff>,
    /// The folder resources are externalized into.
    pub export_folder: String,
}

/// The files below `dir`, relative to it with `/` separators, in order.
fn files_below(dir: &Path) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).map_err(|e| format!("{}: {e}", d.display()))? {
            let p = e.map_err(|e| e.to_string())?.path();
            if p.is_dir() {
                todo.push(p);
            } else if let Ok(rel) = p.strip_prefix(dir) {
                out.push(
                    rel.components()
                        .map(|c| c.as_os_str().to_string_lossy().into_owned())
                        .collect::<Vec<_>>()
                        .join("/"),
                );
            }
        }
    }
    out.sort();
    Ok(out)
}

fn is_macro(p: &Path) -> bool {
    p.extension().is_some_and(|e| {
        let e = e.to_string_lossy().to_lowercase();
        e == "sschpm" || e == "sschwm"
    })
}

impl AppState {
    /// The resolution the model variables ask for (ECA-036, ECA-042).
    pub fn config_resolution(&self) -> Resolution {
        let text = |k: &str| self.model_var(k).trim().to_string();
        Resolution {
            global_unit: text(GLOBAL_UNIT_VAR),
            discipline_unit: text(DISCIPLINE_UNIT_VAR),
            create_parameters: self.model_flag(CREATE_PARAMETERS_VAR),
            create_units: self.model_flag(CREATE_UNITS_VAR),
            structure_parameter: text(STRUCTURE_VAR),
        }
    }

    /// The file of discipline component or class `id`'s resource: an internal one written to
    /// the resource cache, else the resource path (ECM-010).
    pub(crate) fn resource_file(&self, id: ObjectId, path: &str) -> Result<PathBuf, String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        // An image or a data source holds its own; a component's class may inherit it.
        let own = doc
            .get(id)
            .is_some_and(|o| seized_core::config_source::is_source(&o.class));
        if let Some(holder) = if own { Some(id) } else { holder(doc, id) }
            && let Some(bytes) = cr::internal(doc, holder)
        {
            let bytes = bytes?;
            let name = Path::new(path)
                .file_name()
                .map_or_else(|| "resource".into(), |n| n.to_string_lossy().into_owned());
            let dir = self.config_temp_dir().join("seized-resources");
            std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            let file = dir.join(format!("{holder}-{name}"));
            // Written once: a data source may have it open, and its date says when it changed.
            if std::fs::read(&file).ok().as_deref() != Some(&bytes[..]) {
                std::fs::write(&file, bytes).map_err(|e| format!("{}: {e}", file.display()))?;
            }
            return Ok(file);
        }
        self.external_file(id, path)
    }

    /// The file outside the model that object `id` names as `path`: a component's resource, an
    /// image in the folders for images, a data file beside the model or in the folder of the
    /// preferences (ECA-025).
    fn external_file(&self, id: ObjectId, path: &str) -> Result<PathBuf, String> {
        use seized_core::config_source as cs;
        let class = self.config_doc().and_then(|d| d.get(id)).map(|o| &*o.class);
        if class == Some(cs::IMAGE_CLASS) {
            let path = self.project_path_vars().expand(path);
            return Ok(self.image_folders().file(&path.map_err(|e| e.to_string())?));
        }
        let beside = self.model_resource(path)?;
        if class == Some(cs::SOURCE_CLASS) && !beside.exists() {
            let folder = self.settings.text(cp::DATA_FOLDER_SETTING);
            let there = self.resolve_resource_path(&folder)?.join(path.trim());
            if there.exists() {
                return Ok(there);
            }
        }
        Ok(beside)
    }

    /// The configurator's macro folder (ECA-045): an absolute value as it is, a relative one
    /// below the resource root and the macros folder; none when not set. The resource root
    /// itself follows the path rule (ECA-026).
    pub fn config_macro_folder(&self) -> Result<Option<PathBuf>, String> {
        self.composed_folder("config_model.macro_folder", true)
    }

    /// The configurator's image folder (ECA-045): an absolute value as it is, a relative one
    /// below the resource root; none when not set.
    pub fn config_image_folder(&self) -> Result<Option<PathBuf>, String> {
        self.composed_folder("config_model.image_folder", false)
    }

    fn composed_folder(&self, key: &str, macros: bool) -> Result<Option<PathBuf>, String> {
        let vars = self.project_path_vars();
        let expand = |text: String| -> Result<PathBuf, String> {
            vars.expand(text.trim())
                .map(PathBuf::from)
                .map_err(|e| e.to_string())
        };
        let v = expand(self.model_var(key))?;
        if v.as_os_str().is_empty() {
            return Ok(None);
        }
        // `join` keeps an absolute part as it is: an absolute macros folder or value
        // overrides what comes before it. A relative resource root lies in the global
        // resource root, else the installation folder (ECA-026, ADR-0182).
        let mut base =
            self.resolve_resource_path(&self.settings.text("user.configurator.resource_root"))?;
        if macros {
            base = base.join(expand(self.settings.text("user.macros_dir"))?);
        }
        Ok(Some(base.join(v)))
    }

    /// ECM-046: component class `class`'s macro opened for editing in a project of its own,
    /// unless the model variables keep macros to the external program.
    pub fn edit_config_macro(&mut self, class: ObjectId) -> Result<PathBuf, String> {
        if self.model_flag("config_model.edit_macros_externally") {
            return Err("Macros are edited only in the external program".into());
        }
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let path = doc
            .get(class)
            .map(|o| {
                o.text(seized_core::config_discipline::RESOURCE_KEY)
                    .to_string()
            })
            .filter(|p| !p.trim().is_empty())
            .ok_or("The component references no macro")?;
        let file = self.resource_file(class, &path)?;
        if !is_macro(&file) {
            return Err(format!("{path} is no macro"));
        }
        let dir = self
            .config_temp_dir()
            .join("seized-macro-edit")
            .join(class.to_string());
        let _ = std::fs::remove_dir_all(&dir);
        let name = file
            .file_stem()
            .map_or_else(|| "Macro".into(), |n| n.to_string_lossy().into_owned());
        self.create_project(&dir, &name)?;
        if file
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("sschpm"))
        {
            let mut d = self.page_macro_paste(&file, None)?;
            d.overwrite = true;
            self.unattended(|s| s.paste_pages(&d))?;
        } else {
            let st = self.structure_of(None);
            let n = self.suggest_page_name(&st);
            let page =
                self.create_page_in(&n, seized_core::PageType::SchematicMultiLine, "", &st)?;
            let doc = seized_store::macro_file::read(&file)?;
            let letter = seized_core::macros::variants(&doc)
                .first()
                .map(|v| v.letter)
                .ok_or_else(|| format!("{} holds no variant", file.display()))?;
            self.unattended(|s| s.place_macro(&file, letter, page, seized_geom::pt(100.0, 100.0)))?;
        }
        self.status = format!(
            "Editing {}: save the macro over it, then synchronize the component",
            file.display()
        );
        Ok(dir)
    }

    /// What resource file `file` offers (ECM-010): a macro's placeholder variables, sockets and
    /// plugs; a text resource's parameter sequences, read by the parser of the text discipline
    /// class `class` belongs to (the default tokens otherwise).
    pub fn resource_interface(
        &self,
        class: Option<ObjectId>,
        file: &Path,
    ) -> Result<Interface, String> {
        if is_macro(file) {
            let doc = seized_store::macro_file::read(file)?;
            let mut iface = cr::macro_interface(&doc)?;
            // ECM-043, ECA-041: a window macro's variant is chosen by a parameter, its first
            // variant by default.
            let variant = self
                .model_var("config_model.variant_parameter")
                .trim()
                .to_string();
            let window = file
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("sschwm"));
            if window && !variant.is_empty() && !iface.parameters.iter().any(|p| p.name == variant)
            {
                let first = seized_core::macros::variants(&doc)
                    .first()
                    .map(|v| v.letter.to_string())
                    .unwrap_or_default();
                iface.parameters.push(cr::Offered {
                    name: variant,
                    ty: "String".into(),
                    default: first,
                    comment: "The macro variant (ECA-041)".into(),
                });
            }
            return Ok(iface);
        }
        let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
        let parser = self
            .config_doc()
            .zip(class)
            .and_then(|(doc, c)| {
                let co = doc.get(c)?;
                seized_core::config_text_discipline::disciplines(doc)
                    .into_iter()
                    .filter_map(|n| seized_core::config_text_discipline::discipline(doc, &n))
                    .find(|d| cc::is_a(doc, co, &d.top))
                    .map(|d| d.parser)
            })
            .unwrap_or_default();
        Ok(cr::text_interface(&text, &parser))
    }

    /// "Create model from resources" (ECM-009): the rows for the files below `folder` under
    /// library or unit `at`.
    pub fn scan_resources(&self, at: ObjectId, folder: &Path) -> Result<Vec<Row>, String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let files: Vec<(String, String)> = files_below(folder)?
            .into_iter()
            .map(|rel| {
                let full = folder.join(&rel);
                // A resource below the model's folder is referenced relative to it.
                let base = self.config_base_dir();
                let r = full
                    .strip_prefix(&base)
                    .map_or_else(|_| full.display().to_string(), |p| p.display().to_string());
                (rel, r)
            })
            .collect();
        Ok(cr::rows(doc, at, &files))
    }

    /// Creates the components of `rows` under library or unit `at` (ECM-009): their units,
    /// classes, resources (internalized when the preferences ask) and parameters. Returns how
    /// many were created.
    pub fn create_from_resources(&mut self, at: ObjectId, rows: &[Row]) -> Result<usize, String> {
        self.log_config_action("Create model from resources");
        let res = self.config_resolution();
        let doc = self.config_doc().ok_or("Choose a model file")?.clone();
        let mut read = |r: &Row| {
            let f = self.model_resource(&r.resource)?;
            self.resource_interface(None, &f)
        };
        let mut w = cr::create(&doc, at, rows, &res, &mut read)?;
        let created: Vec<ObjectId> = w
            .doc
            .iter()
            .filter(|c| cr::path_key(c).is_some() && doc.get(c.id).is_none())
            .map(|c| c.id)
            .collect();
        if self.model_flag(INTERNAL_VAR) {
            for c in &created {
                // Scanned files are named in full or beside the model, whatever they become.
                let path = cr::path(&w.doc, *c);
                let bytes = std::fs::read(self.model_resource(&path)?)
                    .map_err(|e| format!("{path}: {e}"))?;
                let ch = cr::internalize(*c, &bytes);
                seized_core::command::apply_raw(&mut w.doc, vec![ch.clone()]);
                w.changes.push(ch);
            }
        }
        for m in &w.messages {
            self.log_config(
                LOG_COMPONENT,
                seized_core::config_log::Severity::Warning,
                m,
                None,
            );
        }
        self.config_commit("Create model from resources", w.changes)?;
        Ok(created.len())
    }

    /// Synchronize (ECM-010): the classes of `scope` whose resource offers something else
    /// than they hold, shown in the synchronization view. With `update`, internal resources
    /// are first replaced from their files ("update and synchronize").
    pub fn synchronize_resources(
        &mut self,
        scope: ObjectId,
        update: bool,
    ) -> Result<usize, String> {
        self.log_config_action("Synchronize");
        let doc = self.config_doc().ok_or("Choose a model file")?.clone();
        if update {
            let mut cs = Vec::new();
            for c in cr::resource_classes(&doc, scope) {
                if cr::internal(&doc, c).is_some() {
                    let path = doc
                        .get(c)
                        .map(|o| {
                            o.text(seized_core::config_discipline::RESOURCE_KEY)
                                .to_string()
                        })
                        .unwrap_or_default();
                    let bytes = std::fs::read(self.model_resource(&path)?)
                        .map_err(|e| format!("{path}: {e}"))?;
                    cs.push(cr::internalize(c, &bytes));
                }
            }
            if !cs.is_empty() {
                self.config_commit("Update internal resources", cs)?;
            }
        }
        let doc = self.config_doc().ok_or("Choose a model file")?.clone();
        let mut diffs = Vec::new();
        for c in cr::resource_classes(&doc, scope) {
            let path = doc
                .get(c)
                .map(|o| {
                    o.text(seized_core::config_discipline::RESOURCE_KEY)
                        .to_string()
                })
                .unwrap_or_default();
            let file = match self.resource_file(c, &path) {
                Ok(f) => f,
                Err(e) => {
                    self.log_config(
                        LOG_COMPONENT,
                        seized_core::config_log::Severity::Warning,
                        &e,
                        Some(c),
                    );
                    continue;
                }
            };
            match self.resource_interface(Some(c), &file) {
                Ok(iface) => {
                    let d = cr::diff(&doc, c, &iface)?;
                    if !d.is_empty() {
                        diffs.push(d);
                    }
                }
                Err(e) => self.log_config(
                    LOG_COMPONENT,
                    seized_core::config_log::Severity::Warning,
                    &format!("{path}: {e}"),
                    Some(c),
                ),
            }
        }
        let n = diffs.len();
        let changed: Vec<ObjectId> = diffs.iter().map(|d| d.class).collect();
        self.workbench()?.resources.diffs = diffs;
        self.report_filter_conflict(&changed);
        Ok(n)
    }

    /// Save in the synchronization view (ECM-010): the changes of class `class` applied.
    pub fn apply_synchronization(&mut self, class: ObjectId) -> Result<(), String> {
        let w = self.workbench()?;
        let k = w
            .resources
            .diffs
            .iter()
            .position(|d| d.class == class)
            .ok_or("Nothing to synchronize for this class")?;
        let d = w.resources.diffs.remove(k);
        let res = self.config_resolution();
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let w = cr::apply(doc, &d, &res)?;
        self.config_commit("Synchronize", w.changes)
    }

    /// Internalize the external files of `scope` (ECM-010, ECM-026, ECM-027).
    pub fn internalize_resources(&mut self, scope: ObjectId) -> Result<usize, String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let mut cs = Vec::new();
        for c in cr::with_files(doc, scope) {
            if cr::internal(doc, c).is_none() {
                cs.push(self.internalized(c, &cr::path(doc, c))?);
            }
        }
        let n = cs.len();
        if n > 0 {
            self.config_commit("Internalize resources", cs)?;
        }
        Ok(n)
    }

    /// The change taking the file `path` of object `id` into the model.
    pub(crate) fn internalized(
        &self,
        id: ObjectId,
        path: &str,
    ) -> Result<seized_core::command::Change, String> {
        let file = self.external_file(id, path)?;
        let bytes = std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        Ok(cr::internalize(id, &bytes))
    }

    /// Externalize the internal files of `scope` into `folder` (ECM-010): each written under
    /// its file name and referenced there. A file of the same name with another content is not
    /// overwritten.
    pub fn externalize_resources(
        &mut self,
        scope: ObjectId,
        folder: &Path,
    ) -> Result<usize, String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        let mut cs = Vec::new();
        for c in cr::with_files(doc, scope) {
            let Some(bytes) = cr::internal(doc, c) else {
                continue;
            };
            let bytes = bytes?;
            let path = cr::path(doc, c);
            let name = Path::new(&path)
                .file_name()
                .map_or_else(|| format!("{c}"), |n| n.to_string_lossy().into_owned());
            let file = folder.join(name);
            if std::fs::read(&file).is_ok_and(|there| there != bytes) {
                return Err(format!(
                    "{} exists with another content; externalize {} into another folder",
                    file.display(),
                    cm::absolute_name(doc, c)
                ));
            }
            std::fs::write(&file, bytes).map_err(|e| format!("{}: {e}", file.display()))?;
            cs.extend(cr::externalize(doc, c, &file.display().to_string()));
        }
        let n = cs.len() / 2;
        if n > 0 {
            self.config_commit("Externalize resources", cs)?;
        }
        Ok(n)
    }

    /// ECT-027: the capsule's interface parameters for its installed component.
    pub fn add_capsule_interface(
        &mut self,
        capsule: ObjectId,
        installed: ObjectId,
    ) -> Result<(), String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let cs = cr::add_interface_parameters(doc, capsule, installed)?;
        self.config_commit("Add interface parameters", cs)
    }
}

/// The class providing the resource of component or class `id`: it or its nearest
/// superclass that names one.
fn holder(doc: &seized_core::object::Document, id: ObjectId) -> Option<ObjectId> {
    let o = doc.get(id)?;
    let c = if o.class == cc::CLASS_CLASS {
        o
    } else {
        cc::class_named(doc, o.text(cc::OF_KEY))?
    };
    cc::ancestors(doc, c)
        .into_iter()
        .find(|a| {
            !a.text(seized_core::config_discipline::RESOURCE_KEY)
                .trim()
                .is_empty()
        })
        .map(|a| a.id)
}

/// The resources section of a library, unit or class (ECM-009, ECM-010).
pub(crate) fn section(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    doc: &seized_core::object::Document,
    at: ObjectId,
    r: &mut ResourceState,
    asks: &mut Vec<crate::config_workbench_ui::Ask>,
) {
    let container = doc
        .get(at)
        .is_some_and(|o| o.class == cm::ASSEMBLY_CLASS || o.class == cm::UNIT_CLASS);
    egui::CollapsingHeader::new(i.tr("Resources"))
        .id_salt("config_resources")
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.button(i.tr("Synchronize")).clicked() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.synchronize_resources(at, false).map(drop)
                    }));
                }
                if ui.button(i.tr("Update and synchronize")).clicked() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.synchronize_resources(at, true).map(drop)
                    }));
                }
                if ui.button(i.tr("Internalize resources")).clicked() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.internalize_resources(at).map(drop)
                    }));
                }
                let l = ui.label(i.tr("Folder"));
                ui.add(egui::TextEdit::singleline(&mut r.export_folder).desired_width(140.0))
                    .labelled_by(l.id);
                if ui.button(i.tr("Externalize resources")).clicked() {
                    let f = PathBuf::from(r.export_folder.trim());
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.externalize_resources(at, &f).map(drop)
                    }));
                }
            });
            // The synchronization view: unchanged grey, removed struck through, added plain.
            for d in &r.diffs {
                ui.separator();
                let class = d.class;
                ui.horizontal(|ui| {
                    ui.strong(cm::absolute_name(doc, class));
                    if ui.button(i.tr("Save")).clicked() {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.apply_synchronization(class)
                        }));
                    }
                });
                for n in &d.unchanged {
                    ui.weak(n);
                }
                for n in &d.removed {
                    ui.label(egui::RichText::new(n).strikethrough());
                }
                for p in &d.added {
                    ui.label(format!("{} – {}", p.name, p.ty));
                }
                if d.description.0 != d.description.1 {
                    ui.label(format!("{} ▶ {}", d.description.0, d.description.1));
                }
            }
            if !container {
                return;
            }
            ui.separator();
            ui.strong(i.tr("Create model from resources"));
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Folder"));
                ui.text_edit_singleline(&mut r.folder).labelled_by(l.id);
                if ui.button(i.tr("Scan")).clicked() {
                    let f = PathBuf::from(r.folder.trim());
                    asks.push(Box::new(move |s: &mut AppState| {
                        let rows = s.scan_resources(at, &f)?;
                        s.workbench()?.resources.rows =
                            rows.into_iter().map(|x| (false, x)).collect();
                        Ok(())
                    }));
                }
            });
            if r.rows.is_empty() {
                return;
            }
            egui::Grid::new("config_resource_rows")
                .striped(true)
                .show(ui, |ui| {
                    let heads: Vec<egui::Id> = ["", "Path", "Unit", "Name", "Class", "Existing"]
                        .iter()
                        .map(|h| ui.strong(i.tr(h)).id)
                        .collect();
                    ui.end_row();
                    for (on, row) in &mut r.rows {
                        ui.checkbox(on, "").labelled_by(heads[3]);
                        ui.label(&row.resource);
                        ui.label(row.units.join("."));
                        ui.label(&row.name);
                        ui.label(&row.class);
                        ui.label(if row.existing {
                            i.tr("Yes")
                        } else {
                            i.tr("No")
                        });
                        ui.end_row();
                    }
                });
            ui.horizontal_wrapped(|ui| {
                let l = ui.label(i.tr("Class"));
                ui.add(egui::TextEdit::singleline(&mut r.class).desired_width(160.0))
                    .labelled_by(l.id);
                if ui.button(i.tr("Change")).clicked() {
                    for (on, row) in &mut r.rows {
                        if *on {
                            row.class = r.class.trim().to_string();
                        }
                    }
                }
                ui.checkbox(&mut r.selection_only, i.tr("For selection only"));
                if ui.button(i.tr("Finish")).clicked() {
                    let rows: Vec<Row> = r
                        .rows
                        .iter()
                        .filter(|(on, _)| *on || !r.selection_only)
                        .map(|(_, x)| x.clone())
                        .collect();
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.create_from_resources(at, &rows)?;
                        s.workbench()?.resources.rows.clear();
                        Ok(())
                    }));
                }
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use crate::config_workbench_ui::CONNECTION_SETTING;
    use seized_core::config_discipline as cd;
    use seized_core::config_model::AssemblyKind;
    use seized_core::placeholder as ph;
    use seized_core::text;
    use seized_core::value::Value;
    use seized_geom::pt;

    /// A page macro with `n` function texts (variables `Functiontext1..n` of a placeholder)
    /// and `n` input sockets (`#<Socket:Input1..n>`), authored in a scratch project.
    fn page_macro(s: &mut AppState, dir: &Path, n: usize) -> PathBuf {
        s.create_project(&dir.join(format!("authoring{n}")), "Authoring")
            .unwrap();
        let st = s.structure_of(None);
        let name = s.suggest_page_name(&st);
        let page = s
            .create_page_in(&name, seized_core::PageType::SchematicMultiLine, "", &st)
            .unwrap();
        let mut cs = Vec::new();
        let mut data = ph::Data::default();
        for k in 1..=n {
            let y = 10.0 * k as f64;
            let (_, c) = text::new_text(
                page,
                pt(100.0, y),
                [(
                    text::CONTENT_KEY,
                    Value::Text(cd::socket_token(&format!("Input{k}"))),
                )],
            );
            cs.push(c);
            let (label, c) = text::new_text(
                page,
                pt(50.0, y),
                [(text::CONTENT_KEY, Value::Text("text".into()))],
            );
            cs.push(c);
            data.bind(label, text::CONTENT_KEY, 0, &format!("<Functiontext{k}>"))
                .unwrap();
        }
        s.project.as_mut().unwrap().session.commit("t", cs).unwrap();
        let (_, c) = ph::new(page, pt(10.0, 10.0), "Texts", &data);
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("t", vec![c])
            .unwrap();
        let folder = dir.join("macros").join("Page");
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("Page.sschpm");
        let _ = std::fs::remove_file(&file);
        s.write_page_macro(
            &[page],
            &file,
            "Page",
            seized_core::macros::Variant::new('A'),
            false,
        )
        .unwrap();
        file
    }

    fn library(s: &mut AppState, dir: &Path) -> ObjectId {
        s.settings
            .set(CONNECTION_SETTING, Value::Text(String::new()))
            .unwrap();
        s.open_configurator().unwrap();
        s.switch_model(&dir.join("m.sscm"), false).unwrap();
        s.new_config_assembly(
            AssemblyKind::Library,
            "L",
            &["Base".into(), "Schematic".into()],
        )
        .unwrap()
    }

    fn params(s: &AppState, class: &str) -> Vec<(String, String)> {
        let doc = s.config_doc().unwrap();
        let c = cc::class_named(doc, class).unwrap();
        cc::parameters(doc, c)
            .iter()
            .map(|p| (cm::name(p).to_string(), cc::param_type(doc, p)))
            .collect()
    }

    #[test]
    fn a_page_macro_becomes_a_component_and_follows_its_changes() {
        // ECT-024 AC: the Page component lists Functiontext1..8 (String) and Input1..8
        // (Socket); ECM-010 AC: a variable added to the macro shows as added after
        // synchronizing and is applied on save; ECA-042 AC: the structure parameter is a list.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        page_macro(&mut s, tmp.path(), 8);
        let l = library(&mut s, tmp.path());
        s.set_model_variable(STRUCTURE_VAR, "MacroStructure")
            .unwrap();
        let rows = s.scan_resources(l, &tmp.path().join("macros")).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(
            (rows[0].units.as_slice(), rows[0].class.as_str()),
            (&["Page".to_string()][..], cd::PAGE)
        );
        assert_eq!(s.create_from_resources(l, &rows).unwrap(), 1);
        let p = params(&s, "L.Page.Page");
        for k in 1..=8 {
            assert!(
                p.contains(&(format!("Functiontext{k}"), "String".into())),
                "{p:?}"
            );
            assert!(p.contains(&(format!("Input{k}"), "Socket".into())), "{p:?}");
        }
        assert!(p.contains(&("MacroStructure".into(), "List".into())));
        let class = cc::class_named(s.config_doc().unwrap(), "L.Page.Page")
            .unwrap()
            .id;
        let doc = s.config_doc().unwrap();
        let formula = cc::parameters(doc, doc.get(class).unwrap())
            .iter()
            .find(|x| cm::name(x) == "MacroStructure")
            .unwrap()
            .text(cc::FORMULA_KEY)
            .to_string();
        let structure = seized_core::config_formula::evaluate(doc, class, &formula).unwrap();
        assert!(
            matches!(structure, seized_core::config_component::Datum::List(ref v) if v.len() == 1)
        );
        // The macro gets a ninth input and text; synchronize shows them, save applies them.
        page_macro(&mut s, tmp.path(), 9);
        assert_eq!(s.synchronize_resources(l, false).unwrap(), 1);
        let d = s.config_workbench.as_ref().unwrap().resources.diffs[0].clone();
        let added: Vec<&str> = d.added.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(added, ["Functiontext9", "Input9"]);
        assert!(d.removed.is_empty());
        s.apply_synchronization(class).unwrap();
        assert!(params(&s, "L.Page.Page").contains(&("Input9".into(), "Socket".into())));
        assert_eq!(
            s.synchronize_resources(l, false).unwrap(),
            0,
            "in step again"
        );
    }

    #[test]
    fn internal_resources_are_read_from_the_model() {
        // ECM-010: internalized, the resource no longer needs its file; externalized, it is
        // written back and referenced there.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let file = page_macro(&mut s, tmp.path(), 2);
        let l = library(&mut s, tmp.path());
        s.set_model_variable(INTERNAL_VAR, "true").unwrap();
        let rows = s.scan_resources(l, &tmp.path().join("macros")).unwrap();
        s.create_from_resources(l, &rows).unwrap();
        let class = cc::class_named(s.config_doc().unwrap(), "L.Page.Page")
            .unwrap()
            .id;
        assert!(cr::internal(s.config_doc().unwrap(), class).is_some());
        std::fs::remove_file(&file).unwrap();
        let cached = s.resource_file(class, "macros/Page/Page.sschpm").unwrap();
        let iface = s.resource_interface(Some(class), &cached).unwrap();
        assert_eq!(iface.parameters.len(), 4, "{:?}", iface.parameters);
        let out = tmp.path().join("exported");
        assert_eq!(s.externalize_resources(l, &out).unwrap(), 1);
        assert!(out.join("Page.sschpm").exists());
        assert!(cr::internal(s.config_doc().unwrap(), class).is_none());
        assert_eq!(s.internalize_resources(l).unwrap(), 1);
    }
}
