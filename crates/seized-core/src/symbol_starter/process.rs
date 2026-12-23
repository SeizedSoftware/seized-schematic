//! The process engineering symbols of the P&I diagram library (ADR-0232): own drawings after
//! EN ISO 10628-2, one per function definition. On the 5 mm grid of P&I pages, the outlet
//! (point 1, PRE-049) at the insertion point on the right, the inlet 10 mm left of it, further
//! points above and below the middle.

use super::electrical::device_point;
use super::fluid::count;
use super::glyphs::arrow;
use super::{arc, circle, down, l, left, poly, rect, right, up};
use crate::function_definitions::Definition;
use crate::symbol::{Label, PlacedPoint};
use seized_geom::Shape;

/// The middle of every body.
const X: f64 = -5.0;

/// A drawing on the P&I grid.
pub(super) struct Drawn {
    pub(super) letters: &'static str,
    pub(super) shapes: Vec<Shape>,
    pub(super) points: Vec<PlacedPoint>,
    pub(super) labels: Vec<Label>,
}

/// The points of a symbol with `n` of them, and their leads to a body that reaches `h`
/// (half its width) left and right and `v` up and down of its middle.
fn ports(n: usize, h: f64, v: f64) -> (Vec<Shape>, Vec<PlacedPoint>) {
    let mut shapes = Vec::new();
    let mut points = Vec::new();
    if n == 1 {
        shapes.push(l(X, 5.0, X, v));
        return (shapes, vec![up(X, 5.0)]);
    }
    if h < 5.0 {
        shapes.extend([l(0.0, 0.0, X + h, 0.0), l(-10.0, 0.0, X - h, 0.0)]);
    }
    points.extend([right(0.0, 0.0), left(-10.0, 0.0)]);
    if n > 2 {
        shapes.push(l(X, 5.0, X, v));
        points.push(up(X, 5.0));
    }
    if n > 3 {
        shapes.push(l(X, -5.0, X, -v));
        points.push(down(X, -5.0));
    }
    if n > 4 {
        shapes.push(poly(&[(-10.0, -5.0), (-8.0, -5.0), (-8.0, -v)], false));
        points.push(left(-10.0, -5.0));
    }
    (shapes, points)
}

/// What the insides of a body are drawn in.
enum Frame {
    /// A machine.
    Round,
    /// An apparatus.
    Box,
    /// Nothing around it: how far left and right, up and down its leads run.
    Open(f64, f64),
}

/// The letters (as the starter's P&I symbols have them) and drawing of `def`; none for a
/// definition this library does not draw.
pub(super) fn draw(def: &Definition) -> Option<Drawn> {
    use Frame::*;
    let name = def.name();
    let has = |t: &str| name.to_lowercase().contains(t);
    let n = count(def);
    let line = |a: f64, b: f64, c: f64, d: f64| l(X + a, b, X + c, d);
    let shape = |p: &[(f64, f64)], closed: bool| {
        let p: Vec<(f64, f64)> = p.iter().map(|(x, y)| (X + x, *y)).collect();
        poly(&p, closed)
    };
    let pointer = |a: (f64, f64), b: (f64, f64)| arrow((X + a.0, a.1), (X + b.0, b.1));
    // Two triangles point to point: a valve's body.
    let bowtie = || {
        vec![
            shape(&[(-5.0, 2.5), (-5.0, -2.5), (0.0, 0.0)], true),
            shape(&[(5.0, 2.5), (5.0, -2.5), (0.0, 0.0)], true),
        ]
    };
    // The third (and fourth) way of a valve.
    let ways = |n: usize| {
        let mut v = bowtie();
        v.push(shape(&[(-2.5, 5.0), (2.5, 5.0), (0.0, 0.0)], true));
        if n > 3 {
            v.push(shape(&[(-2.5, -5.0), (2.5, -5.0), (0.0, 0.0)], true));
        }
        v
    };
    // A flap: a disc across the line; a cock: a ball in the valve.
    let flap = || {
        vec![
            line(-5.0, 2.5, -5.0, -2.5),
            line(5.0, 2.5, 5.0, -2.5),
            line(-4.0, -2.0, 4.0, 2.0),
            circle(X, 0.0, 0.5),
        ]
    };
    let body = |ways_of: usize| {
        let mut v = if ways_of > 2 { ways(ways_of) } else { bowtie() };
        if has("flap") {
            if ways_of == 2 {
                v = flap();
            } else {
                v.push(circle(X, 0.0, 0.5));
                v.push(line(-2.0, -1.0, 2.0, 1.0));
            }
        } else if has("cock") {
            v.push(circle(X, 0.0, 1.2));
        } else if name.contains("valve, 2")
            || name.contains("valve, 3")
            || name.contains("valve, 4")
        {
            // The spindle of a valve proper.
            if ways_of == 2 {
                v.push(line(0.0, 0.0, 0.0, 3.5));
                v.push(line(-1.5, 3.5, 1.5, 3.5));
            }
        }
        v
    };
    let zig = |y: f64| {
        shape(
            &[
                (-4.0, y),
                (-2.6, y),
                (-1.6, y + 1.8),
                (0.0, y - 1.8),
                (1.6, y + 1.8),
                (2.6, y),
                (4.0, y),
            ],
            false,
        )
    };
    let mut labels = Vec::new();
    let (letters, frame, inside): (&'static str, Frame, Vec<Shape>) = match def.path[2].as_str() {
        "Container" => {
            // Standing vessels, their port on top.
            let (w, h) = if has("column") {
                (4.0, 25.0)
            } else {
                (6.0, 20.0)
            };
            let shapes = match name {
                "Tank" => vec![
                    rect(-w, -h, 2.0 * w, h - 3.0),
                    poly(&[(-w, -h + h - 3.0), (0.0, 0.0), (w, -3.0)], false),
                ],
                "Bunker" => vec![poly(
                    &[
                        (-w, 0.0),
                        (w, 0.0),
                        (w, -h + 7.0),
                        (1.5, -h),
                        (-1.5, -h),
                        (-w, -h + 7.0),
                    ],
                    true,
                )],
                "Silo" => vec![
                    arc(0.0, -w, w, 0.0, 180.0),
                    poly(
                        &[
                            (-w, -w),
                            (-w, -h + 6.0),
                            (-1.5, -h),
                            (1.5, -h),
                            (w, -h + 6.0),
                            (w, -w),
                        ],
                        false,
                    ),
                ],
                "Column" => {
                    let mut v = vec![
                        arc(0.0, -w, w, 0.0, 180.0),
                        arc(0.0, -h + w, w, 180.0, 180.0),
                        l(-w, -w, -w, -h + w),
                        l(w, -w, w, -h + w),
                    ];
                    // Trays, open left and right in turn.
                    for k in 0..4 {
                        let y = -7.0 - 3.5 * f64::from(k);
                        let (a, b) = if k % 2 == 0 {
                            (-w, w - 1.5)
                        } else {
                            (-w + 1.5, w)
                        };
                        v.push(l(a, y, b, y));
                    }
                    v
                }
                "Reactor" => vec![
                    arc(0.0, -w, w, 0.0, 180.0),
                    arc(0.0, -h + w, w, 180.0, 180.0),
                    l(-w, -w, -w, -h + w),
                    l(w, -w, w, -h + w),
                    // The stirrer.
                    l(0.0, -3.0, 0.0, -h + 5.0),
                    l(-2.5, -h + 5.0, 2.5, -h + 5.0),
                ],
                _ => vec![rect(-w, -h, 2.0 * w, h)],
            };
            return Some(Drawn {
                letters: "B",
                shapes,
                points: vec![up(0.0, 0.0)],
                labels,
            });
        }
        "Container connection point" => {
            // A nozzle on the vessel's wall.
            let mut shapes = vec![
                l(0.0, 0.0, -3.0, 0.0),
                l(-1.0, 1.5, -1.0, -1.5),
                l(-3.0, 1.5, -3.0, -1.5),
            ];
            let mut points = vec![right(0.0, 0.0)];
            if n > 1 {
                shapes.extend([l(-3.0, 0.0, -5.0, 0.0)]);
                points.push(left(-5.0, 0.0));
            }
            if n > 2 {
                shapes.push(l(-5.0, 0.0, -5.0, 5.0));
                points.push(up(-5.0, 5.0));
            }
            return Some(Drawn {
                letters: "X",
                shapes,
                points,
                labels,
            });
        }
        "Container sheath" => (
            "W",
            // The third lead reaches the inner wall.
            Open(5.0, -2.5),
            vec![
                shape(&[(-5.0, 4.0), (-5.0, -4.0), (5.0, -4.0), (5.0, 4.0)], false),
                shape(&[(-3.5, 4.0), (-3.5, -2.5), (3.5, -2.5), (3.5, 4.0)], false),
                line(-5.0, 4.0, -3.5, 4.0),
                line(3.5, 4.0, 5.0, 4.0),
            ],
        ),
        "Container pipe coil" => (
            "W",
            Open(4.0, 1.8),
            vec![shape(
                &[
                    (-4.0, 0.0),
                    (-3.0, 1.8),
                    (-2.0, -1.8),
                    (-1.0, 1.8),
                    (0.0, -1.8),
                    (0.0, 1.8),
                    (1.0, -1.8),
                    (2.0, 1.8),
                    (3.0, -1.8),
                    (4.0, 0.0),
                ],
                false,
            )],
        ),
        "Heat exchanger" => ("W", Round, vec![zig(0.0)]),
        "Cooler" => {
            if has("tower") {
                (
                    "W",
                    Open(3.25, 4.0),
                    vec![
                        shape(&[(-4.0, -4.0), (-2.5, 4.0), (2.5, 4.0), (4.0, -4.0)], true),
                        line(-3.25, 0.0, 3.25, 0.0),
                    ],
                )
            } else {
                let mut v = vec![zig(0.0)];
                v.extend(pointer((-2.5, -2.5), (2.5, 3.0)));
                ("W", Round, v)
            }
        }
        "Steam boiler" => (
            "D",
            Box,
            vec![
                line(-4.0, 1.0, 4.0, 1.0),
                shape(&[(-2.0, -4.0), (0.0, -1.0), (2.0, -4.0)], false),
            ],
        ),
        "Evaporator" => (
            "W",
            Box,
            vec![
                zig(-1.0),
                circle(X - 2.0, 3.0, 0.5),
                circle(X + 0.8, 2.6, 0.5),
                circle(X + 2.4, 3.2, 0.5),
            ],
        ),
        "Furnace" => (
            "D",
            Box,
            vec![shape(
                &[
                    (-2.0, -3.0),
                    (-2.4, 0.0),
                    (-1.0, -0.8),
                    (0.0, 3.0),
                    (1.0, -0.8),
                    (2.4, 0.0),
                    (2.0, -3.0),
                ],
                true,
            )],
        ),
        "Dryer" => {
            let mut v = vec![line(-4.0, -1.5, 4.0, -1.5)];
            for x in [-2.0, 0.0, 2.0] {
                v.extend(pointer((x, -1.0), (x, 3.0)));
            }
            ("T", Box, v)
        }
        "Filter" => (
            "F",
            Box,
            (0..4)
                .map(|k| {
                    let y = 3.6 - 2.0 * f64::from(k);
                    line(0.0, y, 0.0, y - 1.2)
                })
                .collect(),
        ),
        "Separator" => (
            "F",
            Open(4.0, 4.0),
            vec![shape(
                &[
                    (-4.0, 4.0),
                    (4.0, 4.0),
                    (4.0, 0.0),
                    (0.0, -5.0),
                    (-4.0, 0.0),
                ],
                true,
            )],
        ),
        "Strainer" => (
            "F",
            Box,
            (0..5)
                .map(|k| {
                    let a = -4.0 + 1.7 * f64::from(k);
                    line(
                        a,
                        -3.0 + 1.3 * f64::from(k),
                        a + 1.0,
                        -2.2 + 1.3 * f64::from(k),
                    )
                })
                .collect(),
        ),
        "Mixer" => (
            "R",
            Box,
            vec![
                line(-4.0, -4.0, 4.0, 4.0),
                line(-4.0, 4.0, 4.0, -4.0),
                circle(X, 0.0, 1.2),
            ],
        ),
        "Stirrer" => (
            "R",
            Box,
            vec![
                line(0.0, 4.0, 0.0, -2.0),
                shape(
                    &[(-2.8, -1.0), (-2.8, -3.0), (2.8, -1.0), (2.8, -3.0)],
                    true,
                ),
            ],
        ),
        "Kneader" => (
            "R",
            Box,
            vec![
                circle(X - 1.7, 0.0, 1.7),
                circle(X + 1.7, 0.0, 1.7),
                line(-2.9, -1.2, -0.5, 1.2),
                line(0.5, -1.2, 2.9, 1.2),
            ],
        ),
        "Pump" => (
            "P",
            Round,
            vec![shape(&[(-2.0, 3.46), (4.0, 0.0), (-2.0, -3.46)], false)],
        ),
        "Air compressor" => {
            labels.push(super::label("L", X - 1.8, 0.0, 2.0));
            (
                "V",
                Round,
                vec![line(-2.4, 3.2, 3.7, 1.5), line(-2.4, -3.2, 3.7, -1.5)],
            )
        }
        "Compressor" => (
            "V",
            Round,
            vec![line(-2.4, 3.2, 3.7, 1.5), line(-2.4, -3.2, 3.7, -1.5)],
        ),
        "Vacuum pump" => (
            "V",
            Round,
            vec![
                line(-3.7, 1.5, 2.4, 3.2),
                line(-3.7, -1.5, 2.4, -3.2),
                shape(&[(-1.0, 1.2), (1.0, 0.0), (-1.0, -1.2)], false),
            ],
        ),
        "Ventilator" => (
            "V",
            Round,
            vec![
                circle(X, 0.0, 0.5),
                Shape::Ellipse {
                    center: seized_geom::pt(X, 2.0),
                    rx: 0.8,
                    ry: 1.5,
                    angle: 0.0,
                },
                Shape::Ellipse {
                    center: seized_geom::pt(X, -2.0),
                    rx: 0.8,
                    ry: 1.5,
                    angle: 0.0,
                },
            ],
        ),
        "Lifter" => {
            let mut v = vec![circle(X, 2.6, 1.0), circle(X, -2.6, 1.0)];
            v.extend([line(-1.0, 2.6, -1.0, -2.6), line(1.0, 2.6, 1.0, -2.6)]);
            v.extend(pointer((2.6, -2.0), (2.6, 2.0)));
            ("H", Box, v)
        }
        "Conveyor" => (
            "H",
            Open(4.6, 1.2),
            vec![
                circle(X - 3.4, 0.0, 1.2),
                circle(X + 3.4, 0.0, 1.2),
                line(-3.4, 1.2, 3.4, 1.2),
                line(-3.4, -1.2, 3.4, -1.2),
            ],
        ),
        "Transporter" => (
            "H",
            Open(4.0, 2.5),
            vec![
                rect(X - 4.0, -1.2, 8.0, 3.7),
                circle(X - 2.4, -2.2, 1.0),
                circle(X + 2.4, -2.2, 1.0),
            ],
        ),
        "Scale" => (
            "G",
            Box,
            vec![
                shape(&[(-1.5, -4.0), (0.0, -1.0), (1.5, -4.0)], false),
                line(-3.0, -1.0, 3.0, -1.0),
                arc(X, -1.0, 2.6, 0.0, 180.0),
                line(0.0, -1.0, 1.2, 0.9),
            ],
        ),
        "Measurement system" => {
            let mut v = pointer((-1.6, -1.8), (1.8, 1.8));
            v.push(circle(X, 0.0, 3.0));
            ("G", Box, v)
        }
        "Engine" => {
            labels.push(super::label("M", X, 0.0, 3.0));
            ("M", Round, vec![])
        }
        "Shut-off control valve" => ("XV", Open(5.0, 0.0), body(2)),
        "Three-way valve" => ("XV", Open(5.0, 5.0), body(3)),
        "Four-way fitting" => ("XV", Open(5.0, 5.0), body(4)),
        "Check control valve" => {
            let v = if has("flap") {
                let mut v = flap();
                v.remove(2);
                v.push(line(0.0, 0.0, 3.0, -2.2));
                v
            } else if has("non-return") {
                vec![
                    shape(&[(-5.0, 2.5), (-5.0, -2.5), (5.0, 2.5), (5.0, -2.5)], false),
                    circle(X - 5.0, 2.5, 0.4),
                ]
            } else {
                let mut v = bowtie();
                v.push(line(1.0, 3.0, 1.0, -3.0));
                v
            };
            ("XV", Open(5.0, 0.0), v)
        }
        "Safety control valve" => {
            let mut v = body(2);
            v.retain(|s| *s != line(0.0, 0.0, 0.0, 3.5) && *s != line(-1.5, 3.5, 1.5, 3.5));
            // Loaded by a spring.
            v.push(shape(
                &[
                    (0.0, 0.0),
                    (0.0, 1.8),
                    (-1.0, 2.3),
                    (1.0, 3.1),
                    (-1.0, 3.9),
                    (0.0, 4.4),
                ],
                false,
            ));
            ("SV", Open(5.0, 4.4), v)
        }
        "Control fitting" => {
            let mut v = body(2);
            v.retain(|s| *s != line(-1.5, 3.5, 1.5, 3.5));
            // Its actuator's diaphragm.
            v.extend([line(0.0, 0.0, 0.0, 3.0), arc(X, 3.0, 1.9, 0.0, 180.0)]);
            v.push(line(-1.9, 3.0, 1.9, 3.0));
            ("CV", Open(5.0, 4.9), v)
        }
        "Pipeline parts" => {
            let (h, v) = pipeline_part(name, n);
            let v: Vec<Shape> = v;
            ("R", Open(h, if n > 2 { 1.2 } else { 2.0 }), v)
        }
        "Crusher" => (
            "Z",
            Round,
            vec![line(-2.0, 2.0, 2.0, -2.0), line(-2.0, -2.0, 2.0, 2.0)],
        ),
        "Former" => {
            let mut v = vec![line(-2.5, -2.5, 2.5, -2.5), rect(X - 1.8, -0.5, 3.6, 1.2)];
            if has("press") {
                v.extend(pointer((0.0, 3.6), (0.0, 0.8)));
            } else {
                v.push(line(-1.8, -1.6, 1.8, -1.6));
            }
            ("Z", Box, v)
        }
        "Metering hopper" => (
            "Z",
            Open(1.86, 4.0),
            vec![
                shape(&[(-4.0, 4.0), (4.0, 4.0), (1.0, -1.6), (-1.0, -1.6)], true),
                circle(X, -2.8, 1.2),
                line(-1.2, -2.8, 1.2, -2.8),
            ],
        ),
        "Sifter" => (
            "Z",
            Box,
            (0..4)
                .map(|k| {
                    let a = -3.8 + 2.0 * f64::from(k);
                    line(
                        a,
                        1.6 - 0.8 * f64::from(k),
                        a + 1.2,
                        1.1 - 0.8 * f64::from(k),
                    )
                })
                .collect(),
        ),
        "Sorter" => {
            let mut v = pointer((-3.5, 0.0), (3.0, 2.8));
            v.extend(pointer((-3.5, 0.0), (3.0, -2.8)));
            ("Z", Box, v)
        }
        "Centrifuge" => (
            "Z",
            Round,
            vec![
                shape(&[(-2.0, 1.8), (-2.0, -1.8), (2.0, -1.8), (2.0, 1.8)], false),
                line(0.0, -1.8, 0.0, -4.0),
            ],
        ),
        "Suspension" => (
            "U",
            Open(1.0, 3.0),
            vec![
                shape(
                    &[
                        (0.0, 3.0),
                        (-1.0, 2.2),
                        (1.0, 1.2),
                        (-1.0, 0.2),
                        (0.0, -0.6),
                    ],
                    false,
                ),
                arc(X, -2.0, 1.4, 180.0, 180.0),
                line(0.0, -0.6, 0.0, -2.0),
            ],
        ),
        "Chimney" => (
            "U",
            Open(2.0, 5.0),
            vec![shape(
                &[(-2.0, -5.0), (-1.2, 5.0), (1.2, 5.0), (2.0, -5.0)],
                true,
            )],
        ),
        "Electrolysis cell" => {
            labels.extend([
                super::label("+", X - 2.6, 2.6, 1.8),
                super::label("-", X + 2.6, 2.6, 1.8),
            ]);
            (
                "U",
                Box,
                vec![line(-1.2, 4.0, -1.2, -2.5), line(1.2, 4.0, 1.2, -2.5)],
            )
        }
        "Extraction hood" => (
            "U",
            Open(2.6, 2.0),
            vec![shape(
                &[(-4.0, -2.0), (-1.2, 2.0), (1.2, 2.0), (4.0, -2.0)],
                true,
            )],
        ),
        "Other" => ("U", Box, vec![]),
        "Device connection point (process engineering)" => {
            let d = device_point(def, Some("P"));
            // On this library's grid: 5 and 10 mm instead of 4 and 8.
            let scale = 1.25;
            let t = seized_geom::Transform::scale(scale, seized_geom::pt(0.0, 0.0));
            return Some(Drawn {
                letters: "X",
                shapes: d.shapes.iter().map(|s| s.transform(&t)).collect(),
                points: d
                    .points
                    .iter()
                    .map(|p| PlacedPoint {
                        at: t.apply(p.at),
                        ..*p
                    })
                    .collect(),
                labels: d
                    .labels
                    .iter()
                    .map(|x| Label {
                        at: t.apply(x.at),
                        ..x.clone()
                    })
                    .collect(),
            });
        }
        "Connection splicer / line connector" => {
            let (h, v) = pipeline_part(name, 2);
            match n {
                2 if name.starts_with("Line") => {
                    ("X", Open(0.8, 0.8), vec![rect(X - 0.8, -0.8, 1.6, 1.6)])
                }
                2 => ("X", Open(h, 2.0), v),
                _ => ("X", Open(0.8, 0.8), vec![circle(X, 0.0, 0.8)]),
            }
        }
        "Accessories" => ("X", Open(2.0, 2.0), vec![rect(X - 2.0, -2.0, 4.0, 4.0)]),
        _ => return None,
    };
    let (h, v, outline) = match frame {
        Round => (4.0, 4.0, Some(circle(X, 0.0, 4.0))),
        Box => (4.0, 4.0, Some(rect(X - 4.0, -4.0, 8.0, 8.0))),
        Open(h, v) => (h, v, None),
    };
    let (mut shapes, mut points) = ports(n, h, v);
    shapes.extend(outline);
    shapes.extend(inside);
    // A lead of no length is no line.
    shapes.retain(|s| !matches!(s, Shape::Line { a, b } if a == b));
    if n == 1 {
        // Its only point is its insertion point.
        let t = seized_geom::Transform::translate(seized_geom::pt(-X, -5.0));
        shapes = shapes.iter().map(|s| s.transform(&t)).collect();
        for p in &mut points {
            p.at = t.apply(p.at);
        }
        for x in &mut labels {
            x.at = t.apply(x.at);
        }
    }
    Some(Drawn {
        letters,
        shapes,
        points,
        labels,
    })
}

/// A part of a pipeline between its leads: half its width and its shapes. One with a single
/// point ends the pipe that comes from above.
fn pipeline_part(name: &str, n: usize) -> (f64, Vec<Shape>) {
    let line = |a: f64, b: f64, c: f64, d: f64| l(X + a, b, X + c, d);
    let shape = |p: &[(f64, f64)], closed: bool| {
        let p: Vec<(f64, f64)> = p.iter().map(|(x, y)| (X + x, *y)).collect();
        poly(&p, closed)
    };
    let has = |t: &str| name.starts_with(t);
    if n == 1 {
        let v = match () {
            _ if has("Throttle") => vec![
                line(0.0, 2.0, 0.0, 0.6),
                line(-2.0, 0.6, -0.5, 0.6),
                line(0.5, 0.6, 2.0, 0.6),
            ],
            _ if has("Dummy") => vec![
                line(0.0, 2.0, 0.0, 0.8),
                line(-2.0, 0.8, 2.0, 0.8),
                line(-2.0, 0.2, 2.0, 0.2),
            ],
            _ if has("Funnel") => vec![shape(&[(-2.5, -1.0), (0.0, 2.0), (2.5, -1.0)], false)],
            _ if has("Outlet") => arrow((X, 2.0), (X, -2.0)),
            _ if has("Silencer") => vec![
                rect(X - 1.5, -2.0, 3.0, 4.0),
                line(-1.5, 0.7, 1.5, 0.7),
                line(-1.5, -0.7, 1.5, -0.7),
            ],
            _ => vec![rect(X - 2.0, -2.0, 4.0, 4.0)],
        };
        return (2.0, v);
    }
    match () {
        _ if has("Sight") => (
            2.0,
            vec![rect(X - 2.0, -2.0, 4.0, 4.0), circle(X, 0.0, 1.4)],
        ),
        _ if has("Silencer") => (
            3.0,
            vec![
                rect(X - 3.0, -1.6, 6.0, 3.2),
                line(-1.0, 1.6, -1.0, -1.6),
                line(1.0, 1.6, 1.0, -1.6),
            ],
        ),
        _ if has("Mixing") => (
            3.0,
            vec![shape(
                &[
                    (-3.0, 1.8),
                    (0.0, 0.6),
                    (3.0, 1.8),
                    (3.0, -1.8),
                    (0.0, -0.6),
                    (-3.0, -1.8),
                ],
                true,
            )],
        ),
        _ if has("Dirt") => (
            2.5,
            vec![
                line(-2.5, 0.0, 2.5, 0.0),
                shape(&[(-1.0, 0.0), (1.0, -3.0), (2.4, -2.0), (0.8, 0.0)], false),
            ],
        ),
        _ if has("Condensate") => (
            2.0,
            vec![circle(X, 0.0, 2.0), line(-1.41, -1.41, 1.41, 1.41)],
        ),
        _ if has("Flange") => (
            0.5,
            vec![line(-0.5, 1.8, -0.5, -1.8), line(0.5, 1.8, 0.5, -1.8)],
        ),
        _ if has("Reducer") => (
            2.0,
            vec![shape(
                &[(-2.0, 1.8), (2.0, 0.9), (2.0, -0.9), (-2.0, -1.8)],
                true,
            )],
        ),
        _ if has("Coupling") => (
            1.2,
            vec![
                shape(
                    &[(-0.4, 1.6), (-1.2, 1.6), (-1.2, -1.6), (-0.4, -1.6)],
                    false,
                ),
                shape(&[(0.4, 1.6), (1.2, 1.6), (1.2, -1.6), (0.4, -1.6)], false),
            ],
        ),
        _ if has("Compensator") => (
            2.0,
            vec![
                shape(
                    &[(-2.0, 1.0), (-1.0, 2.0), (0.0, 1.0), (1.0, 2.0), (2.0, 1.0)],
                    false,
                ),
                shape(
                    &[
                        (-2.0, -1.0),
                        (-1.0, -2.0),
                        (0.0, -1.0),
                        (1.0, -2.0),
                        (2.0, -1.0),
                    ],
                    false,
                ),
                line(-2.0, 1.0, -2.0, -1.0),
                line(2.0, 1.0, 2.0, -1.0),
            ],
        ),
        _ if has("Siphon") => (
            2.0,
            vec![shape(
                &[
                    (-2.0, 0.0),
                    (-2.0, -2.6),
                    (0.0, -2.6),
                    (0.0, 1.6),
                    (2.0, 1.6),
                    (2.0, 0.0),
                ],
                false,
            )],
        ),
        _ => (2.0, vec![rect(X - 2.0, -1.2, 4.0, 2.4)]),
    }
}
