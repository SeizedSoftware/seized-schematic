//! Measuring distances in harness 3D documents and on harness drawings (T10.39; spec
//! HPRJ-087): Linear distance between two clicked points, or Continued distance along a chain
//! of them with the total. In a 3D document each point is taken freely (on a part's face or
//! the ground), on a key point, or on a surface; on a drawing it goes to a control point near
//! it. Measurements are temporary: they go when measuring stops, another command starts, or
//! Delete is pressed.

use eframe::egui;
use seized_core::harness_prefs as prefs;
use seized_core::object::ObjectId;
use seized_geom::Point;
use seized_geom::primitives::chain;
use seized_geom::view3d::{Vec3, v3};

use crate::harness_aim_ui::{Aids, Lock};
use crate::harness_board_tools::BoardTool;
use crate::i18n::I18n;
use crate::state::AppState;
use crate::tools::Tool;

/// Where a measured point is taken (HPRJ-087).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// On the face of a part under the mouse, else on the ground.
    #[default]
    Free,
    KeyPoint,
    /// On the face of a part only.
    Surface,
}

impl Mode {
    const ALL: [(Mode, &'static str); 3] = [
        (Mode::Free, "Free"),
        (Mode::KeyPoint, "Key point"),
        (Mode::Surface, "Surface dimension"),
    ];

    /// The design aids this mode stands for.
    pub fn aids(self, lock: Option<Lock>) -> Aids {
        Aids {
            surface: self != Mode::KeyPoint,
            free: self == Mode::Free,
            key_point: self == Mode::KeyPoint,
            lock,
        }
    }
}

/// The points measured, in 3D or on a page.
#[derive(Debug, Clone, PartialEq)]
pub struct Links<P> {
    /// Continued distance: each click adds a link until the right button ends it.
    pub continued: bool,
    pub points: Vec<P>,
    /// Finished: the next click starts a new measurement.
    pub done: bool,
}

impl<P> Default for Links<P> {
    fn default() -> Self {
        Links {
            continued: false,
            points: Vec::new(),
            done: false,
        }
    }
}

impl<P> Links<P> {
    /// Takes measured point `p`: a finished measurement gives way to a new one; a linear
    /// one is finished at its second point.
    pub fn add(&mut self, p: P) {
        if self.done {
            self.clear();
        }
        self.points.push(p);
        if !self.continued && self.points.len() == 2 {
            self.done = true;
        }
    }

    pub fn clear(&mut self) {
        self.points.clear();
        self.done = false;
    }

    /// The right button: ends a chain; `false` when there is none to end.
    pub fn end(&mut self) -> bool {
        let runs = !self.done && !self.points.is_empty();
        self.done |= runs;
        runs
    }
}

/// The measurement in the open document.
#[derive(Debug, Clone, Default)]
pub struct Measuring {
    /// Clicks in the 3D view measure.
    pub active: bool,
    pub mode: Mode,
    pub links: Links<Vec3>,
    pub message: Option<String>,
}

impl Measuring {
    /// Ends the measurement and takes it away.
    pub fn stop(&mut self) {
        self.active = false;
        self.links.clear();
        self.message = None;
    }
}

impl AppState {
    /// Lengths and names over 3D views in the font of the settings (HDOC-064, HLIB-067).
    pub(crate) fn set_label_font(&mut self, ctx: &egui::Context) {
        let size = self.settings.int(prefs::MEASURE_SIZE_SETTING) as f32;
        let name = self.settings.text(prefs::MEASURE_FONT_SETTING);
        let family = (!name.is_empty())
            .then(|| self.fonts.family(ctx, &name, false, false))
            .flatten()
            .map_or(egui::FontFamily::Proportional, |(f, _)| f);
        self.view3d.point_size = self.settings.int(prefs::KEY_POINT_SIZE_SETTING) as f32;
        self.view3d.label_font = egui::FontId::new(size, family);
    }

    /// Measure distance (HPRJ-087): on the page shown when it is a harness drawing's, else in
    /// the open 3D document.
    pub fn start_harness_measure(&mut self) -> Result<(), String> {
        // With both open, the one worked in.
        let board = self
            .shown_board()
            .filter(|_| self.editor_has_keys() || self.open_harness_document_id().is_none());
        if let Some(board) = board {
            self.harness_nailboard = Some(board);
            self.start_board_tool(BoardTool::Measure(Links::default()))?;
            // Delete is for the measurement now.
            self.element_selection.clear();
            return Ok(());
        }
        self.required_harness_document()?;
        self.harness_command_anew(move |s| s.start_harness_measure());
        self.harness_panel_mut()?.measure.active = true;
        Ok(())
    }

    /// The harness drawing whose page the editor shows.
    fn shown_board(&self) -> Option<ObjectId> {
        self.board_of_page(self.selected_page?)
    }

    /// The measurement running on a harness drawing's page.
    pub(crate) fn board_links(&mut self) -> Option<&mut Links<Point>> {
        match &mut self.tools.active {
            Tool::Harness(BoardTool::Measure(l)) => Some(l),
            _ => None,
        }
    }

    /// Takes the 3D view's click for the measurement, when measuring. `true` when taken.
    pub fn take_harness_measure_click(&mut self) -> bool {
        if self.open_harness_document_id().is_none() {
            return false;
        }
        let Some(m) = self
            .harness_panel
            .as_ref()
            .map(|p| &p.measure)
            .filter(|m| m.active)
        else {
            return false;
        };
        let mode = m.mode;
        let Some(c) = self.view3d.clicked.take() else {
            return false;
        };
        let last = self.harness_last_point();
        let aids = self.harness_command_aids();
        let p = self.harness_aim_with(&c, last, aids).map(|a| a.at);
        if let Some(m) = self.harness_panel.as_mut().map(|p| &mut p.measure) {
            match p {
                Some(p) => {
                    m.links.add(p);
                    m.message = None;
                }
                None => {
                    m.message = Some(
                        match mode {
                            Mode::KeyPoint => "No key point there",
                            Mode::Surface => "No surface there",
                            Mode::Free => "Click on a part or the ground",
                        }
                        .into(),
                    )
                }
            }
        }
        true
    }
}

/// Linear or Continued, the links and their total, and Delete.
fn links<P>(ui: &mut egui::Ui, i: &I18n, l: &mut Links<P>, at: impl Fn(&P) -> Vec3) {
    ui.horizontal(|ui| {
        let before = l.continued;
        ui.radio_value(&mut l.continued, false, i.tr("Linear distance"));
        ui.radio_value(&mut l.continued, true, i.tr("Continued distance"));
        if l.continued != before {
            l.clear();
        }
    });
    ui.weak(i.tr(if l.continued {
        "Pick points to measure; the right mouse button ends the chain"
    } else {
        "Pick two points to measure between"
    }));
    let points: Vec<Vec3> = l.points.iter().map(at).collect();
    let (each, total) = chain(&points);
    if !each.is_empty() {
        ui.horizontal_wrapped(|ui| {
            for d in &each {
                ui.label(format!("{d:.2}"));
            }
            ui.strong(format!("{} {total:.2} mm", i.tr("Total")));
        });
    }
    let delete = egui::Button::new(i.tr("Delete"));
    if ui.add_enabled(!l.points.is_empty(), delete).clicked() {
        l.clear();
    }
}

/// The Measure distance window, while something is measured (HPRJ-087); closing it ends the
/// command.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let i = state.i18n.clone();
    let in_view = state.open_harness_document_id().is_some()
        && state
            .harness_panel
            .as_ref()
            .is_some_and(|p| p.measure.active);
    if !in_view && state.board_links().is_none() {
        return;
    }
    let mut open = true;
    egui::Window::new(i.tr("Measure distance"))
        .id(egui::Id::unique("harness_measure"))
        .open(&mut open)
        .resizable(false)
        // Out of the way at first; it can be moved off what is measured.
        .pivot(egui::Align2::LEFT_BOTTOM)
        .default_pos(ctx.content_rect().left_bottom() + egui::vec2(12.0, -40.0))
        .show(ctx, |ui| {
            if let Some(l) = state.board_links() {
                links(ui, &i, l, |p| v3(p.x, p.y, 0.0));
                return;
            }
            let Some(m) = state.harness_panel.as_mut().map(|p| &mut p.measure) else {
                return;
            };
            ui.horizontal(|ui| {
                for (mode, label) in Mode::ALL {
                    ui.radio_value(&mut m.mode, mode, i.tr(label));
                }
            });
            links(ui, &i, &mut m.links, |p| *p);
            if let Some(t) = &m.message {
                ui.colored_label(ui.visuals().warn_fg_color, i.tr(t));
            }
        });
    if open {
        return;
    }
    if state.board_links().is_some() {
        state.tools.cancel();
    } else if let Some(p) = &mut state.harness_panel {
        p.measure.stop();
    }
}

/// Registers Measure distance.
pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError};
    r.register(
        ActionDef::new(
            "harness.measure",
            "Measure distance",
            "Measure between points of the open harness 3D document or drawing",
        )
        .ui_only(),
        |s: &mut AppState, _| s.start_harness_measure().map_err(ActionError::Failed),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_linear_measurement_restarts_after_two_points_and_a_chain_until_finished() {
        let mut m = Links::default();
        m.add(v3(0.0, 0.0, 0.0));
        m.add(v3(3.0, 4.0, 0.0));
        assert!(m.done);
        m.add(v3(1.0, 1.0, 1.0));
        assert_eq!(m.points, vec![v3(1.0, 1.0, 1.0)]);
        let mut c = Links {
            continued: true,
            ..Links::default()
        };
        for p in [v3(0.0, 0.0, 0.0), v3(30.0, 40.0, 0.0), v3(30.0, 40.0, 10.0)] {
            c.add(p);
        }
        assert!(!c.done);
        assert_eq!(chain(&c.points).1, 60.0);
    }
}
