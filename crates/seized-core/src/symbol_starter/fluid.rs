//! The fluid power symbols of the catalogue (ADR-0232): own drawings after ISO 1219-1, one
//! per function definition. Bodies are 8 mm wide around y -8, their ports on the 4 mm grid.

use super::electrical::{device_point, plc, splicer};
use super::glyphs::{PITCH, arrow, round};
use super::{Drawing, arc, circle, down, l, label, poly, rect, up};
use crate::function_definitions::{Definition, Points};
use crate::symbol::PlacedPoint;
use seized_geom::Shape;

/// The point count a symbol of `def` has; three for a variable definition.
pub(super) fn count(def: &Definition) -> usize {
    match &def.points {
        Points::Fixed(p) => p.len(),
        Points::Variable { .. } => 3,
    }
}

/// Points above and below a body around (its middle, -8), with their leads. `edge` gives the
/// body's half height at a distance from its middle.
pub(super) struct Body {
    pub(super) shapes: Vec<Shape>,
    points: Vec<PlacedPoint>,
    /// The x of the middle.
    pub(super) x: f64,
}

pub(super) fn body(n: usize, edge: impl Fn(f64) -> f64) -> Body {
    let bottom = n / 2;
    let top = n - bottom;
    let x = (top.max(bottom).max(1) as f64 - 1.0) * PITCH / 2.0;
    let mut shapes = Vec::new();
    let mut points = Vec::new();
    for k in 0..top {
        let px = k as f64 * PITCH;
        shapes.push(l(px, 0.0, px, -8.0 + edge(px - x)));
        points.push(up(px, 0.0));
    }
    for k in 0..bottom {
        let px = k as f64 * PITCH;
        shapes.push(l(px, -16.0, px, -8.0 - edge(px - x)));
        points.push(down(px, -16.0));
    }
    Body { shapes, points, x }
}

impl Body {
    pub(super) fn done(self) -> Drawing {
        let x = self.x;
        Drawing::new(self.shapes, self.points).texts_at(x - 6.0, x + 6.0)
    }

    pub(super) fn with(mut self, shapes: impl IntoIterator<Item = Shape>) -> Body {
        self.shapes.extend(shapes);
        self
    }
}

/// A square body with `n` ports.
pub(super) fn square(n: usize) -> Body {
    let b = body(n, |_| 4.0);
    let x = b.x;
    b.with([rect(x - 4.0, -12.0, 8.0, 8.0)])
}

/// A diamond body: what conditions the medium.
fn diamond(n: usize) -> Body {
    let b = body(n, |d| 5.0 - d.abs());
    let x = b.x;
    b.with([poly(
        &[(x, -3.0), (x + 5.0, -8.0), (x, -13.0), (x - 5.0, -8.0)],
        true,
    )])
}

fn round_body(n: usize) -> Drawing {
    round(n - n / 2, n / 2)
}

/// The middle of [`round_body`].
fn middle(n: usize) -> f64 {
    ((n - n / 2) as f64 - 1.0) * PITCH / 2.0
}

/// The device letter (ISO 1219-2 as the application's fluid tags use) and drawing of `def`.
pub(super) fn draw(def: &Definition) -> Option<(&'static str, Drawing)> {
    let name = def.name();
    let has = |t: &str| name.contains(t);
    let n = count(def);
    let m = middle(n.max(1));
    Some(match def.path[2].as_str() {
        "Pump" => {
            let mut d = round_body(n);
            // The triangle's tip at the outlet: this machine delivers.
            d.shapes
                .push(poly(&[(m - 1.4, -6.2), (m + 1.4, -6.2), (m, -4.2)], true));
            ("P", d)
        }
        "Fluid motor" => {
            let mut d = round_body(n);
            d.shapes
                .push(poly(&[(m - 1.4, -4.4), (m + 1.4, -4.4), (m, -6.4)], true));
            // The shaft it drives.
            d.shapes.extend([
                l(m + 4.0, -7.6, m + 6.0, -7.6),
                l(m + 4.0, -8.4, m + 6.0, -8.4),
            ]);
            d.text_x = m + 7.5;
            ("M", d)
        }
        "Pressure intensifier" => {
            // A large and a small piston on one rod.
            let b = square(n);
            let x = b.x;
            (
                "P",
                b.with([
                    l(x - 4.0, -8.0, x - 1.5, -8.0),
                    l(x + 1.5, -8.0, x + 4.0, -8.0),
                    l(x - 1.5, -8.0, x - 1.5, -12.0),
                    l(x + 1.5, -8.0, x + 1.5, -12.0),
                    l(x - 4.0, -6.0, x + 4.0, -6.0),
                    l(x, -6.0, x, -10.0),
                    l(x - 1.5, -10.0, x + 1.5, -10.0),
                ])
                .done(),
            )
        }
        "Directional control valve" => ("V", directional(def)),
        "Valve" => ("V", valve(def, n)),
        "Valve / distributor" => {
            let b = square(n);
            let x = b.x;
            let v = if has("Piston") {
                vec![
                    rect(x - 2.0, -9.0, 4.0, 2.0),
                    l(x, -4.0, x, -7.0),
                    l(x, -9.0, x, -12.0),
                ]
            } else if has("Progressive") {
                (0..3)
                    .map(|k| {
                        let y = -5.6 - 2.0 * f64::from(k);
                        rect(x - 2.5 + f64::from(k), y - 1.0, 3.0, 1.0)
                    })
                    .collect()
            } else {
                vec![
                    l(x, -4.0, x, -8.0),
                    l(x, -8.0, x - 3.0, -12.0),
                    l(x, -8.0, x + 3.0, -12.0),
                ]
            };
            ("V", b.with(v).done())
        }
        "Operating element" => {
            // A hand lever on a square.
            let b = square(n);
            let x = b.x;
            let mut d = b
                .with([
                    l(x - 4.0, -8.0, x - 5.5, -8.0),
                    l(x - 5.5, -8.0, x - 7.0, -5.0),
                    circle(x - 7.0, -4.6, 0.4),
                ])
                .done();
            d.dt_x = x - 8.5;
            ("S", d)
        }
        "Logic item" => {
            let text = if n == 2 { "1" } else { "&" };
            let b = square(n);
            let x = b.x;
            ("K", b.done().labels(vec![label(text, x, -8.0, 3.0)]))
        }
        "Controller" => {
            let b = square(n);
            let x = b.x;
            ("K", b.done().labels(vec![label("PID", x, -8.0, 2.5)]))
        }
        "Brake" => {
            let b = square(n);
            let x = b.x;
            (
                "Q",
                b.with([
                    circle(x, -8.0, 1.8),
                    arc(x, -8.0, 2.6, 120.0, 120.0),
                    arc(x, -8.0, 2.6, -60.0, 120.0),
                ])
                .done(),
            )
        }
        "Coupling" => {
            let b = square(n);
            let x = b.x;
            (
                "Q",
                b.with([
                    l(x - 4.0, -8.0, x - 0.6, -8.0),
                    l(x - 0.6, -5.5, x - 0.6, -10.5),
                    l(x + 0.6, -5.5, x + 0.6, -10.5),
                    l(x + 0.6, -8.0, x + 4.0, -8.0),
                ])
                .done(),
            )
        }
        "Accumulator" => {
            // A capsule; the gas above the membrane, the ports below as on the device.
            let half = |d: f64| 2.5 + (6.25 - d * d).max(0.0).sqrt();
            let b = body(n, half);
            let x = b.x;
            (
                "C",
                b.with([
                    l(x - 2.5, -5.5, x - 2.5, -10.5),
                    l(x + 2.5, -5.5, x + 2.5, -10.5),
                    arc(x, -5.5, 2.5, 0.0, 180.0),
                    arc(x, -10.5, 2.5, 180.0, 180.0),
                    l(x - 2.5, -8.0, x + 2.5, -8.0),
                ])
                .done(),
            )
        }
        "Filter" => {
            let b = diamond(n);
            let x = b.x;
            let dashes = (0..4).map(|k| {
                let a = x - 4.4 + 2.4 * f64::from(k);
                l(a, -8.0, a + 1.4, -8.0)
            });
            ("Z", b.with(dashes).done())
        }
        "Separator" => {
            let b = diamond(n);
            let x = b.x;
            ("Z", b.with([l(x - 3.0, -10.0, x + 3.0, -10.0)]).done())
        }
        "Heater" => {
            // Heat goes in.
            let b = diamond(n);
            let x = b.x;
            let v = [
                arrow((x - 4.8, -8.0), (x - 1.6, -8.0)),
                arrow((x + 4.8, -8.0), (x + 1.6, -8.0)),
            ];
            ("E", b.with(v.concat()).done())
        }
        "Heat exchanger" => {
            // Heat goes out.
            let b = diamond(n);
            let x = b.x;
            let v = [
                arrow((x - 1.6, -8.0), (x - 4.8, -8.0)),
                arrow((x + 1.6, -8.0), (x + 4.8, -8.0)),
            ];
            ("E", b.with(v.concat()).done())
        }
        "Cylinder" => ("A", cylinder(n)),
        "Actuators, general" => (
            "A",
            if has("Suction cup") {
                Drawing::new(
                    vec![
                        l(0.0, 0.0, 0.0, -4.0),
                        poly(&[(-3.0, -8.0), (0.0, -4.0), (3.0, -8.0)], false),
                    ],
                    vec![up(0.0, 0.0)],
                )
                .texts_at(-4.5, 4.5)
            } else {
                let b = square(n);
                let x = b.x;
                b.with([
                    arc(x, -8.0, 2.4, 0.0, 180.0),
                    l(x - 2.4, -8.0, x + 2.4, -8.0),
                    l(x, -8.0, x + 1.6, -6.4),
                ])
                .done()
            },
        ),
        "Signal device, optical" => {
            let mut d = round_body(n);
            let r = 4.0 / f64::sqrt(2.0);
            d.shapes.extend([
                l(m - r, -8.0 - r, m + r, -8.0 + r),
                l(m - r, -8.0 + r, m + r, -8.0 - r),
            ]);
            ("P", d)
        }
        "Signal device, acoustic" => {
            // A horn is open; any other sounder is a bell.
            let b = body(n, |_| 2.0);
            let x = b.x;
            let half = 2.0 + x;
            let v = if has("Horn") {
                vec![poly(
                    &[
                        (x - half, -6.0),
                        (x + half, -6.0),
                        (x + half + 2.0, -10.0),
                        (x - half - 2.0, -10.0),
                    ],
                    true,
                )]
            } else {
                vec![rect(x - half - 1.0, -10.0, 2.0 * half + 2.0, 4.0), {
                    let w = half - 0.4;
                    poly(&[(x - w, -9.2), (x, -6.8), (x + w, -9.2)], false)
                }]
            };
            ("P", b.with(v).done())
        }
        "Measuring instrument" => {
            let mut d = round_body(n);
            d.shapes.extend(arrow((m - 1.8, -9.8), (m + 1.8, -6.2)));
            ("P", d)
        }
        "Data recorder" => {
            let b = square(n);
            let x = b.x;
            (
                "P",
                b.with([poly(
                    &[
                        (x - 3.0, -9.0),
                        (x - 1.2, -6.6),
                        (x + 0.8, -9.4),
                        (x + 3.0, -6.6),
                    ],
                    false,
                )])
                .done(),
            )
        }
        "Conduit / line" => return None,
        "Connection splicer / line connector" => (
            "X",
            match name {
                "Reducer" => reducer(),
                "Compensator" => compensator(),
                _ => splicer(def),
            },
        ),
        "Accessories" => {
            if n > 1 {
                ("Z", square(n).done())
            } else {
                let v = match name {
                    "Silencer" => {
                        let mut v = vec![l(0.0, 0.0, 0.0, -2.0), rect(-1.5, -7.0, 3.0, 5.0)];
                        v.extend((1..4).map(|k| {
                            let y = -2.0 - 1.25 * f64::from(k);
                            l(-1.5, y, 1.5, y)
                        }));
                        v
                    }
                    "Lock, plug" => vec![
                        l(0.0, 0.0, 0.0, -4.0),
                        l(-1.0, -3.0, 1.0, -5.0),
                        l(-1.0, -5.0, 1.0, -3.0),
                    ],
                    _ => vec![l(0.0, 0.0, 0.0, -2.0), rect(-2.0, -6.0, 4.0, 4.0)],
                };
                ("Z", Drawing::new(v, vec![up(0.0, 0.0)]))
            }
        }
        "Plug-in connector" => {
            // Quick couplings: the socket's half and the plug's half meet at the middle.
            let socket = arc(0.0, -4.0, 1.4, 180.0, 180.0);
            let nose = poly(&[(-1.4, -5.8), (0.0, -4.4), (1.4, -5.8)], false);
            let mut v = vec![l(0.0, 0.0, 0.0, -4.0)];
            if name.starts_with("Male pin") {
                v = vec![l(0.0, 0.0, 0.0, -4.4), nose, l(0.0, -5.8, 0.0, -8.0)];
            } else if name.starts_with("Female pin") {
                v.extend([socket, l(0.0, -5.4, 0.0, -8.0)]);
            } else {
                v.extend([
                    socket,
                    poly(&[(-1.4, -7.4), (0.0, -5.4), (1.4, -7.4)], false),
                    l(0.0, -5.4, 0.0, -8.0),
                ]);
            }
            ("X", Drawing::two(v))
        }
        "Control valve /screw connection" => (
            "X",
            Drawing::two(vec![
                l(0.0, 0.0, 0.0, -2.0),
                l(0.0, -6.0, 0.0, -8.0),
                poly(
                    &[(-1.6, -2.0), (1.6, -2.0), (-1.6, -6.0), (1.6, -6.0)],
                    true,
                ),
                l(-1.6, -4.0, 1.6, -4.0),
            ]),
        ),
        "Other (fluid)" => ("Z", square(n).done()),
        "Device connection point (fluid)" => ("X", device_point(def, Some("F"))),
        "Sensor" => {
            let text = [
                ("Pressure", "p"),
                ("Flow", "Q"),
                ("Level", "L"),
                ("Temperature", "T"),
            ]
            .into_iter()
            .find(|(t, _)| name.starts_with(t))
            .map_or("*", |(_, s)| s);
            let b = square(n);
            let x = b.x;
            let mut d = b.done().labels(vec![label(text, x, -8.0, 3.0)]);
            // Its signal leaves at the side.
            d.shapes.push(l(x + 4.0, -8.0, x + 6.0, -8.0));
            d.text_x = x + 7.5;
            ("B", d)
        }
        "PLC connection point (fluid)" => ("A", plc(def)),
        _ => return None,
    })
}

/// A narrowing pipe piece.
pub(super) fn reducer() -> Drawing {
    Drawing::two(vec![
        l(0.0, 0.0, 0.0, -2.0),
        l(0.0, -6.0, 0.0, -8.0),
        poly(
            &[(-2.0, -2.0), (2.0, -2.0), (1.0, -6.0), (-1.0, -6.0)],
            true,
        ),
    ])
}

/// A bellows taking up movement.
pub(super) fn compensator() -> Drawing {
    let side = |s: f64| {
        poly(
            &[
                (s, -2.0),
                (2.0 * s, -2.7),
                (s, -3.4),
                (2.0 * s, -4.0),
                (s, -4.6),
                (2.0 * s, -5.3),
                (s, -6.0),
            ],
            false,
        )
    };
    Drawing::two(vec![
        l(0.0, 0.0, 0.0, -2.0),
        l(0.0, -6.0, 0.0, -8.0),
        l(-1.0, -2.0, 1.0, -2.0),
        l(-1.0, -6.0, 1.0, -6.0),
        side(1.0),
        side(-1.0),
    ])
}

/// A cylinder, its ports below: single acting with a spring for one port, else double
/// acting; a third and fourth port are the end position's.
fn cylinder(n: usize) -> Drawing {
    let mut shapes = vec![
        rect(-2.0, 4.0, 20.0, 6.0),
        // Piston and rod.
        rect(4.0, 4.0, 1.5, 6.0),
        rect(5.5, 6.5, 18.5, 1.0),
    ];
    if n == 1 {
        shapes.push(poly(
            &[
                (5.5, 5.0),
                (7.5, 9.0),
                (9.5, 5.0),
                (11.5, 9.0),
                (13.5, 5.0),
                (15.5, 9.0),
                (18.0, 5.0),
            ],
            false,
        ));
    }
    let xs: &[f64] = match n {
        1 => &[0.0],
        2 => &[0.0, 16.0],
        3 => &[0.0, 16.0, 8.0],
        _ => &[0.0, 16.0, 4.0, 12.0],
    };
    let mut points = Vec::new();
    for x in xs {
        shapes.push(l(*x, 0.0, *x, 4.0));
        points.push(down(*x, 0.0));
    }
    let mut d = Drawing::new(shapes, points).texts_at(-4.0, 25.5);
    d.text_y = Some(7.0);
    d
}

/// The two-port valves, flow from above to below.
fn valve(def: &Definition, n: usize) -> Drawing {
    let name = def.name();
    let has = |t: &str| name.starts_with(t);
    let b = if has("Isolating") || has("Non-return") || has("Throttle") {
        body(n, |_| 3.0)
    } else {
        square(n)
    };
    let x = b.x;
    let mut b = b;
    if n > 2 && (has("Non-return") || has("Throttle")) {
        // Nothing around them joins the ports.
        b = b.with([l(0.0, -5.0, 2.0 * x, -5.0), l(0.0, -11.0, 2.0 * x, -11.0)]);
    }
    // The two arcs of a restriction in the flow line at y.
    let restriction = |x: f64, y: f64, g: f64| {
        vec![
            arc(x - g - 1.6, y, 1.6, -50.0, 100.0),
            arc(x + g + 1.6, y, 1.6, 130.0, 100.0),
        ]
    };
    let through = |x: f64| arrow((x, -4.0), (x, -12.0));
    let spring = |v: &mut Vec<Shape>| {
        v.push(poly(
            &[
                (x + 4.0, -8.0),
                (x + 4.6, -7.0),
                (x + 5.4, -9.0),
                (x + 6.2, -7.0),
                (x + 7.0, -9.0),
                (x + 7.6, -8.0),
            ],
            false,
        ));
    };
    // The pressure ahead of the valve works against the spring.
    let pilot = |v: &mut Vec<Shape>| {
        v.extend([
            l(x - 4.0, -8.0, x - 5.5, -8.0),
            l(x - 5.5, -8.0, x - 5.5, -2.0),
            l(x - 5.5, -2.0, 0.0, -2.0),
        ]);
    };
    let mut v = Vec::new();
    let (mut left, mut right) = (x - 6.0, x + 6.0);
    match () {
        _ if has("Isolating") => v.extend([
            poly(&[(x - 2.0, -5.0), (x + 2.0, -5.0), (x, -8.0)], true),
            poly(&[(x - 2.0, -11.0), (x + 2.0, -11.0), (x, -8.0)], true),
        ]),
        _ if has("Non-return") => v.extend([
            circle(x, -7.0, 1.6),
            poly(&[(x - 2.6, -6.6), (x, -10.0), (x + 2.6, -6.6)], false),
            l(x, -5.0, x, -5.4),
            l(x, -10.0, x, -11.0),
        ]),
        _ if has("Throttle") => {
            v.extend(restriction(x, -8.0, 0.5));
            v.push(l(x, -5.0, x, -11.0));
        }
        _ if has("Pressure") || has("Safety") => {
            // Closed at rest: the arrow stands beside the ports.
            v.extend(arrow((x + 1.4, -4.0), (x + 1.4, -12.0)));
            spring(&mut v);
            pilot(&mut v);
            if has("Safety") {
                v.extend(arrow((x + 4.6, -9.8), (x + 7.0, -5.8)));
            }
            left = x - 7.0;
            right = x + 9.0;
        }
        _ if has("Flow control") => {
            v.extend(through(x));
            v.extend(restriction(x, -8.0, 0.5));
        }
        _ if has("One-way") => {
            v.extend(through(x + 1.8));
            v.extend(restriction(x + 1.8, -8.0, 0.4));
            v.extend([
                l(x - 1.8, -4.0, x - 1.8, -6.6),
                circle(x - 1.8, -7.4, 0.8),
                poly(&[(x - 3.2, -7.2), (x - 1.8, -9.0), (x - 0.6, -7.4)], false),
                l(x - 1.8, -9.0, x - 1.8, -12.0),
            ]);
        }
        _ if has("Flow dividing") => {
            v.extend([l(x, -4.0, x, -5.5), l(x - 2.0, -5.5, x + 2.0, -5.5)]);
            for dx in [-2.0, 2.0] {
                v.extend(arrow((x + dx, -5.5), (x + dx, -12.0)));
                v.extend(restriction(x + dx, -8.5, 0.3));
            }
        }
        _ if has("Thermostat") => {
            v.extend(through(x));
            v.extend([l(x - 4.0, -8.0, x - 6.0, -8.0), circle(x - 7.0, -8.0, 1.0)]);
            left = x - 9.0;
        }
        _ if has("Quick exhaust") => {
            v.extend([
                l(x, -4.0, x, -6.0),
                circle(x, -7.0, 1.0),
                poly(&[(x - 2.0, -6.8), (x, -9.0), (x + 2.0, -6.8)], false),
                l(x, -9.0, x, -12.0),
            ]);
            v.extend(arrow((x + 1.0, -9.8), (x + 4.0, -9.8)));
            v.push(poly(
                &[(x + 4.0, -9.0), (x + 4.0, -10.6), (x + 5.6, -9.8)],
                true,
            ));
            right = x + 7.0;
        }
        _ if has("Continuous") => {
            // Intermediate positions: a line along each side of the square.
            v.extend(through(x));
            v.extend([
                l(x - 4.0, -3.2, x + 4.0, -3.2),
                l(x - 4.0, -12.8, x + 4.0, -12.8),
            ]);
        }
        _ if name.contains("general") => v.push(l(x, -4.0, x, -12.0)),
        _ => v.extend(through(x)),
    }
    b.with(v).done().texts_at(left, right)
}

/// How a position of a directional control valve joins its ports: groups of ports with the
/// flow between neighbours of a group.
type Position = Vec<Vec<(usize, Flow)>>;

/// The flow from a port to the next of its group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Flow {
    To,
    From,
    Both,
    /// Joined, no direction.
    Joined,
    /// The group's last port.
    End,
}

/// The rest position a definition's name gives: `ports 1<>2,3>4,5` or `1-3,2,4`; none when
/// the name gives none.
fn rest_position(name: &str) -> Option<Position> {
    let text = name
        .split_once("ports ")
        .map(|(_, t)| t)
        .or_else(|| name.split_once("valve, ").map(|(_, t)| t))?;
    if !text.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let mut out = Vec::new();
    for group in text.split(',') {
        let mut ports: Vec<(usize, Flow)> = Vec::new();
        let mut sign = String::new();
        for c in group.trim().chars() {
            if let Some(d) = c.to_digit(10) {
                if let Some(last) = ports.last_mut() {
                    last.1 = match sign.as_str() {
                        ">" => Flow::To,
                        "<" => Flow::From,
                        "<>" => Flow::Both,
                        "-" => Flow::Joined,
                        _ => return None,
                    };
                }
                sign.clear();
                ports.push((d as usize, Flow::End));
            } else {
                sign.push(c);
            }
        }
        // "2>1<3, 1<5": a port named again extends its earlier group's drawing.
        out.push(ports);
    }
    Some(out)
}

/// The usual positions of a valve with `ports` ports: at rest first.
fn usual_positions(ports: usize) -> [&'static str; 4] {
    match ports {
        2 => ["1,2", "1<>2", "1>2", "1<2"],
        3 => ["1,2>3", "1>2,3", "1,2,3", "1<>2,3"],
        4 => ["1>2,4>3", "1>4,2>3", "1,2,3,4", "1-3,2-4"],
        _ => ["1>2,4>5,3", "1>4,2>3,5", "1,2,3,4,5", "1-2-4,3,5"],
    }
}

/// Where the ports of a valve stand in its rest square: x, and whether at its upper side.
/// Port 1, the supply, is the insertion point.
fn port_places(ports: usize) -> Vec<(f64, bool)> {
    match ports {
        2 => vec![(0.0, false), (0.0, true)],
        3 => vec![(0.0, false), (0.0, true), (4.0, false)],
        4 => vec![(0.0, false), (4.0, true), (4.0, false), (0.0, true)],
        // 5 1 3 below, 4 2 above.
        _ => vec![
            (0.0, false),
            (4.0, true),
            (4.0, false),
            (-4.0, true),
            (-4.0, false),
        ],
    }
}

/// A directional control valve: a square per position, the ports at the rest position (the
/// right one of two, the middle one of three), the flow of each position in its square.
fn directional(def: &Definition) -> Drawing {
    let name = def.name();
    let mut figures = name.chars().filter_map(|c| c.to_digit(10));
    let (ports, positions) = if name.contains("variable") {
        (4, 2)
    } else {
        (
            figures.next().unwrap_or(4) as usize,
            figures.next().unwrap_or(2) as usize,
        )
    };
    let places = port_places(ports);
    let (min, max) = places
        .iter()
        .fold((0.0f64, 0.0f64), |(a, b), (x, _)| (a.min(*x), b.max(*x)));
    let (min, max) = if ports == 2 {
        (min - 4.0, max + 4.0)
    } else {
        (min - 2.0, max + 2.0)
    };
    let width = max - min;
    let (bottom, top) = (4.0, 12.0);
    let joins = |p: &Position| {
        let mut v: Vec<Vec<usize>> = p
            .iter()
            .filter(|g| g.len() > 1)
            .map(|g| {
                let mut g: Vec<usize> = g.iter().map(|(p, _)| *p).collect();
                g.sort_unstable();
                g
            })
            .collect();
        v.sort();
        v
    };
    let parse = |t: &str| rest_position(&format!("ports {t}")).expect("a delivered position");
    let usual = usual_positions(ports);
    let rest = rest_position(name).unwrap_or_else(|| {
        // At rest a valve of three or more positions is closed.
        parse(if positions > 2 {
            usual
                .iter()
                .find(|t| !t.contains(['>', '-']))
                .unwrap_or(&usual[0])
        } else {
            usual[0]
        })
    });
    // The other positions: the usual ones that join other ports than the rest one.
    let mut others: Vec<Position> = Vec::new();
    for t in usual {
        let p = parse(t);
        if joins(&p) != joins(&rest) && others.iter().all(|o| joins(o) != joins(&p)) {
            others.push(p);
        }
    }
    // Flowing positions first, the closed one last.
    others.sort_by_key(|p| joins(p).is_empty());
    while others.len() + 1 < positions {
        others.push(parse(usual[2]));
    }
    // From the left: actuated, rest, and further ones to the right.
    let mut squares = vec![(-1.0, others[0].clone()), (0.0, rest)];
    let further = others.iter().enumerate().take(positions - 1).skip(1);
    squares.extend(further.map(|(k, p)| (k as f64, p.clone())));
    let mut shapes = Vec::new();
    for (k, p) in &squares {
        let dx = k * width;
        shapes.push(rect(min + dx, bottom, width, top - bottom));
        shapes.extend(flows(p, &places, dx, bottom, top));
    }
    let mut points = Vec::new();
    for (x, above) in &places {
        if *above {
            shapes.push(l(*x, top, *x, top + 4.0));
            points.push(up(*x, top + 4.0));
        } else {
            shapes.push(l(*x, 0.0, *x, bottom));
            points.push(down(*x, 0.0));
        }
    }
    let last = squares.last().map_or(0.0, |(k, _)| *k);
    let mut d = Drawing::new(shapes, points).texts_at(min - width - 2.0, max + last * width + 2.0);
    d.text_y = Some(8.0);
    d
}

/// The lines of one position: flows as arrows, blocked ports as a bar.
fn flows(p: &Position, places: &[(f64, bool)], dx: f64, bottom: f64, top: f64) -> Vec<Shape> {
    let mut v = Vec::new();
    let place = |port: usize| {
        let (x, above) = places[port - 1];
        (x + dx, if above { top } else { bottom }, above)
    };
    let joined: Vec<usize> = p
        .iter()
        .filter(|g| g.len() > 1)
        .flat_map(|g| g.iter().map(|(p, _)| *p))
        .collect();
    for g in p {
        if let [(port, _)] = g[..] {
            if joined.contains(&port) {
                continue;
            }
            let (x, y, above) = place(port);
            let to = if above { y - 1.8 } else { y + 1.8 };
            v.extend([l(x, y, x, to), l(x - 0.8, to, x + 0.8, to)]);
        }
        for w in g.windows(2) {
            let (a, flow) = w[0];
            let (b, _) = w[1];
            let ((ax, ay, a_up), (bx, by, b_up)) = (place(a), place(b));
            if a_up == b_up {
                // Two ports of one side: joined by a bridge inside the square.
                let y = if a_up { ay - 2.6 } else { ay + 2.6 };
                v.push(poly(&[(ax, ay), (ax, y), (bx, y), (bx, by)], false));
                let head = |x: f64, from: f64, to: f64| arrow((x, from), (x, to));
                if matches!(flow, Flow::To | Flow::Both) {
                    v.extend(head(bx, y, by));
                }
                if matches!(flow, Flow::From | Flow::Both) {
                    v.extend(head(ax, y, ay));
                }
                continue;
            }
            match flow {
                Flow::To => v.extend(arrow((ax, ay), (bx, by))),
                Flow::From => v.extend(arrow((bx, by), (ax, ay))),
                Flow::Both => {
                    v.extend(arrow((ax, ay), (bx, by)));
                    v.extend(arrow((bx, by), (ax, ay)));
                }
                Flow::Joined | Flow::End => v.push(l(ax, ay, bx, by)),
            }
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::function_definitions::ReportRole;

    #[test]
    fn a_valves_name_gives_its_rest_position() {
        use Flow::*;
        let p = |t: &str| rest_position(t).unwrap();
        assert_eq!(
            p("5/2 directional control valve, ports 1<>2,3>4,5"),
            [
                vec![(1, Both), (2, End)],
                vec![(3, To), (4, End)],
                vec![(5, End)]
            ]
        );
        assert_eq!(
            p("4/3 directional control valve, 1-3-4,2"),
            [vec![(1, Joined), (3, Joined), (4, End)], vec![(2, End)]]
        );
        assert_eq!(
            rest_position("4/2 directional control valve, general"),
            None
        );
        assert_eq!(rest_position("4/2-way directional control valve"), None);
    }

    #[test]
    fn a_valve_has_a_square_per_position() {
        for d in &crate::function_definitions::library().definitions {
            if d.path[2] != "Directional control valve" || d.report == ReportRole::Graphic {
                continue;
            }
            let squares = directional(d)
                .shapes
                .iter()
                .filter(|s| matches!(s, Shape::Rectangle { .. }))
                .count();
            let expected = d
                .name()
                .split_once('/')
                .and_then(|(_, t)| t.chars().next()?.to_digit(10))
                .unwrap_or(2);
            assert_eq!(squares, expected as usize, "{}", d.name());
        }
    }
}
