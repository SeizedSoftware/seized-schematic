//! Cut-outs, restricted cut-out areas and the drilling view in the application (T8.23,
//! ADR-0138; spec P3D-011, P3D-019, P3D-021): cut-outs held by their handles, singly, in a
//! row or from a drilling pattern; restricted cut-out areas between two points; both edited
//! in a dialog; the drilling view's holes drawn through the transparent placements.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use eframe::egui;
use seized_core::arrange3d::{Arrangement, Handle};
use seized_core::collision3d as c3;
use seized_core::command::Change;
use seized_core::drilling::{self as dr, Cutout, DrillType, Group, Subtype};
use seized_core::format::Choice;
use seized_core::logic3d::{self as lg, Kind, Limits};
use seized_core::object::{Document, Object, ObjectId};
use seized_core::units::{Quantity, Unit, UnitGroup};
use seized_geom::model3d::Model;
use seized_geom::view3d::{Mesh, v3};

use crate::i18n::I18n;
use crate::state::{AppState, Dialog};

/// A user outline's points, as read from its file at that time.
type Shapes = HashMap<String, (Instant, Option<Vec<(f64, f64)>>)>;

/// The options of placing cut-outs (P3D-019).
#[derive(Debug)]
pub struct CutoutUi {
    /// What is placed, at (0, 0); its angle is the arrangement's.
    pub cutout: Cutout,
    /// From drilling pattern: its name.
    pub pattern: String,
    /// The handle, the angle and how several follow each other.
    pub arrangement: Arrangement,
    pub count: usize,
    /// The diameters used last in this session, the latest first.
    latest: Vec<f64>,
    shapes: RefCell<Shapes>,
}

impl Default for CutoutUi {
    fn default() -> Self {
        CutoutUi {
            cutout: Cutout {
                kind: DrillType::Drill,
                subtype: Subtype::Square,
                at: (0.0, 0.0),
                angle: 0.0,
                dimensions: [5.0, 0.0, 0.0],
                outline: String::new(),
                always: false,
            },
            pattern: String::new(),
            arrangement: Arrangement {
                handle: Handle { column: 1, row: 1 },
                graphical: true,
                distance: 10.0,
                ..Arrangement::default()
            },
            count: 1,
            latest: Vec::new(),
            shapes: RefCell::default(),
        }
    }
}

impl CutoutUi {
    /// [A] (P3D-019): the centre, then the eight points around it; what has an origin of its
    /// own, a pattern or an outline, is held by that before.
    pub fn next_handle(&mut self, pattern: bool) {
        let own = pattern || self.cutout.kind == DrillType::Outline;
        let centre = Handle { column: 1, row: 1 };
        let a = &mut self.arrangement;
        if a.graphical {
            a.graphical = false;
            a.handle = if own { centre } else { centre.next() };
        } else if own && a.handle.next() == centre {
            a.graphical = true;
        } else {
            a.handle = a.handle.next();
        }
    }

    fn used(&mut self, cutouts: &[Cutout]) {
        /// As many diameters are remembered.
        const REMEMBERED: usize = 5;
        for c in cutouts.iter().filter(|c| !c.kind.turns()) {
            self.latest.retain(|d| *d != c.dimensions[0]);
            self.latest.insert(0, c.dimensions[0]);
        }
        self.latest.truncate(REMEMBERED);
    }
}

/// The properties of a placed cut-out or a locked area (P3D-019…021).
#[derive(Debug, Clone, PartialEq)]
pub struct AreaDialog {
    pub id: ObjectId,
    pub what: OnSurface,
    error: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum OnSurface {
    Cutout(Cutout),
    /// Its lower left corner, width and height.
    Area([f64; 4]),
}

impl AreaDialog {
    pub fn title(&self) -> &'static str {
        match self.what {
            OnSurface::Cutout(_) => "Cut-out",
            OnSurface::Area(_) => "Locked area",
        }
    }
}

/// A hole's colour in the drilling view: pattern holes and placed cut-outs.
pub const HOLE_COLOR: [f32; 4] = [0.85, 0.1, 0.1, 1.0];
pub const CUTOUT_COLOR: [f32; 4] = [0.1, 0.3, 0.9, 1.0];

fn surface_of(doc: &Document, id: ObjectId) -> Result<&Object, String> {
    doc.get(id)
        .filter(|o| lg::kind(o) == Some(Kind::MountingSurface))
        .ok_or_else(|| "Select a mounting surface".into())
}

impl AppState {
    /// The points of the user outline `name`, from the macros folder. The file is read again
    /// after a moment, so one edited meanwhile shows.
    pub(crate) fn outline_shape(&self, name: &str) -> Option<Vec<(f64, f64)>> {
        const KEPT: Duration = Duration::from_secs(2);
        let mut shapes = self.cutout_ui.shapes.borrow_mut();
        let entry = shapes
            .entry(name.to_string())
            .and_modify(|e| {
                if e.0.elapsed() > KEPT {
                    *e = (
                        Instant::now(),
                        crate::machining_ui::outline_polyline(&self.macros_dir, name),
                    );
                }
            })
            .or_insert_with(|| {
                (
                    Instant::now(),
                    crate::machining_ui::outline_polyline(&self.macros_dir, name),
                )
            });
        entry.1.clone()
    }

    /// The drilling patterns to choose from: the project's and those of the parts database.
    fn pattern_names(&self) -> Vec<String> {
        let project = self.session().map(|s| &s.doc);
        let parts = self.parts.as_ref().map(|p| &p.session.doc);
        let mut names: Vec<String> = [project, parts]
            .into_iter()
            .flatten()
            .flat_map(|d| d.of_class(dr::PATTERN_CLASS))
            .map(|o| o.text(dr::NAME_KEY).to_string())
            .filter(|n| !n.is_empty())
            .collect();
        names.sort_unstable();
        names.dedup();
        names
    }

    /// What the options place: the cut-out, or with `pattern` those of the drilling pattern.
    fn cutout_group(&self, pattern: bool) -> Result<Group, String> {
        let u = &self.cutout_ui;
        let cutouts = if pattern {
            let name = u.pattern.trim();
            if name.is_empty() {
                return Err("Choose a drilling pattern".into());
            }
            let project = self.session().map(|s| &s.doc);
            let parts = self.parts.as_ref().map(|p| &p.session.doc);
            [project, parts]
                .into_iter()
                .flatten()
                .find_map(|d| Some(dr::holes(d, dr::pattern(d, name)?, (0.0, 0.0), None)))
                .ok_or_else(|| format!("There is no drilling pattern {name}"))?
        } else {
            u.cutout.check()?;
            vec![u.cutout.clone()]
        };
        Group::new(cutouts, &mut |n| self.outline_shape(n))
            .ok_or_else(|| "The drilling pattern has no cut-outs".into())
    }

    /// The cut-outs the options place at `at` of a mounting surface.
    pub(crate) fn cutouts_at(&self, at: (f64, f64), pattern: bool) -> Result<Vec<Cutout>, String> {
        let u = &self.cutout_ui;
        Ok(self
            .cutout_group(pattern)?
            .row(u.count.max(1), at, &u.arrangement))
    }

    /// Cut-out and From drilling pattern (P3D-019): what the options place at `at` on
    /// mounting surface `surface`, every hole an object of its own.
    pub fn place_cutouts(
        &mut self,
        surface: ObjectId,
        at: (f64, f64),
        pattern: bool,
    ) -> Result<Vec<ObjectId>, String> {
        let cutouts = self.cutouts_at(at, pattern)?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let s = surface_of(doc, surface)?;
        let objects = cutouts
            .iter()
            .map(|c| dr::insert(doc, s, c))
            .collect::<Result<Vec<_>, _>>()?;
        let ids = objects.iter().map(|o| o.id).collect();
        let label = if pattern {
            "Cut-outs from drilling pattern"
        } else {
            "Cut-out"
        };
        self.commit_3d(label, objects.into_iter().map(Change::Insert).collect())?;
        self.cutout_ui.used(&cutouts);
        Ok(ids)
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
            surface_of(doc, surface)?,
            a.0.min(b.0),
            a.1.min(b.1),
            (a.0 - b.0).abs(),
            (a.1 - b.1).abs(),
        )?;
        let id = o.id;
        self.commit_3d("Restricted cut-out area", vec![Change::Insert(o)])?;
        Ok(id)
    }

    /// The locked area of `surface` at `at`, the smallest where several overlap, with its
    /// sides (P3D-020, P3D-021).
    pub(crate) fn area_at(&self, surface: ObjectId, at: (f64, f64)) -> Option<(ObjectId, Limits)> {
        let doc = &self.session()?.doc;
        doc.children(surface)
            .filter(|o| o.class == c3::LOCKED_CLASS)
            .filter_map(|o| Some((o.id, c3::rect(o)?)))
            .filter(|(_, [x, y, w, h])| {
                (*x..=x + w).contains(&at.0) && (*y..=y + h).contains(&at.1)
            })
            .min_by(|a, b| (a.1[2] * a.1[3]).total_cmp(&(b.1[2] * b.1[3])))
            .map(|(id, r)| (id, limits_of(r)))
    }

    /// The cut-out drawn where `ray` first meets an item (P3D-019), the last placed where
    /// several overlap. Only the drilling view draws them.
    pub(crate) fn cutout_under(&self, ray: &seized_geom::pick3d::Ray) -> Option<ObjectId> {
        /// How near a contour that encloses nothing, the cross of a missing outline, counts.
        const NEAR: f64 = 3.0;
        if !self.view3d.drilling_view {
            return None;
        }
        let doc = &self.session()?.doc;
        let hit = self.view3d.picker.faces(ray).into_iter().next()?;
        let surface = seized_core::arrange3d::surface_at(doc, hit.id, hit.point, hit.normal)?;
        let q = lg::world(doc, surface).inverse().apply(hit.point);
        doc.children(surface.id)
            .filter_map(|o| Some((o.id, dr::cutout_of(o)?.0)))
            .filter(|(_, c)| {
                let lines = self.cutout_symbol(c);
                match lines.first() {
                    Some(l) if l.len() > 2 => encloses(l, (q.x, q.y)),
                    _ => (q.x - c.at.0).hypot(q.y - c.at.1) <= NEAR,
                }
            })
            .map(|(id, _)| id)
            .last()
    }

    /// Locked area `id` reaches over `to` (P3D-020, P3D-021).
    pub(crate) fn resize_area_3d(&mut self, id: ObjectId, to: Limits) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = doc.get(id).ok_or("the locked area no longer exists")?;
        let c = c3::resize_area(o, to)?;
        self.commit_3d("Change size of locked area", vec![c])
    }

    /// Opens the properties of cut-out or locked area `id`; whether it is one.
    pub(crate) fn open_area_properties(&mut self, id: ObjectId) -> bool {
        let what = self.session().and_then(|s| {
            let o = s.doc.get(id)?;
            dr::cutout_of(o)
                .map(|(c, _)| OnSurface::Cutout(c))
                .or_else(|| c3::rect(o).map(OnSurface::Area))
        });
        let Some(what) = what else { return false };
        self.dialog = Some(Dialog::Area(Box::new(AreaDialog {
            id,
            what,
            error: None,
        })));
        true
    }

    /// Stores what the dialog shows.
    pub fn apply_area_properties(&mut self, d: &AreaDialog) -> Result<(), String> {
        match &d.what {
            OnSurface::Area(r) => self.resize_area_3d(d.id, limits_of(*r)),
            OnSurface::Cutout(c) => {
                let doc = &self.session().ok_or("no project is open")?.doc;
                let o = doc.get(d.id).ok_or("the cut-out no longer exists")?;
                let mut c = c.clone();
                if !c.kind.turns() {
                    c.angle = 0.0;
                }
                let changes = dr::change(doc, o, &c)?;
                self.commit_3d("Cut-out", changes)?;
                self.cutout_ui.used(&[c]);
                Ok(())
            }
        }
    }

    /// The drilling view's meshes for layout space `space` (P3D-011): every mounting
    /// surface's pattern holes (red) and placed cut-outs (blue) in their shapes, as short
    /// prisms through the surface; with `inherit`, the cut-outs bent busbars take over from
    /// the busbar below them (MFG-027).
    pub(crate) fn drilling_meshes(&self, space: ObjectId, inherit: bool) -> Vec<Mesh> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        let doc = &s.doc;
        let mut out = Vec::new();
        for item in seized_core::placement3d::items_in(doc, space) {
            if inherit {
                for (surface, c) in seized_core::copper::inherited(doc, item) {
                    if let Some(s) = doc.get(surface) {
                        self.hole_meshes(doc, s, &c, CUTOUT_COLOR, &mut out);
                    }
                }
            }
            for surface in lg::of_item(doc, item.id)
                .into_iter()
                .filter(|o| lg::kind(o) == Some(Kind::MountingSurface))
            {
                for h in dr::surface_holes(doc, surface) {
                    self.hole_meshes(doc, surface, &h.cutout, HOLE_COLOR, &mut out);
                }
                for (c, _) in doc.children(surface.id).filter_map(dr::cutout_of) {
                    self.hole_meshes(doc, surface, &c, CUTOUT_COLOR, &mut out);
                }
            }
        }
        out
    }

    /// The lines of cut-out `c` on its surface.
    pub(crate) fn cutout_symbol(&self, c: &Cutout) -> Vec<Vec<seized_geom::Point>> {
        let outline = (c.kind == DrillType::Outline).then(|| self.outline_shape(&c.outline));
        dr::symbol(c, outline.flatten().as_deref())
    }

    /// Cut-out `c` of `surface` as a prism; an outline without its file as a cross.
    fn hole_meshes(
        &self,
        doc: &Document,
        surface: &Object,
        c: &Cutout,
        color: [f32; 4],
        out: &mut Vec<Mesh>,
    ) {
        /// How far a prism stands out on both sides, mm.
        const OUT: f64 = 5.0;
        let w = seized_core::placement3d::world(doc, surface);
        let lines = self.cutout_symbol(c);
        if lines.iter().any(|l| l.len() < 3) {
            for l in &lines {
                let ends = |z: f64| [l[0], l[1]].map(|p| w.apply(v3(p.x, p.y, z)));
                let [a, b] = ends(0.0);
                out.extend(crate::routing3d_ui::bar(a, b, 1.0, color));
            }
            return;
        }
        let m = Model::extrusion(&lines, 2.0 * OUT);
        out.push(Mesh {
            // The extrusion runs along X with the contour in Y and Z.
            positions: m
                .positions
                .iter()
                .map(|p| w.apply(v3(p.y, p.z, p.x - OUT)))
                .collect(),
            triangles: m.triangles,
            color,
            vertex_colors: Vec::new(),
            surface: None,
        });
    }
}

/// Whether the closed line through `points` goes around `(x, y)`.
fn encloses(points: &[seized_geom::Point], (x, y): (f64, f64)) -> bool {
    let ends = points.iter().zip(points.iter().cycle().skip(1));
    let crossed = ends
        .filter(|(a, b)| (a.y > y) != (b.y > y) && x < a.x + (y - a.y) * (b.x - a.x) / (b.y - a.y));
    crossed.count() % 2 == 1
}

fn limits_of([x, y, w, h]: [f64; 4]) -> Limits {
    Limits {
        min: (x, y),
        max: (x + w, y + h),
    }
}

/// A length shown and typed in the display unit; one typed with its unit ("1/4 in" is not a
/// number, "0.25 in" is) is converted.
pub(crate) fn length_field(ui: &mut egui::Ui, unit: &'static Unit, v: &mut f64) -> egui::Response {
    ui.add(
        egui::DragValue::new(v)
            .speed(unit.to_base(0.1))
            .custom_formatter(move |mm, _| {
                let text = format!("{:.4}", unit.from_base(mm));
                let text = text.trim_end_matches('0').trim_end_matches('.');
                format!("{text} {}", unit.symbol)
            })
            .custom_parser(move |text| {
                Quantity::parse(UnitGroup::Length, text, Some(unit))
                    .ok()
                    .map(|q| q.base)
            }),
    )
}

/// The fields of a cut-out (P3D-019): type, subtype, dimensions and outline file.
fn cutout_fields(
    ui: &mut egui::Ui,
    c: &mut Cutout,
    i: &I18n,
    unit: &'static Unit,
    diameters: &[f64],
    outlines: &[String],
) {
    let l = ui.label(i.tr("Drill type"));
    crate::widgets::choice(ui, "cutout_kind", i.tr(c.kind.name()), |ui| {
        for k in DrillType::ALL.iter().copied() {
            ui.selectable_value(&mut c.kind, k, i.tr(k.name()));
        }
    })
    .labelled_by(l.id);
    if c.kind == DrillType::Rectangle {
        let l = ui.label(i.tr("Subtype"));
        crate::widgets::choice(ui, "cutout_subtype", i.tr(c.subtype.name()), |ui| {
            for k in Subtype::ALL.iter().copied() {
                ui.selectable_value(&mut c.subtype, k, i.tr(k.name()));
            }
        })
        .labelled_by(l.id);
    }
    for (k, label) in c.kind.dimensions().iter().enumerate() {
        let corner = c.kind == DrillType::Rectangle && k == 2;
        if corner && c.subtype == Subtype::Square {
            continue;
        }
        let l = ui.label(i.tr(label));
        length_field(ui, unit, &mut c.dimensions[k]).labelled_by(l.id);
        c.dimensions[k] = c.dimensions[k].clamp(0.0, 10_000.0);
    }
    // The diameters the project uses, and the latest.
    if !c.kind.turns() && !diameters.is_empty() {
        let shown = |d: f64| format!("Ø {:.2} {}", unit.from_base(d), unit.symbol);
        let l = ui.label(i.tr("Used diameters"));
        crate::widgets::choice(ui, "used_diameters", &shown(c.dimensions[0]), |ui| {
            for d in diameters {
                if ui
                    .selectable_label(*d == c.dimensions[0], shown(*d))
                    .clicked()
                {
                    c.dimensions[0] = *d;
                }
            }
        })
        .labelled_by(l.id);
    }
    if c.kind == DrillType::Outline {
        let l = ui.label(i.tr("Outline file"));
        crate::widgets::choice(ui, "cutout_outline", &c.outline.clone(), |ui| {
            for name in outlines {
                ui.selectable_value(&mut c.outline, name.clone(), name);
            }
        })
        .labelled_by(l.id);
        if outlines.is_empty() {
            ui.weak(i.tr("The macros folder holds no NC outlines"));
        }
    }
}

/// Cut-outs `cutouts` as a drilling pattern looks from above (MFG-038), its origin marked;
/// `h` high.
pub(crate) fn pattern_picture(state: &AppState, ui: &mut egui::Ui, cutouts: &[Cutout], h: f32) {
    let lines: Vec<Vec<seized_geom::Point>> = cutouts
        .iter()
        .flat_map(|c| state.cutout_symbol(c))
        .collect();
    let mut b = seized_geom::Rect {
        min: seized_geom::Point::ORIGIN,
        max: seized_geom::Point::ORIGIN,
    };
    for p in lines.iter().flatten() {
        b.min = seized_geom::pt(b.min.x.min(p.x), b.min.y.min(p.y));
        b.max = seized_geom::pt(b.max.x.max(p.x), b.max.y.max(p.y));
    }
    let size = egui::vec2(ui.available_width().min(1.6 * h), h);
    let (r, painter) = ui.allocate_painter(size, egui::Sense::hover());
    let v = ui.visuals();
    painter.rect_filled(r.rect, 2.0, v.extreme_bg_color);
    let across = (b.max.x - b.min.x).max(1.0) as f32;
    let high = (b.max.y - b.min.y).max(1.0) as f32;
    let scale = 0.88 * (size.x / across).min(size.y / high);
    let on = |p: &seized_geom::Point| {
        r.rect.center()
            + egui::vec2(
                (p.x as f32) - (b.min.x + b.max.x) as f32 / 2.0,
                (b.min.y + b.max.y) as f32 / 2.0 - (p.y as f32),
            ) * scale
    };
    let origin = on(&seized_geom::Point::ORIGIN);
    let axes = egui::Stroke::new(1.0, v.error_fg_color);
    painter.line_segment([origin, origin + egui::vec2(12.0, 0.0)], axes);
    painter.line_segment([origin, origin - egui::vec2(0.0, 12.0)], axes);
    let stroke = egui::Stroke::new(1.5, v.text_color());
    for l in &lines {
        painter.line(l.iter().map(on).collect(), stroke);
    }
}

impl AppState {
    /// The NC outlines of the macros folder by name (P3D-019 user-defined outline).
    pub(crate) fn nc_outline_names(&self) -> Vec<String> {
        use seized_core::outline::Kind;
        self.outline_files()
            .iter()
            .filter(|p| p.extension().is_some_and(|e| e == Kind::Nc.extension()))
            .filter_map(|p| Some(p.file_stem()?.to_string_lossy().into_owned()))
            .collect()
    }

    fn offered_diameters(&self) -> Vec<f64> {
        let mut out = self.cutout_ui.latest.clone();
        for d in self
            .session()
            .map(|s| dr::used_diameters(&s.doc))
            .unwrap_or_default()
        {
            if !out.contains(&d) {
                out.push(d);
            }
        }
        out
    }
}

/// The options above the view while cut-outs are placed (P3D-019), one or with `pattern`
/// those of a drilling pattern.
pub fn options_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, pattern: bool) {
    let unit = state.length_unit();
    if pattern {
        let names = state.pattern_names();
        let l = ui.label(i.tr("Drilling pattern"));
        let chosen = &mut state.cutout_ui.pattern;
        crate::widgets::choice(ui, "cutout_pattern", &chosen.clone(), |ui| {
            for n in &names {
                ui.selectable_value(chosen, n.clone(), n);
            }
        })
        .labelled_by(l.id);
        if names.is_empty() {
            ui.weak(i.tr("There are no drilling patterns"));
        }
    } else {
        let (diameters, outlines) = (state.offered_diameters(), state.nc_outline_names());
        let c = &mut state.cutout_ui.cutout;
        cutout_fields(ui, c, i, unit, &diameters, &outlines);
    }
    let u = &mut state.cutout_ui;
    let own = pattern || u.cutout.kind == DrillType::Outline;
    const ORIGIN: &str = "Origin";
    let centre = Handle { column: 1, row: 1 };
    let a = &mut u.arrangement;
    let label = match (a.graphical, own) {
        (true, true) => ORIGIN,
        (true, false) => centre.label(),
        _ => a.handle.label(),
    };
    egui::ComboBox::from_label(i.tr("Handle"))
        .selected_text(i.tr(label))
        .show_ui(ui, |ui| {
            if own && ui.selectable_label(a.graphical, i.tr(ORIGIN)).clicked() {
                a.graphical = true;
            }
            for h in Handle::ALL {
                let on = label == h.label();
                if ui.selectable_label(on, i.tr(h.label())).clicked() {
                    (a.handle, a.graphical) = (h, false);
                }
            }
        });
    let l = ui.label(i.tr("Angle"));
    let turns = pattern || u.cutout.kind.turns();
    if !turns {
        a.angle = 0.0;
    }
    ui.add_enabled(
        turns,
        egui::DragValue::new(&mut a.angle)
            .range(-360.0..=360.0)
            .suffix("°"),
    )
    .labelled_by(l.id);
    ui.label(i.tr("Offset"));
    for v in [&mut a.offset.0, &mut a.offset.1] {
        length_field(ui, unit, v);
    }
    let l = ui.label(i.tr("Number"));
    ui.add(egui::DragValue::new(&mut u.count).range(1..=500))
        .labelled_by(l.id);
    if u.count > 1 {
        crate::tools3d_ui::row_fields(ui, i, a, &[seized_core::arrange3d::PlacingMode::Individual]);
    }
}

/// The dialog of a cut-out or locked area; whether it is done.
pub fn dialog_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut AreaDialog) -> bool {
    let unit = state.length_unit();
    egui::Grid::new("area_properties")
        .num_columns(2)
        .show(ui, |ui| {
            let length = |ui: &mut egui::Ui, label: &str, v: &mut f64| {
                let l = ui.label(i.tr(label));
                length_field(ui, unit, v).labelled_by(l.id);
                ui.end_row();
            };
            match &mut d.what {
                OnSurface::Area([x, y, w, h]) => {
                    length(ui, "X position", x);
                    length(ui, "Y position", y);
                    length(ui, "Width", w);
                    length(ui, "Height", h);
                }
                OnSurface::Cutout(c) => {
                    length(ui, "X position", &mut c.at.0);
                    length(ui, "Y position", &mut c.at.1);
                    let l = ui.label(i.tr("Angle"));
                    ui.add_enabled(
                        c.kind.turns(),
                        egui::DragValue::new(&mut c.angle)
                            .range(-360.0..=360.0)
                            .suffix("°"),
                    )
                    .labelled_by(l.id);
                    ui.end_row();
                }
            }
        });
    if let OnSurface::Cutout(c) = &mut d.what {
        let (diameters, outlines) = (state.offered_diameters(), state.nc_outline_names());
        ui.horizontal_wrapped(|ui| cutout_fields(ui, c, i, unit, &diameters, &outlines));
    }
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
    }
    let mut done = false;
    ui.horizontal(|ui| {
        if ui
            .add_enabled(state.can_edit(), egui::Button::new(i.tr("OK")))
            .clicked()
        {
            match state.apply_area_properties(d) {
                Ok(()) => done = true,
                Err(e) => d.error = Some(e),
            }
        }
        done |= ui.button(i.tr("Cancel")).clicked();
    });
    done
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
        let c = &mut s.cutout_ui.cutout;
        (c.kind, c.subtype) = (DrillType::Rectangle, Subtype::Rounded);
        c.dimensions = [40.0, 20.0, 3.0];
        let refused = s.place_cutouts(surface, (50.0, 50.0), false);
        assert!(refused.is_err(), "restricted");
        let id = s.place_cutouts(surface, (500.0, 500.0), false).unwrap()[0];
        let doc = &s.session().unwrap().doc;
        assert_eq!(doc.get(id).unwrap().parent, Some(surface));
        assert_eq!(s.drilling_meshes(space, true).len(), 1);
        // Its properties: 60 wide now, and not to be moved into the restricted area.
        assert!(s.open_area_properties(id));
        let Some(Dialog::Area(mut d)) = s.dialog.take() else {
            panic!("no dialog");
        };
        if let OnSurface::Cutout(c) = &mut d.what {
            c.dimensions[0] = 60.0;
        }
        s.apply_area_properties(&d).unwrap();
        if let OnSurface::Cutout(c) = &mut d.what {
            c.at = (50.0, 50.0);
        }
        assert!(s.apply_area_properties(&d).is_err());
        let doc = &s.session().unwrap().doc;
        let (now, _) = dr::cutout_of(doc.get(id).unwrap()).unwrap();
        assert_eq!((now.at, now.dimensions[0]), ((500.0, 500.0), 60.0));
        // Three drill holes in a row, 20 mm from centre to centre; the diameter is offered.
        let u = &mut s.cutout_ui;
        u.cutout.kind = DrillType::Drill;
        u.cutout.dimensions = [6.5, 0.0, 0.0];
        u.count = 3;
        u.arrangement.distance = 20.0;
        u.arrangement.reference = seized_core::mechanics3d::DistanceReference::Centers;
        let row = s.place_cutouts(surface, (200.0, 200.0), false).unwrap();
        assert_eq!(row.len(), 3);
        let doc = &s.session().unwrap().doc;
        let (last, _) = dr::cutout_of(doc.get(row[2]).unwrap()).unwrap();
        assert!((last.at.0 - 240.0).abs() < 0.1, "{last:?}");
        assert_eq!(s.offered_diameters(), [6.5]);
        // The restricted area is made smaller, and lets go of its corner.
        let (area, _) = s.area_at(surface, (90.0, 90.0)).unwrap();
        s.resize_area_3d(area, limits_of([0.0, 0.0, 80.0, 80.0]))
            .unwrap();
        assert!(s.area_at(surface, (90.0, 90.0)).is_none());
        s.cutout_ui.pattern = "NONE".into();
        assert!(s.place_cutouts(surface, (0.0, 0.0), true).is_err());
        s.view3d.drilling_view = true;
        s.sync_view3d();
    }
}
