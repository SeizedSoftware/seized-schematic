//! A property value typed in place: the field its type and editor ask for, for values that
//! are not (yet) a stored object's, such as a segment definition's defaults (PRE-006) and a
//! segment template's values (PRE-032). Values of stored objects are edited in the property
//! grid ([`crate::property_panel`]).

use eframe::egui;
use seized_core::props::{Editor, PropertyDef, parse_value};
use seized_core::value::{DisplayFormat, Value, ValueType};

use crate::i18n::I18n;

/// What is typed in a field while it does not read as a value of its property.
#[derive(Debug, Clone, Default)]
struct Typed(Option<String>);

/// Shows the field of `def` named by the label `label`; returns whether `value` changed. A
/// text that is no value of the property's type stays in the field, marked with the reason,
/// and leaves `value` as it was.
pub fn show(
    ui: &mut egui::Ui,
    i: &I18n,
    fmt: &DisplayFormat,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    label: egui::Id,
    def: &PropertyDef,
    value: &mut Option<Value>,
) -> bool {
    if let Editor::Choice(choices) = &def.editor {
        let shown = value
            .as_ref()
            .and_then(|v| choices.iter().find(|(c, _)| c == v))
            .map(|(_, n)| i.tr(n).to_string())
            .unwrap_or_default();
        let before = value.clone();
        egui::ComboBox::from_id_salt((&id_salt, "choice"))
            .selected_text(shown)
            .show_ui(ui, |ui| {
                ui.selectable_value(value, None, "");
                for (v, n) in choices {
                    ui.selectable_value(value, Some(v.clone()), i.tr(n));
                }
            })
            .response
            .labelled_by(label);
        return *value != before;
    }
    if def.value_type == ValueType::Bool {
        let mut on = matches!(value, Some(Value::Bool(true)));
        let changed = ui.checkbox(&mut on, "").labelled_by(label).changed();
        if changed {
            *value = Some(Value::Bool(on));
        }
        return changed;
    }
    let id = ui.make_persistent_id((&id_salt, "value"));
    let typed: Typed = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let mut text = typed
        .0
        .clone()
        .unwrap_or_else(|| value.as_ref().map(|v| v.display(fmt)).unwrap_or_default());
    let r = ui
        .add(egui::TextEdit::singleline(&mut text).desired_width(160.0))
        .labelled_by(label);
    if let Editor::Suggest(list) = &def.editor {
        let mut chosen = None;
        ui.menu_button("⏷", |ui| {
            for v in list {
                if ui.button(v).clicked() {
                    chosen = Some(v.clone());
                    ui.close();
                }
            }
        });
        if let Some(v) = chosen.and_then(|t| parse_value(def, &t, None, &fmt.lang).ok()) {
            *value = v;
            return true;
        }
    }
    let mut changed = false;
    let mut problem = None;
    if r.changed() || typed.0.is_some() {
        match parse_value(def, &text, value.as_ref(), &fmt.lang) {
            Ok(v) => {
                changed = r.changed() && v != *value;
                if r.changed() {
                    *value = v;
                }
            }
            Err(e) => problem = Some(e),
        }
    }
    // The text as typed ("1.") while the field has the focus or does not read.
    let keep = (r.has_focus() && (r.changed() || typed.0.is_some())) || problem.is_some();
    ui.data_mut(|d| d.insert_temp(id, Typed(keep.then_some(text))));
    if let Some(p) = problem {
        crate::icons::marker(ui, crate::icons::ui::ERROR, &p, ui.visuals().error_fg_color);
    }
    changed
}
