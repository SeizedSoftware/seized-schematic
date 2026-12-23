//! The topology libraries (CAB-043, ADR-0265): for each page scale a library with a symbol
//! per category of function definitions. Pages hold real millimetres, so on a page of 1:50 a
//! symbol has to be 50 times as large as on one of 1:1 to be read on paper.
//!
//! A symbol is a frame around the category's schematic symbol without its connection
//! points: its insertion point is its topology connection point, where paths end. It has
//! variant A only: a frame needs no turning, and projects copy whole libraries.

use seized_geom::{Point, Rect, Shape, Transform};

use super::catalogue;
use super::{ALIGN_MIDDLE_CENTRE, DT_KEY, l, label, poly, pt, rect};
use crate::function_definitions::{Definition, ReportRole, library as definitions};
use crate::symbol::{Label, Placeholder, Symbol, SymbolLibrary, Variant, VariantName};

/// The page scales (1:n) libraries are delivered for.
pub const SCALES: [u32; 4] = [1, 20, 50, 100];

/// The symbol for functions of categories without one of their own.
pub const GENERAL: u32 = 1;

/// Its definition: the unspecific function of electrical engineering.
pub const GENERAL_DEFINITION: &str = "electrical_engineering/special_function_in_electrical_engineering/other/others_variable/others_variable";

/// Half the side of a symbol's frame on paper (mm), and of the space for its drawing.
const FRAME: f64 = 5.0;
const INSIDE: f64 = 3.8;

pub fn name(scale: u32) -> String {
    format!("Topology_{scale}")
}

/// The first three parts of a definition's key: discipline, area and category.
pub fn category(key: &str) -> &str {
    key.match_indices('/')
        .nth(2)
        .map_or(key, |(k, _)| &key[..k])
}

/// `shapes` and `labels` moved and shrunk into the frame, about its middle.
fn framed(shapes: &[Shape], labels: &[Label]) -> (Vec<Shape>, Vec<Label>) {
    let corners = shapes.iter().flat_map(|s| {
        let b = s.bounds();
        [b.min, b.max]
    });
    let Some(b) = Rect::around(corners.collect::<Vec<_>>()) else {
        return (Vec::new(), Vec::new());
    };
    let middle = Point::new((b.min.x + b.max.x) / 2.0, (b.min.y + b.max.y) / 2.0);
    let half = ((b.max.x - b.min.x).max(b.max.y - b.min.y) / 2.0).max(1e-6);
    let k = INSIDE / half;
    let t = Transform::translate(Point::new(-middle.x, -middle.y))
        .then(Transform::scale(k, Point::ORIGIN));
    (
        shapes.iter().map(|s| s.transform(&t)).collect(),
        labels
            .iter()
            .map(|x| Label {
                at: t.apply(x.at),
                size: x.size * k,
                ..x.clone()
            })
            .collect(),
    )
}

/// A symbol for topology pages of 1:`scale`, from its drawing on paper.
pub(crate) fn symbol(
    number: u32,
    name: &str,
    description: &str,
    function: &str,
    (shapes, labels): (Vec<Shape>, Vec<Label>),
    scale: u32,
) -> Symbol {
    let k = f64::from(scale);
    let t = Transform::scale(k, Point::ORIGIN);
    let a = Variant {
        shapes: shapes.iter().map(|s| s.transform(&t)).collect(),
        labels: labels
            .into_iter()
            .map(|x| Label {
                at: t.apply(x.at),
                size: x.size * k,
                ..x
            })
            .collect(),
        points: Vec::new(),
        texts: vec![Placeholder {
            rotated: None,
            property: DT_KEY.into(),
            slot: 0,
            at: t.apply(pt(0.0, FRAME + 2.5)),
            align: ALIGN_MIDDLE_CENTRE,
            angle: 0.0,
        }],
        contact_image: None,
    };
    Symbol {
        number,
        name: name.into(),
        description: description.into(),
        function: Some(function.into()),
        point_descriptions: Vec::new(),
        default_variant: None,
        prevent_placement: false,
        logic: Vec::new(),
        arrangements: Vec::new(),
        default_arrangements: Default::default(),
        block_formats: Vec::new(),
        connection: None,
        pct_type: None,
        topology: Some(k),
        variants: [(VariantName::A, a)].into_iter().collect(),
    }
}

/// The symbol of a partial routing path (CAB-047): an arrow on its routing point.
pub(crate) fn partial_path(up: bool, scale: u32) -> Symbol {
    let y = if up { 1.0 } else { -1.0 };
    symbol(
        crate::connection_symbol::partial_path(up),
        if up { "PU" } else { "PD" },
        if up {
            "Partial routing path, upwards"
        } else {
            "Partial routing path, downwards"
        },
        crate::routing::PARTIAL_PATH,
        (
            vec![
                l(0.0, 0.0, 0.0, 4.5 * y),
                poly(&[(-1.2, 2.7 * y), (0.0, 4.5 * y), (1.2, 2.7 * y)], false),
            ],
            Vec::new(),
        ),
        scale,
    )
}

/// The definition the category's drawing is taken from, and the unspecific one a symbol
/// placed from the insert center gives its function (CAB-044), assigned to a device later.
fn definitions_of(category_key: &str) -> (&'static Definition, &'static Definition) {
    let of: Vec<&Definition> = definitions()
        .definitions
        .iter()
        .filter(|d| {
            category(&d.key) == category_key && !d.deprecated && d.report != ReportRole::Graphic
        })
        .collect();
    let drawn = of
        .iter()
        .find(|d| catalogue::shapes(d).is_some())
        .or(of.first())
        .expect("a numbered category has definitions");
    let open = of.iter().find(|d| d.point_count().is_none());
    (drawn, open.unwrap_or(drawn))
}

/// The library for topology pages of 1:`scale`.
pub fn library(scale: u32) -> SymbolLibrary {
    let mut lib = SymbolLibrary::new(
        &name(scale),
        &format!("Topology symbols for pages of scale 1:{scale}: own drawings"),
    );
    lib.info.grid_mm = f64::from(scale);
    let frame = rect(-FRAME, -FRAME, 2.0 * FRAME, 2.0 * FRAME);
    let mut symbols = vec![
        symbol(
            GENERAL,
            "F",
            "Function, general",
            GENERAL_DEFINITION,
            (
                vec![
                    frame.clone(),
                    poly(&[(-2.0, 0.0), (0.0, 2.0), (2.0, 0.0), (0.0, -2.0)], true),
                ],
                Vec::new(),
            ),
            scale,
        ),
        partial_path(true, scale),
        partial_path(false, scale),
    ];
    for (key, number) in catalogue::topology_numbers() {
        let (drawn, open) = definitions_of(key);
        let (letters, (mut shapes, labels)) = match catalogue::shapes(drawn) {
            Some((letters, shapes, labels)) => (letters, framed(&shapes, &labels)),
            // The boxes have no symbol in a schematic, they are drawn around others.
            None if drawn.report == ReportRole::PlcBox => {
                ("K", (Vec::new(), vec![label("PLC", 0.0, 0.0, 3.0)]))
            }
            None => ("U", (vec![rect(-3.0, -2.0, 6.0, 4.0)], Vec::new())),
        };
        shapes.insert(0, frame.clone());
        symbols.push(symbol(
            *number,
            letters,
            &drawn.path[2],
            &open.key,
            (shapes, labels),
            scale,
        ));
    }
    for s in symbols {
        lib.insert(s).expect("the topology symbols are valid");
    }
    lib
}
