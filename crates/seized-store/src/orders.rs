//! Order data of a project file or a project backup (T12.11, ADR-0213; spec BLD-029): the
//! project read with its own settings, so device tags show as in the project.

use std::path::{Path, PathBuf};

use seized_core::prod_order::OrderData;
use seized_core::prod_project;

use crate::ProjectDb;
use crate::project_file::{self, FixedEnv};

/// The order data of the project file `project`, read without opening it for editing.
pub fn of_project(project: &Path) -> Result<OrderData, String> {
    let path = project_file::db_path_of(project).map_err(|e| e.to_string())?;
    let db = ProjectDb::open(&path, true).map_err(|e| e.to_string())?;
    let doc = db.load().map_err(|e| e.to_string())?;
    let mut settings =
        seized_core::settings::Settings::new(seized_core::settings::SettingsRegistry::standard());
    crate::settings_store::load_project_layer(&mut settings, &db);
    let structure = seized_core::page::PageStructure::from_settings(&settings)?;
    let completion = seized_core::device_tag::Completion::new(structure.syntax, &settings);
    let name = project
        .file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok(prod_project::from_project(&doc, &completion, &name))
}

/// The order data of project backup `backup`, restored into the empty folder `scratch` and
/// read there (BLD-029: an order from a project archive), with the folder its 3D models are in.
pub fn of_backup(backup: &Path, scratch: &Path) -> Result<(OrderData, PathBuf), String> {
    let info = crate::backup::read_info(backup).map_err(|e| e.to_string())?;
    let env = FixedEnv {
        user: "orders".into(),
        host: "server".into(),
    };
    let p = crate::backup::restore(backup, scratch, &info.project, false, &env)
        .map_err(|e| e.to_string())?;
    let path = p.path.clone();
    drop(p);
    Ok((of_project(&path)?, crate::models::models_dir(&path)))
}
