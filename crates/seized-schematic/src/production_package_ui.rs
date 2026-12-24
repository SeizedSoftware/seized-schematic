//! The production-assistance package in the application (MFG-020): its dialog and the action
//! that writes it.

use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::action::{ActionError, ActionRegistry, Effect, Param};
use seized_core::export3d as ex;
use seized_core::object::ObjectId;
use seized_core::page::{self, PageRef, PageStructure};
use seized_core::production_package as pp;
use seized_core::props::class;

use crate::export3d_scheme_ui::Pending;
use crate::export3d_ui::{Written, with_extension, write_all};
use crate::state::AppState;

/// The production package dialog.
pub struct PackageDialog {
    /// The package's file name; the project's name to begin with.
    file: String,
    directory: String,
    whole_project: bool,
    asking: Option<Pending>,
    message: Option<Result<String, String>>,
}

impl AppState {
    /// The pages of a package: all of them, or those chosen in the navigator when there are
    /// any.
    fn package_pages(&self, whole_project: bool) -> Result<Vec<ObjectId>, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let chosen: Vec<ObjectId> = self
            .extra_selection
            .iter()
            .copied()
            .filter(|id| doc.get(*id).is_some_and(|o| o.class == class::PAGE))
            .collect();
        if whole_project || chosen.is_empty() {
            Ok(
                page::pages(doc, &PageStructure::from_settings(&self.settings)?)
                    .iter()
                    .map(PageRef::id)
                    .collect(),
            )
        } else {
            Ok(chosen)
        }
    }

    /// The archive of the production package (MFG-020) with the layout spaces `spaces` and
    /// the pages `pages`.
    pub fn production_package(
        &self,
        spaces: &[ObjectId],
        pages: &[ObjectId],
    ) -> Result<Vec<u8>, String> {
        let p = self.project.as_ref().ok_or("no project is open")?;
        let doc = &p.session.doc;
        let st = PageStructure::from_settings(&self.settings)?;
        let c = self.completion();
        let project = self.project_name();
        let now = self.env.now();
        let package = pp::package(doc, &project, spaces, pages, &st, now);
        let json = |v: serde_json::Result<Vec<u8>>| v.map_err(|e| e.to_string());
        let mut files: Vec<(&str, Vec<u8>)> = vec![
            ("package.json", json(serde_json::to_vec_pretty(&package))?),
            (
                "connections.json",
                json(serde_json::to_vec_pretty(&pp::connections(doc, &c, spaces)))?,
            ),
        ];
        let models = |o: &seized_core::object::Object| self.view_model(o);
        for (id, space) in spaces.iter().zip(&package.layout_spaces) {
            let items = pp::placements(doc, *id, &c);
            files.push((
                &space.placements_file,
                seized_io::aml::placements(&project, &space.name, &items, now).into_bytes(),
            ));
            let solids = ex::solids(doc, *id, &models, 3);
            files.push((
                &space.graphics_file,
                seized_io::export3d::gltf(&space.name, &solids, false).into_bytes(),
            ));
        }
        Ok(seized_io::list_file::zip(&files))
    }

    fn package_file(&self, d: &PackageDialog) -> Result<Written, String> {
        let name = d.file.trim();
        if name.is_empty() {
            return Err("The package needs a file name".into());
        }
        if d.directory.trim().is_empty() {
            return Err("Choose an output directory".into());
        }
        let spaces = self.export_spaces(d.whole_project)?;
        let pages = self.package_pages(d.whole_project)?;
        let archive = self.production_package(&spaces, &pages)?;
        let dir = self
            .project_path_vars()
            .expand_reference(d.directory.trim());
        Ok((Path::new(&dir).join(with_extension(name, "zip")), archive))
    }
}

/// The production package window (MFG-020).
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.package_dialog.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let mut run = false;
    egui::Window::new(i.tr("Production package"))
        .id(egui::Id::unique("production_package"))
        .open(&mut open)
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .show(ctx, |ui| {
            egui::Grid::new("production_package_fields")
                .num_columns(2)
                .show(ui, |ui| {
                    ui.label(i.tr("Source"));
                    ui.label(state.project_name());
                    ui.end_row();
                    let l = ui.label(i.tr("Package file"));
                    ui.text_edit_singleline(&mut d.file).labelled_by(l.id);
                    ui.end_row();
                    let l = ui.label(i.tr("Output directory"));
                    ui.horizontal(|ui| {
                        ui.text_edit_singleline(&mut d.directory).labelled_by(l.id);
                        if ui.button(i.tr("Browse…")).clicked() {
                            let start = state
                                .project_path_vars()
                                .expand_reference(d.directory.trim());
                            if let Some(dir) = state.picker.pick_folder(Path::new(&start)) {
                                d.directory = dir.display().to_string();
                            }
                        }
                    });
                    ui.end_row();
                    ui.label(i.tr("Layout spaces"));
                    let spaces = if d.whole_project {
                        i.tr("All").to_string()
                    } else {
                        state.export_source(false)
                    };
                    ui.label(spaces);
                    ui.end_row();
                    ui.label(i.tr("Pages"));
                    let pages = state.package_pages(d.whole_project);
                    ui.label(pages.map_or(0, |p| p.len()).to_string());
                    ui.end_row();
                });
            ui.checkbox(&mut d.whole_project, i.tr("Apply to entire project"))
                .on_hover_text(i.tr(
                    "Otherwise the layout spaces chosen in the navigator, and the chosen pages if there are any",
                ));
            run = ui.button(i.tr("Export")).clicked();
            match d.asking.as_ref().and_then(|p| p.ui(ui, &i)) {
                Some(true) => {
                    if let Some(p) = d.asking.take() {
                        d.message = Some(p.overwrite().map(|f| crate::thermal_ui::shown(&f)));
                    }
                }
                Some(false) => d.asking = None,
                None => {}
            }
            match &d.message {
                Some(Ok(m)) => {
                    ui.label(m);
                }
                Some(Err(e)) => {
                    ui.colored_label(egui::Color32::RED, i.tr(e));
                }
                None => {}
            }
        });
    if run {
        (d.asking, d.message) = (None, None);
        match state.package_file(&d).and_then(|f| Pending::write(vec![f])) {
            Ok(Ok(files)) => d.message = Some(Ok(crate::thermal_ui::shown(&files))),
            Ok(Err(pending)) => d.asking = Some(pending),
            Err(e) => d.message = Some(Err(e)),
        }
    }
    if open {
        state.package_dialog = Some(d);
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    use seized_core::action::ActionDef;
    r.register(
        ActionDef::new(
            "file.export_production_package",
            "Production package…",
            "Export layout spaces, pages and routed connections for an assembly guidance application",
        )
        .ui_only(),
        |s: &mut AppState, _| {
            s.package_dialog = Some(PackageDialog {
                file: s.project_name(),
                directory: "$(PROJECT)/Production".into(),
                whole_project: false,
                asking: None,
                message: None,
            });
            Ok(())
        },
    );
    const PACKAGE: &[Param] = &[
        Param::required("FILENAME", "The archive to write"),
        Param::optional(
            "INSTALLATIONSPACENAME",
            "The layout space; further ones as INSTALLATIONSPACENAME1, 2, … Empty exports all",
            "",
        ),
        Param::optional(
            "STRUCTURE",
            "The structure identifiers of the layout space",
            "",
        ),
    ];
    r.register(
        ActionDef::new(
            "ExportProductionPackage",
            "Export production package",
            "Write the archive for an assembly guidance application: layout spaces with their placements and 3D graphics, pages and routed connections",
        )
        .params(PACKAGE)
        .effect(Effect::External)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| {
            let file = PathBuf::from(c.get("FILENAME").unwrap_or_default());
            let spaces = s.installation_spaces(c)?;
            let n = spaces.len();
            s.package_pages(true)
                .and_then(|pages| s.production_package(&spaces, &pages))
                .and_then(|archive| write_all(vec![(file, archive)]))
                .map_err(ActionError::Failed)?;
            s.status = format!("{n} {}", s.i18n.tr("layout spaces exported"));
            Ok(())
        },
    );
    for id in ["file.export_production_package", "ExportProductionPackage"] {
        r.enabled_when(id, AppState::has_project);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The files of archive `bytes` by name.
    fn unpacked(bytes: &[u8]) -> std::collections::BTreeMap<String, String> {
        seized_io::list_file::unzip(bytes)
            .unwrap()
            .into_iter()
            .map(|(n, b)| (n, String::from_utf8(b).unwrap()))
            .collect()
    }

    #[test]
    fn a_package_holds_the_chosen_layout_space_alone_or_all() {
        // MFG-020 AC.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = crate::actions::tests::test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let first = s.new_layout_space().unwrap();
        s.new_layout_space().unwrap();
        s.create_page(
            "1",
            seized_core::page::PageType::SchematicMultiLine,
            "",
            "A1",
            "",
        )
        .unwrap();
        s.layout_space_selection = vec![first];
        s.package_dialog = Some(PackageDialog {
            file: "guide".into(),
            directory: tmp.path().display().to_string(),
            whole_project: false,
            asking: None,
            message: None,
        });
        let mut d = s.package_dialog.take().unwrap();
        let (path, one) = s.package_file(&d).unwrap();
        assert!(path.ends_with("guide.zip"), "{}", path.display());
        let files = unpacked(&one);
        assert_eq!(files.len(), 4, "{:?}", files.keys());
        let package: serde_json::Value = serde_json::from_str(&files["package.json"]).unwrap();
        let spaces = package["layout_spaces"].as_array().unwrap();
        assert_eq!(spaces.len(), 1);
        for f in ["placements_file", "graphics_file"] {
            assert!(files.contains_key(spaces[0][f].as_str().unwrap()), "{f}");
        }
        assert_eq!(package["pages"].as_array().unwrap().len(), 1);
        d.whole_project = true;
        assert_eq!(unpacked(&s.package_file(&d).unwrap().1).len(), 6);
        d.file.clear();
        assert!(s.package_file(&d).is_err());
    }
}
