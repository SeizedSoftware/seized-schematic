//! Smart connect (ADR-0104; spec CON-037, CON-038): the autoconnect lines a cut breaks,
//! the interruption points that end them on either side, and how those points are named.

use std::collections::{BTreeSet, HashSet};

use seized_geom::Point;

use crate::command::Change;
use crate::connection::{self, PagePoint};
use crate::identifier::Block;
use crate::object::{Document, ObjectId};
use crate::settings::Settings;
use crate::symbol::{Direction, VariantName};

/// User setting: the mode is on (CON-037).
pub const SETTING: &str = "user.smart_connect";
/// Project settings (CON-038).
pub const MIN_DIGITS_SETTING: &str = "project.smart_connect.min_digits";
pub const FILLER_SETTING: &str = "project.smart_connect.filler";
pub const ALPHANUMERIC_SETTING: &str = "project.smart_connect.alphanumeric";
pub const CHARACTERS_SETTING: &str = "project.smart_connect.characters";
pub const DISTANCE_SETTING: &str = "project.smart_connect.distance";

/// How smart connect names and places its interruption points (CON-038).
#[derive(Debug, Clone, PartialEq)]
pub struct Naming {
    /// The minimum number of digits; 0 is variable.
    pub min_digits: usize,
    /// What pads a number to the minimum.
    pub filler: char,
    /// The counter counts over `characters` like spreadsheet columns instead of digits.
    pub alphanumeric: bool,
    pub characters: Vec<char>,
    /// From the connection point to the interruption point (mm).
    pub distance: f64,
}

impl Default for Naming {
    fn default() -> Self {
        Naming {
            min_digits: 0,
            filler: '0',
            alphanumeric: false,
            characters: ('A'..='Z').collect(),
            distance: 4.0,
        }
    }
}

impl Naming {
    pub fn of(s: &Settings) -> Naming {
        let d = Naming::default();
        let characters: Vec<char> = s
            .text(CHARACTERS_SETTING)
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        Naming {
            min_digits: usize::try_from(s.int(MIN_DIGITS_SETTING)).unwrap_or(0),
            filler: s.text(FILLER_SETTING).chars().next().unwrap_or(d.filler),
            alphanumeric: s.bool(ALPHANUMERIC_SETTING),
            characters: if characters.is_empty() {
                d.characters
            } else {
                characters
            },
            distance: Some(s.dec(DISTANCE_SETTING))
                .filter(|v| *v > 0.0)
                .unwrap_or(d.distance),
        }
    }

    /// The `n`th name (from 1): a number padded to the minimum, or the alphanumeric count
    /// (CON-038: A, B, …, then AA, AB, …).
    pub fn counter(&self, n: usize) -> String {
        if self.alphanumeric && !self.characters.is_empty() {
            let base = self.characters.len();
            let mut n = n;
            let mut out = Vec::new();
            while n > 0 {
                n -= 1;
                out.push(self.characters[n % base]);
                n /= base;
            }
            return out.into_iter().rev().collect();
        }
        let digits = n.to_string();
        let pad = self.min_digits.saturating_sub(digits.len());
        std::iter::repeat_n(self.filler, pad)
            .chain(digits.chars())
            .collect()
    }

    /// `count` names no interruption point of `doc` has yet, in counter order.
    pub fn next_free(&self, doc: &Document, count: usize) -> Vec<String> {
        let taken: BTreeSet<String> = crate::interruption::all(doc)
            .map(|o| o.text(Block::Device.key()).to_string())
            .collect();
        (1..)
            .map(|n| self.counter(n))
            .filter(|n| !taken.contains(n))
            .take(count)
            .collect()
    }
}

/// An autoconnect line a cut breaks (CON-037): its end inside the cut part and its end
/// outside.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CutLine {
    pub inside: PagePoint,
    pub outside: PagePoint,
}

/// The autoconnect lines of `page` with one end on an object of `cut` and the other on an
/// object outside it.
pub fn cut_lines(doc: &Document, page: ObjectId, cut: &HashSet<ObjectId>) -> Vec<CutLine> {
    if !connection::autoconnects(doc, page) {
        return Vec::new();
    }
    let points = connection::page_points(doc, page);
    let breaks = crate::connection_symbol::break_points(doc, page);
    connection::autoconnect_lines(&points, &breaks)
        .into_iter()
        .filter_map(|l| {
            let (a, b) = (points[l.a], points[l.b]);
            match (cut.contains(&a.object), cut.contains(&b.object)) {
                (true, false) => Some(CutLine {
                    inside: a,
                    outside: b,
                }),
                (false, true) => Some(CutLine {
                    inside: b,
                    outside: a,
                }),
                _ => None,
            }
        })
        .collect()
}

/// Where an interruption point goes for connection point `at` facing `direction`: `distance`
/// mm out along it, or no further than `limit` mm.
pub fn point_beside(at: Point, direction: Direction, distance: f64, limit: f64) -> Point {
    let d = distance.min(limit).max(0.0);
    let v = direction.vector();
    Point::new(at.x + v.x * d, at.y + v.y * d)
}

/// The variant of the interruption point symbol whose connection point faces `facing`.
pub fn variant_facing(doc: &Document, facing: Direction) -> VariantName {
    let symbol =
        crate::connection_symbol::symbol(doc, crate::connection_symbol::INTERRUPTION_POINT);
    [
        VariantName::A,
        VariantName::B,
        VariantName::C,
        VariantName::D,
    ]
    .into_iter()
    .find(|v| {
        symbol
            .as_ref()
            .and_then(|s| s.variants.get(v))
            .and_then(|var| var.points.first())
            .is_some_and(|p| p.direction == facing)
    })
    .unwrap_or(VariantName::A)
}

/// One interruption point to place.
#[derive(Debug, Clone, PartialEq)]
pub struct Planned {
    pub at: Point,
    pub facing: Direction,
    pub name: String,
}

/// The changes placing `points` on `page` (the special library's symbol loaded once), named
/// with the interruption point DT sign and `name` as device identifier.
pub fn place(doc: &Document, page: ObjectId, points: &[Planned]) -> Result<Vec<Change>, String> {
    let mut changes = Vec::new();
    for (k, p) in points.iter().enumerate() {
        let (_, mut c) = crate::interruption::place(
            doc,
            page,
            p.at,
            &crate::interruption::Placement {
                variant: variant_facing(doc, p.facing),
                name: vec![(Block::Device, p.name.clone())],
                description: String::new(),
                sort_code: crate::interruption::DEFAULT_SORT,
                star_source: false,
            },
        )?;
        // The symbol is loaded by the first point's changes only.
        if k > 0 {
            c.retain(
                |ch| !matches!(ch, Change::Insert(o) if o.class != crate::interruption::CLASS),
            );
        }
        changes.extend(c);
    }
    Ok(changes)
}

/// The opposite direction.
pub fn opposite(d: Direction) -> Direction {
    match d {
        Direction::Up => Direction::Down,
        Direction::Down => Direction::Up,
        Direction::Left => Direction::Right,
        Direction::Right => Direction::Left,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_count_padded_or_like_spreadsheet_columns() {
        // CON-038 acceptance: min digits 3, filler 0 gives 001.
        let mut n = Naming {
            min_digits: 3,
            ..Naming::default()
        };
        assert_eq!(n.counter(1), "001");
        assert_eq!(n.counter(1234), "1234");
        n.min_digits = 0;
        assert_eq!(n.counter(7), "7");
        n.alphanumeric = true;
        assert_eq!(n.counter(1), "A");
        assert_eq!(n.counter(26), "Z");
        assert_eq!(n.counter(27), "AA");
        n.characters = vec!['A', 'K', 'S'];
        let seq: Vec<String> = (1..=7).map(|k| n.counter(k)).collect();
        assert_eq!(seq, ["A", "K", "S", "AA", "AK", "AS", "KA"]);
        assert_eq!(
            point_beside(Point::new(10.0, 0.0), Direction::Right, 4.0, 2.0),
            Point::new(12.0, 0.0)
        );
    }
}
