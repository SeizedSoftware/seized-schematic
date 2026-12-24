//! 3D export in the application (T8.29, ADR-0143, ADR-0246; spec P3D-047, MFG-040, AUTO-029,
//! API-039): the export dialog with per-user schemes for layout spaces and design spaces, and
//! the `export3D` and `import3d` actions.

use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::action::{ActionContext, ActionError, ActionRegistry, Param};
use seized_core::export3d::{self as ex, Context, DesignScheme, ExportFile, Format, Scheme};
use seized_core::layout_space as ls;
use seized_core::machining::{Named, Output};
use seized_core::object::{Document, Object, ObjectId};
use seized_core::props::class;
use seized_io::export3d as ex_io;

use crate::export3d_scheme_ui::{self as su, Chosen, Pending};
use crate::i18n::I18n;
use crate::import3d_ui::Target;
use crate::state::AppState;

/// A file an export made: its path and its content.
pub type Written = (PathBuf, Vec<u8>);

/// Writes `files`, creating their directories: their paths.
pub fn write_all(files: Vec<Written>) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    for (path, content) in files {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        std::fs::write(&path, content).map_err(|e| format!("{}: {e}", path.display()))?;
        out.push(path);
    }
    Ok(out)
}

/// The scheme of an export: of a 3D format, or of the design space.
#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Data(Box<Chosen<Scheme>>),
    DesignSpace(Box<Chosen<DesignScheme>>),
}

impl Kind {
    fn data(state: &AppState, format: Format) -> Kind {
        let shipped = Scheme::shipped(format);
        Kind::Data(Box::new(Chosen::new(
            state,
            &Scheme::group(format),
            shipped,
        )))
    }

    fn design_space(state: &AppState) -> Kind {
        let shipped = DesignScheme::default();
        Kind::DesignSpace(Box::new(Chosen::new(state, DesignScheme::GROUP, shipped)))
    }

    fn select(&mut self, state: &AppState, name: &str) -> Result<(), String> {
        match self {
            Kind::Data(c) => c.select(state, name),
            Kind::DesignSpace(c) => c.select(state, name),
        }
    }

    fn output_mut(&mut self) -> &mut Output {
        match self {
            Kind::Data(c) => &mut c.values.output,
            Kind::DesignSpace(c) => &mut c.values.output,
        }
    }

    /// Whether one layout space gives one file, which can then be named freely.
    fn one_file(&self) -> bool {
        match self {
            Kind::Data(c) => c.values.format != Format::Step || !c.values.per_enclosure,
            Kind::DesignSpace(_) => false,
        }
    }
}

/// The 3D export dialog (P3D-047, MFG-040).
#[derive(Debug, Clone, PartialEq)]
pub struct Export3dDialog {
    kind: Kind,
    whole_project: bool,
    /// The file name typed for a single file; empty takes the scheme's.
    file: String,
    asking: Option<Pending>,
    files: Vec<PathBuf>,
    error: Option<String>,
}

impl Export3dDialog {
    fn new(kind: Kind) -> Export3dDialog {
        Export3dDialog {
            kind,
            whole_project: false,
            file: String::new(),
            asking: None,
            files: Vec::new(),
            error: None,
        }
    }
}

fn space_name(doc: &Document, space: ObjectId) -> Result<&str, String> {
    Ok(doc
        .get(space)
        .ok_or("No such layout space")?
        .text(ls::NAME_KEY))
}

impl AppState {
    /// `f` with what the 3D exports read of the open project.
    fn exporting<R>(&self, f: impl FnOnce(&Context<'_>) -> R) -> Result<R, String> {
        let p = self.project.as_ref().ok_or("no project is open")?;
        let doc = &p.session.doc;
        let models = |o: &Object| self.view_model(o);
        Ok(f(&Context {
            doc,
            project: doc.get(p.root),
            models: &models,
            completion: &self.completion(),
            format: &self.display_format(),
            tolerance: self.routing_tolerance(),
        }))
    }

    /// The directory an export writes to: `chosen`, else its scheme's.
    pub(crate) fn export_base(&self, chosen: Option<&Path>, output: &Output) -> PathBuf {
        chosen.map_or_else(
            || PathBuf::from(self.project_path_vars().expand_reference(&output.directory)),
            Path::to_path_buf,
        )
    }

    /// Export 3D data (P3D-047): each of `spaces` in `scheme`'s format, as STEP a file per
    /// enclosure when the scheme says so. `file` names a single file.
    pub fn export_3d(
        &self,
        scheme: &Scheme,
        directory: Option<&Path>,
        spaces: &[ObjectId],
        file: Option<&str>,
    ) -> Result<Vec<Written>, String> {
        let base = self.export_base(directory, &scheme.output);
        self.progress.expect(spaces.len());
        self.exporting(|c| {
            // What each file stands for, and its text.
            let mut named: Vec<Named<'_>> = Vec::new();
            let mut texts: Vec<(String, Option<String>)> = Vec::new();
            for space in spaces {
                let name = space_name(c.doc, *space)?;
                let around = c.doc.get(*space).into_iter().chain(c.project);
                if scheme.format == Format::Step {
                    let files = ex::step_files(c, *space, scheme);
                    if files.is_empty() {
                        return Err(format!("Layout space {name} has nothing to export"));
                    }
                    for f in files {
                        let ExportFile {
                            housing,
                            label,
                            solids,
                            curves,
                        } = f;
                        let label = [name, label.as_str()]
                            .into_iter()
                            .filter(|t| !t.is_empty())
                            .collect::<Vec<_>>()
                            .join("_");
                        texts.push((
                            ex_io::step(&label, &solids, &curves, scheme.step.version, false),
                            None,
                        ));
                        named.push(Named {
                            objects: housing
                                .and_then(|h| c.doc.get(h))
                                .into_iter()
                                .chain(around.clone())
                                .collect(),
                            label,
                        });
                    }
                    self.progress.step(name)?;
                    continue;
                }
                let solids = || ex::solids(c.doc, *space, c.models, scheme.detail.clamp(1, 3));
                texts.push(match scheme.format {
                    Format::Vrml => {
                        let (wrl, wri) = ex_io::vrml(&solids());
                        (wrl, Some(wri))
                    }
                    Format::Gltf => (ex_io::gltf(name, &solids(), false), None),
                    Format::Ifc | Format::Step => {
                        let elements = ex::ifc::elements(c, *space, scheme)?;
                        let project = c.project.ok_or("no project is open")?;
                        let building = ex_io::Building {
                            project: (project.id, &self.project_name()),
                            space: (*space, name),
                            elements: &elements,
                            version: scheme.ifc.version,
                            at: self.env.now(),
                        };
                        (ex_io::ifc(&building), None)
                    }
                });
                named.push(Named {
                    objects: around.collect(),
                    label: name.to_string(),
                });
                self.progress.step(name)?;
            }
            let mut paths: Vec<PathBuf> = scheme
                .output
                .paths(&named, scheme.format.extension(), c.format)
                .iter()
                .map(|p| base.join(p))
                .collect();
            if let ([only], Some(file)) = (&mut paths[..], file.filter(|f| !f.trim().is_empty())) {
                *only = base.join(with_extension(file.trim(), scheme.format.extension()));
            }
            let mut out = Vec::new();
            for (path, (text, side)) in paths.into_iter().zip(texts) {
                out.extend(side.map(|wri| (path.with_extension("wri"), wri.into_bytes())));
                out.push((path, text.into_bytes()));
            }
            Ok(out)
        })?
    }

    /// Design space export (MFG-040): per layout space a folder with one STEP file per
    /// placed part, in the item's own coordinates, and the XML listing every part with its
    /// STEP file, placement and cut-outs as `scheme` asks.
    pub fn export_design_space(
        &self,
        scheme: &DesignScheme,
        directory: Option<&Path>,
        spaces: &[ObjectId],
    ) -> Result<Vec<Written>, String> {
        let base = self.export_base(directory, &scheme.output);
        let zero = seized_core::machining::Zero::of(&self.settings);
        let macros = self.macros_dir.clone();
        self.exporting(|c| {
            let mut named = Vec::new();
            for space in spaces {
                named.push(Named {
                    objects: c.doc.get(*space).into_iter().chain(c.project).collect(),
                    label: space_name(c.doc, *space)?.to_string(),
                });
            }
            let mut out = Vec::new();
            for (space, xml) in spaces
                .iter()
                .zip(scheme.output.paths(&named, "xml", c.format))
            {
                let xml = base.join(xml);
                let dir = xml.with_extension("");
                let mut outline = |name: &str| crate::machining_ui::user_outline(&macros, name);
                let parts =
                    seized_core::design_space::export(c, *space, scheme, zero, &mut outline);
                for p in &parts {
                    let text =
                        ex_io::step(&p.name, &p.solids, &p.curves, scheme.step.version, false);
                    out.push((dir.join(&p.file), text.into_bytes()));
                }
                let text = ex_io::design_space_xml(
                    space_name(c.doc, *space)?,
                    &parts,
                    scheme.mounting_data,
                    scheme.nc_data,
                );
                out.push((
                    dir.join(xml.file_name().unwrap_or_default()),
                    text.into_bytes(),
                ));
            }
            Ok(out)
        })?
    }

    /// The layout spaces the dialog exports: all, those chosen in the navigator, else the
    /// open one.
    pub(crate) fn export_spaces(&self, whole_project: bool) -> Result<Vec<ObjectId>, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let spaces = if whole_project {
            ex::spaces(doc, &[])?
        } else if !self.layout_space_selection.is_empty() {
            self.layout_space_selection.clone()
        } else {
            self.view3d.layout_space.into_iter().collect()
        };
        if spaces.is_empty() {
            return Err("Open a layout space, or export the entire project".into());
        }
        Ok(spaces)
    }

    fn export3d_files(&self, d: &Export3dDialog) -> Result<Vec<Written>, String> {
        let spaces = self.export_spaces(d.whole_project)?;
        match &d.kind {
            Kind::Data(c) => self.export_3d(&c.values, None, &spaces, Some(&d.file)),
            Kind::DesignSpace(c) => self.export_design_space(&c.values, None, &spaces),
        }
    }

    /// `export3D` (AUTO-029, API-039).
    fn export3d_action(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        let fail = crate::actions::fail;
        let kind = c.get("TYPE").unwrap_or_default();
        if kind.eq_ignore_ascii_case("JT") {
            return Err(fail(
                "JT export is not available: it waits for reference JT files to verify against (ADR-0145)".into(),
            ));
        }
        let design_space = kind.eq_ignore_ascii_case("DESIGNSPACE");
        let format = match Format::from_key(kind) {
            Some(f) => f,
            None if design_space => Format::Step,
            None => return Err(fail(format!("Unknown 3D export type {kind}"))),
        };
        let mut kind = if design_space {
            Kind::design_space(self)
        } else {
            Kind::data(self, format)
        };
        kind.select(self, c.get("EXPORTSCHEME").unwrap_or_default())
            .map_err(fail)?;
        let spaces = self.installation_spaces(c)?;
        let dir = c
            .get("DESTINATIONPATH")
            .filter(|d| !d.is_empty())
            .map(PathBuf::from);
        let files = match &kind {
            Kind::Data(c) => self.export_3d(&c.values, dir.as_deref(), &spaces, None),
            Kind::DesignSpace(c) => self.export_design_space(&c.values, dir.as_deref(), &spaces),
        }
        .and_then(write_all)
        .map_err(fail)?;
        self.status = format!("{} {}", files.len(), self.i18n.tr("3D files written"));
        Ok(())
    }

    /// `import3d` (AUTO-029, API-039): STEP into a new layout space.
    fn import3d_action(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        let fail = crate::actions::fail;
        let file = PathBuf::from(c.get("IMPORTFILE").unwrap_or_default());
        let scheme = c.get("SCHEME").unwrap_or_default();
        match c
            .get("TYPE")
            .unwrap_or("STEP")
            .to_ascii_uppercase()
            .as_str()
        {
            "STEP" => self.import_3d(&file, Target::LayoutSpace, scheme).map(|_| ()).map_err(fail),
            "DESIGNSPACE" => self.import_3d(&file, Target::DesignSpace, scheme).map(|_| ()).map_err(fail),
            "JT" => Err(fail(
                "JT import is not available: it waits for reference JT files to verify against (ADR-0145)".into(),
            )),
            t => Err(fail(format!("Unknown 3D import type {t}"))),
        }
    }
}

/// `file` with `extension`, unless it has it.
pub(crate) fn with_extension(file: &str, extension: &str) -> String {
    let suffix = format!(".{extension}");
    if file.to_lowercase().ends_with(&suffix) {
        file.into()
    } else {
        format!("{file}{suffix}")
    }
}

/// The classes a file's naming properties come from, nearest first.
const NAMED_BY: &[&str] = &[ls::CLASS, class::PROJECT];

fn scheme_ui(
    ui: &mut egui::Ui,
    i: &I18n,
    state: &mut AppState,
    kind: &mut Kind,
) -> Result<(), String> {
    match kind {
        Kind::Data(c) => c.bar(ui, i, state),
        Kind::DesignSpace(c) => c.bar(ui, i, state),
    }?;
    su::directory_ui(ui, i, kind.output_mut());
    ui.collapsing(i.tr("Scheme settings"), |ui| match kind {
        Kind::Data(c) => {
            let s = &mut c.values;
            su::naming_ui(
                ui,
                i,
                "File names",
                "Name of the layout space",
                &mut s.output.naming,
                NAMED_BY,
            );
            su::subdirectories_ui(ui, i, &mut s.output, NAMED_BY, false);
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Degree of detailing"));
                ui.add(egui::Slider::new(&mut s.detail, 1..=3))
                    .labelled_by(l.id);
            });
            match s.format {
                Format::Step => {
                    ui.checkbox(
                        &mut s.external_only,
                        i.tr("Only the external representation of the enclosure"),
                    );
                    ui.checkbox(&mut s.per_enclosure, i.tr("Separate export per enclosure"));
                    su::step_options_ui(ui, i, &mut s.step);
                    Ok(())
                }
                Format::Ifc => su::ifc_options_ui(ui, i, state, &mut s.ifc),
                Format::Vrml | Format::Gltf => Ok(()),
            }
        }
        Kind::DesignSpace(c) => {
            let s = &mut c.values;
            su::naming_ui(
                ui,
                i,
                "XML file names",
                "Name of the layout space",
                &mut s.output.naming,
                NAMED_BY,
            );
            su::subdirectories_ui(ui, i, &mut s.output, NAMED_BY, false);
            ui.checkbox(&mut s.mounting_data, i.tr("3D mounting data"));
            ui.checkbox(&mut s.nc_data, i.tr("NC data"));
            su::naming_ui(
                ui,
                i,
                "STEP file names",
                "Item designation",
                &mut s.step_naming,
                &[seized_core::function::CLASS, ls::CLASS, class::PROJECT],
            );
            su::step_options_ui(ui, i, &mut s.step);
            Ok(())
        }
    })
    .body_returned
    .unwrap_or(Ok(()))
}

/// The 3D export window.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.export3d_dialog.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let mut run = false;
    egui::Window::new(match d.kind {
        Kind::Data(_) => i.tr("Export 3D data"),
        Kind::DesignSpace(_) => i.tr("Export design space"),
    })
    .id(egui::Id::unique("export3d"))
    .open(&mut open)
    .show(ctx, |ui| {
        ui.label(format!(
            "{}: {}",
            i.tr("Source"),
            state.export_source(d.whole_project)
        ));
        if let Kind::Data(c) = &d.kind {
            let mut format = c.values.format;
            ui.horizontal(|ui| {
                ui.label(i.tr("Format"));
                for f in Format::ALL {
                    ui.selectable_value(&mut format, f, f.label());
                }
            });
            if format != c.values.format {
                d.kind = Kind::data(state, format);
            }
        }
        if let Err(e) = scheme_ui(ui, &i, state, &mut d.kind) {
            d.error = Some(e);
        }
        ui.checkbox(&mut d.whole_project, i.tr("Apply to entire project"));
        if matches!(d.kind, Kind::Data(_)) {
            let single = d.kind.one_file()
                && state
                    .export_spaces(d.whole_project)
                    .is_ok_and(|s| s.len() == 1);
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("File name"));
                ui.add_enabled(single, egui::TextEdit::singleline(&mut d.file))
                    .labelled_by(l.id)
                    .on_hover_text(i.tr("Empty takes the name of the scheme"));
            });
            if !single {
                d.file.clear();
            }
        }
        run = ui.button(i.tr("Export")).clicked();
        match d.asking.as_ref().and_then(|p| p.ui(ui, &i)) {
            Some(true) => {
                if let Some(p) = d.asking.take() {
                    match p.overwrite() {
                        Ok(files) => d.files = files,
                        Err(e) => d.error = Some(e),
                    }
                }
            }
            Some(false) => d.asking = None,
            None => {}
        }
        if let Some(e) = &d.error {
            ui.colored_label(egui::Color32::RED, e);
        }
        if !d.files.is_empty() {
            ui.label(format!("{} {}", d.files.len(), i.tr("3D files written")));
        }
        egui::ScrollArea::vertical()
            .max_height(160.0)
            .show(ui, |ui| {
                for f in &d.files {
                    ui.label(f.display().to_string());
                }
            });
    });
    if run {
        (d.error, d.asking, d.files) = (None, None, Vec::new());
        match state.export3d_files(&d).and_then(Pending::write) {
            Ok(Ok(files)) => d.files = files,
            Ok(Err(pending)) => d.asking = Some(pending),
            Err(e) => d.error = Some(e),
        }
    }
    if open {
        state.export3d_dialog = Some(d);
    }
}

impl AppState {
    /// What an export dialog exports: the project's name or the layout spaces' names.
    pub(crate) fn export_source(&self, whole_project: bool) -> String {
        if whole_project {
            return self.project_name();
        }
        let (Some(s), Ok(spaces)) = (self.session(), self.export_spaces(false)) else {
            return "-".into();
        };
        spaces
            .iter()
            .filter_map(|id| space_name(&s.doc, *id).ok())
            .collect::<Vec<_>>()
            .join(", ")
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    use seized_core::action::ActionDef;
    r.register(
        ActionDef::new(
            "file.export_3d",
            "3D data…",
            "Export layout spaces as STEP, VRML, IFC or glTF",
        ),
        |s: &mut AppState, _| {
            s.export3d_dialog = Some(Export3dDialog::new(Kind::data(s, Format::Step)));
            Ok(())
        },
    );
    r.enabled_when("file.export_3d", AppState::has_project);
    r.register(
        ActionDef::new(
            "file.export_3d_pdf",
            "3D models as PDF…",
            "Export layout spaces as PDF, with the pages that show them if wanted",
        ),
        |s: &mut AppState, _| {
            let mut d = s.pdf_dialog();
            d.source = crate::pdf_files_ui::Source::LayoutSpaces;
            s.dialog = Some(crate::state::Dialog::ExportPdf(d));
            Ok(())
        },
    );
    r.enabled_when("file.export_3d_pdf", |s: &AppState| {
        s.export_spaces(false).is_ok()
    });
    r.register(
        ActionDef::new(
            "file.export_design_space",
            "Design space…",
            "Export layout spaces as one STEP file per part with an XML placement list",
        ),
        |s: &mut AppState, _| {
            s.export3d_dialog = Some(Export3dDialog::new(Kind::design_space(s)));
            Ok(())
        },
    );
    r.enabled_when("file.export_design_space", AppState::has_project);
    const EXPORT: &[Param] = &[
        Param::required(
            "TYPE",
            "STEP, VRML, IFC, GLTF or DESIGNSPACE (JT is not available)",
        ),
        Param::optional("PROJECTNAME", "The project; the open one when empty", ""),
        Param::optional(
            "INSTALLATIONSPACENAME",
            "A layout space; INSTALLATIONSPACENAME1, 2… for more; every one when none",
            "",
        ),
        Param::optional(
            "STRUCTURE",
            "The structure identifier telling same-named layout spaces apart; STRUCTURE1, 2…",
            "",
        ),
        Param::optional("DESTINATIONPATH", "The folder, created when missing", ""),
        Param::optional("EXPORTSCHEME", "The export scheme; Default when empty", ""),
        Param::optional(
            "SEPARATEFILES",
            "STEP: one file per layout space (always); the scheme decides on one per enclosure",
            "1",
        ),
    ];
    r.register(
        ActionDef::new(
            "export3D",
            "Export 3D data",
            "Export layout spaces as 3D files",
        )
        .params(EXPORT)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.export3d_action(c),
    );
    const IMPORT: &[Param] = &[
        Param::optional("TYPE", "STEP or DESIGNSPACE (JT is not available)", "STEP"),
        Param::optional("PROJECTNAME", "The project; the open one when empty", ""),
        Param::required("IMPORTFILE", "The file to import"),
        Param::optional(
            "SCHEME",
            "DESIGNSPACE: the import scheme; Default when empty",
            "",
        ),
    ];
    r.register(
        ActionDef::new(
            "import3d",
            "Import 3D data",
            "Import a STEP file or a design space",
        )
        .params(IMPORT)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.import3d_action(c),
    );
    r.enabled_when("export3D", AppState::has_project);
    r.enabled_when("import3d", AppState::has_project);
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::action::Channel;

    #[test]
    fn two_layout_spaces_to_ifc_and_step() {
        // P3D-047 AC: two layout spaces at detail 2 give two IFC files without cut-outs;
        // AUTO-029 AC: BR1 and BR2 to STEP land in DESTINATIONPATH.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = crate::actions::tests::test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        for _ in 0..2 {
            let space = s.new_layout_space().unwrap();
            s.place_enclosure(
                space,
                (800.0, 300.0, 1000.0),
                seized_core::mechanics3d::EnclosureType::Body,
            )
            .unwrap();
        }
        let doc = &s.session().unwrap().doc;
        let names: Vec<String> = seized_core::layout_space::layout_spaces(doc)
            .iter()
            .map(|o| o.text(seized_core::layout_space::NAME_KEY).to_string())
            .collect();
        let out = tmp.path().join("ifc");
        let mut c =
            ActionContext::from([("TYPE", "IFC"), ("DESTINATIONPATH", out.to_str().unwrap())]);
        s.run_action(Some(Channel::CommandLine), "export3D", &mut c)
            .unwrap();
        let files: Vec<_> = std::fs::read_dir(&out).unwrap().collect();
        assert_eq!(files.len(), 2);
        for f in files {
            let text = std::fs::read_to_string(f.unwrap().path()).unwrap();
            assert!(text.contains("IFCELECTRICDISTRIBUTIONBOARD"));
            // With the hyphen: the random ids of the file can spell "cut".
            assert!(!text.to_lowercase().contains("cut-out"), "no cut-outs");
            assert!(!text.contains("IFCOPENINGELEMENT"), "no cut-outs");
        }
        let step = tmp.path().join("step");
        let mut c = ActionContext::from([
            ("TYPE", "STEP"),
            ("INSTALLATIONSPACENAME1", names[0].as_str()),
            ("INSTALLATIONSPACENAME2", names[1].as_str()),
            ("DESTINATIONPATH", step.to_str().unwrap()),
        ]);
        s.run_action(Some(Channel::CommandLine), "export3D", &mut c)
            .unwrap();
        assert_eq!(std::fs::read_dir(&step).unwrap().count(), 2);
        // API-039 AC: one imports back as design space.
        let back = std::fs::read_dir(&step)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let mut c = ActionContext::from([
            ("TYPE", "DESIGNSPACE"),
            ("IMPORTFILE", back.to_str().unwrap()),
        ]);
        s.run_action(Some(Channel::CommandLine), "import3d", &mut c)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(seized_core::layout_space::layout_spaces(doc).len(), 3);
        // MFG-040 AC: each placed part gives one STEP file referenced in the XML.
        let ds = tmp.path().join("ds");
        let mut c = ActionContext::from([
            ("TYPE", "DESIGNSPACE"),
            ("INSTALLATIONSPACENAME", names[0].as_str()),
            ("DESTINATIONPATH", ds.to_str().unwrap()),
        ]);
        s.run_action(Some(Channel::CommandLine), "export3D", &mut c)
            .unwrap();
        let folder = std::fs::read_dir(&ds)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let steps: Vec<String> = std::fs::read_dir(&folder)
            .unwrap()
            .map(|f| f.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|f| f.ends_with(".stp"))
            .collect();
        assert!(!steps.is_empty());
        let xml = std::fs::read_to_string(folder.join(format!("{}.xml", names[0]))).unwrap();
        assert_eq!(xml.matches("<Part ").count(), steps.len());
        for f in &steps {
            assert!(xml.contains(&format!("StepFile=\"{f}\"")), "{f} in {xml}");
        }
        let mut c = ActionContext::from([("TYPE", "JT")]);
        assert!(
            s.run_action(Some(Channel::CommandLine), "export3D", &mut c)
                .is_err()
        );
    }
}
