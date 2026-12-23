//! Smart connect (ADR-0104; spec CON-037, CON-038): the autoconnect lines a cut breaks,
//! the interruption points that end them on either side, and how those points are named.

use std::collections::{BTreeSet, HashSet};
use std::rc::Rc;

use seized_geom::Point;
use serde::{Deserialize, Serialize};

use crate::check::Trade;
use crate::command::Change;
use crate::connection::{self, PagePoint};
use crate::connection_symbol as cs;
use crate::identifier::Block;
use crate::numbering::{Scheme, Schemes};
use crate::object::{Document, ObjectId};
use crate::page::{PageRef, PageType};
use crate::settings::Settings;
use crate::symbol::{Direction, Symbol, VariantName};
use crate::value::Value;

/// User setting: the mode is on (CON-037).
pub const SETTING: &str = "user.smart_connect";
/// Project setting (CON-038): the interruption point symbol schemes.
pub const SCHEMES_SETTING: &str = "project.smart_connect.schemes";

/// The project settings of one trade (CON-038).
pub struct Keys {
    /// The symbol scheme in use, by name.
    pub scheme: &'static str,
    pub min_digits: &'static str,
    pub filler: &'static str,
    pub alphanumeric: &'static str,
    pub characters: &'static str,
}

/// The trades with settings of their own, the first for every page type of no other.
pub const TRADES: [Trade; 3] = [
    Trade::ElectricalEngineering,
    Trade::FluidPower,
    Trade::ProcessEngineering,
];

/// The settings of `trade`.
pub fn keys(trade: Trade) -> Keys {
    macro_rules! of {
        ($t:literal) => {
            Keys {
                scheme: concat!("project.smart_connect.", $t, ".scheme"),
                min_digits: concat!("project.smart_connect.", $t, ".min_digits"),
                filler: concat!("project.smart_connect.", $t, ".filler"),
                alphanumeric: concat!("project.smart_connect.", $t, ".alphanumeric"),
                characters: concat!("project.smart_connect.", $t, ".characters"),
            }
        };
    }
    match trade {
        Trade::FluidPower => of!("fluid_power"),
        Trade::ProcessEngineering => of!("process_engineering"),
        _ => of!("electrical_engineering"),
    }
}

/// The trade whose settings `page` uses: its page type's.
pub fn trade_of(doc: &Document, page: ObjectId) -> Trade {
    match doc.get(page).map(|p| PageRef(p).page_type()) {
        Some(PageType::FluidSchematic | PageType::FluidFunctionOverview) => Trade::FluidPower,
        Some(PageType::ProcessInstrumentation) => Trade::ProcessEngineering,
        _ => Trade::ElectricalEngineering,
    }
}

/// Which side of a cut an interruption point is on (CON-038).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    /// Where the part was cut out.
    Source,
    /// Where it is pasted.
    Target,
}

impl Side {
    pub const ALL: [Side; 2] = [Side::Source, Side::Target];

    pub fn label(self) -> &'static str {
        match self {
            Side::Source => "Source page",
            Side::Target => "Target page",
        }
    }
}

/// The directions of a scheme's rows, in their order.
pub const DIRECTIONS: [Direction; 4] = [
    Direction::Up,
    Direction::Down,
    Direction::Left,
    Direction::Right,
];

/// The interruption point a connection point of one direction gets (CON-038).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Row {
    pub side: Side,
    /// Where the connection point it ends faces.
    pub direction: Direction,
    pub library: String,
    pub number: u32,
    /// None: the variant with a connection point facing the one it ends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<VariantName>,
    /// The name of a property arrangement; empty for the symbol's.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub arrangement: String,
    /// From the connection point to the insertion point (mm).
    pub distance: f64,
}

/// An interruption point symbol scheme (CON-038): a row per side and direction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SymbolScheme {
    /// A break point at the unused connection point of a two-point symbol, so autoconnect
    /// draws no line from there.
    pub break_point: bool,
    pub rows: Vec<Row>,
}

impl Default for SymbolScheme {
    fn default() -> Self {
        SymbolScheme::of_symbol(cs::INTERRUPTION_POINT)
    }
}

impl SymbolScheme {
    /// Every row with symbol `number` of the special library.
    fn of_symbol(number: u32) -> Self {
        let rows = Side::ALL
            .into_iter()
            .flat_map(|side| {
                DIRECTIONS.map(|direction| Row {
                    side,
                    direction,
                    library: cs::LIBRARY.into(),
                    number,
                    variant: None,
                    arrangement: String::new(),
                    distance: DEFAULT_DISTANCE,
                })
            })
            .collect();
        SymbolScheme {
            break_point: true,
            rows,
        }
    }

    /// The row for a connection point facing `direction` on `side`; the shipped one where a
    /// scheme from elsewhere has none.
    pub fn row(&self, side: Side, direction: Direction) -> Row {
        let find = |s: &SymbolScheme| {
            s.rows
                .iter()
                .find(|r| r.side == side && r.direction == direction)
                .cloned()
        };
        find(self)
            .or_else(|| find(&SymbolScheme::default()))
            .expect("the shipped scheme has every row")
    }

    /// Why the scheme cannot be used.
    pub fn error(&self) -> Option<String> {
        self.rows
            .iter()
            .any(|r| !r.distance.is_finite() || r.distance <= 0.0)
            .then(|| "The distance must be greater than 0".into())
    }
}

/// From the connection point to the interruption point (mm).
const DEFAULT_DISTANCE: f64 = 4.0;
/// The shipped schemes.
pub const ONE_POINT_SCHEME: &str = "One connection point";
pub const TWO_POINT_SCHEME: &str = "Two connection points";

/// The project's schemes, with the shipped ones unless it redefines them.
pub fn schemes(s: &Settings) -> Schemes<SymbolScheme> {
    let mut v: Schemes<SymbolScheme> = crate::numbering::read_schemes(&s.text(SCHEMES_SETTING));
    for (name, number) in [
        (ONE_POINT_SCHEME, cs::INTERRUPTION_POINT),
        (TWO_POINT_SCHEME, cs::INTERRUPTION_POINT_THROUGH),
    ] {
        v.entry(name.to_string()).or_insert_with(|| Scheme {
            description: String::new(),
            value: SymbolScheme::of_symbol(number),
        });
    }
    v
}

/// The scheme `trade` uses.
pub fn scheme(s: &Settings, trade: Trade) -> SymbolScheme {
    schemes(s)
        .remove(&s.text(keys(trade).scheme))
        .map(|n| n.value)
        .unwrap_or_default()
}

/// How smart connect names its interruption points (CON-038).
#[derive(Debug, Clone, PartialEq)]
pub struct Naming {
    /// The minimum number of digits; 0 is variable.
    pub min_digits: usize,
    /// What pads a number to the minimum.
    pub filler: char,
    /// The counter counts over `characters` like spreadsheet columns instead of digits.
    pub alphanumeric: bool,
    pub characters: Vec<char>,
}

impl Default for Naming {
    fn default() -> Self {
        Naming {
            min_digits: 0,
            filler: '0',
            alphanumeric: false,
            characters: ('A'..='Z').collect(),
        }
    }
}

impl Naming {
    pub fn of(s: &Settings, trade: Trade) -> Naming {
        let k = keys(trade);
        let d = Naming::default();
        let characters: Vec<char> = s
            .text(k.characters)
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        Naming {
            min_digits: usize::try_from(s.int(k.min_digits)).unwrap_or(0),
            filler: s.text(k.filler).chars().next().unwrap_or(d.filler),
            alphanumeric: s.bool(k.alphanumeric),
            characters: if characters.is_empty() {
                d.characters
            } else {
                characters
            },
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

/// The variant of `symbol` with a connection point facing `facing`, A when none has.
pub fn variant_facing(symbol: &Symbol, facing: Direction) -> VariantName {
    [
        VariantName::A,
        VariantName::B,
        VariantName::C,
        VariantName::D,
    ]
    .into_iter()
    .find(|v| {
        symbol
            .variants
            .get(v)
            .and_then(|var| var.points.first())
            .is_some_and(|p| p.direction == facing)
    })
    .unwrap_or(VariantName::A)
}

/// The interruption point symbols a scheme's row can choose: those of the project's
/// libraries, and the special library's whether the project has it or not.
pub fn symbols(doc: &Document) -> Vec<(String, Rc<Symbol>)> {
    let is = |s: &Symbol| {
        s.connection
            .as_ref()
            .is_some_and(|c| c.kind == cs::Kind::InterruptionPoint)
    };
    let mut out: Vec<(String, Rc<Symbol>)> = cs::library()
        .symbols
        .into_values()
        .filter(is)
        .map(|s| (cs::LIBRARY.to_string(), Rc::new(s)))
        .collect();
    for l in crate::project_symbols::libraries(doc) {
        if l.name == cs::LIBRARY {
            continue;
        }
        let found = crate::project_symbols::symbols(doc, l.id).unwrap_or_default();
        out.extend(
            found
                .into_iter()
                .filter(is)
                .map(|s| (l.name.clone(), Rc::new(s))),
        );
    }
    out
}

/// One interruption point to place: beside the connection point at `at` facing `direction`,
/// no further from it than `limit` mm.
#[derive(Debug, Clone, PartialEq)]
pub struct Planned {
    pub at: Point,
    pub direction: Direction,
    pub limit: f64,
    pub name: String,
}

/// The changes placing `points` on `page` as `scheme` says for `side` (CON-038), named with
/// `name` as device identifier.
pub fn place(
    doc: &Document,
    page: ObjectId,
    points: &[Planned],
    scheme: &SymbolScheme,
    side: Side,
) -> Result<Vec<Change>, String> {
    // The special symbols the points need are loaded once, before them.
    let mut changes = cs::ensure_library(doc)?;
    if changes.is_empty() {
        let rows = points.iter().map(|p| scheme.row(side, p.direction));
        let numbers: BTreeSet<u32> = rows
            .filter(|r| r.library == cs::LIBRARY)
            .map(|r| r.number)
            .chain([cs::BREAK_POINT])
            .collect();
        for n in numbers {
            changes.extend(cs::ensure_symbol(doc, n)?);
        }
    }
    let loaded = |id: ObjectId| move |c: &Change| matches!(c, Change::Insert(o) if o.id != id);
    for p in points {
        let row = scheme.row(side, p.direction);
        let symbol = crate::interruption::symbol(doc, &row.library, row.number)
            .ok_or_else(|| format!("Symbol {} of {} is missing", row.number, row.library))?;
        let facing = opposite(p.direction);
        let variant = row
            .variant
            .unwrap_or_else(|| variant_facing(&symbol, facing));
        let ends = symbol
            .variants
            .get(&variant)
            .map(|v| v.points.as_slice())
            .unwrap_or_default();
        let used = ends.iter().position(|q| q.direction == facing);
        let at = point_beside(p.at, p.direction, row.distance, p.limit);
        let mut placement =
            crate::interruption::Placement::new(variant, vec![(Block::Device, p.name.clone())]);
        placement.library = row.library;
        placement.number = row.number;
        let (id, c) = crate::interruption::place(doc, page, at, &placement)?;
        changes.extend(c.into_iter().filter(|c| !loaded(id)(c)));
        if !row.arrangement.is_empty() {
            changes.push(Change::set(
                id,
                crate::project_arrangements::REF_KEY,
                Value::Text(row.arrangement),
            ));
        }
        if !scheme.break_point {
            continue;
        }
        for (_, q) in ends.iter().enumerate().filter(|(k, _)| Some(*k) != used) {
            let v = q.direction.vector();
            // Just beyond the point: at it, the break would cut a used point sharing it.
            let beyond = Point::new(at.x + q.at.x + v.x, at.y + q.at.y + v.y);
            let (id, c) = cs::place(
                doc,
                page,
                &cs::Placement {
                    number: cs::BREAK_POINT,
                    variant: VariantName::A,
                    target_variant: 1,
                    specify_targets: true,
                    draw_as_point: false,
                },
                beyond,
            )?;
            changes.extend(c.into_iter().filter(|c| !loaded(id)(c)));
        }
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
    fn a_scheme_has_a_row_per_side_and_direction_and_falls_back_to_the_shipped_one() {
        // CON-038: symbol, variant, arrangement and distance per side and direction.
        let mut s = SymbolScheme::of_symbol(cs::INTERRUPTION_POINT_THROUGH);
        assert_eq!(s.rows.len(), 8);
        let i = s
            .rows
            .iter()
            .position(|r| r.side == Side::Target && r.direction == Direction::Left)
            .unwrap();
        s.rows[i].distance = 12.0;
        assert_eq!(s.row(Side::Target, Direction::Left).distance, 12.0);
        assert_eq!(s.row(Side::Source, Direction::Left).distance, 4.0);
        s.rows.remove(i);
        assert_eq!(
            s.row(Side::Target, Direction::Left).number,
            cs::INTERRUPTION_POINT
        );
        assert!(s.error().is_none());
        s.rows[0].distance = 0.0;
        assert!(s.error().is_some());
        // Stored and read back with the shipped ones beside it.
        let mut all = Schemes::new();
        all.insert(
            "Own".to_string(),
            Scheme {
                description: String::new(),
                value: s.clone(),
            },
        );
        let read: Schemes<SymbolScheme> =
            crate::numbering::read_schemes(&crate::numbering::write_schemes(&all));
        assert_eq!(read["Own"].value, s);
        let settings = Settings::new(crate::settings::SettingsRegistry::standard());
        assert_eq!(schemes(&settings).len(), 2);
        assert_eq!(
            scheme(&settings, Trade::ProcessEngineering).rows[0].number,
            cs::INTERRUPTION_POINT_THROUGH,
            "a scheme of its own per trade"
        );
        assert_eq!(
            scheme(&settings, Trade::ElectricalEngineering),
            SymbolScheme::default()
        );
    }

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
