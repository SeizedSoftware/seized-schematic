//! Macros from DXF/DWG (T6.38; spec MAC-016): drawings converted into window macros, one
//! `<name>` macro per file through a DXF/DWG import scheme, labelled with the format they
//! came from.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::layers::{self, Layers};
use seized_core::macros::{Kind, Variant};
use seized_core::object::{Document, ObjectId};
use seized_geom::Point;
use seized_store::macro_file::{self, NewVariant};

use crate::dxf_import_ui::{objects, read_drawing};
use crate::dxf_ui::{CONVERTER_SETTING, DxfScheme};
use crate::i18n::I18n;
use crate::state::{AppState, Dialog};

/// The Macros from DXF/DWG dialog (MAC-016).
#[derive(Debug, Clone, PartialEq)]
pub struct DxfMacroDialog {
    pub files: Vec<PathBuf>,
    /// The DXF/DWG import scheme.
    pub scheme: String,
    /// Where the macros go.
    pub dir: String,
    /// Existing macros of the same names are replaced.
    pub overwrite: bool,
    pub error: Option<String>,
}

/// The format a drawing file is in, as the macro is labelled: `DWG` or `DXF`.
fn format_of(file: &Path) -> &'static str {
    if file
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("dwg"))
    {
        "DWG"
    } else {
        "DXF"
    }
}

impl AppState {
    /// Asks for drawings, then the dialog (MAC-016).
    pub fn ask_dxf_macros(&mut self) -> Result<(), String> {
        let files = self
            .picker
            .open_files(&self.projects_dir, crate::picker::FileKind::Cad);
        if files.is_empty() {
            return Ok(());
        }
        self.dialog = Some(Dialog::DxfMacros(DxfMacroDialog {
            files,
            scheme: seized_core::scheme::DEFAULT_SCHEME.to_string(),
            dir: self.macros_dir.display().to_string(),
            overwrite: false,
            error: None,
        }));
        Ok(())
    }

    /// Converts each of `files` into window macro `<file name>` in `dir` through DXF/DWG
    /// import scheme `scheme` (MAC-016): the drawing 1:1, its lower left at the handle,
    /// its CAD layers mapped as the scheme says onto the standard layers (the graphics
    /// layer for the others, since a macro brings no layers of its own). Returns the
    /// macro files.
    pub fn dxf_macros(
        &mut self,
        files: &[PathBuf],
        scheme: &str,
        dir: &Path,
        overwrite: bool,
    ) -> Result<Vec<PathBuf>, String> {
        let values = self
            .dxf_schemes
            .get(scheme)
            .map(|s| DxfScheme::from_values(&s.values))
            .ok_or_else(|| format!("{}: {scheme}", self.i18n.tr("No such scheme")))?;
        let converter = self.settings.text(CONVERTER_SETTING);
        let standard = Layers::of(&Document::new());
        let mut out = Vec::new();
        for file in files {
            let imported = read_drawing(file, &converter, &self.i18n)?;
            let name = file
                .file_stem()
                .map(|n| n.to_string_lossy().into_owned())
                .filter(|n| !n.trim().is_empty())
                .ok_or_else(|| format!("{}: no file name", file.display()))?;
            let (lo, _) = imported.bounds().ok_or_else(|| {
                format!(
                    "{}: {}",
                    file.display(),
                    self.i18n.tr("the drawing is empty")
                )
            })?;
            let hidden: BTreeSet<&str> = imported
                .layers
                .iter()
                .filter(|l| !l.on)
                .map(|l| l.name.as_str())
                .collect();
            let elements: Vec<_> = imported
                .transformed((1.0, 1.0), Point::new(-lo.x, -lo.y))
                .into_iter()
                .filter(|e| !(values.import.ignore_hidden && hidden.contains(e.layer.as_str())))
                .collect();
            let ids: BTreeMap<String, i64> = elements
                .iter()
                .map(|e| {
                    let internal = values.maps.internal_layer(&e.layer).unwrap_or(&e.layer);
                    let id = standard
                        .by_name(internal)
                        .map_or(layers::GRAPHICS, |l| l.id);
                    (e.layer.clone(), id)
                })
                .collect();
            // On a stand-in page: the variant becomes their parent when stored.
            let stored = objects(ObjectId::new(), &elements, &ids, &values.maps);
            let mut variant = Variant::new('A');
            variant.representation = None;
            variant.source_format = format_of(file).to_string();
            variant.source_project = file.display().to_string();
            variant.description = name.clone();
            let path = macro_file::path_of(dir, &name, Kind::Window);
            if overwrite && path.exists() {
                std::fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            }
            macro_file::save(
                &path,
                NewVariant {
                    name: &name,
                    kind: Kind::Window,
                    variant: &variant,
                    elements: stored,
                    dts: &Default::default(),
                    page: None,
                    preview: None,
                },
                false,
            )
            .map_err(|e| format!("{}: {e}", path.display()))?;
            out.push(path);
        }
        // DEV-013: new macros join the collection at once.
        self.macro_collection = None;
        self.status = format!("{} {}", out.len(), self.i18n.tr("macro(s) created"));
        Ok(out)
    }
}

/// The dialog; true when it closes.
pub fn dxf_macro_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut DxfMacroDialog,
) -> bool {
    ui.label(format!("{} {}", d.files.len(), i.tr("drawing(s)")));
    egui::ScrollArea::vertical()
        .max_height(120.0)
        .show(ui, |ui| {
            for f in &d.files {
                ui.weak(f.display().to_string());
            }
        });
    egui::Grid::new("dxf_macros").num_columns(2).show(ui, |ui| {
        let l = ui.label(i.tr("Import scheme"));
        egui::ComboBox::from_id_salt("dxf_macros_scheme")
            .selected_text(d.scheme.as_str())
            .show_ui(ui, |ui| {
                for n in state.dxf_schemes.names() {
                    ui.selectable_value(&mut d.scheme, n.to_string(), n);
                }
            })
            .response
            .labelled_by(l.id);
        ui.end_row();
        let l = ui.label(i.tr("Target directory"));
        ui.horizontal(|ui| {
            ui.text_edit_singleline(&mut d.dir).labelled_by(l.id);
            if ui.button(i.tr("Browse…")).clicked()
                && let Some(f) = state.picker.pick_folder(Path::new(d.dir.trim()))
            {
                d.dir = f.display().to_string();
            }
        });
        ui.end_row();
    });
    ui.checkbox(&mut d.overwrite, i.tr("Overwrite existing macros"));
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            let dir = PathBuf::from(d.dir.trim());
            match state.dxf_macros(&d.files.clone(), &d.scheme.clone(), &dir, d.overwrite) {
                Ok(_) => true,
                Err(e) => {
                    d.error = Some(e);
                    false
                }
            }
        }
        Some(false) => true,
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    /// A DXF with one line from (10,20) to (60,70) on layer "Outline".
    const PART_DXF: &str = "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\nOutline\n10\n10\n20\n20\n11\n60\n21\n70\n0\nENDSEC\n0\nEOF\n";

    #[test]
    fn a_drawing_becomes_a_window_macro_labelled_dxf() {
        // MAC-016 acceptance: importing part.dxf gives a window macro "part" listed with a
        // DXF label.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let file = tmp.path().join("part.dxf");
        std::fs::write(&file, PART_DXF).unwrap();
        let dir = tmp.path().join("macros");
        let made = s
            .dxf_macros(
                std::slice::from_ref(&file),
                seized_core::scheme::DEFAULT_SCHEME,
                &dir,
                false,
            )
            .unwrap();
        assert_eq!(made, [macro_file::path_of(&dir, "part", Kind::Window)]);
        let v = macro_file::variants(&made[0]).unwrap();
        assert_eq!(v[0].source_format, "DXF");
        let loaded = macro_file::load(&made[0], 'A').unwrap();
        assert_eq!(loaded.objects.len(), 1);
        // 1:1, the drawing's lower left at the handle.
        let shape = seized_core::graphics::shape_of(&loaded.objects[0]).unwrap();
        let b = shape.bounds();
        assert_eq!((b.min.x, b.min.y, b.max.x, b.max.y), (0.0, 0.0, 50.0, 50.0));
        // The collection lists it labelled.
        s.macros_dir = dir.clone();
        let entries = s.macro_entries().to_vec();
        let e = entries.iter().find(|e| e.name == "part").unwrap();
        assert_eq!(e.source_format, "DXF");
        assert_eq!(e.kind, Kind::Window);
        // Again only with overwrite.
        assert!(
            s.dxf_macros(
                std::slice::from_ref(&file),
                seized_core::scheme::DEFAULT_SCHEME,
                &dir,
                false
            )
            .is_err()
        );
        s.dxf_macros(
            std::slice::from_ref(&file),
            seized_core::scheme::DEFAULT_SCHEME,
            &dir,
            true,
        )
        .unwrap();
    }
}
