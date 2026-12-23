//! Synchronize function texts (T3.6; spec DEV-046): the functions of a device, placed and
//! unplaced, with their function texts; one row's text can be transferred onto every other
//! function of the device. OK applies the edits as one step.

use crate::i18n::I18n;
use crate::state::AppState;
use eframe::egui;
use seized_core::command::Change;
use seized_core::function::{self, Function};
use seized_core::identifier::Block;
use seized_core::object::ObjectId;
use seized_core::symbol::POINT_DESIGNATION;
use seized_core::value::{MlText, Value};

/// One function of the device.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub id: ObjectId,
    pub definition: String,
    pub representation: String,
    pub designations: String,
    /// Function designation and location designation.
    pub position: String,
    /// The function text in the editing language, as edited.
    pub text: String,
}

/// The dialog's state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SyncDialog {
    pub rows: Vec<Row>,
    /// The row whose text (with its translations) goes onto all others on OK.
    pub transfer: Option<usize>,
}

impl AppState {
    /// The selected component, if any: in a selected group, the function its properties go
    /// to (GED-012).
    pub fn selected_component(&self) -> Option<ObjectId> {
        let page = self.element_selection.page?;
        self.selected_elements(page)
            .into_iter()
            .find_map(|o| self.properties_target(o.id))
    }

    /// Synchronises the device of function `id` from it (DEV-060): its device properties go
    /// onto the device's other functions as the project's overwrite settings say. How many
    /// values changed.
    pub fn synchronize_device(&mut self, id: ObjectId) -> Result<usize, String> {
        let c = self.completion();
        let empty = self.settings.bool(function::EMPTY_OVERWRITES_SETTING);
        let filled = self.settings.bool(function::FILLED_OVERWRITES_SETTING);
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = function::synchronize_device(doc, id, &c, empty, filled);
        let n = changes.len();
        let label = self.i18n.tr("Synchronize device").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit(&label, changes)
            .map_err(|e| e.to_string())?;
        Ok(n)
    }

    /// The dialog for the device of function `id`.
    pub fn open_sync_texts(&mut self, id: ObjectId) -> Result<(), String> {
        let c = self.completion();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let rows = function::device_of(doc, id, &c)
            .into_iter()
            .filter_map(|fid| {
                let o = doc.get(fid)?;
                let f = Function(o);
                let designations = (1..=f.point_count())
                    .filter_map(|n| o.props.get(POINT_DESIGNATION, n as u16))
                    .filter_map(Value::as_text)
                    .collect::<Vec<_>>()
                    .join(", ");
                Some(Row {
                    id: fid,
                    definition: f.definition().map_or("?", |d| d.name()).to_string(),
                    representation: f.representation().label().to_string(),
                    designations,
                    position: [Block::FunctionDesignation, Block::LocationDesignation]
                        .iter()
                        .map(|b| o.text(b.key()))
                        .filter(|v| !v.is_empty())
                        .collect::<Vec<_>>()
                        .join(" / "),
                    text: match o.get(function::FUNCTION_TEXT_KEY) {
                        Some(Value::MlText(m)) => {
                            m.get(&self.lang, &self.lang).unwrap_or("").to_string()
                        }
                        _ => String::new(),
                    },
                })
            })
            .collect();
        self.dialog = Some(crate::state::Dialog::SyncTexts(SyncDialog {
            rows,
            transfer: None,
        }));
        Ok(())
    }

    /// Applies the edited texts, then the transfer, as one step.
    pub fn apply_sync_texts(&mut self, d: &SyncDialog) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let lang = self.lang.clone();
        let doc = &self.session().ok_or("no project is open")?.doc;
        // Each row's text after its edit, translations kept.
        let texts: Vec<Option<Value>> = d
            .rows
            .iter()
            .map(|r| {
                let mut m = match doc
                    .get(r.id)
                    .and_then(|o| o.get(function::FUNCTION_TEXT_KEY))
                {
                    Some(Value::MlText(m)) => m.clone(),
                    _ => MlText::default(),
                };
                if m.get_exact(&lang).unwrap_or("") != r.text {
                    m.set(lang.clone(), r.text.clone());
                }
                (!m.is_empty()).then_some(Value::MlText(m))
            })
            .collect();
        let mut changes = Vec::new();
        for (k, r) in d.rows.iter().enumerate() {
            let want = match d.transfer {
                Some(t) => texts[t].clone(),
                None => texts[k].clone(),
            };
            let have = doc
                .get(r.id)
                .and_then(|o| o.get(function::FUNCTION_TEXT_KEY))
                .cloned();
            if want != have {
                changes.push(Change::SetProp {
                    id: r.id,
                    key: function::FUNCTION_TEXT_KEY.into(),
                    slot: 0,
                    value: want,
                });
            }
        }
        if changes.is_empty() {
            return Ok(());
        }
        let label = self.i18n.tr("Synchronize function texts").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session.commit(&label, changes).map_err(|e| e.to_string())
    }
}

/// Show the dialog; true when it closes.
pub fn dialog_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut SyncDialog) -> bool {
    egui::Grid::new("sync_texts")
        .num_columns(6)
        .striped(true)
        .show(ui, |ui| {
            let heads: Vec<egui::Id> = [
                "Function definition",
                "Representation type",
                "Connection point designation",
                "Position",
                "Function text",
            ]
            .into_iter()
            .map(|t| ui.strong(i.tr(t)).id)
            .collect();
            ui.label("");
            ui.end_row();
            let mut transfer = None;
            for (k, r) in d.rows.iter_mut().enumerate() {
                ui.label(&r.definition);
                ui.label(i.tr(&r.representation));
                ui.label(&r.designations);
                ui.label(&r.position);
                ui.text_edit_singleline(&mut r.text).labelled_by(heads[4]);
                let marked = d.transfer == Some(k);
                if ui
                    .selectable_label(marked, i.tr("Transfer function text"))
                    .clicked()
                {
                    transfer = Some(k);
                }
                ui.end_row();
            }
            if let Some(k) = transfer {
                // The row's text shows in every row; OK writes it with its translations.
                let text = d.rows[k].text.clone();
                for r in &mut d.rows {
                    r.text = text.clone();
                }
                d.transfer = Some(k);
            }
        });
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            if let Err(e) = state.apply_sync_texts(d) {
                state.status = e;
            }
            true
        }
        Some(false) => true,
        None => false,
    }
}

#[cfg(test)]
mod device_settings_tests {
    use crate::actions::tests::test_state;
    use seized_core::command::Change;
    use seized_core::symbol::VariantName;
    use seized_core::value::Value;
    use seized_geom::pt;

    #[test]
    fn copied_terminals_lose_manual_jumpers_when_the_user_wants() {
        // DEV-061 acceptance: option on, pasting a copied terminal yields empty manual
        // jumper fields; off, they are kept.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let page = s.open_pages()[0];
        let x = s
            .place_symbol(page, pt(100.0, 200.0), "IEC_Symbol", 23, VariantName::A)
            .unwrap();
        let p = s.project.as_mut().unwrap();
        p.session
            .commit(
                "jumpers",
                vec![Change::SetProp {
                    id: x,
                    key: "manual_saddle_jumpers_internal".into(),
                    slot: 1,
                    value: Some(Value::Text("1".into())),
                }],
            )
            .unwrap();
        let copy_once = |s: &mut crate::actions::tests::Checked| {
            s.element_selection.page = Some(page);
            s.element_selection.ids = [x].into_iter().collect();
            s.duplicate_elements(page, pt(0.0, 20.0), 2).unwrap();
            let doc = &s.session().unwrap().doc;
            let copy = s.element_selection.ids.iter().next().copied().unwrap();
            doc.get(copy)
                .unwrap()
                .props
                .get("manual_saddle_jumpers_internal", 1)
                .cloned()
        };
        assert!(copy_once(&mut s).is_some(), "kept by default");
        s.set_setting(
            seized_core::function::DROP_JUMPERS_SETTING,
            Value::Bool(true),
        )
        .unwrap();
        assert_eq!(copy_once(&mut s), None);
    }

    #[test]
    fn synchronising_a_device_uses_the_project_settings() {
        // DEV-060: Synchronize device, with empty values overwriting filled ones.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let page = s.open_pages()[0];
        let coil = s
            .place_symbol(page, pt(100.0, 200.0), "IEC_Symbol", 1, VariantName::A)
            .unwrap();
        let contact = s
            .place_symbol(page, pt(140.0, 200.0), "IEC_Symbol", 4, VariantName::A)
            .unwrap();
        let p = s.project.as_mut().unwrap();
        p.session
            .commit(
                "tag",
                vec![
                    Change::set(coil, "device_identifier", Value::Text("K1".into())),
                    Change::set(contact, "device_identifier", Value::Text("K1".into())),
                    Change::set(contact, "object_description", Value::Text("remark".into())),
                ],
            )
            .unwrap();
        assert_eq!(
            s.synchronize_device(coil).unwrap(),
            0,
            "off: the remark stays"
        );
        s.set_setting(
            seized_core::function::EMPTY_OVERWRITES_SETTING,
            Value::Bool(true),
        )
        .unwrap();
        assert_eq!(s.synchronize_device(coil).unwrap(), 1);
        let doc = &s.session().unwrap().doc;
        assert!(
            doc.get(contact)
                .unwrap()
                .get("object_description")
                .is_none()
        );
    }

    #[test]
    fn placing_functions_keeps_the_variant_of_their_category_when_wanted() {
        // DEV-061: with "retain symbol variant" on, the next function of the same category
        // starts in the variant chosen last; off, in the symbol's default.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let page = s.open_pages()[0];
        let placed = s
            .place_symbol(page, pt(100.0, 200.0), "IEC_Symbol", 1, VariantName::B)
            .unwrap();
        let symbol =
            seized_core::component::symbol(&s.session().unwrap().doc, "IEC_Symbol", 1).unwrap();
        assert_eq!(s.variant_for(placed, &symbol), symbol.default_variant(None));
        s.set_setting(
            seized_core::function::RETAIN_VARIANT_SETTING,
            Value::Bool(true),
        )
        .unwrap();
        let again = s
            .place_symbol(page, pt(140.0, 200.0), "IEC_Symbol", 1, VariantName::B)
            .unwrap();
        assert_eq!(s.variant_for(again, &symbol), VariantName::B);
    }
}
