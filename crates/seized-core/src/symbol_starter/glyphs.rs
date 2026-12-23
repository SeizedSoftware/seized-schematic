//! The parts symbols are composed of: contacts, drives, boxes and marks, in the hand of each
//! standard. Vertical, on the 4 mm grid, as the starter symbols are drawn.

use super::{Drawing, Standard, arc, circle, down, l, label, poly, rect, up};
use crate::symbol::Label;
use seized_geom::Shape;

/// Distance of neighbouring poles and points.
pub(super) const PITCH: f64 = 4.0;

/// How a contact rests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Rest {
    Open,
    Closed,
}

/// Two short leads at `x` between y 0 and -8, ending at `top` and `bottom`.
pub(super) fn pole(x: f64, top: f64, bottom: f64) -> Vec<Shape> {
    vec![l(x, 0.0, x, top), l(x, bottom, x, -8.0)]
}

/// A contact between (x, 0) and (x, -8).
pub(super) fn contact(std: Standard, rest: Rest, x: f64) -> Vec<Shape> {
    if std == Standard::Nfpa {
        let mut v = pole(x, -3.2, -4.8);
        v.extend([
            l(x - 1.5, -3.2, x + 1.5, -3.2),
            l(x - 1.5, -4.8, x + 1.5, -4.8),
        ]);
        if rest == Rest::Closed {
            v.push(l(x - 1.5, -6.0, x + 1.5, -2.0));
        }
        return v;
    }
    let mut v = pole(x, -2.0, -6.0);
    match rest {
        Rest::Open => v.push(l(x, -6.0, x - 2.0, -2.5)),
        Rest::Closed => v.extend([l(x, -2.0, x + 2.0, -2.0), l(x, -6.0, x + 2.4, -1.6)]),
    }
    v
}

/// The x where a drive reaches the contact at `x`, at y -4.2.
pub(super) fn reach(std: Standard, rest: Rest, x: f64) -> f64 {
    match (std, rest) {
        (Standard::Nfpa, _) => x - 1.5,
        (_, Rest::Open) => x - 1.0,
        (_, Rest::Closed) => x + 1.1,
    }
}

/// A change-over contact: point 1 the common one below, 2 the resting and 3 the working
/// contact above, as in the starter library.
pub(super) fn change_over(x: f64) -> Vec<Shape> {
    vec![
        l(x, -8.0, x, -6.0),
        l(x, 0.0, x, -2.0),
        l(x + 4.0, 0.0, x + 4.0, -2.0),
        l(x + 4.0, -2.0, x + 2.0, -2.0),
        l(x, -6.0, x + 2.5, -2.0),
    ]
}

/// What works a contact, or how it moves; drawn left of the leftmost contact.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Drive {
    None,
    Pushbutton,
    /// A pushbutton that stays in its position.
    Latching,
    /// A mushroom-head pushbutton that stays pressed.
    Emergency,
    Turned,
    Key,
    Limit,
    /// A limit switch forced open by its cam.
    PositiveLimit,
    Proximity,
    Light,
    /// A sensor's measured quantity by its letter.
    Quantity(&'static str),
    Thermal,
    DelayedClosing,
    DelayedOpening,
    DelayedBoth,
    Leading,
    Lagging,
    LeadingAndLagging,
    PassingRight,
    PassingLeft,
    PassingBoth,
    SpringReturn,
    Letters(&'static str),
}

/// The drive's drawing up to the contact at `end`, and how far left it goes.
pub(super) fn drive(d: Drive, end: f64) -> (Vec<Shape>, Vec<Label>, f64) {
    let y = -4.2;
    let link = |from: f64| l(from, y, end, y);
    let none = Vec::new;
    let cap = poly(
        &[(-6.0, -3.0), (-5.0, -3.0), (-5.0, -5.4), (-6.0, -5.4)],
        false,
    );
    // The movement is slowed towards the arc's centre: `(` going right, `)` going left.
    let slow = |right: bool| {
        if right {
            arc(-3.0, y, 1.4, 90.0, 180.0)
        } else {
            arc(-5.4, y, 1.4, -90.0, 180.0)
        }
    };
    let rail = |x: f64| [l(x, y + 0.3, end, y + 0.3), l(x, y - 0.3, end, y - 0.3)];
    let chevron = |x: f64, right: bool| {
        let d = if right { -0.8 } else { 0.8 };
        poly(&[(x + d, y + 1.0), (x, y), (x + d, y - 1.0)], false)
    };
    // A detent: the notch that holds a position.
    let detent = poly(&[(-3.6, y), (-3.1, y - 0.9), (-2.6, y)], false);
    match d {
        Drive::None => (none(), vec![], -1.0),
        Drive::Pushbutton => (vec![link(-5.0), cap], vec![], -6.0),
        Drive::Latching => (vec![link(-5.0), cap, detent], vec![], -6.0),
        Drive::Emergency => (
            vec![
                link(-5.0),
                l(-5.0, -2.6, -5.0, -5.8),
                arc(-5.0, y, 1.6, 90.0, 180.0),
                detent,
            ],
            vec![],
            -6.6,
        ),
        Drive::Turned => (
            vec![
                link(-5.0),
                poly(
                    &[(-6.0, -3.0), (-5.0, -3.0), (-5.0, -5.4), (-4.0, -5.4)],
                    false,
                ),
            ],
            vec![],
            -6.0,
        ),
        Drive::Key => (
            vec![
                link(-5.0),
                circle(-5.0, y + 0.8, 0.8),
                rect(-5.4, y - 1.2, 0.8, 1.2),
            ],
            vec![],
            -5.8,
        ),
        Drive::Limit => (
            vec![
                link(-3.0),
                poly(&[(-3.0, y + 1.0), (-3.0, y - 1.0), (-5.0, y)], true),
            ],
            vec![],
            -5.0,
        ),
        Drive::PositiveLimit => (
            vec![
                link(-3.0),
                poly(&[(-3.0, y + 1.0), (-3.0, y - 1.0), (-5.0, y)], true),
                // The arrow in a circle: opening is forced.
                circle(-4.0, -6.6, 1.0),
                l(-4.6, -6.6, -3.4, -6.6),
                poly(&[(-3.8, -6.2), (-3.4, -6.6), (-3.8, -7.0)], false),
            ],
            vec![],
            -5.2,
        ),
        Drive::Proximity => (
            vec![
                link(-3.0),
                poly(
                    &[(-4.6, y + 1.6), (-6.2, y), (-4.6, y - 1.6), (-3.0, y)],
                    true,
                ),
            ],
            vec![],
            -6.2,
        ),
        Drive::Light => (
            vec![
                link(-3.5),
                rect(-5.5, y - 1.0, 2.0, 2.0),
                l(-8.0, y + 1.6, -6.0, y + 0.6),
                poly(&[(-6.7, y + 1.4), (-6.0, y + 0.6), (-7.0, y + 0.6)], false),
                l(-8.0, y + 0.2, -6.0, y - 0.8),
                poly(&[(-6.7, y), (-6.0, y - 0.8), (-7.0, y - 0.8)], false),
            ],
            vec![],
            -8.0,
        ),
        Drive::Quantity(t) | Drive::Letters(t) => {
            let w = (t.chars().count() as f64 * 1.4 + 0.6).max(3.0);
            (
                vec![link(-3.5), rect(-3.5 - w, y - 1.5, w, 3.0)],
                vec![label(t, -3.5 - w / 2.0, y, 1.8)],
                -3.5 - w,
            )
        }
        Drive::Thermal => (
            vec![
                link(-3.5),
                poly(
                    &[
                        (-6.0, y),
                        (-5.4, y),
                        (-5.4, y + 1.2),
                        (-4.1, y + 1.2),
                        (-4.1, y),
                        (-3.5, y),
                    ],
                    false,
                ),
            ],
            vec![],
            -6.0,
        ),
        Drive::DelayedClosing => {
            let mut v = vec![slow(true)];
            v.extend(rail(-4.3));
            (v, vec![], -4.6)
        }
        Drive::DelayedOpening => {
            let mut v = vec![slow(false)];
            v.extend(rail(-4.1));
            (v, vec![], -5.4)
        }
        Drive::DelayedBoth => {
            let mut v = vec![slow(true), slow(false)];
            v.extend(rail(-4.1));
            (v, vec![], -5.4)
        }
        Drive::Leading => (
            vec![
                link(-3.0),
                poly(&[(-3.0, y), (-3.0, y + 1.6), (-4.0, y + 1.6)], false),
            ],
            vec![],
            -4.0,
        ),
        Drive::Lagging => (
            vec![
                link(-3.0),
                poly(&[(-3.0, y), (-3.0, y - 1.6), (-4.0, y - 1.6)], false),
            ],
            vec![],
            -4.0,
        ),
        Drive::LeadingAndLagging => (
            vec![
                link(-3.0),
                poly(
                    &[
                        (-4.0, y + 1.6),
                        (-3.0, y + 1.6),
                        (-3.0, y - 1.6),
                        (-4.0, y - 1.6),
                    ],
                    false,
                ),
            ],
            vec![],
            -4.0,
        ),
        Drive::PassingRight => (vec![link(-4.0), chevron(-3.0, true)], vec![], -4.0),
        Drive::PassingLeft => (vec![link(-4.0), chevron(-3.8, false)], vec![], -4.0),
        Drive::PassingBoth => (
            vec![link(-5.0), chevron(-3.0, true), chevron(-4.6, false)],
            vec![],
            -5.0,
        ),
        Drive::SpringReturn => (
            vec![
                link(-3.0),
                poly(&[(-3.0, y + 0.9), (-3.0, y - 0.9), (-4.6, y)], true),
                l(-4.6, y + 0.9, -4.6, y - 0.9),
            ],
            vec![],
            -4.6,
        ),
    }
}

/// One contact per entry of `rests` side by side, linked and worked by `d`. Point order:
/// above then below, pole by pole.
pub(super) fn contacts(std: Standard, rests: &[Rest], d: Drive) -> Drawing {
    poles(
        std,
        rests,
        d,
        |rest, x| contact(std, rest, x),
        |_| Vec::new(),
    )
}

/// As [`contacts`], each pole drawn by `one` with `extra` over it.
pub(super) fn poles(
    std: Standard,
    rests: &[Rest],
    d: Drive,
    one: impl Fn(Rest, f64) -> Vec<Shape>,
    extra: impl Fn(f64) -> Vec<Shape>,
) -> Drawing {
    let mut shapes = Vec::new();
    let mut points = Vec::new();
    let mut last = 0.0;
    for (k, rest) in rests.iter().enumerate() {
        let x = k as f64 * PITCH;
        shapes.extend(one(*rest, x));
        shapes.extend(extra(x));
        points.extend([up(x, 0.0), down(x, -8.0)]);
        last = x;
    }
    let first = reach(std, rests[0], 0.0);
    if rests.len() > 1 {
        let to = reach(std, rests[rests.len() - 1], last);
        shapes.push(l(first, -4.2, to, -4.2));
    }
    let (s, labels, left) = drive(d, first);
    shapes.extend(s);
    let right = last
        + if rests.last() == Some(&Rest::Closed) {
            3.0
        } else {
            2.0
        };
    Drawing::new(shapes, points)
        .labels(labels)
        .texts_at(left.min(-3.0) - 1.0, right.max(4.0))
}

/// The plain two-point pole of a device drawn by `one` at each x.
pub(super) fn devices(n: usize, one: impl Fn(f64) -> Vec<Shape>) -> Drawing {
    let mut shapes = Vec::new();
    let mut points = Vec::new();
    for k in 0..n {
        let x = k as f64 * PITCH;
        shapes.extend(one(x));
        points.extend([up(x, 0.0), down(x, -8.0)]);
    }
    Drawing::new(shapes, points).texts_at(-4.0, (n as f64 - 1.0) * PITCH + 4.0)
}

/// A box with `top` points above and `bottom` points below, each 4 mm apart from x 0, points
/// in that order. Its drawing area is the box from y -2 to -10.
pub(super) fn block(top: usize, bottom: usize) -> Boxed {
    let width = (top.max(bottom).max(2) as f64 - 1.0) * PITCH + 4.0;
    let mut shapes = vec![rect(-2.0, -10.0, width, 8.0)];
    let mut points = Vec::new();
    for k in 0..top {
        let x = k as f64 * PITCH;
        shapes.push(l(x, 0.0, x, -2.0));
        points.push(up(x, 0.0));
    }
    for k in 0..bottom {
        let x = k as f64 * PITCH;
        shapes.push(l(x, -10.0, x, -12.0));
        points.push(down(x, -12.0));
    }
    Boxed {
        shapes,
        labels: Vec::new(),
        points,
        width,
    }
}

/// A box being filled in.
pub(super) struct Boxed {
    pub(super) shapes: Vec<Shape>,
    pub(super) labels: Vec<Label>,
    points: Vec<crate::symbol::PlacedPoint>,
    pub(super) width: f64,
}

impl Boxed {
    /// The x of its middle.
    pub(super) fn middle(&self) -> f64 {
        self.width / 2.0 - 2.0
    }

    /// A text in its middle.
    pub(super) fn text(mut self, t: &str) -> Boxed {
        let size = if t.chars().count() > 3 { 2.0 } else { 2.5 };
        self.labels.push(label(t, self.middle(), -6.0, size));
        self
    }

    /// A converter's diagonal with what goes in above and what comes out below it.
    pub(super) fn converts(mut self, from: &str, to: &str) -> Boxed {
        let (a, b) = (-2.0, self.width - 2.0);
        self.shapes.push(l(a, -10.0, b, -2.0));
        self.labels
            .push(label(from, a + self.width * 0.3, -3.8, 1.8));
        self.labels.push(label(to, a + self.width * 0.7, -8.2, 1.8));
        self
    }

    pub(super) fn with(mut self, shapes: impl IntoIterator<Item = Shape>) -> Boxed {
        self.shapes.extend(shapes);
        self
    }

    /// Marks point `k` (from 0) as the protective conductor's.
    pub(super) fn earthed(mut self, k: usize) -> Boxed {
        if let Some(p) = self.points.get(k) {
            let y = if p.at.y == 0.0 { -3.0 } else { -9.0 };
            self.labels.push(label("PE", p.at.x, y, 1.4));
        }
        self
    }

    pub(super) fn done(self) -> Drawing {
        // 2 mm clear of the box: in a turned variant the texts lie along its side.
        let right = self.width;
        Drawing::new(self.shapes, self.points)
            .labels(self.labels)
            .texts_at(-4.0, right)
    }
}

/// The earth sign hanging right of (x, y).
pub(super) fn earth(x: f64, y: f64) -> Vec<Shape> {
    vec![
        l(x, y, x + 1.6, y),
        l(x + 1.6, y + 1.0, x + 1.6, y - 1.0),
        l(x + 2.1, y + 0.6, x + 2.1, y - 0.6),
        l(x + 2.6, y + 0.2, x + 2.6, y - 0.2),
    ]
}

/// A zigzag between (x, top) and (x, bottom): a resistor, or a spring.
pub(super) fn zigzag(x: f64, top: f64, bottom: f64, teeth: usize) -> Shape {
    let step = (bottom - top) / teeth as f64;
    let mut p = vec![(x, top)];
    for k in 0..teeth {
        let side = if k % 2 == 0 { 1.0 } else { -1.0 };
        p.push((x + side, top + step * (k as f64 + 0.5)));
    }
    p.push((x, bottom));
    poly(&p, false)
}

/// An arrow from `a` to `b` with an open head.
pub(super) fn arrow(a: (f64, f64), b: (f64, f64)) -> Vec<Shape> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = dx.hypot(dy);
    let (ux, uy) = (dx / len, dy / len);
    let head = 1.0f64.min(len / 2.0);
    let wing = |s: f64| {
        (
            b.0 - ux * head - uy * head * 0.45 * s,
            b.1 - uy * head + ux * head * 0.45 * s,
        )
    };
    vec![
        l(a.0, a.1, b.0, b.1),
        poly(&[wing(1.0), b, wing(-1.0)], false),
    ]
}

/// `n` half circles right of x from `top` down: a winding.
pub(super) fn winding(x: f64, top: f64, n: usize, right: bool) -> Vec<Shape> {
    (0..n)
        .map(|k| {
            let (start, sweep) = if right { (-90.0, 180.0) } else { (90.0, 180.0) };
            arc(x, top - 1.0 - 2.0 * k as f64, 1.0, start, sweep)
        })
        .collect()
}

/// A machine's or instrument's circle with `top` points above and `bottom` below: 4 mm
/// apart, the circle around their middle.
pub(super) fn round(top: usize, bottom: usize) -> Drawing {
    let middle = (top.max(bottom).max(1) as f64 - 1.0) * PITCH / 2.0;
    let r = 4.0;
    let mut shapes = vec![circle(middle, -8.0, r)];
    let mut points = Vec::new();
    let mut lead = |k: usize, above: bool| {
        let x = k as f64 * PITCH;
        let dx = x - middle;
        let sign = if above { 1.0 } else { -1.0 };
        let end = if above { 0.0 } else { -16.0 };
        if dx.abs() < r - 0.5 {
            let y = -8.0 + sign * (r * r - dx * dx).sqrt();
            shapes.push(l(x, end, x, y));
        } else {
            // Too far out to meet the circle from straight above: bent towards its middle.
            let bend = -8.0 + sign * 5.5;
            let d = dx.hypot(5.5);
            shapes.push(poly(
                &[
                    (x, end),
                    (x, bend),
                    (middle + dx / d * r, -8.0 + sign * 5.5 / d * r),
                ],
                false,
            ));
        }
        points.push(if above { up(x, 0.0) } else { down(x, -16.0) });
    };
    for k in 0..top {
        lead(k, true);
    }
    for k in 0..bottom {
        lead(k, false);
    }
    let right = (middle * 2.0).max(middle + r) + 2.0;
    Drawing::new(shapes, points).texts_at((middle - r).min(0.0) - 2.0, right)
}
