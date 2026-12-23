//! Delete stored part properties (T5.11; spec FUN-047): chosen properties removed from the
//! project's copies of its parts, for the whole project, the selected pages or the marked
//! elements. The properties come from a scheme (shipped: the prices, the typical hand-over
//! case). Part references keep their data.

use std::collections::BTreeMap;

use seized_core::object::ObjectId;
use seized_core::parts;
use seized_core::parts_sync as ps;
use seized_core::scheme::{DEFAULT_SCHEME, SchemeOrigin};
use seized_core::value::Value;

use crate::i18n::I18n;
use crate::state::AppState;

/// Where the properties go (FUN-047).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Scope {
    #[default]
    Project,
    /// The selected pages.
    Pages,
    /// The marked elements.
    Marked,
}

/// The dialog, open.
#[derive(Debug, Clone, PartialEq)]
pub struct DeleteDialog {
    pub scheme: String,
    /// The properties of the scheme being edited.
    pub keys: Vec<String>,
    pub selected: Option<usize>,
    pub add: String,
    pub scope: Scope,
    /// The name a changed scheme is saved under.
    pub save_as: String,
    pub error: Option<String>,
    pub message: Option<String>,
}

impl DeleteDialog {
    pub fn of(state: &AppState) -> Self {
        let mut d = DeleteDialog {
            scheme: DEFAULT_SCHEME.into(),
            keys: Vec::new(),
            selected: None,
            add: String::new(),
            scope: Scope::default(),
            save_as: String::new(),
            error: None,
            message: None,
        };
        d.keys = state.delete_scheme_keys(&d.scheme);
        d
    }
}

impl AppState {
    /// The properties scheme `name` deletes.
    pub fn delete_scheme_keys(&self, name: &str) -> Vec<String> {
        self.delete_property_schemes
            .get(name)
            .map(ps::delete_keys)
            .unwrap_or_default()
    }

    /// Saves `keys` as the user scheme `name`, created when new (shipped ones are kept).
    pub fn save_delete_scheme(&mut self, name: &str, keys: &[String]) -> Result<(), String> {
        let values: BTreeMap<String, Value> = keys
            .iter()
            .map(|k| (k.clone(), Value::Bool(true)))
            .collect();
        let set = &mut self.delete_property_schemes;
        if set.get(name).is_some() {
            set.save(name, values).map_err(|e| e.to_string())?;
        } else {
            set.create(name, "", SchemeOrigin::User, values)
                .map_err(|e| e.to_string())?;
        }
        self.save_user_schemes(&self.delete_property_schemes)
    }

    /// The functions `scope` covers; `None` is the whole project.
    fn stored_property_functions(&self, scope: Scope) -> Result<Option<Vec<ObjectId>>, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let selection = self.selection();
        let function = |o: &&seized_core::object::Object| o.class == seized_core::function::CLASS;
        Ok(match scope {
            Scope::Project => None,
            Scope::Pages => {
                let pages: Vec<ObjectId> = selection
                    .iter()
                    .filter(|id| {
                        doc.get(**id)
                            .is_some_and(|o| o.class == seized_core::props::class::PAGE)
                    })
                    .copied()
                    .collect();
                if pages.is_empty() {
                    return Err("Select the pages first".into());
                }
                Some(
                    doc.of_class(seized_core::function::CLASS)
                        .filter(|f| {
                            seized_core::find::page_of(doc, f).is_some_and(|p| pages.contains(&p))
                        })
                        .map(|f| f.id)
                        .collect(),
                )
            }
            Scope::Marked => {
                let marked: Vec<ObjectId> = selection
                    .iter()
                    .filter_map(|id| doc.get(*id))
                    .filter(function)
                    .map(|o| o.id)
                    .collect();
                if marked.is_empty() {
                    return Err("Mark the elements first".into());
                }
                Some(marked)
            }
        })
    }

    /// Deletes `keys` from the stored parts `scope` covers (FUN-047): how many values went.
    pub fn delete_stored_properties(
        &mut self,
        scope: Scope,
        keys: &[String],
    ) -> Result<usize, String> {
        let functions = self.stored_property_functions(scope)?;
        let p = self.project.as_mut().ok_or("no project is open")?;
        let changes = ps::delete_properties(&p.session.doc, functions.as_deref(), keys);
        let n = changes.len();
        if n > 0 {
            p.session
                .commit("Delete stored part properties", changes)
                .map_err(|e| e.to_string())?;
        }
        Ok(n)
    }
}

/// The dialog's contents; true when it closes.
pub fn dialog_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut DeleteDialog) -> bool {
    let reg = state
        .session()
        .map(|s| s.registry.clone())
        .unwrap_or_else(|| seized_core::props::PropertyRegistry::shared().clone());
    let name = |k: &str| {
        reg.get(parts::CLASS, k)
            .map_or_else(|| k.to_string(), |p| i.tr(&p.name).to_string())
    };
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Settings"));
        let mut pick = None;
        egui::ComboBox::from_id_salt("delete_stored_scheme")
            .selected_text(d.scheme.clone())
            .show_ui(ui, |ui| {
                for n in state.delete_property_schemes.names() {
                    if ui.selectable_label(n == d.scheme, n).clicked() {
                        pick = Some(n.to_string());
                    }
                }
            })
            .response
            .labelled_by(l.id);
        if let Some(n) = pick {
            d.keys = state.delete_scheme_keys(&n);
            d.scheme = n;
            d.selected = None;
        }
    });
    egui::ScrollArea::vertical()
        .id_salt("delete_stored_keys")
        .max_height(200.0)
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
        egui::ComboBox::from_id_salt("delete_stored_add")
            .selected_text(shown)
            .width(240.0)
            .show_ui(ui, |ui| {
                for p in reg.listed(parts::CLASS) {
                    let identifying = p.key == parts::NUMBER_KEY || p.key == parts::VARIANT_KEY;
                    if !identifying && !d.keys.contains(&p.key) {
                        ui.selectable_value(&mut d.add, p.key.clone(), i.tr(&p.name));
                    }
                }
            });
        if ui
            .add_enabled(!d.add.is_empty(), egui::Button::new(i.tr("New")))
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
        let l = ui.label(i.tr("Save as scheme"));
        ui.text_edit_singleline(&mut d.save_as).labelled_by(l.id);
        let name = d.save_as.trim().to_string();
        if ui
            .add_enabled(!name.is_empty(), egui::Button::new(i.tr("Save")))
            .clicked()
        {
            match state.save_delete_scheme(&name, &d.keys) {
                Ok(()) => d.scheme = name,
                Err(e) => d.error = Some(e),
            }
        }
    });
    ui.separator();
    ui.horizontal(|ui| {
        ui.radio_value(&mut d.scope, Scope::Project, i.tr("Project"));
        ui.radio_value(&mut d.scope, Scope::Pages, i.tr("Selected pages"));
        ui.radio_value(&mut d.scope, Scope::Marked, i.tr("Marked elements"));
    });
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    if let Some(m) = &d.message {
        ui.label(m);
    }
    match crate::app::ok_cancel(ui, i, "Delete") {
        Some(true) => match state.delete_stored_properties(d.scope, &d.keys) {
            Ok(n) => {
                state.status = format!("{n} {}", i.tr("stored part value(s) deleted"));
                true
            }
            Err(e) => {
                d.error = Some(e);
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    #[test]
    fn deleting_prices_of_marked_elements() {
        // FUN-047 acceptance through the app: the shipped scheme deletes the price of the
        // marked coil's part; the part reference stays; a saved scheme comes back.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let db = s.parts.as_mut().unwrap();
        let (k, c) = parts::new_part(&db.session.doc, db.root, "K", "").unwrap();
        db.session.commit("p", vec![c]).unwrap();
        s.set_part_property(&[k], "part.discount", 0, Some(Value::Dec(5.0)))
            .unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let at = seized_geom::Point::new(100.0, 200.0);
        let coil = s
            .place_symbol(
                page,
                at,
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        s.start_tool(crate::tools::Tool::AssignPart {
            part: ("K".into(), String::new()),
        });
        s.pick_with(page, at, 2.0, false).unwrap();
        let d = DeleteDialog::of(&s);
        assert!(d.keys.contains(&"part.discount".to_string()));
        s.extra_selection.clear();
        assert!(s.delete_stored_properties(Scope::Marked, &d.keys).is_err());
        s.extra_selection.insert(coil);
        assert_eq!(
            s.delete_stored_properties(Scope::Marked, &d.keys).unwrap(),
            1
        );
        let doc = &s.session().unwrap().doc;
        let stored = seized_core::part_reference::stored(doc, "K", "").unwrap();
        assert_eq!(stored.get("part.discount"), None);
        assert_eq!(seized_core::part_reference::rows(doc, coil)[0].number, "K");
        s.save_delete_scheme("Mine", &["part.price_unit".into()])
            .unwrap();
        assert_eq!(s.delete_scheme_keys("Mine"), ["part.price_unit"]);
    }
}
