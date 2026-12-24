//! The format of graphical elements (T2.13; spec GED-054, PRPC-041): colour, line
//! thickness, line type and pattern length, line ends, projection, visibility and fill. Each
//! is a property of the element; absent means the default.

use crate::object::Object;
use crate::value::Value;

pub const COLOR_KEY: &str = "color";
pub const LINE_TYPE_KEY: &str = "line_type";
pub const PATTERN_LENGTH_KEY: &str = "pattern_length";
pub const LINE_END_KEY: &str = "line_end_style";
pub const PROJECTION_KEY: &str = "line_projection";
/// Shown in the editor only, whatever its layer says: what a print frame is drawn by (HDOC-047).
pub const NOT_PRINTED_KEY: &str = "not_printed";
/// Visibility of an element: from its layer, invisible or visible (PDAT-014).
pub const VISIBILITY_KEY: &str = "visibility";
pub const FILL_KEY: &str = "fill_style";
pub const FILL_OWN_COLOR_KEY: &str = "fill_own_color";
pub const FILL_COLOR_KEY: &str = "fill_color";
pub const FILL_PATTERN_KEY: &str = "fill_pattern";
pub const FILL_SCALE_KEY: &str = "fill_pattern_scale";
pub const FILL_ANGLE_KEY: &str = "fill_pattern_angle";

/// Every format property, line thickness and layer included: what "Copy format" takes
/// (GED-032).
pub const KEYS: [&str; 14] = [
    crate::layers::LAYER_KEY,
    COLOR_KEY,
    crate::graphics::LINE_THICKNESS_KEY,
    LINE_TYPE_KEY,
    PATTERN_LENGTH_KEY,
    LINE_END_KEY,
    PROJECTION_KEY,
    VISIBILITY_KEY,
    FILL_KEY,
    FILL_OWN_COLOR_KEY,
    FILL_COLOR_KEY,
    FILL_PATTERN_KEY,
    FILL_SCALE_KEY,
    FILL_ANGLE_KEY,
];

/// The element types formats are copied between (GED-032: only an element of the same type
/// takes a copied format): lines, polylines and polygons, rectangles, circles with arcs and
/// sectors, ellipses, splines, points.
pub fn format_type(shape: &seized_geom::Shape) -> &'static str {
    use seized_geom::Shape::*;
    match shape {
        Line { .. } => "line",
        Polyline { .. } => "polyline",
        Rectangle { .. } => "rectangle",
        Circle { .. } | Arc(_) | Sector(_) => "curve",
        Ellipse { .. } | EllipticArc(_) => "ellipse",
        Spline { .. } => "spline",
        Point { .. } => "point",
        Dimension(_) => "dimension",
    }
}

/// A property's number, whether stored as a coordinate, decimal or integer: lengths are
/// coordinates, percentages and angles decimals.
pub fn number(o: &Object, key: &str) -> Option<f64> {
    match o.get(key) {
        Some(Value::Coord(v) | Value::Dec(v)) => Some(*v),
        Some(Value::Int(v)) => Some(*v as f64),
        _ => None,
    }
}

/// Integer-coded choices of a format property, for property dialogs.
pub trait Choice: Copy + Sized + 'static {
    const ALL: &'static [Self];
    fn code(self) -> i64;
    fn name(self) -> &'static str;
    fn from_code(code: i64) -> Self {
        Self::ALL
            .iter()
            .copied()
            .find(|c| c.code() == code)
            .unwrap_or(Self::ALL[0])
    }
    /// (code, English name) pairs.
    fn choices() -> Vec<(i64, String)> {
        Self::ALL
            .iter()
            .map(|c| (c.code(), c.name().to_string()))
            .collect()
    }
}

macro_rules! choice_enum {
    ($(#[$m:meta])* $name:ident { $($(#[$vm:meta])* $v:ident = $code:literal => $label:literal,)+ }) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
        pub enum $name {
            #[default]
            $($(#[$vm])* $v,)+
        }
        impl $crate::format::Choice for $name {
            const ALL: &'static [Self] = &[$($name::$v,)+];
            fn code(self) -> i64 {
                match self { $($name::$v => $code,)+ }
            }
            fn name(self) -> &'static str {
                match self { $($name::$v => $label,)+ }
            }
        }
    };
}
pub(crate) use choice_enum;

choice_enum!(
    /// How a line is dashed.
    LineType {
        Solid = 0 => "Solid",
        Dashed = 1 => "Dashed",
        Dotted = 2 => "Dotted",
        DashDot = 3 => "Dash dot",
        DashDotDot = 4 => "Dash dot dot",
        LongDash = 5 => "Long dash",
    }
);

impl LineType {
    /// Drawn and skipped lengths as parts of the pattern length, starting drawn.
    pub fn pattern(self) -> &'static [f64] {
        match self {
            LineType::Solid => &[],
            LineType::Dashed => &[0.6, 0.4],
            LineType::Dotted => &[0.1, 0.4],
            LineType::DashDot => &[0.5, 0.2, 0.1, 0.2],
            LineType::DashDotDot => &[0.4, 0.15, 0.075, 0.15, 0.075, 0.15],
            LineType::LongDash => &[0.85, 0.15],
        }
    }
}

choice_enum!(
    /// What the ends of an open element show.
    LineEnd {
        None = 0 => "None",
        ArrowEnd = 1 => "Arrow at the end",
        ArrowStart = 2 => "Arrow at the start",
        ArrowBoth = 3 => "Arrows at both ends",
        DotEnd = 4 => "Dot at the end",
        DotBoth = 5 => "Dots at both ends",
    }
);

impl LineEnd {
    /// (start, end): what each end shows.
    pub fn ends(self) -> (EndMark, EndMark) {
        use EndMark::*;
        match self {
            LineEnd::None => (Plain, Plain),
            LineEnd::ArrowEnd => (Plain, Arrow),
            LineEnd::ArrowStart => (Arrow, Plain),
            LineEnd::ArrowBoth => (Arrow, Arrow),
            LineEnd::DotEnd => (Plain, Dot),
            LineEnd::DotBoth => (Dot, Dot),
        }
    }
}

/// One end of a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndMark {
    Plain,
    Arrow,
    Dot,
}

choice_enum!(
    /// Whether an element is shown: as its layer says, or always hidden or shown; the
    /// element's own value wins (PDAT-014).
    Visibility {
        FromLayer = 0 => "From layer",
        Invisible = 1 => "Invisible",
        Visible = 2 => "Visible",
    }
);

choice_enum!(
    /// How a closed element is filled (GED-054).
    Fill {
        None = 0 => "No fill",
        Solid = 1 => "Single colour",
        Pattern = 2 => "Fill pattern",
        SolidPattern = 3 => "Single colour with pattern",
    }
);

/// The fills element `o` on `doc`'s pages may be given (PRE-053): fill patterns only for
/// graphical elements on P&I pages and in the 2D windows of library parts (HPRT-039);
/// elsewhere, and for boxes and comments, no fill or a single colour. A pattern the element already has (pasted from a P&I page) stays shown,
/// but can only be removed.
pub fn fill_choices(doc: &crate::object::Document, o: &crate::object::Object) -> Vec<Fill> {
    let patterned = o
        .parent
        .and_then(|p| doc.get(p))
        .is_some_and(|p| match p.class.as_str() {
            crate::props::class::PAGE => {
                crate::page::PageRef(p).page_type() == crate::page::PageType::ProcessInstrumentation
            }
            c => c == crate::harness_window2d::WINDOW_CLASS,
        });
    let graphic = o.class == crate::props::class::GRAPHICAL_ELEMENT;
    if patterned && graphic {
        return Fill::ALL.to_vec();
    }
    let current = Fill::from_code(o.get(FILL_KEY).and_then(Value::as_int).unwrap_or(0));
    if current.pattern() {
        return vec![current, Fill::None];
    }
    vec![Fill::None, Fill::Solid]
}

impl Fill {
    pub fn solid(self) -> bool {
        matches!(self, Fill::Solid | Fill::SolidPattern)
    }

    pub fn pattern(self) -> bool {
        matches!(self, Fill::Pattern | Fill::SolidPattern)
    }
}

/// A fill pattern: hatch line families.
#[derive(Debug, PartialEq)]
pub struct Pattern {
    pub key: &'static str,
    pub name: &'static str,
    /// (angle in degrees, spacing in mm at 100 %) per family of lines.
    pub lines: &'static [(f64, f64)],
}

/// The predefined fill patterns, picked by name (GED-054).
pub const PATTERNS: &[Pattern] = &[
    Pattern {
        key: "hatch",
        name: "Hatched",
        lines: &[(45.0, 2.0)],
    },
    Pattern {
        key: "hatch_back",
        name: "Hatched backwards",
        lines: &[(135.0, 2.0)],
    },
    Pattern {
        key: "cross_hatch",
        name: "Cross-hatched",
        lines: &[(45.0, 2.0), (135.0, 2.0)],
    },
    Pattern {
        key: "horizontal",
        name: "Horizontal lines",
        lines: &[(0.0, 2.0)],
    },
    Pattern {
        key: "vertical",
        name: "Vertical lines",
        lines: &[(90.0, 2.0)],
    },
    Pattern {
        key: "grid",
        name: "Grid",
        lines: &[(0.0, 2.0), (90.0, 2.0)],
    },
];

pub fn pattern(key: &str) -> &'static Pattern {
    PATTERNS
        .iter()
        .find(|p| p.key == key)
        .unwrap_or(&PATTERNS[0])
}

/// An element's format with defaults filled in.
#[derive(Debug, Clone, PartialEq)]
pub struct Format {
    pub color: u8,
    /// mm; 0 is the thinnest line.
    pub thickness: f64,
    pub line_type: LineType,
    /// mm of one pattern repeat.
    pub pattern_length: f64,
    pub line_end: LineEnd,
    /// Lines run on past their ends by 12 times their thickness (DIN).
    pub projection: bool,
    /// Hidden: by its own visibility, else by its layer (PDAT-014).
    pub invisible: bool,
    /// On a background layer: drawn behind everything (GED-027).
    pub background: bool,
    /// Printed and exported (its layer's switch, PDAT-016), unless it is shown only.
    pub print: bool,
    pub fill: Fill,
    /// The fill's colour: the line's, unless it has its own.
    pub fill_color: u8,
    pub fill_pattern: &'static Pattern,
    /// Percent.
    pub fill_scale: f64,
    /// Degrees, counter-clockwise.
    pub fill_angle: f64,
}

impl Default for Format {
    fn default() -> Self {
        let layers = crate::layers::Layers::of(&crate::object::Document::new());
        let general = layers.get(crate::layers::GRAPHICS).expect("standard layer");
        Format::of(
            &Object::new(crate::props::class::GRAPHICAL_ELEMENT),
            general,
        )
    }
}

/// Default pattern length (mm).
pub const DEFAULT_PATTERN_LENGTH: f64 = 5.0;

impl Format {
    /// The format of element `o` on `layer`: each value the element has, else the layer's
    /// (ADR-0008), else the default.
    pub fn of(o: &Object, layer: &crate::layers::Layer) -> Format {
        let int = |k| o.get(k).and_then(Value::as_int);
        let num = |k| number(o, k);
        let flag = |k| matches!(o.get(k), Some(Value::Bool(true)));
        let color = int(COLOR_KEY).map_or(layer.color, clamp_color);
        let own_fill = flag(FILL_OWN_COLOR_KEY);
        Format {
            color,
            thickness: num(crate::graphics::LINE_THICKNESS_KEY)
                .unwrap_or(layer.thickness)
                .max(0.0),
            line_type: int(LINE_TYPE_KEY).map_or(layer.line_type, LineType::from_code),
            pattern_length: num(PATTERN_LENGTH_KEY)
                .filter(|v| *v > 0.0)
                .unwrap_or(layer.pattern_length),
            line_end: LineEnd::from_code(int(LINE_END_KEY).unwrap_or(0)),
            projection: flag(PROJECTION_KEY),
            invisible: match Visibility::from_code(int(VISIBILITY_KEY).unwrap_or(0)) {
                Visibility::FromLayer => !layer.visible,
                Visibility::Invisible => true,
                Visibility::Visible => false,
            },
            background: layer.background,
            print: layer.print && !flag(NOT_PRINTED_KEY),
            fill: Fill::from_code(int(FILL_KEY).unwrap_or(0)),
            fill_color: if own_fill {
                int(FILL_COLOR_KEY).map_or(color, clamp_color)
            } else {
                color
            },
            fill_pattern: pattern(
                o.get(FILL_PATTERN_KEY)
                    .and_then(Value::as_text)
                    .unwrap_or(""),
            ),
            fill_scale: num(FILL_SCALE_KEY).filter(|v| *v > 0.0).unwrap_or(100.0),
            fill_angle: num(FILL_ANGLE_KEY).unwrap_or(0.0),
        }
    }

    /// The drawn and skipped lengths of the line type, in mm.
    pub fn dashes(&self) -> Vec<f64> {
        self.line_type
            .pattern()
            .iter()
            .map(|f| f * self.pattern_length)
            .collect()
    }

    /// How far a line runs on past each end (GED-054: 12 times the thickness).
    pub fn projection_mm(&self) -> f64 {
        if self.projection {
            12.0 * self.thickness
        } else {
            0.0
        }
    }
}

pub(crate) fn clamp_color(v: i64) -> u8 {
    v.clamp(0, 255) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::props::class;

    fn general() -> crate::layers::Layer {
        crate::layers::Layers::of(&crate::object::Document::new())
            .get(crate::layers::GRAPHICS)
            .unwrap()
            .clone()
    }

    #[test]
    fn patterns_are_chosen_only_on_pid_pages() {
        // PRE-053 acceptance: a patterned rectangle pasted onto a schematic keeps its
        // pattern, and only "no fill" can be chosen besides.
        use crate::object::Document;
        let mut doc = Document::new();
        let page = |t: crate::page::PageType| {
            let mut p = Object::new(crate::props::class::PAGE);
            p.props
                .insert_raw("page_type", 0, Value::Text(t.key().into()));
            p
        };
        let pid = page(crate::page::PageType::ProcessInstrumentation);
        let ml = page(crate::page::PageType::SchematicMultiLine);
        let (pid_id, ml_id) = (pid.id, ml.id);
        doc.insert(pid);
        doc.insert(ml);
        let mut rect = Object::new(crate::props::class::GRAPHICAL_ELEMENT);
        rect.parent = Some(pid_id);
        rect.props
            .insert_raw(FILL_KEY, 0, Value::Int(Fill::Pattern.code()));
        assert_eq!(fill_choices(&doc, &rect), Fill::ALL.to_vec());
        rect.parent = Some(ml_id);
        assert_eq!(fill_choices(&doc, &rect), [Fill::Pattern, Fill::None]);
        rect.props.remove(FILL_KEY, 0);
        assert_eq!(fill_choices(&doc, &rect), [Fill::None, Fill::Solid]);
        // A box on a P&I page: no patterns.
        let mut b = Object::new(crate::boxes::STRUCTURE_BOX_CLASS);
        b.parent = Some(pid_id);
        assert_eq!(fill_choices(&doc, &b), [Fill::None, Fill::Solid]);
    }

    #[test]
    fn formats_fall_back_to_the_layer_and_visibility_wins_over_it() {
        // ADR-0008, PDAT-014: the element's values win; absent ones come from the layer.
        let mut layer = general();
        layer.color = 6;
        layer.line_type = LineType::Dashed;
        layer.visible = false;
        layer.background = true;
        let mut o = Object::new(class::GRAPHICAL_ELEMENT);
        let f = Format::of(&o, &layer);
        assert_eq!((f.color, f.line_type), (6, LineType::Dashed));
        assert!(f.invisible && f.background, "hidden with its layer");
        o.props.insert_raw(COLOR_KEY, 0, Value::Int(2));
        o.props
            .insert_raw(VISIBILITY_KEY, 0, Value::Int(Visibility::Visible.code()));
        let f = Format::of(&o, &layer);
        assert_eq!(f.color, 2);
        assert!(!f.invisible, "its own visibility wins");
    }

    #[test]
    fn a_fill_of_its_own_colour_differs_from_the_outline() {
        // GED-054 acceptance (model): single colour fill with a different colour.
        let mut o = Object::new(class::GRAPHICAL_ELEMENT);
        assert_eq!(Format::of(&o, &general()).fill, Fill::None);
        o.props.insert_raw(COLOR_KEY, 0, Value::Int(3));
        o.props
            .insert_raw(FILL_KEY, 0, Value::Int(Fill::Solid.code()));
        assert_eq!(
            Format::of(&o, &general()).fill_color,
            3,
            "the line's colour by default"
        );
        o.props.insert_raw(FILL_OWN_COLOR_KEY, 0, Value::Bool(true));
        o.props.insert_raw(FILL_COLOR_KEY, 0, Value::Int(9));
        let f = Format::of(&o, &general());
        assert!(f.fill.solid() && !f.fill.pattern());
        assert_eq!((f.color, f.fill_color), (3, 9));
    }

    #[test]
    fn dashes_scale_with_the_pattern_length_and_projection_with_thickness() {
        let mut o = Object::new(class::GRAPHICAL_ELEMENT);
        o.props
            .insert_raw(LINE_TYPE_KEY, 0, Value::Int(LineType::Dashed.code()));
        o.props
            .insert_raw(PATTERN_LENGTH_KEY, 0, Value::Coord(10.0));
        o.props
            .insert_raw(crate::graphics::LINE_THICKNESS_KEY, 0, Value::Coord(0.5));
        o.props.insert_raw(PROJECTION_KEY, 0, Value::Bool(true));
        let f = Format::of(&o, &general());
        assert_eq!(f.dashes(), [6.0, 4.0]);
        assert_eq!(f.projection_mm(), 6.0);
        assert_eq!(
            LineType::from_code(99),
            LineType::Solid,
            "unknown codes fall back"
        );
    }
}
