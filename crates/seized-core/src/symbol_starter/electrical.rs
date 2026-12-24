//! The electrical symbols of the catalogue (ADR-0232): one drawing per function definition,
//! after IEC 60617 in the hand of each standard.

use super::glyphs::*;
use super::{
    Drawing, Standard, arc, at, breaker_cross, circle, down, l, label, no_blade, poly, rect, up,
};
use crate::function_definitions::{Definition, Points, ReportRole};
use crate::symbol::{Direction, Label};
use seized_geom::Shape;

/// The point count a symbol of `def` has: a variable definition is drawn with a usual one.
fn count(def: &Definition, variable: usize) -> usize {
    match &def.points {
        Points::Fixed(p) => p.len(),
        Points::Variable { .. } => variable,
    }
}

/// The device identifier letter and the drawing of `def`; none for a definition of a
/// category this module does not know.
pub(super) fn draw(def: &Definition, std: Standard) -> Option<(&'static str, Drawing)> {
    let name = def.name();
    let has = |t: &str| name.contains(t);
    Some(match def.path[2].as_str() {
        "Terminal" | "Isolating terminal" => ("X", terminal(def)),
        "Pin" => ("X", pin(def)),
        "Female receptacle" => ("X", receptacle(def)),
        "Terminal strip definition" | "Plug definition" => {
            let mut v = vec![rect(-5.0, -2.0, 10.0, 4.0)];
            if def.report == ReportRole::Plug {
                v.push(l(-5.0, 0.0, 5.0, 0.0));
                if !has("female pins") || has("male and") {
                    v.push(rect(-3.0, 0.4, 0.8, 1.2));
                }
                if has("female") {
                    v.push(arc(2.5, -1.4, 1.0, 0.0, 180.0));
                }
            }
            ("X", Drawing::new(v, Vec::new()).texts_at(-6.0, 6.0))
        }
        // CAB-071: definitions placed as symbols, a bundle of wires tied together.
        "Wire harness" | "Cable unit" => {
            let mut v = vec![rect(-5.0, -2.0, 10.0, 4.0)];
            v.extend([1.0, 0.0, -1.0].map(|y| l(-4.0, y, 4.0, y)));
            if def.path[2] == "Cable unit" {
                v.push(circle(0.0, 0.0, 1.6));
            } else {
                v.extend([-1.5, 1.5].map(|x| l(x, -1.4, x, 1.4)));
            }
            ("W", Drawing::new(v, Vec::new()).texts_at(-6.0, 6.0))
        }
        "Terminal accessories" => (
            "X",
            Drawing::new(
                vec![
                    rect(-1.0, -4.0, 2.0, 8.0),
                    match name {
                        "End angle" => poly(&[(-1.0, -4.0), (1.0, 0.0), (1.0, -4.0)], true),
                        "Partition" => l(0.0, -4.0, 0.0, 4.0),
                        "Terminator" => circle(0.0, 0.0, 0.7),
                        "Cover" => l(-1.0, 3.0, 1.0, 3.0),
                        _ => l(-1.0, 0.0, 1.0, 0.0),
                    },
                ],
                Vec::new(),
            ),
        ),
        "Coil" => ("K", coil(def, std)),
        "NO contact" | "NC contact" | "Change-over contact" => ("K", switching(def, std)),
        "Protective circuit" => ("R", protective_circuit(def)),
        "PLC connection point" => ("A", plc(def)),
        "Antenna" => (
            "W",
            Drawing::new(
                vec![
                    l(0.0, 0.0, 0.0, 6.0),
                    poly(&[(-2.5, 6.0), (0.0, 3.0), (2.5, 6.0)], false),
                ],
                vec![down(0.0, 0.0)],
            ),
        ),
        "Safety fuse" => ("F", fuse(def, std)),
        "Circuit breaker" => ("Q", breaker(def, std, Drive::None, &[])),
        "Motor overload switch" => ("Q", breaker(def, std, Drive::Thermal, &["I>"])),
        "Overload" => ("F", overload(def)),
        "Ground fault current circuit-breaker" => ("Q", residual_current(def, std)),
        "Ground fault voltage circuit-breaker" => (
            "F",
            if has("variable") {
                block(2, 1).text("U").done()
            } else {
                let mut v = pole(0.0, -2.0, -6.0);
                v.push(rect(-3.0, -6.0, 6.0, 4.0));
                let text = if has("Under") { "U<" } else { "U>" };
                Drawing::two(v).labels(vec![label(text, 0.0, -4.0, 2.0)])
            },
        ),
        "Safety switch" => {
            // The disconnecting function: a bar on the fixed contact.
            let n = count(def, 6) / 2;
            let bar = |x: f64| vec![l(x - 1.0, -2.0, x + 1.0, -2.0)];
            let d = poles(
                std,
                &vec![Rest::Open; n],
                Drive::Turned,
                |r, x| contact(std, r, x),
                bar,
            );
            ("Q", d)
        }
        "Surge suppressor" => ("F", surge_suppressor(def)),
        "Switch / pushbutton"
        | "Limit switch, mechanical"
        | "Light barrier"
        | "Proximity switch"
        | "Digital sensor, general" => (
            if def.path[2].starts_with("Switch") {
                "S"
            } else {
                "B"
            },
            switching(def, std),
        ),
        "Analog sensor" => ("B", analog_sensor(def)),
        "Level detector" => ("B", block(2, 1).text("L").done()),
        "Voltage source" | "Generator" => {
            let text = if def.path[2] == "Generator" { "G" } else { "" };
            if has("variable") {
                (
                    "G",
                    round(3, 0).labels(vec![label(
                        if text.is_empty() { "U" } else { text },
                        4.0,
                        -8.0,
                        3.0,
                    )]),
                )
            } else {
                let mut v = vec![circle(0.0, -8.0, 4.0)];
                if text.is_empty() {
                    v.push(l(0.0, 0.0, 0.0, -16.0));
                } else {
                    v.extend([l(0.0, 0.0, 0.0, -4.0), l(0.0, -12.0, 0.0, -16.0)]);
                }
                let labels = if text.is_empty() {
                    vec![]
                } else {
                    vec![label(text, 0.0, -8.0, 3.0)]
                };
                (
                    "G",
                    Drawing::new(v, vec![up(0.0, 0.0), down(0.0, -16.0)])
                        .labels(labels)
                        .texts_at(-6.0, 6.0),
                )
            }
        }
        "Transformer" => ("T", transformer(def, std)),
        "Converter" => ("T", converter(def)),
        "Rectifier" => ("T", block(2, 2).converts("~", "=").done()),
        "Signal lamp" | "Light" => (
            if def.path[2] == "Light" { "E" } else { "P" },
            lamp(def, std),
        ),
        "Signal device, acoustic" => ("P", horn(def)),
        "Measuring instrument" | "Data recorder" | "Display device" => ("P", instrument(def)),
        "Motor" => ("M", motor(def)),
        "Heater" => ("E", heater(def)),
        "Valve" | "Brake" | "Coupling" => {
            let category = def.path[2].as_str();
            (
                if category == "Valve" { "K" } else { "Q" },
                solenoid(def, std),
            )
        }
        "Capacitor"
        | "Inductivity"
        | "Resistor"
        | "Semiconductor"
        | "Diode"
        | "Transistor"
        | "Coupler"
        | "Piezo-electric crystal"
        | "Hall generator"
        | "Logic item"
        | "Controller" => electronics(def, std)?,
        "Other" => (
            "A",
            if has("PE") {
                block(2, 1).earthed(2).done()
            } else {
                block(2, 1).done()
            },
        ),
        "Device connection point" => ("X", device_point(def, None)),
        "Busbar" => ("W", busbar_point(def)),
        "Connection splicer / line connector" => ("X", splicer(def)),
        _ => return None,
    })
}

/// N, PE, SH or none: the conductor a terminal, pin or connection point is for.
fn conductor(name: &str) -> &'static str {
    if name.starts_with("N-") || name.starts_with("N ") {
        "N"
    } else if name.starts_with("PE ") || name.contains("PE-") {
        "PE"
    } else if name.starts_with("SH ") {
        "SH"
    } else {
        ""
    }
}

/// A terminal of any number of points: a circle on a bus reaching them, alternately above
/// and below.
fn terminal(def: &Definition) -> Drawing {
    let name = def.name();
    let n = count(def, 3);
    let isolating = name.starts_with("Isolating");
    let mut shapes = Vec::new();
    let mut points = Vec::new();
    let mut right = 0.0f64;
    for k in 0..n {
        let x = (k / 2) as f64 * PITCH;
        right = right.max(x);
        // The bus is on the circle's right; only the first column runs into the circle.
        let y = if x > 0.0 {
            -4.0
        } else if k % 2 == 0 {
            -3.0
        } else {
            -5.0
        };
        if k % 2 == 0 {
            shapes.push(l(x, 0.0, x, y));
            points.push(up(x, 0.0));
        } else {
            shapes.push(l(x, -8.0, x, y));
            points.push(down(x, -8.0));
        }
    }
    if isolating {
        // The disconnect link between the internal and the external side.
        shapes.extend([
            circle(0.0, -3.4, 0.4),
            circle(0.0, -4.6, 0.4),
            l(0.3, -4.4, 1.6, -3.0),
        ]);
    } else {
        shapes.push(circle(0.0, -4.0, 1.0));
    }
    if right > 0.0 {
        shapes.push(l(1.0, -4.0, right, -4.0));
    }
    if name.contains("saddle jumper") || name.contains("rail contact") {
        // The terminal sits on its jumper bar (or its rail).
        shapes.extend([l(-2.0, -3.0, -2.0, -5.0), l(-2.0, -4.0, -1.0, -4.0)]);
    }
    let mark = conductor(name);
    let mut labels = Vec::new();
    let mut text = right + 4.0;
    if mark == "PE" {
        shapes.extend(earth(right.max(1.0), -4.0));
        text = right.max(1.0) + 4.0;
    } else if !mark.is_empty() {
        labels.push(label(mark, right + 2.0, -5.5, 1.8));
        text = right + 4.5;
    }
    Drawing::new(shapes, points)
        .labels(labels)
        .texts_at(-4.0, text)
}

/// A pin pair, a male or a female pin.
fn pin(def: &Definition) -> Drawing {
    let name = def.name();
    let male = name.contains("Male pin") || name.contains(" male pin");
    let female = name.contains("Female pin") || name.contains(" female pin");
    let mut shapes = vec![l(0.0, 0.0, 0.0, -1.5)];
    if female {
        shapes.extend([arc(0.0, -3.0, 1.5, 0.0, 180.0), l(0.0, -8.0, 0.0, -5.0)]);
    } else if male {
        shapes.extend([rect(-0.5, -5.0, 1.0, 3.5), l(0.0, -5.0, 0.0, -8.0)]);
    } else {
        shapes.extend([
            arc(0.0, -3.0, 1.5, 0.0, 180.0),
            rect(-0.5, -6.0, 1.0, 3.5),
            l(0.0, -6.0, 0.0, -8.0),
        ]);
    }
    if name.starts_with("Terminal / plug-in") {
        shapes.push(circle(0.0, -7.0, 0.7));
    }
    let mark = conductor(name);
    let mut labels = Vec::new();
    if mark == "PE" {
        shapes.extend(earth(1.5, -4.0));
    } else if !mark.is_empty() {
        labels.push(label(mark, 3.0, -4.0, 1.8));
    }
    let mut points = vec![up(0.0, 0.0), down(0.0, -8.0)];
    let mut text = if mark.is_empty() { 4.0 } else { 5.0 };
    if count(def, 3) == 3 {
        shapes.extend([l(0.0, -7.0, 4.0, -7.0), l(4.0, -7.0, 4.0, -8.0)]);
        points.push(down(4.0, -8.0));
        text = 6.0;
    }
    Drawing::new(shapes, points)
        .labels(labels)
        .texts_at(-4.0, text)
}

/// A socket outlet or a mains plug: one arc or pin per pole, the PE pole marked.
fn receptacle(def: &Definition) -> Drawing {
    let name = def.name();
    let n = count(def, 3);
    let pe = (name.contains("with PE")).then_some(n - 1);
    let plug = name.starts_with("Plug");
    let right = (n - 1) as f64 * PITCH;
    let mut shapes = vec![rect(-2.0, -7.0, right + 4.0, 5.0)];
    let mut labels = Vec::new();
    let mut points = Vec::new();
    for k in 0..n {
        let x = k as f64 * PITCH;
        shapes.push(l(x, 0.0, x, -3.0));
        shapes.push(if plug {
            rect(x - 0.4, -6.0, 0.8, 3.0)
        } else {
            arc(x, -4.5, 1.5, 0.0, 180.0)
        });
        if pe == Some(k) {
            labels.push(label("PE", x + 1.0, -2.6 - 3.7, 1.2));
        }
        points.push(up(x, 0.0));
    }
    Drawing::new(shapes, points)
        .labels(labels)
        .texts_at(-3.0, right + 3.0)
}

/// A relay coil; its function in the box left of it, a third and fourth point its control.
fn coil(def: &Definition, std: Standard) -> Drawing {
    let name = def.name();
    if std == Standard::Nfpa && def.point_count() == Some(2) {
        let mut v = pole(0.0, -1.0, -7.0);
        v.push(circle(0.0, -4.0, 3.0));
        let text = match () {
            _ if name.contains("pick-up and drop-out") => "TR",
            _ if name.contains("pick-up") => "TON",
            _ if name.contains("drop-out") => "TOF",
            _ if name.contains("clock") => "CLK",
            _ if name.contains("AC") => "AC",
            _ if name.contains("remanent") => "LR",
            _ if name.contains("multi-function") => "MF",
            _ if name.contains("power contactor") => "M",
            _ if name.contains("breaker") => "I>",
            _ => "CR",
        };
        return Drawing::two(v).labels(vec![label(text, 0.0, -4.0, 2.0)]);
    }
    let mut shapes = pole(0.0, -2.0, -6.0);
    shapes.push(rect(-3.0, -6.0, 6.0, 4.0));
    let mut labels = Vec::new();
    let lower = name.to_lowercase();
    let mut left = -3.0;
    let mut side = |shapes: &mut Vec<Shape>| {
        shapes.push(rect(-6.0, -6.0, 3.0, 4.0));
        left = -6.0;
    };
    if lower.contains("pick-up and drop-out") || lower.contains("pick-up/drop-out") {
        side(&mut shapes);
        shapes.extend([l(-6.0, -6.0, -3.0, -2.0), l(-6.0, -2.0, -3.0, -6.0)]);
    } else if lower.contains("pick-up") {
        side(&mut shapes);
        shapes.push(l(-6.0, -6.0, -3.0, -2.0));
    } else if lower.contains("drop-out") {
        side(&mut shapes);
        shapes.push(l(-6.0, -2.0, -3.0, -6.0));
    } else if lower.contains("clock") {
        side(&mut shapes);
        shapes.push(poly(
            &[
                (-5.6, -5.0),
                (-5.0, -5.0),
                (-5.0, -3.0),
                (-4.2, -3.0),
                (-4.2, -5.0),
                (-3.4, -5.0),
            ],
            false,
        ));
    } else if lower.contains("remanent") {
        labels.push(label("+", -1.5, -4.0, 2.0));
        shapes.push(l(0.0, -2.0, 0.0, -6.0));
    } else if lower.contains("multi-function") {
        side(&mut shapes);
        labels.push(label("t", -4.5, -4.0, 2.0));
    } else if lower.contains("coil, ac") {
        labels.push(label("~", 0.0, -4.0, 2.5));
    } else if lower.contains("breaker") {
        labels.push(label("I>", 0.0, -4.0, 2.0));
    } else if lower.contains("power contactor") {
        labels.push(label("P", 0.0, -4.0, 2.0));
    }
    let mut points = vec![up(0.0, 0.0), down(0.0, -8.0)];
    let mut text = 4.0;
    let n = count(def, 3);
    if n > 2 {
        // The special drive beside the coil.
        shapes.push(rect(3.0, -6.0, 3.0, 4.0));
        shapes.push(l(4.0, 0.0, 4.0, -2.0));
        points.push(up(4.0, 0.0));
        text = 7.0;
    }
    if n > 3 {
        shapes.push(l(4.0, -6.0, 4.0, -8.0));
        points.push(down(4.0, -8.0));
    }
    Drawing::new(shapes, points)
        .labels(labels)
        .texts_at(left - 1.0, text)
}

/// The drive the name of a contact, switch or sensor asks for.
fn drive_of(def: &Definition) -> Drive {
    let name = def.name();
    let lower = name.to_lowercase();
    let has = |t: &str| lower.contains(t);
    match def.path[2].as_str() {
        "Switch / pushbutton" if has("latching") => Drive::Latching,
        "Switch / pushbutton" if name.starts_with("Pushbutton") => Drive::Pushbutton,
        "Switch / pushbutton" => Drive::Turned,
        "Limit switch, mechanical" => Drive::Limit,
        "Light barrier" => Drive::Light,
        "Proximity switch" => Drive::Proximity,
        "Digital sensor, general" => Drive::Quantity(quantity(name).unwrap_or("B")),
        _ if has("multi-function") => Drive::Letters("MF"),
        _ if has("closing and opening") || has("on- and off-delay") => Drive::DelayedBoth,
        _ if has("delayed closing") || has("on-delay") => Drive::DelayedClosing,
        _ if has("delayed opening") || has("off-delay") => Drive::DelayedOpening,
        _ if has("leading and late") => Drive::LeadingAndLagging,
        _ if has("leading") => Drive::Leading,
        _ if has("late break") => Drive::Lagging,
        _ if has("right and left") => Drive::PassingBoth,
        _ if has("make, right") => Drive::PassingRight,
        _ if has("make, left") => Drive::PassingLeft,
        _ if has("spring return") => Drive::SpringReturn,
        _ if has("thermal release") => Drive::Thermal,
        _ => Drive::None,
    }
}

/// The letter of a sensor's quantity (ISO 14617-6): pressure, flow, level, temperature.
fn quantity(name: &str) -> Option<&'static str> {
    [
        ("pressure", "P"),
        ("flow", "F"),
        ("level", "L"),
        ("temperature", "T"),
        ("current", "I"),
        ("voltage", "U"),
    ]
    .into_iter()
    .find(|(t, _)| name.to_lowercase().contains(t))
    .map(|(_, s)| s)
}

/// Contacts, switches and binary sensors.
fn switching(def: &Definition, std: Standard) -> Drawing {
    let name = def.name();
    let sensor = !matches!(
        def.path[2].as_str(),
        "NO contact"
            | "NC contact"
            | "Change-over contact"
            | "Switch / pushbutton"
            | "Limit switch, mechanical"
    );
    if name.contains("transmitter") {
        let mut v = pole(0.0, -2.5, -5.5);
        v.extend([
            poly(&[(-1.7, -2.5), (1.7, -2.5), (0.0, -5.5)], true),
            l(-1.7, -5.5, 1.7, -5.5),
        ]);
        v.extend(arrow((2.4, -3.6), (4.4, -2.6)));
        v.extend(arrow((2.4, -5.0), (4.4, -4.0)));
        return Drawing::two(v).texts_at(-4.0, 6.0);
    }
    let closed = name.contains("NC") || def.path[3].contains("NC contact");
    let d = drive_of(def);
    let one = if closed { Rest::Closed } else { Rest::Open };
    let change_over_kind = name.to_lowercase().contains("change-over")
        || def.path[3].to_lowercase().contains("change-over");
    // What a variable definition usually has: two poles, a change-over contact its three
    // points, a sensor its supply and two outputs.
    let n = match def.path[2].as_str() {
        _ if sensor => count(def, 4),
        "Change-over contact" => count(def, 3),
        _ => count(def, 4),
    };
    match n {
        2 => {
            if std == Standard::Nfpa && d == Drive::Pushbutton {
                return nfpa_pushbutton(closed);
            }
            let power = name.starts_with("Power");
            poles(
                std,
                &[one],
                d,
                |r, x| contact(std, r, x),
                |x| {
                    if power {
                        vec![arc(x, -2.8, 0.8, 0.0, 180.0)]
                    } else {
                        Vec::new()
                    }
                },
            )
        }
        3 if change_over_kind => {
            let (s, labels, left) = drive(d, 1.1);
            let mut shapes = change_over(0.0);
            shapes.extend(s);
            if name.starts_with("Power") {
                shapes.extend([
                    arc(0.0, -2.8, 0.8, 0.0, 180.0),
                    arc(4.0, -2.8, 0.8, 0.0, 180.0),
                ]);
            }
            Drawing::new(shapes, vec![down(0.0, -8.0), up(4.0, 0.0), up(0.0, 0.0)])
                .labels(labels)
                .texts_at(left.min(-3.0) - 1.0, 6.0)
        }
        n if n == 3 || (sensor && def.point_count().is_none()) => {
            // An electronic sensor: supply above and below, its output beside the minus.
            let b = block(1, n - 1);
            sensor_box(b, d, one, std).done()
        }
        n => {
            let poles = n / 2;
            let rests: Vec<Rest> = if name.contains("NO-NC") || name.contains("general, 4") {
                vec![Rest::Open, Rest::Closed]
            } else {
                vec![one; poles]
            };
            contacts(std, &rests, d)
        }
    }
}

/// The sensing principle and the output contact in an electronic sensor's box.
fn sensor_box(mut b: Boxed, d: Drive, rest: Rest, _std: Standard) -> Boxed {
    let (x, y) = (0.0, -6.0);
    match d {
        Drive::Proximity => b.shapes.push(poly(
            &[(x, y + 1.7), (x - 1.7, y), (x, y - 1.7), (x + 1.7, y)],
            true,
        )),
        Drive::Light => {
            b.shapes
                .extend(arrow((x - 1.6, y + 1.8), (x + 0.4, y + 0.6)));
            b.shapes
                .extend(arrow((x - 1.6, y + 0.4), (x + 0.4, y - 0.8)));
        }
        Drive::Quantity(t) => b.labels.push(label(t, x, y, 2.5)),
        _ => {}
    }
    let c = 4.0;
    b.shapes.extend([l(c, -3.0, c, -4.4), l(c, -7.4, c, -9.0)]);
    match rest {
        Rest::Open => b.shapes.push(l(c, -7.4, c - 1.4, -4.8)),
        Rest::Closed => b
            .shapes
            .extend([l(c, -4.4, c + 1.4, -4.4), l(c, -7.4, c + 1.6, -4.0)]),
    }
    b
}

/// A ladder diagram's pushbutton: two contact circles and a bar on a plunger.
fn nfpa_pushbutton(closed: bool) -> Drawing {
    let bar = if closed { 0.5 } else { -1.2 };
    let mut v = pole(0.0, -2.0, -6.0);
    v.extend([
        circle(0.0, -2.5, 0.5),
        circle(0.0, -5.5, 0.5),
        l(bar, -1.8, bar, -6.2),
        l(bar, -4.0, -4.0, -4.0),
        l(-4.0, -3.0, -4.0, -5.0),
    ]);
    Drawing::two(v).texts_at(-5.0, 4.0)
}

fn protective_circuit(def: &Definition) -> Drawing {
    let name = def.name();
    if name.contains("variable") {
        return block(2, 1).text("RC").done();
    }
    let diode = |top: f64| {
        vec![
            poly(&[(-1.3, top - 2.0), (1.3, top - 2.0), (0.0, top)], true),
            l(-1.3, top, 1.3, top),
        ]
    };
    let mut v = pole(0.0, -1.5, -6.5);
    let mut labels = Vec::new();
    if name.contains("zener") {
        v = vec![l(0.0, 0.0, 0.0, -1.0), l(0.0, -7.0, 0.0, -8.0)];
        v.extend(diode(-1.0));
        v.push(l(0.0, -3.0, 0.0, -5.0));
        v.extend([
            poly(&[(-1.3, -5.0), (1.3, -5.0), (0.0, -7.0)], true),
            poly(
                &[(-1.9, -6.6), (-1.3, -7.0), (1.3, -7.0), (1.9, -7.4)],
                false,
            ),
        ]);
    } else if name.contains("diode") {
        v = pole(0.0, -3.0, -5.0);
        v.extend(diode(-3.0));
    } else if name.contains("RC") {
        v = vec![
            l(0.0, 0.0, 0.0, -1.0),
            rect(-0.8, -4.0, 1.6, 3.0),
            l(0.0, -4.0, 0.0, -5.5),
            l(-1.8, -5.5, 1.8, -5.5),
            l(-1.8, -6.3, 1.8, -6.3),
            l(0.0, -6.3, 0.0, -8.0),
        ];
    } else if name.contains("varistor") {
        v = varistor(0.0);
        labels.push(label("U", 2.6, -5.8, 1.6));
    } else {
        v.push(rect(-1.5, -6.5, 3.0, 5.0));
        v.push(l(-1.5, -6.5, 1.5, -1.5));
    }
    Drawing::two(v).labels(labels)
}

/// A voltage-dependent resistor at `x`.
fn varistor(x: f64) -> Vec<Shape> {
    let mut v = pole(x, -2.0, -6.0);
    v.extend([
        rect(x - 1.0, -6.0, 2.0, 4.0),
        poly(&[(x - 2.0, -6.6), (x - 1.2, -6.6), (x + 1.6, -1.6)], false),
    ]);
    v
}

/// A PLC connection point: its box with the signal's letters.
pub(super) fn plc(def: &Definition) -> Drawing {
    let name = def.name();
    let group = def.path[3].as_str();
    let text = name
        .rsplit_once('(')
        .map(|(_, t)| t.trim_end_matches(')'))
        .filter(|t| matches!(*t, "L" | "N" | "PE" | "+" | "M" | "-" | "SH"))
        .or_else(|| {
            ["DI", "DO", "AI", "AO"]
                .into_iter()
                .find(|t| name.ends_with(t))
        })
        .unwrap_or(match () {
            _ if name.contains("CPS") => "CPS",
            _ if name.contains("PLC PS") => "PS",
            _ if group.contains("network") && name.contains("switch") => "SW",
            _ if group.contains("network") => "BUS",
            _ if name.contains("multifunction") => "DIO",
            _ if name.contains("internal") => "INT",
            _ => "IO",
        });
    // The supply of the card and that of its channels are told apart by a second line.
    let second = match () {
        _ if text == "CPS" || text == "PS" => None,
        _ if name.contains("CPS") => Some("CPS"),
        _ if name.contains("PLC PS") => Some("PS"),
        _ => None,
    };
    let n = count(def, 2);
    let mut shapes = vec![rect(-3.0, -4.0, 6.0, 4.0)];
    let mut points = vec![up(0.0, 0.0)];
    if n == 2 {
        points.push(down(0.0, -4.0));
    }
    // Right of the middle: the point's designation stands left of it.
    let labels = match second {
        Some(s) => vec![label(text, 0.9, -1.3, 1.6), label(s, 0.9, -3.0, 1.2)],
        None => vec![label(text, 0.9, -2.0, 1.8)],
    };
    if group.contains("network") {
        shapes.extend([l(-3.0, -0.6, 3.0, -0.6), l(-3.0, -3.4, 3.0, -3.4)]);
    }
    Drawing::new(shapes, points).labels(labels)
}

fn fuse(def: &Definition, std: Standard) -> Drawing {
    let n = count(def, 6) / 2;
    if def.name().contains("disconnect") {
        // The fuse is the switch's blade.
        let mut d = devices(n, |x| {
            let at = |t: f64, side: f64| {
                // Along the blade from the pivot (x, -6.5) to (x - 2.4, -2.2), and across.
                let (dx, dy) = (-2.4, 4.3);
                let len = f64::hypot(dx, dy);
                (
                    x + dx * t - dy / len * side,
                    -6.5 + dy * t + dx / len * side,
                )
            };
            vec![
                l(x, 0.0, x, -2.0),
                l(x - 1.0, -2.0, x + 1.0, -2.0),
                l(x, -8.0, x, -6.5),
                l(x, -6.5, x - 2.4, -2.2),
                poly(
                    &[at(0.2, 0.7), at(0.8, 0.7), at(0.8, -0.7), at(0.2, -0.7)],
                    true,
                ),
            ]
        });
        if n > 1 {
            let y = -4.35;
            d.shapes.push(l(-1.2, y, (n as f64 - 1.0) * PITCH - 1.2, y));
        }
        return d;
    }
    devices(n, |x| fuse_pole(std, x))
}

/// A fuse's pole at `x`.
pub(super) fn fuse_pole(std: Standard, x: f64) -> Vec<Shape> {
    let mut v = vec![rect(x - 1.0, -6.5, 2.0, 5.0)];
    if std == Standard::Nfpa {
        v.extend(pole(x, -1.5, -6.5));
    } else {
        v.push(l(x, 0.0, x, -8.0));
    }
    v
}

/// A circuit breaker's pole at `x`.
pub(super) fn breaker_pole(std: Standard, x: f64) -> Vec<Shape> {
    if std == Standard::Nfpa {
        let mut v = pole(x, -2.0, -6.0);
        v.push(arc(x, -4.0, 2.0, -90.0, -180.0));
        return v;
    }
    let mut v = no_blade(x);
    v.extend(breaker_cross(x));
    v
}

fn breaker(def: &Definition, std: Standard, d: Drive, letters: &[&str]) -> Drawing {
    let n = count(def, 6) / 2;
    let mut drawing = poles(
        std,
        &vec![Rest::Open; n],
        d,
        |_, x| breaker_pole(std, x),
        |_| Vec::new(),
    );
    if let Some(t) = letters.first() {
        // The magnetic release above the thermal one.
        drawing.shapes.push(rect(-6.2, -2.6, 2.8, 2.0));
        drawing.labels.push(label(t, -4.8, -1.6, 1.4));
    }
    drawing
}

fn overload(def: &Definition) -> Drawing {
    let n = count(def, 6) / 2;
    let mut d = devices(n, |x| {
        vec![poly(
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
    });
    let width = (n as f64 - 1.0) * PITCH + 3.5;
    d.shapes.push(rect(-1.0, -6.0, width, 4.0));
    d.texts_at(-3.0, width + 0.5)
}

/// A residual current circuit breaker: the poles through a summation transformer.
fn residual_current(def: &Definition, std: Standard) -> Drawing {
    let n = count(def, 6) / 2;
    let right = (n as f64 - 1.0) * PITCH;
    let mut shapes = Vec::new();
    let mut points = Vec::new();
    for k in 0..n {
        let x = k as f64 * PITCH;
        shapes.extend(breaker_pole(std, x));
        shapes.push(l(x, -8.0, x, -12.0));
        points.extend([up(x, 0.0), down(x, -12.0)]);
    }
    shapes.push(l(-1.0, -4.25, right - 1.0, -4.25));
    shapes.push(Shape::Ellipse {
        center: seized_geom::pt(right / 2.0, -9.5),
        rx: right / 2.0 + 1.6,
        ry: 0.9,
        angle: 0.0,
    });
    shapes.extend([
        poly(&[(-1.6 - 0.0, -9.5), (-4.6, -9.5), (-4.6, -5.6)], false),
        rect(-6.2, -5.6, 3.2, 2.4),
        l(-3.0, -4.25, -1.0, -4.25),
    ]);
    Drawing::new(shapes, points)
        .labels(vec![label("Id", -4.6, -4.4, 1.6)])
        .texts_at(-7.5, right + 3.0)
}

/// One varistor with its spark gap per line, joined at the earth side.
fn surge_suppressor(def: &Definition) -> Drawing {
    let name = def.name();
    let pe = name.contains("PE");
    let n = count(def, 4);
    // Even counts are lines in and out unless the name says how many poles go to PE.
    let poles_named = [("single", 1), ("two", 2), ("three", 3), ("four", 4)]
        .into_iter()
        .find(|(t, _)| name.contains(&format!("{t}-pole")))
        .map(|(_, k)| k);
    let lines = poles_named.unwrap_or(n - 1);
    if n == 2 * lines && !pe {
        return devices(lines, |x| {
            let mut v = varistor(x);
            v.push(rect(x - 2.0 + 0.4, -7.0, 3.2, 6.0));
            v
        });
    }
    let mut shapes = Vec::new();
    let mut points = Vec::new();
    for k in 0..lines {
        let x = k as f64 * PITCH;
        shapes.extend(varistor(x));
        points.push(up(x, 0.0));
    }
    let right = (lines as f64 - 1.0) * PITCH;
    shapes.extend([l(0.0, -8.0, right, -8.0), l(0.0, -8.0, 0.0, -12.0)]);
    points.push(down(0.0, -12.0));
    Drawing::new(shapes, points)
        .labels(vec![label("PE", 1.8, -10.0, 1.6)])
        .texts_at(-4.0, right + 4.0)
}

fn analog_sensor(def: &Definition) -> Drawing {
    let name = def.name();
    let text = quantity(name).unwrap_or("B");
    if name.contains("power supply") {
        return block(2, 2).converts(text, "I").done();
    }
    if name.contains("variable") {
        return block(1, 2).converts(text, "I").done();
    }
    let double = name.contains("double");
    let n = if double { 2 } else { 1 };
    let mut labels = Vec::new();
    for k in 0..n {
        labels.push(label(text, k as f64 * 8.0 + 1.6, -5.2, 1.6));
    }
    let mut shapes = Vec::new();
    let mut points = Vec::new();
    for k in 0..n {
        let x = k as f64 * 8.0;
        shapes.extend(pole(x, -1.5, -6.5));
        shapes.extend([
            rect(x - 3.0, -6.5, 6.0, 5.0),
            l(x - 3.0, -6.5, x + 3.0, -1.5),
        ]);
        points.extend([up(x, 0.0), down(x, -8.0)]);
    }
    Drawing::new(shapes, points)
        .labels(labels)
        .texts_at(-4.0, if double { 12.0 } else { 4.0 })
}

fn transformer(def: &Definition, std: Standard) -> Drawing {
    let name = def.name();
    let pe = name.contains("with PE");
    let n = count(def, if pe { 5 } else { 4 });
    let windings = n - usize::from(pe);
    let top = if windings == 5 { 2 } else { windings / 2 };
    let bottom = windings - top;
    let columns = top.max(bottom);
    let right = (columns as f64 - 1.0) * PITCH;
    let mut shapes = Vec::new();
    let mut points = Vec::new();
    // One winding above, one below, their taps every 4 mm.
    let mut row = |k: usize, above: bool| {
        let y = if above { -5.0 } else { -11.0 };
        let taps = if above { top } else { bottom };
        for t in 0..taps {
            let x = t as f64 * PITCH;
            let end = if above { 0.0 } else { -16.0 };
            shapes.push(l(x, end, x, y));
        }
        let arcs = ((taps - 1) * 2).max(2);
        for a in 0..arcs {
            let x = 1.0 + 2.0 * a as f64;
            let (start, sweep) = if above {
                (180.0, 180.0)
            } else {
                (180.0, -180.0)
            };
            shapes.push(arc(x, y, 1.0, start, sweep));
        }
        let _ = k;
    };
    row(0, true);
    row(1, false);
    // The core.
    if std == Standard::Nfpa {
        shapes.extend([l(0.0, -7.7, right, -7.7), l(0.0, -8.3, right, -8.3)]);
    } else {
        shapes.push(l(0.0, -8.0, right, -8.0));
    }
    for k in 0..top {
        points.push(up(k as f64 * PITCH, 0.0));
    }
    for k in 0..bottom {
        points.push(down(k as f64 * PITCH, -16.0));
    }
    let mut labels = Vec::new();
    let mut text = right + 3.0;
    if pe {
        let x = right + PITCH;
        shapes.extend([l(x, 0.0, x, -8.0), l(right, -8.0, x, -8.0)]);
        points.push(up(x, 0.0));
        labels.push(label("PE", x + 1.4, -1.5, 1.4));
        text = x + 2.0;
    }
    Drawing::new(shapes, points)
        .labels(labels)
        .texts_at(-3.0, text)
}

fn converter(def: &Definition) -> Drawing {
    let name = def.name();
    if name.starts_with("Current transformer") {
        // The secondary winding on the conductor led through it.
        return Drawing::two(vec![
            l(0.0, 0.0, 0.0, -2.0),
            l(0.0, -6.0, 0.0, -8.0),
            arc(0.0, -3.0, 1.0, -90.0, 180.0),
            arc(0.0, -5.0, 1.0, -90.0, 180.0),
            l(-1.0, 0.0, -1.0, -8.0),
        ]);
    }
    let (from, to) = match () {
        _ if name.contains("Insulation") => ("#", "#"),
        _ if name.contains("isolator") => ("=", "="),
        _ if name.contains("Measuring transducer, variable") => ("X", "I"),
        _ => (quantity(name).unwrap_or("~"), "I"),
    };
    let to = if from == "~" { "~" } else { to };
    block(2, 2).converts(from, to).done()
}

fn lamp(def: &Definition, std: Standard) -> Drawing {
    let name = def.name();
    let glyph = |x: f64| {
        let mut v = vec![circle(x, -4.0, 2.5)];
        if std == Standard::Nfpa {
            for (sx, sy) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
                v.push(l(
                    x + sx * 1.8,
                    -4.0 + sy * 1.8,
                    x + sx * 2.9,
                    -4.0 + sy * 2.9,
                ));
            }
        } else {
            v.extend([
                l(x - 1.77, -2.23, x + 1.77, -5.77),
                l(x - 1.77, -5.77, x + 1.77, -2.23),
            ]);
        }
        v
    };
    let n = count(def, 3);
    let mut shapes = glyph(0.0);
    shapes.extend(pole(0.0, -1.5, -6.5));
    if n == 2 {
        return Drawing::two(shapes);
    }
    if name.contains("2 colors") {
        shapes.extend(glyph(8.0));
        shapes.extend([
            l(8.0, 0.0, 8.0, -1.5),
            poly(&[(8.0, -6.5), (8.0, -7.5), (0.0, -7.5)], false),
        ]);
        return Drawing::new(shapes, vec![up(0.0, 0.0), up(8.0, 0.0), down(0.0, -8.0)])
            .texts_at(-4.0, 12.0);
    }
    shapes.push(poly(&[(4.0, 0.0), (4.0, -4.0), (2.5, -4.0)], false));
    let labels = if name.contains("PE") {
        vec![label("PE", 5.4, -2.0, 1.4)]
    } else {
        vec![]
    };
    Drawing::new(shapes, vec![up(0.0, 0.0), down(0.0, -8.0), up(4.0, 0.0)])
        .labels(labels)
        .texts_at(-4.0, 7.0)
}

fn horn(def: &Definition) -> Drawing {
    let mut shapes = pole(0.0, -2.5, -5.5);
    shapes.push(poly(
        &[(-1.5, -2.5), (1.5, -2.5), (3.0, -5.5), (-3.0, -5.5)],
        true,
    ));
    if count(def, 3) == 2 {
        return Drawing::two(shapes);
    }
    shapes.push(poly(&[(4.0, 0.0), (4.0, -4.0), (2.25, -4.0)], false));
    let labels = if def.name().contains("2 sounds") {
        vec![label("2", 0.0, -4.0, 1.8)]
    } else {
        vec![]
    };
    Drawing::new(shapes, vec![up(0.0, 0.0), down(0.0, -8.0), up(4.0, 0.0)])
        .labels(labels)
        .texts_at(-4.0, 6.0)
}

fn instrument(def: &Definition) -> Drawing {
    let name = def.name();
    let category = def.path[2].as_str();
    let text = match () {
        _ if name == "Ammeter" => "A",
        _ if name == "Voltmeter" => "V",
        _ if name.contains("meter") => "kWh",
        _ if name.contains("Counter") => "000",
        _ if category == "Data recorder" => "",
        _ if category == "Display device" => "8.8",
        _ => "*",
    };
    let n = count(def, 3);
    let recorder = |x: f64, y: f64| {
        vec![poly(
            &[
                (x - 1.8, y - 0.6),
                (x - 0.8, y + 0.8),
                (x + 0.4, y - 0.8),
                (x + 1.8, y + 0.8),
            ],
            false,
        )]
    };
    if n == 2 {
        let mut v = pole(0.0, -1.5, -6.5);
        let mut labels = Vec::new();
        if category == "Measuring instrument" {
            v.push(circle(0.0, -4.0, 2.5));
        } else {
            v.push(rect(-2.5, -6.5, 5.0, 5.0));
        }
        if text.is_empty() {
            v.extend(recorder(0.0, -4.0));
        } else {
            labels.push(label(
                text,
                0.0,
                -4.0,
                if text.len() > 1 { 1.8 } else { 2.5 },
            ));
        }
        return Drawing::two(v).labels(labels);
    }
    let bottom = n / 2;
    let b = block(n - bottom, bottom);
    let middle = b.middle();
    if text.is_empty() {
        b.with(recorder(middle, -6.0)).done()
    } else if text == "kWh" {
        // An integrating meter carries a register above its unit.
        let width = b.width;
        b.with([l(-2.0, -4.0, width - 2.0, -4.0)]).text(text).done()
    } else {
        b.text(text).done()
    }
}

/// The letter and kind of current in a motor's circle around (`x`, -8), far enough apart that
/// they also stand beside each other in a turned variant.
pub(super) fn motor_letters(x: f64, kind: &str) -> Vec<Label> {
    if kind.is_empty() {
        vec![label("M", x, -8.0, 3.0)]
    } else {
        vec![label("M", x, -6.8, 2.5), label(kind, x, -10.1, 1.8)]
    }
}

fn motor(def: &Definition) -> Drawing {
    let name = def.name();
    match name {
        "Motor winding" | "Field" => {
            let (teeth, top) = if name == "Field" { (4, 0.0) } else { (3, -1.0) };
            let mut v = winding(0.0, top, teeth, true);
            v.push(l(0.0, 0.0, 0.0, top));
            v.push(l(0.0, top - 2.0 * teeth as f64, 0.0, -8.0));
            return Drawing::two(v);
        }
        "Armature" => {
            let mut v = pole(0.0, -1.3, -6.7);
            v.extend([
                circle(0.0, -4.0, 2.2),
                rect(-0.6, -1.8, 1.2, 0.5),
                rect(-0.6, -6.7, 1.2, 0.5),
            ]);
            return Drawing::two(v);
        }
        "Stepper motor" => {
            let mut d = round(2, 2).labels(vec![label("M", 2.0, -7.2, 3.0)]);
            // Points A1, A2, B1, B2: a winding's ends one above the other.
            d.points.swap(1, 2);
            d.shapes.push(poly(
                &[
                    (0.6, -10.6),
                    (1.4, -10.6),
                    (1.4, -9.8),
                    (2.4, -9.8),
                    (2.4, -9.2),
                    (3.4, -9.2),
                ],
                false,
            ));
            return d;
        }
        _ => {}
    }
    let n = count(def, 4);
    let kind = match () {
        _ if name.starts_with("DC") => "=",
        _ if name.starts_with("AC") => "1~",
        _ if name.starts_with("Three") => "3~",
        _ if name.contains("general, 4") => "~",
        _ => "",
    };
    let pe = name.contains("PE") && !name.contains("without")
        || (n == 4 && def.point_count() == Some(4));
    if n == 2 {
        let mut v = vec![
            circle(0.0, -8.0, 4.0),
            l(0.0, 0.0, 0.0, -4.0),
            l(0.0, -12.0, 0.0, -16.0),
        ];
        if name.contains("protective housing") {
            v.push(circle(0.0, -8.0, 4.6));
        }
        return Drawing::new(v, vec![up(0.0, 0.0), down(0.0, -16.0)])
            .labels(motor_letters(0.0, kind))
            .texts_at(-6.0, 6.0);
    }
    let phases = if pe { n - 1 } else { n };
    let mut d = round(phases, 0);
    let middle = (phases as f64 - 1.0) * PITCH / 2.0;
    d.labels = motor_letters(middle, kind);
    if name.contains("two directions") {
        d.shapes
            .extend(arrow((middle, -13.0), (middle + 2.5, -13.0)));
        d.shapes
            .extend(arrow((middle, -13.0), (middle - 2.5, -13.0)));
    }
    if pe {
        let x = phases as f64 * PITCH;
        d.shapes
            .push(poly(&[(x, 0.0), (x, -8.0), (middle + 4.0, -8.0)], false));
        d.points.push(up(x, 0.0));
        d.text_x = x + 2.0;
    }
    d
}

fn heater(def: &Definition) -> Drawing {
    let n = count(def, 3);
    let pe = def.name().contains("PE");
    let element = |x: f64, y: f64| {
        vec![
            rect(x - 1.0, y - 4.0, 2.0, 4.0),
            l(x - 1.0, y - 1.0, x + 1.0, y - 1.0),
            l(x - 1.0, y - 2.0, x + 1.0, y - 2.0),
            l(x - 1.0, y - 3.0, x + 1.0, y - 3.0),
        ]
    };
    if n == 2 {
        let mut v = pole(0.0, -2.0, -6.0);
        v.extend(element(0.0, -2.0));
        return Drawing::two(v);
    }
    // Three elements in star, or one with a third conductor.
    if n == 5 {
        let mut shapes = Vec::new();
        let mut points = Vec::new();
        for k in 0..3 {
            let x = k as f64 * PITCH;
            shapes.extend([l(x, 0.0, x, -2.0), l(x, -6.0, x, -7.0)]);
            shapes.extend(element(x, -2.0));
            points.push(up(x, 0.0));
        }
        shapes.extend([
            poly(&[(0.0, -7.0), (12.0, -7.0), (12.0, 0.0)], false),
            l(16.0, 0.0, 16.0, -4.0),
            l(15.0, -4.0, 17.0, -4.0),
            l(15.4, -4.5, 16.6, -4.5),
            l(15.8, -5.0, 16.2, -5.0),
        ]);
        points.extend([up(12.0, 0.0), up(16.0, 0.0)]);
        return Drawing::new(shapes, points).texts_at(-4.0, 19.0);
    }
    let mut shapes = pole(0.0, -2.0, -6.0);
    shapes.extend(element(0.0, -2.0));
    shapes.push(poly(&[(4.0, 0.0), (4.0, -4.0), (1.0, -4.0)], false));
    Drawing::new(shapes, vec![up(0.0, 0.0), down(0.0, -8.0), up(4.0, 0.0)])
        .labels(if pe {
            vec![label("PE", 5.4, -2.0, 1.4)]
        } else {
            vec![]
        })
        .texts_at(-4.0, 7.0)
}

/// The electromagnetic drive of a valve, brake or coupling.
fn solenoid(def: &Definition, _std: Standard) -> Drawing {
    let name = def.name();
    let category = def.path[2].as_str();
    let mut shapes = pole(0.0, -2.0, -6.0);
    shapes.push(rect(-3.0, -6.0, 6.0, 4.0));
    match category {
        "Valve" => shapes.push(l(-3.0, -6.0, 3.0, -2.0)),
        "Brake" => shapes.extend([
            l(3.0, -4.0, 4.0, -4.0),
            arc(6.0, -4.0, 2.0, 120.0, 120.0),
            circle(6.0, -4.0, 1.4),
        ]),
        _ => shapes.extend([
            l(3.0, -4.0, 4.4, -4.0),
            l(4.4, -2.6, 4.4, -5.4),
            l(5.2, -2.6, 5.2, -5.4),
            l(5.2, -4.0, 6.6, -4.0),
        ]),
    }
    let text = if category == "Valve" { 4.0 } else { 9.0 };
    if count(def, 3) == 2 {
        return Drawing::two(shapes).texts_at(-4.0, text);
    }
    // The third conductor left of the coil, out of the mechanical part's way.
    shapes.push(poly(&[(-4.0, 0.0), (-4.0, -4.0), (-3.0, -4.0)], false));
    let labels = if name.contains("with PE") {
        vec![label("PE", -5.6, -2.0, 1.4)]
    } else {
        vec![]
    };
    Drawing::new(shapes, vec![up(0.0, 0.0), down(0.0, -8.0), up(-4.0, 0.0)])
        .labels(labels)
        .texts_at(-7.0, text)
}

fn electronics(def: &Definition, std: Standard) -> Option<(&'static str, Drawing)> {
    let name = def.name();
    let n = count(def, 3);
    // The third point of a two-pole component: its tap, setting or gate.
    let tapped = |mut shapes: Vec<Shape>| {
        shapes.push(l(4.0, -4.0, 4.0, 0.0));
        shapes.extend(arrow((4.0, -4.0), (1.2, -4.0)));
        Drawing::new(shapes, vec![up(0.0, 0.0), down(0.0, -8.0), up(4.0, 0.0)]).texts_at(-4.0, 6.0)
    };
    let finish = |shapes: Vec<Shape>| {
        if n == 2 {
            Drawing::two(shapes)
        } else {
            tapped(shapes)
        }
    };
    Some(match def.path[2].as_str() {
        "Capacitor" => {
            let mut v = pole(0.0, -3.5, -4.5);
            v.extend([l(-2.0, -3.5, 2.0, -3.5), l(-2.0, -4.5, 2.0, -4.5)]);
            ("C", finish(v))
        }
        "Inductivity" => {
            let mut v = winding(0.0, -1.0, 3, true);
            v.extend([l(0.0, 0.0, 0.0, -1.0), l(0.0, -7.0, 0.0, -8.0)]);
            ("L", finish(v))
        }
        "Resistor" => {
            let mut v = pole(0.0, -2.0, -6.0);
            v.push(if std == Standard::Nfpa {
                zigzag(0.0, -2.0, -6.0, 6)
            } else {
                rect(-1.0, -6.0, 2.0, 4.0)
            });
            ("R", finish(v))
        }
        "Semiconductor" => {
            let mut v = pole(0.0, -2.0, -6.0);
            v.extend([
                circle(0.0, -4.0, 3.0),
                l(-1.8, -2.0, 1.8, -2.0),
                l(-1.8, -6.0, 1.8, -6.0),
                l(0.0, -2.0, 0.0, -6.0),
            ]);
            if n == 3 {
                v.push(poly(&[(4.0, 0.0), (4.0, -4.0), (0.0, -4.0)], false));
                (
                    "V",
                    Drawing::new(v, vec![up(0.0, 0.0), down(0.0, -8.0), up(4.0, 0.0)])
                        .texts_at(-4.0, 6.0),
                )
            } else {
                ("V", Drawing::two(v))
            }
        }
        "Diode" => ("V", diode(def, n)),
        "Transistor" => ("V", transistor(name, n)),
        "Coupler" => {
            let optical = name.starts_with("Opto");
            let b = block(2, 2);
            let mut shapes = arrow((1.2, -6.0), (2.8, -6.0));
            if optical {
                // The light-emitting diode left, the phototransistor right.
                shapes = vec![
                    l(0.0, -2.0, 0.0, -10.0),
                    poly(&[(-1.0, -5.2), (1.0, -5.2), (0.0, -6.8)], true),
                    l(-1.0, -6.8, 1.0, -6.8),
                    l(3.2, -4.8, 3.2, -7.2),
                    poly(&[(4.0, -2.0), (4.0, -4.0), (3.2, -5.4)], false),
                    poly(&[(3.2, -6.6), (4.0, -8.0), (4.0, -10.0)], false),
                ];
                shapes.extend(arrow((1.4, -6.0), (2.9, -6.0)));
            }
            let mut d = if n == 3 {
                block(2, 1).with(shapes).done()
            } else {
                b.with(shapes).done()
            };
            if n == 4 {
                // Points 1 and 2 are the input, 3 and 4 the output: column by column.
                d.points.swap(1, 2);
            }
            ("K", d)
        }
        "Piezo-electric crystal" => {
            let mut v = pole(0.0, -2.5, -5.5);
            v.extend([
                l(-1.8, -2.5, 1.8, -2.5),
                l(-1.8, -5.5, 1.8, -5.5),
                rect(-1.8, -5.0, 3.6, 2.0),
            ]);
            if n == 3 {
                v.push(poly(&[(4.0, 0.0), (4.0, -4.0), (1.8, -4.0)], false));
                (
                    "B",
                    Drawing::new(v, vec![up(0.0, 0.0), down(0.0, -8.0), up(4.0, 0.0)])
                        .texts_at(-4.0, 6.0),
                )
            } else {
                ("B", Drawing::two(v))
            }
        }
        "Hall generator" => {
            let bottom = n - 2;
            let b = block(2, bottom);
            let m = b.middle();
            (
                "B",
                b.with([
                    l(m - 1.4, -4.6, m + 1.4, -7.4),
                    l(m - 1.4, -7.4, m + 1.4, -4.6),
                ])
                .done(),
            )
        }
        "Logic item" => {
            let text = if n == 2 { "1" } else { "&" };
            let b = if n == 2 { block(1, 1) } else { block(n - 1, 1) };
            ("K", b.text(text).done())
        }
        "Controller" => ("K", block(2, 1).text("PID").done()),
        _ => return None,
    })
}

fn diode(def: &Definition, n: usize) -> Drawing {
    let name = def.name();
    let (top, bottom) = (-2.5, -5.5);
    let mut v = pole(0.0, top, bottom);
    let triangle = poly(&[(-1.7, top), (1.7, top), (0.0, bottom)], true);
    let both_ways = [
        poly(&[(-3.0, top), (0.0, top), (-1.5, bottom)], true),
        poly(&[(0.0, bottom), (3.0, bottom), (1.5, top)], true),
        l(-3.0, bottom, 3.0, bottom),
        l(-3.0, top, 3.0, top),
    ];
    match () {
        _ if name.contains("DIAC") || name.contains("TRIAC") => v.extend(both_ways),
        _ if name.starts_with("Zener") => v.extend([
            triangle,
            poly(&[(-1.7, bottom), (1.7, bottom), (1.7, bottom + 0.8)], false),
        ]),
        _ if name.starts_with("Breakdown") => v.extend([
            triangle,
            poly(
                &[
                    (-1.7, bottom - 0.8),
                    (-1.7, bottom),
                    (1.7, bottom),
                    (1.7, bottom + 0.8),
                ],
                false,
            ),
        ]),
        _ if name.starts_with("Thyristor diode") => v.extend([
            triangle,
            l(-1.7, bottom, 1.7, bottom),
            l(-1.7, bottom, 0.0, top),
        ]),
        _ => v.extend([triangle, l(-1.7, bottom, 1.7, bottom)]),
    }
    if name.starts_with("LED") {
        v.extend(arrow((2.2, -4.2), (4.0, -3.0)));
        v.extend(arrow((2.2, -5.4), (4.0, -4.2)));
        return Drawing::two(v).texts_at(-4.0, 6.0);
    }
    if n == 2 {
        return Drawing::two(v);
    }
    // The gate at the cathode.
    v.push(poly(
        &[(0.0, bottom), (1.5, -7.0), (4.0, -7.0), (4.0, -8.0)],
        false,
    ));
    Drawing::new(v, vec![up(0.0, 0.0), down(0.0, -8.0), down(4.0, -8.0)]).texts_at(-4.0, 6.0)
}

/// Points: collector or drain above, emitter or source below, base or gate at the left, a
/// fourth (the bulk, the second base) at the right.
fn transistor(name: &str, n: usize) -> Drawing {
    let p_type = name.contains("PNP") || name.contains("P-channel") || name.contains("PNIP");
    let mut v = Vec::new();
    let gate_lead = |v: &mut Vec<Shape>, x: f64| {
        v.push(poly(&[(-4.0, 0.0), (-4.0, -4.0), (x, -4.0)], false));
    };
    if name.starts_with("Field") || name.starts_with("IGBT") {
        let igbt = name.starts_with("IGBT");
        gate_lead(&mut v, -2.4);
        v.push(l(-2.4, -2.4, -2.4, -5.6));
        if igbt {
            v.push(l(-1.8, -2.0, -1.8, -6.0));
            v.push(poly(&[(0.0, 0.0), (0.0, -2.0), (-1.8, -3.2)], false));
            v.push(l(0.0, -6.0, 0.0, -8.0));
            let (a, b) = ((-1.8, -4.8), (0.0, -6.0));
            v.extend(if p_type { arrow(b, a) } else { arrow(a, b) });
        } else {
            v.extend([
                l(-1.8, -2.0, -1.8, -3.0),
                l(-1.8, -3.5, -1.8, -4.5),
                l(-1.8, -5.0, -1.8, -6.0),
                poly(&[(0.0, 0.0), (0.0, -2.5), (-1.8, -2.5)], false),
                poly(&[(0.0, -8.0), (0.0, -5.5), (-1.8, -5.5)], false),
            ]);
            let (a, b) = ((0.0, -4.0), (-1.8, -4.0));
            v.extend(if p_type { arrow(b, a) } else { arrow(a, b) });
            if n < 4 {
                v.push(l(0.0, -4.0, 0.0, -5.5));
            }
        }
    } else if name.starts_with("Unijunction") {
        v.extend([
            l(-1.8, -2.0, -1.8, -6.0),
            poly(&[(0.0, 0.0), (0.0, -2.6), (-1.8, -2.6)], false),
            poly(&[(0.0, -8.0), (0.0, -5.4), (-1.8, -5.4)], false),
            l(-4.0, 0.0, -4.0, -2.6),
        ]);
        let (a, b) = ((-4.0, -2.6), (-1.8, -4.4));
        v.extend(if p_type { arrow(b, a) } else { arrow(a, b) });
    } else {
        gate_lead(&mut v, -1.8);
        v.extend([
            l(-1.8, -2.0, -1.8, -6.0),
            poly(&[(0.0, 0.0), (0.0, -2.0), (-1.8, -3.2)], false),
            l(0.0, -6.0, 0.0, -8.0),
        ]);
        let (a, b) = ((-1.8, -4.8), (0.0, -6.0));
        if name.contains("general") || name.contains("variable") {
            v.push(l(a.0, a.1, b.0, b.1));
        } else {
            v.extend(if p_type { arrow(b, a) } else { arrow(a, b) });
        }
        if name.contains("PNIN") || name.contains("PNIP") {
            v.push(l(-1.4, -2.0, -1.4, -6.0));
        }
    }
    let mut points = vec![up(0.0, 0.0), down(0.0, -8.0)];
    if n > 2 {
        points.push(up(-4.0, 0.0));
    } else {
        // Two points: the light replaces the base.
        v.retain(|s| !matches!(s, Shape::Polyline { points, .. } if points[0].x == -4.0));
        v.extend(arrow((-4.6, -2.6), (-2.4, -3.6)));
        v.extend(arrow((-4.6, -4.2), (-2.4, -5.2)));
    }
    if n > 3 {
        points.push(up(4.0, 0.0));
        let to = if name.starts_with("Field") { 0.0 } else { -1.4 };
        v.push(poly(&[(4.0, 0.0), (4.0, -4.0), (to, -4.0)], false));
    }
    Drawing::new(v, points).texts_at(-5.5, if n > 3 { 6.0 } else { 3.0 })
}

/// A device connection point: on the edge of a device box, or through it. `letter` tells the
/// fluid and process ones.
pub(super) fn device_point(def: &Definition, letter: Option<&str>) -> Drawing {
    let mut shapes = Vec::new();
    let mark = letter.unwrap_or(conductor(def.name()));
    let mut labels = Vec::new();
    if !mark.is_empty() {
        labels.push(label(mark, 2.4, -2.6, 1.6));
    }
    let points = match count(def, 3) {
        1 => {
            shapes.extend([circle(0.0, -1.0, 1.0), l(0.0, -2.0, 0.0, -4.0)]);
            vec![up(0.0, 0.0)]
        }
        2 => {
            shapes.extend([
                l(0.0, 0.0, 0.0, -3.0),
                circle(0.0, -4.0, 1.0),
                l(0.0, -5.0, 0.0, -8.0),
            ]);
            vec![up(0.0, 0.0), down(0.0, -8.0)]
        }
        _ => {
            shapes.extend([
                l(0.0, 0.0, 0.0, -3.0),
                circle(0.0, -4.0, 1.0),
                l(0.0, -5.0, 0.0, -8.0),
                poly(&[(1.0, -4.0), (4.0, -4.0), (4.0, -8.0)], false),
            ]);
            vec![up(0.0, 0.0), down(0.0, -8.0), down(4.0, -8.0)]
        }
    };
    let right = if labels.is_empty() { 3.0 } else { 5.0 };
    let right = if points.len() > 2 { 6.0 } else { right };
    Drawing::new(shapes, points)
        .labels(labels)
        .texts_at(-3.0, right)
}

fn busbar_point(def: &Definition) -> Drawing {
    match count(def, 3) {
        1 => Drawing::new(
            vec![rect(-3.0, 0.0, 6.0, 1.0), circle(0.0, 0.0, 0.4)],
            vec![down(0.0, 0.0)],
        )
        .texts_at(-4.0, 4.0),
        n => {
            let mut points = vec![
                at(-4.0, 0.0, Direction::Left),
                at(4.0, 0.0, Direction::Right),
            ];
            let mut shapes = vec![rect(-4.0, -0.5, 8.0, 1.0)];
            if n > 2 {
                shapes.push(l(0.0, -0.5, 0.0, -4.0));
                points.push(at(0.0, -4.0, Direction::Down));
            }
            Drawing::new(shapes, points).texts_at(-5.0, 5.0)
        }
    }
}

/// Splicers and line connectors: every point at the centre, as a junction's are.
pub(super) fn splicer(def: &Definition) -> Drawing {
    let node = |d: Direction| at(0.0, 0.0, d);
    use Direction::*;
    let (shape, directions) = match count(def, 4) {
        2 => (rect(-0.8, -0.8, 1.6, 1.6), vec![Up, Down]),
        3 => (circle(0.0, 0.0, 0.8), vec![Up, Down, Right]),
        _ => (circle(0.0, 0.0, 0.8), vec![Up, Down, Left, Right]),
    };
    Drawing::new(vec![shape], directions.into_iter().map(node).collect()).texts_at(-3.0, 3.0)
}
