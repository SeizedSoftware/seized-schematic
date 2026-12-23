//! The workdesk in the desktop (T10.34; spec HPRJ-038, HPRJ-040, HWS-036, HWS-023~,
//! HWS-032~): control points snapping to the global grid, the active dimensions of the
//! selected path with their anchor, flip, space, delete and Regenerate, a control point
//! placed at a distance along a segment, Bend path segment, and Create > Workspace.

use eframe::egui;
use seized_core::harness_doc as hd;
use seized_core::harness_paths as hpa;
use seized_core::harness_workdesk::{self as wd, Anchor, Dimension};
use seized_core::object::ObjectId;
use seized_core::value::Value;

use crate::harness_library_ui::Ask;
use crate::state::AppState;

/// What the workdesk section holds between frames.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkdeskDraft {
    pub workspace_name: String,
    pub anchor: Anchor,
    /// Offset placement: from which point, how far, and toward the next point.
    pub from: usize,
    pub distance: String,
    pub forward: bool,
    /// Bend: the segment and how far its middle moves in X and Y.
    pub bend_segment: usize,
    pub bend: [String; 2],
}

impl Default for WorkdeskDraft {
    fn default() -> Self {
        WorkdeskDraft {
            workspace_name: String::new(),
            anchor: Anchor::Left,
            from: 0,
            distance: String::new(),
            forward: true,
            bend_segment: 0,
            bend: [String::new(), String::new()],
        }
    }
}

fn number(t: &str) -> Result<f64, String> {
    t.trim()
        .replace(',', ".")
        .parse()
        .map_err(|_| format!("{t} is no number"))
}

impl AppState {
    fn workdesk_step(&self) -> f64 {
        self.settings.dec(wd::GRID_DISTANCE_SETTING)
    }

    /// Moves control point `cp` to `to` (HPRJ-038): in a workdesk onto the grid, at its own
    /// height.
    pub fn move_harness_control_point(&mut self, cp: ObjectId, to: [f64; 3]) -> Result<(), String> {
        let cs = wd::move_control_point(self.project_doc()?, cp, to, self.workdesk_step())?;
        // HPRJ-074: not beyond a routed fixed length, unless Alt is held.
        if !self.alt_held
            && let Some(document) = self.open_harness_document_id()
        {
            let doc = self.project_doc()?;
            let snapped = hpa::CP_POSITION_KEYS.map(|k| {
                cs.iter()
                    .find_map(|c| match c {
                        seized_core::command::Change::SetProp { id, key, value, .. }
                            if *id == cp && key == k =>
                        {
                            value.as_ref().and_then(Value::as_dec)
                        }
                        _ => None,
                    })
                    .or_else(|| doc.get(cp).and_then(|o| o.get(k)).and_then(Value::as_dec))
                    .unwrap_or(0.0)
            });
            if let Some(m) = seized_core::harness_fixed_length::blocked(doc, document, cp, snapped)
            {
                return Err(m);
            }
        }
        self.harness_project_commit("Move control point", cs)
    }

    /// Path `path`'s active dimensions with their texts (HWS-036).
    pub fn harness_dimensions(&self, path: ObjectId) -> Vec<(Dimension, String)> {
        let Ok(doc) = self.project_doc() else {
            return Vec::new();
        };
        let Some(o) = doc.get(path) else {
            return Vec::new();
        };
        let shown = wd::document_of(doc, path)
            .map(|d| wd::shown(doc, d, &self.settings.text(wd::DIMENSION_VALUE_SETTING)))
            .unwrap_or(wd::Shown::Segment);
        wd::dimensions(doc, o)
            .into_iter()
            .map(|d| {
                let t = d.text(shown);
                (d, t)
            })
            .collect()
    }

    fn path_change(
        &mut self,
        what: &str,
        path: ObjectId,
        f: impl FnOnce(
            &seized_core::object::Document,
            &seized_core::object::Object,
        ) -> Result<Vec<seized_core::command::Change>, String>,
    ) -> Result<(), String> {
        let doc = self.project_doc()?;
        let o = doc.get(path).ok_or("No such path")?;
        let cs = f(doc, o)?;
        self.harness_project_commit(what, cs)
    }

    /// Segment length (HWS-036): the `anchor` side stays, the other point moves.
    pub fn set_harness_segment_length(
        &mut self,
        path: ObjectId,
        segment: usize,
        length: f64,
        anchor: Anchor,
    ) -> Result<(), String> {
        self.path_change("Segment length", path, |doc, o| {
            wd::set_segment_length(doc, o, segment, length, anchor)
        })
    }

    /// A control point `distance` mm along a segment from point `from` (HWS-023~).
    pub fn harness_point_along(
        &mut self,
        path: ObjectId,
        from: usize,
        distance: f64,
        forward: bool,
    ) -> Result<(), String> {
        self.path_change("Add control point", path, |doc, o| {
            wd::point_along(doc, o, from, distance, forward)
        })
    }

    /// Bend path segment (HWS-032~).
    pub fn bend_harness_segment(
        &mut self,
        path: ObjectId,
        segment: usize,
        offset: [f64; 3],
    ) -> Result<(), String> {
        self.path_change("Bend path segment", path, |doc, o| {
            wd::bend_segment(doc, o, segment, offset)
        })
    }

    /// Delete, Regenerate, Flipped and Additional space of active dimensions (HWS-036).
    pub fn edit_harness_dimension(
        &mut self,
        path: ObjectId,
        f: impl FnOnce(&seized_core::object::Object) -> Result<seized_core::command::Change, String>,
    ) -> Result<(), String> {
        self.path_change("Active dimension", path, |_, o| f(o).map(|c| vec![c]))
    }

    /// Create > Workspace (HPRJ-040): an independent workspace from workdesk `workdesk`.
    pub fn harness_workspace_from_workdesk(
        &mut self,
        workdesk: ObjectId,
        name: &str,
    ) -> Result<ObjectId, String> {
        let (id, cs) = wd::workspace_from(self.project_doc()?, workdesk, name)?;
        self.harness_project_commit("Create workspace", cs)?;
        Ok(id)
    }
}

/// The workdesk section of the 3D document panel: the grid and dimension choices, Create >
/// Workspace, and the selected path's dimensions and point tools.
pub fn section(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    document: ObjectId,
    d: &mut WorkdeskDraft,
    asks: &mut Vec<Ask>,
) {
    let Ok(doc) = state.project_doc() else { return };
    if !wd::is_workdesk(doc, document) {
        return;
    }
    ui.strong(i.tr("Workdesk"));
    ui.horizontal(|ui| {
        ui.label(i.tr("Grid distance (mm)"));
        let step = wd::grid_distance(doc, document, state.settings.dec(wd::GRID_DISTANCE_SETTING));
        let mut t = step.to_string();
        if ui
            .add(egui::TextEdit::singleline(&mut t).desired_width(60.0))
            .lost_focus()
            && t != step.to_string()
        {
            asks.push(Box::new(move |s: &mut AppState| {
                s.set_harness_object_text(document, wd::GRID_DISTANCE_KEY, &t)
            }));
        }
    });
    let shown = wd::shown(
        doc,
        document,
        &state.settings.text(wd::DIMENSION_VALUE_SETTING),
    );
    ui.horizontal(|ui| {
        ui.label(i.tr("Active dimensions show"));
        for (v, key, label) in [
            (
                wd::Shown::Segment,
                wd::SHOW_SEGMENT,
                "Length of a path segment",
            ),
            (
                wd::Shown::Distance,
                wd::SHOW_DISTANCE,
                "Distance between control points",
            ),
        ] {
            if ui.selectable_label(shown == v, i.tr(label)).clicked() && shown != v {
                asks.push(Box::new(move |s: &mut AppState| {
                    s.set_harness_object_text(document, wd::DIMENSION_VALUE_KEY, key)
                }));
            }
        }
    });
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut d.workspace_name)
                .hint_text(i.tr("Workspace name"))
                .desired_width(120.0),
        );
        if ui.button(i.tr("Create workspace")).clicked() {
            let name = d.workspace_name.clone();
            asks.push(Box::new(move |s: &mut AppState| {
                s.harness_workspace_from_workdesk(document, &name).map(drop)
            }));
        }
    });
    // The selected path's dimensions and point tools.
    let Some(path) = state
        .selection3d
        .first()
        .and_then(|id| doc.get(*id))
        .filter(|p| p.class == hd::PATH_CLASS)
        .map(|p| p.id)
    else {
        return;
    };
    ui.separator();
    ui.horizontal(|ui| {
        ui.label(i.tr("Anchor"));
        ui.selectable_value(&mut d.anchor, Anchor::Left, i.tr("Left"));
        ui.selectable_value(&mut d.anchor, Anchor::Right, i.tr("Right"));
        if ui.button(i.tr("Regenerate")).clicked() {
            asks.push(Box::new(move |s: &mut AppState| {
                s.edit_harness_dimension(path, |o| Ok(wd::regenerate(o)))
            }));
        }
    });
    egui::Grid::new(("harness_dimensions", path))
        .striped(true)
        .show(ui, |ui| {
            for (dim, text) in state.harness_dimensions(path) {
                let k = dim.segment;
                ui.label(format!("{} {}", i.tr("Segment"), k + 1));
                ui.label(&text);
                let mut len = format!("{:.1}", dim.distance);
                if ui
                    .add(egui::TextEdit::singleline(&mut len).desired_width(60.0))
                    .lost_focus()
                    && len != format!("{:.1}", dim.distance)
                {
                    let anchor = d.anchor;
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.set_harness_segment_length(path, k, number(&len)?, anchor)
                    }));
                }
                let mut flipped = dim.flipped;
                if ui.checkbox(&mut flipped, i.tr("Flipped")).changed() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.edit_harness_dimension(path, |o| Ok(wd::set_flipped(o, k, flipped)))
                    }));
                }
                let mut space = dim.space.to_string();
                if ui
                    .add(egui::TextEdit::singleline(&mut space).desired_width(40.0))
                    .lost_focus()
                    && space != dim.space.to_string()
                {
                    asks.push(Box::new(move |s: &mut AppState| {
                        let v = number(&space)?;
                        s.edit_harness_dimension(path, |o| wd::set_space(o, k, v))
                    }));
                }
                if ui.small_button(i.tr("Delete")).clicked() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.edit_harness_dimension(path, |o| Ok(wd::delete_dimension(o, k)))
                    }));
                }
                ui.end_row();
            }
        });
    // HWS-023~: a control point at a distance from another one.
    ui.horizontal(|ui| {
        ui.label(i.tr("From point"));
        ui.add(egui::DragValue::new(&mut d.from).range(0..=64));
        ui.add(
            egui::TextEdit::singleline(&mut d.distance)
                .hint_text(i.tr("Distance (mm)"))
                .desired_width(60.0),
        );
        ui.checkbox(&mut d.forward, i.tr("Toward the next point"));
        if ui.button(i.tr("Add control point")).clicked() {
            let (from, t, forward) = (d.from, d.distance.clone(), d.forward);
            asks.push(Box::new(move |s: &mut AppState| {
                s.harness_point_along(path, from, number(&t)?, forward)
            }));
        }
    });
    // HWS-032~: bending a segment.
    ui.horizontal(|ui| {
        ui.label(i.tr("Bend segment"));
        ui.add(egui::DragValue::new(&mut d.bend_segment).range(0..=64));
        for (t, hint) in d.bend.iter_mut().zip(["X", "Y"]) {
            ui.add(
                egui::TextEdit::singleline(t)
                    .hint_text(hint)
                    .desired_width(40.0),
            );
        }
        if ui.button(i.tr("Bend")).clicked() {
            let (k, [x, y]) = (d.bend_segment, d.bend.clone());
            asks.push(Box::new(move |s: &mut AppState| {
                s.bend_harness_segment(path, k, [number(&x)?, number(&y)?, 0.0])
            }));
        }
    });
}

/// The control point position keys moved through the grid (HPRJ-038): X and Y.
pub fn snaps(key: &str) -> bool {
    key == hpa::CP_POSITION_KEYS[0] || key == hpa::CP_POSITION_KEYS[1]
}

/// The position control point `cp` takes when its `key` is set to `v`.
pub fn moved(o: &seized_core::object::Object, key: &str, v: &Value) -> [f64; 3] {
    let mut p = hpa::CP_POSITION_KEYS.map(|k| o.get(k).and_then(Value::as_dec).unwrap_or(0.0));
    if let Some(k) = hpa::CP_POSITION_KEYS.iter().position(|k| *k == key) {
        p[k] = v.as_dec().unwrap_or(p[k]);
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_paths::PathKind;
    use seized_core::harness_project as hpj;

    #[test]
    fn polar_and_relative_points_and_the_radial_grid() {
        // HPRJ-038: typed points in polar or Cartesian, absolute or relative; polar points in
        // a workdesk on its radial grid (12 sectors, circles 10 mm apart by default).
        use seized_core::harness_workdesk::{Coords, Measure};
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_project(
            tmp.path(),
            "Car",
            &["A".to_string()],
            None,
            hpj::Flavour::Harness,
        )
        .unwrap();
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let desk = hpj::documents(doc, v, hpj::DocKind::Workdesk)[0].id;
        s.open_harness_document(desk).unwrap();
        s.start_harness_path(PathKind::Bundle).unwrap();
        let d = s.harness_drawing.as_mut().unwrap();
        d.coords = Coords::Polar;
        s.harness_path_typed([23.0, 50.0, 0.0]).unwrap();
        let start = match s.harness_drawing.as_ref().unwrap().draft.start {
            Some(hpa::End::Free(p)) => p,
            other => panic!("{other:?}"),
        };
        let r = 60f64.to_radians();
        assert!(
            (start[0] - 20.0 * r.cos()).abs() < 1e-9 && (start[1] - 20.0 * r.sin()).abs() < 1e-9
        );
        let d = s.harness_drawing.as_mut().unwrap();
        d.coords = Coords::Cartesian;
        d.measure = Measure::Relative;
        s.harness_path_typed([5.0, 0.0, 0.0]).unwrap();
        let p = s.harness_drawing.as_ref().unwrap().draft.points[0];
        assert!((p[0] - (start[0] + 5.0)).abs() < 1e-9 && (p[1] - start[1]).abs() < 1e-9);
    }

    #[test]
    fn grid_dimensions_offset_points_bending_and_a_workspace_from_the_workdesk() {
        // T10.34 AC.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let lib = s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        s.create_harness_project(
            &tmp.path().join("work"),
            "Car",
            &["A".to_string()],
            Some(&lib.display().to_string()),
            hpj::Flavour::Harness,
        )
        .unwrap();
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let desk = hpj::documents(doc, v, hpj::DocKind::Workdesk)[0].id;
        s.open_harness_document(desk).unwrap();
        s.start_harness_path(PathKind::Bundle).unwrap();
        for p in [[0.0; 3], [100.0, 0.0, 0.0], [100.0, 100.0, 0.0]] {
            s.harness_path_point(p).unwrap();
        }
        let b = s.finish_harness_path(None).unwrap();
        let cp = hpa::control_points(&s.session().unwrap().doc, b)[0].id;
        let at = |s: &AppState, id: ObjectId| {
            let o = s.session().unwrap().doc.get(id).unwrap();
            hpa::CP_POSITION_KEYS.map(|k| o.get(k).and_then(Value::as_dec).unwrap())
        };
        // HPRJ-038: a moved control point snaps to the grid step and keeps its height, also
        // when moved through its X property.
        s.set_harness_object_text(desk, wd::GRID_DISTANCE_KEY, "25")
            .unwrap();
        s.move_harness_control_point(cp, [112.0, 13.0, 40.0])
            .unwrap();
        assert_eq!(at(&s, cp), [100.0, 25.0, 0.0]);
        s.set_harness_object_text(cp, hpa::CP_POSITION_KEYS[0], "137")
            .unwrap();
        assert_eq!(at(&s, cp)[0], 125.0);
        s.move_harness_control_point(cp, [100.0, 0.0, 0.0]).unwrap();
        // Switching the displayed value changes the text.
        // (The length along the path depends on its interpolation; it shows in brackets.)
        let seg = s.harness_dimensions(b)[0].1.clone();
        assert!(seg.starts_with('[') && seg.ends_with(']'), "{seg}");
        s.set_harness_object_text(desk, wd::DIMENSION_VALUE_KEY, wd::SHOW_DISTANCE)
            .unwrap();
        assert_eq!(s.harness_dimensions(b)[0].1, "100.0");
        // HWS-036: segment 2 (control point to end) made 60 long with the left anchor: the
        // end moves, the control point stays.
        s.set_harness_segment_length(b, 1, 60.0, Anchor::Left)
            .unwrap();
        let o = s.session().unwrap().doc.get(b).unwrap();
        assert_eq!(o.text(hpa::END_AT_KEYS[1]), "100 60 0");
        assert_eq!(at(&s, cp), [100.0, 0.0, 0.0]);
        // HWS-023~: a control point 40 mm along segment 1 from the start.
        s.harness_point_along(b, 0, 40.0, true).unwrap();
        let cps = hpa::control_points(&s.session().unwrap().doc, b);
        assert_eq!(cps.len(), 2);
        assert_eq!(at(&s, cps[0].id), [40.0, 0.0, 0.0]);
        assert!(s.harness_point_along(b, 0, 400.0, true).is_err());
        // HWS-032~: bending segment 1 puts a point at its middle, moved.
        s.bend_harness_segment(b, 0, [0.0, 10.0, 0.0]).unwrap();
        let bent = hpa::control_points(&s.session().unwrap().doc, b)[0].id;
        assert_eq!(at(&s, bent), [20.0, 10.0, 0.0]);
        // Delete and Regenerate.
        s.edit_harness_dimension(b, |o| Ok(wd::delete_dimension(o, 0)))
            .unwrap();
        assert_eq!(s.harness_dimensions(b)[0].0.segment, 1);
        s.edit_harness_dimension(b, |o| Ok(wd::regenerate(o)))
            .unwrap();
        assert_eq!(s.harness_dimensions(b).len(), 4);
        // HPRJ-040: a workspace from the workdesk, then a change in the workdesk.
        let ws = s
            .harness_workspace_from_workdesk(desk, "From desk")
            .unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            hpj::kind(doc.get(ws).unwrap()),
            Some(hpj::DocKind::Workspace)
        );
        assert!(doc.get(ws).unwrap().get(wd::GRID_DISTANCE_KEY).is_none());
        let copy = doc
            .children(ws)
            .find(|o| o.class == hd::PATH_CLASS)
            .unwrap()
            .id;
        let before = hpa::points(doc, doc.get(copy).unwrap())
            .iter()
            .map(|p| p.at)
            .collect::<Vec<_>>();
        s.move_harness_control_point(bent, [0.0, 50.0, 0.0])
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let after = hpa::points(doc, doc.get(copy).unwrap())
            .iter()
            .map(|p| p.at)
            .collect::<Vec<_>>();
        assert_eq!(before, after, "the workspace is not linked to the workdesk");
        assert!(s.harness_workspace_from_workdesk(ws, "Again").is_err());
    }
}
