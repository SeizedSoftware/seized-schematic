//! The filters of the integration hub (spec HWS-042): the toggle and the choice above the
//! tree, and the editor for the project's filters and the document's own unsaved one.

use eframe::egui;
use seized_core::harness_hub_views::{self as hv, Condition, Criterion, HubFilter, Join, Operator};
use seized_core::object::{Document, ObjectId};

use crate::harness_hub_ui::HubWindow;
use crate::harness_library_ui::Ask;
use crate::i18n::I18n;
use crate::state::AppState;

/// The filter editor.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Editor {
    /// The name the filter is stored under; empty: not saved.
    before: String,
    draft: HubFilter,
}

impl AppState {
    /// The project's hub filters (HWS-042).
    pub fn set_hub_filters(&mut self, filters: &[HubFilter]) -> Result<(), String> {
        let c = hv::set_filters(self.project_doc()?, filters)?;
        self.harness_project_commit("Hub filters", vec![c])
    }

    /// Filter `name` in use in the open document; empty: not activated.
    pub fn activate_hub_filter(&mut self, name: &str) -> Result<(), String> {
        let c = hv::activate(self.required_harness_document()?, name);
        self.harness_project_commit("Hub filter", vec![c])
    }

    /// Saves `f` in the place of the filter `before`, and uses it.
    fn save_hub_filter(&mut self, before: &str, f: &HubFilter) -> Result<(), String> {
        let mut all = hv::filters(self.project_doc()?);
        match all.iter_mut().find(|g| g.name == before) {
            Some(g) => *g = f.clone(),
            None => all.push(f.clone()),
        }
        let document = self.required_harness_document()?;
        let cs = vec![
            hv::set_filters(self.project_doc()?, &all)?,
            hv::activate(document, &f.name),
        ];
        self.harness_project_commit("Save filter", cs)?;
        if let Some(e) = self
            .harness_hub_window
            .as_mut()
            .and_then(|w| w.editor.as_mut())
        {
            e.before.clone_from(&f.name);
        }
        Ok(())
    }

    fn use_unsaved_hub_filter(&mut self, f: &HubFilter) -> Result<(), String> {
        let cs = hv::use_unsaved(self.required_harness_document()?, f);
        self.harness_project_commit("Hub filter", cs)
    }
}

/// A filter's name as shown: the unsaved one's is a text of the program.
fn shown<'a>(i: &'a I18n, name: &'a str) -> &'a str {
    if name == hv::NEW_FILTER {
        i.tr(hv::NEW_FILTER)
    } else {
        name
    }
}

/// The filter toggle, the filter in use and the button for the editor (HWS-041).
pub fn bar(
    ui: &mut egui::Ui,
    i: &I18n,
    (doc, document): (&Document, ObjectId),
    w: &mut HubWindow,
    ask: &mut Option<Ask>,
) {
    let active = hv::active(doc, document);
    let mut names: Vec<String> = hv::filters(doc).into_iter().map(|f| f.name).collect();
    if let Some(f) = hv::unsaved(doc, document) {
        names.push(f.name);
    }
    if let Some(f) = &active {
        w.last_filter.clone_from(&f.name);
    }
    let mut to: Option<String> = None;
    ui.horizontal(|ui| {
        let mut on = active.is_some();
        if ui
            .add_enabled(
                !names.is_empty(),
                egui::Button::selectable(on, i.tr("Filter")),
            )
            .clicked()
        {
            on = !on;
            to = Some(if !on {
                String::new()
            } else if names.contains(&w.last_filter) {
                w.last_filter.clone()
            } else {
                names[0].clone()
            });
        }
        let now = active.as_ref().map(|f| f.name.as_str());
        egui::ComboBox::from_id_salt("hub_filter")
            .width(180.0)
            .selected_text(now.map_or(i.tr("Not activated"), |n| shown(i, n)))
            .show_ui(ui, |ui| {
                for n in &names {
                    if ui
                        .selectable_label(now == Some(n.as_str()), shown(i, n))
                        .clicked()
                    {
                        to = Some(n.clone());
                    }
                }
            })
            .response
            .accessible_name(i.tr("Active filter"));
        if ui.button(i.tr("Filter editor")).clicked() {
            w.editor = Some(match &active {
                Some(f) => Editor::of(f),
                None => Editor::default(),
            });
        }
        if ui
            .button(i.tr("Refresh"))
            .on_hover_text(i.tr("Compares the source with the document again"))
            .clicked()
        {
            w.refresh();
        }
    });
    if let Some(name) = to {
        *ask = Some(Box::new(move |s: &mut AppState| {
            s.activate_hub_filter(&name)
        }));
    }
}

impl Editor {
    fn of(f: &HubFilter) -> Editor {
        let saved = f.name != hv::NEW_FILTER;
        Editor {
            before: if saved { f.name.clone() } else { String::new() },
            draft: HubFilter {
                name: if saved { f.name.clone() } else { String::new() },
                conditions: f.conditions.clone(),
            },
        }
    }
}

/// The filter editor (HWS-042).
pub fn window(
    state: &AppState,
    ctx: &egui::Context,
    i: &I18n,
    w: &mut HubWindow,
    ask: &mut Option<Ask>,
) {
    let (Some(e), Ok(doc), Some(document)) = (
        w.editor.as_mut(),
        state.project_doc(),
        state.open_harness_document_id(),
    ) else {
        return;
    };
    let filters = hv::filters(doc);
    let items = state.harness_hub_items();
    let mut open = true;
    egui::Window::new(i.tr("Filter editor"))
        .id(egui::Id::unique("harness_hub_filter"))
        .open(&mut open)
        .default_width(520.0)
        .show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                for f in &filters {
                    if ui.selectable_label(e.before == f.name, &f.name).clicked() {
                        *e = Editor::of(f);
                    }
                }
                if ui
                    .selectable_label(e.before.is_empty(), i.tr(hv::NEW_FILTER))
                    .clicked()
                {
                    *e = hv::unsaved(doc, document)
                        .map(|f| Editor::of(&f))
                        .unwrap_or_default();
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Name")).id;
                ui.add(crate::widgets::text_field(&mut e.draft.name, 220.0))
                    .labelled_by(l);
            });
            conditions(ui, i, doc, &items, &mut e.draft.conditions);
            ui.separator();
            ui.horizontal(|ui| {
                let named = !e.draft.name.trim().is_empty();
                if ui
                    .add_enabled(named, egui::Button::new(i.tr("Save")))
                    .clicked()
                {
                    let (before, f) = (e.before.clone(), e.draft.clone());
                    *ask = Some(Box::new(move |s: &mut AppState| {
                        s.save_hub_filter(&before, &f)
                    }));
                }
                if ui
                    .button(i.tr("Use without saving"))
                    .on_hover_text(i.tr("Stays with the open document until it is saved"))
                    .clicked()
                {
                    let f = e.draft.clone();
                    *ask = Some(Box::new(move |s: &mut AppState| {
                        s.use_unsaved_hub_filter(&f)
                    }));
                }
                if ui
                    .add_enabled(!e.before.is_empty(), egui::Button::new(i.tr("Delete")))
                    .clicked()
                {
                    let mut all = filters.clone();
                    all.retain(|f| f.name != e.before);
                    *e = Editor::default();
                    *ask = Some(Box::new(move |s: &mut AppState| s.set_hub_filters(&all)));
                }
            });
        });
    if !open {
        w.editor = None;
    }
}

/// The conditions of a filter, each joined to the ones before by And or Or.
pub fn conditions(
    ui: &mut egui::Ui,
    i: &I18n,
    doc: &Document,
    items: &[seized_core::harness_hub::Item],
    all: &mut Vec<Condition>,
) {
    let mut gone = None;
    for (k, c) in all.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            if k > 0 {
                let word = |j| if j == Join::And { "And" } else { "Or" };
                egui::ComboBox::from_id_salt(("hub_join", k))
                    .width(50.0)
                    .selected_text(i.tr(word(c.join)))
                    .show_ui(ui, |ui| {
                        for j in [Join::And, Join::Or] {
                            ui.selectable_value(&mut c.join, j, i.tr(word(j)));
                        }
                    })
                    .response
                    .accessible_name(i.tr("Joined by"));
            }
            egui::ComboBox::from_id_salt(("hub_criterion", k))
                .selected_text(i.tr(c.criterion.label()))
                .show_ui(ui, |ui| {
                    for x in Criterion::ALL {
                        ui.selectable_value(&mut c.criterion, x, i.tr(x.label()));
                    }
                })
                .response
                .accessible_name(i.tr("Criterion"));
            egui::ComboBox::from_id_salt(("hub_operator", k))
                .selected_text(i.tr(c.operator.label()))
                .show_ui(ui, |ui| {
                    for x in Operator::ALL {
                        ui.selectable_value(&mut c.operator, x, i.tr(x.label()));
                    }
                })
                .response
                .accessible_name(i.tr("Operator"));
            if c.operator.compares() {
                value(ui, i, doc, items, k, c);
            }
            if ui.small_button(i.tr("Remove")).clicked() {
                gone = Some(k);
            }
        });
    }
    if let Some(k) = gone {
        all.remove(k);
    }
    if crate::widgets::add_button(ui, i.tr("Add condition"), true) {
        all.push(Condition::new(
            Join::And,
            Criterion::WireHarness,
            Operator::IsNotBlank,
            "",
        ));
    }
}

/// The value a condition compares with: a state or type is chosen, a name can be typed too.
fn value(
    ui: &mut egui::Ui,
    i: &I18n,
    doc: &Document,
    items: &[seized_core::harness_hub::Item],
    k: usize,
    c: &mut Condition,
) {
    let of_program = matches!(c.criterion, Criterion::State | Criterion::Type);
    let named = |v: &str| {
        if of_program {
            i.tr(v).to_string()
        } else {
            v.to_string()
        }
    };
    if !of_program {
        ui.add(crate::widgets::text_field(&mut c.value, 120.0))
            .accessible_name(i.tr("Value"));
    }
    egui::ComboBox::from_id_salt(("hub_value", k))
        .width(if of_program { 150.0 } else { 20.0 })
        .selected_text(if of_program {
            named(&c.value)
        } else {
            String::new()
        })
        .show_ui(ui, |ui| {
            for v in hv::values(doc, items, c.criterion) {
                let label = named(&v);
                ui.selectable_value(&mut c.value, v, label);
            }
        })
        .response
        .accessible_name(i.tr("Values"));
}
