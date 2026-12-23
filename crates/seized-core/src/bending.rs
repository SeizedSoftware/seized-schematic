//! Bending tables, corrected lengths and unfolds (T8.27, ADR-0141; spec MFG-028…MFG-031):
//! the company's bending tables, each bend's correction and status, the corrected unfolded
//! length stored on the rail, the unfold drawn from it, copper unfold views and copper bundles
//! in mounting lists.

use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::copper::{self as cu, Rail};
use crate::drilling::{self as dr, Cutout};
use crate::logic3d::{self as lg, Kind};
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// The company's bending tables (MFG-028), serialized.
pub const TABLES_SETTING: &str = "company.copper.bending_tables";
/// On a rail: its corrected unfolded length; absent when a table entry is missing (MFG-029).
pub const LENGTH_KEY: &str = "copper3d_unfolded_length";
/// On a rail: each bend's correction, `;`-separated, stored with the length.
pub const CORRECTIONS_KEY: &str = "copper3d_corrections";

/// One material thickness's table (MFG-028): radii as columns, angles as rows, a correction
/// per cell (rows by angle, then by radius).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Table {
    pub thickness: f64,
    pub radii: Vec<f64>,
    pub angles: Vec<f64>,
    pub cells: Vec<Vec<f64>>,
}

impl Table {
    /// A new, empty table for `thickness`.
    pub fn new(thickness: f64) -> Table {
        Table {
            thickness,
            radii: Vec::new(),
            angles: Vec::new(),
            cells: Vec::new(),
        }
    }

    /// Adds a radius column (0.00 in every row); refused unless positive and new.
    pub fn add_radius(&mut self, r: f64) -> Result<(), String> {
        if r <= 0.0 || self.radii.iter().any(|x| (x - r).abs() < 1e-9) {
            return Err("A bending radius is positive and new in the table".into());
        }
        self.radii.push(r);
        for row in &mut self.cells {
            row.push(0.0);
        }
        Ok(())
    }

    /// Adds an angle row (0.00 in every column); refused unless positive and new.
    pub fn add_angle(&mut self, a: f64) -> Result<(), String> {
        if a <= 0.0 || self.angles.iter().any(|x| (x - a).abs() < 1e-9) {
            return Err("A bending angle is positive and new in the table".into());
        }
        self.angles.push(a);
        self.cells.push(vec![0.0; self.radii.len()]);
        Ok(())
    }

    /// Sets the correction at `angle` and `radius`.
    pub fn set(&mut self, angle: f64, radius: f64, correction: f64) -> Result<(), String> {
        let r = self
            .radii
            .iter()
            .position(|x| (x - radius).abs() < 1e-9)
            .ok_or("No such bending radius")?;
        let a = self
            .angles
            .iter()
            .position(|x| (x - angle).abs() < 1e-9)
            .ok_or("No such bending angle")?;
        self.cells[a][r] = correction;
        Ok(())
    }

    /// The correction for a bend of `angle` (degrees) and `radius` (MFG-028): the radius
    /// exactly, the next table angle at or above `angle`.
    pub fn lookup(&self, angle: f64, radius: f64) -> Option<f64> {
        let r = self.radii.iter().position(|x| (x - radius).abs() < 1e-9)?;
        let a = self
            .angles
            .iter()
            .enumerate()
            .filter(|(_, x)| **x + 1e-9 >= angle)
            .min_by(|(_, x), (_, y)| x.total_cmp(y))?
            .0;
        self.cells.get(a)?.get(r).copied()
    }
}

/// Every table of the company (MFG-028).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tables {
    pub tables: Vec<Table>,
}

impl Default for Tables {
    /// The shipped set: 10 mm, radius 1, one angle, correction 0 (MFG-028).
    fn default() -> Self {
        Tables {
            tables: vec![Table {
                thickness: 10.0,
                radii: vec![1.0],
                angles: vec![90.0],
                cells: vec![vec![0.0]],
            }],
        }
    }
}

impl Tables {
    /// The tables of the settings' text; the shipped set when empty or unreadable.
    pub fn of(text: &str) -> Tables {
        serde_json::from_str(text).unwrap_or_default()
    }

    pub fn to_text(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    pub fn table(&self, thickness: f64) -> Option<&Table> {
        self.tables
            .iter()
            .find(|t| (t.thickness - thickness).abs() < 1e-9)
    }

    /// Adds a thickness with an empty table; refused unless positive and new.
    pub fn add_thickness(&mut self, t: f64) -> Result<(), String> {
        if t <= 0.0 || self.table(t).is_some() {
            return Err("A material thickness is positive and new".into());
        }
        self.tables.push(Table::new(t));
        Ok(())
    }
}

/// One bend's row on the Bending positions tab (MFG-029).
#[derive(Debug, Clone, PartialEq)]
pub struct Bend {
    pub angle: f64,
    pub radius: f64,
    /// The table's correction; none when the table lacks the entry.
    pub correction: Option<f64>,
    pub status: String,
}

/// The bends of `rail` with their corrections and statuses (MFG-029).
pub fn bends(rail: &Rail, tables: &Tables) -> Vec<Bend> {
    let table = tables.table(rail.thickness);
    rail.bends()
        .iter()
        .enumerate()
        .map(|(k, deg)| {
            let angle = deg.abs();
            let radius = rail.bend_radius(k);
            let correction = table.and_then(|t| t.lookup(angle, radius));
            let status = match (table, correction) {
                (None, _) => format!(
                    "The bending table has no material thickness {} mm",
                    rail.thickness
                ),
                (Some(_), None) => format!(
                    "The bending table for {} mm has no entry for radius {radius} mm at {angle:.1} degrees",
                    rail.thickness
                ),
                (Some(_), Some(_)) => "In the bending table".to_string(),
            };
            Bend {
                angle,
                radius,
                correction,
                status,
            }
        })
        .collect()
}

/// The corrected unfolded length of `rail` (MFG-029) and each bend's correction; none when a
/// bend has no table entry.
pub fn corrected(rail: &Rail, tables: &Tables) -> Option<(f64, Vec<f64>)> {
    let corrections: Option<Vec<f64>> = bends(rail, tables).iter().map(|b| b.correction).collect();
    let corrections = corrections?;
    Some((
        rail.unfolded_length() + corrections.iter().sum::<f64>(),
        corrections,
    ))
}

/// The changes storing rail `id`'s corrected length and corrections, or removing them when
/// they cannot be computed (MFG-029: placing, reshaping, Update part placements).
pub fn store_length(id: ObjectId, rail: &Rail, tables: &Tables) -> Vec<Change> {
    let unset = |key: &str| Change::SetProp {
        id,
        key: key.into(),
        slot: 0,
        value: None,
    };
    match corrected(rail, tables) {
        Some((length, corrections)) => vec![
            Change::set(id, LENGTH_KEY, Value::Dec(length)),
            Change::set(
                id,
                CORRECTIONS_KEY,
                Value::Text(
                    corrections
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(";"),
                ),
            ),
        ],
        None => vec![unset(LENGTH_KEY), unset(CORRECTIONS_KEY)],
    }
}

/// Update part placements (MFG-029): every rail's stored length and corrections recomputed.
pub fn update_all(doc: &Document, tables: &Tables) -> Vec<Change> {
    doc.of_class(crate::function::CLASS)
        .filter_map(|o| Rail::of(o).map(|r| store_length(o.id, &r, tables)))
        .flatten()
        .collect()
}

/// The stored corrected length of rail `o`.
pub fn length(o: &Object) -> Option<f64> {
    match o.get(LENGTH_KEY) {
        Some(Value::Dec(d)) => Some(*d),
        _ => None,
    }
}

// --- The unfold (MFG-030) -----------------------------------------------------------------

/// One bend on the unfold.
#[derive(Debug, Clone, PartialEq)]
pub struct UnfoldBend {
    /// The bending line's position along the unfold.
    pub at: f64,
    /// The extents' positions: the arc's ends.
    pub extents: (f64, f64),
    pub note: String,
    /// The signed angle: positive up.
    pub angle: f64,
    pub radius: f64,
    pub edgewise: bool,
}

/// A rail laid flat (MFG-030): its rectangle, bends and cut-outs in unfold coordinates
/// (x along the length from the start, y across the width).
#[derive(Debug, Clone, PartialEq)]
pub struct Unfold {
    pub length: f64,
    pub width: f64,
    pub bends: Vec<UnfoldBend>,
    pub cutouts: Vec<Cutout>,
}

/// The unfold of rail `o` from its stored data (ADR-0141); none without a stored length.
pub fn unfold(doc: &Document, o: &Object) -> Option<Unfold> {
    let rail = Rail::of(o)?;
    let length = length(o)?;
    let corrections: Vec<f64> = o
        .text(CORRECTIONS_KEY)
        .split(';')
        .filter_map(|t| t.trim().parse().ok())
        .collect();
    let angles = rail.bends();
    let legs = rail.legs();
    // Where each leg's straight part begins along the unfold.
    let mut x = 0.0;
    let mut starts = Vec::new();
    let mut bends = Vec::new();
    for (k, leg) in legs.iter().enumerate() {
        let before = if k == 0 { 0.0 } else { rail.tangent(k - 1) };
        starts.push(x - before);
        let straight = leg - before - rail.tangent(k);
        x += straight;
        if let Some(angle) = angles.get(k) {
            let arc = rail.arc(k) + corrections.get(k).copied().unwrap_or(0.0);
            let radius = rail.bend_radius(k);
            bends.push(UnfoldBend {
                at: x + arc / 2.0,
                extents: (x, x + arc),
                note: format!(
                    "{} {:.0}° R{}",
                    if *angle >= 0.0 { "UP" } else { "DOWN" },
                    angle.abs(),
                    radius
                ),
                angle: *angle,
                radius,
                edgewise: rail.style == cu::Style::Edgewise,
            });
            x += arc;
        }
    }
    // The legs' cut-outs, placed and inherited, from leg coordinates.
    let (inp, _) = rail.extents();
    let surfaces: Vec<&Object> = lg::of_item(doc, o.id)
        .into_iter()
        .filter(|s| lg::kind(s) == Some(Kind::MountingSurface))
        .collect();
    let leg_of = |sid: ObjectId| surfaces.iter().position(|s| s.id == sid);
    let mut cutouts = Vec::new();
    let mut add = |sid: ObjectId, c: Cutout| {
        if let Some(k) = leg_of(sid) {
            // Across the leg the unfold spans the width; the leg surface spans the in-plane
            // extent, which is the width for edgewise rails and the thickness for flat ones.
            let y = c.at.1 / inp.max(1e-9) * rail.width;
            cutouts.push(Cutout {
                at: (starts[k] + c.at.0, y),
                ..c
            });
        }
    };
    for s in &surfaces {
        for c in doc
            .children(s.id)
            .filter(|c| c.class == dr::CUTOUT_CLASS)
            .filter_map(dr::cutout_of)
        {
            add(s.id, c.0);
        }
    }
    for (sid, c) in cu::inherited(doc, o) {
        add(sid, c);
    }
    Some(Unfold {
        length,
        width: rail.width,
        bends,
        cutouts,
    })
}

// --- Copper in mounting lists (MFG-031) ---------------------------------------------------

/// The copper bundles flagged for a mounting list.
pub fn listed_bundles(doc: &Document) -> Vec<&Object> {
    doc.of_class(cu::BUNDLE_CLASS)
        .filter(|o| crate::mounting_list::flagged(o))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rail(path: &[(f64, f64)]) -> Rail {
        Rail {
            path: path.to_vec(),
            radius: 10.0,
            radii: Vec::new(),
            style: cu::Style::Flat,
            width: 30.0,
            thickness: 5.0,
            delivery: 0.0,
        }
    }

    fn tables() -> Tables {
        let mut t = Table::new(5.0);
        t.add_radius(10.0).unwrap();
        t.add_angle(90.0).unwrap();
        t.add_angle(120.0).unwrap();
        t.set(90.0, 10.0, -2.0).unwrap();
        t.set(120.0, 10.0, -3.0).unwrap();
        Tables { tables: vec![t] }
    }

    #[test]
    fn the_next_higher_angle_is_used() {
        // MFG-028 AC: rows at 90 and 120; a 100 degree bend takes the 120 correction.
        let t = tables();
        let table = t.table(5.0).unwrap();
        assert_eq!(table.lookup(100.0, 10.0), Some(-3.0));
        assert_eq!(table.lookup(90.0, 10.0), Some(-2.0));
        assert_eq!(table.lookup(130.0, 10.0), None);
        assert!(Table::new(5.0).add_radius(0.0).is_err());
        assert_eq!(Tables::of("").tables[0].thickness, 10.0);
    }

    #[test]
    fn a_radius_without_entry_has_a_status_and_no_length() {
        // MFG-029 AC: a radius without a table entry shows a status and no length until the
        // entry is added.
        let mut r = rail(&[(0.0, 0.0), (200.0, 0.0), (200.0, 100.0)]);
        r.radii = vec![15.0];
        let mut t = tables();
        assert!(corrected(&r, &t).is_none());
        let b = bends(&r, &t);
        assert!(b[0].status.contains("radius 15"), "{b:?}");
        t.tables[0].add_radius(15.0).unwrap();
        t.tables[0].set(90.0, 15.0, -1.0).unwrap();
        let (len, corr) = corrected(&r, &t).unwrap();
        assert_eq!(corr, [-1.0]);
        assert!((len - (r.unfolded_length() - 1.0)).abs() < 1e-9);
    }
}
