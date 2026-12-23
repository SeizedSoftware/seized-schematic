//! The outline editor (T8.22, ADR-0125; spec MD-054…059, MFG-006, MFG-036): outlines of the
//! macros folder created with their type, opened, copied and saved; elements typed in mm and
//! drawn in a preview; the origin and definition points; rotate and flip with copy; Check
//! and Clean up; NC records with drill holes and fins; outlines and drilling patterns read
//! from Perforex/Secarex files.

use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::action::ActionRegistry;
use seized_core::outline::{self as ol, Approach, Element, Kind, NcRecord, Outline, PointKind};
use seized_geom::{Point, pt};
use seized_store::outline_file;

use crate::state::AppState;

/// The element kinds the editor draws (MD-054).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Draw {
    Line,
    Rectangle,
    Circle,
    Arc,
}

/// The outline editor's state.
#[derive(Debug, Clone, PartialEq)]
pub struct OutlineEditor {
    /// The open outline and its file; none while choosing.
    pub open: Option<(PathBuf, Outline)>,
    pub dirty: bool,
    /// New outline: name and type (MD-056).
    pub name: String,
    pub kind: Kind,
    /// The element drawn next: kind and its numbers (two points; or centre, radius and
    /// angles; or corner and size).
    pub draw: Draw,
    pub a: (f64, f64),
    pub b: (f64, f64),
    pub radius: f64,
    pub angles: (f64, f64),
    /// Definition point kind, position and direction (MD-055).
    pub point_kind: PointKind,
    pub at: (f64, f64),
    pub direction: f64,
    /// Rotate (centre, angle) or flip (axis through `a` and `b`), with copy (MD-056).
    pub center: (f64, f64),
    pub angle: f64,
    pub copy: bool,
    /// NC record (MD-058): machine, description, cutter, approach distance (0: tangential
    /// arc), start point; drill diameter and fin width at `at`.
    pub machine: String,
    pub description: String,
    pub cutter: f64,
    pub approach: f64,
    pub start: (f64, f64),
    pub drill: f64,
    pub fin: f64,
    /// MFG-036: the NC file read.
    pub import_path: String,
    /// What Check found, and other messages.
    pub messages: Vec<String>,
}

impl Default for OutlineEditor {
    fn default() -> Self {
        OutlineEditor {
            open: None,
            dirty: false,
            name: String::new(),
            kind: Kind::Extrusion,
            draw: Draw::Line,
            a: (0.0, 0.0),
            b: (100.0, 0.0),
            radius: 10.0,
            angles: (0.0, 90.0),
            point_kind: PointKind::MountingSurface,
            at: (0.0, 0.0),
            direction: 0.0,
            center: (0.0, 0.0),
            angle: 90.0,
            copy: false,
            machine: "perforex_bc".into(),
            description: String::new(),
            cutter: 3.0,
            approach: 0.0,
            start: (0.0, 0.0),
            drill: 5.0,
            fin: 4.0,
            import_path: String::new(),
            messages: Vec::new(),
        }
    }
}

/// A command of the outline editor.
#[derive(Debug, Clone, PartialEq)]
pub enum OutlineAsk {
    New,
    Open(PathBuf),
    Copy,
    Save,
    Close,
    AddElement,
    RemoveElement(usize),
    AddPoint,
    RemovePoint(usize),
    MoveOrigin,
    Rotate,
    Flip,
    Check,
    CleanUp,
    AddRecord,
    RemoveRecord(usize),
    AddDrill(usize),
    AddFin(usize),
    Import,
}

/// The drill diameters the editor offers until machines bring their own (T8.25).
pub const DRILLS: [f64; 8] = [3.0, 3.5, 4.5, 5.5, 6.5, 8.5, 10.5, 12.5];

fn p((x, y): (f64, f64)) -> Point {
    pt(x, y)
}

impl AppState {
    /// The outlines of the macros folder.
    pub fn outline_files(&self) -> Vec<PathBuf> {
        outline_file::list(&self.macros_dir)
    }

    fn outline_mut(&mut self) -> Result<&mut Outline, String> {
        self.outline_editor
            .open
            .as_mut()
            .map(|(_, o)| o)
            .ok_or_else(|| "Open an outline".into())
    }

    /// Runs a command of the outline editor.
    pub fn run_outline(&mut self, ask: OutlineAsk) -> Result<(), String> {
        let e = self.outline_editor.clone();
        let changed = !matches!(
            ask,
            OutlineAsk::Open(_)
                | OutlineAsk::Save
                | OutlineAsk::Close
                | OutlineAsk::Check
                | OutlineAsk::Copy
                | OutlineAsk::New
                | OutlineAsk::Import
        );
        match ask {
            OutlineAsk::New => {
                let name = e.name.trim();
                if name.is_empty() {
                    return Err("Enter the outline's name".into());
                }
                let path = outline_file::path_of(&self.macros_dir, name, e.kind);
                let o = Outline::new(e.kind);
                outline_file::save(&path, &o, false)?;
                self.outline_editor.open = Some((path, o));
            }
            OutlineAsk::Open(path) => {
                let o = outline_file::load(&path)?;
                self.outline_editor.open = Some((path, o));
                self.outline_editor.dirty = false;
            }
            OutlineAsk::Copy => {
                let (from, _) = e.open.as_ref().ok_or("Open an outline")?;
                let name = e.name.trim();
                if name.is_empty() {
                    return Err("Enter the copy's name".into());
                }
                let to = outline_file::copy(from, &self.macros_dir, name)?;
                self.run_outline(OutlineAsk::Open(to))?;
            }
            OutlineAsk::Save => {
                let (path, o) = e.open.as_ref().ok_or("Open an outline")?;
                outline_file::save(path, o, true)?;
                self.outline_editor.dirty = false;
            }
            OutlineAsk::Close => {
                self.outline_editor.open = None;
                self.outline_editor.dirty = false;
            }
            OutlineAsk::AddElement => {
                let el = match e.draw {
                    Draw::Line => Element::Line {
                        a: p(e.a),
                        b: p(e.b),
                    },
                    Draw::Rectangle => Element::Rectangle {
                        corner: p(e.a),
                        width: e.b.0,
                        height: e.b.1,
                    },
                    Draw::Circle => Element::Circle {
                        center: p(e.a),
                        radius: e.radius,
                    },
                    Draw::Arc => Element::Arc {
                        center: p(e.a),
                        radius: e.radius,
                        start: e.angles.0,
                        end: e.angles.1,
                    },
                };
                self.outline_mut()?.elements.push(el);
            }
            OutlineAsk::RemoveElement(k) => {
                let o = self.outline_mut()?;
                if k < o.elements.len() {
                    o.elements.remove(k);
                }
            }
            OutlineAsk::AddPoint => {
                let name = ol::add_point(
                    self.outline_mut()?,
                    e.point_kind,
                    p(e.at),
                    Some(e.direction),
                )?;
                self.status = name;
            }
            OutlineAsk::RemovePoint(k) => {
                let o = self.outline_mut()?;
                if k < o.points.len() {
                    o.points.remove(k);
                }
            }
            OutlineAsk::MoveOrigin => self.outline_mut()?.origin = p(e.at),
            OutlineAsk::Rotate => {
                let o = self.outline_mut()?;
                let sel = ol::Selection::all(o);
                ol::rotate(o, &sel, p(e.center), e.angle, e.copy);
            }
            OutlineAsk::Flip => {
                let o = self.outline_mut()?;
                let sel = ol::Selection::all(o);
                ol::flip(o, &sel, p(e.a), p(e.b), e.copy)?;
            }
            OutlineAsk::Check => {
                let o = e.open.as_ref().ok_or("Open an outline")?;
                let m = ol::check(&o.1);
                self.status = if m.is_empty() {
                    self.i18n.tr("The outline is correct").to_string()
                } else {
                    format!("{} {}", m.len(), self.i18n.tr("problems found"))
                };
                self.outline_editor.messages = m;
            }
            OutlineAsk::CleanUp => {
                let n = ol::clean_up(self.outline_mut()?);
                self.status = format!("{n} {}", self.i18n.tr("elements removed"));
            }
            OutlineAsk::AddRecord => {
                let r = NcRecord {
                    machine: e.machine.trim().to_string(),
                    description: e.description.clone(),
                    cutter: e.cutter,
                    approach: if e.approach > 0.0 {
                        Approach::Straight(e.approach)
                    } else {
                        Approach::TangentialArc
                    },
                    start: p(e.start),
                    drills: Vec::new(),
                    fins: Vec::new(),
                };
                if r.machine.is_empty() {
                    return Err("Choose the machine".into());
                }
                ol::add_record(self.outline_mut()?, r)?;
            }
            OutlineAsk::RemoveRecord(k) => {
                let o = self.outline_mut()?;
                if k < o.records.len() {
                    o.records.remove(k);
                }
            }
            OutlineAsk::AddDrill(k) => {
                let o = self.outline_mut()?;
                let machine = o.records.get(k).ok_or("No such record")?.machine.clone();
                ol::add_drill(o, &machine, p(e.at), e.drill, &DRILLS)?;
            }
            OutlineAsk::AddFin(k) => {
                let o = self.outline_mut()?;
                let machine = o.records.get(k).ok_or("No such record")?.machine.clone();
                ol::add_fin(o, &machine, p(e.at), e.fin)?;
            }
            OutlineAsk::Import => {
                self.import_nc_file(Path::new(e.import_path.trim()))?;
            }
        }
        if changed {
            self.outline_editor.dirty = true;
        }
        Ok(())
    }

    /// Generate drilling patterns/outlines (MFG-036): an outline file becomes an NC outline
    /// of the macros folder, named after the file, with its record for the editor's machine;
    /// an item file is reported as its holes.
    pub fn import_nc_file(&mut self, path: &Path) -> Result<(), String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let program = seized_io::nc_import::parse(&text)?;
        let machine = self.outline_editor.machine.trim().to_string();
        match seized_io::nc_import::import(&program, &machine)? {
            seized_io::nc_import::Imported::Outline(o, refused) => {
                let name = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .ok_or("The file has no name")?;
                let to = outline_file::path_of(&self.macros_dir, name, Kind::Nc);
                outline_file::save(&to, &o, false)?;
                self.outline_editor.messages = refused.into_iter().collect();
                self.run_outline(OutlineAsk::Open(to))
            }
            seized_io::nc_import::Imported::Holes(holes) => {
                self.outline_editor.messages = holes
                    .iter()
                    .map(|(at, d)| format!("Ø{d} mm  X {} Y {}", at.x, at.y))
                    .collect();
                self.status = format!("{} {}", holes.len(), self.i18n.tr("holes read"));
                Ok(())
            }
        }
    }
}

fn pair(ui: &mut egui::Ui, v: &mut (f64, f64)) {
    ui.add(egui::DragValue::new(&mut v.0).speed(1.0));
    ui.add(egui::DragValue::new(&mut v.1).speed(1.0));
}

fn element_label(e: &Element) -> String {
    match e {
        Element::Line { a, b } => format!("Line {:.1},{:.1} - {:.1},{:.1}", a.x, a.y, b.x, b.y),
        Element::Polyline { points, closed } => {
            format!(
                "Polyline, {} points{}",
                points.len(),
                if *closed { ", closed" } else { "" }
            )
        }
        Element::Rectangle {
            corner,
            width,
            height,
        } => {
            format!(
                "Rectangle {:.1},{:.1} {width:.1} x {height:.1}",
                corner.x, corner.y
            )
        }
        Element::Circle { center, radius } => {
            format!("Circle {:.1},{:.1} R{radius:.1}", center.x, center.y)
        }
        Element::Arc {
            center,
            radius,
            start,
            end,
        } => {
            format!(
                "Arc {:.1},{:.1} R{radius:.1} {start:.0}..{end:.0}",
                center.x, center.y
            )
        }
        Element::Spline { .. } => "Spline (not allowed)".into(),
        Element::Ellipse { .. } => "Ellipse (not allowed)".into(),
        Element::Block { elements } => format!("Block of {} (not allowed)", elements.len()),
    }
}

/// The outline drawn into `rect`: contours, definition points, the origin (red circle) and
/// each record's tool path.
fn preview(ui: &mut egui::Ui, o: &Outline) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(320.0, 220.0), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 2.0, ui.visuals().extreme_bg_color);
    let contours = o.contours();
    let mut pts: Vec<Point> = contours.iter().flat_map(|c| c.polyline()).collect();
    pts.extend(o.points.iter().map(|d| d.at));
    pts.push(o.origin);
    if pts.len() < 2 {
        return;
    }
    let (min_x, max_x) = pts
        .iter()
        .fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.x), b.max(p.x)));
    let (min_y, max_y) = pts
        .iter()
        .fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.y), b.max(p.y)));
    let scale = ((rect.width() as f64 - 20.0) / (max_x - min_x).max(1.0))
        .min((rect.height() as f64 - 20.0) / (max_y - min_y).max(1.0));
    let to = |q: Point| {
        egui::pos2(
            rect.left() + 10.0 + ((q.x - min_x) * scale) as f32,
            rect.bottom() - 10.0 - ((q.y - min_y) * scale) as f32,
        )
    };
    let stroke = egui::Stroke::new(1.5, ui.visuals().text_color());
    for c in &contours {
        let line: Vec<egui::Pos2> = c.polyline().into_iter().map(to).collect();
        let shape = if c.closed {
            egui::Shape::closed_line(line, stroke)
        } else {
            egui::Shape::line(
                line,
                egui::Stroke::new(1.5, egui::Color32::from_rgb(220, 120, 0)),
            )
        };
        painter.add(shape);
    }
    for r in &o.records {
        if let Ok(steps) = ol::tool_path(o, r) {
            let path: Vec<egui::Pos2> = steps
                .iter()
                .map(|s| match *s {
                    ol::Step::Plunge(q)
                    | ol::Step::Line(q)
                    | ol::Step::Lift(q)
                    | ol::Step::Retract(q) => q,
                    ol::Step::Arc { to, .. } => to,
                })
                .map(to)
                .collect();
            painter.add(egui::Shape::line(
                path,
                egui::Stroke::new(1.0, egui::Color32::from_rgb(60, 160, 60)),
            ));
            painter.circle_stroke(
                to(r.start),
                4.0,
                egui::Stroke::new(1.0, egui::Color32::from_rgb(40, 90, 220)),
            );
        }
    }
    for d in &o.points {
        painter.circle_filled(to(d.at), 3.0, egui::Color32::from_rgb(40, 90, 220));
    }
    painter.circle_stroke(
        to(o.origin),
        5.0,
        egui::Stroke::new(1.5, egui::Color32::RED),
    );
}

/// The outline editor window.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    if !state.outline_editor_shown {
        return;
    }
    let i = state.i18n.clone();
    let files = state.outline_files();
    let mut e = std::mem::take(&mut state.outline_editor);
    let ask = std::cell::Cell::new(None);
    let mut shown = true;
    egui::Window::new(i.tr("Outline editor"))
        .open(&mut shown)
        .default_width(560.0)
        .show(ctx, |ui| {
            let button = |ui: &mut egui::Ui, label: &str, a: OutlineAsk| {
                if ui.button(i.tr(label)).clicked() {
                    ask.set(Some(a));
                }
            };
            ui.horizontal(|ui| {
                ui.label(i.tr("Name"));
                ui.add(egui::TextEdit::singleline(&mut e.name).desired_width(140.0));
                egui::ComboBox::from_id_salt("outline_kind")
                    .selected_text(i.tr(e.kind.label()))
                    .show_ui(ui, |ui| {
                        for k in [Kind::Extrusion, Kind::Nc, Kind::Form] {
                            ui.selectable_value(&mut e.kind, k, i.tr(k.label()));
                        }
                    });
                button(ui, "New", OutlineAsk::New);
                button(ui, "Copy", OutlineAsk::Copy);
            });
            egui::ComboBox::from_id_salt("outline_files")
                .selected_text(
                    e.open
                        .as_ref()
                        .and_then(|(p, _)| p.file_name())
                        .map_or_else(
                            || i.tr("Open…").to_string(),
                            |n| n.to_string_lossy().into_owned(),
                        ),
                )
                .show_ui(ui, |ui| {
                    for f in &files {
                        let name = f
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        if ui.selectable_label(false, name).clicked() {
                            ask.set(Some(OutlineAsk::Open(f.clone())));
                        }
                    }
                });
            // MFG-036.
            ui.horizontal(|ui| {
                ui.label(i.tr("NC file"));
                ui.add(egui::TextEdit::singleline(&mut e.import_path).desired_width(200.0));
                ui.label(i.tr("Machine"));
                ui.add(egui::TextEdit::singleline(&mut e.machine).desired_width(90.0));
                button(
                    ui,
                    "Generate drilling patterns/outlines",
                    OutlineAsk::Import,
                );
            });
            let Some((path, o)) = e.open.as_ref() else {
                return;
            };
            let kind = o.kind();
            ui.separator();
            ui.horizontal(|ui| {
                ui.strong(path.display().to_string());
                // MD-054: the type is shown, never edited.
                ui.label(format!("({})", i.tr(kind.label())));
                if e.dirty {
                    ui.label("*");
                }
                button(ui, "Save", OutlineAsk::Save);
                button(ui, "Close", OutlineAsk::Close);
                button(ui, "Check", OutlineAsk::Check);
                button(ui, "Clean up", OutlineAsk::CleanUp);
            });
            preview(ui, o);
            for m in &e.messages {
                ui.colored_label(egui::Color32::from_rgb(200, 120, 0), m);
            }
            ui.collapsing(i.tr("Elements"), |ui| {
                for (k, el) in o.elements.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(element_label(el));
                        if ui.small_button(i.tr("Delete")).clicked() {
                            ask.set(Some(OutlineAsk::RemoveElement(k)));
                        }
                    });
                }
            });
            ui.horizontal(|ui| {
                for (d, label) in [
                    (Draw::Line, "Line"),
                    (Draw::Rectangle, "Rectangle"),
                    (Draw::Circle, "Circle"),
                    (Draw::Arc, "Arc"),
                ] {
                    ui.selectable_value(&mut e.draw, d, i.tr(label));
                }
            });
            ui.horizontal(|ui| {
                ui.label(i.tr(match e.draw {
                    Draw::Line => "From, to",
                    Draw::Rectangle => "Corner, width and height",
                    Draw::Circle | Draw::Arc => "Centre",
                }));
                pair(ui, &mut e.a);
                if matches!(e.draw, Draw::Line | Draw::Rectangle) {
                    pair(ui, &mut e.b);
                } else {
                    ui.label(i.tr("Radius"));
                    ui.add(egui::DragValue::new(&mut e.radius).range(0.01..=10_000.0));
                }
                if e.draw == Draw::Arc {
                    ui.label(i.tr("Angles"));
                    pair(ui, &mut e.angles);
                }
                button(ui, "Insert", OutlineAsk::AddElement);
            });
            ui.horizontal(|ui| {
                ui.label(i.tr("Rotation point, angle"));
                pair(ui, &mut e.center);
                ui.add(egui::DragValue::new(&mut e.angle).range(-360.0..=360.0));
                ui.checkbox(&mut e.copy, i.tr("Copy"));
                button(ui, "Rotate", OutlineAsk::Rotate);
                button(ui, "Flip", OutlineAsk::Flip)
            })
            .response
            .on_hover_text(i.tr("Flip mirrors about the axis through the From and To points"));
            if kind == Kind::Extrusion {
                ui.separator();
                ui.label(i.tr("Outline definition points"));
                for (k, d) in o.points.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(format!("{}  {:.1},{:.1}", d.name(), d.at.x, d.at.y));
                        if ui.small_button(i.tr("Delete")).clicked() {
                            ask.set(Some(OutlineAsk::RemovePoint(k)));
                        }
                    });
                }
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt("outline_point_kind")
                        .selected_text(e.point_kind.label())
                        .show_ui(ui, |ui| {
                            for k in PointKind::ALL {
                                ui.selectable_value(&mut e.point_kind, k, k.label());
                            }
                        });
                    pair(ui, &mut e.at);
                    if e.point_kind == PointKind::GuideRailAligned {
                        ui.label(i.tr("Direction"));
                        ui.add(egui::DragValue::new(&mut e.direction).range(-360.0..=360.0));
                    }
                    button(ui, "Insert", OutlineAsk::AddPoint);
                    button(ui, "Move origin", OutlineAsk::MoveOrigin);
                });
                if let Some((w, d)) = ol::comb_cutout(o) {
                    ui.label(format!(
                        "{}: {w:.1} x {d:.1} mm",
                        i.tr("Wiring comb cut-out")
                    ));
                }
            } else {
                ui.separator();
                ui.label(i.tr("NC records"));
                for (k, r) in o.records.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(format!(
                            "{}  Ø{}  {} {}  {} {}",
                            r.machine,
                            r.cutter,
                            r.drills.len(),
                            i.tr("drill holes"),
                            r.fins.len(),
                            i.tr("fins")
                        ));
                        button(ui, "Generate drill hole", OutlineAsk::AddDrill(k));
                        button(ui, "Generate fin", OutlineAsk::AddFin(k));
                        if ui.small_button(i.tr("Delete")).clicked() {
                            ask.set(Some(OutlineAsk::RemoveRecord(k)));
                        }
                    });
                }
                ui.horizontal(|ui| {
                    ui.label(i.tr("Machine"));
                    ui.add(egui::TextEdit::singleline(&mut e.machine).desired_width(90.0));
                    ui.label(i.tr("Milling cutter"));
                    ui.add(egui::DragValue::new(&mut e.cutter).range(0.0..=50.0));
                    ui.label(i.tr("Approach"));
                    ui.add(egui::DragValue::new(&mut e.approach).range(0.0..=100.0))
                        .on_hover_text(
                            i.tr("0: tangential arc; else vertical straight from this distance"),
                        );
                });
                ui.horizontal(|ui| {
                    ui.label(i.tr("Start point"));
                    pair(ui, &mut e.start);
                    button(ui, "Generate NC record", OutlineAsk::AddRecord);
                });
                ui.horizontal(|ui| {
                    ui.label(i.tr("At"));
                    pair(ui, &mut e.at);
                    egui::ComboBox::from_id_salt("outline_drill")
                        .selected_text(format!("Ø{}", e.drill))
                        .show_ui(ui, |ui| {
                            for d in DRILLS {
                                ui.selectable_value(&mut e.drill, d, format!("Ø{d}"));
                            }
                        });
                    ui.label(i.tr("Fin width"));
                    ui.add(egui::DragValue::new(&mut e.fin).range(0.1..=50.0));
                });
            }
        });
    state.outline_editor = e;
    state.outline_editor_shown = shown;
    if let Some(a) = ask.into_inner()
        && let Err(err) = state.run_outline(a)
    {
        state.status = err;
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    use seized_core::action::ActionDef;
    r.register(
        ActionDef::new(
            "master.outlines",
            "Outlines…",
            "Create, open and edit extrusion and NC outlines of the macros folder",
        ),
        |s: &mut AppState, _| {
            s.outline_editor_shown = true;
            Ok(())
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outlines_are_created_edited_saved_and_imported() {
        // MD-054…059, MFG-006, MFG-036 through the application.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = crate::actions::tests::test_state(tmp.path());
        s.macros_dir = tmp.path().join("macros");
        assert!(s.run_outline(OutlineAsk::New).is_err(), "a name first");
        s.outline_editor.name = "Profile".into();
        s.outline_editor.kind = Kind::Extrusion;
        s.run_outline(OutlineAsk::New).unwrap();
        // A 100 × 50 rectangle and a counter-clockwise mounting surface on it.
        s.outline_editor.draw = Draw::Rectangle;
        s.outline_editor.a = (0.0, 0.0);
        s.outline_editor.b = (100.0, 50.0);
        s.run_outline(OutlineAsk::AddElement).unwrap();
        s.outline_editor.point_kind = PointKind::MountingSurface;
        for at in [(90.0, 50.0), (10.0, 50.0)] {
            s.outline_editor.at = at;
            s.run_outline(OutlineAsk::AddPoint).unwrap();
        }
        s.run_outline(OutlineAsk::Check).unwrap();
        assert!(
            s.outline_editor
                .messages
                .iter()
                .any(|m| m.contains("counter-clockwise")),
            "{:?}",
            s.outline_editor.messages
        );
        // Flip with copy: original and mirror image.
        s.outline_editor.a = (0.0, -10.0);
        s.outline_editor.b = (0.0, 10.0);
        s.outline_editor.copy = true;
        s.run_outline(OutlineAsk::Flip).unwrap();
        assert_eq!(s.outline_editor.open.as_ref().unwrap().1.elements.len(), 2);
        assert!(s.outline_editor.dirty);
        s.run_outline(OutlineAsk::Save).unwrap();
        s.outline_editor.name = "Profile 2".into();
        s.run_outline(OutlineAsk::Copy).unwrap();
        assert_eq!(s.outline_files().len(), 2);
        // MFG-036: an NC file becomes an NC outline of the macros folder with its record.
        let nc = tmp.path().join("Slot.nc");
        std::fs::write(&nc, "G0 X50 Y0 D3\nG1 X100\nG1 Y50\nG1 X0\nG1 Y0\nG1 X50\n").unwrap();
        s.outline_editor.import_path = nc.display().to_string();
        s.run_outline(OutlineAsk::Import).unwrap();
        let (path, o) = s.outline_editor.open.clone().unwrap();
        assert_eq!(path.extension().unwrap(), "sscho1");
        assert_eq!(o.records.len(), 1);
        // MD-058: a second record for the machine is refused; a drill of the list is not.
        s.outline_editor.start = (60.0, 0.0);
        assert!(s.run_outline(OutlineAsk::AddRecord).is_err());
        s.outline_editor.at = (10.0, 10.0);
        s.outline_editor.drill = 5.5;
        s.run_outline(OutlineAsk::AddDrill(0)).unwrap();
        s.outline_editor.at = (100.0, 25.0);
        s.run_outline(OutlineAsk::AddFin(0)).unwrap();
        assert!(s.outline_editor.dirty);
        s.run_outline(OutlineAsk::Save).unwrap();
        assert_eq!(outline_file::load(&path).unwrap().records[0].fins.len(), 1);
    }
}
