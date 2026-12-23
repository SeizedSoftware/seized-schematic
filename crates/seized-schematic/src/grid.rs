//! Grid, increment and orthogonal mode of the graphical editor (T2.6; spec GED-016, GED-018,
//! GED-021, GED-040).
//!
//! Snap to grid rounds picked points to the page grid; the keyboard cursor moves by the
//! increment; orthogonal mode keeps the next point level with, or straight above, the
//! command's last point.

use eframe::egui;
use seized_core::object::ObjectId;
use seized_core::units::{Quantity, UnitGroup};
use seized_core::value::Value;
use seized_geom::{Point, pt};

use crate::i18n::I18n;
use crate::state::{AppState, Dialog};

/// The grid sizes offered for the pages of the graphical editor (GED-018).
pub const SIZES_SETTING: &str = "user.graphics.grid_sizes";

/// Orthogonal mode (GED-021).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Ortho {
    #[default]
    Off,
    /// Horizontal or vertical, whichever the cursor is nearer (Shift+<).
    Free,
    Horizontal,
    Vertical,
}

impl Ortho {
    /// `<`: off → horizontal → vertical → off; from free orthogonal, off.
    pub fn cycled(self) -> Ortho {
        match self {
            Ortho::Off => Ortho::Horizontal,
            Ortho::Horizontal => Ortho::Vertical,
            Ortho::Vertical | Ortho::Free => Ortho::Off,
        }
    }

    /// `p` kept level with (horizontal) or above (vertical) `from`.
    pub fn constrain(self, from: Point, p: Point) -> Point {
        let d = p - from;
        match self {
            Ortho::Off => p,
            Ortho::Horizontal => pt(p.x, from.y),
            Ortho::Vertical => pt(from.x, p.y),
            Ortho::Free if d.x.abs() >= d.y.abs() => pt(p.x, from.y),
            Ortho::Free => pt(from.x, p.y),
        }
    }

    /// Status bar name; none while off.
    pub fn label(self) -> Option<&'static str> {
        match self {
            Ortho::Off => None,
            Ortho::Free => Some("Orthogonal"),
            Ortho::Horizontal => Some("Orthogonal: horizontal"),
            Ortho::Vertical => Some("Orthogonal: vertical"),
        }
    }
}

/// The keyboard cursor's step (GED-016, GED-040): grid steps on logical coordinates, or
/// millimetres in drawing units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Increment {
    pub graphical: bool,
    pub x: f64,
    pub y: f64,
}

impl Increment {
    pub fn from_settings(s: &seized_core::settings::Settings) -> Self {
        Increment {
            graphical: s.bool("user.graphics.increment_graphical"),
            x: s.dec("user.graphics.increment_x"),
            y: s.dec("user.graphics.increment_y"),
        }
    }

    /// The step in mm on a page with `grid_mm`. In grid steps it is at least one step. On
    /// graphical pages an active grid (snap on) overrides an increment in drawing units.
    pub fn step_mm(&self, grid_mm: f64, graphical_page: bool, grid_active: bool) -> (f64, f64) {
        if !self.graphical {
            (self.x.max(1.0) * grid_mm, self.y.max(1.0) * grid_mm)
        } else if graphical_page && grid_active {
            (grid_mm, grid_mm)
        } else {
            let pos = |v: f64| if v > 0.0 { v } else { grid_mm };
            (pos(self.x), pos(self.y))
        }
    }
}

/// The "Select increment" dialog (GED-040).
#[derive(Debug, Clone, PartialEq)]
pub struct IncrementDialog {
    pub current: Increment,
    pub new: Increment,
}

/// The dialog's contents; true when it closes.
pub fn increment_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut IncrementDialog,
) -> bool {
    let unit = |inc: &Increment| {
        if inc.graphical {
            "mm"
        } else {
            i.tr("grid steps")
        }
        .to_string()
    };
    ui.weak(format!(
        "{}: X {}  Y {} {}",
        i.tr("Current increment"),
        d.current.x,
        d.current.y,
        unit(&d.current)
    ));
    ui.checkbox(&mut d.new.graphical, i.tr("Use graphical coordinates"));
    let min = if d.new.graphical { 0.01 } else { 1.0 };
    let new_unit = unit(&d.new);
    egui::Grid::new("increment").num_columns(3).show(ui, |ui| {
        for (name, v) in [("X", &mut d.new.x), ("Y", &mut d.new.y)] {
            let l = ui.label(name);
            ui.add(egui::DragValue::new(v).speed(0.1).range(min..=1000.0))
                .labelled_by(l.id);
            ui.label(new_unit.as_str());
            ui.end_row();
        }
    });
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            let n = d.new;
            for (path, v) in [
                (
                    "user.graphics.increment_graphical",
                    Value::Bool(n.graphical),
                ),
                ("user.graphics.increment_x", Value::Dec(n.x.max(min))),
                ("user.graphics.increment_y", Value::Dec(n.y.max(min))),
            ] {
                if let Err(e) = state.set_setting(path, v) {
                    state.status = e;
                }
            }
            true
        }
        Some(false) => true,
        None => false,
    }
}

/// How many grid sizes a user keeps (GED-018).
pub const MAX_GRID_SIZES: usize = 5;

/// The grid sizes offered in the status bar (GED-018: up to five per user).
pub fn grid_sizes(s: &seized_core::settings::Settings, path: &str) -> Vec<f64> {
    s.text(path)
        .split(';')
        .filter_map(|v| v.trim().parse::<f64>().ok())
        .filter(|v| *v > 0.0)
        .take(MAX_GRID_SIZES)
        .collect()
}

impl AppState {
    /// Opens the increment dialog.
    pub fn open_increment_dialog(&mut self) {
        let current = Increment::from_settings(&self.settings);
        self.dialog = Some(Dialog::Increment(IncrementDialog {
            current,
            new: current,
        }));
    }

    /// Sets the grid of `page` (GED-018: the grid size is a page property).
    pub fn set_page_grid(&mut self, page: ObjectId, mm: f64) -> Result<(), String> {
        let q = Quantity::in_base(UnitGroup::Length, mm);
        self.set_property(&[page], "grid", 0, Some(Value::Quantity(q)))
    }

    /// Keeps `mm` in the user's grid sizes (GED-018), which stay in ascending order.
    pub fn store_grid_size(&mut self, mm: f64) -> Result<(), String> {
        let mut sizes = grid_sizes(&self.settings, SIZES_SETTING);
        if sizes.len() >= MAX_GRID_SIZES || sizes.iter().any(|g| (g - mm).abs() < 1e-6) {
            return Ok(());
        }
        // The canvas keeps the size in single precision.
        sizes.push((mm * 1000.0).round() / 1000.0);
        sizes.sort_by(f64::total_cmp);
        let text: Vec<String> = sizes.iter().map(f64::to_string).collect();
        self.set_setting(SIZES_SETTING, Value::Text(text.join(";")))
    }

    /// Align on grid (GED-018): the selected elements' significant points move to the
    /// nearest grid points of their page.
    pub fn align_elements_to_grid(&mut self, page: ObjectId) -> Result<(), String> {
        let grid = self
            .session()
            .and_then(|s| s.doc.get(page))
            .map(|o| seized_core::page::PageRef(o).grid_mm())
            .ok_or("the page no longer exists")?;
        self.rewrite_selection(page, "Align on grid", false, move |o| {
            Some((
                seized_core::graphics::shape_of(o)?.align_to_grid(grid),
                Vec::new(),
            ))
        })
    }

    /// The point a pick goes to with orthogonal mode on: level with, or above, the running
    /// command's last point (GED-021).
    pub fn constrain(&self, p: Point) -> Point {
        match self.tools.active.reference() {
            Some(from) => self.ortho.constrain(from, p),
            None => p,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_user_keeps_up_to_five_grid_sizes() {
        // GED-018: the sizes of the status bar's list.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = crate::actions::tests::test_state(tmp.path());
        s.store_grid_size(2.5).unwrap();
        assert_eq!(
            grid_sizes(&s.settings, SIZES_SETTING),
            [1.0, 2.0, 4.0, 8.0, 16.0],
            "full"
        );
        s.set_setting(SIZES_SETTING, Value::Text("4;1".into()))
            .unwrap();
        s.store_grid_size(f64::from(2.54_f32)).unwrap();
        s.store_grid_size(4.0).unwrap();
        assert_eq!(grid_sizes(&s.settings, SIZES_SETTING), [1.0, 2.54, 4.0]);
    }

    #[test]
    fn less_than_cycles_horizontal_vertical_off() {
        // GED-021 acceptance: < twice allows vertical movement only.
        let o = Ortho::Off.cycled().cycled();
        assert_eq!(o, Ortho::Vertical);
        assert_eq!(o.constrain(pt(10.0, 10.0), pt(30.0, 25.0)), pt(10.0, 25.0));
        assert_eq!(o.cycled(), Ortho::Off);
        assert_eq!(Ortho::Free.cycled(), Ortho::Off);
        assert_eq!(
            Ortho::Free.constrain(pt(0.0, 0.0), pt(5.0, -9.0)),
            pt(0.0, -9.0),
            "the nearer axis"
        );
    }

    #[test]
    fn increments_in_grid_steps_or_drawing_units() {
        // GED-040 acceptance: X=2, Y=1 grid steps give different horizontal and vertical
        // steps; GED-016: 5 mm in drawing units with no grid moves 5 mm, and an active grid
        // on a graphical page overrides it.
        let logical = Increment {
            graphical: false,
            x: 2.0,
            y: 1.0,
        };
        assert_eq!(logical.step_mm(4.0, false, true), (8.0, 4.0));
        let mm = Increment {
            graphical: true,
            x: 5.0,
            y: 5.0,
        };
        assert_eq!(mm.step_mm(4.0, true, false), (5.0, 5.0));
        assert_eq!(mm.step_mm(16.0, true, true), (16.0, 16.0));
        assert_eq!(
            mm.step_mm(4.0, false, true),
            (5.0, 5.0),
            "not a graphics page"
        );
    }
}
