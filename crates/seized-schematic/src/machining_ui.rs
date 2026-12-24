//! Machining exports in the application (T8.24, ADR-0126; spec MFG-001, MFG-002, MFG-014,
//! MFG-015, MFG-016, AUTO-035~): the export dialog with its machine schemes, the run writing
//! one file per machined field and its summary, and the `ExportNCData` action.

use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::action::{ActionContext, ActionError, ActionRegistry, Param};
use seized_core::format::Choice;
use seized_core::machining::{
    self as mc, DxfScheme, ExportKind, HoleMode, Scheme, Summary, TemplateScheme, ThreadDiameter,
};
use seized_core::nc_machines::{self as nc};
use seized_core::object::ObjectId;
use seized_core::outline::Outline;
use seized_core::props::class;
use seized_core::scheme::{DEFAULT_SCHEME, SchemeOrigin, SchemeSet};

use crate::export3d_scheme_ui as su;
use crate::i18n::I18n;
use crate::state::AppState;

/// The finest detail of item silhouettes in a drawing, in mm.
const SILHOUETTE_CELL: f64 = 0.5;

/// What file names, subdirectories and header fields are taken from.
const NAMED_BY: &[&str] = &[seized_core::function::CLASS, class::PROJECT];

/// One export run's request (MFG-001, AUTO-035).
#[derive(Debug, Clone, PartialEq)]
pub struct NcExport {
    pub kind: ExportKind,
    /// The machine scheme by name; Default when empty.
    pub scheme: String,
    /// The scheme as edited and not saved (MFG-016), instead of the stored one.
    pub edited: Option<Scheme>,
    /// Overrides the scheme's output directory.
    pub directory: Option<PathBuf>,
    /// Every item of every layout space instead of the selection.
    pub whole_project: bool,
    pub selection: Vec<ObjectId>,
    /// The material number's index (Perforex, MFG-007); the first when none.
    pub material: Option<usize>,
    /// Copper NC: the one file written, over the scheme's name (API-052).
    pub target_file: Option<PathBuf>,
    /// Copper NC: the material written, over the scheme's (AUTO-035).
    pub copper_material: Option<String>,
}

/// The header fields of a Perforex file (MFG-011): each row of the field description from
/// its properties (of the item, else the project), the others automatic; values cut to the
/// format, each cut reported.
fn perforex_header(
    doc: &seized_core::object::Document,
    project: Option<&seized_core::object::Object>,
    project_name: &str,
    field: &mc::Field,
    file_stem: &str,
    s: &nc::PerforexScheme,
    fmt: &seized_core::value::DisplayFormat,
) -> (seized_io::nc_machines::Header, Vec<String>) {
    let item = doc.get(field.item);
    let mut header = Vec::new();
    let mut messages = Vec::new();
    for f in nc::Field::ALL.iter().copied() {
        let row = s.fields.iter().find(|r| r.field == f.code());
        let value = match row.filter(|r| !r.properties.is_empty()) {
            Some(r) => r
                .properties
                .iter()
                .filter_map(|k| {
                    [item, project]
                        .into_iter()
                        .flatten()
                        .filter_map(|o| o.get(k))
                        .map(|v| v.display(fmt))
                        .find(|t| !t.trim().is_empty())
                })
                .collect::<Vec<_>>()
                .join(" "),
            None => match f {
                nc::Field::OrderName => project_name.to_string(),
                nc::Field::MainProgramName => file_stem.to_string(),
                nc::Field::RawPanelName => field.label.clone(),
                nc::Field::PartName => format!("{}{}", s.prefix, field.label),
                _ => String::new(),
            },
        };
        if let Some((v, cut)) = nc::fit(f, s.format(), &value) {
            header.push((f, v));
            messages.extend(cut);
        }
    }
    (header, messages)
}

/// The user outline `name` in `dir`, the file found by name with or without extension.
pub(crate) fn user_outline(dir: &Path, name: &str) -> Option<Outline> {
    let want = name.trim();
    let path = seized_store::outline_file::list(dir)
        .into_iter()
        .find(|p| {
            p.file_name()
                .is_some_and(|f| f.to_string_lossy().eq_ignore_ascii_case(want))
                || p.file_stem()
                    .is_some_and(|f| f.to_string_lossy().eq_ignore_ascii_case(want))
        })?;
    seized_store::outline_file::load(&path).ok()
}

impl AppState {
    /// The schemes of an export kind: Default and the user's (ADR-0126).
    pub fn machining_schemes(&self, kind: ExportKind) -> SchemeSet {
        let mut set = SchemeSet::new(&kind.group(), Scheme::shipped(kind).to_values());
        let user = self.env.user();
        let _ = seized_store::scheme_store::load(&mut set, &self.config, &user, None);
        set
    }

    pub(crate) fn machining_scheme(&self, kind: ExportKind, name: &str) -> Result<Scheme, String> {
        let name = if name.trim().is_empty() {
            DEFAULT_SCHEME
        } else {
            name.trim()
        };
        self.machining_schemes(kind)
            .get(name)
            .and_then(|s| Scheme::from_values(&s.values))
            .filter(|s| s.kind() == kind)
            .ok_or_else(|| format!("There is no {} scheme {name}", kind.label()))
    }

    /// A machining export (MFG-001, MFG-002, MFG-016): the checks, one file per machined
    /// field, and the summary. Nothing is written to the project.
    pub fn export_nc_data(&mut self, req: &NcExport) -> Result<Summary, String> {
        let mut scheme = match &req.edited {
            Some(edited) => edited.clone(),
            None => self.machining_scheme(req.kind, &req.scheme)?,
        };
        if let (Scheme::CopperNc(s), Some(m)) = (&mut scheme, &req.copper_material) {
            s.material.clone_from(m);
        }
        scheme.check()?;
        if matches!(
            scheme,
            Scheme::CopperNc(_) | Scheme::CopperDxf(_) | Scheme::PipeBending(_)
        ) {
            return self.export_bending(req, &scheme);
        }
        let p = self.project.as_ref().ok_or("no project is open")?;
        let p_root = p.root;
        let doc = &p.session.doc;
        let items = mc::selection(doc, &req.selection, req.whole_project);
        if items.is_empty() {
            return Err(
                "Select NC-relevant items in the layout space, or export the whole project".into(),
            );
        }
        let mut checks: Vec<String> = mc::field_size_check(doc, &items)
            .into_iter()
            .chain(mc::mounting_check(doc, &items))
            .map(|(_, m)| m)
            .collect();
        let list = mc::fields(doc, &items, mc::Zero::of(&self.settings));
        let base = match &req.directory {
            Some(d) => d.clone(),
            None => PathBuf::from(
                self.project_path_vars()
                    .expand_reference(&scheme.output().directory),
            ),
        };
        let names = mc::file_names(
            doc,
            doc.get(p.root),
            &list.fields,
            scheme.output(),
            req.kind,
            &self.display_format(),
        );
        let macros = self.macros_dir.clone();
        let mut resolve = |name: &str| user_outline(&macros, name);
        let mut summary = Summary {
            kind: req.kind.label().to_string(),
            scheme: if req.scheme.trim().is_empty() {
                DEFAULT_SCHEME.to_string()
            } else {
                req.scheme.trim().to_string()
            },
            not_exported: list.not_exported.clone(),
            ..Summary::default()
        };
        let project_path = p.path.clone();
        let vars = self.project_path_vars();
        let material = req.material.unwrap_or(0);
        if let Scheme::PerforexBc(ps) | Scheme::PerforexLc(ps) = &scheme
            && material >= ps.materials.len().max(1)
        {
            return Err(format!(
                "The scheme has no material number {}",
                material + 1
            ));
        }
        let project_name = project_path
            .file_stem()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_default();
        let fmt = self.display_format();
        for (field, name) in list.fields.iter().zip(&names) {
            // MFG-007: Perforex machines the surfaces, Secarex cuts length-variable items.
            if let Scheme::PerforexBc(ps) | Scheme::PerforexLc(ps) = &scheme {
                let wanted = match ps.extent() {
                    nc::Extent::Perforex => field.surface.is_some(),
                    nc::Extent::Secarex => field.surface.is_none(),
                    nc::Extent::Both => true,
                };
                if !wanted {
                    continue;
                }
            }
            let mut written = field.features.len();
            let (bytes, not_exported, alternatives) = match &scheme {
                Scheme::NcDxf(_) | Scheme::DrillingTemplate(_) => {
                    // MFG-004: the drill exceptions apply to drawings too.
                    let (kept, alternatives, mut left_out) =
                        nc::drawable(&field.features, scheme.exceptions());
                    let drawn = mc::Field {
                        features: kept,
                        ..field.clone()
                    };
                    let (bytes, unresolved) = match &scheme {
                        Scheme::NcDxf(s) => {
                            let models = |o: &seized_core::object::Object| self.view_model(o);
                            let mounted = if s.silhouettes.on {
                                mc::silhouettes(doc, field, &models, SILHOUETTE_CELL, true)
                            } else {
                                Vec::new()
                            };
                            seized_io::dxf::nc_field(&drawn, s, &mounted, &mut resolve)?
                        }
                        Scheme::DrillingTemplate(s) => {
                            let mut res = crate::output_ui::OutputResources {
                                fonts: &mut self.fonts,
                                vars: vars.clone(),
                                project: &project_path,
                                out_dir: &base,
                                copy_linked: false,
                                copied: Default::default(),
                                progress: self.progress.clone(),
                            };
                            seized_io::drill_template::pdf(&drawn, s, &mut resolve, &mut res)?
                        }
                        _ => unreachable!("drawing schemes only"),
                    };
                    left_out.extend(
                        unresolved
                            .into_iter()
                            .map(|o| format!("The outline file {o} was not found")),
                    );
                    (bytes, left_out, alternatives)
                }
                Scheme::PerforexBc(ps) | Scheme::PerforexLc(ps) => {
                    let p = nc::plan(&field.features, &ps.rules(material), &mut resolve);
                    let stem = std::path::Path::new(name)
                        .file_stem()
                        .map(|f| f.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let (header, cut) = perforex_header(
                        doc,
                        doc.get(p_root),
                        &project_name,
                        field,
                        &stem,
                        ps,
                        &fmt,
                    );
                    summary.checks.extend(cut);
                    let bytes = seized_io::nc_machines::perforex(field, &p, ps, &header, material);
                    (bytes, p.not_exported, p.alternatives)
                }
                Scheme::Steinhauer(ss) => {
                    let p = nc::plan(&field.features, &ss.rules(), &mut resolve);
                    let bytes = seized_io::nc_machines::steinhauer(field, &p, ss);
                    (bytes, p.not_exported, p.alternatives)
                }
                Scheme::CopperNc(_) | Scheme::CopperDxf(_) | Scheme::PipeBending(_) => {
                    unreachable!("the bending exports return before the fields")
                }
            };
            let file = base.join(req.target_file.as_deref().unwrap_or(Path::new(name)));
            if let Some(dir) = file.parent() {
                std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            }
            std::fs::write(&file, bytes).map_err(|e| format!("{}: {e}", file.display()))?;
            summary.files.push(file.display().to_string());
            summary.fields += 1;
            written -= not_exported.len().min(written);
            summary.features += written;
            summary
                .not_exported
                .extend(not_exported.into_iter().map(|m| (field.label.clone(), m)));
            summary
                .alternatives
                .extend(alternatives.into_iter().map(|m| (field.label.clone(), m)));
        }
        summary.checks.append(&mut checks);
        Ok(summary)
    }

    /// The bending exports (MFG-032, MFG-033, MFG-047): one file per rail or pipe.
    fn export_bending(&mut self, req: &NcExport, scheme: &Scheme) -> Result<Summary, String> {
        use seized_core::bending_export as be;
        let p = self.project.as_ref().ok_or("no project is open")?;
        let doc = &p.session.doc;
        let project_name = p
            .path
            .file_stem()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_default();
        // Every exported object as a field, so the framework's file naming applies.
        let pseudo = |id: ObjectId, label: String| mc::Field {
            item: id,
            label,
            ..mc::Field::default()
        };
        let objects: Vec<(ObjectId, String)> = match scheme {
            Scheme::PipeBending(_) => be::pipes(doc, &req.selection, req.whole_project)
                .iter()
                .enumerate()
                .map(|(k, r)| {
                    let name = ObjectId::parse(r.text(seized_core::free_route3d::CONNECTION_KEY))
                        .and_then(|u| doc.get(u))
                        .map(|k| {
                            k.text(seized_core::connection_data::DESIGNATION_KEY)
                                .to_string()
                        })
                        .filter(|t| !t.trim().is_empty())
                        .unwrap_or_else(|| format!("Pipe {}", k + 1));
                    (r.id, name)
                })
                .collect(),
            _ => be::rails(doc, &req.selection, req.whole_project)
                .into_iter()
                .filter_map(|id| doc.get(id))
                .map(|o| (o.id, seized_core::devices3d::label(doc, o)))
                .collect(),
        };
        if objects.is_empty() {
            return Err(match scheme {
                Scheme::PipeBending(_) => "Select freely routed pipes, or export the whole project",
                _ => "Select busbars or copper bundles, or export the whole project",
            }
            .into());
        }
        let fields: Vec<mc::Field> = objects
            .iter()
            .map(|(id, l)| pseudo(*id, l.clone()))
            .collect();
        let names = mc::file_names(
            doc,
            doc.get(p.root),
            &fields,
            scheme.output(),
            req.kind,
            &self.display_format(),
        );
        let macros = self.macros_dir.clone();
        let mut resolve = |name: &str| user_outline(&macros, name);
        // The names the machine keeps the items under (MFG-032).
        let stored: Vec<mc::Named<'_>> = objects
            .iter()
            .map(|(id, l)| mc::Named {
                objects: doc.get(*id).into_iter().chain(doc.get(p.root)).collect(),
                label: l.clone(),
            })
            .collect();
        let stored = match scheme {
            Scheme::CopperNc(s) => s.item_naming.names(&stored, &self.display_format()),
            _ => Vec::new(),
        };
        let base = match &req.directory {
            Some(d) => d.clone(),
            None => PathBuf::from(
                self.project_path_vars()
                    .expand_reference(&scheme.output().directory),
            ),
        };
        let mut summary = Summary {
            kind: req.kind.label().to_string(),
            scheme: if req.scheme.trim().is_empty() {
                DEFAULT_SCHEME.to_string()
            } else {
                req.scheme.trim().to_string()
            },
            ..Summary::default()
        };
        if req.target_file.is_some() && objects.len() > 1 {
            return Err("TargetFile takes one busbar: select it, or leave the file out".into());
        }
        for (k, ((id, label), name)) in objects.iter().zip(&names).enumerate() {
            let Some(o) = doc.get(*id) else { continue };
            let bytes = match scheme {
                Scheme::CopperNc(s) => match be::copper_item(doc, o, &stored[k], s) {
                    Ok((item, left_out)) => {
                        summary.features += item.punchings.len();
                        summary
                            .not_exported
                            .extend(left_out.into_iter().map(|m| (label.clone(), m)));
                        seized_io::bending_files::copper_xml(&item, &project_name)
                    }
                    Err(e) => {
                        summary.not_exported.push((label.clone(), e));
                        continue;
                    }
                },
                Scheme::CopperDxf(s) => match be::unfolded(doc, o) {
                    Ok((u, _)) => {
                        summary.features += u.cutouts.len();
                        seized_io::dxf::copper_unfold(&u, s, &mut resolve)?
                    }
                    Err(e) => {
                        summary.not_exported.push((label.clone(), e));
                        continue;
                    }
                },
                Scheme::PipeBending(_) => {
                    seized_io::bending_files::pipe_xml(&be::pipe_item(doc, o, label), &project_name)
                }
                _ => unreachable!("bending schemes only"),
            };
            let file = base.join(name);
            if let Some(dir) = file.parent() {
                std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            }
            std::fs::write(&file, bytes).map_err(|e| format!("{}: {e}", file.display()))?;
            summary.files.push(file.display().to_string());
            summary.fields += 1;
        }
        Ok(summary)
    }

    /// `ExportNCData` (AUTO-035~).
    fn export_nc_data_action(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        let fail = crate::actions::fail;
        let kind_text = c.get("MACHINETYPE").unwrap_or_default();
        let kind = ExportKind::from_key(kind_text).ok_or_else(|| {
            fail(format!(
                "Unknown or not yet supported machine type {kind_text}"
            ))
        })?;
        let req = NcExport {
            kind,
            scheme: c.get("MACHINENAME").unwrap_or_default().to_string(),
            edited: None,
            directory: c
                .get("TARGETDIRECTORY")
                .filter(|d| !d.is_empty())
                .map(PathBuf::from),
            whole_project: c.get("USESELECTION") != Some("1"),
            selection: self.selection3d.clone(),
            material: None,
            copper_material: None,
            target_file: c
                .get("TARGETFILE")
                .filter(|f| !f.trim().is_empty())
                .map(|f| PathBuf::from(f.trim())),
        };
        if req.target_file.is_some() && kind != ExportKind::CopperNc {
            return Err(fail("TargetFile applies to copper NC only".into()));
        }
        // API-052: a project named is exported as a whole or by scheme, not by selection.
        if !req.whole_project && c.get("PROJECTNAME").is_some_and(|p| !p.trim().is_empty()) {
            return Err(fail(
                "UseSelection applies to the open project only: leave out ProjectName".into(),
            ));
        }
        let mut req = req;
        // MaterialName (AUTO-035): a material of the Perforex scheme, by name or number.
        if let Some(m) = c.get("MATERIALNAME").filter(|m| !m.trim().is_empty()) {
            let scheme = self.machining_scheme(kind, &req.scheme).map_err(fail)?;
            if kind == ExportKind::CopperNc {
                req.copper_material = Some(m.trim().to_string());
                return self.finish_nc_export(&req);
            }
            let (Scheme::PerforexBc(ps) | Scheme::PerforexLc(ps)) = &scheme else {
                return Err(fail(
                    "MaterialName applies to Perforex machines and copper NC only".into(),
                ));
            };
            let k = ps
                .materials
                .iter()
                .position(|x| x.eq_ignore_ascii_case(m.trim()))
                .or_else(|| {
                    m.trim()
                        .parse::<usize>()
                        .ok()
                        .and_then(|n| n.checked_sub(1))
                })
                .ok_or_else(|| fail(format!("The scheme has no material {m}")))?;
            req.material = Some(k);
        }
        self.finish_nc_export(&req)
    }

    /// Runs `req` for the action and says how many files it wrote.
    fn finish_nc_export(&mut self, req: &NcExport) -> Result<(), ActionError> {
        let s = self.export_nc_data(req).map_err(crate::actions::fail)?;
        self.status = format!(
            "{}: {} {}",
            s.kind,
            s.files.len(),
            self.i18n.tr("files written")
        );
        Ok(())
    }
}

/// The export dialog's state (MFG-001, MFG-016).
#[derive(Debug, Clone, PartialEq)]
pub struct NcExportDialog {
    pub kind: ExportKind,
    pub scheme: String,
    /// The selected scheme's values as edited.
    pub values: Scheme,
    /// The name typed for New and Copy, or the file for Import.
    pub name: String,
    pub directory: String,
    pub whole_project: bool,
    /// The material number's index (Perforex).
    pub material: usize,
    pub summary: Option<Summary>,
    pub error: Option<String>,
}

impl NcExportDialog {
    pub fn new(state: &AppState, kind: ExportKind) -> NcExportDialog {
        let values = state
            .machining_scheme(kind, DEFAULT_SCHEME)
            .unwrap_or_else(|_| Scheme::shipped(kind));
        NcExportDialog {
            kind,
            scheme: DEFAULT_SCHEME.into(),
            directory: values.output().directory.clone(),
            values,
            name: String::new(),
            whole_project: state.selection3d.is_empty(),
            material: 0,
            summary: None,
            error: None,
        }
    }

    fn select(&mut self, state: &AppState, name: &str) {
        if let Ok(v) = state.machining_scheme(self.kind, name) {
            self.scheme = name.to_string();
            self.directory = v.output().directory.clone();
            self.values = v;
        }
    }
}

fn layer_row(ui: &mut egui::Ui, i: &I18n, label: &str, l: &mut mc::DxfLayer) {
    ui.checkbox(&mut l.on, i.tr(label));
    // A field in a table takes the width of its column unless it asks for more.
    ui.add(egui::TextEdit::singleline(&mut l.layer).min_size(egui::vec2(180.0, 0.0)));
    ui.add(egui::DragValue::new(&mut l.color).range(1..=255));
    ui.end_row();
}

/// The DXF tabs (MFG-014), shared by NC and copper; `silhouettes` for NC only: an unfold has
/// nothing mounted on it.
fn dxf_tab(ui: &mut egui::Ui, i: &I18n, s: &mut DxfScheme, silhouettes: bool) {
    ui.horizontal(|ui| {
        ui.label(i.tr("AutoCAD version"));
        egui::ComboBox::from_id_salt("nc_dxf_version")
            .selected_text(s.version.clone())
            .show_ui(ui, |ui| {
                for (name, _) in seized_io::dxf::VERSIONS {
                    let v = name.trim_start_matches('R').to_string();
                    ui.selectable_value(&mut s.version, v.clone(), v);
                }
            });
        ui.label(i.tr("Code page"));
        egui::ComboBox::from_id_salt("nc_dxf_code_page")
            .selected_text(s.code_page.clone())
            .show_ui(ui, |ui| {
                for (name, _) in seized_io::dxf::CODE_PAGES {
                    ui.selectable_value(&mut s.code_page, name.to_string(), name);
                }
            });
    });
    egui::Grid::new("nc_dxf_layers").show(ui, |ui| {
        ui.strong("");
        ui.strong(i.tr("Layer"));
        ui.strong(i.tr("Colour"));
        ui.end_row();
        layer_row(ui, i, "Display field", &mut s.field);
        if silhouettes {
            layer_row(ui, i, "Generate item silhouettes", &mut s.silhouettes);
        }
        layer_row(ui, i, "Drill holes as circle", &mut s.hole_circle);
        layer_row(ui, i, "Drill holes as text", &mut s.hole_text);
        layer_row(ui, i, "Threads as circle", &mut s.thread_circle);
        layer_row(ui, i, "Threads as text", &mut s.thread_text);
        layer_row(ui, i, "Export outlines", &mut s.outlines);
    });
    ui.horizontal(|ui| {
        ui.label(i.tr("Drill hole prefix"));
        ui.add(egui::TextEdit::singleline(&mut s.hole_prefix).desired_width(40.0));
        ui.label(i.tr("Thread prefix"));
        ui.add(egui::TextEdit::singleline(&mut s.thread_prefix).desired_width(40.0));
    });
    ui.horizontal(|ui| {
        ui.label(i.tr("Export mode"));
        let mut limit = match s.hole_mode {
            HoleMode::SmallAsHole(l) => l,
            _ => 20.0,
        };
        ui.radio_value(&mut s.hole_mode, HoleMode::Hole, i.tr("Always as hole"));
        ui.radio_value(
            &mut s.hole_mode,
            HoleMode::Outline,
            i.tr("Always as outline"),
        );
        let small = matches!(s.hole_mode, HoleMode::SmallAsHole(_));
        if ui
            .radio(small, i.tr("Small as hole, large as outline"))
            .clicked()
        {
            s.hole_mode = HoleMode::SmallAsHole(limit);
        }
        if ui
            .add_enabled(
                small,
                egui::DragValue::new(&mut limit)
                    .range(0.1..=1000.0)
                    .suffix(" mm"),
            )
            .changed()
        {
            s.hole_mode = HoleMode::SmallAsHole(limit);
        }
    });
    ui.horizontal(|ui| {
        ui.label(i.tr("Export threads with"));
        ui.radio_value(
            &mut s.thread_diameter,
            ThreadDiameter::CoreHole,
            i.tr("Core hole diameter"),
        );
        ui.radio_value(
            &mut s.thread_diameter,
            ThreadDiameter::Nominal,
            i.tr("Nominal diameter"),
        );
    });
}

fn template_tab(ui: &mut egui::Ui, i: &I18n, s: &mut TemplateScheme) {
    ui.horizontal(|ui| {
        ui.label(i.tr("Edges"));
        for (k, label) in ["Top", "Left", "Right", "Bottom"].iter().enumerate() {
            ui.label(i.tr(label));
            ui.add(egui::DragValue::new(&mut s.edges[k]).range(0.0..=500.0));
        }
    });
    let p = &mut s.prefixes;
    egui::Grid::new("template_prefixes").show(ui, |ui| {
        for (label, v) in [
            ("Drill diameter", &mut p.drill),
            ("Thread diameter", &mut p.thread),
            ("Width", &mut p.width),
            ("Height", &mut p.height),
            ("Chamfer", &mut p.chamfer),
            ("Fillet radius", &mut p.radius),
            ("Hexagon edge", &mut p.hexagon),
            ("Octagon edge", &mut p.octagon),
        ] {
            ui.label(i.tr(label));
            ui.add(egui::TextEdit::singleline(v).desired_width(40.0));
            ui.end_row();
        }
    });
}

/// General tab of a Perforex scheme (MFG-007, MFG-011, MFG-012): format, prefix, extent, a
/// laser's start-hole distance, the material numbers (the export's material chosen here) and
/// the field description.
fn perforex_tab(ui: &mut egui::Ui, i: &I18n, s: &mut nc::PerforexScheme, material: &mut usize) {
    ui.horizontal(|ui| {
        ui.label(i.tr("Format"));
        crate::widgets::code_choice(ui, i, "bc_format", nc::BcFormat::ALL, &mut s.format);
        ui.label(i.tr("Prefix"));
        ui.add(egui::TextEdit::singleline(&mut s.prefix).desired_width(50.0));
        ui.label(i.tr("Extent"));
        crate::widgets::code_choice(ui, i, "bc_extent", nc::Extent::ALL, &mut s.extent);
    });
    if let Some(d) = s.laser.as_mut() {
        ui.horizontal(|ui| {
            ui.label(i.tr("Distance start hole"));
            ui.add(egui::DragValue::new(d).range(0.1..=50.0).suffix(" mm"));
        });
    }
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Distance of the starting point from corners"));
        ui.add(
            egui::DragValue::new(&mut s.start_distance)
                .range(0.0..=100.0)
                .suffix(" mm"),
        )
        .labelled_by(l.id);
    });
    ui.label(i.tr("Material numbers"));
    let max = s.format().materials();
    let mut remove = None;
    for (k, m) in s.materials.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            ui.radio_value(material, k, format!("{}", k + 1));
            ui.text_edit_singleline(m);
            if ui.small_button("-").clicked() {
                remove = Some(k);
            }
        });
    }
    if let Some(k) = remove {
        s.materials.remove(k);
        *material = (*material).min(s.materials.len().saturating_sub(1));
    }
    if ui
        .add_enabled(
            s.materials.len() < max,
            egui::Button::new(i.tr("Add material")),
        )
        .clicked()
    {
        s.materials.push(String::new());
    }
    ui.label(i.tr("Field description"));
    let format = s.format();
    egui::Grid::new("bc_fields").show(ui, |ui| {
        for f in nc::Field::ALL {
            ui.label(i.tr(f.name()));
            ui.horizontal(|ui| {
                let row = s.fields.iter().find(|r| r.field == f.code());
                let mut properties = row.map(|r| r.properties.clone()).unwrap_or_default();
                if properties.is_empty() {
                    ui.weak(i.tr("Automatic"));
                }
                let before = properties.clone();
                ui.push_id(f.code(), |ui| {
                    su::property_list(ui, i, &mut properties, NAMED_BY, false);
                });
                if properties != before {
                    s.fields.retain(|r| r.field != f.code());
                    if !properties.is_empty() {
                        s.fields.push(nc::FieldRow {
                            field: f.code(),
                            properties,
                        });
                    }
                }
            });
            ui.label(
                f.max_len(format)
                    .map_or_else(|| "-".to_string(), |n| n.to_string()),
            );
            ui.end_row();
        }
    });
}

/// General tab of the Steinhauer scheme (MFG-013).
fn steinhauer_tab(ui: &mut egui::Ui, i: &I18n, s: &mut nc::SteinhauerScheme) {
    ui.horizontal(|ui| {
        ui.label(i.tr("Format"));
        crate::widgets::code_choice(ui, i, "st_decimal", nc::Decimal::ALL, &mut s.decimal);
    });
}

/// The tool table (MFG-008); a laser's holds thread cutters only. A milling cutter is for the
/// `materials` it has a designation for.
fn tools_tab(
    ui: &mut egui::Ui,
    i: &I18n,
    tools: &mut Vec<nc::Tool>,
    laser: bool,
    materials: &[String],
) {
    ui.label(i.tr("Tools"));
    let mut remove = None;
    egui::Grid::new("nc_tools").show(ui, |ui| {
        for h in [
            "Active",
            "Number",
            "Drill type",
            "Diameter",
            "Z high",
            "Z low 1",
            "Z low 2",
            "Pilot drill",
        ] {
            ui.strong(i.tr(h));
        }
        if !materials.is_empty() {
            ui.strong(i.tr("Materials"));
        }
        ui.end_row();
        for (k, t) in tools.iter_mut().enumerate() {
            ui.add_enabled(
                t.kind() == nc::ToolKind::MillingCutter,
                egui::Checkbox::without_text(&mut t.active),
            );
            ui.add(egui::DragValue::new(&mut t.number).range(1..=999));
            if laser {
                ui.label(i.tr(nc::ToolKind::ThreadCutter.name()));
            } else {
                crate::widgets::code_choice(
                    ui,
                    i,
                    &format!("tool_kind_{k}"),
                    nc::ToolKind::ALL,
                    &mut t.kind,
                );
            }
            ui.add(egui::DragValue::new(&mut t.diameter).speed(1.0));
            ui.add(egui::DragValue::new(&mut t.z_high));
            ui.add(egui::DragValue::new(&mut t.z_low[0]));
            ui.add(egui::DragValue::new(&mut t.z_low[1]));
            ui.add(egui::DragValue::new(&mut t.pilot));
            let cutter = t.kind() == nc::ToolKind::MillingCutter;
            if !materials.is_empty() {
                ui.add_enabled_ui(cutter, |ui| {
                    ui.push_id(("tool_materials", k), |ui| {
                        tool_materials(ui, i, t, materials)
                    });
                });
            }
            if ui.small_button("-").clicked() {
                remove = Some(k);
            }
            ui.end_row();
        }
    });
    if let Some(k) = remove {
        tools.remove(k);
    }
    if ui.button(i.tr("Add tool")).clicked() {
        let number = tools.iter().map(|t| t.number).max().unwrap_or(0) + 1;
        tools.push(nc::Tool {
            active: false,
            number,
            kind: if laser {
                nc::ToolKind::ThreadCutter.code()
            } else {
                nc::ToolKind::Drill.code()
            },
            diameter: 5.0,
            z_high: 5.0,
            z_low: [-4.0, -7.0],
            pilot: 0,
            materials: Vec::new(),
        });
    }
}

/// The designations of cutter `t` per material number: with none it takes them all.
fn tool_materials(ui: &mut egui::Ui, i: &I18n, t: &mut nc::Tool, materials: &[String]) {
    let taken: Vec<String> = (0..materials.len())
        .filter(|k| t.takes(Some(*k)))
        .map(|k| (k + 1).to_string())
        .collect();
    ui.menu_button(taken.join(", "), |ui| {
        t.materials.resize(materials.len(), String::new());
        ui.label(i.tr("Designation of the cutter for each material; none for any material"));
        egui::Grid::new("designations").show(ui, |ui| {
            for (k, name) in materials.iter().enumerate() {
                let l = ui.label(format!("{} {name}", k + 1));
                ui.text_edit_singleline(&mut t.materials[k])
                    .labelled_by(l.id);
                ui.end_row();
            }
        });
    });
}

/// Tool selection (MFG-009); a laser has no drill-hole group.
fn selection_tab(ui: &mut egui::Ui, i: &I18n, s: &mut nc::Selection, laser: bool) {
    if !laser {
        ui.horizontal(|ui| {
            ui.label(i.tr("Drill holes"));
            ui.radio_value(&mut s.drill, None, i.tr("Not exported"));
            ui.radio_value(
                &mut s.drill,
                Some(nc::Fallback::Smaller),
                i.tr("Next smaller drill"),
            );
            ui.radio_value(
                &mut s.drill,
                Some(nc::Fallback::Larger),
                i.tr("Next larger drill"),
            );
        });
        ui.horizontal(|ui| {
            let mut on = s.mill_above.is_some();
            if ui
                .checkbox(&mut on, i.tr("Mill larger drill holes"))
                .changed()
            {
                s.mill_above = on.then_some(20.0);
            }
            if let Some(l) = s.mill_above.as_mut() {
                ui.add(egui::DragValue::new(l).range(1.0..=1000.0).suffix(" mm"));
            }
        });
    }
    ui.horizontal(|ui| {
        ui.label(i.tr("Thread"));
        ui.radio_value(
            &mut s.thread,
            nc::ThreadRule::CoreHoleOnly,
            i.tr("Drill only core hole"),
        );
        ui.radio_value(
            &mut s.thread,
            nc::ThreadRule::Cutter(nc::Fallback::Smaller),
            i.tr("Next smaller thread cutter"),
        );
        ui.radio_value(
            &mut s.thread,
            nc::ThreadRule::Cutter(nc::Fallback::Larger),
            i.tr("Next larger thread cutter"),
        );
    });
}

/// Fins (MFG-010); with `rework` (Perforex BC) also what mills them off afterwards.
fn fins_tab(ui: &mut egui::Ui, i: &I18n, f: &mut nc::Fins, laser: bool, rework: bool) {
    ui.horizontal(|ui| {
        ui.label(i.tr("Fin width"));
        ui.add(
            egui::DragValue::new(&mut f.width)
                .range(0.01..=50.0)
                .suffix(" mm"),
        );
        if laser {
            ui.label(i.tr("Fin height"));
            ui.add(
                egui::DragValue::new(&mut f.height)
                    .range(0.0..=50.0)
                    .suffix(" mm"),
            );
        }
        ui.label(i.tr("One, two, three fins above"));
        for t in &mut f.thresholds {
            ui.add(egui::DragValue::new(t).range(1.0..=10_000.0));
        }
    });
    if !rework {
        return;
    }
    let mut on = f.rework.is_some();
    if ui
        .checkbox(&mut on, i.tr("Rework fins"))
        .on_hover_text(i.tr("A second program mills the fins of rectangles off"))
        .changed()
    {
        f.rework = on.then(nc::Rework::default);
    }
    let Some(r) = f.rework.as_mut() else {
        return;
    };
    ui.indent("rework", |ui| {
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Reworking thickness"));
            ui.add(
                egui::DragValue::new(&mut r.thickness)
                    .range(0.0..=10.0)
                    .speed(0.05)
                    .suffix(" mm"),
            )
            .labelled_by(l.id);
            let l = ui.label(i.tr("Suffix"));
            ui.add(egui::TextEdit::singleline(&mut r.suffix).desired_width(50.0))
                .labelled_by(l.id);
        });
        ui.checkbox(&mut r.integrated, i.tr("Rework in the same program"));
        ui.checkbox(
            &mut r.m50,
            i.tr("The machine reworks the fins itself (M50)"),
        );
    });
}

/// Drill exceptions (MFG-004): each rule's original and replacement.
fn exceptions_tab(ui: &mut egui::Ui, i: &I18n, rules: &mut Vec<nc::Exception>) {
    use seized_core::drilling::DrillType;
    ui.label(i.tr("Drill exceptions")).on_hover_text(i.tr(
        "An NC program replacement needs a sub-program of that name on the machine; it is not checked",
    ));
    let mut remove = None;
    egui::Grid::new("nc_exceptions").show(ui, |ui| {
        for (k, r) in rules.iter_mut().enumerate() {
            crate::widgets::code_choice(
                ui,
                i,
                &format!("ex_from_{k}"),
                DrillType::ALL,
                &mut r.from.kind,
            );
            for d in &mut r.from.dimensions {
                ui.add(egui::DragValue::new(d).range(0.0..=10_000.0));
            }
            ui.label("->");
            let mut program = matches!(r.to, nc::Replacement::Program(_));
            if ui
                .checkbox(&mut program, i.tr("NC program replacement"))
                .changed()
            {
                r.to = if program {
                    nc::Replacement::Program(String::new())
                } else {
                    nc::Replacement::Cutout(r.from.clone())
                };
            }
            match &mut r.to {
                nc::Replacement::Program(name) => {
                    ui.add(egui::TextEdit::singleline(name).min_size(egui::vec2(120.0, 0.0)));
                }
                nc::Replacement::Cutout(p) => {
                    crate::widgets::code_choice(
                        ui,
                        i,
                        &format!("ex_to_{k}"),
                        DrillType::ALL,
                        &mut p.kind,
                    );
                    for d in &mut p.dimensions {
                        ui.add(egui::DragValue::new(d).range(0.0..=10_000.0));
                    }
                }
            }
            if ui.small_button("-").clicked() {
                remove = Some(k);
            }
            ui.end_row();
        }
    });
    if let Some(k) = remove {
        rules.remove(k);
    }
    if ui.button(i.tr("Add drill exception")).clicked() {
        let p = nc::Pattern {
            kind: DrillType::Drill.code(),
            subtype: 0,
            dimensions: [0.0; 3],
            outline: String::new(),
        };
        rules.push(nc::Exception {
            from: p.clone(),
            to: nc::Replacement::Cutout(p),
        });
    }
}

/// The copper NC tab (MFG-032): material, item names and the stamping tool list.
fn copper_nc_tab(ui: &mut egui::Ui, i: &I18n, s: &mut seized_core::bending_export::CopperNcScheme) {
    use seized_core::drilling::DrillType;
    ui.horizontal(|ui| {
        ui.label(i.tr("Material"));
        ui.add(egui::TextEdit::singleline(&mut s.material).desired_width(60.0));
    });
    let (name, designation) = ("Item name", "Item designation");
    su::naming_ui(ui, i, name, designation, &mut s.item_naming, NAMED_BY);
    ui.label(i.tr("Stamping tools"));
    let mut remove = None;
    egui::Grid::new("stamping_tools").show(ui, |ui| {
        for (k, t) in s.tools.iter_mut().enumerate() {
            crate::widgets::code_choice(ui, i, &format!("stamp_{k}"), DrillType::ALL, &mut t.kind);
            for d in &mut t.dimensions {
                ui.add(egui::DragValue::new(d).range(0.0..=1000.0));
            }
            if ui.small_button("-").clicked() {
                remove = Some(k);
            }
            ui.end_row();
        }
    });
    if let Some(k) = remove {
        s.tools.remove(k);
    }
    if ui.button(i.tr("Add tool")).clicked() {
        s.tools.push(seized_core::bending_export::StampTool {
            kind: DrillType::Drill.code(),
            dimensions: [0.0; 3],
        });
    }
}

/// The export window (MFG-001, MFG-016).
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.nc_export_dialog.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let mut run = false;
    egui::Window::new(i.tr("Machining export"))
        .open(&mut open)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(i.tr("Export"));
                for k in ExportKind::ALL {
                    if ui.selectable_label(d.kind == k, i.tr(k.label())).clicked() && d.kind != k {
                        d = NcExportDialog::new(state, k);
                    }
                }
            });
            let set = state.machining_schemes(d.kind);
            if let Some(cmd) =
                crate::widgets::scheme_bar(ui, &i, "machining_schemes", &set, &d.scheme)
            {
                d.values.output_mut().directory = d.directory.clone();
                let values = d.values.to_values();
                let config_root = state.config.root.clone();
                let mut set = set.clone();
                match crate::widgets::run_scheme_cmd(
                    cmd,
                    crate::widgets::SchemeTarget {
                        set: &mut set,
                        selected: &d.scheme,
                        origin: SchemeOrigin::User,
                        config_root: &config_root,
                    },
                    &mut d.name,
                    || values,
                    &i,
                ) {
                    Ok(out) => {
                        if out.changed
                            && let Err(e) = state.save_scheme_set(&set)
                        {
                            d.error = Some(e);
                        }
                        if let Some(n) = out.selected {
                            d.select(state, &n);
                        }
                        if let Some(s) = out.status {
                            state.status = s;
                        }
                    }
                    Err(e) => d.error = Some(e),
                }
            }
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Name"));
                ui.text_edit_singleline(&mut d.name).labelled_by(l.id);
            });
            ui.separator();
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Output directory"));
                ui.text_edit_singleline(&mut d.directory).labelled_by(l.id);
            });
            let out = d.values.output_mut();
            let (file_names, designation) = ("File names", "Item designation");
            su::naming_ui(ui, &i, file_names, designation, &mut out.naming, NAMED_BY);
            su::subdirectories_ui(ui, &i, out, NAMED_BY, true);
            ui.separator();
            // The fields of a Perforex scheme are more than fit on a screen.
            egui::ScrollArea::vertical()
                .id_salt(d.kind.key())
                .max_height((ui.ctx().content_rect().height() - 380.0).max(200.0))
                .show(ui, |ui| match &mut d.values {
                    Scheme::NcDxf(s) => {
                        dxf_tab(ui, &i, s, true);
                        exceptions_tab(ui, &i, &mut s.exceptions);
                    }
                    Scheme::DrillingTemplate(s) => {
                        template_tab(ui, &i, s);
                        exceptions_tab(ui, &i, &mut s.exceptions);
                    }
                    Scheme::PerforexBc(s) | Scheme::PerforexLc(s) => {
                        let laser = s.laser.is_some();
                        perforex_tab(ui, &i, s, &mut d.material);
                        // A laser has no milling cutter to choose by material.
                        let materials = if laser { &[][..] } else { &s.materials };
                        tools_tab(ui, &i, &mut s.tools, laser, materials);
                        selection_tab(ui, &i, &mut s.selection, laser);
                        fins_tab(ui, &i, &mut s.fins, laser, !laser);
                        exceptions_tab(ui, &i, &mut s.exceptions);
                    }
                    Scheme::Steinhauer(s) => {
                        steinhauer_tab(ui, &i, s);
                        tools_tab(ui, &i, &mut s.tools, false, &[]);
                        selection_tab(ui, &i, &mut s.selection, false);
                        fins_tab(ui, &i, &mut s.fins, false, false);
                        exceptions_tab(ui, &i, &mut s.exceptions);
                    }
                    Scheme::CopperNc(s) => copper_nc_tab(ui, &i, s),
                    Scheme::CopperDxf(s) => {
                        dxf_tab(ui, &i, &mut s.dxf, false);
                        egui::Grid::new("copper_dxf_layers").show(ui, |ui| {
                            layer_row(ui, &i, "Export bending lines", &mut s.bend_lines);
                            layer_row(ui, &i, "Export bending extents", &mut s.bend_extents);
                            layer_row(ui, &i, "Export bending notes", &mut s.bend_notes);
                        });
                    }
                    Scheme::PipeBending(_) => {}
                });
            if let Err(e) = d.values.check() {
                ui.colored_label(egui::Color32::RED, e);
            }
            ui.separator();
            ui.checkbox(&mut d.whole_project, i.tr("Whole project"));
            if ui.button(i.tr("Export")).clicked() {
                run = true;
            }
            if let Some(e) = &d.error {
                ui.colored_label(egui::Color32::RED, e);
            }
            if let Some(s) = &d.summary {
                ui.separator();
                ui.strong(format!(
                    "{}: {} {}, {} {}",
                    s.scheme,
                    s.fields,
                    i.tr("fields"),
                    s.features,
                    i.tr("cut-outs")
                ));
                egui::ScrollArea::vertical()
                    .max_height(200.0)
                    .show(ui, |ui| {
                        for f in &s.files {
                            ui.label(f);
                        }
                        for (what, why) in &s.not_exported {
                            ui.label(format!("{what}: {why}"));
                        }
                        for (what, how) in &s.alternatives {
                            ui.label(format!("{what}: {how}"));
                        }
                        for c in &s.checks {
                            ui.label(c);
                        }
                    });
            }
        });
    if run {
        d.values.output_mut().directory = d.directory.clone();
        let req = NcExport {
            kind: d.kind,
            scheme: d.scheme.clone(),
            edited: Some(d.values.clone()),
            directory: Some(PathBuf::from(
                state.project_path_vars().expand_reference(&d.directory),
            )),
            whole_project: d.whole_project,
            selection: state.selection3d.clone(),
            material: Some(d.material),
            target_file: None,
            copper_material: None,
        };
        match state.export_nc_data(&req) {
            Ok(s) => {
                d.summary = Some(s);
                d.error = None;
            }
            Err(e) => d.error = Some(e),
        }
    }
    if open {
        state.nc_export_dialog = Some(d);
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    use seized_core::action::ActionDef;
    r.register(
        ActionDef::new(
            "tools.machining_export",
            "Machining export…",
            "Export the drill holes and cut-outs of the selected items as NC-DXF or drilling templates",
        ),
        |s: &mut AppState, _| {
            s.nc_export_dialog = Some(NcExportDialog::new(s, ExportKind::NcDxf));
            Ok(())
        },
    );
    r.enabled_when("tools.machining_export", AppState::has_project);
    const PARAMS: &[Param] = &[
        Param::required(
            "MACHINETYPE",
            "nc_dxf, drilling_template, perforex_bc, perforex_lc, steinhauer, copper_nc, copper_dxf or pipe_bending",
        ),
        Param::optional(
            "MATERIALNAME",
            "Perforex: the material of the scheme, by name or number; copper NC: the material written",
            "",
        ),
        Param::optional("PROJECTNAME", "The project; the open one when empty", ""),
        Param::optional(
            "TARGETFILE",
            "Copper NC: the file for the one busbar exported, in the output directory",
            "",
        ),
        Param::optional("MACHINENAME", "The machine scheme; Default when empty", ""),
        Param::optional(
            "TARGETDIRECTORY",
            "Overrides the scheme's output directory",
            "",
        ),
        Param::optional(
            "USESELECTION",
            "1 exports the selection; 0 (default) the whole project",
            "0",
        )
        .one_of(&["0", "1"]),
    ];
    r.register(
        ActionDef::new(
            "ExportNCData",
            "Machining export",
            "Export machining data of the project or the selection: NC-DXF or drilling templates",
        )
        .params(PARAMS)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.export_nc_data_action(c),
    );
    r.enabled_when("ExportNCData", AppState::has_project);
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::action::Channel;
    use seized_core::command::Change;
    use seized_core::drilling::{self as dr, Cutout, DrillType, Subtype};
    use seized_core::machining::Naming;

    #[test]
    fn a_panel_exported_with_default_and_with_a_copied_scheme() {
        // MFG-001 AC: Default and a copied scheme with another naming rule; both summaries
        // count the field and its holes, and the file names differ.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = crate::actions::tests::test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let space = s.new_layout_space().unwrap();
        s.place_free_panel(space, (600.0, 400.0, 3.0)).unwrap();
        let doc = &s.session().unwrap().doc;
        let surface = crate::devices3d_ui::surfaces(doc, space)[0].0;
        let sf = doc.get(surface).unwrap().clone();
        let mut changes = Vec::new();
        for (x, d) in [(50.0, 10.0), (150.0, 25.0)] {
            let c = Cutout {
                kind: DrillType::Drill,
                subtype: Subtype::Square,
                at: (x, 100.0),
                angle: 0.0,
                dimensions: [d, 0.0, 0.0],
                outline: String::new(),
                always: false,
            };
            changes.push(Change::Insert(dr::insert(doc, &sf, &c).unwrap()));
        }
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("cut-outs", changes)
            .unwrap();
        let out = tmp.path().join("nc");
        let mut req = NcExport {
            kind: ExportKind::NcDxf,
            scheme: String::new(),
            edited: None,
            directory: Some(out.clone()),
            whole_project: true,
            selection: Vec::new(),
            material: None,
            target_file: None,
            copper_material: None,
        };
        let a = s.export_nc_data(&req).unwrap();
        assert_eq!((a.fields, a.features), (1, 2), "{a:?}");
        assert!(a.files[0].ends_with("1.dxf"), "{a:?}");
        // A copied scheme naming files after the item.
        let mut copied = DxfScheme::default();
        copied.output.naming = Naming::ItemDesignation;
        let mut set = s.machining_schemes(ExportKind::NcDxf);
        set.create(
            "By item",
            "",
            SchemeOrigin::User,
            Scheme::NcDxf(copied).to_values(),
        )
        .unwrap();
        s.save_scheme_set(&set).unwrap();
        req.scheme = "By item".into();
        let b = s.export_nc_data(&req).unwrap();
        assert_eq!((b.fields, b.features), (1, 2));
        assert_ne!(a.files, b.files);
        assert!(b.files[0].ends_with("MP1 Mounting panel.dxf"), "{b:?}");
        // The drilling template through the action, one PDF.
        let mut c = ActionContext::from([
            ("MACHINETYPE", "drilling_template"),
            ("TARGETDIRECTORY", out.to_str().unwrap()),
        ]);
        s.run_action(Some(Channel::CommandLine), "ExportNCData", &mut c)
            .unwrap();
        assert!(out.join("1.pdf").exists());
    }

    #[test]
    fn nc_machines_through_the_action() {
        // MFG-013: a Steinhauer file per field with a decimal comma; MFG-004: a drill
        // exception reported as an alternative export; MFG-007: Perforex with a material
        // by name, and an unknown material refused.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = crate::actions::tests::test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let space = s.new_layout_space().unwrap();
        s.place_free_panel(space, (600.0, 400.0, 3.0)).unwrap();
        let doc = &s.session().unwrap().doc;
        let surface = crate::devices3d_ui::surfaces(doc, space)[0].0;
        let sf = doc.get(surface).unwrap().clone();
        let mut changes = Vec::new();
        for (kind, at, d) in [
            (DrillType::Drill, (12.5, 100.0), [5.0, 0.0, 0.0]),
            (DrillType::Hexagon, (200.0, 100.0), [10.0, 0.0, 0.0]),
        ] {
            let c = Cutout {
                kind,
                subtype: Subtype::Square,
                at,
                angle: 0.0,
                dimensions: d,
                outline: String::new(),
                always: false,
            };
            changes.push(Change::Insert(dr::insert(doc, &sf, &c).unwrap()));
        }
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("cut-outs", changes)
            .unwrap();
        let mut st = nc::SteinhauerScheme {
            decimal: nc::Decimal::Comma.code(),
            ..nc::SteinhauerScheme::default()
        };
        st.exceptions.push(nc::Exception {
            from: nc::Pattern {
                kind: DrillType::Hexagon.code(),
                subtype: 0,
                dimensions: [10.0, 0.0, 0.0],
                outline: String::new(),
            },
            to: nc::Replacement::Cutout(nc::Pattern {
                kind: DrillType::Rectangle.code(),
                subtype: Subtype::Square.code(),
                dimensions: [17.0, 17.0, 0.0],
                outline: String::new(),
            }),
        });
        let mut set = s.machining_schemes(ExportKind::Steinhauer);
        set.create(
            "Comma",
            "",
            SchemeOrigin::User,
            Scheme::Steinhauer(st).to_values(),
        )
        .unwrap();
        s.save_scheme_set(&set).unwrap();
        let out = tmp.path().join("nc");
        let summary = s
            .export_nc_data(&NcExport {
                kind: ExportKind::Steinhauer,
                scheme: "Comma".into(),
                edited: None,
                directory: Some(out.clone()),
                whole_project: true,
                selection: Vec::new(),
                material: None,
                target_file: None,
                copper_material: None,
            })
            .unwrap();
        assert_eq!(summary.alternatives.len(), 1, "{summary:?}");
        let text = std::fs::read_to_string(out.join("1.CNC")).unwrap();
        assert!(text.contains("X12,5"), "{text}");
        // Perforex BC through the action with a material by name.
        let mut c = ActionContext::from([
            ("MACHINETYPE", "perforex_bc"),
            ("TARGETDIRECTORY", out.to_str().unwrap()),
            ("MATERIALNAME", "Aluminium"),
        ]);
        s.run_action(Some(Channel::CommandLine), "ExportNCData", &mut c)
            .unwrap();
        let text = std::fs::read_to_string(out.join("1.nc")).unwrap();
        assert!(text.contains("MATERIAL=3"), "{text}");
        let mut c = ActionContext::from([
            ("MACHINETYPE", "perforex_bc"),
            ("TARGETDIRECTORY", out.to_str().unwrap()),
            ("MATERIALNAME", "Gold"),
        ]);
        assert!(
            s.run_action(Some(Channel::CommandLine), "ExportNCData", &mut c)
                .is_err()
        );
    }

    #[test]
    fn copper_and_pipe_bending_exports() {
        // MFG-032 AC: a hole without a matching stamping tool is missing from the XML and
        // reported; MFG-033: the unfold as DXF; MFG-047 AC: two pipes give two XML files.
        use seized_core::copper as cu;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = crate::actions::tests::test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let space = s.new_layout_space().unwrap();
        s.place_free_panel(space, (800.0, 600.0, 3.0)).unwrap();
        let doc = &s.session().unwrap().doc;
        let surface = doc
            .get(crate::devices3d_ui::surfaces(doc, space)[0].0)
            .unwrap()
            .clone();
        let path = [(0.0, 0.0), (200.0, 0.0), (200.0, 150.0)];
        let flat = seized_core::copper_rail::Style::Flat;
        let rail = seized_core::copper_rail::Rail::in_plane(&path, flat, 10.0, (30.0, 5.0), 0.0);
        let mut table = seized_core::bending::Table::new(5.0);
        table.add_radius(10.0).unwrap();
        table.add_angle(90.0).unwrap();
        let tables = seized_core::bending::Tables {
            tables: vec![table],
        };
        let mut store = |_m: &seized_geom::model3d::Model| Ok("0".repeat(64));
        let how = cu::Placing::default();
        let (id, mut c) = cu::place(doc, &surface, (100.0, 100.0), &rail, how, &mut store).unwrap();
        c.extend(seized_core::bending::store_length(id, &rail, &tables));
        let session = &mut s.project.as_mut().unwrap().session;
        session.commit("rail", c).unwrap();
        let leg = seized_core::logic3d::of_item(&session.doc, id)
            .into_iter()
            .find(|o| {
                seized_core::logic3d::kind(o) == Some(seized_core::logic3d::Kind::MountingSurface)
            })
            .unwrap()
            .clone();
        let hole = |x, d| Cutout {
            kind: DrillType::Drill,
            subtype: Subtype::Square,
            at: (x, 15.0),
            angle: 0.0,
            dimensions: [d, 0.0, 0.0],
            outline: String::new(),
            always: false,
        };
        let a = dr::insert(&session.doc, &leg, &hole(50.0, 13.0)).unwrap();
        let b = dr::insert(&session.doc, &leg, &hole(120.0, 9.0)).unwrap();
        session
            .commit("holes", vec![Change::Insert(a), Change::Insert(b)])
            .unwrap();
        // Two pipes.
        let root = s.project.as_ref().unwrap().root;
        let mut pipes = Vec::new();
        for y in [0.0, 100.0] {
            let mut r = seized_core::object::Object::new(seized_core::free_route3d::RUN_CLASS);
            r.parent = Some(root);
            for c in seized_core::free_route3d::Run::new(vec![
                seized_geom::view3d::v3(0.0, y, 0.0),
                seized_geom::view3d::v3(200.0, y, 0.0),
                seized_geom::view3d::v3(200.0, y, 300.0),
            ])
            .set(r.id)
            {
                if let Change::SetProp {
                    key,
                    value: Some(v),
                    ..
                } = c
                {
                    r.props.insert_raw(&key, 0, v);
                }
            }
            pipes.push(Change::Insert(r));
        }
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("pipes", pipes)
            .unwrap();
        let mut copper = seized_core::bending_export::CopperNcScheme::default();
        copper.tools.push(seized_core::bending_export::StampTool {
            kind: DrillType::Drill.code(),
            dimensions: [13.0, 0.0, 0.0],
        });
        // The machine keeps the busbar under a property of the project.
        copper.item_naming = Naming::Properties(vec!["'Rail'".into()]);
        let mut set = s.machining_schemes(ExportKind::CopperNc);
        set.create(
            "Press",
            "",
            SchemeOrigin::User,
            Scheme::CopperNc(copper).to_values(),
        )
        .unwrap();
        s.save_scheme_set(&set).unwrap();
        let out = tmp.path().join("bend");
        let run = |s: &mut AppState, kind, scheme: &str| {
            s.export_nc_data(&NcExport {
                kind,
                scheme: scheme.into(),
                edited: None,
                directory: Some(out.clone()),
                whole_project: true,
                selection: Vec::new(),
                material: None,
                target_file: None,
                copper_material: None,
            })
            .unwrap()
        };
        let xml = run(&mut s, ExportKind::CopperNc, "Press");
        assert_eq!((xml.files.len(), xml.features), (1, 1), "{xml:?}");
        assert!(
            xml.not_exported[0].1.contains("no stamping tool"),
            "{xml:?}"
        );
        let text = std::fs::read_to_string(&xml.files[0]).unwrap();
        assert_eq!(text.matches("<Punching ").count(), 1);
        assert_eq!(text.matches("<Bending ").count(), 1);
        assert!(text.contains(" name=\"Rail\""), "{text}");
        let dxf = run(&mut s, ExportKind::CopperDxf, "");
        assert_eq!(dxf.files.len(), 1);
        let pipe = run(&mut s, ExportKind::PipeBending, "");
        assert_eq!(pipe.files.len(), 2, "{pipe:?}");
    }
}
