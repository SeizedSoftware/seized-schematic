//! The formula editor (ADR-0163; spec HDOC-017): the chain shown step by step, clicking a
//! step drops everything after it; the next step is picked among those taking the chain's
//! type: sources first (a property of a scope, a free property, a constant, in bill of
//! materials), then converters (to text, prefix, suffix, equals, one of a list, one text for
//! yes and another for no). What opened the editor decides which properties there are. Apply
//! is offered once the chain ends in the type its place needs: text for a text, Boolean for
//! a visibility, a number for a line thickness (HPRT-039).

use eframe::egui;
use seized_core::formula::{Formula, Opener, Scope, Step, Type};
use seized_core::value::ValueType;

use crate::widgets::text_field;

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
    /// The texts for yes and for no.
    choice: [String; 2],
}

/// The editor for formula `f`, opened from `opener`, whose chain must end in `want`.
/// `Some(true)`: Apply; `Some(false)`: Cancel.
pub fn editor(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    opener: Opener,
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
                if at != Some(Type::Bool) {
                    let l = ui.label(i.tr("Text")).id;
                    ui.add(text_field(&mut p.literal, 100.0)).labelled_by(l);
                }
                let lit = p.literal.clone();
                let mut add = |s: Step| {
                    let _ = f.push(s);
                };
                match at {
                    None => {
                        // Sources.
                        let offers = opener.offers();
                        egui::ComboBox::from_id_salt("formula_scope")
                            .selected_text(i.tr(offers[p.scope].0.label()))
                            .show_ui(ui, |ui| {
                                for (k, (s, _)) in offers.iter().enumerate() {
                                    ui.selectable_value(&mut p.scope, k, i.tr(s.label()));
                                }
                            })
                            .response
                            .accessible_name(i.tr("Property of"));
                        let (scope, class) = offers[p.scope];
                        let defs: Vec<_> = seized_core::props::PropertyRegistry::shared()
                            .listed(class)
                            .collect();
                        egui::ComboBox::from_id_salt("formula_key")
                            .selected_text(
                                defs.iter()
                                    .find(|d| d.key == p.key)
                                    .map_or("", |d| d.name.as_str()),
                            )
                            .show_ui(ui, |ui| {
                                for d in &defs {
                                    ui.selectable_value(&mut p.key, d.key.clone(), &d.name);
                                }
                            })
                            .response
                            .accessible_name(i.tr("Property"));
                        if ui.button(i.tr("Property")).clicked()
                            && let Some(d) = defs.iter().find(|d| d.key == p.key)
                        {
                            add(Step::Property {
                                scope,
                                key: d.key.clone(),
                                name: d.name.clone(),
                                // The electrical project's values are kept as texts.
                                ty: if scope == Scope::Platform {
                                    Type::Text
                                } else {
                                    type_of(d.value_type)
                                },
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
                        if t != Type::Bool {
                            if ui.button(i.tr("Equals")).clicked() {
                                add(Step::Equals(lit.clone()));
                            }
                            let rows: Vec<String> = lit
                                .split(';')
                                .map(|r| r.trim().to_string())
                                .filter(|r| !r.is_empty())
                                .collect();
                            if ui
                                .add_enabled(!rows.is_empty(), egui::Button::new(i.tr("Is one of")))
                                .on_hover_text(i.tr(
                                    "The rows are separated by semicolons; a color is found under each of its names",
                                ))
                                .clicked()
                            {
                                add(Step::AnyOf(rows));
                            }
                        } else {
                            for (k, label) in ["Text for yes", "Text for no"].iter().enumerate() {
                                let l = ui.label(i.tr(label)).id;
                                ui.add(text_field(&mut p.choice[k], 70.0)).labelled_by(l);
                            }
                            if ui.button(i.tr("Choose text")).clicked() {
                                let [yes, no] = p.choice.clone();
                                add(Step::Choose { yes, no });
                            }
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

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn black_or_green_becomes_white_text_and_the_rest_black() {
        // HPRT-039 example 2, put together in the editor.
        #[derive(Default)]
        struct S {
            f: Formula,
            done: Option<bool>,
        }
        let start = Formula {
            steps: vec![Step::Text("GN".into())],
        };
        let i = crate::i18n::I18n::new("en");
        let mut h = Harness::builder().with_size([700.0, 300.0]).build_ui_state(
            move |ui: &mut egui::Ui, s: &mut S| {
                let done = editor(ui, &i, Opener::WireSymbol, &mut s.f, Type::Text);
                s.done = s.done.or(done);
            },
            S {
                f: start,
                done: None,
            },
        );
        h.run();
        let fill = |h: &mut Harness<'_, S>, label: &str, text: &str| {
            h.get_by_label(label).focus();
            h.run();
            h.get_by_label(label).type_text(text);
            h.run();
        };
        fill(&mut h, "Text", "black; GN");
        h.get_by_label("Is one of").click();
        h.run();
        fill(&mut h, "Text for yes", "WH");
        fill(&mut h, "Text for no", "BK");
        h.get_by_label("Choose text").click();
        h.run();
        h.get_by_label("Apply").click();
        h.run();
        assert_eq!(h.state().done, Some(true));
        let steps = &h.state().f.steps;
        assert_eq!(steps[1], Step::AnyOf(vec!["black".into(), "GN".into()]));
        let (yes, no) = ("WH".to_string(), "BK".to_string());
        assert_eq!(steps[2], Step::Choose { yes, no });
    }
}
