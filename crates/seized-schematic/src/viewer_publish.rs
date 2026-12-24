//! Publishing to the web viewer from the desktop client (T9.14, ADR-0147; spec CLD-033,
//! CLD-074): the open project's pages drawn as SVG by the output drawing code, with their
//! texts for the search, sent as the next version of its viewer project; the project's archive
//! goes to data management with it.

use std::collections::HashMap;
use std::path::Path;

use seized_core::viewer::{Form, FormModel, FormPage, ViewerProject};
use seized_io::svg;

use crate::cloud_ui::{Connection, WorkDir};
use crate::output_ui::OutputResources;
use crate::state::AppState;

impl AppState {
    /// The viewer form of the open project (ADR-0147): every page as output draws it.
    pub fn viewer_form(&mut self) -> Result<Form, String> {
        let ids = self.export_pages(true, "")?;
        let prepared = self.prepare_output(&ids, false)?;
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
        let pages = prepared
            .iter()
            .map(|p| {
                let page = writer.page(&p.page(), &options);
                FormPage {
                    name: p.full_name.clone(),
                    svg: page.svg,
                    texts: page.texts,
                }
            })
            .collect();
        Ok(Form {
            project: self.project_name(),
            pages,
            models: self.viewer_models()?,
        })
    }

    /// Writes [`AppState::viewer_form`] into `file`, as the server takes it.
    pub fn write_viewer_form(&mut self, file: &Path) -> Result<(), String> {
        let form = self.viewer_form()?;
        std::fs::write(file, serde_json::to_vec(&form).map_err(|e| e.to_string())?)
            .map_err(|e| format!("{}: {e}", file.display()))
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
        let lang = s.lang.clone();
        let (_, text) = seized_core::text::new_text(
            page,
            seized_geom::pt(50.0, 50.0),
            [(
                seized_core::text::CONTENT_KEY,
                seized_core::value::Value::MlText(seized_core::value::MlText::single(
                    lang, "-X1.2",
                )),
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
        // CLD-082: each layout space goes to the 3D area as glTF.
        s.new_layout_space().unwrap();
        let models = s.viewer_form().unwrap().models;
        assert_eq!(models.len(), 1);
        assert!(models[0].gltf.contains("\"version\": \"2.0\""));
        let published = s.publish_to_viewer(&conn, &folder).unwrap();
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
    }
}
