//! Publishing to the web viewer from the desktop client (T9.14, ADR-0147; spec CLD-033,
//! CLD-074): the open project's pages drawn as SVG by the output drawing code, with their
//! texts for the search, sent as the next version of its viewer project; the project's archive
//! goes to data management with it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use seized_core::object::ObjectId;
use seized_core::translation::Display;
use seized_core::viewer::{
    DevicePlace, Form, FormDevice, FormModel, FormPage, Translation, ViewerProject,
};
use seized_io::svg;
use seized_store::macro_file;

use crate::cloud_ui::{Connection, WorkDir};
use crate::output_ui::OutputResources;
use crate::state::AppState;

/// Writes `form` into `file`, as the server takes it.
pub(crate) fn write_form(form: &Form, file: &Path) -> Result<(), String> {
    std::fs::write(file, serde_json::to_vec(form).map_err(|e| e.to_string())?)
        .map_err(|e| format!("{}: {e}", file.display()))
}

impl AppState {
    /// The viewer form of the open project (ADR-0147): every page as output draws it.
    pub fn viewer_form(&mut self) -> Result<Form, String> {
        let ids = self.export_pages(true, "")?;
        let shown = self.display_languages();
        let pages = self.form_pages(&ids, true, &shown)?;
        let codes = |d: &Display| d.languages.iter().map(|l| l.0.clone()).collect::<Vec<_>>();
        let languages = codes(&shown);
        // CLD-074: the project's other languages one by one, as far as they change a page.
        let mut others = vec![shown.source.0.clone()];
        others.extend(self.translation_languages());
        let mut translations: Vec<Translation> = Vec::new();
        for language in others {
            if languages == [language.clone()]
                || translations.iter().any(|t| t.language == language)
            {
                continue;
            }
            let lang = seized_core::value::Lang::new(&language);
            let display = Display {
                languages: vec![lang.clone()],
                variable: lang,
                ..shown.clone()
            };
            let pages: Vec<(usize, FormPage)> = self
                .form_pages(&ids, true, &display)?
                .into_iter()
                .enumerate()
                .filter(|(k, page)| pages.get(*k) != Some(page))
                .collect();
            if !pages.is_empty() {
                translations.push(Translation { language, pages });
            }
        }
        Ok(Form {
            project: self.project_name(),
            devices: self.form_devices(&ids)?,
            pages,
            models: self.viewer_models()?,
            languages,
            translations,
        })
    }

    /// The devices drawn on pages `ids` (CLD-073), by tag.
    fn form_devices(&mut self, ids: &[ObjectId]) -> Result<Vec<FormDevice>, String> {
        let prepared = self.prepare_output(ids, false)?;
        let c = self.completion();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut areas = HashMap::new();
        for (page, p) in prepared.iter().enumerate() {
            let top = p.frame.size_mm.1;
            for (id, lo, hi) in crate::output_ui::component_areas(doc, p) {
                let mm = |v: f64| (v * 100.0).round() / 100.0;
                let place = DevicePlace {
                    page,
                    x: mm(lo.x),
                    y: mm(top - hi.y),
                    width: mm(hi.x - lo.x),
                    height: mm(hi.y - lo.y),
                };
                areas.insert(id, place);
            }
        }
        Ok(seized_core::function::devices(doc, &c)
            .into_iter()
            .filter(|d| !d.tag.is_empty())
            .filter_map(|d| {
                let mut places: Vec<(bool, DevicePlace)> = d
                    .functions
                    .iter()
                    .filter_map(|id| Some((d.main != Some(*id), areas.remove(id)?)))
                    .collect();
                places.sort_by_key(|(other, p)| (*other, p.page));
                (!places.is_empty()).then(|| FormDevice {
                    name: d.tag,
                    places: places.into_iter().map(|(_, p)| p).collect(),
                })
            })
            .collect())
    }

    /// Pages `ids` drawn for a form in `languages`: whole with their plot frames, or without one and
    /// as large as what is on them.
    fn form_pages(
        &mut self,
        ids: &[ObjectId],
        frames: bool,
        languages: &Display,
    ) -> Result<Vec<FormPage>, String> {
        let scheme = crate::pdf_ui::PdfScheme::default();
        let prepared = self.prepare_output_in(ids, false, languages, &scheme)?;
        let project = self
            .project
            .as_ref()
            .ok_or("Open the project to publish first")?
            .path
            .clone();
        let vars = self.project_path_vars();
        let options = self.draw_options();
        let work = WorkDir::new()?;
        let mut res = OutputResources {
            fonts: &mut self.fonts,
            vars,
            project: &project,
            out_dir: work.path(),
            copy_linked: false,
            copied: HashMap::new(),
            progress: self.progress.clone(),
        };
        let mut writer = svg::Writer::new(&mut res)?;
        Ok(prepared
            .into_iter()
            .map(|mut p| {
                p.frame.hidden = !frames;
                let page = if frames {
                    writer.page(&p.page(), &options)
                } else {
                    writer.drawing(&p.page(), 5.0, &options)
                };
                FormPage {
                    name: p.full_name,
                    svg: page.svg,
                    texts: page.texts,
                }
            })
            .collect())
    }

    /// Macro files `files` as a form (CLD-042): every variant of a window or symbol macro is a
    /// page as large as its drawing, every variant of a 3D macro a model.
    pub fn macro_form(&mut self, files: &[PathBuf]) -> Result<Form, String> {
        use seized_core::macros::Kind;
        let work = WorkDir::new()?;
        self.create_project(work.path(), "Macros")?;
        let mut form = Form::default();
        for file in files {
            let name = file
                .file_stem()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let kind = Kind::of_path(file)
                .filter(|k| *k != Kind::Page)
                .ok_or_else(|| format!("{} is no window, symbol or 3D macro", file.display()))?;
            let variants = macro_file::variants(file)?;
            for v in &variants {
                let name = match v.description.trim() {
                    "" if variants.len() == 1 => name.clone(),
                    "" => format!("{name} {}", v.letter),
                    description => format!("{name} {}: {description}", v.letter),
                };
                if kind == Kind::Layout3d {
                    let objects = macro_file::load(file, v.letter)?.objects;
                    let mut models = HashMap::new();
                    for hash in seized_core::placement3d::models(&objects) {
                        models.insert(hash.clone(), Arc::new(macro_file::model(file, &hash)?));
                    }
                    let model = |o: &seized_core::object::Object| {
                        models
                            .get(o.text(seized_core::placement3d::MODEL_KEY))
                            .cloned()
                    };
                    let solids = seized_core::macro3d::solids(&name, &objects, &model)?;
                    form.models.push(FormModel {
                        gltf: seized_io::export3d::gltf(&name, &solids, false),
                        name,
                    });
                    continue;
                }
                let page = self.create_page_in(
                    &(form.pages.len() + 1).to_string(),
                    seized_core::PageType::SchematicMultiLine,
                    "",
                    &[],
                )?;
                let middle = seized_geom::pt(200.0, 150.0);
                self.unattended(|s| s.place_macro(file, v.letter, page, middle))?;
                let shown = self.display_languages();
                for page in self.form_pages(&[page], false, &shown)? {
                    form.pages.push(FormPage {
                        name: name.clone(),
                        ..page
                    });
                }
            }
        }
        let path = self.project.as_ref().map(|p| p.path.clone());
        if let Some(path) = path {
            self.close_path(&path);
        }
        Ok(form)
    }

    /// Writes [`AppState::viewer_form`] into `file`, as the server takes it.
    pub fn write_viewer_form(&mut self, file: &Path) -> Result<(), String> {
        write_form(&self.viewer_form()?, file)
    }

    /// Every layout space as glTF for the viewer's 3D area (CLD-082, ADR-0152), with the 3D
    /// export's meshes at its finest detail.
    fn viewer_models(&self) -> Result<Vec<FormModel>, String> {
        use seized_core::export3d as ex;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let models = |o: &seized_core::object::Object| self.view_model(o);
        Ok(seized_core::layout_space::layout_spaces(doc)
            .into_iter()
            .map(|space| {
                let name = space.text(seized_core::layout_space::NAME_KEY).to_string();
                let solids = ex::solids(doc, space.id, &models, 3);
                FormModel {
                    gltf: seized_io::export3d::gltf(&name, &solids, false),
                    name,
                }
            })
            .collect())
    }

    /// Publishes the open project to the web viewer (CLD-033, CLD-074): its archive uploaded
    /// into `folder` of data management and its form as the next version of its viewer
    /// project.
    pub fn publish_to_viewer(
        &mut self,
        c: &Connection,
        folder: &str,
    ) -> Result<ViewerProject, String> {
        let work = WorkDir::new()?;
        let file = work.path().join("form.json");
        self.write_viewer_form(&file)?;
        let item = self.cloud_upload_project(c, folder, false)?;
        let project = self.cloud_client(c)?.publish_viewer(&item.id, &file)?;
        self.status = format!(
            "{} {} {}",
            project.name,
            self.i18n.tr("published as version"),
            project.current().map_or(0, |v| v.number)
        );
        // CLD-078: a window showing it goes on to the new version, its markups seen again.
        if self
            .viewer_window
            .as_ref()
            .is_some_and(|w| w.item == item.id)
        {
            self.view_version(&project)?;
        }
        Ok(project)
    }
}

pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError, Param};
    const PARAMS: &[Param] = &[Param::optional(
        "Folder",
        "The data management folder the project's archive goes into, by name",
        "",
    )];
    r.register(
        ActionDef::new(
            "file.publish_viewer",
            "Publish to web viewer",
            "Publish the open project's pages to the web viewer; its archive goes to data management",
        )
        .params(PARAMS),
        |s: &mut AppState, ctx| {
            let c = crate::cloud_ui::load_connection(&s.config.root).ok_or_else(|| {
                ActionError::Failed("Connect to the data management server first".into())
            })?;
            let name = ctx.get("Folder").unwrap_or("").trim().to_string();
            let folders = s
                .cloud_client(&c)
                .and_then(|client| client.folders())
                .map_err(ActionError::Failed)?;
            let folder = folders
                .iter()
                .find(|f| name.is_empty() || f.name.eq_ignore_ascii_case(&name))
                .ok_or_else(|| ActionError::Failed(format!("There is no folder {name}")))?
                .id
                .clone();
            s.publish_to_viewer(&c, &folder)
                .map(drop)
                .map_err(ActionError::Failed)
        },
    );
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::cloud::Transport;

    #[test]
    fn the_open_project_is_published_with_its_pages_and_texts() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("server");
        let token = seized_server::init(&data, "Acme", "a@example.com", "Ada")
            .unwrap()
            .secret;
        let server: Arc<dyn Transport> = Arc::new(seized_server::InProcess::new(&data).unwrap());
        let conn = Connection {
            url: "https://cloud.example.com".into(),
            token,
        };
        let mut s = test_state(tmp.path());
        s.cloud_transport = Some(server.clone());
        let folder = s.cloud_new_folder(&conn, None, "Machines").unwrap().id;
        let projects = s.projects_dir.clone();
        s.create_project(&projects, "Plant").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let mut words = seized_core::value::MlText::single(s.lang.clone(), "-X1.2");
        words.set(seized_core::value::Lang::new("de_DE"), "-X1.2 Klemme");
        let (_, text) = seized_core::text::new_text(
            page,
            seized_geom::pt(50.0, 50.0),
            [(
                seized_core::text::CONTENT_KEY,
                seized_core::value::Value::MlText(words),
            )],
        );
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("text", vec![text])
            .unwrap();
        let form = s.viewer_form().unwrap();
        assert_eq!(form.project, "Plant");
        assert_eq!(form.pages.len(), 1);
        assert!(form.pages[0].svg.starts_with("<svg"));
        assert!(form.pages[0].texts.iter().any(|t| t == "-X1.2"));
        assert!(form.models.is_empty(), "no layout space, no 3D area");
        assert!(form.translations.is_empty(), "one language");
        // CLD-074: another language of the project brings the pages it changes.
        s.set_setting(
            seized_core::translation::LANGUAGES_SETTING,
            seized_core::value::Value::Text("de_DE".into()),
        )
        .unwrap();
        let form = s.viewer_form().unwrap();
        assert_eq!(form.translations.len(), 1, "{:?}", form.languages);
        assert_eq!(form.translations[0].language, "de_DE");
        let (at, german) = &form.translations[0].pages[0];
        assert_eq!(*at, 0);
        assert!(german.texts.iter().any(|t| t == "-X1.2 Klemme"));
        // CLD-042: a macro of the text is a page just as large as it.
        let file = tmp.path().join("macros").join("Label.sschwm");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        s.select_all_elements(page);
        s.ask_save_macro().unwrap();
        let Some(crate::state::Dialog::SaveMacro(mut d)) = s.dialog.take() else {
            panic!("the dialog of saving a macro");
        };
        d.dir = file.parent().unwrap().display().to_string();
        d.name = "Label".into();
        s.save_macro(&d, false).unwrap();
        let mut other = crate::actions::tests::test_state(&tmp.path().join("other"));
        let drawn = other.macro_form(std::slice::from_ref(&file)).unwrap();
        assert_eq!(drawn.pages.len(), 1);
        assert_eq!(drawn.pages[0].texts, ["-X1.2"]);
        let width = drawn.pages[0].svg.split("width=\"").nth(1).unwrap();
        let width: f64 = width.split("mm").next().unwrap().parse().unwrap();
        assert!((11.0..60.0).contains(&width), "{width} mm");
        // CLD-082: each layout space goes to the 3D area as glTF.
        s.new_layout_space().unwrap();
        let models = s.viewer_form().unwrap().models;
        assert_eq!(models.len(), 1);
        assert!(models[0].gltf.contains("\"version\": \"2.0\""));
        let published = s.publish_to_viewer(&conn, &folder).unwrap();
        crate::cloud_ui::save_connection(&s.config.root, &conn).unwrap();
        let mut c = seized_core::action::ActionContext::default();
        s.run_action(None, "view.web_viewer", &mut c).unwrap();
        assert_eq!(s.viewer_window.as_ref().unwrap().version, 1);
        assert_eq!(published.current().unwrap().number, 1);
        let client = s.cloud_client(&conn).unwrap();
        // CLD-072 AC through the published form: "x1" finds "X1.2".
        assert_eq!(
            client
                .viewer_search(&published.id, "x1", None)
                .unwrap()
                .len(),
            1
        );
        // CLD-074: publishing again adds a version, keeping the first.
        let again = s.publish_to_viewer(&conn, &folder).unwrap();
        assert_eq!(again.older().len(), 1);
        let shown = s.viewer_window.as_ref().unwrap();
        assert_eq!(shown.version, 2, "the window goes on with it");
    }
}
