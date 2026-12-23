//! The formula editor (ADR-0163; spec HDOC-017): the chain shown step by step, clicking a
//! step drops everything after it; the next step is picked among those taking the chain's
//! type: sources first (a property of a scope, a free property, a constant, in bill of
//! materials), then converters (to text, prefix, suffix, equals). Apply is offered once the
//! chain ends in the type its place needs: text for a text, Boolean for a visibility, a
//! number for a line thickness (HPRT-039).

use eframe::egui;
use seized_core::formula::{Formula, Scope, Step, Type};
use seized_core::object::Document;
use seized_core::value::ValueType;

/// The class whose properties a scope offers.
fn class_of(scope: Scope) -> &'static str {
    match scope {
        Scope::Object => seized_core::props::class::TEXT,
        Scope::Part => seized_core::parts::CLASS,
        Scope::Document => seized_core::harness_project::DOCUMENT_CLASS,
        Scope::Project => seized_core::props::class::PROJECT,
    }
}

fn type_of(t: ValueType) -> Type {
    match t {
        ValueType::Bool => Type::Bool,
        ValueType::Int | ValueType::Dec | ValueType::Quantity(_) | ValueType::Coord => Type::Number,
        _ => Type::Text,
    }
}

/// What the editor remembers between frames.
#[derive(Clone, Default)]
struct Pending {
    scope: usize,
    key: String,
    literal: String,
}

/// The editor for formula `f`, whose chain must end in `want`. `Some(true)`: Apply;
/// `Some(false)`: Cancel.
pub fn editor(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    _doc: &Document,
    f: &mut Formula,
    want: Type,
) -> Option<bool> {
    let id = egui::Id::unique("formula_editor_pending");
    let mut p: Pending = ui.data_mut(|d| d.get_temp(id)).unwrap_or_default();
    let mut out = None;
    egui::CollapsingHeader::new(i.tr("Formula"))
        .default_open(true)
        .show(ui, |ui| {
            // The chain; a click keeps that step and drops the rest (HDOC-017).
            ui.horizontal_wrapped(|ui| {
                let mut cut = None;
                for (k, s) in f.steps.iter().enumerate() {
                    if ui.button(s.describe()).clicked() {
                        cut = Some(k);
                    }
                }
                if let Some(k) = cut {
                    f.truncate(k);
                }
                if !f.steps.is_empty()
                    && ui.small_button("⟲").on_hover_text(i.tr("Clear")).clicked()
                {
                    f.steps.clear();
                }
            });
            let at = f.output().ok().flatten();
            ui.horizontal_wrapped(|ui| {
                ui.label(i.tr("Text"));
                ui.add(egui::TextEdit::singleline(&mut p.literal).desired_width(100.0));
                let lit = p.literal.clone();
                let mut add = |s: Step| {
                    let _ = f.push(s);
                };
                match at {
                    None => {
                        // Sources.
                        egui::ComboBox::from_id_salt("formula_scope")
                            .selected_text(i.tr(Scope::ALL[p.scope].label()))
                            .show_ui(ui, |ui| {
                                for (k, s) in Scope::ALL.iter().enumerate() {
                                    ui.selectable_value(&mut p.scope, k, i.tr(s.label()));
                                }
                            });
                        let scope = Scope::ALL[p.scope];
                        let defs: Vec<_> = seized_core::props::PropertyRegistry::shared()
                            .listed(class_of(scope))
                            .collect();
                        egui::ComboBox::from_id_salt("formula_key")
                            .selected_text(p.key.clone())
                            .show_ui(ui, |ui| {
                                for d in &defs {
                                    ui.selectable_value(&mut p.key, d.key.clone(), &d.name);
                                }
                            });
                        if ui.button(i.tr("Property")).clicked()
                            && let Some(d) = defs.iter().find(|d| d.key == p.key)
                        {
                            add(Step::Property {
                                scope,
                                key: d.key.clone(),
                                name: d.name.clone(),
                                ty: type_of(d.value_type),
                            });
                        }
                        if ui.button(i.tr("Free property")).clicked() && !lit.is_empty() {
                            add(Step::Free(lit.clone()));
                        }
                        if ui.button(i.tr("Constant")).clicked() {
                            add(Step::Text(lit.clone()));
                        }
                        if ui.button(i.tr("In bill of materials")).clicked() {
                            add(Step::InBom);
                        }
                    }
                    Some(t) => {
                        // Converters taking the chain's type.
                        if t != Type::Text && ui.button(i.tr("To text")).clicked() {
                            add(Step::ToText);
                        }
                        if t == Type::Text {
                            if ui.button(i.tr("Prefix")).clicked() {
                                add(Step::Prefix(lit.clone()));
                            }
                            if ui.button(i.tr("Suffix")).clicked() {
                                add(Step::Suffix(lit.clone()));
                            }
                        }
                        if ui.button(i.tr("Equals")).clicked() {
                            add(Step::Equals(lit.clone()));
                        }
                    }
                }
            });
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(f.complete(want), egui::Button::new(i.tr("Apply")))
                    .clicked()
                {
                    out = Some(true);
                }
                if ui.button(i.tr("Cancel")).clicked() {
                    out = Some(false);
                }
            });
        });
    ui.data_mut(|d| d.insert_temp(id, p));
    out
}
