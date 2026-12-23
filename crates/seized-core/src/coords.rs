//! Coordinate systems of pages (T2.3; spec GED-003, GED-004, GED-017).
//!
//! Every page stores its content in millimetres with the origin at the lower-left corner of
//! the sheet (ADR-0007). What the user sees and types depends on the page type: graphical
//! pages count millimetres from the lower left; electrical schematics count grid units from
//! the upper left of the drawing area, downwards; fluid power and P&ID pages count grid units
//! from the lower left. A base point, when set, makes all of them relative to it.

use seized_geom::{Point, pt};

use crate::page::PageType;

/// Distance of the plot frame's drawing border from the sheet edge at scale 1:1.
pub const FRAME_MARGIN_MM: f64 = 10.0;

/// How positions on a page are shown and entered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoordSystem {
    /// Millimetres (or the length unit setting) from the lower left: X / Y.
    Graphical,
    /// Grid units from the upper left of the drawing area, down positive: RX / RY.
    LogicalTop,
    /// Grid units from the lower left: RX / RY.
    LogicalBottom,
}

impl CoordSystem {
    /// The system pages of `t` default to (GED-003).
    pub fn of(t: PageType) -> CoordSystem {
        match t {
            PageType::SchematicMultiLine | PageType::SchematicSingleLine | PageType::Overview => {
                CoordSystem::LogicalTop
            }
            PageType::FluidSchematic
            | PageType::FluidFunctionOverview
            | PageType::ProcessInstrumentation => CoordSystem::LogicalBottom,
            PageType::Graphics
            | PageType::TitlePage
            | PageType::PanelLayout
            | PageType::Report
            | PageType::External
            | PageType::Topology
            | PageType::PrePlanning => CoordSystem::Graphical,
        }
    }

    /// The system a temporary switch goes to: logical pages show millimetres, graphical
    /// pages grid units.
    pub fn switched(self) -> CoordSystem {
        match self {
            CoordSystem::Graphical => CoordSystem::LogicalBottom,
            CoordSystem::LogicalTop | CoordSystem::LogicalBottom => CoordSystem::Graphical,
        }
    }

    pub fn is_logical(self) -> bool {
        self != CoordSystem::Graphical
    }
}

/// Whether pages of `t` carry a page scale (GED-004: graphics and mounting panel pages;
/// CAB-041: topology pages, whose routing lengths follow it).
pub fn has_scale(t: PageType) -> bool {
    matches!(
        t,
        PageType::Graphics | PageType::PanelLayout | PageType::Topology
    )
}

/// The sheet of a page whose plot frame is `size` mm at scale 1:`scale`: the drawing area,
/// plot frame and form grow with it, up and to the right, so content keeps its place at the
/// lower left (GED-003, GED-004).
pub fn sheet_mm(size: (f64, f64), scale: f64) -> (f64, f64) {
    (size.0 * scale, size.1 * scale)
}

/// The coordinates of one page as the user sees them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageCoords {
    pub system: CoordSystem,
    pub grid_mm: f64,
    /// The logical zero of [`CoordSystem::LogicalTop`]: the top of the drawing area, on the
    /// grid (GED-003: the uppermost schematic position, rounded to the nearest grid unit).
    pub top_mm: f64,
    /// The base point of a base point shift (GED-017).
    pub base: Option<Point>,
}

impl PageCoords {
    /// The coordinates of a page with `grid_mm` and sheet height `sheet_h` (mm).
    pub fn new(system: CoordSystem, grid_mm: f64, sheet_h: f64, scale: f64) -> Self {
        let grid_mm = if grid_mm > 0.0 { grid_mm } else { 1.0 };
        let top = sheet_h - FRAME_MARGIN_MM * scale;
        PageCoords {
            system,
            grid_mm,
            top_mm: (top / grid_mm).round() * grid_mm,
            base: None,
        }
    }

    /// Axis names for the status bar and entry: X/Y, RX/RY, or DX/DY and DRX/DRY relative
    /// to a base point.
    pub fn axes(&self) -> (&'static str, &'static str) {
        match (self.system.is_logical(), self.base.is_some()) {
            (false, false) => ("X", "Y"),
            (false, true) => ("DX", "DY"),
            (true, false) => ("RX", "RY"),
            (true, true) => ("DRX", "DRY"),
        }
    }

    /// The origin and the direction of the y axis.
    fn origin(&self) -> (Point, f64) {
        match (self.base, self.system) {
            (Some(b), CoordSystem::LogicalTop) => (b, -1.0),
            (Some(b), _) => (b, 1.0),
            (None, CoordSystem::LogicalTop) => (pt(0.0, self.top_mm), -1.0),
            (None, _) => (Point::ORIGIN, 1.0),
        }
    }

    fn unit(&self) -> f64 {
        if self.system.is_logical() {
            self.grid_mm
        } else {
            1.0
        }
    }

    /// A page point (mm from the lower left) as shown: mm or grid units.
    pub fn to_display(&self, p: Point) -> Point {
        let (o, dy) = self.origin();
        let u = self.unit();
        pt((p.x - o.x) / u, dy * (p.y - o.y) / u)
    }

    /// A shown or entered position back on the page (mm from the lower left).
    pub fn from_display(&self, d: Point) -> Point {
        let (o, dy) = self.origin();
        let u = self.unit();
        pt(o.x + d.x * u, o.y + dy * d.y * u)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn electrical_pages_count_grid_units_from_the_upper_left() {
        // GED-003 acceptance: with a 4 mm grid, RX=2 is 8 mm from the logical origin, and the
        // status bar shows RX/RY.
        let (_, h) = sheet_mm((420.0, 297.0), 1.0);
        let c = PageCoords::new(CoordSystem::of(PageType::SchematicMultiLine), 4.0, h, 1.0);
        assert_eq!(c.axes(), ("RX", "RY"));
        assert_eq!(c.top_mm, 288.0, "287 mm rounded to the 4 mm grid");
        let p = c.from_display(pt(2.0, 0.0));
        assert_eq!(p, pt(8.0, 288.0));
        assert_eq!(c.to_display(pt(8.0, 280.0)), pt(2.0, 2.0), "RY counts down");
    }

    #[test]
    fn graphical_and_fluid_pages_count_from_the_lower_left() {
        let g = PageCoords::new(CoordSystem::of(PageType::Graphics), 5.0, 297.0, 1.0);
        assert_eq!(g.axes(), ("X", "Y"));
        assert_eq!(g.to_display(pt(12.5, 30.0)), pt(12.5, 30.0));
        let f = PageCoords::new(CoordSystem::of(PageType::FluidSchematic), 5.0, 297.0, 1.0);
        assert_eq!(f.to_display(pt(10.0, 30.0)), pt(2.0, 6.0));
        assert_eq!(CoordSystem::LogicalTop.switched(), CoordSystem::Graphical);
    }

    #[test]
    fn a_base_point_makes_coordinates_relative() {
        // GED-017: DX/DY on graphical pages, DRX/DRY on logical ones (down positive on
        // electrical pages).
        let mut g = PageCoords::new(CoordSystem::Graphical, 4.0, 297.0, 1.0);
        g.base = Some(pt(100.0, 50.0));
        assert_eq!(g.axes(), ("DX", "DY"));
        assert_eq!(g.from_display(pt(50.0, 20.0)), pt(150.0, 70.0));
        let mut e = PageCoords::new(CoordSystem::LogicalTop, 4.0, 297.0, 1.0);
        e.base = Some(pt(100.0, 200.0));
        assert_eq!(e.axes(), ("DRX", "DRY"));
        assert_eq!(e.to_display(pt(108.0, 192.0)), pt(2.0, 2.0));
    }

    #[test]
    fn a_page_scale_enlarges_the_sheet_up_and_to_the_right() {
        // GED-004: 1:2 doubles the sheet; content keeps its millimetres at the lower left.
        assert_eq!(sheet_mm((420.0, 297.0), 2.0), (840.0, 594.0));
        assert!(has_scale(PageType::Graphics) && !has_scale(PageType::SchematicMultiLine));
        let c = PageCoords::new(CoordSystem::LogicalTop, 4.0, 594.0, 2.0);
        assert_eq!(c.top_mm, 576.0, "the frame border scales too");
    }
}
