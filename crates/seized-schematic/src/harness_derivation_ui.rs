//! Symbol derivation (T14.25; spec HPRT-045): the dialog over a library part's 2D window. The
//! part's 3D window on the left is turned, zoomed and fitted like any 3D view, and what it
//! shows is what the symbol shows; Update draws the symbol on the right; Derive puts it into
//! the window, merged, whether it was looked at before or not.

use eframe::egui;
use seized_core::format::{Choice, LineType};
use seized_core::harness_symbol::{self as hs, Derivation, LineStyle};
use seized_core::harness_window3d as w3;
use seized_core::object::ObjectId;
use seized_geom::view3d::{Mesh, Viewpoint};
use seized_geom::{Point, projection::Basis};

use crate::harness_library_ui::Ask;
use crate::harness_window2d_ui::Window2d;
use crate::i18n::I18n;
use crate::state::AppState;
use crate::viewport3d::Viewport3d;

/// The dialog's state.
#[derive(Default)]
pub struct DerivationDialog {
    pub options: Derivation,
    pub view: Viewport3d,
    /// The library's revision the 3D preview shows, and whether it shows hidden objects.
    shows: Option<(u64, bool)>,
    /// The 2D preview, and the options it was made with.
    preview: Option<(Derivation, Vec<Vec<Point>>)>,
    error: Option<String>,
}

/// The views to start from: the 3D preview turns freely from there.
const VIEWS: [(&str, Viewpoint); 3] = [
    ("Top", Viewpoint::Top),
    ("Front", Viewpoint::Front),
    ("Side", Viewpoint::Right),
];
const COLOR: [f32; 4] = [0.6, 0.62, 0.66, 1.0];

impl AppState {
    /// Derives the symbol of the open 2D window's part into the window with options `d`.
    pub fn derive_window2d(&mut self, d: &Derivation) -> Result<ObjectId, String> {
        let w = self.harness_w2d.as_ref().ok_or("No 2D window is open")?;
        let (g, cs) = hs::derive(self.library_doc()?, w.part, w.window, d)?;
        self.library_commit("Symbol derivation", cs)?;
        self.select_window2d([g]);
        Ok(g)
    }
}

/// The dialog, while open.
pub fn window(
    state: &AppState,
    ctx: &egui::Context,
    i: &I18n,
    w: &mut Window2d,
    asks: &mut Vec<Ask>,
) {
    let Some(mut d) = w.derivation.take() else {
        return;
    };
    let Ok(doc) = state.library_doc() else { return };
    let part = w.part;
    let want = Some((doc.revision(), !d.options.respect_visibility));
    if d.shows != want {
        if d.shows.is_none() {
            d.view.open(part);
            d.view.go_to(Viewpoint::Top.view(), false);
        }
        let meshes: Vec<Mesh> = hs::bodies(doc, part, COLOR, !d.options.respect_visibility)
            .into_iter()
            .map(|(_, m)| m)
            .collect();
        d.view.axis_length = w3::extent(&meshes).max(5.0) * 0.8;
        d.view.set_items(Vec::new(), meshes, Vec::new());
        d.view.fit_all();
        d.shows = want;
    }
    let mut open = true;
    let mut derive = false;
    egui::Window::new(i.tr("Symbol derivation"))
        .id(egui::Id::unique("harness_symbol_derivation"))
        .open(&mut open)
        .default_size([780.0, 520.0])
        .show(ctx, |ui| {
            egui::Panel::bottom("derivation_options").show(ui, |ui| {
                options(ui, i, state, &mut d.options);
                ui.horizontal(|ui| {
                    if ui.button(i.tr("Update")).clicked() {
                        d.options.basis = Basis::from_view(d.view.camera.view);
                        let shapes = hs::project(doc, part, &d.options);
                        let lines = shapes.iter().flat_map(|(s, _)| s.flatten(0.1)).collect();
                        d.preview = Some((d.options.clone(), lines));
                    }
                    derive = ui.button(i.tr("Derive")).clicked();
                    if let Some(e) = &d.error {
                        ui.colored_label(ui.visuals().warn_fg_color, i.tr(e));
                    }
                });
            });
            egui::Panel::right("derivation_preview")
                .default_size(360.0)
                .show(ui, |ui| {
                    ui.strong(i.tr("2D symbol"));
                    let now = Basis::from_view(d.view.camera.view);
                    let made = d.preview.as_ref();
                    let current = made.is_some_and(|(o, _)| {
                        let mut o = o.clone();
                        let turned = o.basis != now;
                        o.basis = d.options.basis;
                        !turned && o == d.options
                    });
                    if !current {
                        ui.weak(i.tr("Update shows the symbol as it is set now"));
                    }
                    let size = ui.available_size();
                    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                    let lines = made.map_or(&[][..], |(_, l)| l);
                    crate::harness_preview_ui::draw(ui, rect, lines);
                });
            egui::CentralPanel::default().show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (name, v) in VIEWS {
                        if ui.small_button(i.tr(name)).clicked() {
                            d.view.go_to(v.view(), false);
                        }
                    }
                    if ui.small_button(i.tr("Fit")).clicked() {
                        d.view.fit_all();
                    }
                });
                d.view.ui(ui, &state.settings, i);
            });
        });
    if derive {
        let mut o = d.options.clone();
        o.basis = Basis::from_view(d.view.camera.view);
        asks.push(Box::new(move |s: &mut AppState| {
            let done = s.derive_window2d(&o);
            // It closes once the symbol is there; what is wrong is said where it is set.
            if let Some(w) = &mut s.harness_w2d {
                match done {
                    Ok(_) => w.derivation = None,
                    Err(e) => {
                        if let Some(d) = &mut w.derivation {
                            d.error = Some(e);
                        }
                    }
                }
            }
            Ok(())
        }));
    }
    if open {
        w.derivation = Some(d);
    }
}

/// Which lines are drawn and how, and what is shown besides the body.
fn options(ui: &mut egui::Ui, i: &I18n, state: &AppState, d: &mut Derivation) {
    let bg =
        seized_core::color::Background::from_key(&state.settings.text("user.graphics.background"));
    egui::Grid::new("derivation_lines").show(ui, |ui| {
        let (visible, hidden) = (Derivation::default().visible, LineStyle::HIDDEN);
        for (style, label, new) in [
            (&mut d.visible, "Visible lines", visible),
            (&mut d.hidden, "Hidden lines", Some(hidden)),
        ] {
            let mut on = style.is_some();
            if ui.checkbox(&mut on, i.tr(label)).changed() {
                *style = if on { new } else { None };
            }
            if let Some(s) = style {
                let name = format!("{}: {}", i.tr(label), i.tr("Color"));
                crate::harness_display_ui::color(ui, i, bg, &mut s.color, &name);
                let name = format!("{}: {}", i.tr(label), i.tr("Line type"));
                egui::ComboBox::from_id_salt(("derivation_line_type", label))
                    .selected_text(i.tr(LineType::from_code(s.line_type).name()))
                    .show_ui(ui, |ui| {
                        for t in LineType::ALL {
                            ui.selectable_value(&mut s.line_type, t.code(), i.tr(t.name()));
                        }
                    })
                    .response
                    .accessible_name(name);
                ui.add(
                    egui::DragValue::new(&mut s.width)
                        .range(0.0..=5.0)
                        .speed(0.01)
                        .suffix(" mm"),
                )
                .accessible_name(format!(
                    "{}: {}",
                    i.tr(label),
                    i.tr("Line width")
                ));
            }
            ui.end_row();
        }
    });
    ui.horizontal_wrapped(|ui| {
        for (on, label) in [
            (&mut d.respect_visibility, "Respect visibility"),
            (&mut d.pins, "Show pins"),
            (&mut d.control_points, "Show control points"),
            (&mut d.end_points, "Show end points"),
            (&mut d.clip_points, "Show clip points"),
            (&mut d.leading_paths, "Show leading paths"),
        ] {
            ui.checkbox(on, i.tr(label));
        }
    });
}
