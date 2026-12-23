//! Structure box properties (T3.11, T3.13; spec EDT-029, EDT-031): the structure
//! identifiers a box sets, picked from the project's identifiers or typed, its displayed DT
//! (the ones differing from its page) and its full DT; with extended reference
//! identification also each block complete with the boxes above. Several boxes edit
//! together: a field left empty keeps each box's value. OK applies them as one step; the
//! components inside follow (ADR-0021).

use crate::i18n::I18n;
use crate::state::{AppState, Dialog};
use eframe::egui;
use seized_core::boxes;
use seized_core::command::Change;
use seized_core::identifier::Block;
use seized_core::object::ObjectId;
use seized_core::value::Value;

/// The dialog's state.
#[derive(Debug, Clone, PartialEq)]
pub struct StructureBoxDialog {
    /// The boxes edited, the one opened first.
    pub ids: Vec<ObjectId>,
    /// The identifiers as edited, one per structure block (and the product aspect while it
    /// structures, ADR-0024). With several boxes a value they do not share starts empty.
    pub blocks: Vec<(Block, String)>,
    /// The page's identifiers, which the box need not repeat.
    pub page: Vec<(Block, String)>,
    /// The identifiers of the structure boxes around the first box (EDT-031's complete
    /// column, with extended reference identification).
    pub above: Vec<(Block, String)>,
}

impl AppState {
    /// Opens the identifiers of structure box `id`, with the other structure boxes selected
    /// beside it (EDT-031: multiple selection).
    pub fn open_structure_box(&mut self, id: ObjectId) {
        let completion = self.completion();
        let selected: Vec<ObjectId> = self
            .element_selection
            .page
            .map(|p| self.selected_elements(p))
            .unwrap_or_default()
            .into_iter()
            .filter(|o| o.class == boxes::STRUCTURE_BOX_CLASS)
            .map(|o| o.id)
            .collect();
        let ids: Vec<ObjectId> = if selected.contains(&id) {
            std::iter::once(id)
                .chain(selected.into_iter().filter(|o| *o != id))
                .collect()
        } else {
            vec![id]
        };
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return;
        };
        let chosen: Vec<&seized_core::object::Object> = ids
            .iter()
            .filter_map(|id| doc.get(*id))
            .filter(|o| o.class == boxes::STRUCTURE_BOX_CLASS)
            .collect();
        let Some(first) = chosen.first() else {
            return;
        };
        let page = seized_core::device_tag::Context::of_page(first.parent.and_then(|p| doc.get(p)));
        let mut keys: Vec<Block> = boxes::structure_blocks(first)
            .into_iter()
            .map(|(b, _)| b)
            .collect();
        // ADR-0024: with the product aspect structuring, the box passes on a product aspect.
        if completion.inheritance.product_aspect {
            keys.push(Block::Device);
        }
        let blocks = keys
            .into_iter()
            .map(|b| {
                let v = first.text(b.key());
                let shared = chosen.iter().all(|o| o.text(b.key()) == v);
                (b, if shared { v.to_string() } else { String::new() })
            })
            .collect();
        let above = boxes::context(doc, first, &completion).blocks;
        self.dialog = Some(Dialog::StructureBox(StructureBoxDialog {
            ids: chosen.iter().map(|o| o.id).collect(),
            blocks,
            page: page.blocks,
            above,
        }));
    }

    /// Applies the dialog's identifiers to its boxes, one step; the components inside
    /// follow. With several boxes an empty field changes nothing.
    pub fn apply_structure_box(&mut self, d: &StructureBoxDialog) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let first = doc
            .get(*d.ids.first().ok_or("no box")?)
            .ok_or("the box no longer exists")?;
        let page = first.parent.ok_or("the box is not on a page")?;
        let several = d.ids.len() > 1;
        let mut changes: Vec<Change> = Vec::new();
        for id in &d.ids {
            let Some(o) = doc.get(*id) else {
                continue;
            };
            changes.extend(
                d.blocks
                    .iter()
                    .filter(|(_, v)| !(several && v.trim().is_empty()))
                    .filter(|(b, v)| o.text(b.key()) != v.trim())
                    .map(|(b, v)| Change::SetProp {
                        id: *id,
                        key: b.key().into(),
                        slot: 0,
                        value: (!v.trim().is_empty()).then(|| Value::Text(v.trim().to_string())),
                    }),
            );
        }
        let label = self.i18n.tr("Structure box").to_string();
        self.commit_on_page(page, label, changes)
    }
}

/// Show the dialog; true when it closes.
pub fn dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut StructureBoxDialog,
) -> bool {
    let syntax = state.page_structure.syntax.clone();
    let extended = state.completion().inheritance.extended;
    // An identifier picked in the identifier picker (PDAT-013) fills its row.
    if let Some((block, value)) = state.picked_identifier.take() {
        match d.blocks.iter_mut().find(|(b, _)| *b == block) {
            Some((_, v)) => *v = value,
            None => state.picked_identifier = Some((block, value)),
        }
    }
    if d.ids.len() > 1 {
        ui.weak(format!(
            "{} {}",
            d.ids.len(),
            i.tr("structure boxes: an empty field keeps each box's value")
        ));
    }
    egui::Grid::new("structure_box")
        .num_columns(if extended { 4 } else { 3 })
        .show(ui, |ui| {
            // EDT-031: the displayed DT shows only what differs from the page.
            let shown = syntax.format_blocks(
                d.blocks
                    .iter()
                    .filter(|(b, v)| {
                        !v.trim().is_empty()
                            && d.page
                                .iter()
                                .find(|(k, _)| k == b)
                                .is_none_or(|(_, p)| p != v.trim())
                    })
                    .map(|(b, v)| (*b, v.trim())),
            );
            ui.label(i.tr("Displayed DT"));
            ui.label(shown);
            ui.end_row();
            let full = syntax.format_blocks(d.blocks.iter().map(|(b, v)| {
                let own = v.trim();
                let page = d
                    .page
                    .iter()
                    .find(|(k, _)| k == b)
                    .map_or("", |(_, p)| p.as_str());
                (*b, if own.is_empty() { page } else { own })
            }));
            ui.label(i.tr("Full DT"));
            ui.weak(full);
            ui.end_row();
            for (b, v) in &mut d.blocks {
                let l = ui.label(format!("{} ({})", i.tr(b.label()), syntax.sign(*b)));
                ui.text_edit_singleline(v).labelled_by(l.id);
                // The product aspect has no identifier table to pick from.
                if *b == Block::Device {
                    ui.label("");
                } else if ui
                    .small_button("…")
                    .labelled_by(l.id)
                    .on_hover_text(i.tr("Select an identifier of this project"))
                    .clicked()
                {
                    state.identifier_picker = Some(crate::filter_ui::IdentifierPicker::new(*b));
                }
                // EDT-031: with extended reference identification, the block complete with
                // the structure boxes above.
                if extended {
                    let above = d
                        .above
                        .iter()
                        .find(|(k, _)| k == b)
                        .map_or("", |(_, a)| a.as_str());
                    let own = v.trim();
                    let complete = match (above.is_empty(), own.is_empty()) {
                        (_, true) => above.to_string(),
                        (true, false) => own.to_string(),
                        (false, false) => format!("{above}{}{own}", syntax.separator(*b)),
                    };
                    ui.weak(syntax.format_blocks([(*b, complete.as_str())]));
                }
                ui.end_row();
            }
        });
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            if let Err(e) = state.apply_structure_box(d) {
                state.status = e;
            }
            true
        }
        Some(false) => true,
        None => false,
    }
}
