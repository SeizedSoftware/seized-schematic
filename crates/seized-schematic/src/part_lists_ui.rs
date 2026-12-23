//! The lookup table of termination processing types (NEWS-025): the types a company adds to
//! the built-in ones, with their number, key and texts in every language.

use eframe::egui;
use seized_core::part_lists::{self, ProcessingType};
use seized_core::value::{Lang, Value};

use crate::i18n::I18n;
use crate::state::AppState;

/// The dialog: the table as edited, stored with OK.
#[derive(Debug, Clone, PartialEq)]
pub struct ProcessingDialog {
    pub types: Vec<ProcessingType>,
    /// The language the texts are shown and typed in.
    pub lang: Lang,
    pub error: Option<String>,
}

impl AppState {
    pub fn processing_dialog(&self) -> ProcessingDialog {
        ProcessingDialog {
            types: self.processing_types(),
            lang: self.lang.clone(),
            error: None,
        }
    }

    /// Stores the company's own processing types; the parts show them at once.
    pub fn store_processing_types(&mut self, types: &[ProcessingType]) -> Result<(), String> {
        let text = part_lists::processing_text(types)?;
        self.set_setting(part_lists::PROCESSING_SETTING, Value::Text(text))?;
        self.for_each_parts(Self::apply_part_lists);
        Ok(())
    }
}

/// The dialog's contents; false once closed.
pub fn dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut ProcessingDialog,
) -> bool {
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Language"));
        let mut code = d.lang.to_string();
        if ui
            .add(egui::TextEdit::singleline(&mut code).desired_width(60.0))
            .labelled_by(l.id)
            .changed()
        {
            d.lang = Lang::new(code.trim());
        }
    });
    let mut gone = None;
    egui::Grid::new("processing_types")
        .num_columns(4)
        .striped(true)
        .show(ui, |ui| {
            for title in ["Processing number", "Key", "Displayed text"] {
                ui.strong(i.tr(title));
            }
            ui.end_row();
            for (k, t) in d.types.iter_mut().enumerate() {
                ui.add(egui::DragValue::new(&mut t.number).range(0..=i64::from(i32::MAX)));
                ui.add(egui::TextEdit::singleline(&mut t.key).desired_width(100.0));
                let mut text = t.text.get_exact(&d.lang).unwrap_or_default().to_string();
                if ui
                    .add(egui::TextEdit::singleline(&mut text).desired_width(200.0))
                    .changed()
                {
                    t.text.set(d.lang.clone(), text);
                }
                if ui.small_button(i.tr("Delete")).clicked() {
                    gone = Some(k);
                }
                ui.end_row();
            }
        });
    if let Some(k) = gone {
        d.types.remove(k);
    }
    if ui.button(i.tr("New")).clicked() {
        let number = part_lists::next_processing_number(&d.types);
        d.types.push(ProcessingType {
            number,
            ..Default::default()
        });
    }
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.store_processing_types(&d.types) {
            Ok(()) => false,
            Err(e) => {
                d.error = Some(e);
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
    use seized_core::props::Editor;
    use seized_core::value::MlText;

    #[test]
    fn an_added_type_shows_its_text_in_the_open_database() {
        // NEWS-025 acceptance: code 7, once in the lookup table, shows the table's text.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_parts_database(&tmp.path().join("Company"))
            .unwrap();
        let list = |s: &AppState| {
            let r = &s.parts.as_ref().unwrap().session.registry;
            let key = seized_core::wiring3d::POINT_TERMINATION_KEY;
            match &r
                .get(seized_core::part_data::POINT_CLASS, key)
                .unwrap()
                .editor
            {
                Editor::Choice(list) => list.clone(),
                e => panic!("{e:?}"),
            }
        };
        let entry = (Value::Int(7), "Ultrasonic weld".to_string());
        assert!(!list(&s).contains(&entry));
        let own = ProcessingType {
            number: 7,
            key: "USW".into(),
            text: MlText::single(s.lang.clone(), "Ultrasonic weld"),
        };
        s.store_processing_types(&[own]).unwrap();
        assert!(list(&s).contains(&entry));
        // Opened again, it is still there.
        s.parts = None;
        s.parts_database().unwrap();
        assert!(list(&s).contains(&entry));
    }
}
