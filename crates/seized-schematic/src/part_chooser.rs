//! Picking one part of the parts database for a field of a dialog.

use eframe::egui;

use crate::i18n::I18n;
use crate::parts_editor::PartsEditor;
use crate::state::AppState;

/// Opens the chooser `open`; refused without a parts database.
pub fn open(state: &mut AppState, open: &mut Option<Box<PartsEditor>>) -> Result<(), String> {
    state.parts_database()?;
    *open = Some(Box::new(PartsEditor::chooser()));
    Ok(())
}

/// The part selection window while `open` holds one: the number and variant of the part
/// picked, once OK or a double-click closes it.
pub fn window(
    state: &mut AppState,
    ctx: &egui::Context,
    i: &I18n,
    open: &mut Option<Box<PartsEditor>>,
) -> Option<(String, String)> {
    let mut ed = open.take()?;
    let mut answer = None;
    egui::Window::new(i.tr("Part selection"))
        .id(egui::Id::unique("part_chooser"))
        .default_size([520.0, 520.0])
        .show(ctx, |ui| {
            crate::parts_editor::toolbar(state, ui, i, &mut ed);
            ui.separator();
            crate::parts_editor::navigation(state, ui, i, &mut ed);
            ui.separator();
            answer = crate::parts_editor::chooser_ok_cancel(ui, i, &mut ed);
        });
    match answer {
        Some(true) => {
            let id = state.parts_chosen(&ed).first().copied()?;
            let part = seized_core::parts::Part(state.parts.as_ref()?.session.doc.get(id)?);
            Some((part.number().to_string(), part.variant().to_string()))
        }
        Some(false) => None,
        None => {
            *open = Some(ed);
            None
        }
    }
}
