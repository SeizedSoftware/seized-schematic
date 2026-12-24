//! Active dimensions edited in the view (HWS-036, HPRJ-038): a click on a dimension of the
//! selected path chooses it; its window has the anchor, the length, the side, the space and
//! Delete, as has the Del key.

use eframe::egui;
use seized_core::harness_doc as hd;
use seized_core::harness_paths as hpa;
use seized_core::harness_workdesk::{self as wd, Anchor, Dimension};
use seized_core::object::{Document, ObjectId};
use seized_core::value::Value;
use seized_geom::view3d::{Vec3, v3};

use crate::harness_library_ui::Ask;
use crate::harness_mouse_ui::PathPoint;
use crate::state::AppState;
use crate::viewport3d::Click;

/// How far an active dimension stands off its segment without a space of its own (mm).
const STAND_OFF: f64 = 12.0;

/// A dimension as drawn: from the two points of its segment out to its line.
pub(crate) struct Drawn {
    pub dimension: Dimension,
    pub text: String,
    pub points: [Vec3; 2],
    pub line: [Vec3; 2],
}

/// The number `t` a field holds.
pub(crate) fn number(t: &str) -> Result<f64, String> {
    t.trim()
        .replace(',', ".")
        .parse()
        .map_err(|_| format!("{t} is no number"))
}

impl AppState {
    /// The active dimensions of the selected path of a workdesk (HWS-036).
    pub(crate) fn drawn_harness_dimensions(&self, doc: &Document) -> Vec<Drawn> {
        let on_desk = self
            .open_harness_document_id()
            .is_some_and(|d| wd::is_workdesk(doc, d));
        let path = self.selection3d.first().and_then(|id| doc.get(*id));
        let Some(o) = path.filter(|o| on_desk && o.class == hd::PATH_CLASS) else {
            return Vec::new();
        };
        let points = hpa::points(doc, o);
        let mut out = Vec::new();
        for (d, text) in self.harness_dimensions(o.id) {
            let (Some(a), Some(b)) = (points.get(d.segment), points.get(d.segment + 1)) else {
                continue;
            };
            let along = b.at - a.at;
            let flat = along.x.hypot(along.y);
            // A segment standing on the workdesk has no side; it takes the X axis's.
            let side = if flat > 1e-9 {
                v3(-along.y / flat, along.x / flat, 0.0)
            } else {
                v3(0.0, 1.0, 0.0)
            };
            let off = if d.space > 0.0 { d.space } else { STAND_OFF };
            let by = side * if d.flipped { -off } else { off };
            out.push(Drawn {
                dimension: d,
                text,
                points: [a.at, b.at],
                line: [a.at + by, b.at + by],
            });
        }
        out
    }

    /// A click on an active dimension chooses it. `true` when taken.
    pub(crate) fn choose_harness_dimension(&mut self, c: &Click) -> bool {
        self.harness_mouse.dimension = None;
        let (Some(document), Ok(doc)) = (self.open_harness_document_id(), self.project_doc())
        else {
            return false;
        };
        // HPRJ-038: the workdesk can take them out of the mouse's way.
        let off = doc
            .get(document)
            .and_then(|o| o.get(wd::DIMENSION_SELECTABLE_KEY))
            .and_then(Value::as_bool)
            == Some(false);
        if off || c.ctrl || c.alt {
            return false;
        }
        let at = self.view3d.pixels(c);
        let reach = self.view3d.reach() / self.view3d.camera.scale;
        let near = |d: &Drawn| {
            let [p, q] = d.line.map(|p| self.view3d.camera.to_screen(p));
            beside(at, p, q)
        };
        let chosen = self
            .drawn_harness_dimensions(doc)
            .into_iter()
            .map(|d| (near(&d), d.dimension))
            .filter(|(far, _)| *far <= reach)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, d)| PathPoint {
                path: d.path,
                k: d.segment,
            });
        self.harness_mouse.dimension = chosen;
        chosen.is_some()
    }

    /// The chosen dimension, while its path is selected and it is there.
    pub(crate) fn chosen_harness_dimension(&self) -> Option<(Dimension, String)> {
        let d = self.harness_mouse.dimension?;
        if self.selection3d.first() != Some(&d.path) {
            return None;
        }
        self.harness_dimensions(d.path)
            .into_iter()
            .find(|(x, _)| x.segment == d.k)
    }

    /// Delete (HWS-036): the dimension of segment `segment` of `path` goes.
    pub fn delete_harness_dimension(
        &mut self,
        path: ObjectId,
        segment: usize,
    ) -> Result<(), String> {
        self.harness_mouse.dimension = None;
        self.edit_harness_dimension(path, |doc, o| wd::delete_dimension(doc, o, segment))
    }
}

/// How far `at` lies from the line between `p` and `q`.
fn beside(at: (f64, f64), p: (f64, f64), q: (f64, f64)) -> f64 {
    let (dx, dy) = (q.0 - p.0, q.1 - p.1);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 {
        (((at.0 - p.0) * dx + (at.1 - p.1) * dy) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (at.0 - p.0 - t * dx).hypot(at.1 - p.1 - t * dy)
}

/// The window of the chosen active dimension.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some((d, text)) = state.chosen_harness_dimension() else {
        return;
    };
    let Ok(doc) = state.project_doc() else { return };
    let i = state.i18n.clone();
    let (path, k) = (d.path, d.segment);
    let shown = wd::document_of(doc, path).map_or(wd::Shown::Segment, |x| {
        wd::shown(doc, x, &state.settings.text(wd::DIMENSION_VALUE_SETTING))
    });
    let mut anchor = state.harness_mouse.anchor;
    let mut asks: Vec<Ask> = Vec::new();
    let mut open = true;
    egui::Window::new(i.tr("Active dimension"))
        .id(egui::Id::unique("harness_dimension"))
        .open(&mut open)
        .resizable(false)
        .anchor(egui::Align2::LEFT_BOTTOM, [12.0, -40.0])
        .show(ctx, |ui| {
            ui.strong(format!("{} {}: {text}", i.tr("Segment"), k + 1));
            egui::Grid::new("harness_dimension_grid").show(ui, |ui| {
                ui.label(i.tr("Anchor point"));
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut anchor, Anchor::Left, i.tr("Left"));
                    ui.selectable_value(&mut anchor, Anchor::Right, i.tr("Right"));
                });
                ui.end_row();
                // The length the workdesk shows is the one that is typed.
                for (what, value, label) in [
                    (wd::Shown::Segment, d.length, "Segment length"),
                    (wd::Shown::Distance, d.distance, "Distance"),
                ] {
                    let label = ui.label(i.tr(label));
                    let mut t = format!("{value:.2}");
                    ui.add_enabled_ui(what == shown, |ui| {
                        if crate::widgets::kept_line(ui, (path, k, what.key()), &label, &mut t) {
                            asks.push(Box::new(move |s: &mut AppState| {
                                s.set_harness_segment_length(path, k, number(&t)?, anchor)
                            }));
                        }
                    });
                    ui.end_row();
                }
                let label = ui.label(i.tr("Additional space"));
                let mut t = d.space.to_string();
                if crate::widgets::kept_line(ui, (path, k, "space"), &label, &mut t) {
                    asks.push(Box::new(move |s: &mut AppState| {
                        let v = number(&t)?;
                        s.edit_harness_dimension(path, |doc, o| wd::set_space(doc, o, k, v))
                    }));
                }
                ui.end_row();
            });
            let mut flipped = d.flipped;
            if ui.checkbox(&mut flipped, i.tr("Flipped")).changed() {
                asks.push(Box::new(move |s: &mut AppState| {
                    s.edit_harness_dimension(path, |doc, o| wd::set_flipped(doc, o, k, flipped))
                }));
            }
            if ui.button(i.tr("Delete")).clicked() {
                asks.push(Box::new(move |s: &mut AppState| {
                    s.delete_harness_dimension(path, k)
                }));
            }
        });
    state.harness_mouse.anchor = anchor;
    if !open {
        state.harness_mouse.dimension = None;
    }
    for a in asks {
        let r = a(state);
        state.harness_report(r);
    }
}
