//! Entering coordinates (T2.9; spec GED-013, GED-037, GED-038, GED-039, GED-052, and the
//! relative entry of GED-017).
//!
//! Three ways in: the input box next to the cursor (typing a number while a command runs
//! opens it), the coordinate input dialog (absolute, in a chosen coordinate system) and the
//! relative coordinate input dialog (distance or angle and length). Each moves the keyboard
//! cursor and, while a command runs, picks the point there.

use eframe::egui;
use seized_core::coords::{CoordSystem, PageCoords};
use seized_core::object::ObjectId;
use seized_geom::{Point, pt};

use crate::i18n::I18n;
use crate::state::{AppState, Dialog};
use crate::tools::Tool;

/// What was typed into the input box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Entry {
    /// "x y": a point, or a distance from the previous point.
    Point(Point),
    /// "angle<length": a direction in degrees and a distance.
    Polar { angle: f64, length: f64 },
    /// One number: an angle (rotate).
    Number(f64),
}

/// Parses an input box entry. Numbers take a decimal point or comma (GED-013: the separator
/// follows the system; blanks separate the values, so both can be accepted).
pub fn parse_entry(text: &str) -> Result<Entry, String> {
    let num = |s: &str| {
        s.trim()
            .replace(',', ".")
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .ok_or_else(|| format!("'{}' is not a number", s.trim()))
    };
    let text = text.trim();
    if let Some((a, l)) = text.split_once('<') {
        return Ok(Entry::Polar {
            angle: num(a)?,
            length: num(l)?,
        });
    }
    match text.split_whitespace().collect::<Vec<_>>().as_slice() {
        [v] => Ok(Entry::Number(num(v)?)),
        [x, y] => Ok(Entry::Point(pt(num(x)?, num(y)?))),
        _ => Err("enter X and Y, or angle<length".into()),
    }
}

/// The open input box (GED-013).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InputBox {
    pub text: String,
    /// Take the keyboard on the next frame.
    pub focus: bool,
}

/// The coordinate systems offered by the coordinate input dialog (GED-038).
const SYSTEMS: [(&str, CoordSystem); 4] = [
    ("Graphic", CoordSystem::Graphical),
    ("Electrical engineering", CoordSystem::LogicalTop),
    ("Fluid power", CoordSystem::LogicalBottom),
    ("Process engineering", CoordSystem::LogicalBottom),
];

/// The coordinate input dialog (GED-038): jump to a position in a chosen system.
#[derive(Debug, Clone, PartialEq)]
pub struct CoordDialog {
    pub page: ObjectId,
    /// Index into the systems offered.
    pub system: usize,
    pub x: f64,
    pub y: f64,
    /// Where the cursor is (mm).
    pub current: Point,
}

/// The relative coordinate input dialog (GED-039): distance X/Y or angle and length from
/// the last point.
#[derive(Debug, Clone, PartialEq)]
pub struct RelativeDialog {
    pub page: ObjectId,
    /// The point the distance counts from (mm).
    pub from: Point,
    /// The active coordinate system, relative to `from`.
    pub coords: PageCoords,
    pub dx: f64,
    pub dy: f64,
    /// Degrees, counter-clockwise from the x axis.
    pub angle: f64,
    /// In the length unit.
    pub length: f64,
    /// The result lands on the nearest grid point: a graphical page with snap to grid on
    /// (GED-037). The page type decides, not a temporarily chosen system.
    pub snap: bool,
}

impl AppState {
    /// The coordinates of `page` as shown, with the base point and the editor's temporary
    /// system.
    pub fn page_coords(&self, page: ObjectId) -> Option<PageCoords> {
        let doc = &self.session()?.doc;
        let o = doc.get(page)?;
        let c = seized_core::page::PageRef(o).coords(doc);
        Some(PageCoords {
            system: self.canvas.coord_override.unwrap_or(c.system),
            base: self.base_point.filter(|(p, _)| *p == page).map(|b| b.1),
            ..c
        })
    }

    /// Where relative entries count from: the last point placed or the base point,
    /// whichever came later (GED-017).
    fn relative_origin(&self, page: ObjectId) -> Option<Point> {
        self.tools
            .last_point
            .filter(|(p, _)| *p == page)
            .map(|l| l.1)
    }

    /// An input box entry on `page` (GED-013): a command's first point counts from the
    /// origin, or the base point (graphical coordinates whatever the page's system), later
    /// ones from the previous point. Ctrl at the last value copies (GED-024, GED-029).
    pub fn input_entry(&mut self, page: ObjectId, text: &str, ctrl: bool) -> Result<(), String> {
        let entry = parse_entry(text)?;
        let unit = self.length_unit();
        let len = |v: f64| unit.to_base(v);
        let base = self
            .base_point
            .filter(|(p, _)| *p == page)
            .map_or(Point::ORIGIN, |b| b.1);
        let origin = match self.tools.active.reference() {
            None => base,
            Some(r) => self.relative_origin(page).unwrap_or(r),
        };
        let p = match entry {
            Entry::Point(d) => origin + pt(len(d.x), len(d.y)),
            Entry::Polar { angle, length } => origin.polar(len(length), angle),
            Entry::Number(v) => match &self.tools.active {
                // Change length takes a difference, fillet and chamfer a size (GED-015).
                Tool::ChangeLength { .. } | Tool::Round { .. } => {
                    return self
                        .construct_number(page, v)
                        .unwrap_or_else(|| Err("enter X and Y, or angle<length".into()));
                }
                Tool::Rotate { pivot: Some(c) } => c.polar(1.0, v),
                // A radius (GED-034): a point that far right of the centre.
                Tool::Curve(c) if v > 0.0 && c.radius_center().is_some() => c
                    .radius_center()
                    .map_or(origin, |center| center.polar(len(v), 0.0)),
                _ => return Err("enter X and Y, or angle<length".into()),
            },
        };
        self.jump_to(page, p, ctrl)
    }

    /// Moves the keyboard cursor to `p` (mm) and, while a command runs, picks it there.
    pub fn jump_to(&mut self, page: ObjectId, p: Point, ctrl: bool) -> Result<(), String> {
        let at = egui::pos2(p.x as f32, p.y as f32);
        if self.selected_page == Some(page) {
            self.canvas.key_cursor = Some(at);
            self.canvas.has_keys = true;
            let g = self.canvas.grid_mm.max(0.1);
            self.canvas.scroll_to(at, egui::vec2(g, g));
        }
        if self.tools.active.is_running() {
            let tol = self.canvas.tolerance_mm();
            self.pick_with(page, p, tol, ctrl)
        } else {
            Ok(())
        }
    }

    /// Opens the coordinate input dialog on the current page.
    pub fn open_coord_dialog(&mut self) -> Result<(), String> {
        let page = self.selected_page.ok_or("no page is open")?;
        let coords = self.page_coords(page).ok_or("the page no longer exists")?;
        let current = self.cursor_point();
        let system = SYSTEMS
            .iter()
            .position(|(_, s)| *s == coords.system)
            .unwrap_or(0);
        let shown = PageCoords {
            base: None,
            ..coords
        }
        .to_display(current);
        self.dialog = Some(Dialog::CoordInput(CoordDialog {
            page,
            system,
            x: shown.x,
            y: shown.y,
            current,
        }));
        Ok(())
    }

    /// Opens the relative coordinate input dialog on the current page.
    pub fn open_relative_dialog(&mut self) -> Result<(), String> {
        let page = self.selected_page.ok_or("no page is open")?;
        let coords = self.page_coords(page).ok_or("the page no longer exists")?;
        // While a command runs: from its last point, or the base point when that was set
        // later (GED-017); otherwise from the cursor, or the base point just set.
        let base = self.base_point.filter(|(p, _)| *p == page).map(|b| b.1);
        let from = if self.tools.active.is_running() {
            self.relative_origin(page).or(self.tools.active.reference())
        } else {
            base.filter(|b| self.relative_origin(page) == Some(*b))
        }
        .unwrap_or_else(|| self.cursor_point());
        let graphical_page = self
            .session()
            .and_then(|s| Some((s.doc.get(page)?, &s.doc)))
            .is_some_and(|(o, doc)| {
                !seized_core::page::PageRef(o)
                    .coords(doc)
                    .system
                    .is_logical()
            });
        self.dialog = Some(Dialog::RelativeInput(RelativeDialog {
            page,
            from,
            coords: PageCoords {
                base: Some(from),
                ..coords
            },
            dx: 0.0,
            dy: 0.0,
            angle: 0.0,
            length: 0.0,
            snap: graphical_page && self.canvas.snap_grid,
        }));
        Ok(())
    }

    /// The keyboard cursor, else the mouse, else the page origin (mm).
    fn cursor_point(&self) -> Point {
        self.canvas
            .pick_point()
            .map_or(Point::ORIGIN, |p| pt(f64::from(p.x), f64::from(p.y)))
    }
}

/// The number just typed with nothing having the keyboard, which opens the input box: digits,
/// signs and the decimal point are kept for it (GED-006).
fn typed_number(ui: &egui::Ui) -> Option<String> {
    ui.input(|i| {
        i.events.iter().find_map(|e| match e {
            egui::Event::Text(t)
                if t.starts_with(|c: char| c.is_ascii_digit() || "+-.,".contains(c)) =>
            {
                Some(t.clone())
            }
            _ => None,
        })
    })
}

/// The input box next to the cursor at `screen` while a command runs. Typing a number opens
/// it (always open with the setting); Enter returns the entry and whether Ctrl was held, Esc
/// closes it and the command goes on.
pub fn input_box(
    state: &mut AppState,
    ui: &egui::Ui,
    screen: egui::Pos2,
    free: bool,
) -> Option<(String, bool)> {
    if !state.tools.active.is_running() {
        state.input_box = None;
        return None;
    }
    if free {
        let always = state.settings.bool("user.graphics.input_box_2d");
        InputBox::type_into(&mut state.input_box, ui, always);
    }
    let label = state.i18n.tr(state.tools.active.label()).to_string();
    let prompt = state.i18n.tr(state.tools.prompt()).to_string();
    let mut b = state.input_box.take()?;
    let answer = b.show(
        ui.ctx(),
        screen,
        (&label, &prompt),
        &state.settings,
        &state.i18n,
    );
    state.input_box = (answer != Some(Answer::Closed)).then_some(b);
    match answer {
        Some(Answer::Entered { text, ctrl }) => Some((text, ctrl)),
        _ => None,
    }
}

/// What the user did in the input box.
#[derive(Debug, Clone, PartialEq)]
pub enum Answer {
    Entered { text: String, ctrl: bool },
    Closed,
}

impl InputBox {
    /// The keyboard's place in the box, in the page editor and the 3D view.
    pub fn id() -> egui::Id {
        egui::Id::unique("input_box_text")
    }

    /// Nothing has the keyboard: a number typed opens the box and goes into it. It is open
    /// without one when it is `always` shown.
    pub fn type_into(open: &mut Option<InputBox>, ui: &egui::Ui, always: bool) {
        if let Some(t) = typed_number(ui) {
            let b = open.get_or_insert_default();
            b.text.push_str(&t);
            b.focus = true;
        } else if always {
            open.get_or_insert_default();
        }
    }

    /// Draws the box beside `at`, headed by the command and what it expects.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        at: egui::Pos2,
        (command, prompt): (&str, &str),
        settings: &seized_core::settings::Settings,
        i: &I18n,
    ) -> Option<Answer> {
        let transparency = |path: &str| settings.int(path).clamp(0, 85) as f32 / 100.0;
        let id = Self::id();
        let transparency = transparency(if ctx.memory(|m| m.has_focus(id)) {
            "user.graphics.input_box_transparency_focus"
        } else {
            "user.graphics.input_box_transparency"
        });
        let mut answer = None;
        egui::Area::new(egui::Id::unique("input_box"))
            .fixed_pos(at + egui::vec2(18.0, 18.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.multiply_opacity(1.0 - transparency);
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.label(egui::RichText::new(command).strong());
                    let hint = ui.weak(format!("{prompt}  ({})", i.tr("X Y, or angle<length")));
                    let r = ui
                        .add(
                            egui::TextEdit::singleline(&mut self.text)
                                .id(id)
                                .desired_width(180.0),
                        )
                        .labelled_by(hint.id);
                    if self.focus {
                        r.request_focus();
                        // The first key typed is in already: carry on after it.
                        let mut s =
                            egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
                        let end = egui::text::CCursor::new(self.text.chars().count());
                        s.cursor
                            .set_char_range(Some(egui::text::CCursorRange::one(end)));
                        s.store(ui.ctx(), id);
                        self.focus = false;
                    }
                    if r.lost_focus() {
                        let (enter, esc, ctrl) = ui.input(|i| {
                            (
                                i.key_pressed(egui::Key::Enter),
                                i.key_pressed(egui::Key::Escape),
                                i.modifiers.command,
                            )
                        });
                        if enter && !self.text.trim().is_empty() {
                            let text = std::mem::take(&mut self.text);
                            answer = Some(Answer::Entered { text, ctrl });
                            self.focus = true; // stays for the next value
                        } else if esc {
                            answer = Some(Answer::Closed);
                        }
                    }
                });
            });
        answer
    }
}

/// The coordinate input dialog's contents; true when it closes.
pub fn coord_dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut CoordDialog,
) -> bool {
    let Some(page_coords) = state.page_coords(d.page) else {
        return true;
    };
    let coords = |system: usize| PageCoords {
        system: SYSTEMS[system].1,
        base: None,
        ..page_coords
    };
    let current = coords(d.system).to_display(d.current);
    ui.weak(format!(
        "{}: {:.2} / {:.2}",
        i.tr("Current position"),
        current.x,
        current.y
    ));
    egui::Grid::new("coord_input")
        .num_columns(2)
        .show(ui, |ui| {
            for (name, v) in [("X", &mut d.x), ("Y", &mut d.y)] {
                let l = ui.label(name);
                ui.add(egui::DragValue::new(v).speed(0.1)).labelled_by(l.id);
                ui.end_row();
            }
        });
    ui.label(egui::RichText::new(i.tr("Coordinate system")).strong());
    for (n, (name, _)) in SYSTEMS.iter().enumerate() {
        if ui.radio_value(&mut d.system, n, i.tr(name)).changed() {
            // The fields follow: the same point in the newly chosen system.
            let shown = coords(n).to_display(d.current);
            (d.x, d.y) = (shown.x, shown.y);
        }
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            let system = SYSTEMS[d.system].1;
            // GED-038: the switch is temporary; the page's own system needs none.
            let page_default = state.session().and_then(|s| {
                Some(
                    seized_core::page::PageRef(s.doc.get(d.page)?)
                        .coords(&s.doc)
                        .system,
                )
            });
            state.canvas.coord_override = (page_default != Some(system)).then_some(system);
            let p = coords(d.system).from_display(pt(d.x, d.y));
            if let Err(e) = state.jump_to(d.page, p, false) {
                state.status = e;
            }
            true
        }
        Some(false) => true,
        None => false,
    }
}

/// The relative coordinate input dialog's contents; true when it closes.
pub fn relative_dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut RelativeDialog,
) -> bool {
    let unit = state.length_unit();
    let (ax, ay) = d.coords.axes();
    ui.weak(format!(
        "{} ({}, {})",
        i.tr("Distance from the last point"),
        ax,
        ay
    ));
    let mut by_distance = false;
    let mut by_polar = false;
    egui::Grid::new("relative_input")
        .num_columns(2)
        .show(ui, |ui| {
            for (name, v) in [(ax, &mut d.dx), (ay, &mut d.dy)] {
                let l = ui.label(name);
                by_distance |= ui
                    .add(egui::DragValue::new(v).speed(0.1))
                    .labelled_by(l.id)
                    .changed();
                ui.end_row();
            }
            let l = ui.label(i.tr("Angle"));
            by_polar |= ui
                .add(egui::DragValue::new(&mut d.angle).speed(1.0).suffix("°"))
                .labelled_by(l.id)
                .changed();
            ui.end_row();
            let l = ui.label(i.tr("Length"));
            by_polar |= ui
                .add(
                    egui::DragValue::new(&mut d.length)
                        .speed(0.1)
                        .range(0.0..=f64::MAX)
                        .suffix(format!(" {}", unit.symbol)),
                )
                .labelled_by(l.id)
                .changed();
            ui.end_row();
        });
    // GED-039: either pair follows the other.
    if by_distance {
        let v = d.coords.from_display(pt(d.dx, d.dy)) - d.from;
        d.length = unit.from_base(v.length());
        d.angle = if v.length() > 0.0 { v.angle() } else { 0.0 };
    } else if by_polar {
        let to = d.from.polar(unit.to_base(d.length), d.angle);
        let shown = d.coords.to_display(to);
        (d.dx, d.dy) = (shown.x, shown.y);
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            let mut to = d.from.polar(unit.to_base(d.length), d.angle);
            // GED-037: on graphical pages with an active grid the step is the nearest grid
            // step, not exact.
            if d.snap {
                let s = state.canvas.snapped(egui::pos2(to.x as f32, to.y as f32));
                to = pt(f64::from(s.x), f64::from(s.y));
            }
            if let Err(e) = state.jump_to(d.page, to, false) {
                state.status = e;
            }
            true
        }
        Some(false) => true,
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_are_points_polar_or_numbers() {
        assert_eq!(parse_entry("250 180"), Ok(Entry::Point(pt(250.0, 180.0))));
        assert_eq!(
            parse_entry(" 45<200 "),
            Ok(Entry::Polar {
                angle: 45.0,
                length: 200.0
            })
        );
        assert_eq!(parse_entry("12,5  -3"), Ok(Entry::Point(pt(12.5, -3.0))));
        assert_eq!(parse_entry("90"), Ok(Entry::Number(90.0)));
        assert!(parse_entry("1 2 3").is_err());
        assert!(parse_entry("a b").is_err());
    }
}
