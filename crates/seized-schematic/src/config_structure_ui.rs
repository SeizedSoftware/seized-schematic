//! Generated discipline structures at the bottom of the project catalog (spec ECM-018,
//! ECU-053): the components of a discipline as they lie in its document, each leading to its
//! place in the project, and a component of the project leading here.

use std::path::PathBuf;

use eframe::egui;
use seized_core::config_component as cc;
use seized_core::config_discipline::Structure;
use seized_core::config_model as cm;
use seized_core::object::{Document, ObjectId};

use crate::config_workbench_ui::Ask;
use crate::state::AppState;

/// A structure as it was generated. The model changes afterwards, so it says when it is
/// about components that are gone by not showing them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shown {
    pub project: String,
    /// The text discipline, or empty for the schematic.
    pub discipline: String,
    /// The name and the image of its root (ECM-037).
    pub title: String,
    pub icon: Option<PathBuf>,
    /// The components with their depth, parents before children.
    pub rows: Vec<(ObjectId, usize)>,
    pub messages: Vec<String>,
}

impl Shown {
    pub fn rows_of(s: &Structure) -> Vec<(ObjectId, usize)> {
        let mut rows = Vec::new();
        let mut stack: Vec<(ObjectId, usize)> = s.roots.iter().rev().map(|r| (*r, 0)).collect();
        while let Some((c, depth)) = stack.pop() {
            rows.push((c, depth));
            stack.extend(s.children(c).iter().rev().map(|k| (*k, depth + 1)));
        }
        rows
    }

    /// The component as text, with its place in the project when `mechatronic`.
    fn line(doc: &Document, id: ObjectId, mechatronic: bool) -> Option<String> {
        let name = cm::name(doc.get(id)?);
        Some(if mechatronic {
            format!("{name}  [{}]", cm::absolute_name(doc, id))
        } else {
            name.to_string()
        })
    }

    /// The components as text, indented by their depth.
    pub fn lines(&self, doc: &Document) -> Vec<String> {
        self.rows
            .iter()
            .filter_map(|(id, depth)| {
                Some(format!(
                    "{}{}",
                    "    ".repeat(*depth),
                    Self::line(doc, *id, true)?
                ))
            })
            .collect()
    }
}

/// The structures shown, one per discipline.
#[derive(Debug, Clone, Default)]
pub struct StructureView {
    pub shown: Vec<Shown>,
    /// Only the discipline components' own names, without the mechatronic ones.
    pub names_only: bool,
    /// The component to scroll to.
    reveal: Option<ObjectId>,
}

impl StructureView {
    pub fn show(&mut self, s: Shown) {
        match self.shown.iter_mut().find(|x| x.discipline == s.discipline) {
            Some(x) => *x = s,
            None => self.shown.push(s),
        }
    }

    /// The structure of `discipline` (empty: the schematic) as text.
    pub fn lines(&self, doc: &Document, discipline: &str) -> Vec<String> {
        self.shown
            .iter()
            .find(|s| s.discipline == discipline)
            .map(|s| s.lines(doc))
            .unwrap_or_default()
    }

    /// The components shown, and those that contribute them.
    pub fn contributors(&self, doc: &Document) -> std::collections::HashSet<ObjectId> {
        self.shown
            .iter()
            .flat_map(|s| &s.rows)
            .flat_map(|(c, _)| [Some(*c), cc::parent_component(doc, *c)])
            .flatten()
            .collect()
    }

    /// The first shown component that is `id` or one it contributes.
    pub fn part_of(&self, doc: &Document, id: ObjectId) -> Option<ObjectId> {
        self.shown
            .iter()
            .flat_map(|s| &s.rows)
            .map(|(c, _)| *c)
            .find(|c| *c == id || cc::parent_component(doc, *c) == Some(id))
    }
}

impl AppState {
    /// Go to discipline structure (ECM-018): what component `id` contributes, in view.
    pub fn reveal_in_structure(&mut self, id: ObjectId) -> Result<(), String> {
        let w = self.workbench()?;
        let part = w
            .model
            .as_ref()
            .and_then(|m| w.structures.part_of(&m.session.doc, id))
            .ok_or("No generated structure holds it")?;
        w.structures.reveal = Some(part);
        self.select_config(part)
    }
}

/// The structures below the project catalog; `selected` stands out.
pub(crate) fn section(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    doc: &Document,
    v: &mut StructureView,
    selected: Option<ObjectId>,
    asks: &mut Vec<Ask>,
) {
    if v.shown.is_empty() {
        return;
    }
    let mut mechatronic = !v.names_only;
    ui.checkbox(&mut mechatronic, i.tr("Show mechatronic components"));
    v.names_only = !mechatronic;
    let reveal = v.reveal.take();
    for s in &v.shown {
        let title = format!(
            "{}: {} ({})",
            i.tr("Discipline structure"),
            s.title,
            s.project
        );
        let has = |id: Option<ObjectId>| s.rows.iter().any(|(c, _)| Some(*c) == id);
        egui::CollapsingHeader::new(title)
            .id_salt(("config_structure", &s.discipline))
            .default_open(true)
            .open((reveal.is_some() && has(reveal)).then_some(true))
            .show(ui, |ui| {
                if let Some(t) = s
                    .icon
                    .as_deref()
                    .and_then(|p| crate::config_form_ui::page_image(ui, p))
                {
                    ui.image((t, egui::vec2(16.0, 16.0)));
                }
                for (id, depth) in &s.rows {
                    let Some(line) = Shown::line(doc, *id, mechatronic) else {
                        continue;
                    };
                    let id = *id;
                    ui.horizontal(|ui| {
                        ui.add_space(16.0 * *depth as f32);
                        let r = ui
                            .selectable_label(selected == Some(id), line)
                            .on_hover_text(i.tr("Go to the component in the project"));
                        if reveal == Some(id) {
                            r.scroll_to_me(Some(egui::Align::Center));
                        }
                        if r.clicked() {
                            asks.push(Box::new(move |s: &mut AppState| s.select_config(id)));
                        }
                    });
                }
                for m in &s.messages {
                    ui.colored_label(ui.visuals().warn_fg_color, m);
                }
            });
    }
}
