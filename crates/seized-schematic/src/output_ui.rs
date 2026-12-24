//! What every export takes from the app (T2.23, T2.24; ADR-0015): pages prepared for
//! output (content without editing marks, frame, fonts, bookmarks), and fonts, images and
//! link targets for the writers.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui;
use seized_core::object::ObjectId;
use seized_core::page::{PageRef, PageType};
use seized_core::text::Link;
use seized_io::output::{self, DrawOptions, FontData, FontKey};
use seized_io::scene::{FrameView, PageContent};

use crate::state::AppState;

/// A page ready for output.
pub struct Prepared {
    pub content: PageContent,
    pub frame: FrameView,
    pub fonts: HashMap<ObjectId, FontKey>,
    pub bookmark: Vec<String>,
    pub document: Option<String>,
    /// Its full name (`=A1+K1/3`), for file names.
    pub full_name: String,
    /// Its top structure identifier with its sign (`=A1`), if it has one.
    pub top: Option<String>,
    pub id: ObjectId,
    /// Links to other pages (PAGE-043), filled for PDF export.
    pub jumps: Vec<output::Jump>,
}

impl Prepared {
    pub fn page(&self) -> output::Page<'_> {
        output::Page {
            content: &self.content,
            frame: self.frame.clone(),
            fonts: self.fonts.clone(),
            bookmark: self.bookmark.clone(),
            document: self.document.clone(),
            id: self.id,
            jumps: self.jumps.clone(),
            sheet: None,
        }
    }
}

/// Each component's area on page `p`: its symbol graphics, its texts left out.
pub(crate) fn component_areas(
    doc: &seized_core::object::Document,
    p: &Prepared,
) -> Vec<(ObjectId, seized_geom::Point, seized_geom::Point)> {
    use seized_geom::pt;
    let mut areas: Vec<(ObjectId, seized_geom::Point, seized_geom::Point)> = Vec::new();
    let mut at: HashMap<ObjectId, usize> = HashMap::new();
    for it in p.content.items.iter().filter(|it| it.text.is_none()) {
        if doc
            .get(it.id)
            .is_none_or(|o| o.class != seized_core::function::CLASS)
        {
            continue;
        }
        let b = it.shape.bounds();
        match at.get(&it.id) {
            Some(&k) => {
                let (_, lo, hi) = &mut areas[k];
                *lo = pt(lo.x.min(b.min.x), lo.y.min(b.min.y));
                *hi = pt(hi.x.max(b.max.x), hi.y.max(b.max.y));
            }
            None => {
                at.insert(it.id, areas.len());
                areas.push((it.id, b.min, b.max));
            }
        }
    }
    areas
}

impl AppState {
    /// Path variables of the open project: the program's, and its folder (`PROJECT`) and
    /// documents folder (`DOC`).
    pub fn project_path_vars(&self) -> seized_core::settings::PathVars {
        self.path_vars_of(self.project.as_ref().map(|p| p.path.as_path()))
    }

    /// The path variables with those of the project at `project`.
    pub(crate) fn path_vars_of(
        &self,
        project: Option<&std::path::Path>,
    ) -> seized_core::settings::PathVars {
        let mut v = seized_store::settings_store::program_path_vars(
            &self.config,
            &self.settings,
            self.env.as_ref(),
        );
        if let Some(path) = project {
            if let Some(dir) = path.parent() {
                v.set("PROJECT", dir.display().to_string());
            }
            v.set(
                "DOC",
                seized_store::documents::documents_dir(path)
                    .display()
                    .to_string(),
            );
        }
        v
    }

    /// How pages are drawn for output: the QR code encoding and the project's text box size.
    pub fn draw_options(&self) -> DrawOptions {
        let w = self.settings.dec("project.graphics.text_box_width");
        let h = self.settings.dec("project.graphics.text_box_height");
        DrawOptions {
            qr_shift_jis: self.qr_shift_jis(),
            text_box_mm: (w > 0.0 || h > 0.0).then_some((w, h)),
        }
    }

    /// The pages an export takes, in page order: all of the project or the selected ones, then
    /// those passing a scheme's page filter (PAGE-010, PAGE-046).
    pub fn export_pages(&self, entire: bool, filter: &str) -> Result<Vec<ObjectId>, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let chosen: std::collections::HashSet<ObjectId> = self.selection().into_iter().collect();
        let filter = if filter.trim().is_empty() {
            None
        } else {
            // PAGE-046: a scheme naming a filter that is gone stops the export.
            let s =
                self.page_filter.schemes.get(filter.trim()).ok_or_else(|| {
                    format!("the page filter '{}' no longer exists", filter.trim())
                })?;
            Some(seized_core::filter::Filter::from_values(&s.values)?)
        };
        Ok(seized_core::page::pages(doc, &self.page_structure)
            .into_iter()
            .filter(|p| entire || chosen.contains(&p.id()))
            // PRJ-076: the entire project is the user's working section.
            .filter(|p| !entire || self.in_section(p.id()))
            .filter(|p| filter.as_ref().is_none_or(|f| self.page_passes(f, p.0)))
            .map(|p| p.id())
            .collect())
    }

    /// The project's name (its file's).
    pub fn project_name(&self) -> String {
        self.project
            .as_ref()
            .and_then(|p| p.path.file_stem())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    /// Pages `ids` as output draws them: no invisible elements or empty-text placeholders
    /// (GED-049), texts in their slots' fonts (GED-053), bookmarks by structure identifier or
    /// by page type (PAGE-043, PAGE-047).
    pub fn prepare_output(
        &mut self,
        ids: &[ObjectId],
        outline_by_type: bool,
    ) -> Result<Vec<Prepared>, String> {
        let languages = self.display_languages();
        let scheme = crate::pdf_ui::PdfScheme::default();
        self.prepare_output_in(ids, outline_by_type, &languages, &scheme)
    }

    /// The display languages output in `list` (PAGE-045: a PDF scheme's output languages,
    /// comma-separated); when it is empty the project's PDF output languages (PAGE-050), and
    /// without those its display languages.
    pub fn output_languages(&self, list: &str) -> seized_core::translation::Display {
        // PAGE-050: the scheme's own list, else the project's alternative one.
        let mut langs = seized_core::translation::list(list);
        if langs.is_empty() {
            langs = seized_core::translation::list(
                &self
                    .settings
                    .text(seized_core::translation::PDF_LANGUAGES_SETTING),
            );
        }
        let mut d = self.display_languages();
        if !langs.is_empty() {
            d.languages = langs
                .into_iter()
                .take(seized_core::translation::MAX_DISPLAYED)
                .map(|l| seized_core::value::Lang::new(l.as_str()))
                .collect();
        }
        d
    }

    /// The dialog texts of the first output language where the program speaks it, else the
    /// dialog language's: what fixed terms of the output are named in.
    pub fn output_i18n(
        &self,
        languages: &seized_core::translation::Display,
    ) -> std::rc::Rc<crate::i18n::I18n> {
        languages
            .languages
            .first()
            .filter(|l| crate::i18n::I18n::is_available(&l.0))
            .map_or_else(
                || self.i18n.clone(),
                |l| std::rc::Rc::new(crate::i18n::I18n::new(&l.0)),
            )
    }

    /// [`AppState::prepare_output`] in `languages` (PAGE-045); the bookmarks' fixed terms are
    /// named by the PDF scheme's texts (PAGE-047), else in the first of the languages where
    /// the program speaks it, else in the dialog language.
    pub fn prepare_output_in(
        &mut self,
        ids: &[ObjectId],
        outline_by_type: bool,
        languages: &seized_core::translation::Display,
        pdf: &crate::pdf_ui::PdfScheme,
    ) -> Result<Vec<Prepared>, String> {
        let mut slot_cache: HashMap<i64, Option<String>> = HashMap::new();
        let project_root = self.project.as_ref().map(|p| p.root);
        let display = self.display_format();
        let index = self.page_index();
        let i18n = self.output_i18n(languages);
        let mut out = Vec::new();
        for id in ids {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let content = seized_io::scene::content_of(
                doc,
                *id,
                &seized_io::scene::SceneOptions {
                    settings: &self.settings,
                    languages,
                    project: project_root,
                    display: &display,
                    show_invisible: false,
                    hidden_color: None,
                    empty_text: None,
                    edit_background: false,
                },
            )
            .unwrap_or_default();
            let mut slots = Vec::new();
            for it in content.drawn() {
                if let Some(t) = &it.text {
                    slots.push((it.id, t.font, t.bold, t.italic));
                }
            }
            let mut fonts = HashMap::new();
            for (item, slot, bold, italic) in slots {
                let family = match slot_cache.get(&slot) {
                    Some(f) => f.clone(),
                    None => {
                        let f = self.slot_family(slot);
                        slot_cache.insert(slot, f.clone());
                        f
                    }
                };
                if let Some(family) = family {
                    fonts.insert(
                        item,
                        FontKey {
                            vertical: family.starts_with('@'),
                            family: Some(family),
                            bold,
                            italic,
                        },
                    );
                }
            }
            let doc = &self.session().ok_or("no project is open")?.doc;
            let p = PageRef(doc.get(*id).ok_or("a page is gone")?);
            let frame = seized_io::scene::frame_view(
                doc,
                &p,
                &self.page_structure,
                project_root,
                &display,
                index.as_ref().and_then(|ix| ix.sheet_number(*id)),
                &|c| i18n.tr(c).to_string(),
            );
            let full_name = p.full_name(&self.page_structure);
            let title = {
                let desc = p.description(&self.lang, &self.source_lang());
                if desc.is_empty() {
                    full_name.clone()
                } else {
                    format!("{full_name} {desc}")
                }
            };
            let levels: Vec<String> = self
                .page_structure
                .identifying
                .iter()
                .filter_map(|b| {
                    let v = p.0.text(b.key());
                    (!v.is_empty()).then(|| format!("{}{v}", self.page_structure.syntax.sign(*b)))
                })
                .collect();
            let bookmark = if outline_by_type {
                let term = p.page_type().label();
                let name = pdf
                    .text_of(term, &languages.languages)
                    .unwrap_or_else(|| i18n.tr(term).to_string());
                vec![name, title]
            } else {
                let mut b = levels.clone();
                b.push(title);
                b
            };
            let document = (p.page_type() == PageType::External)
                .then(|| {
                    p.0.text(seized_core::page::EXTERNAL_DOCUMENT_KEY)
                        .to_string()
                })
                .filter(|r| !r.is_empty());
            out.push(Prepared {
                content,
                frame,
                fonts,
                bookmark,
                document,
                full_name,
                top: levels.into_iter().next(),
                id: *id,
                jumps: Vec::new(),
            });
        }
        Ok(out)
    }

    /// The links between function placements on `prepared` pages (PAGE-043): each
    /// component's left third jumps to the next placement of its device, its middle (of an
    /// auxiliary function) to the main function, its right third to the previous placement;
    /// with `simplified` (PAGE-047) the whole component to its first cross-reference.
    ///
    /// The middle of a main function with a device page in `device_pages` (main function to
    /// the page's id, ADR-0102) jumps to that page instead (PAGE-043).
    pub fn add_jumps(
        &self,
        prepared: &mut [Prepared],
        simplified: bool,
        device_pages: &HashMap<ObjectId, ObjectId>,
    ) {
        use seized_core::xref;
        use seized_geom::{Point, pt};
        let (Some(s), Some(index)) = (self.session(), self.page_index()) else {
            return;
        };
        let doc = &s.doc;
        let c = self.completion();
        let x = xref::Settings::from_settings(&self.settings);
        let st = &self.page_structure;
        let target = |id: ObjectId| -> Option<(ObjectId, Point)> {
            let o = doc.get(id)?;
            Some((o.parent?, seized_core::boxes::anchor(o)?))
        };
        let page_areas: Vec<Vec<(ObjectId, Point, Point)>> =
            prepared.iter().map(|p| component_areas(doc, p)).collect();
        // The red frame around a target (PAGE-043): its area, or a small square around its
        // anchor when it draws nothing.
        let frame = |id: ObjectId, at: Point| -> (Point, Point) {
            page_areas
                .iter()
                .flatten()
                .find(|(x, _, _)| *x == id)
                .map(|(_, lo, hi)| (*lo, *hi))
                .unwrap_or((pt(at.x - 5.0, at.y - 5.0), pt(at.x + 5.0, at.y + 5.0)))
        };
        // PAGE-043: a report entry jumps to what it was read from; an entry read from a
        // page (a table of contents) to that page's top.
        let entry_target = |text: &seized_core::object::Object| -> Option<(ObjectId, Point)> {
            let source = seized_core::report::source_of(doc, text)?;
            if source.class == seized_core::props::class::PAGE {
                let (_, h) = seized_core::page::PageRef(source).sheet_mm(doc);
                return Some((source.id, pt(0.0, h)));
            }
            target(source.id)
        };
        for p in prepared.iter_mut() {
            let entries: Vec<(Point, Point, ObjectId, Point, ObjectId)> = p
                .content
                .items
                .iter()
                .filter_map(|it| {
                    let look = it.text.as_ref()?;
                    let o = doc.get(it.id)?;
                    let (page, at) = entry_target(o)?;
                    let b = look.bounds();
                    let source = seized_core::report::source_of(doc, o)?.id;
                    Some((b.min, b.max, page, at, source))
                })
                .collect();
            for (lo, hi, page, at, source) in entries {
                p.jumps.push(output::Jump {
                    area: (lo, hi),
                    page,
                    at,
                    frame: frame(source, at),
                });
            }
        }
        // EDT-012: an embedded contact image's references lead to their contacts.
        for p in prepared.iter_mut() {
            let refs: Vec<(Point, Point, ObjectId)> = p
                .content
                .items
                .iter()
                .filter_map(|it| {
                    let b = it.text.as_ref()?.bounds();
                    Some((b.min, b.max, it.jump?))
                })
                .collect();
            for (lo, hi, to) in refs {
                if let Some((page, at)) = target(to) {
                    p.jumps.push(output::Jump {
                        area: (lo, hi),
                        page,
                        at,
                        frame: frame(to, at),
                    });
                }
            }
        }
        for (p, areas) in prepared.iter_mut().zip(&page_areas) {
            for &(id, lo, hi) in areas {
                let Some(o) = doc.get(id) else { continue };
                let j = xref::jumps(doc, o, &c, &x, st, index.order(), simplified);
                let third = (hi.x - lo.x) / 3.0;
                let mut parts = if simplified {
                    vec![((lo, hi), j.main)]
                } else {
                    vec![
                        ((lo, pt(lo.x + third, hi.y)), j.next),
                        ((pt(lo.x + third, lo.y), pt(hi.x - third, hi.y)), j.main),
                        ((pt(hi.x - third, lo.y), hi), j.previous),
                    ]
                };
                if let Some(dp) = device_pages.get(&id) {
                    let (w, h) = seized_io::device_page::SHEET;
                    let middle = if simplified { 0 } else { 1 };
                    let (area, _) = parts.remove(middle);
                    p.jumps.push(output::Jump {
                        area,
                        page: *dp,
                        at: pt(0.0, h),
                        frame: (pt(0.0, 0.0), pt(w, h)),
                    });
                }
                for (area, to) in parts {
                    if let Some(to) = to
                        && let Some((page, at)) = target(to)
                    {
                        p.jumps.push(output::Jump {
                            area,
                            page,
                            at,
                            frame: frame(to, at),
                        });
                    }
                }
            }
        }
    }
}

/// `name` as a file or folder name: characters file systems refuse become "_".
pub fn file_name(name: &str) -> String {
    let n: String = name
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let n = n.trim().trim_end_matches('.').to_string();
    if n.is_empty() { "_".into() } else { n }
}

/// Writes `files`, their folders made where missing; the paths written.
pub(crate) fn write_files(files: Vec<(PathBuf, Vec<u8>)>) -> Result<Vec<PathBuf>, String> {
    files
        .into_iter()
        .map(|(path, bytes)| {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
            std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
            Ok(path)
        })
        .collect()
}

/// What the PDF writer needs from the app.
pub struct OutputResources<'a> {
    pub fonts: &'a mut crate::fonts::FontLibrary,
    pub project: &'a Path,
    /// What references written with path variables resolve to.
    pub vars: seized_core::settings::PathVars,
    pub out_dir: &'a Path,
    pub copy_linked: bool,
    /// Documents already copied next to the PDF: reference and the copy's name.
    pub copied: HashMap<String, String>,
    /// Told of each page drawn (MCP-012).
    pub progress: crate::mcp_progress::Progress,
}

fn font_data(f: &egui::FontData) -> FontData {
    FontData {
        data: Arc::new((*f.font).as_ref().to_vec()),
        index: f.index,
        italic_face: false,
    }
}

impl output::Resources for OutputResources<'_> {
    fn drawn(&mut self, page: &output::Page<'_>) -> Result<(), String> {
        self.progress
            .step(page.bookmark.last().map_or("", String::as_str))
    }

    fn builtin(&mut self) -> Vec<FontData> {
        // egui's own: what the editor draws the built-in font with.
        let defs = egui::FontDefinitions::default();
        defs.families
            .get(&egui::FontFamily::Proportional)
            .into_iter()
            .flatten()
            .filter_map(|name| defs.font_data.get(name))
            .map(|f| font_data(f))
            .collect()
    }

    fn font(&mut self, family: &str, bold: bool, italic: bool) -> Option<FontData> {
        let (data, italic_face) = self.fonts.load(family, bold, italic)?;
        Some(FontData {
            italic_face,
            ..font_data(&data)
        })
    }

    fn image(&mut self, file: &str) -> Option<(Vec<u8>, u32, u32)> {
        let path = seized_store::images::resolve(self.project, file, &self.vars);
        let img = image::open(path).ok()?.to_rgba8();
        let (w, h) = img.dimensions();
        Some((img.into_raw(), w, h))
    }

    fn link(&mut self, target: &str) -> Option<String> {
        Some(match Link::of(target) {
            Link::Web(url) => url,
            Link::Mail(addr) => format!("mailto:{addr}"),
            Link::File(f) => {
                // PAGE-047: documents from outside the project go next to the PDF when asked,
                // and are linked by name there.
                if self.copy_linked && !seized_store::documents::is_stored(&f) {
                    if let Some(name) = self.copied.get(&f) {
                        return Some(name.clone());
                    }
                    let source = PathBuf::from(self.vars.expand_reference(&f));
                    let name = source.file_name()?.to_string_lossy().into_owned();
                    std::fs::copy(&source, self.out_dir.join(&name)).ok()?;
                    self.copied.insert(f, name.clone());
                    return Some(name);
                }
                crate::state::file_url(&seized_store::documents::resolve(
                    self.project,
                    &f,
                    &self.vars,
                ))
            }
        })
    }
}
