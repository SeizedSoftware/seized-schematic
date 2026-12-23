//! Global editing commands (T4.26, ADR-0062; spec EDT-062, EDT-063): assigning main
//! functions, the correction run of surplus main functions, and synchronising
//! representations.

use eframe::egui;
use seized_core::function::Representation;
use seized_core::object::ObjectId;

use crate::i18n::I18n;
use crate::state::AppState;

/// Correct main functions (EDT-062): the representation type that stays main.
#[derive(Debug, Clone, PartialEq)]
pub struct CorrectDialog {
    pub priority: Representation,
}

/// Synchronize representations (EDT-063): the source and the scope.
#[derive(Debug, Clone, PartialEq)]
pub struct SyncDialog {
    pub source: Representation,
    /// The selected functions; empty for the whole project.
    pub functions: Vec<ObjectId>,
}

/// The representation types offered as priority and source.
const TYPES: [Representation; 3] = [
    Representation::MultiLine,
    Representation::SingleLine,
    Representation::Overview,
];

impl AppState {
    /// The selected functions on the page.
    fn selected_functions(&self) -> Vec<ObjectId> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        self.element_selection
            .ids
            .iter()
            .copied()
            .filter(|id| {
                s.doc
                    .get(*id)
                    .is_some_and(|o| o.class == seized_core::function::CLASS)
            })
            .collect()
    }

    fn commit_global(
        &mut self,
        label: &str,
        changes: Vec<seized_core::command::Change>,
    ) -> Result<usize, String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let n = changes.len();
        if n == 0 {
            return Ok(0);
        }
        let label = self.i18n.tr(label).to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit(&label, changes)
            .map_err(|e| e.to_string())?;
        Ok(n)
    }

    /// Edit > Assign main function (EDT-062): the selected functions become main.
    pub fn assign_main_functions(&mut self) -> Result<usize, String> {
        let ids = self.selected_functions();
        if ids.is_empty() {
            return Err("Select the functions to make main functions first".into());
        }
        let s = self.session().ok_or("no project is open")?;
        let changes = seized_core::global::assign_main(&s.doc, &ids, &self.completion());
        self.commit_global("Assign main function", changes)
    }

    /// The correction run (EDT-062).
    pub fn correct_main_functions(&mut self, priority: Representation) -> Result<usize, String> {
        let s = self.session().ok_or("no project is open")?;
        let changes = seized_core::global::correct_mains(&s.doc, &self.completion(), priority);
        self.commit_global("Correct main functions", changes)
    }

    /// Synchronising from `source` (EDT-063) for `functions`, or every function.
    pub fn synchronise_representations(
        &mut self,
        source: Representation,
        functions: &[ObjectId],
    ) -> Result<usize, String> {
        let s = self.session().ok_or("no project is open")?;
        let all: Vec<ObjectId> = if functions.is_empty() {
            s.doc
                .of_class(seized_core::function::CLASS)
                .map(|o| o.id)
                .collect()
        } else {
            functions.to_vec()
        };
        let copy_empty = self.settings.bool(seized_core::global::COPY_EMPTY_SETTING);
        let changes =
            seized_core::global::synchronise(&s.doc, &all, source, copy_empty, &self.completion());
        self.commit_global("Synchronize representations", changes)
    }

    pub fn sync_representations_dialog(&self) -> SyncDialog {
        SyncDialog {
            source: Representation::MultiLine,
            functions: self.selected_functions(),
        }
    }
}

fn types_combo(ui: &mut egui::Ui, i: &I18n, id: &str, v: &mut Representation) {
    egui::ComboBox::from_id_salt(id)
        .selected_text(i.tr(v.label()))
        .show_ui(ui, |ui| {
            for t in TYPES {
                ui.selectable_value(v, t, i.tr(t.label()));
            }
        });
}

/// Correct main functions (EDT-062). Returns true when it closes.
pub fn correct_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut CorrectDialog,
) -> bool {
    ui.label(i.tr(
        "Devices with more than one main function keep one; the others become auxiliary functions",
    ));
    ui.horizontal(|ui| {
        ui.label(i.tr("Representation type that stays main"));
        types_combo(ui, i, "correct_priority", &mut d.priority);
    });
    ui.separator();
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            match state.correct_main_functions(d.priority) {
                Ok(n) => state.status = format!("{n} {}", i.tr("functions corrected")),
                Err(e) => state.status = e,
            }
            true
        }
        Some(false) => true,
        None => false,
    }
}

/// Synchronize representations (EDT-063). Returns true when it closes.
pub fn sync_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut SyncDialog) -> bool {
    ui.horizontal(|ui| {
        ui.label(i.tr("Source representation to all representations"));
        types_combo(ui, i, "sync_source", &mut d.source);
    });
    ui.label(if d.functions.is_empty() {
        i.tr("The whole project").to_string()
    } else {
        format!("{} {}", d.functions.len(), i.tr("selected functions"))
    });
    ui.separator();
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            let f = d.functions.clone();
            match state.synchronise_representations(d.source, &f) {
                Ok(n) => state.status = format!("{n} {}", i.tr("values synchronised")),
                Err(e) => state.status = e,
            }
            true
        }
        Some(false) => true,
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use crate::state::Dialog;
    use seized_core::command::Change;
    use seized_core::symbol::VariantName;
    use seized_core::value::Value;
    use seized_geom::pt;

    #[test]
    fn global_properties_reach_the_other_representation() {
        // EDT-059 through the dialog: a single-line coil's function text edited globally
        // changes the multi-line coil's.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let ml = s
            .create_page(
                "1",
                seized_core::page::PageType::SchematicMultiLine,
                "",
                "A1",
                "",
            )
            .unwrap();
        let sl = s
            .create_page(
                "2",
                seized_core::page::PageType::SchematicSingleLine,
                "",
                "A1",
                "",
            )
            .unwrap();
        let a = s
            .place_symbol(ml, pt(40.0, 160.0), "IEC_Symbol", 1, VariantName::A)
            .unwrap();
        let b = s
            .place_symbol(sl, pt(40.0, 160.0), "IEC_Symbol", 1, VariantName::A)
            .unwrap();
        s.dialog = None;
        let text = |t: &str| Value::MlText(seized_core::value::MlText::single(s.lang.clone(), t));
        let (ta, tb) = (text("Pump"), text("Pump"));
        let dt = |id| Change::set(id, "device_identifier", Value::Text("K1".into()));
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit(
                "same coil",
                vec![
                    dt(a),
                    dt(b),
                    Change::set(a, seized_core::function::FUNCTION_TEXT_KEY, ta),
                    Change::set(b, seized_core::function::FUNCTION_TEXT_KEY, tb),
                    Change::set(b, seized_core::function::MAIN_KEY, Value::Bool(false)),
                ],
            )
            .unwrap();
        s.open_component_global(b);
        let Some(Dialog::Component(mut d)) = s.dialog.take() else {
            panic!("the dialog opens");
        };
        assert_eq!(d.function_text, "Pump");
        d.function_text = "Pump 1".into();
        assert!(s.apply_component(&d).unwrap());
        let doc = &s.session().unwrap().doc;
        let get = |id: ObjectId| {
            doc.get(id)
                .unwrap()
                .get(seized_core::function::FUNCTION_TEXT_KEY)
                .and_then(Value::as_ml)
                .and_then(|m| m.get(&s.lang, &s.lang))
                .unwrap_or("")
                .to_string()
        };
        assert_eq!(get(a), "Pump 1");
        assert_eq!(get(b), "Pump 1");
        // Synchronising and correcting through the app.
        assert_eq!(
            s.synchronise_representations(Representation::SingleLine, &[])
                .unwrap(),
            0
        );
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit(
                "two mains",
                vec![Change::set(
                    b,
                    seized_core::function::MAIN_KEY,
                    Value::Bool(true),
                )],
            )
            .unwrap();
        assert!(s.correct_main_functions(Representation::MultiLine).unwrap() >= 1);
        let doc = &s.session().unwrap().doc;
        assert!(seized_core::function::Function(doc.get(a).unwrap()).is_main());
        assert!(!seized_core::function::Function(doc.get(b).unwrap()).is_main());
    }
}

#[cfg(test)]
mod device_tab_tests {
    use crate::actions::tests::test_state;
    use crate::state::Dialog;
    use seized_core::command::Change;
    use seized_core::function::Function;
    use seized_core::symbol::VariantName;
    use seized_core::value::Value;
    use seized_geom::pt;

    #[test]
    fn an_auxiliary_dt_moves_its_representations_the_device_tab_the_device() {
        // DEV-050, EDT-059.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page(
                "1",
                seized_core::page::PageType::SchematicMultiLine,
                "",
                "A1",
                "",
            )
            .unwrap();
        let coil = s
            .place_symbol(page, pt(40.0, 160.0), "IEC_Symbol", 1, VariantName::A)
            .unwrap();
        let contact = s
            .place_symbol(page, pt(120.0, 160.0), "IEC_Symbol", 4, VariantName::A)
            .unwrap();
        s.dialog = None;
        let dt = |id| Change::set(id, "device_identifier", Value::Text("K1".into()));
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit(
                "one device",
                vec![
                    dt(coil),
                    dt(contact),
                    Change::set(contact, seized_core::function::MAIN_KEY, Value::Bool(false)),
                ],
            )
            .unwrap();
        let dt_of = |s: &crate::state::AppState, id| {
            s.session()
                .unwrap()
                .doc
                .get(id)
                .unwrap()
                .text("device_identifier")
                .to_string()
        };
        // On the function tab: the contact alone goes to K2.
        s.open_component_global(contact);
        let Some(Dialog::Component(mut d)) = s.dialog.take() else {
            panic!();
        };
        d.displayed = "-K2".into();
        d.global_confirmed = true;
        assert!(s.apply_component(&d).unwrap());
        assert_eq!(dt_of(&s, contact), "K2");
        assert_eq!(dt_of(&s, coil), "K1");
        // Back into K1, then the device tab renames the device.
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("back", vec![dt(contact)])
            .unwrap();
        s.open_component_global(contact);
        let Some(Dialog::Component(mut d)) = s.dialog.take() else {
            panic!();
        };
        d.displayed = "-K3".into();
        d.device_scope = true;
        d.global_confirmed = true;
        assert!(s.apply_component(&d).unwrap());
        assert_eq!(dt_of(&s, contact), "K3");
        assert_eq!(dt_of(&s, coil), "K3");
        let doc = &s.session().unwrap().doc;
        assert!(Function(doc.get(coil).unwrap()).is_main());
    }
}
