//! The colour dialog (T2.13; spec UI-039): the 32 colours offered first, expandable to all
//! 256 of the palette; each shows its number and RGB on hover.

use eframe::egui;
use seized_core::color::{self, Background};
use seized_core::object::ObjectId;
use seized_core::value::Value;

use crate::i18n::I18n;
use crate::property_panel::{GridDoc, store_property};
use crate::state::AppState;

/// What a chosen colour goes to.
#[derive(Debug, Clone, PartialEq)]
pub enum ColorTarget {
    /// Property `def` of these objects of document `src`.
    Objects {
        src: GridDoc,
        objs: Vec<ObjectId>,
        def: seized_core::props::PropertyDef,
    },
    /// The colour of a layer (PDAT-016).
    Layer(i64),
}

/// Choosing a colour for `target`.
#[derive(Debug, Clone, PartialEq)]
pub struct ColorDialog {
    pub target: ColorTarget,
    pub chosen: u8,
    /// All 256 colours, not only the first 32.
    pub expanded: bool,
}

/// egui colour of palette index `index` on `bg`.
pub fn color32(index: u8, bg: Background) -> egui::Color32 {
    let [r, g, b] = color::rgb(index, bg);
    egui::Color32::from_rgb(r, g, b)
}

/// A swatch button for colour `index`, named `name` for screen readers; `selected` draws it
/// framed.
pub fn swatch(
    ui: &mut egui::Ui,
    index: u8,
    bg: Background,
    selected: bool,
    name: &str,
) -> egui::Response {
    let size = egui::vec2(18.0, 18.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let [r, g, b] = color::rgb(index, bg);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    ui.painter()
        .rect_filled(rect.shrink(2.0), 2.0, color32(index, bg));
    let frame = if selected || response.hovered() {
        ui.visuals().strong_text_color()
    } else {
        ui.visuals().weak_text_color()
    };
    ui.painter().rect_stroke(
        rect.shrink(1.0),
        2.0,
        egui::Stroke::new(1.0, frame),
        egui::StrokeKind::Inside,
    );
    response.on_hover_text(format!("{index}: RGB {r}, {g}, {b}"))
}

/// The first `count` colours, `per_row` in a row, to choose one of; true when one is chosen.
fn palette(
    ui: &mut egui::Ui,
    i: &I18n,
    (count, per_row): (u16, u16),
    bg: Background,
    chosen: &mut u8,
) -> bool {
    let mut clicked = false;
    egui::Grid::new("palette")
        .spacing(egui::vec2(2.0, 2.0))
        .show(ui, |ui| {
            for n in 0..count {
                let index = n as u8;
                let name = format!("{} {index}", i.tr("Colour"));
                if swatch(ui, index, bg, index == *chosen, &name).clicked() {
                    *chosen = index;
                    clicked = true;
                }
                if (n + 1) % per_row == 0 {
                    ui.end_row();
                }
            }
        });
    clicked
}

/// A swatch of colour `chosen` on white, named `name`, that opens the whole palette.
pub fn palette_button(ui: &mut egui::Ui, i: &I18n, chosen: &mut u8, name: &str) {
    let bg = Background::White;
    let button = swatch(ui, *chosen, bg, false, name);
    egui::Popup::menu(&button).show(|ui| {
        if palette(ui, i, (256, 16), bg, chosen) {
            ui.close();
        }
    });
}

/// The dialog's contents; true when it closes.
pub fn color_dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut ColorDialog,
) -> bool {
    let bg = Background::from_key(&state.settings.text("user.graphics.background"));
    let (count, per_row) = if d.expanded { (256u16, 16) } else { (32, 8) };
    palette(ui, i, (count, per_row), bg, &mut d.chosen);
    ui.horizontal(|ui| {
        ui.label(format!("{}: {}", i.tr("Colour"), d.chosen));
        let toggle = if d.expanded {
            "Fewer colours"
        } else {
            "More colours"
        };
        if ui.button(i.tr(toggle)).clicked() {
            d.expanded = !d.expanded;
        }
        // Special entries: the background and its inverse.
        for (index, name) in [
            (color::BACKGROUND, "Background colour"),
            (color::INVERSE, "Inverse of the background"),
        ] {
            if ui.selectable_label(d.chosen == index, i.tr(name)).clicked() {
                d.chosen = index;
            }
        }
    });
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            let value = Some(Value::Int(i64::from(d.chosen)));
            let result = match &d.target {
                ColorTarget::Objects { src, objs, def } => {
                    store_property(state, *src, objs, def, 0, value)
                }
                ColorTarget::Layer(id) => {
                    state.set_layer(*id, seized_core::format::COLOR_KEY, value)
                }
            };
            if let Err(e) = result {
                state.status = e;
            }
            true
        }
        Some(false) => true,
        None => false,
    }
}
