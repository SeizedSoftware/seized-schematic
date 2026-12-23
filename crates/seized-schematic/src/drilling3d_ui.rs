//! Cut-outs, restricted cut-out areas and the drilling view in the application (T8.23,
//! ADR-0138; spec P3D-011, P3D-019, P3D-021): cut-outs typed for a mounting surface, singly
//! or from a drilling pattern; restricted cut-out areas between two points; the drilling
//! view's holes drawn through the transparent placements.

use eframe::egui;
use seized_core::command::Change;
use seized_core::drilling::{self as dr, Cutout, DrillType, Subtype};
use seized_core::format::Choice;
use seized_core::logic3d::{self as lg, Kind};
use seized_core::object::{Document, ObjectId};
use seized_geom::view3d::{Mesh, v3};

use crate::i18n::I18n;
use crate::state::AppState;

/// The cut-out dialog's values (P3D-019).
#[derive(Debug, Clone, PartialEq)]
pub struct CutoutUi {
    pub kind: DrillType,
    pub subtype: Subtype,
    pub dimensions: [f64; 3],
    pub angle: f64,
    pub outline: String,
    /// From drilling pattern: its name.
    pub pattern: String,
}

impl Default for CutoutUi {
    fn default() -> Self {
        CutoutUi {
            kind: DrillType::Drill,
            subtype: Subtype::Square,
            dimensions: [5.0, 0.0, 0.0],
            angle: 0.0,
            outline: String::new(),
            pattern: String::new(),
        }
    }
}

/// A hole's colour in the drilling view: pattern holes and placed cut-outs.
pub const HOLE_COLOR: [f32; 4] = [0.85, 0.1, 0.1, 1.0];
pub const CUTOUT_COLOR: [f32; 4] = [0.1, 0.3, 0.9, 1.0];

impl AppState {
    fn surface(doc: &Document, id: ObjectId) -> Result<&seized_core::object::Object, String> {
        doc.get(id)
            .filter(|o| lg::kind(o) == Some(Kind::MountingSurface))
            .ok_or_else(|| "Select a mounting surface".into())
    }

    fn commit3d(&mut self, label: &str, changes: Vec<Change>) -> Result<(), String> {
        let label = self.i18n.tr(label).to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit(&label, changes)
            .map_err(|e| e.to_string())
    }

    /// Cut-out (P3D-019): the dialog's cut-out at `at` on mounting surface `surface`.
    pub fn cutout_3d(&mut self, surface: ObjectId, at: (f64, f64)) -> Result<ObjectId, String> {
        let u = self.cutout_ui.clone();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let c = Cutout {
            kind: u.kind,
            subtype: u.subtype,
            at,
            angle: if u.kind.turns() { u.angle } else { 0.0 },
            dimensions: u.dimensions,
            outline: u.outline.clone(),
            always: false,
        };
        let o = dr::insert(doc, Self::surface(doc, surface)?, &c)?;
        let id = o.id;
        self.commit3d("Cut-out", vec![Change::Insert(o)])?;
        Ok(id)
    }

    /// From drilling pattern (P3D-019): every hole of the dialog's pattern, its origin at
    /// `at`, as cut-outs of their own. How many.
    pub fn cutouts_from_pattern(
        &mut self,
        surface: ObjectId,
        at: (f64, f64),
    ) -> Result<usize, String> {
        let name = self.cutout_ui.pattern.trim().to_string();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let pattern = dr::pattern(doc, &name)
            .ok_or_else(|| format!("The project has no drilling pattern {name}"))?;
        let changes = dr::insert_pattern(doc, Self::surface(doc, surface)?, pattern, at)?;
        let n = changes.len();
        self.commit3d("Cut-outs from drilling pattern", changes)?;
        Ok(n)
    }

    /// A restricted cut-out area (P3D-021) on `surface` between corners `a` and `b`.
    pub fn restricted_area_3d(
        &mut self,
        surface: ObjectId,
        a: (f64, f64),
        b: (f64, f64),
    ) -> Result<ObjectId, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = dr::restricted_area(
            Self::surface(doc, surface)?,
            a.0.min(b.0),
            a.1.min(b.1),
            (a.0 - b.0).abs(),
            (a.1 - b.1).abs(),
        )?;
        let id = o.id;
        self.commit3d("Restricted cut-out area", vec![Change::Insert(o)])?;
        Ok(id)
    }
}

/// The drilling view's meshes for layout space `space` (P3D-011): every mounting surface's
/// pattern holes (red) and placed cut-outs (blue), as short bars through the surface; with
/// `inherit`, the cut-outs bent busbars take over from the busbar below them (MFG-027).
pub fn meshes(doc: &Document, space: ObjectId, inherit: bool) -> Vec<Mesh> {
    let mut out = Vec::new();
    for item in seized_core::placement3d::items_in(doc, space) {
        if inherit {
            for (surface, c) in seized_core::copper::inherited(doc, item) {
                let Some(s) = doc.get(surface) else { continue };
                let w = seized_core::placement3d::world(doc, s);
                let a = w.apply(v3(c.at.0, c.at.1, -5.0));
                let b = w.apply(v3(c.at.0, c.at.1, 5.0));
                out.extend(crate::routing3d_ui::bar(
                    a,
                    b,
                    c.dimensions[0].max(1.0),
                    CUTOUT_COLOR,
                ));
            }
        }
        for surface in lg::of_item(doc, item.id)
            .into_iter()
            .filter(|o| lg::kind(o) == Some(Kind::MountingSurface))
        {
            let w = seized_core::placement3d::world(doc, surface);
            let mut add = |at: (f64, f64), size: f64, color| {
                let a = w.apply(v3(at.0, at.1, -5.0));
                let b = w.apply(v3(at.0, at.1, 5.0));
                out.extend(crate::routing3d_ui::bar(a, b, size.max(1.0), color));
            };
            for h in dr::surface_holes(doc, surface) {
                add(h.cutout.at, h.cutout.dimensions[0], HOLE_COLOR);
            }
            for c in doc
                .children(surface.id)
                .filter(|o| o.class == dr::CUTOUT_CLASS)
                .filter_map(dr::cutout_of)
            {
                add(c.0.at, c.0.dimensions[0], CUTOUT_COLOR);
            }
        }
    }
    out
}

/// The cut-out dialog in a surface's context menu (P3D-019): type, subtype, dimensions,
/// angle, outline or pattern. Returns which insert was asked: false single, true pattern.
pub fn dialog(ui: &mut egui::Ui, c: &mut CutoutUi, i: &I18n, edit: bool) -> Option<bool> {
    let mut ask = None;
    crate::widgets::choice(ui, "cutout_kind", i.tr(c.kind.name()), |ui| {
        for k in DrillType::ALL.iter().copied() {
            ui.selectable_value(&mut c.kind, k, i.tr(k.name()));
        }
    });
    if c.kind == DrillType::Rectangle {
        crate::widgets::choice(ui, "cutout_subtype", i.tr(c.subtype.name()), |ui| {
            for k in Subtype::ALL.iter().copied() {
                ui.selectable_value(&mut c.subtype, k, i.tr(k.name()));
            }
        });
    }
    for (k, label) in c.kind.dimensions().iter().enumerate() {
        if c.kind == DrillType::Rectangle && k == 2 && c.subtype == Subtype::Square {
            continue;
        }
        ui.horizontal(|ui| {
            ui.label(i.tr(label));
            ui.add(egui::DragValue::new(&mut c.dimensions[k]).range(0.0..=10_000.0));
        });
    }
    if c.kind.turns() {
        ui.horizontal(|ui| {
            ui.label(i.tr("Angle"));
            ui.add(egui::DragValue::new(&mut c.angle).range(-360.0..=360.0));
        });
    }
    if c.kind == DrillType::Outline {
        ui.add(egui::TextEdit::singleline(&mut c.outline).hint_text(i.tr("Outline file")));
    }
    if ui
        .add_enabled(edit, egui::Button::new(i.tr("Cut-out")))
        .clicked()
    {
        ask = Some(false);
    }
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut c.pattern)
                .hint_text(i.tr("Drilling pattern"))
                .desired_width(100.0),
        );
        if ui
            .add_enabled(edit, egui::Button::new(i.tr("From drilling pattern")))
            .clicked()
        {
            ask = Some(true);
        }
    });
    ask
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cut_outs_and_restricted_areas_from_the_navigator() {
        // P3D-019 AC: a rounded rectangle 40 × 20 radius 3 under its surface; P3D-021: none
        // in a restricted area; P3D-011: the drilling view draws it.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = crate::actions::tests::test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let space = s.new_layout_space().unwrap();
        s.place_free_panel(space, (1000.0, 1000.0, 3.0)).unwrap();
        let doc = &s.session().unwrap().doc;
        let surface = crate::devices3d_ui::surfaces(doc, space)[0].0;
        s.restricted_area_3d(surface, (0.0, 0.0), (100.0, 100.0))
            .unwrap();
        s.cutout_ui = CutoutUi {
            kind: DrillType::Rectangle,
            subtype: Subtype::Rounded,
            dimensions: [40.0, 20.0, 3.0],
            ..CutoutUi::default()
        };
        assert!(s.cutout_3d(surface, (50.0, 50.0)).is_err(), "restricted");
        let id = s.cutout_3d(surface, (500.0, 500.0)).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(doc.get(id).unwrap().parent, Some(surface));
        assert_eq!(meshes(doc, space, true).len(), 1);
        s.cutout_ui.pattern = "NONE".into();
        assert!(s.cutouts_from_pattern(surface, (0.0, 0.0)).is_err());
        s.view3d.drilling_view = true;
        s.sync_view3d();
    }
}
