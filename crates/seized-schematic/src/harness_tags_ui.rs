//! The editor of templates put together from formulas (spec HDOC-070, HDOC-071, HDOC-072):
//! the names of tree rows and the property tags of the integration hub. Tags and separators
//! stand in a list, in the order shown; the handle drags one to another place.

use eframe::egui;
use seized_core::formula::{Formula, Opener, Type};
use seized_core::harness_tags::{Piece, Template};

use crate::i18n::I18n;

/// A template being edited.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Draft {
    pub template: Template,
    /// The formula being edited, of that piece.
    formula: Option<(usize, Formula)>,
}

impl Draft {
    pub fn new(template: Template) -> Draft {
        Draft {
            template,
            formula: None,
        }
    }

    /// Whether a formula is open: what is around the editor waits for it.
    pub fn busy(&self) -> bool {
        self.formula.is_some()
    }
}

/// The text a button for `t` shows.
pub fn caption(i: &I18n, t: Option<&Template>) -> String {
    t.map_or_else(|| i.tr("Object's name").to_string(), Template::describe)
}

/// The pieces of `d`; its formulas read what `opener` offers. `coloured`: tags have colours.
pub fn pieces(ui: &mut egui::Ui, i: &I18n, opener: Opener, coloured: bool, d: &mut Draft) {
    let mut moved = None;
    let mut gone = None;
    let last = d.template.0.len().saturating_sub(1);
    for (k, p) in d.template.0.iter_mut().enumerate() {
        let id = egui::Id::unique(("template_piece", k));
        let row = ui.horizontal(|ui| {
            ui.dnd_drag_source(id, k, |ui| ui.label("☰"))
                .response
                .on_hover_text(i.tr("Drag to another place"));
            match p {
                Piece::Tag { formula, color } => {
                    if ui.button(formula.describe()).clicked() {
                        d.formula = Some((k, formula.clone()));
                    }
                    if coloured {
                        let l = ui.label(i.tr("Colour")).id;
                        ui.add(crate::widgets::text_field(color, 70.0))
                            .labelled_by(l);
                    }
                }
                Piece::Separator { text, hide } => {
                    let l = ui.label(i.tr("Separator")).id;
                    ui.add(crate::widgets::text_field(text, 60.0))
                        .labelled_by(l);
                    ui.checkbox(hide, i.tr("Hide beside empty values"));
                }
            }
            for (label, to, on) in [
                ("Forward", k.wrapping_sub(1), k > 0),
                ("Backward", k + 1, k < last),
            ] {
                if ui
                    .add_enabled(on, egui::Button::new(i.tr(label)).small())
                    .clicked()
                {
                    moved = Some((k, to));
                }
            }
            if ui.small_button(i.tr("Remove")).clicked() {
                gone = Some(k);
            }
        });
        if let Some(from) = row.response.dnd_release_payload::<usize>() {
            moved = Some((*from, k));
        }
    }
    if let Some((from, to)) = moved.filter(|(a, b)| a != b) {
        let p = d.template.0.remove(from);
        d.template.0.insert(to, p);
        d.formula = None;
    }
    if let Some(k) = gone {
        d.template.0.remove(k);
        d.formula = None;
    }
    ui.horizontal(|ui| {
        if crate::widgets::add_button(ui, i.tr("Add property"), true) {
            d.formula = Some((d.template.0.len(), Formula::default()));
        }
        if ui.button(i.tr("Add separator")).clicked() {
            d.template.0.push(Piece::Separator {
                text: " ".into(),
                hide: true,
            });
        }
    });
    if let Some((k, f)) = &mut d.formula {
        match crate::formula_ui::editor(ui, i, opener, f, Type::Text) {
            Some(true) => {
                let (k, f) = (*k, f.clone());
                match d.template.0.get_mut(k) {
                    Some(Piece::Tag { formula, .. }) => *formula = f,
                    _ => d.template.0.push(Piece::Tag {
                        formula: f,
                        color: String::new(),
                    }),
                }
                d.formula = None;
            }
            Some(false) => d.formula = None,
            None => {}
        }
    }
}

/// [`pieces`] with Apply and Cancel: whether the draft is taken, once one is pressed.
pub fn editor(ui: &mut egui::Ui, i: &I18n, opener: Opener, d: &mut Draft) -> Option<bool> {
    pieces(ui, i, opener, false, d);
    if d.busy() {
        return None;
    }
    ui.horizontal(|ui| {
        if ui.button(i.tr("Apply")).clicked() {
            Some(true)
        } else {
            ui.button(i.tr("Cancel")).clicked().then_some(false)
        }
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use seized_core::formula::Step;

    #[test]
    fn a_name_is_put_together_from_a_text_and_a_separator_and_reordered() {
        // HDOC-070, HDOC-071: tags, separators, order.
        #[derive(Default)]
        struct S {
            d: Draft,
            done: Option<bool>,
        }
        let i = I18n::new("en");
        let mut h = Harness::builder().with_size([800.0, 400.0]).build_ui_state(
            move |ui: &mut egui::Ui, s: &mut S| {
                let done = editor(ui, &i, Opener::Symbol, &mut s.d);
                s.done = s.done.or(done);
            },
            S::default(),
        );
        h.run();
        h.get_by_label("Add property").click();
        h.run();
        h.get_by_label("Text").focus();
        h.run();
        h.get_by_label("Text").type_text("Plug");
        h.run();
        h.get_by_label("Constant").click();
        h.run();
        // The formula's own Apply: the template's waits for it.
        h.get_by_label("Apply").click();
        h.run();
        h.get_by_label("Add separator").click();
        h.run();
        let backward: Vec<_> = h.get_all_by_label("Backward").collect();
        backward[0].click();
        drop(backward);
        h.run();
        h.get_by_label("Apply").click();
        h.run();
        assert_eq!(h.state().done, Some(true));
        let p = &h.state().d.template.0;
        assert!(matches!(&p[0], Piece::Separator { hide: true, .. }));
        let Piece::Tag { formula, .. } = &p[1] else {
            panic!("a tag")
        };
        assert_eq!(formula.steps, [Step::Text("Plug".into())]);
    }
}
