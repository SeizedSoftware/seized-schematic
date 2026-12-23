//! Property write protection (T5.11; spec PART-033): the company's list of part properties
//! greyed and refused in the editor. Import (exchange packages, XML) still changes them: it
//! commits to the database directly, past `set_part_property`.

use std::path::Path;

use seized_core::parts::{self, PROTECTED_SETTING};
use seized_core::value::Value;

use crate::i18n::I18n;
use crate::state::AppState;

/// The dialog, open: the protected keys being edited.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProtectionDialog {
    pub keys: Vec<String>,
    pub selected: Option<usize>,
    pub add: String,
    pub file: String,
    pub message: Option<String>,
}

impl ProtectionDialog {
    pub fn of(state: &AppState) -> Self {
        ProtectionDialog {
            keys: state.protected_part_properties(),
            ..Default::default()
        }
    }
}

impl AppState {
    /// The write-protected part properties (PART-033).
    pub fn protected_part_properties(&self) -> Vec<String> {
        parts::protected(&self.settings.text(PROTECTED_SETTING))
    }

    /// Whether `key` of a database part is write-protected in the user interface (PART-033).
    pub fn part_property_protected(&self, key: &str) -> bool {
        self.parts.as_ref().is_some_and(|db| {
            parts::is_write_protected(&db.session.doc, &self.protected_part_properties(), key)
        })
    }

    pub fn set_protected_part_properties(&mut self, keys: &[String]) -> Result<(), String> {
        self.set_setting(PROTECTED_SETTING, Value::Text(parts::protected_text(keys)))
    }

    /// The configuration as an XML file (PART-033).
    pub fn export_protection(&self, keys: &[String], file: &Path) -> Result<(), String> {
        let xml = seized_store::parts_xml::to_xml(&parts::protected_element(keys));
        std::fs::write(file, xml).map_err(|e| e.to_string())
    }

    /// The keys of a configuration file (PART-033).
    pub fn import_protection(&self, file: &Path) -> Result<Vec<String>, String> {
        let text = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
        parts::protected_from_element(&seized_store::parts_xml::from_xml(&text)?)
    }
}

/// The dialog's contents; false when it closes.
pub fn dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut ProtectionDialog,
) -> bool {
    let Some(reg) = state.parts.as_ref().map(|db| db.session.registry.clone()) else {
        return false;
    };
    let name = |k: &str| {
        reg.get(parts::CLASS, k)
            .map_or_else(|| k.to_string(), |p| i.tr(&p.name).to_string())
    };
    egui::ScrollArea::vertical()
        .id_salt("part_protection_list")
        .max_height(240.0)
        .show(ui, |ui| {
            for (n, k) in d.keys.iter().enumerate() {
                if ui
                    .selectable_label(d.selected == Some(n), name(k))
                    .clicked()
                {
                    d.selected = Some(n);
                }
            }
        });
    ui.horizontal(|ui| {
        let shown = if d.add.is_empty() {
            String::new()
        } else {
            name(&d.add)
        };
        egui::ComboBox::from_id_salt("part_protection_add")
            .selected_text(shown)
            .width(260.0)
            .show_ui(ui, |ui| {
                for p in reg.listed(parts::CLASS) {
                    if !d.keys.contains(&p.key) {
                        ui.selectable_value(&mut d.add, p.key.clone(), i.tr(&p.name));
                    }
                }
            });
        if ui
            .add_enabled(!d.add.is_empty(), egui::Button::new(i.tr("Add")))
            .clicked()
        {
            d.keys.push(std::mem::take(&mut d.add));
        }
        if ui
            .add_enabled(d.selected.is_some(), egui::Button::new(i.tr("Delete")))
            .clicked()
            && let Some(n) = d.selected.take()
        {
            d.keys.remove(n);
        }
    });
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("File"));
        ui.text_edit_singleline(&mut d.file).labelled_by(l.id);
        if ui.button("…").clicked() {
            let start = state.projects_dir.clone();
            if let Some(p) = state.picker.save_file(
                &start,
                "protected_properties.xml",
                crate::picker::FileKind::Xml,
            ) {
                d.file = p.display().to_string();
            }
        }
        let file = std::path::PathBuf::from(d.file.trim());
        if ui.button(i.tr("Export")).clicked() {
            d.message = state.export_protection(&d.keys, &file).err();
        }
        if ui.button(i.tr("Import")).clicked() {
            match state.import_protection(&file) {
                Ok(keys) => d.keys = keys,
                Err(e) => d.message = Some(e),
            }
        }
    });
    if let Some(m) = &d.message {
        ui.colored_label(ui.visuals().error_fg_color, m);
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.set_protected_part_properties(&d.keys) {
            Ok(()) => false,
            Err(e) => {
                d.message = Some(e);
                true
            }
        },
        Some(false) => false,
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    #[test]
    fn protected_manufacturer_is_refused_but_imported() {
        // PART-033 acceptance: protect a property (the type number; manufacturer works alike): the editor refuses it, XML import
        // still changes it; the configuration goes to XML and back.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let db = s.parts.as_mut().unwrap();
        let (id, c) = parts::new_part(&db.session.doc, db.root, "K", "").unwrap();
        db.session.commit("p", vec![c]).unwrap();
        let text = |v: &str| Some(Value::Text(v.into()));
        s.set_part_property(&[id], "part.type_number", 0, text("Acme"))
            .unwrap();
        let package = tmp.path().join("parts.xml");
        s.export_parts(&[], false, false, &package, &[], &[])
            .unwrap();
        s.set_part_property(&[id], "part.type_number", 0, text("Other"))
            .unwrap();
        let keys = vec!["part.type_number".to_string()];
        s.set_protected_part_properties(&keys).unwrap();
        assert!(s.part_property_protected("part.type_number"));
        assert!(!s.part_property_protected(parts::DISCONTINUED_KEY));
        assert!(
            s.set_part_property(&[id], "part.type_number", 0, text("Mine"))
                .is_err()
        );
        s.import_parts(
            &[package],
            None,
            seized_core::parts_exchange::Behaviour::UpdateExisting,
            "",
            "",
            false,
        )
        .unwrap();
        let typed = |s: &AppState| {
            s.parts
                .as_ref()
                .unwrap()
                .session
                .doc
                .get(id)
                .unwrap()
                .text("part.type_number")
                .to_string()
        };
        assert_eq!(typed(&s), "Acme", "import still changes it");
        let file = tmp.path().join("protected.xml");
        s.export_protection(&keys, &file).unwrap();
        assert_eq!(s.import_protection(&file).unwrap(), keys);
    }
}
