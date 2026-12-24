//! What is written and ruled over a harness 3D view while it is edited (spec HDOC-069,
//! HDOC-070, HPRJ-038, HPRJ-074, HWS-036): a workdesk's grid, the radial grid while polar
//! coordinates are typed, the active dimensions of the selected path and the lengths of the
//! paths, in the fonts and colours of the project's settings. None of it is part of the
//! scene, so it is neither picked nor exported.

use eframe::egui;
use seized_core::harness_doc as hd;
use seized_core::harness_fixed_length as fl;
use seized_core::harness_paths as hpa;
use seized_core::harness_project_prefs as pp;
use seized_core::harness_workdesk as wd;
use seized_core::object::{Document, Object, ObjectId};
use seized_core::value::Value;
use seized_geom::view3d::{Vec3, v3};

use crate::harness_visibility_ui::Look;
use crate::state::AppState;
use crate::viewport3d::{Mark3d, screen};

/// How far the grid goes beyond what lies on the workdesk (mm); an empty one shows this much
/// on every side of its origin.
/// Screen points in a millimetre at 96 dots per inch.
const POINTS_PER_MM: f64 = 96.0 / 25.4;
const MARGIN: f64 = 500.0;
/// The most lines a grid has in a direction; a finer one shows every tenth.
const MOST_LINES: f64 = 200.0;

/// How long the axes of a part's coordinate systems are, in points on the screen.
const FRAME_POINTS: f64 = 18.0;

fn line(points: Vec<Vec3>, color: egui::Color32) -> Mark3d {
    Mark3d::Line {
        points,
        color,
        width: 1.0,
    }
}

/// How many circles of `grid` are drawn.
fn circles(grid: &wd::Radial) -> usize {
    if grid.relative {
        grid.circles.max(1.0) as usize
    } else {
        10
    }
}

/// The colour object `o` names under `key`, else the setting's; none when neither does.
fn color(s: &AppState, o: &Object, key: &str, setting: &str) -> Option<egui::Color32> {
    let of = |t: &str| seized_core::connection_data::rgba(t).map(screen);
    of(o.text(key)).or_else(|| of(&s.settings.text(setting)))
}

/// The points a path runs through and the places of parts, on the workdesk's plane.
fn extent(doc: &Document, document: ObjectId) -> (Vec3, Vec3) {
    let mut lo = v3(0.0, 0.0, 0.0);
    let mut hi = lo;
    let mut take = |p: Vec3| {
        lo = v3(lo.x.min(p.x), lo.y.min(p.y), 0.0);
        hi = v3(hi.x.max(p.x), hi.y.max(p.y), 0.0);
    };
    for o in doc.children(document) {
        if o.class == hd::PATH_CLASS {
            hpa::points(doc, o).into_iter().for_each(|p| take(p.at));
        } else if o.class == hd::PLACEMENT_CLASS {
            let [x, y, z] = hd::position(o);
            take(v3(x, y, z));
        }
    }
    (lo, hi)
}

impl AppState {
    /// The marks of harness document `document`; the pointer's come over them.
    pub(crate) fn harness_marks(&mut self, document: ObjectId, ctx: &egui::Context) -> Vec<Mark3d> {
        let annotation = self.project_font(
            ctx,
            pp::ANNOTATION_FONT_SETTING,
            pp::ANNOTATION_SIZE_SETTING,
        );
        let dimension = self.dimension_font(ctx, document);
        let Ok(doc) = self.project_doc() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if let Some(o) = doc.get(document).filter(|_| wd::is_workdesk(doc, document)) {
            out.extend(self.workdesk_grid(doc, o));
            out.extend(self.radial_grid(doc, o));
            out.extend(self.dimension_marks(doc, o, &dimension));
        }
        out.extend(self.length_marks(doc, document, annotation));
        out.extend(self.frame_marks(doc, document));
        out
    }

    /// The coordinate systems, handles and mounting points of the parts drawn (HPRJ-081), each
    /// as its three axes.
    fn frame_marks(&self, doc: &Document, document: ObjectId) -> Vec<Mark3d> {
        if !self
            .harness_panel
            .as_ref()
            .is_some_and(|p| p.find.show_frames)
        {
            return Vec::new();
        }
        let size = self.view3d.points(FRAME_POINTS);
        let looks = self.harness_looks(document);
        doc.children(document)
            .filter(|o| o.class == hd::PLACEMENT_CLASS && looks.of(o) != Look::Hidden)
            .flat_map(|o| seized_core::harness_part_logic::placed_frames(doc, o))
            .flat_map(|f| crate::handles3d::axes(&f, size, 1.5))
            .collect()
    }

    /// The font and size two settings name, the program's own where it is not installed.
    fn project_font(&mut self, ctx: &egui::Context, font: &str, size: &str) -> egui::FontId {
        let (name, size) = (self.settings.text(font), self.settings.int(size));
        self.styled_font(ctx, &name, size, false, false)
    }

    fn styled_font(
        &mut self,
        ctx: &egui::Context,
        name: &str,
        size: i64,
        bold: bool,
        italic: bool,
    ) -> egui::FontId {
        let family = (!name.is_empty() || bold || italic)
            .then(|| self.fonts.family(ctx, name, bold, italic))
            .flatten()
            .map_or(egui::FontFamily::Proportional, |(f, _)| f);
        egui::FontId::new(size as f32, family)
    }

    /// The global grid under what lies on workdesk `o` (HPRJ-038, HDOC-070).
    fn workdesk_grid(&self, doc: &Document, o: &Object) -> Vec<Mark3d> {
        let mut step = wd::grid_distance(doc, o.id, self.settings.dec(wd::GRID_DISTANCE_SETTING));
        if !self.settings.bool(pp::GRID_SHOW_SETTING) || step <= 0.0 {
            return Vec::new();
        }
        let (lo, hi) = extent(doc, o.id);
        let widest = (hi.x - lo.x).max(hi.y - lo.y) + 2.0 * MARGIN;
        while step < self.view3d.reach() || widest / step > MOST_LINES {
            step *= 10.0;
        }
        // From a grid line to a grid line, so the lines are those points snap to.
        let from = |v: f64| ((v - MARGIN) / step).floor() as i64;
        let to = |v: f64| ((v + MARGIN) / step).ceil() as i64;
        let (x0, x1, y0, y1) = (from(lo.x), to(hi.x), from(lo.y), to(hi.y));
        let at = |x: i64, y: i64| v3(x as f64 * step, y as f64 * step, 0.0);
        let mut out = Vec::new();
        if let Some(c) = color(self, o, wd::GRID_COLOR_KEY, pp::GRID_COLOR_SETTING) {
            out.push(Mark3d::Fill {
                points: vec![at(x0, y0), at(x1, y0), at(x1, y1), at(x0, y1)],
                color: c.gamma_multiply(0.25),
            });
        }
        if let Some(c) = color(
            self,
            o,
            wd::GRID_LINE_COLOR_KEY,
            pp::GRID_LINE_COLOR_SETTING,
        ) {
            let c = c.gamma_multiply(0.6);
            out.extend((x0..=x1).map(|x| line(vec![at(x, y0), at(x, y1)], c)));
            out.extend((y0..=y1).map(|y| line(vec![at(x0, y), at(x1, y)], c)));
        }
        out
    }

    /// The radial grid of workdesk `o`: about the path point being bent (HWS-032), else the
    /// one the next typed polar point lands on (HPRJ-038, HDOC-070).
    fn radial_grid(&self, doc: &Document, o: &Object) -> Vec<Mark3d> {
        let grid = wd::radial(doc, o.id);
        let (centre, spacing) = if let Some((at, reach)) = self.harness_bend_centre() {
            // The neighbour lies on the outermost circle but one.
            (at, reach / (circles(&grid) - 1).max(1) as f64)
        } else {
            let Some(d) = self
                .harness_drawing
                .as_ref()
                .filter(|d| d.coords == wd::Coords::Polar)
            else {
                return Vec::new();
            };
            let start = d.draft.start.and_then(|e| hpa::end_position(doc, e));
            let previous = d.draft.points.last().copied().or(start);
            let spacing = grid.spacing(start.unwrap_or([0.0; 3]), previous.unwrap_or([0.0; 3]));
            let [x, y, z] = match d.measure {
                wd::Measure::Relative => previous.unwrap_or([0.0; 3]),
                wd::Measure::Absolute => [0.0; 3],
            };
            (v3(x, y, z), spacing)
        };
        if spacing <= 1e-9 {
            return Vec::new();
        }
        let Vec3 { x, y, z } = centre;
        let circles = circles(&grid);
        let reach = spacing * circles as f64;
        let on = |r: f64, degrees: f64| {
            let (s, c) = degrees.to_radians().sin_cos();
            v3(x + r * c, y + r * s, z)
        };
        let round = |r: f64| (0..=72).map(|k| on(r, f64::from(k) * 5.0)).collect();
        let mut out = Vec::new();
        if let Some(c) = color(self, o, wd::RADIAL_COLOR_KEY, pp::RADIAL_COLOR_SETTING) {
            out.push(Mark3d::Fill {
                points: round(reach),
                color: c.gamma_multiply(0.25),
            });
        }
        let c = color(
            self,
            o,
            wd::RADIAL_LINE_COLOR_KEY,
            pp::RADIAL_LINE_COLOR_SETTING,
        );
        if let Some(c) = c {
            let c = c.gamma_multiply(0.6);
            out.extend((1..=circles.min(100)).map(|k| line(round(spacing * k as f64), c)));
            let sector = 360.0 / grid.segments as f64;
            out.extend(
                (0..grid.segments)
                    .map(|k| line(vec![on(0.0, 0.0), on(reach, k as f64 * sector)], c)),
            );
        }
        out
    }

    /// The active dimensions of the selected path of workdesk `o` (HWS-036), the chosen one
    /// bright.
    fn dimension_marks(&self, doc: &Document, o: &Object, font: &egui::FontId) -> Vec<Mark3d> {
        let normal = color(
            self,
            o,
            wd::DIMENSION_COLOR_KEY,
            pp::DIMENSION_COLOR_SETTING,
        )
        .unwrap_or(egui::Color32::GRAY);
        let width = o
            .get(wd::DIMENSION_THICKNESS_KEY)
            .and_then(Value::as_dec)
            .filter(|t| *t > 0.0)
            .map_or(1.0, |mm| (mm * POINTS_PER_MM) as f32);
        let chosen = self.chosen_harness_dimension().map(|(d, _)| d.segment);
        let mut out = Vec::new();
        for d in self.drawn_harness_dimensions(doc) {
            let color = if chosen == Some(d.dimension.segment) {
                crate::handles3d::HOVER
            } else {
                normal
            };
            let ([a, b], [p, q]) = (d.points, d.line);
            out.extend(
                [vec![a, p], vec![b, q], vec![p, q]].map(|points| Mark3d::Line {
                    points,
                    color,
                    width,
                }),
            );
            out.push(Mark3d::Label {
                at: (p + q) * 0.5,
                text: d.text,
                font: font.clone(),
                color,
            });
        }
        out
    }

    /// The font of workdesk `o`'s active dimensions: its own choices over the project's.
    fn dimension_font(&mut self, ctx: &egui::Context, document: ObjectId) -> egui::FontId {
        let o = self.project_doc().ok().and_then(|d| d.get(document));
        let own = |k: &str| o.map(|o| o.text(k).to_string()).filter(|t| !t.is_empty());
        let on = |k: &str| o.and_then(|o| o.get(k)).and_then(Value::as_bool) == Some(true);
        let (name, bold, italic) = (
            own(wd::DIMENSION_FONT_KEY),
            on(wd::DIMENSION_BOLD_KEY),
            on(wd::DIMENSION_ITALIC_KEY),
        );
        let size = o
            .and_then(|o| o.get(wd::DIMENSION_SIZE_KEY))
            .and_then(Value::as_int)
            .filter(|n| *n > 0)
            .unwrap_or_else(|| self.settings.int(pp::DIMENSION_SIZE_SETTING));
        let name = name.unwrap_or_else(|| self.settings.text(pp::DIMENSION_FONT_SETTING));
        self.styled_font(ctx, &name, size, bold, italic)
    }

    /// The lengths beside the paths the settings say (HPRJ-074, HDOC-069).
    fn length_marks(&self, doc: &Document, document: ObjectId, font: egui::FontId) -> Vec<Mark3d> {
        let shown = self.settings.text(pp::ANNOTATED_SETTING);
        if shown == pp::ANNOTATED[2] {
            return Vec::new();
        }
        let all = shown == pp::ANNOTATED[1];
        let color = crate::viewport3d::color32(&self.settings.text(pp::ANNOTATION_COLOR_SETTING));
        let looks = self.harness_looks(document);
        doc.children(document)
            .filter(|o| o.class == hd::PATH_CLASS)
            .filter(|o| all || fl::fixed(doc, o).is_some())
            .filter(|o| looks.of(o) != Look::Hidden)
            .filter_map(|o| {
                Some(Mark3d::Label {
                    at: middle(&hpa::evaluate(doc, o).polyline)?,
                    text: fl::annotation(doc, o),
                    font: font.clone(),
                    color,
                })
            })
            .collect()
    }
}

/// The point halfway along `line`.
fn middle(line: &[Vec3]) -> Option<Vec3> {
    let length = |w: &[Vec3]| (w[1] - w[0]).length();
    let mut left = line.windows(2).map(length).sum::<f64>() / 2.0;
    for w in line.windows(2) {
        let l = length(w);
        if l > 0.0 && left <= l {
            return Some(w[0] + (w[1] - w[0]) * (left / l));
        }
        left -= l;
    }
    line.first().copied()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_paths::PathKind;
    use seized_core::harness_project as hpj;
    use seized_core::value::Value;

    fn labels(marks: &[Mark3d]) -> Vec<String> {
        marks
            .iter()
            .filter_map(|m| match m {
                Mark3d::Label { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_workdesk_shows_its_grids_dimensions_and_lengths_as_the_project_says() {
        // HDOC-069, HDOC-070.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_project(
            &tmp.path().join("work"),
            "Car",
            &["A".to_string()],
            None,
            hpj::Flavour::Harness,
        )
        .unwrap();
        // New workdesks take the project's radial grid.
        for (k, v) in [
            (
                pp::RADIAL_STEPPING_SETTING,
                Value::Text(pp::STEPPINGS[1].into()),
            ),
            (pp::RADIAL_CIRCLES_SETTING, Value::Int(5)),
            (pp::RADIAL_SEGMENTS_SETTING, Value::Int(8)),
        ] {
            s.set_setting(k, v).unwrap();
        }
        // HDOC-070 AC: the stepping decides which of the two fields there is.
        assert!(pp::applies(&s.settings, pp::RADIAL_CIRCLES_SETTING));
        assert!(!pp::applies(&s.settings, pp::RADIAL_DISTANCE_SETTING));
        let v = hpj::variants(s.project_doc().unwrap())[0].id;
        let desk = s
            .add_harness_document(v, hpj::DocKind::Workdesk, "Second", false)
            .unwrap();
        let grid = wd::radial(s.project_doc().unwrap(), desk);
        assert_eq!((grid.segments, grid.relative, grid.circles), (8, true, 5.0));

        s.open_harness_document(desk).unwrap();
        s.start_harness_path(PathKind::Bundle).unwrap();
        for p in [[0.0; 3], [100.0, 0.0, 0.0]] {
            s.harness_path_point(p).unwrap();
        }
        let ctx = egui::Context::default();
        let lines = |m: &[Mark3d]| {
            m.iter()
                .filter(|m| matches!(m, Mark3d::Line { .. }))
                .count()
        };
        let cartesian = lines(&s.harness_marks(desk, &ctx));
        s.harness_drawing.as_mut().unwrap().coords = wd::Coords::Polar;
        // Five circles and eight rays.
        assert_eq!(lines(&s.harness_marks(desk, &ctx)), cartesian + 13);
        let b = s.finish_harness_path(None).unwrap();

        s.selection3d.clear();
        assert!(labels(&s.harness_marks(desk, &ctx)).is_empty());
        s.set_setting(pp::ANNOTATED_SETTING, Value::Text(pp::ANNOTATED[1].into()))
            .unwrap();
        let shown = labels(&s.harness_marks(desk, &ctx));
        assert!(shown[0].ends_with(": 100.0 mm"), "{shown:?}");
        s.set_harness_fixed_length(b, Some(100.0), false, None)
            .unwrap();
        s.set_setting(pp::ANNOTATED_SETTING, Value::Text(pp::ANNOTATED[0].into()))
            .unwrap();
        let shown = labels(&s.harness_marks(desk, &ctx));
        assert!(shown[0].ends_with(": 100.0 / 100.0 mm"), "{shown:?}");
        s.selection3d = vec![b];
        assert!(labels(&s.harness_marks(desk, &ctx)).contains(&"[100.0]".to_string()));
        s.set_setting(pp::GRID_SHOW_SETTING, Value::Bool(false))
            .unwrap();
        let without = lines(&s.harness_marks(desk, &ctx));
        assert_eq!(without, 3, "the dimension's own");
    }

    #[test]
    fn halfway_is_measured_along_the_line() {
        let l = [v3(0.0, 0.0, 0.0), v3(10.0, 0.0, 0.0), v3(10.0, 30.0, 0.0)];
        assert!((middle(&l).unwrap() - v3(10.0, 10.0, 0.0)).length() < 1e-9);
        assert!(middle(&[]).is_none());
    }
}
