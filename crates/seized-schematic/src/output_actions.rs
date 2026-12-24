//! The output actions of automation (AUTO-027, AUTO-028): `export` and `exportToGraphics`,
//! running the PDF, image and DXF/DWG exports without their dialogs, with the page
//! selection rules the actions share.

use seized_core::action::{ActionContext, ActionDef, ActionError, ActionRegistry, Param};
use seized_core::object::ObjectId;
use seized_store::project_file::OpenMode;

use crate::action_params::{failed, flag, given, invalid, keys, number, numbered};
use crate::filter_ui::FilterTarget;
use crate::state::AppState;

/// MODE of a parts import (AUTO-032): 0 adds new parts, 1 updates existing ones, 2 both;
/// anything else is 0.
fn parts_mode(c: &ActionContext) -> seized_core::parts_exchange::Behaviour {
    use seized_core::parts_exchange::Behaviour;
    match c.get("MODE") {
        Some("1") => Behaviour::UpdateExisting,
        Some("2") => Behaviour::UpdateAndAdd,
        _ => Behaviour::AddNew,
    }
}

/// Whether property value `x` reads `v`: a multilingual text in any of its languages.
fn value_is(x: &seized_core::value::Value, v: &str) -> bool {
    match x {
        seized_core::value::Value::MlText(m) => m.languages().any(|l| m.get_exact(l) == Some(v)),
        other => seized_core::settings::value_text(other) == v,
    }
}

/// What an export covers (the page-selection convention of AUTO-027): `PAGENAME` or
/// `PAGENAME1`, `PAGENAME2`, … win; else, with `USEPAGEFILTER`, the pages the page filter
/// lets through; else the project for a project type and the selected pages for a page
/// type.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Pages {
    Project,
    Chosen(Vec<ObjectId>),
    Selected,
}

/// Exports from parts management: the parts archive option of the export dialog (NEWS-027).
const REFERENCED_DATA: Param = Param::optional(
    "REFERENCEDDATA",
    "Export from parts management: 1 also writes the records and files the parts refer to",
    "0",
)
.one_of(&["0", "1"]);

impl AppState {
    pub(crate) fn output_pages(
        &self,
        c: &ActionContext,
        project: bool,
    ) -> Result<Pages, ActionError> {
        let names = numbered(c, "PAGENAME");
        let filter = given(c, "PAGEFILTERNAME")
            .map(|n| self.filter_named(FilterTarget::Pages, n))
            .transpose()?;
        if !names.is_empty() {
            let doc = &self
                .session()
                .ok_or_else(|| failed("No project is open".into()))?
                .doc;
            return names
                .iter()
                .map(|n| {
                    seized_core::page::find_by_full_name(doc, n, None, &self.page_structure)
                        .ok_or_else(|| failed(format!("There is no page {n}")))
                })
                .collect::<Result<_, _>>()
                .map(Pages::Chosen);
        }
        if flag(c, "USEPAGEFILTER", false)? {
            let doc = &self
                .session()
                .ok_or_else(|| failed("No project is open".into()))?
                .doc;
            return Ok(Pages::Chosen(
                seized_core::page::pages(doc, &self.page_structure)
                    .into_iter()
                    .filter(|p| match &filter {
                        Some(f) => self.page_passes(f, p.0),
                        None => self.page_visible(p.0),
                    })
                    .map(|p| p.id())
                    .collect(),
            ));
        }
        Ok(if project {
            Pages::Project
        } else {
            Pages::Selected
        })
    }

    /// The layout spaces an action names: `INSTALLATIONSPACENAME` with its `STRUCTURE`, or
    /// `INSTALLATIONSPACENAME1`, `STRUCTURE1`, …; every layout space of the project without.
    pub(crate) fn installation_spaces(
        &self,
        c: &ActionContext,
    ) -> Result<Vec<ObjectId>, ActionError> {
        let named = |suffix: &str| {
            let name = c
                .get(&format!("INSTALLATIONSPACENAME{suffix}"))
                .filter(|n| !n.trim().is_empty())?;
            let structure = c.get(&format!("STRUCTURE{suffix}")).unwrap_or_default();
            Some((name.to_string(), structure.to_string()))
        };
        let names: Vec<(String, String)> = named("")
            .into_iter()
            .chain((1..).map_while(|n: u32| named(&n.to_string())))
            .collect();
        let doc = &self
            .session()
            .ok_or_else(|| failed("No project is open".into()))?
            .doc;
        seized_core::export3d::spaces(doc, &names).map_err(failed)
    }

    /// Selects what `pages` names; whether the whole project is exported.
    pub(crate) fn select_output(&mut self, pages: Pages) -> bool {
        match pages {
            Pages::Project => true,
            Pages::Chosen(ids) => {
                crate::navigator::select_pages(self, &ids);
                false
            }
            Pages::Selected => false,
        }
    }

    /// The values of scheme `EXPORTSCHEME` of `set` (the Default scheme without one).
    fn export_scheme<T>(
        &self,
        set: &seized_core::scheme::SchemeSet,
        c: &ActionContext,
        from: impl Fn(&std::collections::BTreeMap<String, seized_core::value::Value>) -> T,
    ) -> Result<(String, T), ActionError> {
        let name = c
            .get("EXPORTSCHEME")
            .filter(|s| !s.is_empty())
            .unwrap_or(seized_core::scheme::DEFAULT_SCHEME);
        let s = set
            .get(name)
            .ok_or_else(|| failed(format!("There is no export scheme '{name}'")))?;
        Ok((name.to_string(), from(&s.values)))
    }

    /// The image export of `export` and `exportToGraphics` (AUTO-027, AUTO-028): the
    /// scheme's values, overridden by the parameters given.
    fn export_graphics(&mut self, c: &ActionContext, project: bool) -> Result<(), ActionError> {
        use crate::image_export_ui::ImageScheme;
        use seized_io::raster::Format;
        self.require_project()?;
        let pages = self.output_pages(c, project)?;
        let entire = self.select_output(pages);
        let mut d = self.image_dialog();
        let (scheme, values) =
            self.export_scheme(&self.image_schemes, c, ImageScheme::from_values)?;
        d.scheme = scheme;
        d.values = values;
        if let Some(f) = c.get("FORMAT").filter(|f| !f.is_empty()) {
            d.values.format = match f.to_ascii_uppercase().as_str() {
                "BMP" => Format::Bmp,
                "GIF" => Format::Gif,
                "JPG" | "JPEG" => Format::Jpg,
                "PNG" => Format::Png,
                "TIF" | "TIFF" => Format::Tiff,
                other => return Err(invalid(format!("unknown FORMAT '{other}'"))),
            };
            d.values.compression = d.values.format.compressions()[0].to_string();
        }
        if let Some(depth) = number::<u8>(c, "COLORDEPTH")? {
            if !crate::image_export_ui::DEPTHS.contains(&depth) {
                return Err(invalid(format!(
                    "COLORDEPTH is one of {:?}",
                    crate::image_export_ui::DEPTHS
                )));
            }
            d.values.depth = depth;
        }
        if let Some(width) = number::<u32>(c, "IMAGEWIDTH")?.filter(|w| *w > 0) {
            d.values.width = width;
        }
        if let Some(compression) = c.get("IMAGECOMPRESSION").filter(|v| !v.is_empty()) {
            let wanted = compression.to_ascii_lowercase();
            d.values.compression = d
                .values
                .format
                .compressions()
                .iter()
                .find(|c| c.to_ascii_lowercase() == wanted)
                .ok_or_else(|| {
                    invalid(format!(
                        "IMAGECOMPRESSION '{compression}' does not fit the format"
                    ))
                })?
                .to_string();
        }
        if c.get("BLACKWHITE").is_some() {
            d.values.black_white = flag(c, "BLACKWHITE", true)?;
        }
        // AUTO-027: the files go into a folder named after the project, there (PAGE-041).
        if let Some(dir) = c.get("DESTINATIONPATH").filter(|d| !d.is_empty()) {
            d.dir = dir.to_string();
        }
        d.entire_project = entire;
        self.export_images(&d).map(drop).map_err(failed)
    }

    /// The PDF export of `export` (AUTO-027): the scheme's settings and page filter;
    /// `EXPORTFILE` is the PDF.
    fn export_pdf_action(&mut self, c: &ActionContext, project: bool) -> Result<(), ActionError> {
        self.require_project()?;
        let pages = self.output_pages(c, project)?;
        let entire = self.select_output(pages);
        let mut d = self.pdf_dialog();
        let (scheme, values) =
            self.export_scheme(&self.pdf_schemes, c, crate::pdf_ui::PdfScheme::from_values)?;
        d.scheme = scheme;
        d.values = values;
        d.file = c
            .get("EXPORTFILE")
            .filter(|f| !f.is_empty())
            .ok_or_else(|| invalid("EXPORTFILE is needed"))?
            .to_string();
        if let Some(l) = c.get("LANGUAGE").filter(|l| !l.is_empty()) {
            d.values.languages = l.to_string();
        }
        match c.get("BLACKWHITE") {
            None | Some("") | Some("0") => {}
            Some("1") => d.values.color = seized_io::output::ColorMode::BlackWhite,
            Some("2") => d.values.color = seized_io::output::ColorMode::Grayscale,
            Some("3") => {
                d.values.color = seized_io::output::ColorMode::BlackWhite;
                d.values.invert_white = true;
            }
            Some(other) => return Err(invalid(format!("BLACKWHITE is 0 to 3, not '{other}'"))),
        }
        if c.get("USEZOOM").is_some() {
            d.values.use_zoom = flag(c, "USEZOOM", false)?;
        }
        if let Some(z) = number::<f64>(c, "ZOOMLEVEL")? {
            if !(1.0..=3500.0).contains(&z) {
                return Err(invalid("ZOOMLEVEL is 1 to 3500 mm"));
            }
            d.values.zoom_mm = z;
        }
        if c.get("USESIMPLELINK").is_some() {
            d.values.simplified_jumps = flag(c, "USESIMPLELINK", false)?;
        }
        if c.get("USEPRINTMARGINS").is_some() {
            d.values.use_margins = flag(c, "USEPRINTMARGINS", false)?;
        }
        d.entire_project = entire;
        self.export_pdf(&d).map(drop).map_err(failed)
    }

    /// The DXF/DWG export of `export` (AUTO-027): the scheme decides the format;
    /// `DESTINATIONPATH` the folder with TARGET Disk, the scheme's otherwise.
    fn export_dxf_action(&mut self, c: &ActionContext, project: bool) -> Result<(), ActionError> {
        self.require_project()?;
        let pages = self.output_pages(c, project)?;
        let entire = self.select_output(pages);
        let mut d = self.dxf_dialog();
        let (scheme, values) =
            self.export_scheme(&self.dxf_schemes, c, crate::dxf_ui::DxfScheme::from_values)?;
        d.scheme = scheme;
        d.values = values;
        let to_disk = c
            .get("TARGET")
            .is_some_and(|t| t.eq_ignore_ascii_case("disk"));
        if let Some(dir) = c
            .get("DESTINATIONPATH")
            .filter(|d| !d.is_empty() && to_disk)
        {
            d.dir = dir.to_string();
        }
        d.entire_project = entire;
        self.export_dxf(&d).map(drop).map_err(failed)
    }

    /// label (AUTO-035): a labeling scheme's output for the whole project (only the
    /// selected pages with USESELECTION), without the dialog.
    fn label_action(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        self.require_project()?;
        let mut d = self.labeling_dialog();
        if let Some(name) = c.get("CONFIGSCHEME").filter(|n| !n.is_empty()) {
            if self.labeling_schemes.get(name).is_none() {
                return Err(failed(format!("There is no labeling scheme '{name}'")));
            }
            d.scheme = name.to_string();
            d.edit = self.labeling_scheme(name);
        }
        if let Some(l) = c.get("LANGUAGE").filter(|l| !l.is_empty()) {
            d.lang = Some(l.to_string());
        }
        if let Some(f) = c.get("DESTINATIONFILE").filter(|f| !f.is_empty()) {
            d.edit.file.target = f.to_string();
        }
        let at_least_one = |name: &str| -> Result<usize, ActionError> {
            Ok(number::<usize>(c, name)?.unwrap_or(1)).and_then(|n| {
                if n >= 1 {
                    Ok(n)
                } else {
                    Err(invalid(format!("{name} is at least 1")))
                }
            })
        };
        d.label_repeats = at_least_one("RECREPEAT")?;
        d.total_repeats = at_least_one("TASKREPEAT")?;
        d.whole_project = !flag(c, "USESELECTION", false)?;
        d.start = flag(c, "SHOWOUTPUT", false)?;
        // Records are filtered by the schemes reports offer (RPT-024); there are no named
        // sort schemes, so SORTSCHEME names the properties themselves.
        d.records.filter = given(c, "FILTERSCHEME")
            .map(|n| self.filter_named(FilterTarget::Parts, n))
            .transpose()?;
        d.records.sorting = keys(c, "SORTSCHEME");
        let (file, _) = self.run_labeling(&d).map_err(failed)?;
        // Opened as the dialog opens it (RPT-044).
        if d.start {
            self.launch = Some(format!("file://{}", file.display()));
        }
        Ok(())
    }

    /// changelayer (AUTO-022): visibility, printing, text height and colour of layers;
    /// several at once with numbered parameters (LAYER1, VISIBLE1, … LAYER2, …).
    fn change_layer_action(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        use seized_core::layers::{FONT_SIZE_KEY, PRINT_KEY, VISIBLE_KEY};
        use seized_core::value::Value;
        self.require_project()?;
        let suffixes: Vec<String> = std::iter::once(String::new())
            .chain((1..).map(|n| n.to_string()))
            .take_while(|n| n.is_empty() || c.get(&format!("LAYER{n}")).is_some())
            .filter(|n| c.get(&format!("LAYER{n}")).is_some())
            .collect();
        if suffixes.is_empty() {
            return Err(invalid("LAYER is needed"));
        }
        for n in suffixes {
            let name = c.get(&format!("LAYER{n}")).unwrap_or_default();
            let id = self
                .layers()
                .and_then(|l| l.by_name(name).map(|l| l.id))
                .ok_or_else(|| failed(format!("There is no layer {name}")))?;
            let mut set =
                |key: &str, value: Value| self.set_layer(id, key, Some(value)).map_err(failed);
            set(
                VISIBLE_KEY,
                Value::Bool(flag(c, &format!("VISIBLE{n}"), true)?),
            )?;
            set(
                PRINT_KEY,
                Value::Bool(flag(c, &format!("PRINTED{n}"), true)?),
            )?;
            if let Some(h) = number::<f64>(c, &format!("TEXTHEIGHT{n}"))? {
                set(FONT_SIZE_KEY, Value::Coord(h))?;
            }
            if let Some(color) = number::<u8>(c, &format!("COLORID{n}"))? {
                set(seized_core::format::COLOR_KEY, Value::Int(i64::from(color)))?;
            }
        }
        Ok(())
    }

    /// GraphicalLayerTable (AUTO-022): the layer table exported to or imported from a file.
    fn layer_table_action(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        self.require_project()?;
        let file = |name: &str| {
            c.get(name)
                .filter(|f| !f.is_empty())
                .map(std::path::PathBuf::from)
                .ok_or_else(|| invalid(format!("{name} is needed")))
        };
        match c.get("TYPE").map(str::to_ascii_uppercase).as_deref() {
            Some("EXPORT") => self.export_layers(&file("EXPORTFILE")?).map_err(failed),
            Some("IMPORT") => self.import_layers(&file("IMPORTFILE")?).map_err(failed),
            _ => Err(invalid("TYPE is IMPORT or EXPORT")),
        }
    }

    /// The view pages of the templates `TEMPLATE1`, `TEMPLATE2`, … (AUTO-038), each of `kind`;
    /// of every template of that kind when none is named.
    fn create_views(
        &mut self,
        c: &ActionContext,
        kind: seized_core::model_view::Kind,
    ) -> Result<(), ActionError> {
        let replace = flag(c, "REPLACEEXISTING", false)?;
        let mut all = self.model_view_templates();
        let names: Vec<&str> = numbered(c, "TEMPLATE");
        let templates = if names.is_empty() {
            let of_kind: Vec<_> = all
                .into_iter()
                .map(|(n, s)| (n, s.value))
                .filter(|(_, t)| t.kind == kind)
                .collect();
            if of_kind.is_empty() {
                return Err(failed(
                    "The project has no template of this kind of view".into(),
                ));
            }
            of_kind
        } else {
            names
                .into_iter()
                .map(|n| match all.remove(n).map(|s| s.value) {
                    Some(t) if t.kind == kind => Ok((n.to_string(), t)),
                    Some(_) => Err(invalid(format!("Template {n} makes another kind of view"))),
                    None => Err(failed(format!("There is no template {n}"))),
                })
                .collect::<Result<_, _>>()?
        };
        for (name, t) in &templates {
            self.generate_view_pages(name, t, replace).map_err(failed)?;
        }
        Ok(())
    }

    /// reports (AUTO-038): PROJECT generates every report (the templates' and the others
    /// updated), UPDATEPROJECT updates every report, PAGES updates the reports of the
    /// report types of the pages named, UPDATEMODELVIEWPAGES the model views on them, and the
    /// CREATE types generate view pages from templates.
    fn reports_action(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        use seized_core::{model_view as mv, report};
        self.require_project()?;
        let ty = c
            .get("TYPE")
            .ok_or_else(|| invalid("TYPE is needed"))?
            .to_ascii_uppercase();
        let blocks_of = |s: &AppState, types: Option<&[String]>| -> Vec<ObjectId> {
            s.session()
                .map(|s| report::report_blocks(&s.doc))
                .unwrap_or_default()
                .into_iter()
                .filter(|b| types.is_none_or(|t| t.iter().any(|t| t == b.text(report::TYPE_KEY))))
                .map(|b| b.id)
                .collect()
        };
        match ty.as_str() {
            "PROJECT" => self.generate_project_reports().map(drop).map_err(failed),
            "UPDATEPROJECT" => {
                let blocks = blocks_of(self, None);
                self.update_reports(&blocks).map_err(failed)
            }
            "PAGES" => {
                let pages = match self.output_pages(c, false)? {
                    Pages::Chosen(ids) => ids,
                    _ => self.selection(),
                };
                let types: Vec<String> = {
                    let doc = &self
                        .session()
                        .ok_or_else(|| failed("No project is open".into()))?
                        .doc;
                    let blocks: Vec<&str> = pages
                        .iter()
                        .filter_map(|p| doc.get(*p))
                        .map(|p| p.text(report::PAGE_BLOCK_KEY))
                        .filter(|b| !b.is_empty())
                        .collect();
                    let mut types: Vec<String> = report::report_blocks(doc)
                        .into_iter()
                        .filter(|b| blocks.contains(&b.id.to_string().as_str()))
                        .map(|b| b.text(report::TYPE_KEY).to_string())
                        .collect();
                    types.sort();
                    types.dedup();
                    types
                };
                if types.is_empty() {
                    return Err(failed("None of the pages is a report page".into()));
                }
                let blocks = blocks_of(self, Some(&types));
                self.update_reports(&blocks).map_err(failed)
            }
            "UPDATEMODELVIEWPAGES" => {
                let pages = match self.output_pages(c, false)? {
                    Pages::Chosen(ids) => ids,
                    _ => self.selection(),
                };
                if pages.is_empty() {
                    return Err(invalid("PAGENAME is needed: no page is selected"));
                }
                for page in pages {
                    self.update_model_views(page).map_err(failed)?;
                }
                Ok(())
            }
            "CREATEMODELVIEWS" => self.create_views(c, mv::Kind::ModelView),
            "CREATECOPPERUNFOLDS" => self.create_views(c, mv::Kind::CopperUnfold),
            "CREATEDRILLINGVIEWS" => self.create_views(c, mv::Kind::DrillingView),
            other => Err(invalid(format!("unknown TYPE '{other}'"))),
        }
    }

    /// devicelist (AUTO-031): the device list exported, deleted or imported; FORMAT XML
    /// (the default), CSV or TXT.
    fn device_list_action(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        use crate::device_list_ui::Format;
        self.require_project()?;
        let format = match c.get("FORMAT").filter(|f| !f.is_empty()) {
            None => Format::Xml,
            Some(f) => {
                Format::from_key(f).ok_or_else(|| invalid(format!("unknown FORMAT '{f}'")))?
            }
        };
        let file = |name: &str| {
            c.get(name)
                .filter(|f| !f.is_empty())
                .map(std::path::PathBuf::from)
                .ok_or_else(|| invalid(format!("{name} is needed")))
        };
        match c.get("TYPE").map(str::to_ascii_uppercase).as_deref() {
            Some("EXPORT") => self
                .export_device_list(&file("EXPORTFILE")?, Some(format))
                .map_err(failed),
            Some("IMPORT") => self
                .import_device_list(&file("IMPORTFILE")?, Some(format))
                .map(drop)
                .map_err(failed),
            Some("DELETE") => self.delete_device_list().map(drop).map_err(failed),
            _ => Err(invalid("TYPE is IMPORT, EXPORT or DELETE")),
        }
    }

    /// import (AUTO-030): a CAD drawing inserted into a page (DXFPAGE, DWGPAGE) with scale
    /// and offset, or the comments of a reviewed PDF (PDFCOMMENTS).
    fn import_action(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        // AUTO-030, PRJ-011: a project exchange file becomes the new project PROJECTNAME
        // (the projects folder and the file's name without).
        if c.get("TYPE").map(str::to_ascii_uppercase).as_deref() == Some("PXFPROJECT") {
            let file = std::path::PathBuf::from(
                c.get("IMPORTFILE")
                    .filter(|f| !f.is_empty())
                    .ok_or_else(|| invalid("IMPORTFILE is needed"))?,
            );
            let target = c
                .get("PROJECTNAME")
                .filter(|p| !p.is_empty())
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| self.default_import_target(&file));
            return self
                .import_project_xml(&file, &target, c.get("SYNCHRONIZEPARTS") == Some("1"))
                .map(drop)
                .map_err(failed);
        }
        // Drawings become macro files: no project is needed.
        if c.get("TYPE")
            .is_some_and(|t| t.eq_ignore_ascii_case("DXFDWGFILES"))
        {
            return self.import_drawings_as_macros(c);
        }
        self.resolve_project(c.get("PROJECTNAME"), OpenMode::Default)
            .map_err(failed)?;
        let file = c
            .get("IMPORTFILE")
            .filter(|f| !f.is_empty())
            .map(std::path::PathBuf::from)
            .ok_or_else(|| invalid("IMPORTFILE is needed"))?;
        match c.get("TYPE").map(str::to_ascii_uppercase).as_deref() {
            Some("DXFPAGE" | "DWGPAGE") => {
                let page = match self.output_pages(c, false)? {
                    Pages::Chosen(ids) if ids.len() == 1 => ids[0],
                    Pages::Chosen(_) => return Err(invalid("one PAGENAME, please")),
                    _ => self
                        .selected_page
                        .ok_or_else(|| invalid("PAGENAME is needed"))?,
                };
                let scale = |name: &str| -> Result<f64, ActionError> {
                    Ok(number::<f64>(c, name)?.unwrap_or(1.0))
                };
                let offset = |name: &str| -> Result<f64, ActionError> {
                    Ok(number::<f64>(c, name)?.unwrap_or(0.0))
                };
                let scheme = c
                    .get("IMPORTSCHEME")
                    .filter(|s| !s.is_empty())
                    .unwrap_or(seized_core::scheme::DEFAULT_SCHEME);
                self.insert_dxf_at(
                    &file,
                    scheme,
                    page,
                    (scale("XSCALE")?, scale("YSCALE")?),
                    seized_geom::Point::new(offset("XOFFSET")?, offset("YOFFSET")?),
                )
                .map(drop)
                .map_err(failed)
            }
            Some("PDFCOMMENTS") => {
                let p = self.read_pdf_comments(&file).map_err(failed)?;
                self.import_pdf_comments(&p).map(drop).map_err(failed)
            }
            _ => Err(invalid(
                "TYPE is PXFPROJECT, DXFDWGFILES, DXFPAGE, DWGPAGE or PDFCOMMENTS",
            )),
        }
    }

    /// import /TYPE:DXFDWGFILES (AUTO-030, MAC-016): IMPORTFILE, or every drawing in
    /// SOURCEPATH, as a window macro in DESTINATIONPATH (the macros folder without).
    fn import_drawings_as_macros(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        let files = match (given(c, "IMPORTFILE"), given(c, "SOURCEPATH")) {
            (Some(f), None) => vec![std::path::PathBuf::from(f)],
            (None, Some(dir)) => {
                let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(dir)
                    .map_err(|e| failed(format!("{dir}: {e}")))?
                    .filter_map(|e| e.ok().map(|e| e.path()))
                    .filter(|p| {
                        p.extension().is_some_and(|x| {
                            x.eq_ignore_ascii_case("dxf") || x.eq_ignore_ascii_case("dwg")
                        })
                    })
                    .collect();
                files.sort();
                if files.is_empty() {
                    return Err(failed(format!("{dir} holds no DXF or DWG file")));
                }
                files
            }
            _ => return Err(invalid("give IMPORTFILE or SOURCEPATH")),
        };
        let scheme = given(c, "IMPORTSCHEME").unwrap_or(seized_core::scheme::DEFAULT_SCHEME);
        let dir = given(c, "DESTINATIONPATH")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| self.macros_dir.clone());
        self.dxf_macros(&files, scheme, &dir, flag(c, "OVERWRITE", false)?)
            .map(drop)
            .map_err(failed)
    }

    /// partslist (AUTO-032): the project's bill of materials exported or imported (CSV or
    /// XLSX), parts imported into or exported from parts management, or stored part
    /// properties deleted.
    fn parts_list_action(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        self.require_project()?;
        let file = |name: &str| {
            c.get(name)
                .filter(|f| !f.is_empty())
                .map(std::path::PathBuf::from)
                .ok_or_else(|| invalid(format!("{name} is needed")))
        };
        // AUTO-032: the extension the format gives is appended when missing.
        let with_ext = |f: std::path::PathBuf, ext: &str| {
            if f.extension().is_some() {
                f
            } else {
                f.with_extension(ext)
            }
        };
        match c.get("TYPE").map(str::to_ascii_uppercase).as_deref() {
            Some("EXPORT") => {
                let ext = match c.get("FORMAT").map(str::to_ascii_uppercase).as_deref() {
                    None | Some("" | "CSV") => "csv",
                    Some("XLSX") => "xlsx",
                    Some(other) => {
                        return Err(invalid(format!("FORMAT is CSV or XLSX, not '{other}'")));
                    }
                };
                self.export_bom(&with_ext(file("EXPORTFILE")?, ext))
                    .map(drop)
                    .map_err(failed)
            }
            Some("IMPORT") => self
                .import_bom(&file("IMPORTFILE")?)
                .map(drop)
                .map_err(failed),
            Some("IMPORTTOSYSTEM") => {
                let scheme = c
                    .get("FIELDASSIGNMENTSCHEME")
                    .filter(|s| !s.is_empty())
                    .unwrap_or(seized_core::scheme::DEFAULT_SCHEME)
                    .to_string();
                self.import_parts(
                    &[file("IMPORTFILE")?],
                    None,
                    parts_mode(c),
                    &scheme,
                    "",
                    flag(c, "ADDITIONAL_LANGUAGE", false)?,
                )
                .map(drop)
                .map_err(failed)
            }
            Some("EXPORTFROMSYSTEM") => self
                .export_parts(
                    &[],
                    flag(c, REFERENCED_DATA.name, false)?,
                    false,
                    &with_ext(file("EXPORTFILE")?, "xml"),
                    &[],
                    &[],
                )
                .map(drop)
                .map_err(failed),
            Some("DELETESTOREDPROPERTIES") => {
                let scheme = c
                    .get("CONFIGSCHEME")
                    .filter(|s| !s.is_empty())
                    .unwrap_or(seized_core::scheme::DEFAULT_SCHEME);
                let keys = self.delete_scheme_keys(scheme);
                self.delete_stored_properties(crate::stored_properties_ui::Scope::Project, &keys)
                    .map(drop)
                    .map_err(failed)
            }
            _ => Err(invalid(
                "TYPE is IMPORT, EXPORT, IMPORTTOSYSTEM, EXPORTFROMSYSTEM or DELETESTOREDPROPERTIES",
            )),
        }
    }

    /// partsmanagementapi (AUTO-033): parts management records imported, or exported by
    /// part number (PARTNUMBER, PARTNUMBER1, …) or, for EXPORTPARTS, every part matching
    /// the property filter pairs PROPERTYIDn and PROPERTYVALUEn.
    fn parts_management_action(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        use seized_core::{drilling, part_data, part_structure, parts};
        let file = |name: &str| {
            c.get(name)
                .filter(|f| !f.is_empty())
                .map(std::path::PathBuf::from)
                .ok_or_else(|| invalid(format!("{name} is needed")))
        };
        let ty = c
            .get("TYPE")
            .ok_or_else(|| invalid("TYPE is needed"))?
            .to_ascii_uppercase();
        if ty == "IMPORT" {
            return self
                .import_parts(
                    &[file("IMPORTFILE")?],
                    None,
                    parts_mode(c),
                    seized_core::scheme::DEFAULT_SCHEME,
                    "",
                    flag(c, "ADDITIONAL_LANGUAGE", false)?,
                )
                .map(drop)
                .map_err(failed);
        }
        let filters: Vec<(String, String)> = (1..)
            .map_while(|n| {
                Some((
                    c.get(&format!("PROPERTYID{n}"))?.to_string(),
                    c.get(&format!("PROPERTYVALUE{n}"))
                        .unwrap_or("")
                        .to_string(),
                ))
            })
            .collect();
        let ids: Vec<ObjectId> = {
            let db = self
                .parts
                .as_ref()
                .ok_or_else(|| failed("no parts database is open".into()))?;
            let doc = &db.session.doc;
            // What EXPORT takes by name, and each list export's records whole.
            let kinds: [(&str, &str, &str); 6] = [
                ("EXPORTPARTS", "PARTNUMBER", parts::CLASS),
                ("EXPORTMANUFACTURERS", "MANUFACTURER", parts::ADDRESS_CLASS),
                (
                    "EXPORTCONSTRUCTIONS",
                    "CONSTRUCTION",
                    drilling::PATTERN_CLASS,
                ),
                (
                    "EXPORTCONNECTIONPATTERNS",
                    "CONNECTIONPOINTPATTERN",
                    part_data::PATTERN_CLASS,
                ),
                (
                    "EXPORTACCESSORYLISTS",
                    "ACCESSORYLIST",
                    part_structure::LIST_CLASS,
                ),
                (
                    "EXPORTACCESSORYPLACEMENTS",
                    "ACCESSORYPLACEMENT",
                    part_structure::PLACEMENT_CLASS,
                ),
            ];
            let chosen = kinds.iter().find(|(name, _, _)| *name == ty);
            if chosen.is_none() && ty != "EXPORT" {
                return Err(invalid(format!("unknown TYPE '{ty}'")));
            }
            let filter = given(c, "FILTERSCHEME")
                .map(|n| self.filter_named(FilterTarget::Parts, n))
                .transpose()?;
            let fmt = self.display_format();
            let mut ids = Vec::new();
            for (_, parameter, class) in kinds.iter().filter(|k| chosen.is_none_or(|x| x.0 == k.0))
            {
                let names = numbered(c, parameter);
                // EXPORT takes only what is named; a list export everything without names.
                if names.is_empty() && chosen.is_none() {
                    continue;
                }
                ids.extend(
                    doc.of_class(class)
                        .filter(|o| {
                            let name = if *class == parts::CLASS {
                                parts::Part(o).number()
                            } else {
                                seized_core::parts_tree::record_name(o)
                            };
                            names.is_empty() || names.contains(&name)
                        })
                        .filter(|o| {
                            *class != parts::CLASS
                                || (filter.as_ref().is_none_or(|f| f.matches(o, &fmt))
                                    && filters
                                        .iter()
                                        .all(|(k, v)| o.get(k).is_some_and(|x| value_is(x, v))))
                        })
                        .map(|o| o.id),
                );
            }
            ids
        };
        if ids.is_empty() {
            return Err(failed("No record matches".into()));
        }
        let target = file("EXPORTFILE")?;
        let target = if target.extension().is_some() {
            target
        } else {
            target.with_extension("xml")
        };
        self.export_parts(
            &ids,
            flag(c, REFERENCED_DATA.name, false)?,
            false,
            &target,
            &[],
            &[],
        )
        .map(drop)
        .map_err(failed)
    }

    /// export (AUTO-027).
    fn export_action(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        let ty = c
            .get("TYPE")
            .ok_or_else(|| invalid("TYPE is needed"))?
            .to_ascii_uppercase();
        match ty.as_str() {
            "PDFPROJECTSCHEME" | "PDFPROJECT" => self.export_pdf_action(c, true),
            "PDFPAGESSCHEME" | "PDFPAGES" => self.export_pdf_action(c, false),
            "GRAPHICPROJECT" => self.export_graphics(c, true),
            "GRAPHICPAGE" => self.export_graphics(c, false),
            "DXFPROJECT" | "DWGPROJECT" | "DXFDWGPROJECTSCHEME" => self.export_dxf_action(c, true),
            "DXFPAGE" | "DWGPAGE" | "DXFDWGPAGESCHEME" => self.export_dxf_action(c, false),
            // AUTO-027, PRJ-010: the project exchange file, into DESTINATIONPATH.
            "XMLPROJECT" | "PXFPROJECT" => {
                self.require_project()?;
                let dir = c
                    .get("DESTINATIONPATH")
                    .filter(|d| !d.is_empty())
                    .ok_or_else(|| invalid("DESTINATIONPATH is needed"))?;
                self.export_project_xml(None, std::path::Path::new(dir))
                    .map(drop)
                    .map_err(failed)
            }
            other => Err(invalid(format!("unknown TYPE '{other}'"))),
        }
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    const COMMON: [Param; 5] = [
        Param::optional("PROJECTNAME", "The project, as edit finds it", ""),
        Param::optional(
            "PAGENAME",
            "A page by full name; PAGENAME1, PAGENAME2, … for several",
            "",
        ),
        Param::optional(
            "USEPAGEFILTER",
            "1: the pages the page filter lets through, when no page is named",
            "0",
        )
        .one_of(&["0", "1"]),
        Param::optional("EXPORTSCHEME", "The export scheme; Default without", ""),
        Param::optional(
            "PAGEFILTERNAME",
            "With USEPAGEFILTER the page filter; the one in use without",
            "",
        ),
    ];
    const EXPORT: &[Param] = &[
        Param::required(
            "TYPE",
            "PDFPROJECTSCHEME, PDFPAGESSCHEME, GRAPHICPROJECT, GRAPHICPAGE, DXFPROJECT, DXFPAGE or PXFPROJECT",
        ),
        COMMON[0],
        COMMON[1],
        COMMON[2],
        COMMON[3],
        COMMON[4],
        Param::optional("EXPORTFILE", "PDF types: the PDF file", ""),
        Param::optional(
            "DESTINATIONPATH",
            "Graphic and DXF types and PXFPROJECT: the folder",
            "",
        ),
        Param::optional(
            "TARGET",
            "DXF types: Disk uses DESTINATIONPATH",
            "FromSettings",
        ),
        Param::optional("LANGUAGE", "PDF types: the languages, comma-separated", ""),
        Param::optional("FORMAT", "Graphic types: BMP, GIF, JPG, PNG or TIF", ""),
        Param::optional("COLORDEPTH", "Graphic types: bits per pixel", ""),
        Param::optional("IMAGEWIDTH", "Graphic types: the width in pixels", ""),
        Param::optional(
            "IMAGECOMPRESSION",
            "Graphic types: the TIFF compression",
            "",
        ),
        Param::optional(
            "BLACKWHITE",
            "1 black and white; PDF types also 2 grayscale, 3 white inverted",
            "",
        ),
        Param::optional("USEZOOM", "PDF types: jumps show a zoomed section", ""),
        Param::optional(
            "ZOOMLEVEL",
            "PDF types: the section's height, 1 to 3500 mm",
            "",
        ),
        Param::optional("USESIMPLELINK", "PDF types: one link per component", ""),
        Param::optional("USEPRINTMARGINS", "PDF types: the print margins", ""),
    ];
    r.register(
        ActionDef::new(
            "export",
            "Export",
            "Export pages or the project to PDF, image or DXF/DWG files without a dialog",
        )
        .params(EXPORT)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.export_action(c),
    );
    const LABEL: &[Param] = &[
        Param::optional("PROJECTNAME", "The project, as edit finds it", ""),
        Param::optional(
            "CONFIGSCHEME",
            "The labeling scheme; the last used without",
            "",
        ),
        Param::optional("LANGUAGE", "The output language", ""),
        Param::optional(
            "DESTINATIONFILE",
            "The output file; the scheme's without",
            "",
        ),
        Param::optional("RECREPEAT", "Copies of each label", "1"),
        Param::optional("TASKREPEAT", "Copies of the whole output", "1"),
        Param::optional("SHOWOUTPUT", "1 opens the file afterwards", "0").one_of(&["0", "1"]),
        Param::optional("USESELECTION", "1 for the selected pages only", "0").one_of(&["0", "1"]),
        Param::optional("FILTERSCHEME", "The filter on the records; all without", ""),
        Param::optional(
            "SORTSCHEME",
            "The properties the records are sorted by, separated by ;",
            "",
        ),
    ];
    r.register(
        ActionDef::new(
            "label",
            "Labeling",
            "Export labeling and manufacturing data through a labeling scheme",
        )
        .params(LABEL)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.label_action(c),
    );
    const CHANGE_LAYER: &[Param] = &[
        Param::optional("PROJECTNAME", "The project, as edit finds it", ""),
        Param::required(
            "LAYER",
            "The layer by name; LAYER1, LAYER2, … with the same numbers on what follows",
        ),
        Param::optional("VISIBLE", "1 shows the layer", "1").one_of(&["0", "1"]),
        Param::optional("PRINTED", "1 prints the layer", "1").one_of(&["0", "1"]),
        Param::optional("TEXTHEIGHT", "The layer's font size (mm)", ""),
        Param::optional("COLORID", "The layer's colour number", ""),
    ];
    r.register(
        ActionDef::new(
            "changelayer",
            "Change layer",
            "Change the properties of layers",
        )
        .params(CHANGE_LAYER)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.change_layer_action(c),
    );
    const LAYER_TABLE: &[Param] = &[
        Param::required("TYPE", "IMPORT or EXPORT").one_of(&["IMPORT", "EXPORT"]),
        Param::optional("PROJECTNAME", "The project, as edit finds it", ""),
        Param::optional("IMPORTFILE", "IMPORT: the layer table file", ""),
        Param::optional("EXPORTFILE", "EXPORT: the layer table file", ""),
    ];
    r.register(
        ActionDef::new(
            "GraphicalLayerTable",
            "Layer table",
            "Export the layer table to a file or import it from one",
        )
        .params(LAYER_TABLE)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.layer_table_action(c),
    );
    const REPORTS: &[Param] = &[
        Param::required(
            "TYPE",
            "PROJECT, UPDATEPROJECT, PAGES, UPDATEMODELVIEWPAGES, CREATEMODELVIEWS, CREATECOPPERUNFOLDS or CREATEDRILLINGVIEWS",
        ),
        Param::optional("PROJECTNAME", "The project, as edit finds it", ""),
        Param::optional(
            "PAGENAME",
            "PAGES, UPDATEMODELVIEWPAGES: a page by full name; PAGENAME1, PAGENAME2, … for several",
            "",
        ),
        Param::optional(
            "USEPAGEFILTER",
            "PAGES, UPDATEMODELVIEWPAGES: the pages the page filter lets through",
            "0",
        )
        .one_of(&["0", "1"]),
        Param::optional(
            "TEMPLATE1",
            "CREATE types: the template of the views; TEMPLATE2, … for more; every one of the kind without",
            "",
        ),
        Param::optional(
            "REPLACEEXISTING",
            "CREATE types: 1 changes the views the project has instead of adding pages",
            "0",
        )
        .one_of(&["0", "1"]),
    ];
    r.register(
        ActionDef::new("reports", "Reports", "Generate or update reports")
            .params(REPORTS)
            .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.reports_action(c),
    );
    const DEVICE_LIST: &[Param] = &[
        Param::required("TYPE", "IMPORT, EXPORT or DELETE").one_of(&["IMPORT", "EXPORT", "DELETE"]),
        Param::optional("PROJECTNAME", "The project, as edit finds it", ""),
        Param::optional("IMPORTFILE", "IMPORT: the file", ""),
        Param::optional("EXPORTFILE", "EXPORT: the file", ""),
        Param::optional("FORMAT", "XML, CSV or TXT", "XML").one_of(&["XML", "CSV", "TXT"]),
    ];
    r.register(
        ActionDef::new(
            "devicelist",
            "Device list",
            "Import, export or delete the device list",
        )
        .params(DEVICE_LIST)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.device_list_action(c),
    );
    const IMPORT: &[Param] = &[
        Param::required(
            "TYPE",
            "PXFPROJECT, DXFDWGFILES, DXFPAGE, DWGPAGE or PDFCOMMENTS",
        ),
        Param::optional("PROJECTNAME", "The project, as edit finds it", ""),
        Param::optional("IMPORTFILE", "The file to import", ""),
        Param::optional(
            "SOURCEPATH",
            "DXFDWGFILES: every drawing in this folder, in place of IMPORTFILE",
            "",
        ),
        Param::optional(
            "DESTINATIONPATH",
            "DXFDWGFILES: the folder of the macros; the macros folder without",
            "",
        ),
        Param::optional("OVERWRITE", "DXFDWGFILES: 1 replaces macros", "0").one_of(&["0", "1"]),
        Param::optional(
            "SYNCHRONIZEPARTS",
            "PXFPROJECT: 1 also brings the parts into parts management",
            "0",
        )
        .one_of(&["0", "1"]),
        Param::optional(
            "IMPORTSCHEME",
            "DXF/DWG: the import scheme; Default without",
            "",
        ),
        Param::optional("PAGENAME", "DXF/DWG: the page; the open one without", ""),
        Param::optional("XSCALE", "DXF/DWG: the X scale", "1"),
        Param::optional("YSCALE", "DXF/DWG: the Y scale", "1"),
        Param::optional("XOFFSET", "DXF/DWG: the X offset (mm)", "0"),
        Param::optional("YOFFSET", "DXF/DWG: the Y offset (mm)", "0"),
    ];
    r.register(
        ActionDef::new(
            "import",
            "Import",
            "Import a project exchange file, CAD drawings into macros or a page, or the comments of a reviewed PDF",
        )
        .params(IMPORT)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.import_action(c),
    );
    const ADDITIONAL_LANGUAGE: Param = Param::optional(
        "ADDITIONAL_LANGUAGE",
        "Import into parts management: 1 adds the file's languages to the texts, else it replaces them",
        "0",
    )
    .one_of(&["0", "1"]);
    const PARTS_LIST: &[Param] = &[
        REFERENCED_DATA,
        Param::required(
            "TYPE",
            "IMPORT, EXPORT, IMPORTTOSYSTEM, EXPORTFROMSYSTEM or DELETESTOREDPROPERTIES",
        ),
        Param::optional("PROJECTNAME", "The project, as edit finds it", ""),
        Param::optional("IMPORTFILE", "IMPORT, IMPORTTOSYSTEM: the file", ""),
        Param::optional("EXPORTFILE", "EXPORT, EXPORTFROMSYSTEM: the file", ""),
        Param::optional("FORMAT", "EXPORT: CSV or XLSX", "CSV"),
        Param::optional(
            "FIELDASSIGNMENTSCHEME",
            "IMPORTTOSYSTEM: the field assignment",
            "",
        ),
        Param::optional(
            "MODE",
            "0 adds new parts, 1 updates existing ones, 2 both",
            "0",
        )
        .one_of(&["0", "1", "2"]),
        ADDITIONAL_LANGUAGE,
        Param::optional(
            "CONFIGSCHEME",
            "DELETESTOREDPROPERTIES: the scheme of the properties to delete",
            "",
        ),
    ];
    r.register(
        ActionDef::new(
            "partslist",
            "Parts list",
            "Export or import the bill of materials, exchange parts with parts management, delete stored part properties",
        )
        .params(PARTS_LIST)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.parts_list_action(c),
    );
    const PARTS_MANAGEMENT: &[Param] = &[
        REFERENCED_DATA,
        Param::required(
            "TYPE",
            "IMPORT, EXPORT, EXPORTPARTS, EXPORTMANUFACTURERS, EXPORTCONSTRUCTIONS, EXPORTCONNECTIONPATTERNS, EXPORTACCESSORYLISTS or EXPORTACCESSORYPLACEMENTS",
        ),
        Param::optional("IMPORTFILE", "IMPORT: the file", ""),
        Param::optional("EXPORTFILE", "The export types: the file", ""),
        ADDITIONAL_LANGUAGE,
        Param::optional("FILTERSCHEME", "Parts: the filter; all without", ""),
        Param::optional("MANUFACTURER", "An address; MANUFACTURER1, …", ""),
        Param::optional("CONSTRUCTION", "A drilling pattern; CONSTRUCTION1, …", ""),
        Param::optional(
            "CONNECTIONPOINTPATTERN",
            "A connection point pattern; CONNECTIONPOINTPATTERN1, …",
            "",
        ),
        Param::optional("ACCESSORYLIST", "An accessory list; ACCESSORYLIST1, …", ""),
        Param::optional(
            "ACCESSORYPLACEMENT",
            "An accessory placement; ACCESSORYPLACEMENT1, …",
            "",
        ),
        Param::optional(
            "MODE",
            "IMPORT: 0 adds new parts, 1 updates existing ones, 2 both",
            "0",
        )
        .one_of(&["0", "1", "2"]),
        Param::optional(
            "PARTNUMBER",
            "A part number; PARTNUMBER1, PARTNUMBER2, … for several",
            "",
        ),
        Param::optional(
            "PROPERTYID1",
            "EXPORTPARTS: a part property; with PROPERTYVALUE1, PROPERTYID2, … filters",
            "",
        ),
        Param::optional(
            "PROPERTYVALUE1",
            "EXPORTPARTS: the value PROPERTYID1 must have",
            "",
        ),
    ];
    r.register(
        ActionDef::new(
            "partsmanagementapi",
            "Parts management",
            "Import parts into parts management or export its records, by name, number or filter",
        )
        .params(PARTS_MANAGEMENT)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.parts_management_action(c),
    );
    const GRAPHICS: &[Param] = &[
        Param::required("TYPE", "GRAPHICPROJECT or GRAPHICPAGE")
            .one_of(&["GRAPHICPROJECT", "GRAPHICPAGE"]),
        COMMON[0],
        COMMON[1],
        COMMON[2],
        COMMON[3],
        COMMON[4],
        Param::optional("DESTINATIONPATH", "The folder", ""),
        Param::optional(
            "FORMAT",
            "BMP, GIF, JPG, PNG or TIF; the scheme's without",
            "",
        ),
        Param::optional("COLORDEPTH", "Bits per pixel; the scheme's without", ""),
        Param::optional(
            "IMAGEWIDTH",
            "The width in pixels; the scheme's without",
            "",
        ),
        Param::optional(
            "IMAGECOMPRESSION",
            "The TIFF compression; the scheme's without",
            "",
        ),
        Param::optional("BLACKWHITE", "1 black and white", ""),
    ];
    r.register(
        ActionDef::new(
            "exportToGraphics",
            "Export to graphics",
            "Export pages or the project as image files through an image export scheme",
        )
        .params(GRAPHICS)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| {
            let project = match c.get("TYPE").map(str::to_ascii_uppercase).as_deref() {
                Some("GRAPHICPROJECT") => true,
                Some("GRAPHICPAGE") => false,
                _ => return Err(invalid("TYPE is GRAPHICPROJECT or GRAPHICPAGE")),
            };
            s.export_graphics(c, project)
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::action::Channel;

    fn two_pages(s: &mut AppState, dir: &std::path::Path) -> Vec<ObjectId> {
        s.create_project(dir, "P").unwrap();
        ["1", "2"]
            .iter()
            .zip(["K1", "K2"])
            .map(|(n, loc)| {
                s.create_page(n, seized_core::PageType::SchematicMultiLine, "", "A1", loc)
                    .unwrap()
            })
            .collect()
    }

    #[test]
    fn reports_creates_replaces_and_updates_model_views() {
        // AUTO-038, API-044: the CREATE types build view pages from the templates of their
        // kind, REPLACEEXISTING changes those views, UPDATEMODELVIEWPAGES updates pages.
        use seized_core::{model_view as mv, view_template as vt};
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let space = s.new_layout_space().unwrap();
        s.place_free_panel(space, (600.0, 800.0, 3.0)).unwrap();
        let surface = crate::devices3d_ui::surfaces(&s.session().unwrap().doc, space)[0].0;
        s.place_built("rail", |doc, store| {
            use seized_core::{copper as cu, copper_rail as cr};
            let path = [(0.0, 0.0), (200.0, 0.0), (200.0, 120.0)];
            let rail = cr::Rail::in_plane(&path, cr::Style::Flat, 10.0, (30.0, 5.0), 0.0);
            let how = cu::Placing::default();
            cu::place(
                doc,
                doc.get(surface).unwrap(),
                (100.0, 40.0),
                &rail,
                how,
                store,
            )
        })
        .unwrap();
        for (name, kind) in [
            ("Views", mv::Kind::ModelView),
            ("Holes", mv::Kind::DrillingView),
            ("Copper", mv::Kind::CopperUnfold),
        ] {
            let t = vt::Template {
                kind,
                filter: (kind != mv::Kind::CopperUnfold).then(crate::model_view_ui::tests::panels),
                ..vt::Template::default()
            };
            s.save_model_view_template(name, &t).unwrap();
        }
        let run = |s: &mut AppState, params: &[(&str, &str)]| {
            let mut c: ActionContext = params
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            s.run_action(Some(Channel::CommandLine), "reports", &mut c)
        };
        let kinds = |s: &AppState| -> Vec<mv::Kind> {
            mv::views(&s.session().unwrap().doc)
                .into_iter()
                .map(|v| mv::Kind::of(&mv::Settings::of(v).unwrap()))
                .collect()
        };
        run(&mut s, &[("TYPE", "CREATEMODELVIEWS")]).unwrap();
        run(
            &mut s,
            &[("TYPE", "CREATEDRILLINGVIEWS"), ("TEMPLATE1", "Holes")],
        )
        .unwrap();
        run(&mut s, &[("TYPE", "CREATECOPPERUNFOLDS")]).unwrap();
        let made = kinds(&s);
        assert_eq!(made.len(), 3);
        for kind in [
            mv::Kind::ModelView,
            mv::Kind::DrillingView,
            mv::Kind::CopperUnfold,
        ] {
            assert_eq!(made.iter().filter(|k| **k == kind).count(), 1, "{kind:?}");
        }
        // A template of another kind, or none of that name.
        for name in ["Holes", "none"] {
            assert!(run(&mut s, &[("TYPE", "CREATEMODELVIEWS"), ("TEMPLATE1", name)]).is_err());
        }
        // Replacing changes the view there is; without, a page more.
        let mut t = s.model_view_templates().remove("Views").unwrap().value;
        t.style = mv::Style::Shading.code();
        s.save_model_view_template("Views", &t).unwrap();
        run(
            &mut s,
            &[("TYPE", "CREATEMODELVIEWS"), ("REPLACEEXISTING", "1")],
        )
        .unwrap();
        assert_eq!(kinds(&s).len(), 3);
        let (page, view) = {
            let doc = &s.session().unwrap().doc;
            let v = mv::views(doc)
                .into_iter()
                .find(|v| mv::Kind::of(&mv::Settings::of(v).unwrap()) == mv::Kind::ModelView)
                .unwrap();
            assert_eq!(mv::Settings::of(v).unwrap().style, mv::Style::Shading);
            (v.parent.unwrap(), v.id)
        };
        run(&mut s, &[("TYPE", "CREATEMODELVIEWS")]).unwrap();
        assert_eq!(kinds(&s).len(), 4);
        // A panel more in the space: the page's view is out of date until updated.
        s.place_length_item(
            surface,
            seized_core::mechanics3d::LengthKind::MountingRail,
            (35.0, 7.5),
            ((0.0, 300.0), (500.0, 300.0)),
        )
        .unwrap();
        assert!(!s.outdated_model_views(page).is_empty());
        let name = seized_core::page::PageRef(s.session().unwrap().doc.get(page).unwrap())
            .full_name(&s.page_structure);
        run(
            &mut s,
            &[("TYPE", "UPDATEMODELVIEWPAGES"), ("PAGENAME1", &name)],
        )
        .unwrap();
        assert!(s.outdated_model_views(page).is_empty(), "{view}");
    }

    #[test]
    fn a_pdf_export_through_a_filtering_scheme_holds_the_pages_it_lets_through() {
        // T6.29 acceptance: two pages exported to PDF through a scheme whose page filter
        // passes one hold one page.
        use seized_core::filter::{Criterion, Filter, Operator, Row};
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        two_pages(&mut s, tmp.path());
        let f = Filter {
            rows: vec![Row::Criterion(Criterion::new(
                "location_designation",
                Operator::Equal,
                "K1",
            ))],
        };
        s.page_filter
            .schemes
            .create(
                "K1 pages",
                "",
                seized_core::scheme::SchemeOrigin::User,
                f.to_values(),
            )
            .unwrap();
        let scheme = crate::pdf_ui::PdfScheme {
            page_filter: "K1 pages".into(),
            ..Default::default()
        };
        s.pdf_schemes
            .create(
                "K1 only",
                "",
                seized_core::scheme::SchemeOrigin::User,
                scheme.to_values(),
            )
            .unwrap();
        let file = tmp.path().join("k1.pdf");
        let mut c = ActionContext::from([
            ("TYPE", "PDFPROJECTSCHEME"),
            ("EXPORTSCHEME", "K1 only"),
            ("EXPORTFILE", file.to_str().unwrap()),
        ]);
        s.run_action(Some(Channel::CommandLine), "export", &mut c)
            .unwrap();
        let bytes = std::fs::read(&file).unwrap();
        let count = |n: &[u8]| bytes.windows(n.len()).filter(|w| *w == n).count();
        assert_eq!(count(b"/Type/Page") - count(b"/Type/Pages"), 1);
        // An unknown scheme is refused.
        c.set("EXPORTSCHEME", "Nobody");
        assert!(
            s.run_action(Some(Channel::CommandLine), "export", &mut c)
                .is_err()
        );
    }

    #[test]
    fn label_writes_each_label_as_often_as_recrepeat_says() {
        // T6.29 acceptance (AUTO-035): label with RECREPEAT:3 writes each label three
        // times; the whole project, whatever page is selected.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let pages = two_pages(&mut s, tmp.path());
        for (page, x) in [(pages[0], 40.0), (pages[1], 80.0)] {
            s.place_symbol(
                page,
                seized_geom::Point::new(x, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        }
        crate::navigator::select_pages(&mut s, &pages[..1]);
        let file = tmp.path().join("labels.txt");
        let once = |s: &mut AppState, repeat: &str| -> Vec<String> {
            let mut c = ActionContext::from([
                ("DESTINATIONFILE", file.to_str().unwrap()),
                ("RECREPEAT", repeat),
            ]);
            s.run_action(Some(Channel::CommandLine), "label", &mut c)
                .unwrap();
            std::fs::read_to_string(&file)
                .unwrap()
                .lines()
                .map(str::to_string)
                .collect()
        };
        let single = once(&mut s, "1");
        assert!(!single.is_empty());
        let tripled = once(&mut s, "3");
        assert_eq!(tripled.len(), single.len() * 3);
        for line in &single {
            assert_eq!(tripled.iter().filter(|l| *l == line).count(), 3, "{line}");
        }
        let mut c = ActionContext::from([("RECREPEAT", "0")]);
        assert!(
            s.run_action(Some(Channel::CommandLine), "label", &mut c)
                .is_err()
        );
        let mut c = ActionContext::from([("CONFIGSCHEME", "Nobody")]);
        assert!(
            s.run_action(Some(Channel::CommandLine), "label", &mut c)
                .is_err()
        );
    }

    #[test]
    fn a_named_page_filter_chooses_the_pages_for_the_call() {
        // AUTO-027: PAGEFILTERNAME with USEPAGEFILTER; the filter in use stays in use.
        use seized_core::filter::{Criterion, Filter, Operator, Row};
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let pages = two_pages(&mut s, tmp.path());
        let f = Filter {
            rows: vec![Row::Criterion(Criterion::new(
                "page_name",
                Operator::Equal,
                "2",
            ))],
        };
        s.page_filter
            .schemes
            .create(
                "Second",
                "",
                seized_core::scheme::SchemeOrigin::User,
                f.to_values(),
            )
            .unwrap();
        let mut c = ActionContext::from([("USEPAGEFILTER", "1"), ("PAGEFILTERNAME", "Second")]);
        assert_eq!(
            s.output_pages(&c, true).unwrap(),
            Pages::Chosen(vec![pages[1]])
        );
        assert!(s.page_filter.active.is_none());
        c.set("PAGEFILTERNAME", "");
        assert_eq!(s.output_pages(&c, true).unwrap(), Pages::Chosen(pages));
        c.set("PAGEFILTERNAME", "Third");
        assert!(s.output_pages(&c, true).is_err());
    }

    #[test]
    fn labels_are_filtered_and_sorted_by_the_call() {
        // AUTO-035: FILTERSCHEME and SORTSCHEME; the whole project without them.
        use seized_core::filter::{Criterion, Filter, Operator, Row};
        use seized_core::value::Value;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let pages = two_pages(&mut s, tmp.path());
        for (x, text) in [(40.0, "beta"), (80.0, "alpha"), (120.0, "gamma")] {
            let id = s
                .place_symbol(
                    pages[0],
                    seized_geom::Point::new(x, 200.0),
                    "IEC_Symbol",
                    1,
                    seized_core::symbol::VariantName::A,
                )
                .unwrap();
            s.project
                .as_mut()
                .unwrap()
                .session
                .commit(
                    "remark",
                    vec![seized_core::command::Change::set(
                        id,
                        "function_text",
                        Value::MlText(seized_core::value::MlText::single(
                            seized_core::value::Lang::new("en"),
                            text,
                        )),
                    )],
                )
                .unwrap();
        }
        let f = Filter {
            rows: vec![Row::Criterion(Criterion::new(
                "function_text",
                Operator::NotEqual,
                "gamma",
            ))],
        };
        s.parts_filter
            .schemes
            .create(
                "No gamma",
                "",
                seized_core::scheme::SchemeOrigin::User,
                f.to_values(),
            )
            .unwrap();
        let file = tmp.path().join("labels.txt");
        let run = |s: &mut AppState, extra: &[(&str, &str)]| -> Vec<String> {
            let mut c: ActionContext = [("DESTINATIONFILE", file.to_str().unwrap())]
                .iter()
                .chain(extra)
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            s.run_action(Some(Channel::CommandLine), "label", &mut c)
                .unwrap();
            std::fs::read_to_string(&file)
                .unwrap()
                .lines()
                .map(str::to_string)
                .collect()
        };
        let all = run(&mut s, &[]);
        assert_eq!(all.len(), 3);
        let filtered = run(&mut s, &[("FILTERSCHEME", "No gamma")]);
        assert_eq!(filtered, all[..2]);
        let sorted = run(&mut s, &[("SORTSCHEME", "function_text")]);
        assert_eq!(
            sorted,
            [all[1].clone(), all[0].clone(), all[2].clone()],
            "alpha, beta, gamma"
        );
    }

    #[test]
    fn parts_management_exports_each_kind_of_record() {
        // AUTO-033: the list exports beside EXPORTPARTS; EXPORT takes the records named.
        use seized_core::{drilling, part_data, part_structure, parts};
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_parts_database(&tmp.path().join("A")).unwrap();
        let db = s.parts.as_mut().unwrap();
        let root = db.root;
        let changes = [
            (parts::ADDRESS_CLASS, parts::SHORT_NAME_KEY, "ACME"),
            (parts::ADDRESS_CLASS, parts::SHORT_NAME_KEY, "Other"),
            (drilling::PATTERN_CLASS, drilling::NAME_KEY, "Rail"),
            (
                part_data::PATTERN_CLASS,
                part_data::PATTERN_NAME_KEY,
                "Relay",
            ),
            (
                part_structure::LIST_CLASS,
                part_structure::LIST_NAME_KEY,
                "Covers",
            ),
            (
                part_structure::PLACEMENT_CLASS,
                part_structure::PLACEMENT_NAME_KEY,
                "Ends",
            ),
        ]
        .map(|(class, key, name)| {
            let mut o = seized_core::object::Object::new(class);
            o.parent = Some(root);
            o.props
                .insert_raw(key, 0, seized_core::value::Value::Text(name.into()));
            seized_core::command::Change::Insert(o)
        });
        db.session.commit("records", changes.to_vec()).unwrap();
        let file = tmp.path().join("records.xml");
        let export = |s: &mut AppState, extra: &[(&str, &str)]| {
            let mut c: ActionContext = [("EXPORTFILE", file.to_str().unwrap())]
                .iter()
                .chain(extra)
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            s.run_action(Some(Channel::CommandLine), "partsmanagementapi", &mut c)
                .map(|()| std::fs::read_to_string(&file).unwrap())
        };
        for (ty, has) in [
            ("EXPORTMANUFACTURERS", "ACME"),
            ("EXPORTCONSTRUCTIONS", "Rail"),
            ("EXPORTCONNECTIONPATTERNS", "Relay"),
            ("EXPORTACCESSORYLISTS", "Covers"),
            ("EXPORTACCESSORYPLACEMENTS", "Ends"),
        ] {
            let xml = export(&mut s, &[("TYPE", ty)]).unwrap();
            for name in ["ACME", "Rail", "Relay", "Covers", "Ends"] {
                assert_eq!(xml.contains(name), name == has, "{ty}: {name} in {xml}");
            }
        }
        let xml = export(
            &mut s,
            &[
                ("TYPE", "EXPORT"),
                ("MANUFACTURER", "Other"),
                ("ACCESSORYLIST", "Covers"),
            ],
        )
        .unwrap();
        assert!(xml.contains("Other") && xml.contains("Covers") && !xml.contains("ACME"));
        assert!(
            export(&mut s, &[("TYPE", "EXPORT")]).is_err(),
            "names nothing"
        );
        assert!(export(&mut s, &[("TYPE", "EXPORTDREAMS")]).is_err());
    }

    #[test]
    fn a_folder_of_drawings_becomes_macros() {
        // AUTO-030: DXFDWGFILES writes a window macro per drawing, without a project.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let source = tmp.path().join("drawings");
        std::fs::create_dir_all(&source).unwrap();
        let dxf = "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0\n20\n0\n11\n10\n21\n10\n0\nENDSEC\n0\nEOF\n";
        std::fs::write(source.join("plate.dxf"), dxf).unwrap();
        std::fs::write(source.join("notes.txt"), "no drawing").unwrap();
        let out = tmp.path().join("macros");
        let mut c = ActionContext::from([
            ("TYPE", "DXFDWGFILES"),
            ("SOURCEPATH", source.to_str().unwrap()),
            ("DESTINATIONPATH", out.to_str().unwrap()),
        ]);
        s.run_action(Some(Channel::CommandLine), "import", &mut c)
            .unwrap();
        let written: Vec<_> = std::fs::read_dir(&out).unwrap().collect();
        assert_eq!(written.len(), 1);
        let mut c = ActionContext::from([("TYPE", "DXFDWGFILES")]);
        assert!(
            s.run_action(Some(Channel::CommandLine), "import", &mut c)
                .is_err()
        );
    }

    #[test]
    fn two_layers_change_in_one_call_and_the_table_travels() {
        // AUTO-022 acceptance: two layers set in one call change both; an exported table
        // imported into another project reproduces it.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        two_pages(&mut s, tmp.path());
        let names: Vec<String> = s
            .layers()
            .unwrap()
            .iter()
            .take(2)
            .map(|l| l.name.clone())
            .collect();
        let mut c = ActionContext::from([
            ("LAYER1", names[0].as_str()),
            ("VISIBLE1", "0"),
            ("COLORID1", "5"),
            ("LAYER2", names[1].as_str()),
            ("PRINTED2", "0"),
            ("TEXTHEIGHT2", "7"),
        ]);
        s.run_action(Some(Channel::CommandLine), "changelayer", &mut c)
            .unwrap();
        let layers = s.layers().unwrap();
        let (a, b) = (
            layers.by_name(&names[0]).unwrap(),
            layers.by_name(&names[1]).unwrap(),
        );
        assert!(!a.visible && a.print && a.color == 5);
        assert!(b.visible && !b.print && b.font_size == 7.0);
        let file = tmp.path().join("layers.toml");
        let mut c =
            ActionContext::from([("TYPE", "EXPORT"), ("EXPORTFILE", file.to_str().unwrap())]);
        s.run_action(Some(Channel::CommandLine), "GraphicalLayerTable", &mut c)
            .unwrap();
        let other = tmp.path().join("other");
        std::fs::create_dir_all(&other).unwrap();
        s.create_project(&other, "Q").unwrap();
        let mut c =
            ActionContext::from([("TYPE", "IMPORT"), ("IMPORTFILE", file.to_str().unwrap())]);
        s.run_action(Some(Channel::CommandLine), "GraphicalLayerTable", &mut c)
            .unwrap();
        let layers = s.layers().unwrap();
        assert!(!layers.by_name(&names[0]).unwrap().visible);
        assert_eq!(layers.by_name(&names[1]).unwrap().font_size, 7.0);
        let mut c = ActionContext::from([("LAYER", "nope")]);
        assert!(
            s.run_action(Some(Channel::CommandLine), "changelayer", &mut c)
                .is_err()
        );
    }

    #[test]
    fn parts_go_out_by_property_filter_and_come_back_updated_and_added() {
        // AUTO-033 acceptance: EXPORTPARTS with two property filter pairs exports only the
        // parts matching both; AUTO-032 acceptance: an import with MODE 2 updates the
        // matching parts and adds new ones.
        use seized_core::command::Change;
        use seized_core::parts;
        const TYPE_KEY: &str = "part.type_number";
        const ORDER_KEY: &str = "part.order_number";
        use seized_core::value::Value;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_parts_database(&tmp.path().join("A")).unwrap();
        for (number, manufacturer, supplier) in [
            ("P1", "ACME", "Dist"),
            ("P2", "ACME", "Other"),
            ("P3", "Nobody", "Dist"),
        ] {
            let db = s.parts.as_mut().unwrap();
            let (id, c) = parts::new_part(&db.session.doc, db.root, number, "").unwrap();
            db.session.commit("p", vec![c]).unwrap();
            let changes = vec![
                Change::set(id, TYPE_KEY, Value::Text(manufacturer.into())),
                Change::set(id, ORDER_KEY, Value::Text(supplier.into())),
            ];
            db.session.commit("props", changes).unwrap();
        }
        let file = tmp.path().join("acme");
        let mut c = ActionContext::from([
            ("TYPE", "EXPORTPARTS"),
            ("EXPORTFILE", file.to_str().unwrap()),
            ("PROPERTYID1", TYPE_KEY),
            ("PROPERTYVALUE1", "ACME"),
            ("PROPERTYID2", ORDER_KEY),
            ("PROPERTYVALUE2", "Dist"),
        ]);
        s.run_action(Some(Channel::CommandLine), "partsmanagementapi", &mut c)
            .unwrap();
        let xml = std::fs::read_to_string(file.with_extension("xml")).unwrap();
        assert!(
            xml.contains("P1") && !xml.contains("P2") && !xml.contains("P3"),
            "{xml}"
        );
        // REFERENCEDDATA also takes the manufacturer's address along (NEWS-027).
        let db = s.parts.as_mut().unwrap();
        let kind = parts::AddressKind::ManufacturerSupplier;
        let (_, c) =
            parts::new_address(&db.session.doc, db.root, kind, "ACME", "Acme Works").unwrap();
        db.session.commit("address", vec![c]).unwrap();
        let part = parts::find(&db.session.doc, "P1", "").unwrap().id;
        let maker = Change::set(part, parts::MANUFACTURER_KEY, Value::Text("ACME".into()));
        db.session.commit("maker", vec![maker]).unwrap();
        for (flag, named) in [("0", false), ("1", true)] {
            let mut c = ActionContext::from([
                ("TYPE", "EXPORTPARTS"),
                ("EXPORTFILE", file.to_str().unwrap()),
                ("PROPERTYID1", TYPE_KEY),
                ("PROPERTYVALUE1", "ACME"),
                ("REFERENCEDDATA", flag),
            ]);
            s.run_action(Some(Channel::CommandLine), "partsmanagementapi", &mut c)
                .unwrap();
            let xml = std::fs::read_to_string(file.with_extension("xml")).unwrap();
            assert_eq!(xml.contains("Acme Works"), named, "{xml}");
        }

        // MODE 2 into a database holding P1 with another manufacturer, without P2.
        let all = tmp.path().join("all.xml");
        s.export_parts(&[], false, false, &all, &[], &[]).unwrap();
        s.create_parts_database(&tmp.path().join("B")).unwrap();
        {
            let db = s.parts.as_mut().unwrap();
            let (id, c) = parts::new_part(&db.session.doc, db.root, "P1", "").unwrap();
            db.session.commit("p", vec![c]).unwrap();
            db.session
                .commit(
                    "m",
                    vec![Change::set(id, TYPE_KEY, Value::Text("Old".into()))],
                )
                .unwrap();
        }
        s.create_project(tmp.path(), "P").unwrap();
        let mut c = ActionContext::from([
            ("TYPE", "IMPORTTOSYSTEM"),
            ("IMPORTFILE", all.to_str().unwrap()),
            ("MODE", "2"),
        ]);
        s.run_action(Some(Channel::CommandLine), "partslist", &mut c)
            .unwrap();
        let doc = &s.parts.as_ref().unwrap().session.doc;
        assert_eq!(
            parts::find(doc, "P1", "").unwrap().text(TYPE_KEY),
            "ACME",
            "updated"
        );
        assert!(parts::find(doc, "P2", "").is_some(), "added");
        // The project's bill of materials, the extension appended.
        let bom = tmp.path().join("bom");
        let mut c =
            ActionContext::from([("TYPE", "EXPORT"), ("EXPORTFILE", bom.to_str().unwrap())]);
        s.run_action(Some(Channel::CommandLine), "partslist", &mut c)
            .unwrap();
        assert!(bom.with_extension("csv").is_file());
    }

    #[test]
    fn a_page_exports_as_a_bitmap_of_the_given_width() {
        // AUTO-027 acceptance: GRAPHICPAGE with FORMAT BMP, COLORDEPTH 24 and IMAGEWIDTH
        // 1024 gives one BMP 1024 pixels wide; AUTO-028: exportToGraphics takes the
        // scheme's format when FORMAT is not given.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let pages = two_pages(&mut s, tmp.path());
        let name = seized_core::page::PageRef(s.session().unwrap().doc.get(pages[0]).unwrap())
            .full_name(&s.page_structure);
        let out = tmp.path().join("img");
        let mut c = ActionContext::from([
            ("TYPE", "GRAPHICPAGE"),
            ("PAGENAME", name.as_str()),
            ("FORMAT", "BMP"),
            ("COLORDEPTH", "24"),
            ("IMAGEWIDTH", "1024"),
            ("DESTINATIONPATH", out.to_str().unwrap()),
        ]);
        s.run_action(Some(Channel::CommandLine), "export", &mut c)
            .unwrap();
        let files: Vec<_> = std::fs::read_dir(out.join("P"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        assert_eq!(files.len(), 1, "{files:?}");
        assert_eq!(
            files[0]
                .extension()
                .map(|e| e.to_string_lossy().into_owned()),
            Some("bmp".into()),
            "{files:?}"
        );
        assert_eq!(image::image_dimensions(&files[0]).unwrap().0, 1024);

        let gif = crate::image_export_ui::ImageScheme {
            format: seized_io::raster::Format::Gif,
            ..Default::default()
        };
        s.image_schemes
            .create(
                "Bitmap",
                "",
                seized_core::scheme::SchemeOrigin::User,
                gif.to_values(),
            )
            .unwrap();
        let out = tmp.path().join("scheme");
        let mut c = ActionContext::from([
            ("TYPE", "GRAPHICPROJECT"),
            ("EXPORTSCHEME", "Bitmap"),
            ("DESTINATIONPATH", out.to_str().unwrap()),
        ]);
        s.run_action(Some(Channel::CommandLine), "exportToGraphics", &mut c)
            .unwrap();
        let files: Vec<_> = std::fs::read_dir(out.join("P"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        assert_eq!(
            files.len(),
            2,
            "a folder named after the project, a file per page"
        );
        assert!(files.iter().all(|f| f.extension().unwrap() == "gif"));
    }
}
