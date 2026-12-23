//! The properties of part placements and mounting panels (GED-080): the main tab of each in
//! the properties dialog, whose Parts, Display and Format tabs they share with components.

use crate::component_ui::{ComponentDialog, dt_rows, table_ui};
use crate::i18n::I18n;
use crate::parts_editor::PartsEditor;
use crate::state::AppState;
use seized_core::device_tag;
use seized_core::function::Representation;
use seized_core::identifier::Block;
use seized_core::object::Object;
use seized_core::panel_layout as pl;
use seized_core::symbol::Variant;

impl AppState {
    /// Part `number` (`variant`) and the macro graphic a placement of it is drawn with; none
    /// when neither the project nor the parts database holds it.
    pub(crate) fn placed_as(
        &mut self,
        number: &str,
        variant: &str,
    ) -> Option<(Object, Option<Variant>)> {
        let part = self.master_part(number, variant)?.clone();
        let graphic = pl::Apply::from_settings(&self.settings)
            .draws_macro()
            .then(|| self.part_graphic(number, variant))
            .flatten();
        Some((part, graphic))
    }
}

/// The *Part placement* tab.
pub(crate) fn placement_tab(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut ComponentDialog,
    ctx: &device_tag::Context,
    now: &[(Block, String)],
) {
    egui::Grid::new("part_placement")
        .num_columns(2)
        .show(ui, |ui| {
            dt_rows(state, ui, i, d, ctx, now);
            if pl::is_terminal_placement(&d.definition) {
                let key = seized_core::terminal::DESIGNATION_KEY;
                let l = ui.label(i.tr("Designation"));
                let mut text = crate::terminal_ui::get(d, key);
                if ui
                    .text_edit_singleline(&mut text)
                    .labelled_by(l.id)
                    .changed()
                {
                    crate::terminal_ui::set(d, key, text);
                }
                ui.end_row();
            }
            // GED-080: from the part's classification, changeable among the placements'.
            let library = seized_core::function_definitions::library();
            let name = |key: &str| library.get(key).map_or("?", |def| def.name()).to_string();
            let l = ui.label(i.tr("Function definition"));
            egui::ComboBox::from_id_salt("placement_definition")
                .width(260.0)
                .selected_text(i.tr(&name(&d.definition)))
                .show_ui(ui, |ui| {
                    for key in pl::placement_definitions() {
                        if ui
                            .selectable_label(d.definition == key, i.tr(&name(key)))
                            .clicked()
                        {
                            d.definition = key.to_string();
                        }
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
            part_row(state, ui, i, d);
            let l = ui.label(i.tr("Representation type"));
            egui::ComboBox::from_id_salt("placement_representation")
                .width(260.0)
                .selected_text(i.tr(d.representation.label()))
                .show_ui(ui, |ui| {
                    // GED-074: the same part shown again is not counted again.
                    for r in [
                        Representation::PanelLayout,
                        Representation::DetailedPanelLayout,
                    ] {
                        ui.selectable_value(&mut d.representation, r, i.tr(r.label()));
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
        });
    choose(state, ui.ctx(), i, d);
    table_ui(state, ui, i, d, "placement");
}

/// The placement's one part, and its choice.
fn part_row(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut ComponentDialog) {
    let l = ui.label(i.tr("Part"));
    ui.horizontal(|ui| {
        let part = d.parts.as_ref().and_then(|t| t.rows.first());
        ui.label(part.map_or_else(
            || "-".to_string(),
            |r| {
                if r.variant.is_empty() {
                    r.number.clone()
                } else {
                    format!("{} ({})", r.number, r.variant)
                }
            },
        ));
        if ui
            .button("…")
            .labelled_by(l.id)
            .on_hover_text(i.tr("Choose the part"))
            .clicked()
        {
            match state.parts_database() {
                Ok(_) => d.type_chooser = Some(Box::new(PartsEditor::chooser())),
                Err(e) => d.error = Some(e),
            }
        }
    });
    ui.end_row();
}

/// The part chooser: OK gives the placement the part and its definition (GED-077).
fn choose(state: &mut AppState, ctx: &egui::Context, i: &I18n, d: &mut ComponentDialog) {
    let chosen = crate::parts_editor::chooser_window(
        state,
        ctx,
        i,
        i.tr("Part selection"),
        "placement_part_chooser",
        &mut d.type_chooser,
    );
    let Some(ids) = chosen else { return };
    // Always one part, of quantity 1.
    let Some(id) = ids.first() else { return };
    state.give_placement_part(d, *id);
}

impl AppState {
    /// Gives the placement edited in `d` part `id` of the parts database.
    pub(crate) fn give_placement_part(
        &mut self,
        d: &mut ComponentDialog,
        id: seized_core::object::ObjectId,
    ) {
        let Some(mut tab) = d.parts.take() else {
            return;
        };
        tab.selected = 0;
        self.choose_parts(d.id, &mut tab, &[id]);
        // What a part gives its device belongs to the device, not to its drawing.
        tab.transfers.clear();
        d.parts = Some(tab);
        if let Some(part) = self.parts.as_ref().and_then(|db| db.session.doc.get(id)) {
            d.definition = pl::placement_definition(part);
        }
    }
}

/// The *Mounting panel* tab.
pub(crate) fn panel_tab(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut ComponentDialog,
    ctx: &device_tag::Context,
    now: &[(Block, String)],
) {
    egui::Grid::new("mounting_panel")
        .num_columns(2)
        .show(ui, |ui| {
            dt_rows(state, ui, i, d, ctx, now);
            ui.label("");
            ui.checkbox(&mut d.main, i.tr("Main function"));
            ui.end_row();
        });
    table_ui(state, ui, i, d, "mounting_panel");
}
