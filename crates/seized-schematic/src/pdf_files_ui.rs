//! What a PDF export takes and which files it writes (spec PAGE-045, PAGE-046; ADR-0249):
//! pages, 3D models and pages with model views, in one file or in files named after pages,
//! layout spaces or their properties.

use std::path::{Path, PathBuf};

use eframe::egui;

use seized_core::block_format::{BlockFormat, Element};
use seized_core::object::{Object, ObjectId};
use seized_core::props::class;
use seized_core::{layout_space, model_view as mv};
use seized_io::{pdf, u3d};

use crate::i18n::I18n;
use crate::output_ui::{Prepared, file_name};
use crate::pdf_ui::{PdfDialog, PdfScheme};
use crate::state::AppState;

/// The bookmark the 3D models are under, named by the texts in the PDF (PAGE-047).
pub const MODELS_TERM: &str = "3D models";

/// What an export starts from (PAGE-045).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Source {
    #[default]
    Pages,
    /// The layout spaces chosen in the navigator, else the open one.
    LayoutSpaces,
}

/// How the files are named (PAGE-046).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FileNames {
    /// Everything in the PDF file the dialog names.
    #[default]
    One,
    /// A file per page, named after it.
    Pages,
    /// By a format of the properties of the page or the layout space; what gets the same
    /// name goes into one file.
    Properties,
}

/// The folders below the output directory (PAGE-046).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Folders {
    #[default]
    None,
    /// One per top structure identifier.
    PageTree,
    /// By a format of properties; its directory separators part folders.
    Properties,
}

impl FileNames {
    pub const ALL: [(FileNames, &str, &str); 3] = [
        (FileNames::One, "one", "One file"),
        (FileNames::Pages, "pages", "From page names"),
        (FileNames::Properties, "properties", "From properties"),
    ];
}

impl Folders {
    pub const ALL: [(Folders, &str, &str); 3] = [
        (Folders::None, "none", "None"),
        (Folders::PageTree, "page_tree", "From the page tree"),
        (Folders::Properties, "properties", "From properties"),
    ];
}

/// The key `v` is stored under.
pub fn code<T: Copy + PartialEq>(all: &[(T, &'static str, &str)], v: T) -> &'static str {
    all.iter().find(|(x, ..)| *x == v).map_or("", |(_, k, _)| k)
}

/// The value stored as `key`, the default for any other.
pub fn from_code<T: Copy + Default>(all: &[(T, &str, &str)], key: &str) -> T {
    all.iter()
        .find(|(_, k, _)| *k == key)
        .map_or(T::default(), |(x, ..)| *x)
}

/// The formats file and folder names are made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameFormat {
    PageFile,
    SpaceFile,
    PageFolder,
    SpaceFolder,
}

impl NameFormat {
    pub const ALL: [NameFormat; 4] = [
        NameFormat::PageFile,
        NameFormat::SpaceFile,
        NameFormat::PageFolder,
        NameFormat::SpaceFolder,
    ];

    /// Its key among a scheme's values.
    pub fn key(self) -> &'static str {
        match self {
            NameFormat::PageFile => "name_format.page",
            NameFormat::SpaceFile => "name_format.layout_space",
            NameFormat::PageFolder => "folder_format.page",
            NameFormat::SpaceFolder => "folder_format.layout_space",
        }
    }

    /// The class of the objects it formats.
    pub fn class(self) -> &'static str {
        match self {
            NameFormat::PageFile | NameFormat::PageFolder => class::PAGE,
            NameFormat::SpaceFile | NameFormat::SpaceFolder => layout_space::CLASS,
        }
    }

    fn label(self) -> &'static str {
        match self {
            NameFormat::PageFile => "File name of pages",
            NameFormat::SpaceFile => "File name of layout spaces",
            NameFormat::PageFolder => "Folder of pages",
            NameFormat::SpaceFolder => "Folder of layout spaces",
        }
    }
}

/// The path format `f` gives object `o`: its separators' slashes part folders, what
/// properties hold cannot.
fn path_of(ctx: &seized_core::derived::Context<'_>, f: &str, o: &Object) -> Vec<String> {
    const PART: char = '\u{1}';
    let Ok(mut f) = BlockFormat::from_text(f) else {
        return Vec::new();
    };
    for e in &mut f.elements {
        if let Element::Separator { text } = e {
            *text = text.replace(['\\', '/'], &PART.to_string());
        }
    }
    f.evaluate(ctx, o)
        .split(PART)
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(file_name)
        .collect()
}

/// What an export takes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Contents {
    pub pages: Vec<ObjectId>,
    /// The layout spaces whose models it takes.
    pub spaces: Vec<ObjectId>,
}

/// A file of an export: the positions of its pages and of its models.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Part {
    pub file: PathBuf,
    pub pages: Vec<usize>,
    pub models: Vec<usize>,
}

/// The part of `parts` written to `file`, a new one when there is none.
fn part_at(parts: &mut Vec<Part>, file: PathBuf) -> &mut Part {
    let k = parts
        .iter()
        .position(|p| p.file == file)
        .unwrap_or_else(|| {
            parts.push(Part {
                file,
                ..Part::default()
            });
            parts.len() - 1
        });
    &mut parts[k]
}

impl AppState {
    /// The pages with a view of each layout space, as (page, layout space).
    fn viewed_spaces(&self) -> Vec<(ObjectId, ObjectId)> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        mv::views(&s.doc)
            .into_iter()
            .filter_map(|v| Some((v.parent?, mv::Settings::of(v)?.space)))
            .collect()
    }

    /// The pages and models dialog `d` exports (PAGE-045). Pages bring the models their
    /// views show, layout spaces the pages with views of them; for the entire project it is
    /// all of them. PDF/A holds no models (PAGE-047).
    pub fn pdf_contents(&self, d: &PdfDialog) -> Result<Contents, String> {
        let views = self.viewed_spaces();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut out = match d.source {
            Source::Pages => {
                let pages = self.export_pages(d.entire_project, &d.values.page_filter)?;
                let shown = |space: ObjectId| {
                    d.entire_project
                        || views
                            .iter()
                            .any(|(page, of)| *of == space && pages.contains(page))
                };
                let spaces = layout_space::layout_spaces(doc)
                    .into_iter()
                    .map(|o| o.id)
                    .filter(|id| d.values.models && shown(*id))
                    .collect();
                Contents { pages, spaces }
            }
            Source::LayoutSpaces => {
                let spaces = self.export_spaces(d.entire_project)?;
                let mut pages = Vec::new();
                if d.values.view_pages {
                    pages = self.export_pages(true, &d.values.page_filter)?;
                    pages.retain(|p| {
                        views
                            .iter()
                            .any(|(page, of)| page == p && spaces.contains(of))
                    });
                }
                Contents { pages, spaces }
            }
        };
        if d.values.pdfa {
            out.spaces.clear();
        }
        Ok(out)
    }

    /// The files dialog `d` writes: `prepared` pages and the models of `spaces`. A model goes
    /// into the files of the pages with views of it, else into one of its own.
    pub(crate) fn pdf_parts(
        &self,
        d: &PdfDialog,
        prepared: &[Prepared],
        spaces: &[ObjectId],
    ) -> Result<Vec<Part>, String> {
        let file = PathBuf::from(d.file.trim());
        let s = &d.values;
        if s.file_names == FileNames::One {
            return Ok(vec![Part {
                file,
                pages: (0..prepared.len()).collect(),
                models: (0..spaces.len()).collect(),
            }]);
        }
        let ctx = self.derived().ok_or("no project is open")?;
        let out_dir = file.parent().unwrap_or(Path::new("."));
        let path = |o: Option<&Object>, name: &str, top: Option<&str>, of: [NameFormat; 2]| {
            let by = |f: NameFormat| o.map(|o| path_of(&ctx, s.format(f), o)).unwrap_or_default();
            let mut dir = out_dir.to_path_buf();
            match s.folders {
                Folders::None => {}
                Folders::PageTree => dir.extend(top.map(file_name)),
                Folders::Properties => dir.extend(by(of[1])),
            }
            let mut names = match s.file_names {
                FileNames::Properties => by(of[0]),
                _ => Vec::new(),
            };
            // A format that gives nothing leaves the plain name.
            let last = names.pop().unwrap_or_else(|| file_name(name));
            dir.extend(names);
            dir.join(format!("{last}.pdf"))
        };
        let views = self.viewed_spaces();
        let mut parts: Vec<Part> = Vec::new();
        for (k, p) in prepared.iter().enumerate() {
            let file = path(
                ctx.doc.get(p.id),
                p.full_name.trim_start_matches('/'),
                p.top.as_deref(),
                [NameFormat::PageFile, NameFormat::PageFolder],
            );
            let part = part_at(&mut parts, file);
            part.pages.push(k);
            if d.source == Source::Pages {
                let shown = views.iter().filter(|(page, _)| *page == p.id);
                for m in shown.filter_map(|(_, of)| spaces.iter().position(|x| x == of)) {
                    if !part.models.contains(&m) {
                        part.models.push(m);
                    }
                }
            }
        }
        for (m, id) in spaces.iter().enumerate() {
            if parts.iter().any(|p| p.models.contains(&m)) {
                continue;
            }
            let o = ctx.doc.get(*id);
            let name = o.map_or("", |o| o.text(layout_space::NAME_KEY));
            let file = path(
                o,
                name,
                None,
                [NameFormat::SpaceFile, NameFormat::SpaceFolder],
            );
            part_at(&mut parts, file).models.push(m);
        }
        Ok(parts)
    }

    /// The 3D model of layout space `space` as the 3D view shows it at first, under bookmark
    /// `root`; none while nothing in it has a shape.
    pub(crate) fn pdf_model(&mut self, space: ObjectId, root: &str) -> Option<pdf::Model> {
        let title = layout_space::label(self.session()?.doc.get(space)?);
        let bodies = self.in_own_view3d(space, |s| {
            let scene = s.view3d.scene.clone();
            // The models of the items come first, in the order the picker has them.
            let picker = s.view3d.picker.clone();
            let doc = &s.session()?.doc;
            let name = |k: usize| {
                let item = picker.bodies.get(k).and_then(|b| doc.get(b.id));
                item.map_or(String::new(), |o| seized_core::devices3d::label(doc, o))
            };
            let items = scene.models.iter().enumerate().map(|(k, m)| u3d::Body {
                name: name(k),
                shape: m.clone(),
            });
            // The axes before the scene's own meshes only help in the 3D view.
            let axes = s.view3d.axes().len();
            let aids = scene
                .meshes
                .iter()
                .skip(axes)
                .map(|m| u3d::Body::of_mesh(String::new(), m));
            Some(
                items
                    .chain(aids)
                    .filter(|b| !b.shape.model.corners.is_empty())
                    .collect::<Vec<_>>(),
            )
        })?;
        (!bodies.is_empty()).then(|| pdf::Model {
            bookmark: vec![root.to_string(), title.clone()],
            title,
            bodies,
            view: crate::viewport3d::home_view(&self.settings),
        })
    }

    /// What the dialog shows as its source: the project, or the layout spaces.
    fn pdf_source(&self, d: &PdfDialog) -> String {
        let doc = match (self.session(), d.source) {
            (Some(s), Source::LayoutSpaces) if !d.entire_project => &s.doc,
            _ => return self.project_name(),
        };
        let spaces = self.export_spaces(false).unwrap_or_default();
        let labels = spaces.iter().filter_map(|id| doc.get(*id));
        let labels: Vec<String> = labels.map(layout_space::label).collect();
        labels.join(", ")
    }
}

/// The row of what is exported (PAGE-045).
pub fn source_ui(state: &AppState, ui: &mut egui::Ui, i: &I18n, d: &PdfDialog) {
    let l = ui.label(i.tr("Source"));
    ui.label(state.pdf_source(d)).labelled_by(l.id);
    ui.end_row();
}

/// The check boxes for 3D models and for pages with views of them (PAGE-045).
pub fn models_ui(ui: &mut egui::Ui, i: &I18n, source: Source, s: &mut PdfScheme) {
    match source {
        Source::Pages => ui
            .add_enabled(
                !s.pdfa,
                egui::Checkbox::new(&mut s.models, i.tr("Output 3D models")),
            )
            .on_hover_text(i.tr(
                "The layout spaces shown by model views follow the pages, each on a page of its own",
            ))
            .on_disabled_hover_text(i.tr("PDF/A allows no 3D models")),
        Source::LayoutSpaces => ui
            .checkbox(&mut s.view_pages, i.tr("Output pages with model views"))
            .on_hover_text(i.tr("The pages with views of these layout spaces come first")),
    };
}

/// The files' names and folders (PAGE-046), with the formats of those made from properties.
pub fn files_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut PdfDialog) {
    let s = &mut d.values;
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Generate file names"));
        egui::ComboBox::from_id_salt("pdf_file_names")
            .selected_text(label(&FileNames::ALL, s.file_names, i))
            .show_ui(ui, |ui| {
                for (v, _, name) in FileNames::ALL {
                    ui.selectable_value(&mut s.file_names, v, i.tr(name));
                }
            })
            .response
            .labelled_by(l.id);
    });
    let several = s.file_names != FileNames::One;
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Generate subdirectories"));
        ui.add_enabled_ui(several, |ui| {
            egui::ComboBox::from_id_salt("pdf_folders")
                .selected_text(label(&Folders::ALL, s.folders, i))
                .show_ui(ui, |ui| {
                    for (v, _, name) in Folders::ALL {
                        ui.selectable_value(&mut s.folders, v, i.tr(name));
                    }
                })
                .response
                .labelled_by(l.id);
        });
    });
    let shown: Vec<NameFormat> = NameFormat::ALL
        .into_iter()
        .filter(|f| match f {
            NameFormat::PageFile | NameFormat::SpaceFile => s.file_names == FileNames::Properties,
            _ => several && s.folders == Folders::Properties,
        })
        .collect();
    let mut edit = None;
    egui::Grid::new("pdf_name_formats")
        .num_columns(3)
        .show(ui, |ui| {
            for f in shown {
                ui.label(i.tr(f.label()));
                let format = BlockFormat::from_text(s.format(f)).unwrap_or_default();
                ui.label(crate::format_editor::summary(&format, f.class(), i));
                let change = ui.button("…");
                change.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, true, i.tr(f.label()))
                });
                if change.clicked() {
                    edit = Some(crate::format_editor::Target::PdfNames {
                        which: f,
                        format: s.format(f).to_string(),
                    });
                }
                ui.end_row();
            }
        });
    if let Some(target) = edit {
        d.error = state.open_format_editor(target).err();
    }
}

fn label<T: Copy + PartialEq>(all: &[(T, &str, &'static str)], v: T, i: &I18n) -> String {
    let name = all.iter().find(|(x, ..)| *x == v).map_or("", |(_, _, n)| n);
    i.tr(name).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::{Checked, test_state};
    use seized_core::page::PageType;

    /// A project with layout spaces S1 and S2, a panel in each, and pages 1 with a view of S1
    /// and 2 without one.
    fn project(dir: &Path) -> (Checked, [ObjectId; 2], [ObjectId; 2]) {
        let mut s = test_state(dir);
        s.create_project(dir, "P").unwrap();
        let spaces = [1, 2].map(|k| {
            let id = s.new_layout_space().unwrap();
            let name = seized_core::value::Value::Text(format!("S{k}"));
            s.set_property(&[id], layout_space::NAME_KEY, 0, Some(name))
                .unwrap();
            s.place_free_panel(id, (600.0, 800.0, 3.0)).unwrap();
            id
        });
        let pages =
            ["1", "2"].map(|n| s.create_page(n, PageType::PanelLayout, "", "", "").unwrap());
        let frame = seized_geom::Rect {
            min: seized_geom::pt(20.0, 60.0),
            max: seized_geom::pt(200.0, 250.0),
        };
        s.insert_model_view(pages[0], frame, &mv::Settings::new(spaces[0]))
            .unwrap();
        crate::navigator::select_pages(&mut s, &pages);
        (s, spaces, pages)
    }

    /// The names of the files below `dir` with the number of drawing pages and models in each.
    fn files(dir: &Path) -> Vec<(String, usize, usize)> {
        let mut out = Vec::new();
        let mut open = vec![dir.to_path_buf()];
        while let Some(d) = open.pop() {
            for e in std::fs::read_dir(d).unwrap() {
                let path = e.unwrap().path();
                if path.is_dir() {
                    open.push(path);
                    continue;
                }
                let pdf = std::fs::read(&path).unwrap();
                let count = |n: &[u8]| pdf.windows(n.len()).filter(|w| *w == n).count();
                let name = path.strip_prefix(dir).unwrap().display().to_string();
                let models = count(b"/Subtype/U3D");
                // A model's page is written twice: the second time with the model over it.
                let pages = count(b"/MediaBox") - 2 * models;
                out.push((name.replace('\\', "/"), pages, models));
            }
        }
        out.sort();
        out
    }

    #[test]
    fn pages_bring_the_models_their_views_show() {
        // PAGE-045.
        let tmp = tempfile::tempdir().unwrap();
        let (s, [s1, s2], [p1, p2]) = project(tmp.path());
        let mut d = s.pdf_dialog();
        let of = |d: &PdfDialog| {
            let c = s.pdf_contents(d).unwrap();
            (c.pages, c.spaces)
        };
        assert_eq!(of(&d), (vec![p1, p2], vec![]), "pages only");
        d.values.models = true;
        assert_eq!(of(&d), (vec![p1, p2], vec![s1]));
        d.entire_project = true;
        assert_eq!(of(&d), (vec![p1, p2], vec![s1, s2]), "all models");
        d.values.pdfa = true;
        assert_eq!(of(&d), (vec![p1, p2], vec![]), "PAGE-047: none in PDF/A");
    }

    #[test]
    fn layout_spaces_bring_the_pages_that_show_them() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, [s1, s2], [p1, _]) = project(tmp.path());
        s.layout_space_selection = vec![s2];
        let mut d = s.pdf_dialog();
        d.source = Source::LayoutSpaces;
        d.values.view_pages = true;
        let of = |s: &AppState, d: &PdfDialog| {
            let c = s.pdf_contents(d).unwrap();
            (c.pages, c.spaces)
        };
        assert_eq!(of(&s, &d), (vec![], vec![s2]), "no page shows S2");
        s.layout_space_selection = vec![s1];
        assert_eq!(of(&s, &d), (vec![p1], vec![s1]));
        d.entire_project = true;
        assert_eq!(of(&s, &d), (vec![p1], vec![s1, s2]));
        let out = tmp.path().join("out");
        d.file = out.join("all.pdf").display().to_string();
        let (_, count) = s.export_pdf(&d).unwrap();
        assert_eq!(count, 3);
        assert_eq!(files(&out), [("all.pdf".to_string(), 1, 2)]);
    }

    #[test]
    fn a_model_holds_the_items_by_name_and_no_axes() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, [s1, _], _) = project(tmp.path());
        let m = s.pdf_model(s1, MODELS_TERM).unwrap();
        assert_eq!(m.bookmark, [MODELS_TERM, "S1"]);
        let names: Vec<&str> = m.bodies.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names.len(), 1, "{names:?}");
        assert!(names[0].contains("MP1"), "{names:?}");
    }

    #[test]
    fn files_and_folders_are_named_after_properties() {
        // PAGE-046.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, _, _) = project(tmp.path());
        let mut d = s.pdf_dialog();
        d.entire_project = true;
        d.values.models = true;
        d.values.file_names = FileNames::Pages;
        let out = tmp.path().join("names");
        d.file = out.join("x.pdf").display().to_string();
        s.export_pdf(&d).unwrap();
        let named = |rows: &[(&str, usize, usize)]| -> Vec<(String, usize, usize)> {
            rows.iter()
                .map(|(n, p, m)| (n.to_string(), *p, *m))
                .collect()
        };
        assert_eq!(
            files(&out),
            named(&[("1.pdf", 1, 1), ("2.pdf", 1, 0), ("S2.pdf", 0, 1)]),
            "a page with the model it shows, a model no page shows by itself"
        );
        // The pages into one file, the layout spaces into a folder of the project's name.
        d.values.file_names = FileNames::Properties;
        d.values.folders = Folders::Properties;
        let text = |t: &str| Element::Separator { text: t.into() };
        let format = |elements| {
            BlockFormat {
                elements,
                ..BlockFormat::default()
            }
            .to_text()
        };
        d.values
            .set_format(NameFormat::PageFile, format(vec![text("Pages")]));
        let mut space = BlockFormat::of_property(layout_space::NAME_KEY).elements;
        space.insert(0, text("Models\\Space "));
        d.values.set_format(NameFormat::SpaceFile, format(space));
        d.values
            .set_format(NameFormat::SpaceFolder, format(vec![text("3D/PDF")]));
        d.values = PdfScheme::from_values(&d.values.to_values());
        let out = tmp.path().join("properties");
        d.file = out.join("x.pdf").display().to_string();
        s.export_pdf(&d).unwrap();
        assert_eq!(
            files(&out),
            named(&[("3D/PDF/Models/Space S2.pdf", 0, 1), ("Pages.pdf", 2, 1)])
        );
    }
}
