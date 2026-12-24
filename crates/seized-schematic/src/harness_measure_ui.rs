//! Measuring distances in harness 3D documents (T10.39; spec HPRJ-087): Linear distance
//! between two clicked points, or Continued distance along a chain of them with the total;
//! each point taken freely (on a part's face or the ground), on a key point, or on a
//! surface. Measurements are temporary: they go when measuring stops, another command
//! starts, or Delete is pressed over the 3D view.

use eframe::egui;
use seized_core::harness_doc as hd;
use seized_core::harness_measure as hme;
use seized_core::harness_prefs as prefs;
use seized_core::object::ObjectId;
use seized_geom::primitives::chain;
use seized_geom::view3d::{Mesh, Vec3, v3};

use crate::state::AppState;

/// How near the click ray must pass a key point to take it, mm.
const KEY_SNAP: f64 = 10.0;
pub(crate) const MEASURE_COLOR: [f32; 4] = [0.85, 0.35, 0.1, 1.0];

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
}

/// The measurement in the open document.
#[derive(Debug, Clone, Default)]
pub struct Measuring {
    /// Clicks in the 3D view measure.
    pub active: bool,
    /// Continued distance: each click adds a link until Finish.
    pub continued: bool,
    pub mode: Mode,
    pub points: Vec<Vec3>,
    /// Finished: the next click starts a new measurement.
    pub done: bool,
    pub message: Option<String>,
}

impl Measuring {
    /// Takes measured point `p`: a finished measurement gives way to a new one; a linear
    /// one is finished at its second point.
    pub fn add(&mut self, p: Vec3) {
        if self.done {
            self.points.clear();
            self.done = false;
        }
        self.points.push(p);
        if !self.continued && self.points.len() == 2 {
            self.done = true;
        }
    }

    /// Ends the measurement and takes it away.
    pub fn stop(&mut self) {
        self.active = false;
        self.points.clear();
        self.done = false;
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

    /// The point the click ray from `origin` along `dir` measures to in `document`, by
    /// `mode`.
    fn measured_point(
        &self,
        document: ObjectId,
        origin: Vec3,
        dir: Vec3,
        mode: Mode,
    ) -> Option<Vec3> {
        let doc = &self.session()?.doc;
        if mode == Mode::KeyPoint {
            return hme::nearest(&hme::key_points(doc, document), origin, dir, KEY_SNAP);
        }
        let boxes: Vec<(ObjectId, Vec3, Vec3)> = doc
            .children(document)
            .filter(|o| o.class == hd::PLACEMENT_CLASS && !hd::hidden(o))
            .map(|o| {
                let (lo, hi) = self.harness_bounds(doc, o);
                (o.id, lo, hi)
            })
            .collect();
        if let Some((_, p, _)) = crate::harness_place_ui::surface_hit(origin, dir, &boxes) {
            return Some(p);
        }
        // Free: the ground plane.
        (mode == Mode::Free && dir.z.abs() > 1e-12)
            .then(|| -origin.z / dir.z)
            .filter(|t| *t >= 0.0)
            .map(|t| origin + dir * t)
    }

    /// Takes the 3D view's click for the measurement, when measuring. `true` when taken.
    pub fn take_harness_measure_click(&mut self) -> bool {
        let Some(document) = self.open_harness_document_id() else {
            return false;
        };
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
        let p = self.measured_point(document, c.origin, c.dir, mode);
        if let Some(m) = self.harness_panel.as_mut().map(|p| &mut p.measure) {
            match p {
                Some(p) => {
                    m.add(p);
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

/// The measurement drawn: its points and the links between them.
pub fn meshes(m: &Measuring) -> Vec<Mesh> {
    let mut out: Vec<Mesh> = m
        .points
        .iter()
        .map(|p| {
            let h = 1.5;
            Mesh::cuboid(*p - v3(h, h, h), *p + v3(h, h, h), MEASURE_COLOR)
        })
        .collect();
    if m.points.len() > 1 {
        out.push(Mesh::tube(&m.points, 0.4, 6, MEASURE_COLOR));
    }
    out
}

/// The Measure distance section of the document panel (HPRJ-087).
pub fn section(ui: &mut egui::Ui, i: &crate::i18n::I18n, m: &mut Measuring) {
    egui::CollapsingHeader::new(i.tr("Measure distance"))
        .id_salt("harness_measure")
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui.toggle_value(&mut m.active, i.tr("Measure")).changed() && !m.active {
                    m.stop();
                }
                ui.radio_value(&mut m.continued, false, i.tr("Linear distance"));
                ui.radio_value(&mut m.continued, true, i.tr("Continued distance"));
            });
            ui.horizontal(|ui| {
                for (mode, label) in Mode::ALL {
                    ui.radio_value(&mut m.mode, mode, i.tr(label));
                }
            });
            let (links, total) = chain(&m.points);
            if !links.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    for l in &links {
                        ui.label(format!("{l:.2}"));
                    }
                    ui.strong(format!("{} {total:.2} mm", i.tr("Total")));
                });
            }
            ui.horizontal(|ui| {
                if m.continued
                    && ui
                        .add_enabled(
                            m.points.len() > 1 && !m.done,
                            egui::Button::new(i.tr("Finish")),
                        )
                        .clicked()
                {
                    m.done = true;
                }
                if ui
                    .add_enabled(!m.points.is_empty(), egui::Button::new(i.tr("Delete")))
                    .clicked()
                {
                    m.points.clear();
                    m.done = false;
                }
            });
            if let Some(t) = &m.message {
                ui.colored_label(ui.visuals().warn_fg_color, t);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_linear_measurement_restarts_after_two_points_and_a_chain_until_finished() {
        let mut m = Measuring::default();
        m.add(v3(0.0, 0.0, 0.0));
        m.add(v3(3.0, 4.0, 0.0));
        assert!(m.done);
        m.add(v3(1.0, 1.0, 1.0));
        assert_eq!(m.points, vec![v3(1.0, 1.0, 1.0)]);
        let mut c = Measuring {
            continued: true,
            ..Measuring::default()
        };
        for p in [v3(0.0, 0.0, 0.0), v3(30.0, 40.0, 0.0), v3(30.0, 40.0, 10.0)] {
            c.add(p);
        }
        assert!(!c.done);
        assert_eq!(chain(&c.points).1, 60.0);
    }
}
