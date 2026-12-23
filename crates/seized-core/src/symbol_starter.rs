//! The starter symbol library delivered with Seized Schematic (T3.2): own drawings after IEC 60617,
//! on a 4 mm grid, Y up, the insertion point at the first connection point. Variant A is
//! drawn here; B–D turn it by 90°, 180° and 270°, E–H do the same mirrored.
//!
//! The starter symbols are few, because every new project copies them. The [`catalogue`]
//! beside them has a symbol for every function definition (ADR-0232).

pub mod catalogue;
mod electrical;
mod fluid;
mod glyphs;
mod process;
pub mod topology;

use crate::symbol::{
    Direction, Label, POINT_DESIGNATION, PlacedPoint, Placeholder, Symbol, SymbolLibrary, Variant,
    VariantName,
};
use seized_geom::{ArcSpan, Point, Shape, pt};

/// The delivered library's name.
pub const NAME: &str = "IEC_Symbol";

/// The displayed device tag's property key (placed left of the symbol).
pub const DT_KEY: &str = "dt_displayed";

/// The standard a library's symbols are drawn after.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standard {
    /// IEC 60617.
    Iec,
    /// NFPA 79 ladder diagrams: contacts as bars, coils as circles, on horizontal rungs.
    Nfpa,
    /// The GOST 2.7xx series: graphics as IEC 60617, the device tag right of the symbol.
    Gost,
    /// GB/T 4728, which adopts IEC 60617.
    Gb,
}

impl Standard {
    pub const ALL: [Standard; 4] = [Standard::Iec, Standard::Nfpa, Standard::Gost, Standard::Gb];

    /// What its libraries' names begin with.
    pub fn prefix(self) -> &'static str {
        match self {
            Standard::Iec => "IEC",
            Standard::Nfpa => "NFPA",
            Standard::Gost => "GOST",
            Standard::Gb => "GB",
        }
    }

    fn basis(self) -> &'static str {
        match self {
            Standard::Iec => "Own drawings after IEC 60617",
            Standard::Nfpa => "Own drawings for ladder diagrams after NFPA 79",
            Standard::Gost => "Own drawings after GOST 2.7xx",
            Standard::Gb => "Own drawings after GB/T 4728",
        }
    }
}

const ALIGN_MIDDLE_LEFT: i64 = 2;
const ALIGN_MIDDLE_CENTRE: i64 = 6;
const ALIGN_MIDDLE_RIGHT: i64 = 10;

fn l(x1: f64, y1: f64, x2: f64, y2: f64) -> Shape {
    Shape::Line {
        a: pt(x1, y1),
        b: pt(x2, y2),
    }
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Shape {
    Shape::Rectangle {
        corner: pt(x, y),
        width: w,
        height: h,
        angle: 0.0,
    }
}

fn circle(x: f64, y: f64, r: f64) -> Shape {
    Shape::Circle {
        center: pt(x, y),
        radius: r,
    }
}

fn arc(x: f64, y: f64, r: f64, start: f64, sweep: f64) -> Shape {
    Shape::Arc(ArcSpan {
        center: pt(x, y),
        radius: r,
        start,
        sweep,
    })
}

fn poly(points: &[(f64, f64)], closed: bool) -> Shape {
    Shape::Polyline {
        points: points.iter().map(|(x, y)| pt(*x, *y)).collect(),
        closed,
        bulges: vec![],
    }
}

fn label(text: &str, x: f64, y: f64, size: f64) -> Label {
    Label {
        text: text.into(),
        at: pt(x, y),
        size,
        align: ALIGN_MIDDLE_CENTRE,
    }
}

fn at(x: f64, y: f64, direction: Direction) -> PlacedPoint {
    PlacedPoint {
        at: pt(x, y),
        direction,
    }
}

fn up(x: f64, y: f64) -> PlacedPoint {
    at(x, y, Direction::Up)
}

fn down(x: f64, y: f64) -> PlacedPoint {
    at(x, y, Direction::Down)
}

fn left(x: f64, y: f64) -> PlacedPoint {
    at(x, y, Direction::Left)
}

fn right(x: f64, y: f64) -> PlacedPoint {
    at(x, y, Direction::Right)
}

/// Two leads of a vertical two-point symbol of length `len`, stopping at `top` and
/// `bottom`.
fn leads(top: f64, bottom: f64, len: f64) -> Vec<Shape> {
    vec![l(0.0, 0.0, 0.0, top), l(0.0, bottom, 0.0, -len)]
}

/// The leads and blade of a NO contact at `x`.
fn no_blade(x: f64) -> Vec<Shape> {
    vec![
        l(x, 0.0, x, -2.0),
        l(x, -6.0, x, -8.0),
        l(x, -6.0, x - 2.0, -2.5),
    ]
}

/// The leads, stop and blade of a NC contact.
fn nc_blade() -> Vec<Shape> {
    vec![
        l(0.0, 0.0, 0.0, -2.0),
        l(0.0, -2.0, 2.0, -2.0),
        l(0.0, -6.0, 0.0, -8.0),
        l(0.0, -6.0, 2.4, -1.6),
    ]
}

/// One drawing: shapes, points (in designation order) and labels, with the x positions
/// of the device tag (right-aligned) and function text (left-aligned).
#[derive(Debug, Clone)]
struct Drawing {
    shapes: Vec<Shape>,
    points: Vec<PlacedPoint>,
    labels: Vec<Label>,
    dt_x: f64,
    text_x: f64,
    /// The height of both texts; none: the middle between the points.
    text_y: Option<f64>,
    /// The point designations beside the conductors, not the leads of the symbol.
    designations_outside: bool,
}

impl Drawing {
    fn new(shapes: Vec<Shape>, points: Vec<PlacedPoint>) -> Drawing {
        Drawing {
            shapes,
            points,
            labels: vec![],
            dt_x: -4.0,
            text_x: 4.0,
            text_y: None,
            designations_outside: false,
        }
    }

    fn two(shapes: Vec<Shape>) -> Drawing {
        Drawing::new(shapes, vec![up(0.0, 0.0), down(0.0, -8.0)])
    }

    fn labels(mut self, labels: Vec<Label>) -> Drawing {
        self.labels = labels;
        self
    }

    fn texts_at(mut self, dt_x: f64, text_x: f64) -> Drawing {
        self.dt_x = dt_x;
        self.text_x = text_x;
        self
    }

    fn variant(self) -> Variant {
        let (top, bottom) = self
            .points
            .iter()
            .fold((0.0f64, 0.0f64), |(t, b), p| (t.max(p.at.y), b.min(p.at.y)));
        let middle = self.text_y.unwrap_or((top + bottom) / 2.0);
        let mut texts = vec![Placeholder {
            rotated: None,
            property: DT_KEY.into(),
            slot: 0,
            at: pt(self.dt_x, middle),
            align: ALIGN_MIDDLE_RIGHT,
            angle: 0.0,
        }];
        for (k, p) in self.points.iter().enumerate() {
            let dy = match (p.direction, self.designations_outside) {
                (Direction::Up, false) | (Direction::Down, true) => -1.5,
                _ => 1.5,
            };
            texts.push(Placeholder {
                // MD-020: turned by 90°, reading along the conductor just left of it.
                rotated: Some(crate::symbol::Rotated {
                    at: Point::new(p.at.x - 0.5, p.at.y + dy),
                    align: crate::format::Choice::code(crate::text::Alignment::LowerCentre),
                    angle: 90.0,
                }),
                property: POINT_DESIGNATION.into(),
                slot: k as u16 + 1,
                at: Point::new(p.at.x - 0.5, p.at.y + dy),
                align: ALIGN_MIDDLE_RIGHT,
                angle: 0.0,
            });
        }
        // EDT-003: the cross-reference below the DT.
        texts.push(Placeholder {
            rotated: None,
            property: crate::xref::KEY.into(),
            slot: 0,
            at: pt(self.dt_x, middle - 2.0),
            align: crate::format::Choice::code(crate::text::Alignment::UpperRight),
            angle: 0.0,
        });
        texts.push(Placeholder {
            rotated: None,
            property: crate::function::FUNCTION_TEXT_KEY.into(),
            slot: 0,
            at: pt(self.text_x, middle),
            align: ALIGN_MIDDLE_LEFT,
            angle: 0.0,
        });
        Variant {
            contact_image: None,
            shapes: self.shapes,
            labels: self.labels,
            points: self.points,
            texts,
        }
    }
}

const EE: &str = "electrical_engineering/";

/// A terminal's variant shows its designation below its DT (TRM-003), turned along the
/// conductor where rotated designations show (GED-048).
fn terminal_designation(function: &str, mut v: Variant) -> Variant {
    let terminal = crate::function_definitions::library()
        .get(function)
        .is_some_and(|d| d.report == crate::function_definitions::ReportRole::Terminal);
    if !terminal {
        return v;
    }
    // A terminal is read by its designation; its two connection points (1 and 2, the
    // internal and the external side) are the same on every terminal and are not printed:
    // on a strip drawn pole by pole they ran into the neighbours' designations.
    v.texts.retain(|t| t.property != POINT_DESIGNATION);
    let dt = v.texts.first().map_or(pt(-2.0, -4.0), |p| p.at);
    let at = pt(dt.x, dt.y - 3.0);
    v.texts.push(Placeholder {
        rotated: Some(crate::symbol::Rotated {
            at: pt(dt.x + 1.0, dt.y),
            align: crate::format::Choice::code(crate::text::Alignment::LowerCentre),
            angle: 90.0,
        }),
        property: crate::terminal::DESIGNATION_KEY.into(),
        slot: 0,
        at,
        align: ALIGN_MIDDLE_RIGHT,
        angle: 0.0,
    });
    v
}

/// The device tag right of the symbol, over its function text (the GOST convention, GED-048).
fn tag_right(mut v: Variant) -> Variant {
    let Some(x) = v
        .texts
        .iter()
        .find(|t| t.property == crate::function::FUNCTION_TEXT_KEY)
        .map(|t| t.at.x)
    else {
        return v;
    };
    for t in v.texts.iter_mut().filter(|t| t.property == DT_KEY) {
        t.at = pt(x, t.at.y + 3.0);
        t.align = ALIGN_MIDDLE_LEFT;
    }
    v
}

/// Variant A of a symbol of definition `function` from its drawing.
fn finished(function: &str, d: Drawing, std: Standard) -> Variant {
    let v = terminal_designation(function, d.variant());
    if std == Standard::Gost {
        tag_right(v)
    } else {
        v
    }
}

/// A symbol drawing definition `function` (a full key), its variants B to H derived.
fn built(
    number: u32,
    name: &str,
    description: &str,
    function: &str,
    d: Drawing,
    std: Standard,
) -> Symbol {
    from_variant(
        number,
        name,
        description,
        function,
        finished(function, d, std),
    )
}

fn from_variant(number: u32, name: &str, description: &str, function: &str, a: Variant) -> Symbol {
    use VariantName::*;
    let mut s = Symbol {
        number,
        name: name.into(),
        description: description.into(),
        function: Some(function.into()),
        point_descriptions: vec![String::new(); a.points.len()],
        default_variant: None,
        prevent_placement: false,
        logic: Vec::new(),
        arrangements: Vec::new(),
        default_arrangements: Default::default(),
        block_formats: Vec::new(),
        connection: None,
        pct_type: None,
        topology: None,
        variants: [(A, a)].into_iter().collect(),
    };
    for (target, angle, flip) in [
        (B, 90.0, false),
        (C, 180.0, false),
        (D, 270.0, false),
        (E, 0.0, true),
        (F, 90.0, true),
        (G, 180.0, true),
        (H, 270.0, true),
    ] {
        s.derive_variant(A, target, angle, flip, (false, false))
            .expect("a new variant of a valid symbol");
    }
    s
}

/// A starter symbol; `function` is the definition's key below electrical engineering.
fn symbol(number: u32, name: &str, description: &str, function: &str, d: Drawing) -> Symbol {
    built(
        number,
        name,
        description,
        &format!("{EE}{function}"),
        d,
        Standard::Iec,
    )
}

/// The drawing of a PLC connection point: a box with its kind; the designation stands at
/// the conductor, outside the box.
fn plc_box(kind: &str) -> Drawing {
    let mut d = Drawing::new(vec![rect(-3.0, -4.0, 6.0, 4.0)], vec![up(0.0, 0.0)])
        .labels(vec![label(kind, 0.0, -2.0, 2.0)]);
    d.designations_outside = true;
    d
}

/// The drawings of the three-pole switching devices: blades at x = 0, 4, 8 and a
/// mechanical link.
fn three_poles(extra: Vec<Shape>) -> Drawing {
    let mut shapes: Vec<Shape> = [0.0, 4.0, 8.0].into_iter().flat_map(no_blade).collect();
    shapes.push(l(-1.0, -4.25, 7.0, -4.25));
    shapes.extend(extra);
    Drawing::new(
        shapes,
        vec![
            up(0.0, 0.0),
            down(0.0, -8.0),
            up(4.0, 0.0),
            down(4.0, -8.0),
            up(8.0, 0.0),
            down(8.0, -8.0),
        ],
    )
    .texts_at(-4.0, 10.0)
}

/// A cross on a fixed contact at `x` (circuit breaker function).
fn breaker_cross(x: f64) -> Vec<Shape> {
    vec![
        l(x - 0.7, -1.3, x + 0.7, -2.7),
        l(x - 0.7, -2.7, x + 0.7, -1.3),
    ]
}

/// The pushbutton actuator on the left of a blade.
fn pushbutton(at_x: f64) -> Vec<Shape> {
    vec![
        l(at_x, -4.2, -5.0, -4.2),
        poly(
            &[(-6.0, -3.0), (-5.0, -3.0), (-5.0, -5.4), (-6.0, -5.4)],
            false,
        ),
    ]
}

/// The delivered starter library.
pub fn library() -> SymbolLibrary {
    let mut lib = SymbolLibrary::new(
        NAME,
        "Starter library: own drawings after IEC 60617, variants A–H",
    );
    let coil = || {
        let mut v = leads(-2.0, -6.0, 8.0);
        v.push(rect(-3.0, -6.0, 6.0, 4.0));
        v
    };
    let coils = "coils_contacts_and_protective_circuits/";
    let sensors = "sensor_switch_and_pushbutton/";
    let protection = "protection_device/";
    let consumers = "power_consumers_motor_heater_light/";
    let signals = "signal_device_optical_and_acoustic/";
    let terminals = "terminals_and_plugs/";
    let electronics = "electronics_and_logic_item/";
    let mut add = |s: Symbol| lib.insert(s).expect("starter symbols are valid");

    add(symbol(
        1,
        "K",
        "Coil",
        &format!("{coils}coil/coil_2_connection_points/coil_general"),
        Drawing::two(coil()),
    ));
    add(symbol(
        2,
        "K",
        "Coil with pick-up delay",
        &format!("{coils}coil/coil_2_connection_points/coil_with_pick_up_delay"),
        Drawing::two({
            let mut v = coil();
            v.extend([rect(-6.0, -6.0, 3.0, 4.0), l(-6.0, -6.0, -3.0, -2.0)]);
            v
        })
        .texts_at(-7.0, 4.0),
    ));
    add(symbol(
        3,
        "K",
        "Coil with drop-out delay",
        &format!("{coils}coil/coil_2_connection_points/coil_with_drop_out_delay"),
        Drawing::two({
            let mut v = coil();
            v.extend([rect(-6.0, -6.0, 3.0, 4.0), l(-6.0, -2.0, -3.0, -6.0)]);
            v
        })
        .texts_at(-7.0, 4.0),
    ));
    add(symbol(
        4,
        "SL",
        "NO contact",
        &format!("{coils}no_contact/no_contact_2_connection_points/no_contact_general"),
        Drawing::two(no_blade(0.0)),
    ));
    add(symbol(
        5,
        "OE",
        "NC contact",
        &format!("{coils}nc_contact/nc_contact_2_connection_points/nc_contact_general"),
        Drawing::two(nc_blade()),
    ));
    add(symbol(
        6,
        "W",
        "Change-over contact",
        &format!(
            "{coils}change_over_contact/change_over_contact_3_connection_points/change_over_contact_general"
        ),
        // Points 1 (common), 2 (NC), 3 (NO): designations 11, 12, 14.
        Drawing::new(
            vec![
                l(0.0, -8.0, 0.0, -6.0),
                l(0.0, 0.0, 0.0, -2.0),
                l(4.0, 0.0, 4.0, -2.0),
                l(4.0, -2.0, 2.0, -2.0),
                l(0.0, -6.0, 2.5, -2.0),
            ],
            vec![down(0.0, -8.0), up(4.0, 0.0), up(0.0, 0.0)],
        )
        .texts_at(-4.0, 6.0),
    ));
    add(symbol(
        7,
        "SL",
        "Power NO contact",
        &format!("{coils}no_contact/no_contact_2_connection_points/power_no_contact"),
        Drawing::two({
            let mut v = no_blade(0.0);
            v.push(arc(0.0, -2.8, 0.8, 0.0, 180.0));
            v
        }),
    ));
    add(symbol(
        8,
        "S",
        "Pushbutton, NO contact",
        &format!(
            "{sensors}switch_pushbutton/switch_pushbutton_no_contact_2_connection_points/pushbutton_no_contact"
        ),
        Drawing::two({
            let mut v = no_blade(0.0);
            v.extend(pushbutton(-1.0));
            v
        })
        .texts_at(-7.0, 4.0),
    ));
    add(symbol(
        9,
        "S",
        "Pushbutton, NC contact",
        &format!(
            "{sensors}switch_pushbutton/switch_pushbutton_nc_contact_2_connection_points/pushbutton_nc_contact"
        ),
        Drawing::two({
            let mut v = nc_blade();
            v.extend(pushbutton(1.1));
            v
        })
        .texts_at(-7.0, 4.0),
    ));
    add(symbol(
        10,
        "S",
        "Switch, NO contact",
        &format!(
            "{sensors}switch_pushbutton/switch_pushbutton_no_contact_2_connection_points/switch_no_contact"
        ),
        Drawing::two({
            let mut v = no_blade(0.0);
            v.extend([l(-1.0, -4.2, -5.0, -4.2), l(-5.0, -3.0, -5.0, -5.4)]);
            v
        })
        .texts_at(-7.0, 4.0),
    ));
    add(symbol(
        11,
        "B",
        "Limit switch, NO contact",
        &format!(
            "{sensors}limit_switch_mechanical/limit_switch_no_contact_2_connection_points/limit_switch_no_contact"
        ),
        Drawing::two({
            let mut v = no_blade(0.0);
            v.push(poly(&[(-1.0, -4.2), (-3.0, -3.2), (-3.0, -5.2)], true));
            v
        })
        .texts_at(-5.0, 4.0),
    ));
    add(symbol(
        12,
        "B",
        "Limit switch, NC contact",
        &format!(
            "{sensors}limit_switch_mechanical/limit_switch_nc_contact_2_connection_points/limit_switch_nc_contact"
        ),
        Drawing::two({
            let mut v = nc_blade();
            v.push(poly(&[(1.2, -4.0), (3.2, -3.0), (3.2, -5.0)], true));
            v
        })
        .texts_at(-4.0, 5.0),
    ));
    add(symbol(
        13,
        "B",
        "Proximity switch, NO contact",
        &format!(
            "{sensors}proximity_switch/proximity_switch_no_contact_2_connection_points/proximity_switch_no_contact"
        ),
        Drawing::two({
            let mut v = no_blade(0.0);
            v.push(poly(
                &[(-4.0, -2.6), (-5.6, -4.2), (-4.0, -5.8), (-2.4, -4.2)],
                true,
            ));
            v.push(l(-2.4, -4.2, -1.0, -4.2));
            v
        })
        .texts_at(-7.0, 4.0),
    ));
    add(symbol(
        14,
        "F",
        "Fuse",
        &format!("{protection}safety_fuse/single_safety_fuse/safety_fuse"),
        Drawing::two(vec![l(0.0, 0.0, 0.0, -8.0), rect(-1.0, -6.5, 2.0, 5.0)]),
    ));
    add(symbol(
        15,
        "Q",
        "Circuit breaker, single-pole",
        &format!("{protection}circuit_breaker/single_circuit_breaker/circuit_breaker"),
        Drawing::two({
            let mut v = no_blade(0.0);
            v.extend(breaker_cross(0.0));
            v
        }),
    ));
    add(symbol(
        16,
        "Q",
        "Circuit breaker, three-pole",
        &format!("{protection}circuit_breaker/triple_circuit_breaker/triple_circuit_breaker"),
        three_poles(
            [0.0, 4.0, 8.0]
                .into_iter()
                .flat_map(breaker_cross)
                .collect(),
        ),
    ));
    add(symbol(
        17,
        "Q",
        "Motor overload switch, three-pole",
        &format!(
            "{protection}motor_overload_switch/motor_overload_switch_6_connection_points/motor_overload_switch_three_pole"
        ),
        {
            let mut extra: Vec<Shape> = [0.0, 4.0, 8.0]
                .into_iter()
                .flat_map(breaker_cross)
                .collect();
            extra.extend([rect(-7.0, -5.5, 4.0, 2.5), l(-3.0, -4.25, -1.0, -4.25)]);
            three_poles(extra).texts_at(-8.0, 10.0)
        },
    ));
    add(symbol(
        18,
        "F",
        "Thermal overload relay, three-pole",
        &format!(
            "{protection}overload/thermal_release_6_connection_points/thermal_release_bimetal_relay"
        ),
        Drawing::new(
            [0.0, 4.0, 8.0]
                .into_iter()
                .flat_map(|x| {
                    [poly(
                        &[
                            (x, 0.0),
                            (x, -3.0),
                            (x + 1.5, -3.0),
                            (x + 1.5, -5.0),
                            (x, -5.0),
                            (x, -8.0),
                        ],
                        false,
                    )]
                })
                .chain([rect(-1.0, -6.0, 11.5, 4.0)])
                .collect(),
            vec![
                up(0.0, 0.0),
                down(0.0, -8.0),
                up(4.0, 0.0),
                down(4.0, -8.0),
                up(8.0, 0.0),
                down(8.0, -8.0),
            ],
        )
        .texts_at(-3.0, 12.0),
    ));
    add(symbol(
        19,
        "M",
        "Three-phase motor with PE",
        &format!("{consumers}motor/motor_with_pe_4_connection_points/three_phase_motor"),
        Drawing::new(
            vec![
                circle(0.0, -8.0, 4.0),
                l(0.0, 0.0, 0.0, -4.0),
                poly(&[(-4.0, 0.0), (-4.0, -2.0), (-2.4, -4.8)], false),
                poly(&[(4.0, 0.0), (4.0, -2.0), (2.4, -4.8)], false),
                poly(&[(8.0, 0.0), (8.0, -8.0), (4.0, -8.0)], false),
            ],
            vec![up(-4.0, 0.0), up(0.0, 0.0), up(4.0, 0.0), up(8.0, 0.0)],
        )
        .labels(vec![
            label("M", 0.0, -7.2, 3.0),
            label("3~", 0.0, -10.0, 2.0),
        ])
        .texts_at(-9.0, 10.0),
    ));
    add(symbol(
        20,
        "M",
        "Motor, single winding",
        &format!(
            "{consumers}motor/motor_without_pe_and_winding_2_connection_points/single_coil_motor_general"
        ),
        Drawing::new(
            vec![
                circle(0.0, -8.0, 4.0),
                l(0.0, 0.0, 0.0, -4.0),
                l(0.0, -12.0, 0.0, -16.0),
            ],
            vec![up(0.0, 0.0), down(0.0, -16.0)],
        )
        .labels(vec![label("M", 0.0, -8.0, 3.0)])
        .texts_at(-6.0, 6.0),
    ));
    add(symbol(
        21,
        "H",
        "Signal lamp",
        &format!("{signals}signal_lamp/lamp_single/lamp_single"),
        Drawing::two({
            let mut v = leads(-1.5, -6.5, 8.0);
            v.extend([
                circle(0.0, -4.0, 2.5),
                l(-1.77, -2.23, 1.77, -5.77),
                l(-1.77, -5.77, 1.77, -2.23),
            ]);
            v
        }),
    ));
    add(symbol(
        22,
        "H",
        "Horn",
        &format!(
            "{signals}signal_device_acoustic/signal_device_acoustic_single/signal_device_acoustic_single"
        ),
        Drawing::two({
            let mut v = leads(-2.5, -5.5, 8.0);
            v.push(poly(
                &[(-1.5, -2.5), (1.5, -2.5), (3.0, -5.5), (-3.0, -5.5)],
                true,
            ));
            v
        }),
    ));
    add(symbol(
        23,
        "X",
        "Terminal",
        &format!(
            "{terminals}terminal/terminals_2_connection_points/terminal_general_2_connection_points"
        ),
        Drawing::two({
            let mut v = leads(-3.0, -5.0, 8.0);
            v.push(circle(0.0, -4.0, 1.0));
            v
        }),
    ));
    add(symbol(
        24,
        "X",
        "PE terminal",
        &format!(
            "{terminals}terminal/terminals_2_connection_points/pe_terminal_2_connection_points"
        ),
        Drawing::two({
            let mut v = leads(-3.0, -5.0, 8.0);
            v.extend([
                circle(0.0, -4.0, 1.0),
                l(1.0, -4.0, 3.0, -4.0),
                l(3.0, -3.0, 3.0, -5.0),
                l(3.6, -3.4, 3.6, -4.6),
                l(4.2, -3.8, 4.2, -4.2),
            ]);
            v
        })
        .texts_at(-4.0, 6.0),
    ));
    add(symbol(
        25,
        "X",
        "Male and female pin",
        &format!("{terminals}pin/pin_2_connection_points/male_and_female_pin"),
        Drawing::two(vec![
            l(0.0, 0.0, 0.0, -1.5),
            arc(0.0, -3.0, 1.5, 0.0, 180.0),
            l(0.0, -8.0, 0.0, -3.0),
        ]),
    ));
    add(symbol(
        26,
        "R",
        "Resistor",
        &format!("{electronics}resistor/resistor_single/resistor_single"),
        Drawing::two({
            let mut v = leads(-2.0, -6.0, 8.0);
            v.push(rect(-1.0, -6.0, 2.0, 4.0));
            v
        }),
    ));
    add(symbol(
        27,
        "C",
        "Capacitor",
        &format!("{electronics}capacitor/capacitor_single/capacitor_single"),
        Drawing::two({
            let mut v = leads(-3.5, -4.5, 8.0);
            v.extend([l(-2.0, -3.5, 2.0, -3.5), l(-2.0, -4.5, 2.0, -4.5)]);
            v
        }),
    ));
    add(symbol(
        28,
        "L",
        "Inductor",
        &format!("{electronics}inductivity/inductor_single/inductor_single"),
        Drawing::two(vec![
            l(0.0, 0.0, 0.0, -2.0),
            arc(0.0, -3.0, 1.0, -90.0, 180.0),
            arc(0.0, -5.0, 1.0, -90.0, 180.0),
            arc(0.0, -7.0, 1.0, -90.0, 180.0),
        ]),
    ));
    add(symbol(
        29,
        "V",
        "Diode",
        &format!("{electronics}diode/diode_2_connection_points/diode_general_2_connection_points"),
        Drawing::two({
            let mut v = leads(-2.5, -5.0, 8.0);
            v.extend([
                poly(&[(-1.5, -2.5), (1.5, -2.5), (0.0, -5.0)], true),
                l(-1.5, -5.0, 1.5, -5.0),
            ]);
            v
        }),
    ));
    add(symbol(
        30,
        "T",
        "Transformer",
        "converter_transformer_and_rectifier/transformer/transformer_4_connection_points/transformer_4_connection_points",
        Drawing::new(
            vec![
                circle(0.0, -6.0, 3.0),
                circle(0.0, -10.0, 3.0),
                poly(&[(-4.0, 0.0), (-4.0, -6.0), (-3.0, -6.0)], false),
                poly(&[(4.0, 0.0), (4.0, -6.0), (3.0, -6.0)], false),
                poly(&[(-4.0, -16.0), (-4.0, -10.0), (-3.0, -10.0)], false),
                poly(&[(4.0, -16.0), (4.0, -10.0), (3.0, -10.0)], false),
            ],
            vec![
                up(-4.0, 0.0),
                up(4.0, 0.0),
                down(-4.0, -16.0),
                down(4.0, -16.0),
            ],
        )
        .texts_at(-6.0, 6.0),
    ));
    add(symbol(
        31,
        "G",
        "Voltage source",
        "voltage_source_and_generator/voltage_source/voltage_source_2_connection_points/voltage_source_2_connection_points",
        Drawing::new(
            vec![circle(0.0, -8.0, 4.0), l(0.0, 0.0, 0.0, -16.0)],
            vec![up(0.0, 0.0), down(0.0, -16.0)],
        )
        .texts_at(-6.0, 6.0),
    ));
    add(symbol(
        32,
        "Y",
        "Valve coil",
        "valve_brake_and_coupling/valve/valve_single/valve_single",
        Drawing::two({
            let mut v = coil();
            v.push(l(-3.0, -6.0, 3.0, -2.0));
            v
        }),
    ));
    add(symbol(
        33,
        "E",
        "Heater",
        &format!("{consumers}heater/heater_2_connection_points/heater_2_connection_points"),
        Drawing::two({
            let mut v = coil();
            v.extend([l(-1.0, -2.0, -1.0, -6.0), l(1.0, -2.0, 1.0, -6.0)]);
            v
        }),
    ));
    add(symbol(
        34,
        "P",
        "Ammeter",
        &format!("{signals}measuring_instrument/measuring_instrument_2_connection_points/ammeter"),
        Drawing::two({
            let mut v = leads(-1.5, -6.5, 8.0);
            v.push(circle(0.0, -4.0, 2.5));
            v
        })
        .labels(vec![label("A", 0.0, -4.0, 2.5)]),
    ));
    add(symbol(
        35,
        "A",
        "PLC connection point, digital input",
        "plc_bus/plc_connection_point/plc_connection_point_i_o_1_connection_point/plc_connection_point_di",
        plc_box("DI"),
    ));
    add(symbol(
        36,
        "Q",
        "Main switch, three-pole",
        &format!(
            "{sensors}switch_pushbutton/triple_switch_pushbutton_6_connection_points/switch_triple_no_contact"
        ),
        three_poles(vec![l(-5.0, -4.25, -1.0, -4.25), l(-5.0, -3.0, -5.0, -5.4)])
            .texts_at(-7.0, 10.0),
    ));
    // EDT-025: device connection points, for the edges of device boxes.
    let dcp = "special_function_in_electrical_engineering/device_connection_point/";
    add(symbol(
        37,
        "X",
        "Device connection point",
        &format!("{dcp}device_connection_point/device_connection_point"),
        Drawing::new(
            vec![circle(0.0, -1.0, 1.0), l(0.0, -2.0, 0.0, -4.0)],
            vec![up(0.0, 0.0)],
        )
        .texts_at(-3.0, 3.0),
    ));
    add(symbol(
        38,
        "X",
        "Device connection point, two-sided",
        &format!(
            "{dcp}device_connection_point_2_connection_points/device_connection_point_2_connection_points"
        ),
        Drawing::new(
            vec![
                l(0.0, 0.0, 0.0, -3.0),
                circle(0.0, -4.0, 1.0),
                l(0.0, -5.0, 0.0, -8.0),
            ],
            vec![up(0.0, 0.0), down(0.0, -8.0)],
        )
        .texts_at(-3.0, 3.0),
    ));
    // T4.7: the logical connection symbols (CON-002, CON-012, CON-013). Busbar connection
    // points sit on a busbar; splicers and line connectors look like T-nodes, double
    // junctions and straight connections, their points at the centre like a junction's.
    let at = |d: Direction| PlacedPoint {
        at: pt(0.0, 0.0),
        direction: d,
    };
    let busbar = "special_function_in_electrical_engineering/busbar/";
    let splicers = "connection_splicer_line_connector/connection_splicer_line_connector/";
    add(symbol(
        39,
        "W",
        "Busbar connection point",
        &format!("{busbar}busbar_connection_point/busbar_connection_point"),
        Drawing::new(
            vec![rect(-3.0, 0.0, 6.0, 1.0), circle(0.0, 0.0, 0.4)],
            vec![down(0.0, 0.0)],
        )
        .texts_at(-4.0, 4.0),
    ));
    add(symbol(
        40,
        "W",
        "Busbar connection point, 2 connection points",
        &format!(
            "{busbar}busbar_connection_point_2_connection_points/busbar_connection_point_2_connection_points"
        ),
        Drawing::new(
            vec![rect(-4.0, -0.5, 8.0, 1.0)],
            vec![
                PlacedPoint {
                    at: pt(-4.0, 0.0),
                    direction: Direction::Left,
                },
                PlacedPoint {
                    at: pt(4.0, 0.0),
                    direction: Direction::Right,
                },
            ],
        )
        .texts_at(-4.0, 4.0),
    ));
    add(symbol(
        41,
        "X",
        "Connection splicer, 3 connection points",
        &format!(
            "{splicers}connection_splicer_3_connection_points/connection_splicer_3_connection_points"
        ),
        Drawing::new(
            vec![circle(0.0, 0.0, 0.8)],
            vec![at(Direction::Up), at(Direction::Down), at(Direction::Right)],
        )
        .texts_at(-3.0, 3.0),
    ));
    add(symbol(
        42,
        "X",
        "Connection splicer, 4 connection points",
        &format!(
            "{splicers}connection_splicer_4_connection_points/connection_splicer_4_connection_points"
        ),
        Drawing::new(
            vec![circle(0.0, 0.0, 0.8)],
            vec![
                at(Direction::Up),
                at(Direction::Down),
                at(Direction::Left),
                at(Direction::Right),
            ],
        )
        .texts_at(-3.0, 3.0),
    ));
    add(symbol(
        43,
        "X",
        "Line connector",
        &format!("{splicers}line_connector_2_connection_points/line_connector"),
        Drawing::new(
            vec![rect(-0.8, -0.8, 1.6, 1.6)],
            vec![at(Direction::Up), at(Direction::Down)],
        )
        .texts_at(-3.0, 3.0),
    ));
    add(symbol(
        44,
        "X",
        "Line connector (angle)",
        &format!("{splicers}line_connector_2_connection_points/line_connector"),
        Drawing::new(
            vec![rect(-0.8, -0.8, 1.6, 1.6)],
            vec![at(Direction::Right), at(Direction::Up)],
        )
        .texts_at(-3.0, 3.0),
    ));
    // TRM-039: a plug definition placed on a page: a box holding its DT.
    add(symbol(
        46,
        "X",
        "Plug definition",
        &format!(
            "{terminals}plug_definition/plug_definition/plug_definition_for_male_and_female_pins"
        ),
        Drawing::new(
            vec![rect(-5.0, -2.0, 10.0, 4.0), l(-5.0, 0.0, 5.0, 0.0)],
            Vec::new(),
        )
        .texts_at(-6.0, 6.0),
    ));
    // TRM-022: a terminal strip definition placed on a page: a box holding its DT.
    add(symbol(
        45,
        "X",
        "Terminal strip definition",
        &format!(
            "{terminals}terminal_strip_definition/terminal_strip_definition/terminal_strip_definition"
        ),
        Drawing::new(vec![rect(-5.0, -2.0, 10.0, 4.0)], Vec::new()).texts_at(-6.0, 6.0),
    ));
    // PLC-011: the other PLC connection points, drawn like the digital input (35).
    let plc = "plc_bus/plc_connection_point/";
    for (number, name, key, text) in [
        (
            47,
            "PLC connection point, digital output",
            "plc_connection_point_i_o_1_connection_point/plc_connection_point_do",
            "DO",
        ),
        (
            48,
            "PLC connection point, analog input",
            "plc_connection_point_i_o_1_connection_point/plc_connection_point_ai",
            "AI",
        ),
        (
            49,
            "PLC connection point, analog output",
            "plc_connection_point_i_o_1_connection_point/plc_connection_point_ao",
            "AO",
        ),
        (
            50,
            "PLC connection point, power supply",
            "plc_connection_point_power_supply_1_connection_point/plc_connection_point_plc_ps_undefined",
            "PS",
        ),
        (
            51,
            "PLC connection point, card power supply",
            "plc_connection_point_card_power_supply_1_connection_point/plc_conn_point_plc_cps_undefined",
            "CPS",
        ),
        (
            52,
            "Network / bus cable connection point",
            "plc_connection_point_network_bus_cable/network_bus_cable_connection_general",
            "BUS",
        ),
    ] {
        add(symbol(
            number,
            "A",
            name,
            &format!("{plc}{key}"),
            plc_box(text),
        ));
    }
    // FUN-048: the part definition point, a triangle holding parts of no device.
    if let Some(def) = crate::function_definitions::library()
        .definitions
        .iter()
        .find(|d| d.report == crate::function_definitions::ReportRole::PartDefinition)
    {
        let mut s = symbol(
            PART_DEFINITION_POINT,
            "",
            "Part definition point",
            "",
            Drawing::new(
                vec![poly(&[(-2.0, -1.5), (2.0, -1.5), (0.0, 2.0)], true)],
                Vec::new(),
            )
            .texts_at(-3.0, 3.0),
        );
        // A general special function, not of the electrical discipline the helper assumes.
        s.function = Some(def.key.clone());
        add(s);
    }
    lib
}

/// The part definition point's symbol (FUN-048).
pub const PART_DEFINITION_POINT: u32 = 53;

/// The delivered single-line library's name (FLU-001, ADR-0107).
pub const SINGLE_LINE_NAME: &str = "IEC_single_line";

/// The delivered single-line library (FLU-001, ADR-0107): the single-line counterparts of
/// the starter library's power symbols, under the same numbers and function definitions,
/// with one input and one output point (motors one input only). A three-pole device shows
/// its pole count as three slashes across its lead.
pub fn single_line_library() -> SymbolLibrary {
    single_line(Standard::Iec)
}

fn single_line_name(std: Standard) -> String {
    format!("{}_single_line", std.prefix())
}

/// The single-line library of `std` (NEWS-026), the counterpart of its starter library.
pub fn single_line(std: Standard) -> SymbolLibrary {
    let ml = library();
    let mut lib = SymbolLibrary::new(
        &single_line_name(std),
        &format!("Starter single-line library. {}, variants A–H", std.basis()),
    );
    lib.info.single_line = true;
    let nfpa = std == Standard::Nfpa;
    let three = || -> Vec<Shape> {
        // Beside the pole's bars or arc, whose middle is no line.
        let y = if nfpa { 2.2 } else { 0.0 };
        [-0.6, -1.2, -1.8]
            .into_iter()
            .map(|t| l(-1.0, t + y - 0.5, 1.0, t + y + 0.5))
            .collect()
    };
    let breaker = || electrical::breaker_pole(std, 0.0);
    let motor = |labels: Vec<Label>| {
        Drawing::new(
            vec![circle(0.0, -8.0, 4.0), l(0.0, 0.0, 0.0, -4.0)],
            vec![up(0.0, 0.0)],
        )
        .labels(labels)
        .texts_at(-6.0, 6.0)
    };
    let drawings: Vec<(u32, Drawing)> = vec![
        (14, Drawing::two(electrical::fuse_pole(std, 0.0))),
        (15, Drawing::two(breaker())),
        (16, Drawing::two([breaker(), three()].concat())),
        (
            17,
            Drawing::two(
                [
                    breaker(),
                    three(),
                    vec![rect(-7.0, -5.5, 4.0, 2.5), l(-3.0, -4.25, -1.0, -4.25)],
                ]
                .concat(),
            )
            .texts_at(-8.0, 4.0),
        ),
        (
            18,
            Drawing::two(vec![
                poly(
                    &[
                        (0.0, 0.0),
                        (0.0, -3.0),
                        (1.5, -3.0),
                        (1.5, -5.0),
                        (0.0, -5.0),
                        (0.0, -8.0),
                    ],
                    false,
                ),
                rect(-1.0, -6.0, 3.5, 4.0),
            ]),
        ),
        (
            19,
            motor(vec![
                label("M", 0.0, -7.2, 3.0),
                label("3~", 0.0, -10.0, 2.0),
            ]),
        ),
        (20, motor(vec![label("M", 0.0, -8.0, 3.0)])),
        (
            23,
            Drawing::two({
                let mut v = leads(-3.0, -5.0, 8.0);
                v.push(circle(0.0, -4.0, 1.0));
                v
            }),
        ),
        (
            30,
            Drawing::new(
                vec![
                    circle(0.0, -6.0, 3.0),
                    circle(0.0, -10.0, 3.0),
                    l(0.0, 0.0, 0.0, -3.0),
                    l(0.0, -13.0, 0.0, -16.0),
                ],
                vec![up(0.0, 0.0), down(0.0, -16.0)],
            )
            .texts_at(-6.0, 6.0),
        ),
        (
            36,
            Drawing::two(
                [
                    glyphs::contact(std, glyphs::Rest::Open, 0.0),
                    three(),
                    vec![l(-5.0, -4.25, -1.0, -4.25), l(-5.0, -3.0, -5.0, -5.4)],
                ]
                .concat(),
            )
            .texts_at(-7.0, 4.0),
        ),
    ];
    for (number, d) in drawings {
        let m = &ml.symbols[&number];
        let key = m.function.as_deref().expect("a starter symbol's function");
        lib.insert(built(number, &m.name, &m.description, key, d, std))
            .expect("single-line starter symbols are valid");
    }
    if nfpa {
        laid_down(&mut lib);
    }
    lib
}

/// The NFPA starter library's name (TRN-033, ADR-0115).
pub const NFPA_NAME: &str = "NFPA_Symbol";

/// Turns every symbol of `lib` onto horizontal rungs: each variant is the one that stood
/// 90° further.
fn laid_down(lib: &mut SymbolLibrary) {
    for s in lib.symbols.values_mut() {
        s.variants = s
            .variants
            .keys()
            .filter_map(|v| {
                s.variants
                    .get(&crate::component::turned(*v))
                    .map(|turned| (*v, turned.clone()))
            })
            .collect();
    }
}

fn starter_name(std: Standard) -> String {
    format!("{}_Symbol", std.prefix())
}

/// The starter library of `std`: the IEC starter library's symbols under the same numbers,
/// function definitions and points, in the hand of the standard.
pub fn starter(std: Standard) -> SymbolLibrary {
    let iec = library();
    if std == Standard::Iec {
        return iec;
    }
    let mut lib = SymbolLibrary::new(
        &starter_name(std),
        &format!("Starter library. {}, variants A–H", std.basis()),
    );
    for s in iec.symbols.into_values() {
        let a = catalogue::redrawn(&s, std).unwrap_or_else(|| {
            let a = s.variants[&VariantName::A].clone();
            if std == Standard::Gost {
                tag_right(a)
            } else {
                a
            }
        });
        let function = s.function.as_deref().unwrap_or_default();
        lib.insert(from_variant(s.number, &s.name, &s.description, function, a))
            .expect("the starter symbols redrawn are valid");
    }
    if std == Standard::Nfpa {
        laid_down(&mut lib);
    }
    lib
}

/// The NFPA starter library (ADR-0115): each variant A lies on a horizontal rung, so the
/// IEC-to-NFPA scheme is the identity on numbers and variants.
pub fn nfpa_library() -> SymbolLibrary {
    starter(Standard::Nfpa)
}

/// The IEC-to-NFPA assignment scheme (TRN-033, TRN-036): every starter symbol and variant
/// to the NFPA symbol of the same number and variant.
pub fn iec_to_nfpa() -> crate::standard_change::Scheme {
    let mut rows = Vec::new();
    crate::standard_change::auto_fill(&mut rows, &library());
    crate::standard_change::suggest(&mut rows, &library(), &nfpa_library());
    crate::standard_change::Scheme {
        name: "IEC to NFPA".into(),
        source_library: NAME.into(),
        target_library: NFPA_NAME.into(),
        individual: true,
        rows,
    }
}

/// The delivered P&I diagram library (NEWS-026, PRE-052): process engineering symbols on a
/// 5 mm grid (the P&I page grid), the insertion point at the first point. Two-point
/// machines and valves run horizontally, their first point (the outlet, PRE-049) on the
/// right.
pub const PID_NAME: &str = "PID_Symbol";
/// Its half-size twin (NEWS-026): the same symbols at 50 percent.
pub const PID_HALF_NAME: &str = "PID_Symbol_50";

/// The delivered P&I library (NEWS-026): a symbol per process engineering definition.
pub fn pid_library() -> SymbolLibrary {
    let mut lib = SymbolLibrary::new(
        PID_NAME,
        "P&I diagram library: own drawings after EN ISO 10628-2, variants A–H",
    );
    lib.info.grid_mm = 5.0;
    for (number, def, d) in catalogue::process_symbols() {
        // The tag stands above the body and its upper lead.
        let top = d
            .points
            .iter()
            .map(|p| p.at.y)
            .chain(d.shapes.iter().map(|s| s.bounds().max.y))
            .fold(0.0, f64::max);
        let middle = if d.points.len() > 1 { -5.0 } else { 0.0 };
        let a = Variant {
            shapes: d.shapes,
            labels: d.labels,
            points: d.points,
            texts: vec![Placeholder {
                rotated: None,
                property: DT_KEY.into(),
                slot: 0,
                at: pt(middle, top + 2.0),
                align: ALIGN_MIDDLE_CENTRE,
                angle: 0.0,
            }],
            contact_image: None,
        };
        lib.insert(from_variant(number, d.letters, def.name(), &def.key, a))
            .expect("P&I symbols are valid");
    }
    lib
}

/// The half-size P&I library (NEWS-026): the full-size library at 50 percent, texts too.
pub fn pid_half_library() -> SymbolLibrary {
    let full = pid_library();
    let mut half = full
        .scaled(
            PID_HALF_NAME,
            &crate::symbol::Scaling {
                grid_mm: full.info.grid_mm / 2.0,
                text_factor: 1,
                round_to: None,
            },
        )
        .expect("a valid scaling");
    half.info.description = format!("{} (50 percent)", full.info.description);
    half
}

/// The delivered symbols of PCT loops (PRE-044, NEWS-026), one per cell of the PCT type
/// matrix, numbered by it.
pub const PCT_NAME: &str = "PCT_Symbol";
/// The same at 50 percent.
pub const PCT_HALF_NAME: &str = "PCT_Symbol_50";

/// The delivered PCT loop library: 10 mm symbols around their insertion point.
pub fn pct_library() -> SymbolLibrary {
    pct_library_sized(PCT_NAME, "", 10.0)
}

/// Its half-size twin.
pub fn pct_half_library() -> SymbolLibrary {
    pct_library_sized(PCT_HALF_NAME, " (50 percent)", 5.0)
}

fn pct_library_sized(name: &str, suffix: &str, size: f64) -> SymbolLibrary {
    let mut lib = SymbolLibrary::new(
        name,
        &format!("PCT loops: own drawings after EN 62424 and ISA 5.1{suffix}"),
    );
    lib.info.grid_mm = size / 2.0;
    let half = size / 2.0;
    let area = seized_geom::Rect::from_corners(pt(-half, -half), pt(half, half));
    for number in 1.. {
        let Some(t) = crate::pct::type_of_number(number) else {
            break;
        };
        let a = Variant {
            shapes: crate::pct::instrument_shapes(t, &area),
            labels: Vec::new(),
            points: Vec::new(),
            texts: Vec::new(),
            contact_image: None,
        };
        lib.insert(Symbol {
            number,
            name: crate::pct::type_name(t),
            description: "PCT loop".into(),
            function: None,
            point_descriptions: Vec::new(),
            default_variant: None,
            prevent_placement: false,
            logic: Vec::new(),
            arrangements: Vec::new(),
            default_arrangements: Default::default(),
            block_formats: Vec::new(),
            connection: None,
            topology: None,
            pct_type: Some(number),
            variants: [(VariantName::A, a)].into_iter().collect(),
        })
        .expect("PCT symbols are valid");
    }
    lib
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_pid_libraries_have_the_same_symbol_names() {
        // NEWS-026 acceptance.
        let full = pid_library();
        let half = pid_half_library();
        let names = |l: &SymbolLibrary| {
            l.symbols
                .values()
                .map(|s| (s.number, s.name.clone(), s.description.clone()))
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&full), names(&half));
        assert!(full.symbols.len() >= 7);
        for s in full.symbols.values() {
            s.validate().unwrap();
            let def = crate::function_definitions::library()
                .get(s.function.as_deref().unwrap())
                .expect("a known definition");
            assert!(def.key.starts_with("process_engineering/"));
        }
        // Half the size: the pump's inlet 5 mm left of its outlet instead of 10.
        let at = |l: &SymbolLibrary| l.symbols[&1].variants[&VariantName::A].points[1].at.x;
        assert_eq!(at(&full), -10.0);
        assert_eq!(at(&half), -5.0);
        // PRE-049: the pump's outlet is its first point, on the right.
        let p = &full.symbols[&1].variants[&VariantName::A].points;
        assert!(p[0].at.x > p[1].at.x);
    }

    #[test]
    fn the_starter_library_has_all_variants_of_valid_symbols() {
        let lib = library();
        assert!(lib.symbols.len() >= 30, "{}", lib.symbols.len());
        for s in lib.symbols.values() {
            s.validate().unwrap_or_else(|e| panic!("{}: {e}", s.number));
            // Each draws a delivered function definition.
            let key = s.function.as_deref().unwrap_or_default();
            assert!(
                crate::function_definitions::library().get(key).is_some(),
                "{}: {key}",
                s.number
            );
            assert_eq!(s.variants.len(), 8, "{}", s.number);
            // Variant A's points lie on the 4 mm grid, so symbols connect on the grid.
            for p in &s.variants[&VariantName::A].points {
                assert_eq!(p.at.x % 4.0, 0.0, "{} {:?}", s.number, p.at);
                assert_eq!(p.at.y % 4.0, 0.0, "{} {:?}", s.number, p.at);
            }
            // Every point has its designation placeholder; a terminal shows its own
            // designation instead of its points'.
            let texts = &s.variants[&VariantName::A].texts;
            let count = |property: &str| texts.iter().filter(|t| t.property == property).count();
            if count(crate::terminal::DESIGNATION_KEY) == 1 {
                assert_eq!(count(POINT_DESIGNATION), 0, "{}", s.number);
            } else {
                assert_eq!(count(POINT_DESIGNATION), s.point_count(), "{}", s.number);
            }
        }
    }

    #[test]
    fn variant_b_is_a_turned_by_ninety_degrees() {
        let lib = library();
        let no = &lib.symbols[&4];
        let b = &no.variants[&VariantName::B];
        assert_eq!(b.points[1].at, pt(8.0, 0.0));
        assert_eq!(b.points[0].direction, Direction::Left);
        let e = &no.variants[&VariantName::E];
        assert_eq!(e.points[1].at, pt(0.0, -8.0));
    }

    #[test]
    fn single_line_symbols_are_counterparts_of_the_starter_ones() {
        // FLU-001, FLU-002 (ADR-0107): each single-line symbol has the number and function
        // definition of a starter symbol, at most two points, on the grid.
        for std in Standard::ALL {
            let ml = starter(std);
            let sl = single_line(std);
            assert!(sl.info.single_line && !ml.info.single_line);
            assert!(sl.symbols.len() >= 10);
            for s in sl.symbols.values() {
                assert_eq!(s.function, ml.symbols[&s.number].function, "{}", s.number);
                assert!((1..=2).contains(&s.point_count()), "{}", s.number);
                assert_eq!(s.variants.len(), 8);
                for p in &s.variants[&VariantName::A].points {
                    assert_eq!((p.at.x % 4.0, p.at.y % 4.0), (0.0, 0.0), "{}", s.number);
                }
            }
        }
    }
}
