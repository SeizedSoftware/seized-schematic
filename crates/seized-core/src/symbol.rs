//! Symbols and symbol libraries (T3.2; spec DEV-017, DEV-018, MD-019; ADR-0018).
//!
//! A symbol is graphics, connection points and text placeholders; its logic comes from
//! the function definition it names. It has up to eight variants A–H plus a contact-image
//! and a connection-point variant, all with the same connection points in their own
//! layout. A library is a folder `<Name>.sschsym/` with `library.toml` and one
//! `<number>.toml` per symbol, so saving a symbol writes only that symbol's file.

use seized_geom::{Point, Shape, Transform};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// File name extension of a library folder.
pub const LIBRARY_EXTENSION: &str = "sschsym";
/// The library's own file inside its folder.
pub const LIBRARY_FILE: &str = "library.toml";

/// A symbol variant (MD-019).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum VariantName {
    A,
    B,
    C,
    D,
    E,
    F,
    G,
    H,
    /// Drawn in contact images.
    #[serde(rename = "contact_image")]
    ContactImage,
    /// Drawn when the symbol is shown as a connection point.
    #[serde(rename = "connection_point")]
    ConnectionPoint,
}

impl VariantName {
    pub const ALL: [VariantName; 10] = [
        VariantName::A,
        VariantName::B,
        VariantName::C,
        VariantName::D,
        VariantName::E,
        VariantName::F,
        VariantName::G,
        VariantName::H,
        VariantName::ContactImage,
        VariantName::ConnectionPoint,
    ];

    /// The eight graphical variants A–H.
    pub const LETTERS: [VariantName; 8] = [
        VariantName::A,
        VariantName::B,
        VariantName::C,
        VariantName::D,
        VariantName::E,
        VariantName::F,
        VariantName::G,
        VariantName::H,
    ];

    pub fn label(self) -> &'static str {
        match self {
            VariantName::A => "A",
            VariantName::B => "B",
            VariantName::C => "C",
            VariantName::D => "D",
            VariantName::E => "E",
            VariantName::F => "F",
            VariantName::G => "G",
            VariantName::H => "H",
            VariantName::ContactImage => "Contact image",
            VariantName::ConnectionPoint => "Connection point",
        }
    }

    /// The variant named by `s` ("A" … "H", "contact_image", "connection_point").
    pub fn parse(s: &str) -> Option<VariantName> {
        VariantName::ALL.into_iter().find(|v| {
            v.label() == s
                || serde_json::to_value(v)
                    .ok()
                    .and_then(|j| j.as_str().map(str::to_string))
                    .as_deref()
                    == Some(s)
        })
    }
}

/// The direction a connection leaves a connection point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

impl Direction {
    pub fn vector(self) -> Point {
        match self {
            Direction::Up => Point::new(0.0, 1.0),
            Direction::Down => Point::new(0.0, -1.0),
            Direction::Left => Point::new(-1.0, 0.0),
            Direction::Right => Point::new(1.0, 0.0),
        }
    }

    fn of(v: Point) -> Direction {
        if v.x.abs() >= v.y.abs() {
            if v.x >= 0.0 {
                Direction::Right
            } else {
                Direction::Left
            }
        } else if v.y >= 0.0 {
            Direction::Up
        } else {
            Direction::Down
        }
    }

    /// The direction a quarter turn counter-clockwise (Tab while placing, MD-018).
    pub fn turned(self) -> Direction {
        match self {
            Direction::Right => Direction::Up,
            Direction::Up => Direction::Left,
            Direction::Left => Direction::Down,
            Direction::Down => Direction::Right,
        }
    }

    /// The direction after the linear part of `t` (multiples of 90°).
    pub fn transformed(self, t: &Transform) -> Direction {
        Direction::of(t.apply_vector(self.vector()))
    }
}

/// Where a connection point sits in one variant.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PlacedPoint {
    /// Position in millimetres relative to the symbol's origin (its insertion point).
    pub at: Point,
    pub direction: Direction,
}

/// A text placeholder: where a property of the component is shown (DEV-018).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Placeholder {
    /// Property key, e.g. the device tag or `connection_point_designation`.
    pub property: String,
    /// Index of an indexed property (a connection point's number); 0 for plain ones.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub slot: u16,
    pub at: Point,
    /// Alignment code of the insertion point (see `text::Alignment`).
    #[serde(default)]
    pub align: i64,
    /// Degrees, counter-clockwise.
    #[serde(default, skip_serializing_if = "is_zero_f")]
    pub angle: f64,
    /// Where it goes turned by 90° (MD-020: the newer DIN practice for connection point
    /// designations), shown with the project setting of GED-048.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotated: Option<Rotated>,
}

/// Project setting (GED-048): connection point designations take their rotated placement.
pub const ROTATED_DESIGNATIONS_SETTING: &str = "project.graphics.rotated_designations";

/// A placeholder's rotated placement (MD-020), relative to the insertion point like it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rotated {
    pub at: Point,
    #[serde(default)]
    pub align: i64,
    #[serde(default)]
    pub angle: f64,
}

fn is_zero(v: &u16) -> bool {
    *v == 0
}

fn is_zero_f(v: &f64) -> bool {
    *v == 0.0
}

/// The property key of a connection point's designation; its slot is the point's number.
pub const POINT_DESIGNATION: &str = "connection_point_designation";

/// A fixed text of the symbol's graphics ("M" in a motor), always upright.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Label {
    pub text: String,
    pub at: Point,
    /// Height of capitals (mm).
    pub size: f64,
    /// Alignment code of the insertion point (see `text::Alignment`).
    #[serde(default)]
    pub align: i64,
}

/// One variant's graphics.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Variant {
    #[serde(default)]
    pub shapes: Vec<Shape>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<Label>,
    /// One per connection point, in designation order.
    #[serde(default)]
    pub points: Vec<PlacedPoint>,
    #[serde(default)]
    pub texts: Vec<Placeholder>,
    /// The contact image components of the symbol show unless they have their own (MD-021):
    /// only its alignment and position matter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact_image: Option<crate::contact_image::ContactImage>,
}

impl Variant {
    /// This variant moved by `t`. Texts keep their angle unless `turn_texts` says so for
    /// connection point designations (first) or the other properties (second).
    pub fn transformed(&self, t: &Transform, turn_texts: (bool, bool)) -> Variant {
        Variant {
            contact_image: self.contact_image.clone(),
            shapes: self.shapes.iter().map(|s| s.transform(t)).collect(),
            labels: self
                .labels
                .iter()
                .map(|l| Label {
                    at: t.apply(l.at),
                    ..l.clone()
                })
                .collect(),
            points: self
                .points
                .iter()
                .map(|p| PlacedPoint {
                    at: t.apply(p.at),
                    direction: p.direction.transformed(t),
                })
                .collect(),
            texts: transformed_texts(&self.texts, t, turn_texts),
        }
    }
}

/// Placeholders moved by `t`; `turn_texts` turns the connection point designations and the
/// other placed properties along.
pub fn transformed_texts(
    texts: &[Placeholder],
    t: &Transform,
    turn_texts: (bool, bool),
) -> Vec<Placeholder> {
    use crate::format::Choice;
    texts
        .iter()
        .map(|x| {
            let turn = if x.property == POINT_DESIGNATION {
                turn_texts.0
            } else {
                turn_texts.1
            };
            // A mirrored text would read backwards; it runs the other way instead, as
            // mirrored texts on pages do.
            let turned = |angle: f64| {
                if turn {
                    let flip = if t.mirrors() { 180.0 } else { 0.0 };
                    (t.angle_of(angle) + flip).rem_euclid(360.0)
                } else {
                    angle
                }
            };
            // A text kept upright keeps its side of the symbol instead.
            let upright = !turn && x.angle.rem_euclid(360.0) == 0.0;
            let align = if upright {
                crate::text::Alignment::from_code(x.align).moved(t).code()
            } else {
                x.align
            };
            Placeholder {
                at: t.apply(x.at),
                align,
                angle: turned(x.angle),
                rotated: x.rotated.map(|r| Rotated {
                    at: t.apply(r.at),
                    angle: turned(r.angle),
                    ..r
                }),
                ..x.clone()
            }
        })
        .collect()
}

/// The name the base set of placed properties (a variant's own placeholders) goes by; as a
/// component's arrangement reference, it keeps the component on them whatever is flagged
/// default (ADR-0019).
pub const DEFAULT_SETTING: &str = "Default setting";

/// A named set of placed properties of one variant, besides its own (MD-021, ADR-0028).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SymbolArrangement {
    pub name: String,
    pub variant: VariantName,
    #[serde(default)]
    pub texts: Vec<Placeholder>,
}

/// What a symbol's text holds beside the symbol: the text of its function definition when
/// that is a user's own (ADR-0254).
#[derive(Serialize, Deserialize)]
struct WithDefinition {
    own_definition: Option<String>,
}

/// One symbol (DEV-018).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Symbol {
    /// Unique in its library; the stored reference.
    pub number: u32,
    /// Begins with the device identifier; searchable.
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Key of the function definition giving the logic; none for graphics-only symbols
    /// (connection symbols, ADR-0042).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub function: Option<String>,
    /// One per connection point; the designation is the position (1, 2, 3 …), the
    /// description is free text and may repeat.
    #[serde(default)]
    pub point_descriptions: Vec<String>,
    /// Overrides the library's default variant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_variant: Option<VariantName>,
    /// Blocks new placements.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub prevent_placement: bool,
    /// Symbol-specific connection point logic (MD-018): when set, a placed component takes
    /// it over its function definition's; empty, the definition's applies.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub logic: Vec<crate::point_logic::PointLogic>,
    /// Further named sets of placed properties per variant (MD-021, ADR-0028).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub arrangements: Vec<SymbolArrangement>,
    /// The arrangement a variant's components show by default; none: its own placeholders.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub default_arrangements: BTreeMap<VariantName, String>,
    /// Block property formats a placed component takes for the indices it has none of
    /// (EDT-049).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub block_formats: Vec<SymbolFormat>,
    /// A connection symbol's kind and target tracking (CON-002, ADR-0042).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connection: Option<crate::connection_symbol::Spec>,
    /// The cell of the PCT type matrix (PRE-044) this symbol draws, by
    /// [`crate::pct::symbol_number`]: PCT loops are placed with it, no component.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pct_type: Option<u32>,
    /// A topology symbol (CAB-043, ADR-0265), sized for pages of the scale 1 to this: its
    /// insertion point is a topology connection point, where routing paths end. It has no
    /// ordinary connection points beside it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topology: Option<f64>,
    pub variants: BTreeMap<VariantName, Variant>,
}

/// Block property format `index` of a symbol (EDT-049).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SymbolFormat {
    pub index: u16,
    pub format: crate::block_format::BlockFormat,
}

/// What can be wrong with a symbol.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SymbolError {
    NumberTaken(u32),
    PointCount {
        variant: VariantName,
        has: usize,
        expected: usize,
    },
    NoVariantA,
    UnknownFunction(String),
    /// The definition has fewer connection points than the symbol (FUN-010).
    FunctionTooSmall {
        function: String,
        points: usize,
    },
    /// The symbol's own logic does not have the function definition's points (MD-018).
    LogicCount {
        has: usize,
        expected: usize,
    },
    /// An arrangement name that is empty, reserved, or taken in its variant (ADR-0028).
    ArrangementName(String),
    /// An arrangement or default naming a variant or arrangement the symbol lacks.
    NoArrangement(String),
    VariantExists(VariantName),
    NoVariant(VariantName),
    /// Variants turn by multiples of 90°.
    Angle(String),
    /// A connection symbol's tracking does not fit its points, or it names a function.
    Connection(String),
    /// A PCT loop's symbol has a connection point or a function.
    PctType,
    /// A topology symbol with ordinary connection points, or as a connection symbol, or
    /// for no page scale (CAB-043).
    Topology(&'static str),
    Parse(String),
    ReadOnly(String),
}

impl std::fmt::Display for SymbolError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SymbolError::NumberTaken(n) => write!(f, "symbol number {n} is already taken"),
            SymbolError::PointCount {
                variant,
                has,
                expected,
            } => write!(
                f,
                "variant {} has {has} connection points, the symbol {expected}",
                variant.label()
            ),
            SymbolError::NoVariantA => f.write_str("a symbol needs variant A"),
            SymbolError::ArrangementName(n) => {
                write!(f, "\"{n}\" cannot name another arrangement of the variant")
            }
            SymbolError::NoArrangement(n) => write!(f, "there is no arrangement {n}"),
            SymbolError::LogicCount { has, expected } => write!(
                f,
                "the symbol's own logic has {has} connection points, its function definition \
                 {expected}"
            ),
            SymbolError::UnknownFunction(k) => write!(f, "unknown function definition {k}"),
            SymbolError::FunctionTooSmall { function, points } => write!(
                f,
                "function definition {function} has fewer than {points} connection points"
            ),
            SymbolError::VariantExists(v) => write!(f, "variant {} exists already", v.label()),
            SymbolError::NoVariant(v) => write!(f, "variant {} does not exist", v.label()),
            SymbolError::Angle(a) => write!(f, "variants turn by multiples of 90°, not {a}"),
            SymbolError::Connection(e) => write!(f, "connection symbol: {e}"),
            SymbolError::PctType => f.write_str(
                "the symbol of a PCT loop has no connection points and no function definition",
            ),
            SymbolError::Topology(e) => f.write_str(e),
            SymbolError::Parse(e) => f.write_str(e),
            SymbolError::ReadOnly(name) => write!(
                f,
                "the symbol library {name} is a special library and cannot be opened for editing"
            ),
        }
    }
}

impl std::error::Error for SymbolError {}

impl Symbol {
    /// The letters its name begins with: the identifier a new device takes from it.
    pub fn letters(&self) -> &str {
        let end = self
            .name
            .find(|c: char| !c.is_alphabetic())
            .unwrap_or(self.name.len());
        &self.name[..end]
    }

    /// Number of connection points.
    pub fn point_count(&self) -> usize {
        self.point_descriptions.len()
    }

    /// The variant shown when none is chosen: the symbol's own default, else the
    /// library's, else A (MD-013).
    pub fn default_variant(&self, library_default: Option<VariantName>) -> VariantName {
        self.default_variant
            .filter(|v| self.variants.contains_key(v))
            .or(library_default.filter(|v| self.variants.contains_key(v)))
            .unwrap_or(VariantName::A)
    }

    /// Check that every variant has the symbol's connection points and that the function
    /// definition exists and has enough of them.
    pub fn validate(&self) -> Result<(), SymbolError> {
        if !self.variants.contains_key(&VariantName::A) {
            return Err(SymbolError::NoVariantA);
        }
        for (k, a) in self.arrangements.iter().enumerate() {
            let name = a.name.trim();
            if name.is_empty()
                || name != a.name
                || name == DEFAULT_SETTING
                || self.arrangements[..k]
                    .iter()
                    .any(|b| b.variant == a.variant && b.name == a.name)
            {
                return Err(SymbolError::ArrangementName(a.name.clone()));
            }
            if !self.variants.contains_key(&a.variant) {
                return Err(SymbolError::NoArrangement(format!(
                    "{} ({})",
                    a.name,
                    a.variant.label()
                )));
            }
        }
        for (v, name) in &self.default_arrangements {
            if self.arrangement(*v, name).is_none() {
                return Err(SymbolError::NoArrangement(format!(
                    "{name} ({})",
                    v.label()
                )));
            }
        }
        for (name, v) in &self.variants {
            if v.points.len() != self.point_count() {
                return Err(SymbolError::PointCount {
                    variant: *name,
                    has: v.points.len(),
                    expected: self.point_count(),
                });
            }
        }
        if let Some(scale) = self.topology {
            if self.point_count() > 0 || self.connection.is_some() {
                return Err(SymbolError::Topology(
                    "a symbol has a topology connection point or ordinary ones, not both",
                ));
            }
            if !(scale.is_finite() && scale > 0.0) {
                return Err(SymbolError::Topology("a page scale is greater than 0"));
            }
        }
        if let Some(spec) = &self.connection {
            if self.function.is_some() {
                return Err(SymbolError::Connection(
                    "it carries no function definition".into(),
                ));
            }
            spec.validate(self.point_count())
                .map_err(SymbolError::Connection)?;
        }
        if let Some(n) = self.pct_type {
            let plain = self.function.is_none() && self.connection.is_none();
            if !plain || self.point_count() > 0 || crate::pct::type_of_number(n).is_none() {
                return Err(SymbolError::PctType);
            }
        }
        if let Some(key) = &self.function {
            let def = crate::function_definitions::library()
                .get(key)
                .ok_or_else(|| SymbolError::UnknownFunction(key.clone()))?;
            if def.point_count().is_some_and(|n| n < self.point_count()) {
                return Err(SymbolError::FunctionTooSmall {
                    function: key.clone(),
                    points: self.point_count(),
                });
            }
            let expected = def.logic(self.point_count()).len();
            if !self.logic.is_empty() && self.logic.len() != expected {
                return Err(SymbolError::LogicCount {
                    has: self.logic.len(),
                    expected,
                });
            }
        } else if !self.logic.is_empty() {
            // Without a definition the logic has nothing to adapt.
            return Err(SymbolError::LogicCount {
                has: self.logic.len(),
                expected: 0,
            });
        }
        Ok(())
    }

    /// Arrangement `name` of variant `v`.
    pub fn arrangement(&self, v: VariantName, name: &str) -> Option<&SymbolArrangement> {
        self.arrangements
            .iter()
            .find(|a| a.variant == v && a.name == name)
    }

    /// The names of variant `v`'s arrangements, besides its own placeholders.
    pub fn arrangement_names(&self, v: VariantName) -> Vec<&str> {
        self.arrangements
            .iter()
            .filter(|a| a.variant == v)
            .map(|a| a.name.as_str())
            .collect()
    }

    /// The placed properties variant `v`'s components show by default: its default
    /// arrangement's, else its own (ADR-0028).
    pub fn placeholders(&self, v: VariantName) -> &[Placeholder] {
        self.default_arrangements
            .get(&v)
            .and_then(|name| self.arrangement(v, name))
            .map_or_else(
                || self.variants.get(&v).map_or(&[][..], |x| &x.texts[..]),
                |a| &a.texts[..],
            )
    }

    /// Create variant `target` from `source` (MD-019): flipped across the Y axis through
    /// the origin if `flip`, then turned by `angle` degrees (a multiple of 90) about the
    /// origin; `turn_texts` turns the connection point designations and the other placed
    /// properties along.
    pub fn derive_variant(
        &mut self,
        source: VariantName,
        target: VariantName,
        angle: f64,
        flip: bool,
        turn_texts: (bool, bool),
    ) -> Result<(), SymbolError> {
        if self.variants.contains_key(&target) {
            return Err(SymbolError::VariantExists(target));
        }
        if angle.rem_euclid(90.0) != 0.0 {
            return Err(SymbolError::Angle(angle.to_string()));
        }
        let from = self
            .variants
            .get(&source)
            .ok_or(SymbolError::NoVariant(source))?;
        let origin = Point::new(0.0, 0.0);
        let mut t = Transform::rotate(0.0, origin);
        if flip {
            t = t.then(Transform::mirror(origin, Point::new(0.0, 1.0)));
        }
        t = t.then(Transform::rotate(angle, origin));
        let v = from.transformed(&t, turn_texts);
        self.variants.insert(target, v);
        // ADR-0028: the source's arrangements come along, moved alike.
        let derived: Vec<SymbolArrangement> = self
            .arrangements
            .iter()
            .filter(|a| a.variant == source)
            .map(|a| SymbolArrangement {
                name: a.name.clone(),
                variant: target,
                texts: transformed_texts(&a.texts, &t, turn_texts),
            })
            .collect();
        self.arrangements.extend(derived);
        if let Some(name) = self.default_arrangements.get(&source).cloned() {
            self.default_arrangements.insert(target, name);
        }
        Ok(())
    }

    /// The symbol file's text.
    pub fn to_toml(&self) -> String {
        let mut text = toml::to_string(self).expect("a symbol serialises");
        // A user's own function definition goes along, so the symbol opens anywhere.
        if let Some(own) = self
            .function
            .as_deref()
            .and_then(crate::own_definitions::text)
        {
            let with = WithDefinition {
                own_definition: Some(own.to_string()),
            };
            text = toml::to_string(&with).expect("a text serialises") + &text;
        }
        text
    }

    /// Read a symbol file and validate it.
    pub fn from_toml(text: &str) -> Result<Symbol, SymbolError> {
        let parse = |e: toml::de::Error| SymbolError::Parse(e.to_string());
        let s: Symbol = toml::from_str(text).map_err(parse)?;
        if s.function
            .as_deref()
            .is_some_and(crate::own_definitions::is_own)
        {
            let with: WithDefinition = toml::from_str(text).map_err(parse)?;
            if let Some(own) = with.own_definition {
                crate::own_definitions::register(&own).map_err(SymbolError::Parse)?;
            }
        }
        s.validate()?;
        Ok(s)
    }
}

/// `library.toml`: what a library says about itself (MD-016, ADR-0029).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LibraryInfo {
    #[serde(default)]
    pub description: String,
    /// Special libraries (device boxes, PLC boxes …) cannot be opened for editing (DEV-017).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub read_only: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub version: String,
    /// Who created it, and for which company; set on creation.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub creator: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub company: String,
    /// Unix seconds; 0 unknown.
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub created: i64,
    /// The grid its symbols are drawn on (mm).
    #[serde(default = "default_grid")]
    pub grid_mm: f64,
    /// A single-line library (FLU-001, ADR-0107): its symbols are the single-line
    /// counterparts of multi-line ones of the same number and function definition.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub single_line: bool,
}

fn is_zero_i64(v: &i64) -> bool {
    *v == 0
}

fn default_grid() -> f64 {
    4.0
}

impl Default for LibraryInfo {
    fn default() -> Self {
        LibraryInfo {
            description: String::new(),
            read_only: false,
            version: String::new(),
            creator: String::new(),
            company: String::new(),
            created: 0,
            grid_mm: default_grid(),
            single_line: false,
        }
    }
}

/// The extension of a library exchange file (ADR-0029).
pub const EXCHANGE_EXTENSION: &str = "sschsymx";

/// A library exchange file: one TOML document (ADR-0029).
#[derive(Debug, Serialize, Deserialize)]
struct Exchange {
    name: String,
    #[serde(default)]
    info: LibraryInfo,
    #[serde(default, rename = "symbol")]
    symbols: Vec<Symbol>,
}

/// How copy-and-scale treats free texts and property placements (MD-016, ADR-0029).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scaling {
    /// The target grid (mm); geometry scales by target ÷ source grid.
    pub grid_mm: f64,
    /// Free texts and placements: positions and sizes multiplied by it; 1 keeps them.
    pub text_factor: u32,
    /// Their scaled positions snap to this step (mm), if any.
    pub round_to: Option<f64>,
}

/// Tenths of an inch, the rounding step of inch units (ADR-0029).
pub const INCH_STEP_MM: f64 = 2.54;

/// A symbol library: its name (the folder name without extension) and symbols by number.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SymbolLibrary {
    pub name: String,
    pub info: LibraryInfo,
    pub symbols: BTreeMap<u32, Symbol>,
}

/// The highest symbol number (MD-018).
pub const MAX_NUMBER: u32 = 32_000;

impl SymbolLibrary {
    pub fn new(name: &str, description: &str) -> SymbolLibrary {
        SymbolLibrary {
            name: name.to_string(),
            info: LibraryInfo {
                description: description.to_string(),
                ..LibraryInfo::default()
            },
            symbols: BTreeMap::new(),
        }
    }

    /// Add a symbol; its number must be free in the library (DEV-018).
    pub fn insert(&mut self, symbol: Symbol) -> Result<(), SymbolError> {
        symbol.validate()?;
        if self.symbols.contains_key(&symbol.number) {
            return Err(SymbolError::NumberTaken(symbol.number));
        }
        self.symbols.insert(symbol.number, symbol);
        Ok(())
    }

    /// The library as an exchange file's text (MD-016, ADR-0029).
    pub fn to_exchange(&self) -> String {
        toml::to_string(&Exchange {
            name: self.name.clone(),
            info: self.info.clone(),
            symbols: self.symbols.values().cloned().collect(),
        })
        .expect("a library serialises")
    }

    /// A library from an exchange file's text: every symbol validated, numbers unique.
    pub fn from_exchange(text: &str) -> Result<SymbolLibrary, String> {
        let x: Exchange = toml::from_str(text).map_err(|e| e.to_string())?;
        let mut lib = SymbolLibrary {
            name: x.name,
            info: x.info,
            symbols: BTreeMap::new(),
        };
        for s in x.symbols {
            let n = s.number;
            lib.insert(s).map_err(|e| format!("Symbol {n}: {e}"))?;
        }
        Ok(lib)
    }

    /// A copy of the library named `name`, scaled to `s.grid_mm` (MD-016, ADR-0029):
    /// geometry by the grid ratio about each insertion point, free texts and placements by
    /// the text factor, rounded if asked.
    pub fn scaled(&self, name: &str, s: &Scaling) -> Result<SymbolLibrary, String> {
        // NaN is no grid either: only a positive finite size passes.
        let valid = |g: f64| g.is_finite() && g > 0.0;
        if !valid(s.grid_mm) || !valid(self.info.grid_mm) {
            return Err("Grids are greater than 0 mm".into());
        }
        if s.text_factor == 0 {
            return Err("The text factor is a whole number greater than 0".into());
        }
        let geometry = Transform::scale(s.grid_mm / self.info.grid_mm, Point::new(0.0, 0.0));
        let k = f64::from(s.text_factor);
        let text_at = |p: Point| {
            let p = Point::new(p.x * k, p.y * k);
            match s.round_to {
                Some(step) if step > 0.0 => {
                    Point::new((p.x / step).round() * step, (p.y / step).round() * step)
                }
                _ => p,
            }
        };
        let texts = |t: &[Placeholder]| -> Vec<Placeholder> {
            t.iter()
                .map(|x| Placeholder {
                    at: text_at(x.at),
                    ..x.clone()
                })
                .collect()
        };
        let mut out = SymbolLibrary {
            name: name.to_string(),
            info: LibraryInfo {
                grid_mm: s.grid_mm,
                ..self.info.clone()
            },
            symbols: BTreeMap::new(),
        };
        for symbol in self.symbols.values() {
            let mut copy = symbol.clone();
            // Drawn larger, a topology symbol is for pages of a larger scale.
            copy.topology = copy.topology.map(|t| t * s.grid_mm / self.info.grid_mm);
            for v in copy.variants.values_mut() {
                v.shapes = v.shapes.iter().map(|x| x.transform(&geometry)).collect();
                for p in &mut v.points {
                    p.at = geometry.apply(p.at);
                }
                for l in &mut v.labels {
                    l.at = text_at(l.at);
                    l.size *= k;
                }
                v.texts = texts(&v.texts);
            }
            for a in &mut copy.arrangements {
                a.texts = texts(&a.texts);
            }
            out.insert(copy).map_err(|e| e.to_string())?;
        }
        Ok(out)
    }

    /// The first free symbol number from 0 (MD-018, MD-022); none when all are taken.
    pub fn next_free_number(&self) -> Option<u32> {
        (0..=MAX_NUMBER).find(|n| !self.symbols.contains_key(n))
    }

    /// `name` for a symbol joining the library: as it is, or "<name> (copy)" when a symbol
    /// has it already, then "<name> (copy 2)" and on (MD-022).
    pub fn free_name(&self, name: &str) -> String {
        let taken = |n: &str| self.symbols.values().any(|s| s.name == n);
        if !taken(name) {
            return name.to_string();
        }
        let first = format!("{name} (copy)");
        if !taken(&first) {
            return first;
        }
        (2..)
            .map(|k| format!("{name} (copy {k})"))
            .find(|n| !taken(n))
            .expect("some copy name is free")
    }

    /// Adds an exact copy of `symbol` as number `number` named `name` (MD-022); without
    /// `with_variants`, only its first variant and that variant's arrangements.
    pub fn copy_in(
        &mut self,
        symbol: &Symbol,
        number: u32,
        name: &str,
        description: &str,
        with_variants: bool,
    ) -> Result<(), SymbolError> {
        let mut copy = symbol.clone();
        copy.number = number;
        copy.name = name.to_string();
        copy.description = description.to_string();
        if !with_variants {
            let first = *copy.variants.keys().next().ok_or(SymbolError::NoVariantA)?;
            copy.variants.retain(|v, _| *v == first);
            copy.arrangements.retain(|a| a.variant == first);
            copy.default_arrangements.retain(|v, _| *v == first);
        }
        self.insert(copy)
    }

    /// The symbol's name as listed with the library's preceding sign (MD-013), e.g.
    /// `I:SL`; just the name without a sign.
    pub fn listed_name(prefix: &str, symbol: &Symbol) -> String {
        if prefix.is_empty() {
            symbol.name.clone()
        } else {
            format!("{prefix}:{}", symbol.name)
        }
    }

    /// The preceding sign suggested for a library: its name's first letter (MD-013).
    pub fn suggested_prefix(name: &str) -> String {
        name.chars()
            .next()
            .map(|c| c.to_string())
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_geom::pt;

    const NO_CONTACT: &str = "electrical_engineering/coils_contacts_and_protective_circuits/no_contact/no_contact_2_connection_points/no_contact_general";

    fn contact(number: u32) -> Symbol {
        let a = Variant {
            contact_image: None,
            labels: vec![],
            shapes: vec![Shape::Line {
                a: pt(0.0, -4.0),
                b: pt(2.0, -8.0),
            }],
            points: vec![
                PlacedPoint {
                    at: pt(0.0, 0.0),
                    direction: Direction::Up,
                },
                PlacedPoint {
                    at: pt(0.0, -12.0),
                    direction: Direction::Down,
                },
            ],
            texts: vec![
                Placeholder {
                    rotated: None,
                    property: POINT_DESIGNATION.into(),
                    slot: 1,
                    at: pt(-1.0, -1.0),
                    align: 10,
                    angle: 0.0,
                },
                Placeholder {
                    rotated: None,
                    property: crate::function::FUNCTION_TEXT_KEY.into(),
                    slot: 0,
                    at: pt(3.0, -6.0),
                    align: 2,
                    angle: 0.0,
                },
            ],
        };
        Symbol {
            number,
            name: "SL".into(),
            description: "NO contact".into(),
            function: Some(NO_CONTACT.into()),
            point_descriptions: vec![String::new(), String::new()],
            default_variant: None,
            prevent_placement: false,
            logic: Vec::new(),
            arrangements: Vec::new(),
            default_arrangements: BTreeMap::new(),
            block_formats: Vec::new(),
            connection: None,
            pct_type: None,
            topology: None,
            variants: [(VariantName::A, a)].into_iter().collect(),
        }
    }

    #[test]
    fn a_library_round_trips_through_its_exchange_file() {
        // MD-016, ADR-0029: one TOML file with the library's properties and every symbol.
        let mut lib = crate::symbol_starter::library();
        lib.info.version = "1.2".into();
        lib.info.created = 1_700_000_000;
        let text = lib.to_exchange();
        assert_eq!(SymbolLibrary::from_exchange(&text).unwrap(), lib);
        // A broken symbol is refused, naming it.
        let bad = text.replacen("number = 1\n", "number = 2\n", 1);
        assert!(
            SymbolLibrary::from_exchange(&bad)
                .unwrap_err()
                .contains("Symbol 2")
        );
        // Old library files have no grid: 4 mm.
        let old: LibraryInfo = toml::from_str("description = \"x\"").unwrap();
        assert_eq!(old.grid_mm, 4.0);
    }

    #[test]
    fn a_library_scales_to_another_grid_with_its_texts() {
        // MD-016 acceptance: a 4 mm library scaled to 2 mm with text factor 2: geometry
        // halves, text placements double.
        let mut lib = SymbolLibrary::new("Mine", "");
        lib.insert(contact(1)).unwrap();
        let s = &lib.symbols[&1];
        let a = &s.variants[&VariantName::A];
        let scaled = lib
            .scaled(
                "Small",
                &Scaling {
                    grid_mm: 2.0,
                    text_factor: 2,
                    round_to: None,
                },
            )
            .unwrap();
        assert_eq!((scaled.name.as_str(), scaled.info.grid_mm), ("Small", 2.0));
        let b = &scaled.symbols[&1].variants[&VariantName::A];
        for (p, q) in a.points.iter().zip(&b.points) {
            assert_eq!(
                q.at,
                Point::new(p.at.x / 2.0, p.at.y / 2.0),
                "geometry halves"
            );
        }
        for (p, q) in a.texts.iter().zip(&b.texts) {
            assert_eq!(
                q.at,
                Point::new(p.at.x * 2.0, p.at.y * 2.0),
                "placements double"
            );
        }
        // 1:1 keeps them; rounding snaps them.
        let kept = lib
            .scaled(
                "Same",
                &Scaling {
                    grid_mm: 2.0,
                    text_factor: 1,
                    round_to: Some(INCH_STEP_MM),
                },
            )
            .unwrap();
        for t in &kept.symbols[&1].variants[&VariantName::A].texts {
            let steps = t.at.x / INCH_STEP_MM;
            assert!((steps - steps.round()).abs() < 1e-9, "{t:?}");
        }
        let zero = Scaling {
            grid_mm: 2.0,
            text_factor: 0,
            round_to: None,
        };
        assert!(lib.scaled("X", &zero).is_err());
    }

    #[test]
    fn a_copy_in_its_own_library_is_named_as_a_copy() {
        // MD-022 acceptance: copying a symbol into its own library proposes the next free
        // number and the "(copy)" name; without variants only the first one comes along.
        let mut lib = SymbolLibrary::new("Mine", "");
        let mut s = contact(0);
        s.derive_variant(VariantName::A, VariantName::B, 90.0, false, (false, false))
            .unwrap();
        lib.insert(s.clone()).unwrap();
        assert_eq!(lib.next_free_number(), Some(1));
        assert_eq!(lib.free_name("SL"), "SL (copy)");
        assert_eq!(lib.free_name("Other"), "Other");
        lib.copy_in(&s, 1, &lib.free_name("SL"), "copied", true)
            .unwrap();
        let copy = &lib.symbols[&1];
        assert_eq!(
            (copy.name.as_str(), copy.description.as_str()),
            ("SL (copy)", "copied")
        );
        assert_eq!(copy.variants, s.variants, "an exact copy");
        assert_eq!(lib.free_name("SL"), "SL (copy 2)");
        lib.copy_in(&s, 2, "Single", "", false).unwrap();
        assert_eq!(lib.symbols[&2].variants.len(), 1);
        assert_eq!(
            lib.copy_in(&s, 2, "Again", "", true),
            Err(SymbolError::NumberTaken(2))
        );
    }

    #[test]
    fn arrangements_are_validated_and_derived_with_their_variant() {
        // ADR-0028: names are unique per variant and not reserved; a default names an
        // arrangement of its variant; a derived variant gets the source's arrangements.
        let mut s = contact(1);
        let only_dt = SymbolArrangement {
            name: "Only DT".into(),
            variant: VariantName::A,
            texts: s.variants[&VariantName::A].texts[..1].to_vec(),
        };
        s.arrangements.push(only_dt.clone());
        assert!(s.validate().is_ok());
        assert_eq!(
            s.placeholders(VariantName::A).len(),
            2,
            "no default: its own"
        );
        s.default_arrangements
            .insert(VariantName::A, "Only DT".into());
        assert_eq!(s.placeholders(VariantName::A), &only_dt.texts[..]);
        s.derive_variant(VariantName::A, VariantName::B, 90.0, false, (true, true))
            .unwrap();
        assert_eq!(s.arrangement_names(VariantName::B), ["Only DT"]);
        assert_eq!(s.default_arrangements[&VariantName::B], "Only DT");
        let turned = &s.arrangement(VariantName::B, "Only DT").unwrap().texts[0];
        assert_eq!(turned.angle, 90.0, "placed properties turned along");
        assert!(s.validate().is_ok());
        for bad in ["", " Only DT", DEFAULT_SETTING, "Only DT"] {
            let mut t = s.clone();
            t.arrangements.push(SymbolArrangement {
                name: bad.into(),
                ..only_dt.clone()
            });
            assert!(
                matches!(t.validate(), Err(SymbolError::ArrangementName(_))),
                "{bad:?}"
            );
        }
        let mut t = s.clone();
        t.default_arrangements
            .insert(VariantName::A, "Missing".into());
        assert!(matches!(t.validate(), Err(SymbolError::NoArrangement(_))));
        let mut t = s.clone();
        t.arrangements[0].variant = VariantName::C;
        assert!(
            matches!(t.validate(), Err(SymbolError::NoArrangement(_))),
            "no variant C"
        );
        // The file keeps them.
        assert_eq!(Symbol::from_toml(&s.to_toml()).unwrap(), s);
    }

    #[test]
    fn two_symbols_cannot_share_a_number_but_points_may_share_a_description() {
        // DEV-018 acceptance.
        let mut lib = SymbolLibrary::new("IEC_Symbol", "");
        let mut s = contact(1);
        s.point_descriptions = vec!["Main".into(), "Main".into()];
        lib.insert(s).unwrap();
        assert_eq!(lib.insert(contact(1)), Err(SymbolError::NumberTaken(1)));
        lib.insert(contact(2)).unwrap();
        assert_eq!(lib.symbols.len(), 2);
    }

    #[test]
    fn a_new_variant_turns_and_flips_with_the_same_points() {
        // MD-019 acceptance: B from A rotated 90° with flip; same connection point count.
        let mut s = contact(1);
        s.derive_variant(VariantName::A, VariantName::B, 90.0, true, (false, true))
            .unwrap();
        let b = &s.variants[&VariantName::B];
        assert_eq!(b.points.len(), s.variants[&VariantName::A].points.len());
        // Flip x, then turn 90° CCW: (0, -12) stays (0, -12) flipped, then (12, 0).
        assert_eq!(b.points[1].at, pt(12.0, 0.0));
        assert_eq!(b.points[1].direction, Direction::Right);
        assert_eq!(b.points[0].direction, Direction::Left);
        // The designation keeps its angle, the function text turns.
        assert_eq!(b.texts[0].angle, 0.0);
        assert_eq!(b.texts[1].angle, 90.0);
        assert!(s.validate().is_ok());
        assert_eq!(
            s.derive_variant(VariantName::A, VariantName::B, 0.0, false, (false, false)),
            Err(SymbolError::VariantExists(VariantName::B))
        );
        assert!(matches!(
            s.derive_variant(VariantName::A, VariantName::C, 45.0, false, (false, false)),
            Err(SymbolError::Angle(_))
        ));
    }

    #[test]
    fn variants_need_the_symbols_points_and_a_fitting_function() {
        let mut s = contact(1);
        s.variants.get_mut(&VariantName::A).unwrap().points.pop();
        assert!(matches!(s.validate(), Err(SymbolError::PointCount { .. })));
        let mut s = contact(1);
        s.function = Some("nonsense".into());
        assert!(matches!(s.validate(), Err(SymbolError::UnknownFunction(_))));
        let mut s = contact(1);
        s.point_descriptions.push(String::new());
        for v in s.variants.values_mut() {
            v.points.push(v.points[0]);
        }
        assert!(matches!(
            s.validate(),
            Err(SymbolError::FunctionTooSmall { .. })
        ));
    }

    #[test]
    fn symbol_files_round_trip() {
        let mut s = contact(7);
        s.derive_variant(VariantName::A, VariantName::C, 180.0, false, (false, false))
            .unwrap();
        s.default_variant = Some(VariantName::C);
        let text = s.to_toml();
        assert_eq!(Symbol::from_toml(&text).unwrap(), s);
        assert!(text.contains("number = 7"));
    }

    #[test]
    fn default_variant_and_listed_name() {
        let mut s = contact(1);
        assert_eq!(s.default_variant(Some(VariantName::B)), VariantName::A);
        s.derive_variant(VariantName::A, VariantName::B, 90.0, false, (false, false))
            .unwrap();
        assert_eq!(s.default_variant(Some(VariantName::B)), VariantName::B);
        s.default_variant = Some(VariantName::A);
        assert_eq!(s.default_variant(Some(VariantName::B)), VariantName::A);
        // MD-013 acceptance: prefix I shows the contact symbol as I:SL.
        assert_eq!(SymbolLibrary::listed_name("I", &s), "I:SL");
        assert_eq!(SymbolLibrary::suggested_prefix("IEC_Symbol"), "I");
        assert_eq!(
            VariantName::parse("contact_image"),
            Some(VariantName::ContactImage)
        );
        assert_eq!(VariantName::parse("B"), Some(VariantName::B));
    }
}
