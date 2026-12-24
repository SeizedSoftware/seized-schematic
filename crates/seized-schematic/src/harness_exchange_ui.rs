//! 3D model export and import in the desktop (T10.22, ADR-0161; spec HLIB-055, HPRJ-041,
//! HPRJ-042): a library part's 3D window and harness 3D documents written to STEP (in the
//! data exchange settings' protocol), glTF, STL, OBJ or VRML; such files read into a 3D window as groups and bodies, or into a document as an imported model under
//! Parts with its transparency slider.

use std::path::PathBuf;

use eframe::egui;
use seized_core::command::Change;
use seized_core::export3d::StepVersion;
use seized_core::harness_doc_exchange as hx;
use seized_core::harness_exchange_prefs as xp;
use seized_core::harness_window_exchange as hwx;
use seized_core::object::ObjectId;
use seized_core::value::Value;
use seized_io::mesh_formats;

use crate::harness_library_ui::Ask;
use crate::picker::FileKind;
use crate::state::AppState;

impl AppState {
    /// The STEP protocol of the data exchange settings (AP242 unless set otherwise).
    fn step_protocol(&self) -> StepVersion {
        StepVersion::from_label(&self.settings.text(hx::STEP_PROTOCOL_SETTING)).unwrap_or_default()
    }

    /// How model files are written, by the settings (HDOC-067).
    fn write_options(&self) -> mesh_formats::WriteOptions {
        mesh_formats::WriteOptions {
            step: self.step_protocol(),
            shared: self.settings.bool(xp::SHARED_SETTING),
        }
    }

    /// How model files are read, by the settings (HLIB-069).
    fn read_options(&self) -> mesh_formats::ReadOptions {
        let s = &self.settings;
        let aid = |on, size| xp::aid_size(s, on, size);
        mesh_formats::ReadOptions {
            detail: u8::try_from(s.int(xp::DETAIL_SETTING)).unwrap_or(3),
            split_bodies: s.bool(xp::SPLIT_BODIES_SETTING),
            surfaces: s.bool(xp::SURFACES_SETTING),
            coordinate_systems: aid(
                xp::COORDINATE_SYSTEMS_SETTING,
                xp::COORDINATE_SYSTEM_SIZE_SETTING,
            ),
            planes: aid(xp::PLANES_SETTING, xp::PLANE_SIZE_SETTING),
            vrml_unit: xp::vrml_unit(s),
            product: s.text(xp::PRODUCT_SETTING),
            solid: s.text(xp::SOLID_SETTING),
            surface: s.text(xp::SURFACE_SETTING),
        }
    }

    /// Where a model file is read from and the hash of what it holds now (HWS-040); none when
    /// it cannot be read.
    fn model_source(path: &std::path::Path) -> Option<(String, String)> {
        let path = std::path::absolute(path).ok()?;
        let bytes = std::fs::read(&path).ok()?;
        let hash = seized_store::models::hash_of(&bytes);
        Some((path.to_string_lossy().into_owned(), hash))
    }

    /// The hash of what the file at `path` holds now, for the tasks list.
    pub(crate) fn model_file_hash(path: &str) -> Option<String> {
        AppState::model_source(std::path::Path::new(path)).map(|s| s.1)
    }

    /// The file at `path` where imported models keep theirs (HDOC-067): its name and bytes.
    fn original_file(&self, path: &std::path::Path) -> Result<Option<(String, Vec<u8>)>, String> {
        if !self.settings.bool(xp::KEEP_ORIGINAL_SETTING) {
            return Ok(None);
        }
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        Ok(Some((name.into_owned(), bytes)))
    }

    /// Exports the open 3D window's bodies to `path` (HLIB-055).
    pub fn export_window3d(&mut self, path: &std::path::Path) -> Result<(), String> {
        let part = self
            .harness_w3d
            .as_ref()
            .map(|w| w.part)
            .ok_or("Open a 3D window")?;
        let doc = self.library_doc()?;
        let name = doc
            .get(part)
            .map(|o| seized_core::parts::Part(o).number().to_string())
            .unwrap_or_default();
        let solids = hwx::solids(doc, part);
        mesh_formats::write(path, &name, &solids, &self.write_options())
    }

    /// Imports a 3D model file into the open 3D window (HLIB-055): the file and its
    /// assemblies become groups, its parts bodies.
    pub fn import_window3d(&mut self, path: &std::path::Path) -> Result<ObjectId, String> {
        let part = self
            .harness_w3d
            .as_ref()
            .map(|w| w.part)
            .ok_or("Open a 3D window")?;
        let (node, missing) = mesh_formats::read(path, &self.read_options())?;
        let (id, mut cs) = hwx::import(part, &node)?;
        if let Some((name, bytes)) = self.original_file(path)? {
            cs.extend(hwx::keep_original(id, &name, &bytes));
        }
        if let Some((from, hash)) = AppState::model_source(path) {
            for (key, v) in [(hwx::SOURCE_PATH_KEY, from), (hwx::SOURCE_HASH_KEY, hash)] {
                cs.push(Change::set(id, key, Value::Text(v)));
            }
        }
        self.library_commit("Import 3D model", cs)?;
        if let Some(w) = &mut self.harness_w3d {
            w.selection = vec![id];
        }
        self.report_not_read(&missing);
        Ok(id)
    }

    /// Asks where to export the open 3D window to, and exports it.
    pub fn export_window3d_dialog(&mut self) -> Result<(), String> {
        let part = self.open_window3d_part().ok_or("Open a 3D window")?;
        let number = self
            .library_doc()?
            .get(part)
            .map(|o| seized_core::parts::Part(o).number().to_string())
            .unwrap_or_default();
        match self.model_target(&number, FileKind::Model3dExport, "step") {
            Some(f) => self.export_window3d(&f),
            None => Ok(()),
        }
    }

    /// Asks for 3D model files, several at once, and imports each (HLIB-055).
    pub fn import_window3d_dialog(&mut self) -> Result<(), String> {
        for f in self
            .picker
            .open_files(&self.projects_dir, FileKind::Model3d)
        {
            self.import_window3d(&f)?;
        }
        Ok(())
    }

    /// Asks where to save a file named after `name`, whose characters may not all be allowed
    /// in file names.
    pub(crate) fn model_target(&self, name: &str, kind: FileKind, ext: &str) -> Option<PathBuf> {
        let name: String = name
            .chars()
            .map(|c| if "\\/:*?\"<>|".contains(c) { '_' } else { c })
            .collect();
        let folder = match kind {
            FileKind::Html => self.harness_dir(seized_core::harness_prefs::HTML_DIR_SETTING),
            _ => self.projects_dir.clone(),
        };
        self.picker
            .save_file(&folder, &format!("{name}.{ext}"), kind)
    }

    /// Asks where to save harness document `document` in one of its formats, and saves it.
    fn export_document_dialog(&mut self, document: ObjectId, kind: FileKind) -> Result<(), String> {
        let name = self
            .project_doc()?
            .get(document)
            .map(|o| o.text(seized_core::harness_project::NAME_KEY).to_string())
            .unwrap_or_default();
        let ext = match kind {
            FileKind::Html => "html",
            FileKind::Image => "png",
            _ => "step",
        };
        let Some(f) = self.model_target(&name, kind, ext) else {
            return Ok(());
        };
        match kind {
            FileKind::Html => self.export_harness_html(document, &f),
            FileKind::Image => self.export_view_image(&f),
            _ => self.export_harness_document(document, &f),
        }
    }

    fn import_document_dialog(&mut self, document: ObjectId) -> Result<(), String> {
        for f in self
            .picker
            .open_files(&self.projects_dir, FileKind::Model3d)
        {
            self.import_harness_model(document, &f)?;
        }
        Ok(())
    }

    /// Exports harness 3D document `document`'s 3D-exportable parts to `path` (HPRJ-041).
    pub fn export_harness_document(
        &mut self,
        document: ObjectId,
        path: &std::path::Path,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("No project is open")?.doc;
        let name = doc
            .get(document)
            .map(|o| o.text(seized_core::harness_project::NAME_KEY).to_string())
            .unwrap_or_default();
        let solids = self.document_solids(document)?;
        mesh_formats::write(path, &name, &solids, &self.write_options())
    }

    /// What an export of harness document `document` holds: its exportable parts, and its
    /// paths as the settings ask (HDOC-067).
    fn document_solids(
        &self,
        document: ObjectId,
    ) -> Result<Vec<seized_core::export3d::Solid>, String> {
        let off = hx::not_exported(&self.settings.text(hx::NOT_EXPORTED_SETTING));
        let doc = &self.session().ok_or("No project is open")?.doc;
        let mut out = hx::solids(doc, document, &off, &|h| self.model_by_hash(h));
        let paths = self.settings.text(xp::PATHS_SETTING);
        if paths != xp::PATHS[2] {
            out.extend(hx::path_solids(doc, document, paths == xp::PATHS[0]));
        }
        Ok(out)
    }

    /// Whether the selected object of the open 3D window keeps the file it came from.
    pub fn window3d_original(&self) -> Option<(String, Vec<u8>)> {
        let [id] = self.harness_w3d.as_ref()?.selection[..] else {
            return None;
        };
        hwx::original(self.library_doc().ok()?.get(id)?)
    }

    /// Asks where to save the file imported model `id` of a document came from, and saves it
    /// unchanged (HDOC-067).
    fn save_document_original(&self, id: ObjectId) -> Result<(), String> {
        let o = self.project_doc()?.get(id).ok_or("The object is gone")?;
        let bytes =
            seized_store::models::load_original(&self.project_file()?, o.text(hx::ORIGINAL_KEY))?;
        self.save_original(o.text(hx::ORIGINAL_NAME_KEY), &bytes)
    }

    fn save_original(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        let Some(f) = self
            .picker
            .save_file(&self.projects_dir, name, FileKind::Model3d)
        else {
            return Ok(());
        };
        std::fs::write(&f, bytes).map_err(|e| format!("{}: {e}", f.display()))
    }

    /// Export to an HTML file (HPRJ-051): harness 3D document `document` as one offline page,
    /// its exportable parts with their properties and the viewer's renderer.
    pub fn export_harness_html(
        &mut self,
        document: ObjectId,
        path: &std::path::Path,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("No project is open")?.doc;
        let name = doc
            .get(document)
            .map(|o| o.text(seized_core::harness_project::NAME_KEY).to_string())
            .unwrap_or_default();
        let solids = self.document_solids(document)?;
        let gltf = seized_io::export3d::gltf(&name, &solids, false);
        let mut seen = std::collections::BTreeSet::new();
        let props: Vec<seized_io::html3d::Properties> = solids
            .iter()
            .filter_map(|s| s.item)
            .filter(|id| seen.insert(*id))
            .filter_map(|id| doc.get(id))
            .map(|o| {
                let hd = seized_core::harness_doc::item_type(o);
                seized_io::html3d::Properties {
                    name: o.text(seized_core::harness_doc::NAME_KEY).to_string(),
                    rows: vec![
                        (
                            "Part number".into(),
                            o.text(seized_core::harness_doc::PART_KEY).to_string(),
                        ),
                        (
                            "Variant".into(),
                            o.text(seized_core::harness_doc::VARIANT_KEY).to_string(),
                        ),
                        (
                            "Type".into(),
                            hd.map(|t| t.label().to_string()).unwrap_or_default(),
                        ),
                        (
                            "Wire harness".into(),
                            seized_core::harness_groups::harness_of(doc, o)
                                .and_then(|h| doc.get(h))
                                .map(|h| h.text(seized_core::harness_doc::NAME_KEY).to_string())
                                .unwrap_or_default(),
                        ),
                    ],
                }
            })
            .collect();
        let canvas = self.settings.text(xp::HTML_ENGINE_SETTING) == xp::HTML_ENGINES[1];
        let cube = serde_json::to_value(seized_core::markup::cube()).map_err(|e| e.to_string())?;
        std::fs::write(
            path,
            seized_io::html3d::page(&name, &gltf, &props, &cube, canvas),
        )
        .map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Export image (HPRJ-050): the 3D view as it is, its size, camera and background, as a
    /// PNG file.
    pub fn export_view_image(&self, path: &std::path::Path) -> Result<(), String> {
        let img = seized_io::raster3d::render(
            &self.view3d.scene.meshes,
            &self.view3d.scene.models,
            &self.view3d.camera,
            self.view3d.size_px,
            crate::viewport3d::background(&self.settings),
        );
        let bytes = seized_io::raster3d::png(&img)?;
        std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Imports a 3D model file into harness document `document` at the origin (HPRJ-042):
    /// its parts' meshes stored in the project's models (ADR-0120), the model listed under
    /// Parts.
    pub fn import_harness_model(
        &mut self,
        document: ObjectId,
        path: &std::path::Path,
    ) -> Result<ObjectId, String> {
        let (id, cs, missing) = self.read_harness_model(document, path)?;
        self.harness_project_commit("Import 3D model", cs)?;
        self.selection3d = vec![id];
        self.report_not_read(&missing);
        Ok(id)
    }

    /// Reads imported model `id` again from the file it came from (HWS-040): its parts are
    /// replaced, it stays where and as it is.
    pub fn update_harness_model(&mut self, id: ObjectId) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let doc = self.project_doc()?;
        let o = doc.get(id).ok_or("The model no longer exists")?;
        let path = PathBuf::from(o.text(hx::SOURCE_PATH_KEY));
        let mut changes: Vec<Change> = doc.children(id).map(|c| Change::Remove(c.id)).collect();
        let (_, new, missing) = self.read_harness_model(document, &path)?;
        for c in new {
            let Change::Insert(mut o) = c else { continue };
            if o.class == hx::IMPORTED_PART_CLASS {
                o.parent = Some(id);
                changes.push(Change::Insert(o));
                continue;
            }
            for key in [
                hx::ORIGINAL_NAME_KEY,
                hx::ORIGINAL_KEY,
                hx::SOURCE_PATH_KEY,
                hx::SOURCE_HASH_KEY,
            ] {
                if let Some(v) = o.get(key) {
                    changes.push(Change::set(id, key, v.clone()));
                }
            }
        }
        self.harness_project_commit_system("Update 3D model", changes)?;
        self.report_not_read(&missing);
        Ok(())
    }

    /// Model file `path` as an imported model of `document` at the origin, its meshes stored:
    /// its placement, the changes with that first, and what was not read.
    fn read_harness_model(
        &self,
        document: ObjectId,
        path: &std::path::Path,
    ) -> Result<(ObjectId, Vec<Change>, Vec<String>), String> {
        let (node, missing) = mesh_formats::read(path, &self.read_options())?;
        let project_file = self.project_file()?;
        let hashes = hx::part_models(&node)
            .iter()
            .map(|m| seized_store::models::store(&project_file, m))
            .collect::<Result<Vec<_>, _>>()?;
        let (id, mut cs) = hx::imported_model(document, &node, &hashes, [0.0; 3])?;
        let mut about = Vec::new();
        if let Some((name, bytes)) = self.original_file(path)? {
            let hash = seized_store::models::store_original(&project_file, &bytes)?;
            about.extend([(hx::ORIGINAL_NAME_KEY, name), (hx::ORIGINAL_KEY, hash)]);
        }
        if let Some((from, hash)) = AppState::model_source(path) {
            about.extend([(hx::SOURCE_PATH_KEY, from), (hx::SOURCE_HASH_KEY, hash)]);
        }
        if let Some(Change::Insert(o)) = cs.first_mut() {
            for (key, v) in about {
                o.props.insert_raw(key, 0, Value::Text(v));
            }
        }
        Ok((id, cs, missing))
    }

    /// Says what of an imported file is missing: the first kinds, each once.
    fn report_not_read(&mut self, missing: &[String]) {
        let mut kinds: Vec<&str> = Vec::new();
        for m in missing {
            if !kinds.contains(&m.as_str()) {
                kinds.push(m);
            }
        }
        if !kinds.is_empty() {
            let more = if kinds.len() > 3 { " …" } else { "" };
            kinds.truncate(3);
            self.status = self
                .i18n
                .tr("Not read from the file: {what}")
                .replace("{what}", &format!("{}{more}", kinds.join(", ")));
        }
    }

    /// Sets placement or imported part `id`'s transparency (HPRJ-042's slider).
    pub fn set_harness_transparency(&mut self, id: ObjectId, t: f64) -> Result<(), String> {
        self.harness_project_commit(
            "Transparency",
            vec![Change::set(
                id,
                hx::TRANSPARENCY_KEY,
                Value::Dec(t.clamp(0.0, 1.0)),
            )],
        )
    }
}

/// The 3D window's Export and Import commands, each with its file dialog.
pub fn window_exchange(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    selection: &[ObjectId],
    ask: &mut Option<Ask>,
) {
    egui::CollapsingHeader::new(i.tr("3D model")).show(ui, |ui| {
        ui.horizontal(|ui| {
            let export = ui
                .button(i.tr("Export …"))
                .on_hover_text(i.tr("STEP, IGES, 3MF, glTF, STL, OBJ or VRML"));
            if export.clicked() {
                *ask = Some(Box::new(|s: &mut AppState| s.export_window3d_dialog()));
            }
            let import = ui
                .button(i.tr("Import …"))
                .on_hover_text(i.tr("One or more files: STEP, IGES, IFC, 3MF, glTF, STL, OBJ, VRML, Collada, 3DS or DXF with 3D objects"));
            if import.clicked() {
                *ask = Some(Box::new(|s: &mut AppState| s.import_window3d_dialog()));
            }
        });
        let kept = selection
            .first()
            .and_then(|id| state.library_doc().ok()?.get(*id))
            .is_some_and(|o| !o.text(hwx::ORIGINAL_KEY).is_empty());
        if kept && ui.button(i.tr("Save original file…")).clicked() {
            *ask = Some(Box::new(|s: &mut AppState| match s.window3d_original() {
                Some((name, bytes)) => s.save_original(&name, &bytes),
                None => Err("Select one imported object".into()),
            }));
        }
        // HLIB-031: what the part's master data hold.
        ui.horizontal_wrapped(|ui| {
            if ui.button(i.tr("Import 3D macro")).clicked() {
                *ask = Some(Box::new(|s: &mut AppState| {
                    let part = s.open_window3d_part().ok_or("Open a 3D window")?;
                    s.import_harness_macro(part)
                }));
            }
            if ui.button(i.tr("Update connection point pattern")).clicked() {
                *ask = Some(Box::new(|s: &mut AppState| {
                    let part = s.open_window3d_part().ok_or("Open a 3D window")?;
                    s.update_harness_pattern(part)
                }));
            }
        });
    });
}

/// The 3D document panel's 3D model rows (HPRJ-041, HPRJ-042): export, import, and the
/// selected placement's 3D exportable flag, and an imported model's transparency, Allow
/// cutting and scale. Commands are queued in `asks`.
pub fn document_exchange(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    document: ObjectId,
    asks: &mut Vec<Ask>,
) {
    egui::CollapsingHeader::new(i.tr("3D model")).show(ui, |ui| {
        // HPRJ-050, HPRJ-051: also the view as a picture, the document as one HTML file.
        ui.horizontal_wrapped(|ui| {
            for (label, kind) in [
                ("Export …", FileKind::Model3dExport),
                ("Export image …", FileKind::Image),
                ("Export to HTML file …", FileKind::Html),
            ] {
                if ui.button(i.tr(label)).clicked() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.export_document_dialog(document, kind)
                    }));
                }
            }
            if ui.button(i.tr("Import …")).clicked() {
                asks.push(Box::new(move |s: &mut AppState| {
                    s.import_document_dialog(document)
                }));
            }
        });
    });
    let Some(id) = state.selection3d.first().copied() else {
        return;
    };
    let Some(o) = state
        .session()
        .and_then(|s| s.doc.get(id))
        .filter(|o| o.class == seized_core::harness_doc::PLACEMENT_CLASS)
    else {
        return;
    };
    let set = |key: &'static str, v: Value| -> Ask {
        Box::new(move |s: &mut AppState| {
            s.harness_project_commit("3D model", vec![Change::set(id, key, v)])
        })
    };
    let off = hx::not_exported(&state.settings.text(hx::NOT_EXPORTED_SETTING));
    let mut exportable = hx::exportable(o, &off);
    if ui
        .checkbox(&mut exportable, i.tr("3D exportable"))
        .changed()
    {
        asks.push(set(hx::EXPORTABLE_KEY, Value::Bool(exportable)));
    }
    if !hx::is_imported(o) {
        return;
    }
    if !o.text(hx::ORIGINAL_KEY).is_empty() && ui.button(i.tr("Save original file…")).clicked() {
        asks.push(Box::new(move |s: &mut AppState| {
            s.save_document_original(id)
        }));
    }
    let mut t = hx::transparency(o);
    ui.horizontal(|ui| {
        ui.label(i.tr("Transparency"));
        let r = ui.add(egui::Slider::new(&mut t, 0.0..=1.0));
        if r.drag_stopped() || (r.changed() && !r.dragged()) {
            asks.push(Box::new(move |s: &mut AppState| {
                s.set_harness_transparency(id, t)
            }));
        }
    });
    let mut cut = hx::allow_cutting(o);
    if ui.checkbox(&mut cut, i.tr("Allow cutting")).changed() {
        asks.push(set(hx::CUTTING_KEY, Value::Bool(cut)));
    }
    let mut sc = hx::scale(o);
    ui.horizontal(|ui| {
        ui.label(i.tr("Scale"));
        let r = ui.add(
            egui::DragValue::new(&mut sc)
                .range(0.001..=1000.0)
                .speed(0.01),
        );
        if r.drag_stopped() || (r.changed() && !r.dragged()) {
            asks.push(set(hx::SCALE_KEY, Value::Dec(sc)));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_library::ItemType;
    use seized_core::harness_part as hp;
    use seized_core::harness_project as hpj;
    use seized_geom::primitives::{Placement, Primitive};

    #[test]
    fn a_window_round_trips_through_step_ap242_and_a_document_imports_a_model() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let lib = s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        let data = hp::NewItem {
            number: "C-1".into(),
            category: "Connectors".into(),
            ..hp::NewItem::default()
        };
        let part = s.create_harness_item(ItemType::Connector, &data).unwrap();
        s.open_part_window3d(part).unwrap();
        for x in [0.0, 30.0] {
            s.add_window3d_primitive(
                &Primitive::Cuboid {
                    dx: 10.0,
                    dy: 10.0,
                    dz: 10.0,
                },
                &Placement {
                    t: seized_geom::view3d::v3(x, 0.0, 0.0),
                    ..Placement::default()
                },
                "Body",
            )
            .unwrap();
        }
        // T10.22 AC: a 3D window exported to STEP AP242 imports back with the same bodies.
        let step = tmp.path().join("c1.step");
        s.export_window3d(&step).unwrap();
        assert!(std::fs::read_to_string(&step).unwrap().contains("AP242"));
        s.import_window3d(&step).unwrap();
        let doc = s.library_doc().unwrap();
        let bodies = hwx::solids(doc, part);
        assert_eq!(bodies.len(), 4);
        assert!(s.import_window3d(&tmp.path().join("c1.sldprt")).is_err());
        // A document: the STEP file imports as a model under Parts, with the transparency.
        s.create_harness_project(
            &tmp.path().join("work"),
            "Car",
            &["A".to_string()],
            Some(&lib.display().to_string()),
            hpj::Flavour::Harness,
        )
        .unwrap();
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        let m = s.import_harness_model(ws, &step).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            seized_core::harness_doc::category(doc.get(m).unwrap()),
            seized_core::harness_doc::Category::Parts
        );
        assert_eq!(doc.children(m).count(), 2);
        s.set_harness_transparency(m, 0.5).unwrap();
        s.sync_harness_view(ws);
        let doc = &s.session().unwrap().doc;
        let drawn =
            hx::placement_bodies(doc, doc.get(m).unwrap(), [1.0; 4], &|h| s.model_by_hash(h));
        assert_eq!(drawn.len(), 2);
        assert!((drawn[0].mesh.color[3] - 0.5).abs() < 1e-6);
        // HDOC-067: with the setting on, a model keeps the file it came from.
        assert!(doc.get(m).unwrap().text(hx::ORIGINAL_KEY).is_empty());
        s.set_setting(xp::KEEP_ORIGINAL_SETTING, Value::Bool(true))
            .unwrap();
        let bytes = std::fs::read(&step).unwrap();
        let kept = s.import_harness_model(ws, &step).unwrap();
        let o = s.session().unwrap().doc.get(kept).unwrap();
        assert_eq!(o.text(hx::ORIGINAL_NAME_KEY), "c1.step");
        let project = s.project_file().unwrap();
        let hash = o.text(hx::ORIGINAL_KEY);
        assert_eq!(
            seized_store::models::load_original(&project, hash).unwrap(),
            bytes
        );
        let id = s.import_window3d(&step).unwrap();
        s.harness_w3d.as_mut().unwrap().selection = vec![id];
        assert_eq!(s.window3d_original(), Some(("c1.step".into(), bytes)));
        // T10.82: the view as a PNG of its size; the document as one HTML file with the
        // model's name in its properties (HPRJ-050, HPRJ-051).
        s.view3d.size_px = (64, 48);
        let png = tmp.path().join("view.png");
        s.export_view_image(&png).unwrap();
        let img = image::load_from_memory(&std::fs::read(&png).unwrap()).unwrap();
        assert_eq!((img.width(), img.height()), (64, 48));
        let html = tmp.path().join("ws.html");
        s.export_harness_html(ws, &html).unwrap();
        let text = std::fs::read_to_string(&html).unwrap();
        let name = s
            .session()
            .unwrap()
            .doc
            .get(m)
            .unwrap()
            .text(seized_core::harness_doc::NAME_KEY)
            .to_string();
        assert!(text.contains("const Model3d") && text.contains(&format!("\"{name}\"")));
        // The workspace exports its model again; turned non-exportable it has nothing.
        let out = tmp.path().join("ws.stl");
        s.export_harness_document(ws, &out).unwrap();
        let off = |id| Change::set(id, hx::EXPORTABLE_KEY, Value::Bool(false));
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("off", vec![off(m), off(kept)])
            .unwrap();
        assert!(s.export_harness_document(ws, &out).is_err());
    }
}
