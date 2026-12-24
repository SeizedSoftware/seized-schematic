//! IGES 5.1 to 5.3 (HLIB-055, HPRJ-041, HPRJ-042). Read: solids (186) and trimmed, bounded
//! and whole surfaces, meshed as STEP's faces are (ADR-0244), with subfigures and groups as
//! parts. Written: each solid's triangles as bounded planes, in a group with its name.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;
use std::fmt::Write as _;

use seized_core::export3d::{ModelNode, Solid};
use seized_geom::view3d::{Vec3, v3};

use crate::mesh_formats::build::{self, Budget, Mat};
use crate::step::curve::{Curve, Frame, Knots, homogeneous};
use crate::step::surface::{Nurbs, Surface, Uv};
use crate::step::{face, tolerance_share};

/// An entity: its directory entry and its parameters after the type number.
#[derive(Debug, Default)]
struct Entity {
    kind: u32,
    form: i32,
    /// The directory entry of its transformation, 0 for none.
    matrix: usize,
    blanked: bool,
    label: String,
    values: Vec<String>,
}

impl Entity {
    fn text(&self, k: usize) -> &str {
        self.values.get(k).map_or("", String::as_str)
    }

    /// Parameter `k`; one left out is 0, as the specification has it.
    fn real(&self, k: usize) -> f64 {
        real(self.text(k)).unwrap_or(0.0)
    }

    fn count(&self, k: usize) -> usize {
        self.real(k).max(0.0) as usize
    }

    /// The directory entry parameter `k` points to; a sign says something else there.
    fn pointer(&self, k: usize) -> usize {
        self.real(k).abs() as usize
    }

    fn point(&self, k: usize) -> Vec3 {
        v3(self.real(k), self.real(k + 1), self.real(k + 2))
    }

    fn reals(&self, from: usize, n: usize) -> Result<Vec<f64>, String> {
        if n > self.values.len() {
            return Err("it is cut off".into());
        }
        Ok((from..from + n).map(|k| self.real(k)).collect())
    }
}

fn real(t: &str) -> Option<f64> {
    t.trim().replace(['D', 'd'], "E").parse().ok()
}

/// Splits free-format `data` at `delimiter` up to `end`, with texts as `5Hhello` unpacked.
fn values(data: &[char], delimiter: char, end: char) -> Vec<String> {
    let mut out = Vec::new();
    let mut at = 0;
    loop {
        while data.get(at).is_some_and(|c| c.is_whitespace()) {
            at += 1;
        }
        let digits = data[at.min(data.len())..]
            .iter()
            .take_while(|c| c.is_ascii_digit())
            .count();
        let mut v = String::new();
        if digits > 0 && data.get(at + digits) == Some(&'H') {
            let n: usize = data[at..at + digits]
                .iter()
                .collect::<String>()
                .parse()
                .unwrap_or(0);
            let from = at + digits + 1;
            let to = from.saturating_add(n).min(data.len());
            v.extend(&data[from..to]);
            at = to;
        }
        while let Some(c) = data.get(at).filter(|c| **c != delimiter && **c != end) {
            v.push(*c);
            at += 1;
        }
        out.push(v);
        match data.get(at) {
            Some(c) if *c == delimiter => at += 1,
            _ => return out,
        }
    }
}

/// A file's entities by their directory entry, and what its lengths are multiplied by.
struct File {
    entities: HashMap<usize, Entity>,
    scale: f64,
}

fn parse(text: &str) -> Result<File, String> {
    let mut global = String::new();
    let mut directory: Vec<&str> = Vec::new();
    let mut parameters: Vec<&str> = Vec::new();
    for line in text.lines() {
        // Columns, not characters: a file with others in its texts is cut the same way.
        let (Some(body), Some(section)) = (line.get(..72), line.as_bytes().get(72)) else {
            continue;
        };
        match section {
            b'G' => global.push_str(body),
            b'D' => directory.push(body),
            b'P' => parameters.push(body.get(..64).unwrap_or(body)),
            b'C' => return Err("Compressed IGES files are not read".into()),
            _ => {}
        }
    }
    if directory.is_empty() {
        return Err("This is no IGES file".into());
    }
    // The first two values say what separates values and ends a record.
    let g: Vec<char> = global.chars().collect();
    let (delimiter, rest) = match g.as_slice() {
        ['1', 'H', d, ..] => (*d, &g[3..]),
        _ => (',', g.as_slice()),
    };
    let end = match rest {
        [_, '1', 'H', e, ..] => *e,
        _ => ';',
    };
    let given = values(&g, delimiter, '\0');
    let number = |k: usize| given.get(k).and_then(|v| real(v));
    let unit = match number(13).unwrap_or(1.0) as i64 {
        1 => 25.4,
        2 => 1.0,
        3 => match given
            .get(14)
            .map(|u| u.trim().to_ascii_uppercase())
            .as_deref()
        {
            Some("MM") => 1.0,
            Some("M") => 1000.0,
            Some("CM") => 10.0,
            Some("FT") => 304.8,
            Some("IN" | "INCH") => 25.4,
            u => return Err(format!("The unit {} is unknown", u.unwrap_or(""))),
        },
        4 => 304.8,
        5 => 1_609_344.0,
        6 => 1000.0,
        7 => 1_000_000.0,
        8 => 0.0254,
        9 => 0.001,
        10 => 10.0,
        11 => 0.000_025_4,
        u => return Err(format!("The unit {u} is unknown")),
    };
    let model = number(12).filter(|s| *s > 0.0).unwrap_or(1.0);
    let mut entities = HashMap::new();
    for (k, pair) in directory.as_chunks::<2>().0.iter().enumerate() {
        let field = |line: usize, k: usize| pair[line].get(k * 8..k * 8 + 8).unwrap_or("").trim();
        let whole = |line: usize, k: usize| field(line, k).parse::<i64>().unwrap_or(0);
        let (start, lines) = (whole(0, 1).max(1) as usize, whole(1, 3).max(0) as usize);
        let data: Vec<char> = parameters
            .iter()
            .skip(start - 1)
            .take(lines)
            .flat_map(|l| l.chars())
            .collect();
        let mut values = values(&data, delimiter, end);
        if !values.is_empty() {
            values.remove(0);
        }
        entities.insert(
            2 * k + 1,
            Entity {
                kind: whole(0, 0).max(0) as u32,
                form: whole(1, 4) as i32,
                matrix: whole(0, 6).max(0) as usize,
                blanked: field(0, 8).len() == 8 && field(0, 8).starts_with("01"),
                label: field(1, 7).to_string(),
                values,
            },
        );
    }
    Ok(File {
        entities,
        scale: unit / model,
    })
}

/// A face: its surface, whether it looks against it, and its boundary; without one the whole
/// closed surface.
struct Face {
    surface: Surface,
    flip: bool,
    loops: Vec<Vec<Curve>>,
    /// Whether the loops keep the face on their left already, as a solid's do.
    oriented: bool,
}

/// Bodies as the file has them, before they are meshed.
#[derive(Default)]
struct Body {
    name: String,
    faces: Vec<Face>,
    children: Vec<Body>,
}

struct Reader<'f> {
    file: &'f File,
    budget: Budget,
    depth: Cell<usize>,
    missing: Vec<String>,
}

fn axis(m: &Mat, p: Vec3) -> Vec3 {
    build::apply(m, p) - build::apply(m, v3(0.0, 0.0, 0.0))
}

/// A frame of `m` whose axes stay at right angles and right-handed where `m` mirrors.
fn frame(m: &Mat, o: Vec3, x: Vec3, y: Vec3) -> Frame {
    let (x, y) = (axis(m, x), axis(m, y));
    Frame::new(build::apply(m, o), x.cross(y).normalized(), x)
}

impl Reader<'_> {
    fn entity(&self, id: usize) -> Result<&Entity, String> {
        self.file
            .entities
            .get(&id)
            .ok_or_else(|| format!("no entity {id}"))
    }

    /// Guards against entities that contain themselves.
    fn deeper<T>(&self, f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
        self.budget.spend(0, self.depth.get())?;
        self.depth.set(self.depth.get() + 1);
        let out = f();
        self.depth.set(self.depth.get() - 1);
        out
    }

    /// Where the definition space of `e` lies in `at`.
    fn space(&self, e: &Entity, at: &Mat) -> Result<Mat, String> {
        if e.matrix == 0 {
            return Ok(*at);
        }
        self.deeper(|| {
            let t = self.entity(e.matrix)?;
            let v = |k: usize| v3(t.real(k), t.real(k + 4), t.real(k + 8));
            let own = build::from_axes(v(0), v(1), v(2), v(3));
            Ok(build::mul(&self.space(t, at)?, &own))
        })
    }

    fn direction(&self, id: usize, m: &Mat) -> Result<Vec3, String> {
        let e = self.entity(id)?;
        Ok(axis(&self.space(e, m)?, e.point(0)).normalized())
    }

    fn location(&self, id: usize, m: &Mat) -> Result<Vec3, String> {
        let e = self.entity(id)?;
        Ok(build::apply(&self.space(e, m)?, e.point(0)))
    }

    /// Curve `id` from its start to its end.
    fn curve(&self, id: usize, at: &Mat) -> Result<Curve, String> {
        let e = self.entity(id)?;
        let m = self.space(e, at)?;
        let place = |p: Vec3| build::apply(&m, p);
        let (x, y) = (v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0));
        let polyline = |p: Vec<Vec3>| {
            if p.len() < 2 {
                Err(format!("curve {id} is one point"))
            } else {
                Ok(Curve::Polyline(p.into_iter().map(place).collect()))
            }
        };
        match e.kind {
            100 => {
                let o = v3(e.real(1), e.real(2), e.real(0));
                let (a, b) = (
                    v3(e.real(3), e.real(4), o.z) - o,
                    v3(e.real(5), e.real(6), o.z) - o,
                );
                let r = axis(&m, a).length();
                Ok(arc(
                    frame(&m, o, x, y),
                    r,
                    r,
                    a.y.atan2(a.x),
                    b.y.atan2(b.x),
                ))
            }
            102 => self.deeper(|| {
                let n = e.count(0);
                if n == 0 || n >= e.values.len() {
                    return Err(format!("curve {id} has no parts"));
                }
                Ok(Curve::Composite(
                    (1..=n)
                        .map(|k| self.curve(e.pointer(k), at))
                        .collect::<Result<_, _>>()?,
                ))
            }),
            104 => {
                let [a, b, c, d, f, g] = [0, 1, 2, 3, 4, 5].map(|k| e.real(k));
                let z = e.real(6);
                let (p, q) = ((e.real(7), e.real(8)), (e.real(9), e.real(10)));
                if b.abs() > 1e-12 {
                    return Err(format!("conic {id} is not in standard position"));
                }
                let o = v3(0.0, 0.0, z);
                if a * c > 0.0 && d.abs() < 1e-12 && f.abs() < 1e-12 && -g / a > 0.0 {
                    let (ra, rb) = ((-g / a).sqrt(), (-g / c).sqrt());
                    let k = axis(&m, x).length();
                    let angle = |p: (f64, f64)| (p.1 / rb).atan2(p.0 / ra);
                    return Ok(arc(frame(&m, o, x, y), ra * k, rb * k, angle(p), angle(q)));
                }
                // A parabola or hyperbola, by the coordinate its axis does not run along.
                let steps = (0..=64).map(|k| f64::from(k) / 64.0);
                let points: Vec<Vec3> = if c == 0.0 && f != 0.0 {
                    steps
                        .map(|t| p.0 + (q.0 - p.0) * t)
                        .map(|x| v3(x, -(a * x * x + d * x + g) / f, z))
                        .collect()
                } else if a == 0.0 && d != 0.0 {
                    steps
                        .map(|t| p.1 + (q.1 - p.1) * t)
                        .map(|y| v3(-(c * y * y + f * y + g) / d, y, z))
                        .collect()
                } else if a * c < 0.0 && d == 0.0 && f == 0.0 {
                    let along_x = -g / a > 0.0;
                    steps
                        .map(|t| {
                            if along_x {
                                let y = p.1 + (q.1 - p.1) * t;
                                let x = ((-g - c * y * y) / a).max(0.0).sqrt();
                                v3(x.copysign(p.0), y, z)
                            } else {
                                let x = p.0 + (q.0 - p.0) * t;
                                let y = ((-g - a * x * x) / c).max(0.0).sqrt();
                                v3(x, y.copysign(p.1), z)
                            }
                        })
                        .collect()
                } else {
                    return Err(format!("conic {id} is not in standard position"));
                };
                polyline(points)
            }
            106 => {
                let n = e.count(1);
                let (from, step) = match e.count(0) {
                    1 => (3, 2),
                    2 => (2, 3),
                    3 => (2, 6),
                    _ => return Err(format!("points {id} are of no known kind")),
                };
                let v = e.reals(from, n.saturating_mul(step))?;
                let mut p: Vec<Vec3> = v
                    .chunks_exact(step)
                    .map(|c| v3(c[0], c[1], if step == 2 { e.real(2) } else { c[2] }))
                    .collect();
                // A closed curve that does not repeat its first point.
                if e.form == 63
                    && let (Some(a), Some(b)) = (p.first().copied(), p.last())
                    && (*b - a).length() > 1e-12
                {
                    p.push(a);
                }
                polyline(p)
            }
            110 => polyline(vec![e.point(0), e.point(3)]),
            112 => {
                let n = e.count(3);
                let t = e.reals(4, n + 1)?;
                let c = e.reals(5 + n, n.saturating_mul(12))?;
                if n == 0 {
                    return Err(format!("curve {id} has no parts"));
                }
                let pieces = (0..n).map(|k| {
                    let h = t[k + 1] - t[k];
                    let c = &c[k * 12..k * 12 + 12];
                    // The cubic a + b s + c s² + d s³ over a piece, as a Bézier curve.
                    let term = |j: usize| v3(c[j], c[4 + j], c[8 + j]);
                    let (a, b) = (term(0), term(1) * h);
                    let (c, d) = (term(2) * (h * h), term(3) * (h * h * h));
                    let points = [
                        a,
                        a + b * (1.0 / 3.0),
                        a + b * (2.0 / 3.0) + c * (1.0 / 3.0),
                        a + b + c + d,
                    ];
                    Ok(Curve::Nurbs {
                        knots: Knots::new(3, [[0.0; 4], [1.0; 4]].concat(), 4)?,
                        points: points.map(|p| homogeneous(place(p), 1.0)).into(),
                    })
                });
                Ok(Curve::Composite(pieces.collect::<Result<_, String>>()?))
            }
            126 => {
                let (k, d) = (e.count(0), e.count(1));
                let n = k + 1;
                let knots = e.reals(6, n + d + 1)?;
                let from = 6 + n + d + 1;
                let (w, p) = (e.reals(from, n)?, e.reals(from + n, 3 * n)?);
                let basis = Curve::Nurbs {
                    knots: Knots::new(d, knots, n)?,
                    points: p
                        .as_chunks::<3>()
                        .0
                        .iter()
                        .zip(&w)
                        .map(|(p, w)| homogeneous(place(v3(p[0], p[1], p[2])), *w))
                        .collect(),
                };
                let (a, b) = basis.range();
                let ends = from + 4 * n;
                let (from, to) = match (e.values.get(ends), e.values.get(ends + 1)) {
                    (Some(_), Some(_)) if e.real(ends) < e.real(ends + 1) => {
                        (e.real(ends).max(a), e.real(ends + 1).min(b))
                    }
                    _ => (a, b),
                };
                Ok(Curve::Trimmed {
                    basis: Box::new(basis),
                    from,
                    to,
                })
            }
            // A curve on a surface: the one in space.
            142 => self.deeper(|| match e.pointer(3) {
                0 => Err(format!("curve {id} has parameters only")),
                c => self.curve(c, at),
            }),
            k => Err(format!("curve {id} is of type {k}")),
        }
    }

    /// Surface `id`, and whether what is built faces against what the file says.
    fn surface(&self, id: usize, at: &Mat) -> Result<(Surface, bool), String> {
        let e = self.entity(id)?;
        let m = self.space(e, at)?;
        let length = |k: usize| e.real(k) * axis(&m, v3(1.0, 0.0, 0.0)).length();
        // The analytic surfaces: a place, an axis and a direction to measure angles from.
        let located = |axis: usize, reference: usize| -> Result<Frame, String> {
            let z = if axis == 0 {
                v3(0.0, 0.0, 1.0)
            } else {
                self.direction(axis, &m)?
            };
            let x = if reference == 0 {
                z
            } else {
                self.direction(reference, &m)?
            };
            Ok(Frame::new(self.location(e.pointer(0), &m)?, z, x))
        };
        Ok(match e.kind {
            108 => {
                let n = e.point(0);
                if n.length() < 1e-12 {
                    return Err(format!("plane {id} has no direction"));
                }
                let o = n * (e.real(3) / n.dot(n));
                let f = Frame::new(o, n.normalized(), n.normalized());
                (Surface::Plane(frame(&m, f.o, f.x, f.y)), false)
            }
            118 => {
                let (a, b) = (self.curve(e.pointer(0), &m)?, self.curve(e.pointer(1), &m)?);
                const N: usize = 65;
                let share = |k: usize| k as f64 / (N - 1) as f64;
                let on = |c: &Curve, f: f64| {
                    let (lo, hi) = c.range();
                    c.point(lo + (hi - lo) * f)
                };
                let points = (0..N)
                    .flat_map(|k| {
                        let back = if e.real(2) == 1.0 {
                            1.0 - share(k)
                        } else {
                            share(k)
                        };
                        [on(&a, share(k)), on(&b, back)]
                    })
                    .map(|p| homogeneous(p, 1.0))
                    .collect();
                let mut knots = vec![0.0];
                knots.extend((0..N).map(share));
                knots.push(1.0);
                let across = Knots::new(1, vec![0.0, 0.0, 1.0, 1.0], 2)?;
                let s = Nurbs::new(Knots::new(1, knots, N)?, across, points, 2);
                (Surface::Nurbs(Box::new(s)), false)
            }
            120 => {
                let line = self.curve(e.pointer(0), &m)?;
                let (a, b) = line.range();
                let (o, to) = (line.point(a), line.point(b));
                Surface::revolution(self.curve(e.pointer(1), &m)?, o, (to - o).normalized())
            }
            122 => {
                let c = self.curve(e.pointer(0), &m)?;
                let d = build::apply(&m, e.point(1)) - c.point(c.range().0);
                if d.length() < 1e-12 {
                    return Err(format!("surface {id} has no depth"));
                }
                Surface::extrusion(c, d)
            }
            128 => {
                let (ku, kv, du, dv) = (e.count(0), e.count(1), e.count(2), e.count(3));
                let (nu, nv) = (ku + 1, kv + 1);
                let n = nu.saturating_mul(nv);
                self.budget.spend(n, 0)?;
                let u = e.reals(9, nu + du + 1)?;
                let from = 9 + nu + du + 1;
                let v = e.reals(from, nv + dv + 1)?;
                let from = from + nv + dv + 1;
                let (w, p) = (e.reals(from, n)?, e.reals(from + n, 3 * n)?);
                // The file runs along u first.
                let points = (0..nu)
                    .flat_map(|i| (0..nv).map(move |j| j * nu + i))
                    .map(|k| {
                        homogeneous(
                            build::apply(&m, v3(p[3 * k], p[3 * k + 1], p[3 * k + 2])),
                            w[k],
                        )
                    })
                    .collect();
                let s = Nurbs::new(Knots::new(du, u, nu)?, Knots::new(dv, v, nv)?, points, nv);
                (Surface::Nurbs(Box::new(s)), false)
            }
            140 => self.deeper(|| {
                let (basis, back) = self.surface(e.pointer(4), &m)?;
                // The indicator says to which side the distance goes.
                let (u, v) = (basis.range(0).0, basis.range(1).0);
                let along = basis.normal(u, v).dot(axis(&m, e.point(0))) >= 0.0;
                let d = if along { length(3) } else { -length(3) };
                let (s, turned) = Surface::offset(basis, d);
                Ok((s, back != turned))
            })?,
            190 => (Surface::Plane(located(e.pointer(1), e.pointer(2))?), false),
            192 => {
                let f = located(e.pointer(1), e.pointer(3))?;
                (Surface::Cylinder { f, r: length(2) }, false)
            }
            194 => {
                let f = located(e.pointer(1), e.pointer(4))?;
                let slope = e.real(3).to_radians().tan();
                let r = length(2);
                (Surface::Cone { f, r, slope }, false)
            }
            196 => {
                let f = located(e.pointer(2), e.pointer(3))?;
                (Surface::Sphere { f, r: length(1) }, false)
            }
            198 => {
                let f = located(e.pointer(1), e.pointer(4))?;
                let (major, minor) = (length(2), length(3));
                (Surface::Torus { f, major, minor }, false)
            }
            k => return Err(format!("surface {id} is of type {k}")),
        })
    }

    /// The edge of surface `s`'s own parameters, from the angles `turned` where it is one of
    /// revolution; none for a surface closed both ways.
    fn edge(&self, s: &Surface, turned: Option<(f64, f64)>) -> Vec<Vec<Curve>> {
        let (mut u, v) = (s.range(0), s.range(1));
        let mut closed = [s.period(0).is_some(), s.period(1).is_some()];
        if let Some((a, b)) = turned {
            u = (a, b);
            closed[0] = (b - a - TAU).abs() < 1e-9;
        }
        let poles = s.poles();
        let capped = |axis: usize| poles.iter().filter(|p| p.axis == axis).count() == 2;
        if (closed[0] || capped(0)) && (closed[1] || capped(1)) {
            return Vec::new();
        }
        const N: usize = 48;
        let side = |from: Uv, to: Uv| {
            Curve::Polyline(
                (0..=N)
                    .map(|k| k as f64 / N as f64)
                    .map(|f| {
                        s.point(
                            from[0] + (to[0] - from[0]) * f,
                            from[1] + (to[1] - from[1]) * f,
                        )
                    })
                    .collect(),
            )
        };
        let c = [[u.0, v.0], [u.1, v.0], [u.1, v.1], [u.0, v.1]];
        vec![(0..4).map(|k| side(c[k], c[(k + 1) % 4])).collect()]
    }

    /// Boundary `id`: a curve on a surface, or a list of curves in space.
    fn boundary(&self, id: usize, at: &Mat) -> Result<Vec<Curve>, String> {
        let e = self.entity(id)?;
        if e.kind != 141 {
            return Ok(vec![self.curve(id, at)?]);
        }
        let mut out = Vec::new();
        let mut k = 4;
        for _ in 0..e.count(3).min(e.values.len()) {
            let c = self.curve(e.pointer(k), at)?;
            out.push(if e.count(k + 1) == 2 { reversed(c) } else { c });
            k += 3 + e.count(k + 2);
        }
        Ok(out)
    }

    /// The face entity `id` is, if it is one.
    fn face(&self, id: usize, at: &Mat) -> Result<Face, String> {
        let e = self.entity(id)?;
        let m = self.space(e, at)?;
        let outlines = |ids: Vec<usize>| {
            ids.into_iter()
                .filter(|c| *c != 0)
                .map(|c| self.boundary(c, &m))
                .collect::<Result<Vec<_>, _>>()
        };
        let of = |s: usize, loops: Vec<Vec<Curve>>| -> Result<Face, String> {
            let (surface, flip) = self.surface(s, &m)?;
            // Without an outline of its own the face ends where its surface does.
            let loops = if loops.is_empty() {
                self.edge(&surface, self.angles(s)?)
            } else {
                loops
            };
            Ok(Face {
                surface,
                flip,
                loops,
                oriented: false,
            })
        };
        match e.kind {
            144 => {
                let inner = 4..4 + e.count(2).min(e.values.len());
                let mut loops = outlines(inner.map(|k| e.pointer(k)).collect())?;
                let outer = if e.count(1) == 0 { 0 } else { e.pointer(3) };
                if outer != 0 {
                    loops.insert(0, self.boundary(outer, &m)?);
                } else if !loops.is_empty() {
                    let (s, _) = self.surface(e.pointer(0), &m)?;
                    let edge = self.edge(&s, self.angles(e.pointer(0))?);
                    loops.splice(0..0, edge);
                }
                of(e.pointer(0), loops)
            }
            143 => {
                let all = 3..3 + e.count(2).min(e.values.len());
                of(e.pointer(1), outlines(all.map(|k| e.pointer(k)).collect())?)
            }
            // A plane has no edge of its own.
            108 if e.form == 0 => Err(format!("plane {id} has no boundary")),
            108 => {
                let (surface, flip) = self.surface(id, at)?;
                Ok(Face {
                    surface,
                    flip,
                    loops: vec![self.boundary(e.pointer(4), &m)?],
                    oriented: false,
                })
            }
            190 | 192 | 194 => Err(format!("surface {id} has no boundary")),
            _ => {
                let (surface, flip) = self.surface(id, at)?;
                let loops = self.edge(&surface, self.angles(id)?);
                Ok(Face {
                    surface,
                    flip,
                    loops,
                    oriented: false,
                })
            }
        }
    }

    /// The angles a surface of revolution turns through.
    fn angles(&self, id: usize) -> Result<Option<(f64, f64)>, String> {
        let e = self.entity(id)?;
        Ok((e.kind == 120).then(|| (e.real(2), e.real(3))))
    }

    /// The faces of shell `id`, turned round when `flip`; those that cannot be read are
    /// noted.
    fn shell(
        &mut self,
        id: usize,
        flip: bool,
        at: &Mat,
        out: &mut Vec<Face>,
    ) -> Result<(), String> {
        let e = self.entity(id)?;
        let m = self.space(e, at)?;
        let faces: Vec<(usize, bool)> = (0..e.count(0).min(e.values.len()))
            .map(|k| (e.pointer(1 + 2 * k), e.text(2 + 2 * k).trim() != "0"))
            .collect();
        for (f, same) in faces {
            match self.solid_face(f, &m) {
                Ok(mut face) => {
                    face.flip ^= flip == same;
                    out.push(face);
                }
                Err(why) => self.missing.push(why),
            }
        }
        Ok(())
    }

    fn solid_face(&self, id: usize, at: &Mat) -> Result<Face, String> {
        let e = self.entity(id)?;
        let m = self.space(e, at)?;
        let (surface, flip) = self.surface(e.pointer(0), &m)?;
        let mut loops = Vec::new();
        for k in 0..e.count(1).min(e.values.len()) {
            let l = self.entity(e.pointer(3 + k))?;
            let mut edges = Vec::new();
            let mut at = 1;
            for _ in 0..l.count(0).min(l.values.len()) {
                // A vertex loop has no edge.
                if l.count(at) == 0 {
                    let list = self.entity(l.pointer(at + 1))?;
                    let edge = 1 + 5 * l.count(at + 2).saturating_sub(1);
                    let c = self.curve(list.pointer(edge), &m)?;
                    let same = l.text(at + 3).trim() != "0";
                    edges.push(if same { c } else { reversed(c) });
                }
                at += 5 + 2 * l.count(at + 4);
            }
            if !edges.is_empty() {
                loops.push(edges);
            }
        }
        if loops.is_empty() {
            loops = self.edge(&surface, None);
        }
        Ok(Face {
            surface,
            flip,
            loops,
            oriented: true,
        })
    }

    /// The name a property gives `id`, its `own` parameters being that many; else its label.
    fn name(&self, id: usize, own: usize) -> String {
        let Ok(e) = self.entity(id) else {
            return String::new();
        };
        let tied = own + 1 + e.count(own);
        let named = (0..e.count(tied).min(e.values.len()))
            .filter_map(|k| self.entity(e.pointer(tied + 1 + k)).ok())
            .find(|p| p.kind == 406 && p.form == 15)
            .map(|p| p.text(1).trim().to_string());
        named.unwrap_or_else(|| e.label.clone())
    }

    /// Adds what entity `id` is to `body`: a body of its own, or one more face.
    fn add(&mut self, id: usize, at: &Mat, body: &mut Body, depth: usize) -> Result<(), String> {
        self.budget.spend(0, depth)?;
        let e = self.entity(id)?;
        let kind = e.kind;
        let m = self.space(e, at)?;
        let below = |from: usize, n: usize| -> Vec<usize> {
            (from..from + n.min(e.values.len()))
                .map(|k| e.pointer(k))
                .collect()
        };
        match kind {
            186 => {
                let mut shells = vec![(e.pointer(0), e.text(1).trim() == "0")];
                let voids = e.count(2).min(e.values.len());
                shells.extend(
                    (0..voids).map(|k| (e.pointer(3 + 2 * k), e.text(4 + 2 * k).trim() == "0")),
                );
                let mut solid = Body {
                    name: self.name(id, 3 + 2 * voids),
                    ..Body::default()
                };
                for (s, flip) in shells {
                    self.shell(s, flip, &m, &mut solid.faces)?;
                }
                body.children.push(solid);
            }
            308 => {
                let ids = below(3, e.count(2));
                let mut inner = Body {
                    name: e.text(1).trim().to_string(),
                    ..Body::default()
                };
                for c in ids {
                    self.add(c, &m, &mut inner, depth + 1)?;
                }
                body.children.push(inner);
            }
            408 => {
                let s = match e.real(4) {
                    0.0 => 1.0,
                    s => s,
                };
                let to = build::mul(
                    &build::translation(e.point(1)),
                    &build::scaling(v3(s, s, s)),
                );
                let definition = e.pointer(0);
                self.add(definition, &build::mul(&m, &to), body, depth + 1)?;
            }
            402 => {
                let ids = below(1, e.count(0));
                let mut inner = Body {
                    name: self.name(id, 1 + ids.len()),
                    ..Body::default()
                };
                for c in ids {
                    self.add(c, at, &mut inner, depth + 1)?;
                }
                body.children.push(inner);
            }
            k if SURFACES.contains(&k) => match self.face(id, at) {
                Ok(f) => body.faces.push(f),
                Err(why) => self.missing.push(why),
            },
            _ => {}
        }
        Ok(())
    }
}

/// The entities that are faces.
const SURFACES: [u32; 14] = [
    108, 114, 118, 120, 122, 128, 140, 143, 144, 190, 192, 194, 196, 198,
];

fn arc(f: Frame, a: f64, b: f64, from: f64, to: f64) -> Curve {
    // Counter-clockwise; an arc that ends where it starts is a whole turn.
    let to = if to <= from + 1e-9 { to + TAU } else { to };
    Curve::Trimmed {
        basis: Box::new(Curve::Ellipse { f, a, b }),
        from,
        to,
    }
}

fn reversed(c: Curve) -> Curve {
    let (from, to) = c.range();
    Curve::Trimmed {
        basis: Box::new(c),
        from: to,
        to: from,
    }
}

/// The closed polyline of `edges` within `tol`, without its first point again.
fn outline(edges: &[Curve], tol: f64) -> Vec<Vec3> {
    let mut out: Vec<Vec3> = Vec::new();
    for c in edges {
        let (a, b) = c.range();
        let mut points: Vec<Vec3> = c
            .divide(a, b, tol)
            .into_iter()
            .map(|t| c.point(t))
            .collect();
        // The next edge goes on where the last ended, whichever way round it is stored.
        if let (Some(last), [first, .., end]) = (out.last(), points.as_slice())
            && (*first - *last).length() > (*end - *last).length()
        {
            points.reverse();
        }
        out.extend(points);
    }
    let near = tol * 1e-3;
    out.dedup_by(|a, b| (*a - *b).length() <= near);
    while out.len() > 1 && (out[0] - out[out.len() - 1]).length() <= near {
        out.pop();
    }
    out
}

/// Whether `points` run counter-clockwise in the parameters of `s`.
fn runs_left(s: &Surface, points: &[Vec3]) -> bool {
    let mut last = None;
    let uv: Vec<Uv> = points
        .iter()
        .map(|p| {
            let q = s.invert(*p, last);
            last = Some(q);
            q
        })
        .collect();
    let area: f64 = (0..uv.len())
        .map(|k| {
            let (a, b) = (uv[k], uv[(k + 1) % uv.len()]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum();
    area >= 0.0
}

fn extent(body: &Body, lo: &mut Vec3, hi: &mut Vec3) {
    for f in &body.faces {
        let mut grow = |p: Vec3| {
            *lo = v3(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z));
            *hi = v3(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z));
        };
        for c in f.loops.iter().flatten() {
            c.samples().into_iter().for_each(|t| grow(c.point(t)));
        }
        if f.loops.is_empty() {
            let (u, v) = (f.surface.range(0), f.surface.range(1));
            for k in 0..64 {
                let (a, b) = (f64::from(k % 8) / 7.0, f64::from(k / 8) / 7.0);
                grow(
                    f.surface
                        .point(u.0 + (u.1 - u.0) * a, v.0 + (v.1 - v.0) * b),
                );
            }
        }
    }
    body.children.iter().for_each(|b| extent(b, lo, hi));
}

/// `body` as a node of the tree, its faces meshed within `tol`.
fn meshed(body: Body, tol: f64, missing: &mut Vec<String>) -> ModelNode {
    let mut out = ModelNode {
        name: body.name,
        ..ModelNode::default()
    };
    for f in body.faces {
        let loops: Vec<Vec<Vec3>> = f
            .loops
            .iter()
            .enumerate()
            .map(|(k, l)| {
                let mut p = outline(l, tol);
                // The first is the outline, the others are holes in it.
                if !f.oriented && runs_left(&f.surface, &p) != (k == 0) {
                    p.reverse();
                }
                p
            })
            .filter(|p| p.len() > 1)
            .collect();
        match face::mesh(&f.surface, false, &loops, tol) {
            Ok(m) => {
                let base = out.positions.len() as u32;
                out.positions.extend(m.points);
                out.triangles
                    .extend(m.triangles.into_iter().map(|[a, b, c]| {
                        let t = if f.flip { [a, c, b] } else { [a, b, c] };
                        t.map(|k| k + base)
                    }));
            }
            Err(why) => missing.push(why),
        }
    }
    out.children = body
        .children
        .into_iter()
        .map(|b| meshed(b, tol, missing))
        .filter(|n| !n.parts().is_empty())
        .collect();
    out
}

/// The file's bodies, in millimetres, and the faces that could not be read.
pub fn read(name: &str, text: &str) -> Result<(ModelNode, Vec<String>), String> {
    let file = parse(text)?;
    // What another entity is made of does not stand for itself.
    let mut used: HashSet<usize> = HashSet::new();
    for e in file.entities.values() {
        let n = |k: usize| e.count(k).min(e.values.len());
        match e.kind {
            144 => used.extend([e.pointer(0)]),
            143 => used.extend([e.pointer(1)]),
            510 => used.extend([e.pointer(0)]),
            140 => used.extend([e.pointer(4)]),
            308 => used.extend((3..3 + n(2)).map(|k| e.pointer(k))),
            402 if GROUPS.contains(&e.form) => {
                used.extend((1..=n(0)).map(|k| e.pointer(k)));
            }
            _ => {}
        }
    }
    let mut roots: Vec<usize> = file
        .entities
        .iter()
        .filter(|(id, e)| {
            !e.blanked
                && !used.contains(id)
                && match e.kind {
                    402 => GROUPS.contains(&e.form),
                    186 | 408 => true,
                    k => SURFACES.contains(&k),
                }
        })
        .map(|(id, _)| *id)
        .collect();
    roots.sort_unstable();
    let mut r = Reader {
        file: &file,
        budget: Budget::new(),
        depth: Cell::new(0),
        missing: Vec::new(),
    };
    let mm = v3(file.scale, file.scale, file.scale);
    let at = build::scaling(mm);
    let mut all = Body::default();
    for id in roots {
        r.add(id, &at, &mut all, 0)?;
    }
    let mut missing = r.missing;
    let far = f64::INFINITY;
    let (mut lo, mut hi) = (v3(far, far, far), v3(-far, -far, -far));
    extent(&all, &mut lo, &mut hi);
    let size = (hi - lo).length();
    if !size.is_finite() {
        return Err(match missing.first() {
            Some(why) => format!("Nothing in the IGES file can be read: {why}"),
            None => "The IGES file holds no surfaces".into(),
        });
    }
    let mut file = meshed(all, size * tolerance_share(3), &mut missing);
    file.name = name.to_string();
    // Faces outside any solid are one body beside the others.
    if file.is_part() {
        let loose = ModelNode {
            name: name.to_string(),
            positions: std::mem::take(&mut file.positions),
            triangles: std::mem::take(&mut file.triangles),
            ..ModelNode::default()
        };
        file.children.push(loose);
    }
    Ok((file, missing))
}

/// The groups among the associativities: ordered or not, with pointers back or without.
const GROUPS: [i32; 4] = [1, 7, 14, 15];

/// The file being written: its directory and parameter lines.
#[derive(Default)]
struct Writer {
    directory: String,
    parameters: String,
    entries: usize,
    lines: usize,
}

impl Writer {
    /// Adds an entity of `values`, and gives its directory entry. `status`: whether it only
    /// serves another.
    fn add(&mut self, kind: u32, form: u32, below: bool, values: &[String]) -> usize {
        let id = 2 * self.entries + 1;
        let first = self.lines + 1;
        let mut line = format!("{kind},");
        let mut put = |line: &str| {
            self.lines += 1;
            let _ = writeln!(self.parameters, "{line:<64}{id:>8}P{:>7}", self.lines);
        };
        for (k, v) in values.iter().enumerate() {
            let end = if k + 1 == values.len() { ';' } else { ',' };
            if line.len() + v.len() + 1 > 64 {
                put(&line);
                line.clear();
            }
            // A text longer than a line runs on in the next ones.
            line.push_str(v);
            line.push(end);
            while line.len() > 64 {
                let rest = line.split_off(64);
                put(&line);
                line = rest;
            }
        }
        put(&line);
        let count = self.lines + 1 - first;
        let status = if below { "00010000" } else { "00000000" };
        let zero = 0;
        let _ = writeln!(
            self.directory,
            "{kind:>8}{first:>8}{zero:>8}{zero:>8}{zero:>8}{zero:>8}{zero:>8}{zero:>8}{status}D{id:>7}"
        );
        let _ = writeln!(
            self.directory,
            "{kind:>8}{zero:>8}{zero:>8}{count:>8}{form:>8}{:>16}{:>8}{zero:>8}D{:>7}",
            "",
            "",
            id + 1
        );
        self.entries += 1;
        id
    }
}

/// `t` as IGES writes texts; they are ASCII.
fn hollerith(t: &str) -> String {
    let t: String = t
        .chars()
        .map(|c| if (' '..='~').contains(&c) { c } else { '_' })
        .collect();
    format!("{}H{t}", t.len())
}

fn number(x: f64) -> String {
    // A real needs its point; the shortest text that reads back the same.
    let t = format!("{x:?}").replace('e', "D");
    if t.contains('.') {
        t
    } else {
        t.replace('D', ".D")
    }
}

/// The IGES 5.1 file of `solids`, written `at` seconds since 1970 (UTC): every triangle a bounded plane, every solid a group.
pub fn write(name: &str, solids: &[Solid], at: i64) -> String {
    let (y, mo, d, h, mi, sec) = seized_core::datetime::utc(at);
    let mut w = Writer::default();
    for s in solids {
        let mut faces = Vec::new();
        for t in &s.triangles {
            let [a, b, c] = t.map(|k| s.positions[k as usize]);
            let n = (b - a).cross(c - a);
            if n.length() < 1e-12 {
                continue;
            }
            let n = n.normalized();
            let mut edge = vec!["2".to_string(), "4".to_string()];
            for p in [a, b, c, a] {
                edge.extend([p.x, p.y, p.z].map(number));
            }
            let edge = w.add(106, 12, true, &edge);
            let mut plane: Vec<String> = [n.x, n.y, n.z, n.dot(a)].map(number).into();
            plane.push(edge.to_string());
            plane.extend([0.0; 4].map(number));
            faces.push(w.add(108, 1, true, &plane));
        }
        let title = w.add(406, 15, true, &["1".into(), hollerith(&s.name)]);
        let mut group = vec![faces.len().to_string()];
        group.extend(faces.iter().map(ToString::to_string));
        group.extend(["0".into(), "1".into(), title.to_string()]);
        w.add(402, 7, false, &group);
    }
    let global = [
        "1H,".to_string(),
        "1H;".into(),
        hollerith(name),
        hollerith(name),
        hollerith("Seized Schematic"),
        hollerith("Seized Schematic"),
        "32,38,6,308,15".into(),
        hollerith(name),
        "1.0,2,2HMM,1,0.01".into(),
        hollerith(&format!("{y:04}{mo:02}{d:02}.{h:02}{mi:02}{sec:02}")),
        "1.0D-6,0.0".into(),
        ",,9,0".into(),
    ]
    .join(",");
    let mut out = format!("{:<72}S{:>7}\n", "Seized Schematic 3D export", 1);
    let global: Vec<char> = format!("{global};").chars().collect();
    let mut lines = 0;
    for l in global.chunks(72) {
        lines += 1;
        let l: String = l.iter().collect();
        let _ = writeln!(out, "{l:<72}G{lines:>7}");
    }
    out.push_str(&w.directory);
    out.push_str(&w.parameters);
    let totals = format!("S{:>7}G{lines:>7}D{:>7}P{:>7}", 1, 2 * w.entries, w.lines);
    let _ = writeln!(out, "{totals:<72}T{:>7}", 1);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_geom::view3d::v3;

    /// The IGES file of entities `(type, form, parameters)` in inches, numbered 1, 3, 5, ….
    fn file(entities: &[(usize, usize, &str)]) -> String {
        let mut out = format!("{:<72}S{:>7}\n", "test", 1);
        let global = "1H,,1H;,1Ht,1Ht,1Ha,1Ha,32,38,6,308,15,1Ht,1.0,1,4HINCH,1,0.01,\
                      15H20260101.120000,1.0D-6,0.0,,,9,0;";
        for (k, l) in global.as_bytes().chunks(72).enumerate() {
            let l = std::str::from_utf8(l).unwrap();
            let _ = writeln!(out, "{l:<72}G{:>7}", k + 1);
        }
        let mut data = String::new();
        let mut lines = 0;
        for (k, (kind, form, params)) in entities.iter().enumerate() {
            let entry = 2 * k + 1;
            let text = format!("{kind},{params};");
            let first = lines + 1;
            for l in text.as_bytes().chunks(64) {
                lines += 1;
                let l = std::str::from_utf8(l).unwrap();
                let _ = writeln!(data, "{l:<64}{entry:>8}P{lines:>7}");
            }
            let count = lines + 1 - first;
            let _ = writeln!(
                out,
                "{kind:>8}{first:>8}{0:>8}{0:>8}{0:>8}{0:>8}{0:>8}{0:>8}{0:>8}D{entry:>7}",
                0
            );
            let _ = writeln!(
                out,
                "{kind:>8}{0:>8}{0:>8}{count:>8}{form:>8}{0:>8}{0:>8}{0:>8}{0:>8}D{1:>7}",
                0,
                entry + 1
            );
        }
        out + &data
    }

    fn area(n: &ModelNode) -> f64 {
        n.parts()
            .iter()
            .flat_map(|p| {
                p.triangles
                    .iter()
                    .map(|t| t.map(|k| p.positions[k as usize]))
            })
            .map(|[a, b, c]| (b - a).cross(c - a).length() / 2.0)
            .sum()
    }

    #[test]
    fn a_trimmed_cylinder_in_inches_is_read() {
        // Half a cylinder of radius 1 and height 2: a line turned round the Z axis.
        let text = file(&[
            (110, 0, "0.,0.,0.,0.,0.,1."),
            (110, 0, "1.,0.,0.,1.,0.,2."),
            (120, 0, "1,3,0.,3.14159265358979"),
            (144, 0, "5,0,0,0"),
        ]);
        let (n, missing) = read("t", &text).unwrap();
        assert!(missing.is_empty(), "{missing:?}");
        let want = std::f64::consts::PI * 2.0 * 25.4 * 25.4;
        assert!((area(&n) / want - 1.0).abs() < 0.01, "{}", area(&n));
        let low = n.parts()[0]
            .positions
            .iter()
            .map(|p| p.y)
            .fold(0.0, f64::min);
        assert!(low > -0.1, "only one half: {low}");
    }

    #[test]
    fn a_plane_with_a_round_hole_is_read() {
        // A square of 4 with a circle of radius 1 cut out: a trimmed ruled surface.
        let text = file(&[
            (110, 0, "-2.,-2.,0.,2.,-2.,0."),
            (110, 0, "-2.,2.,0.,2.,2.,0."),
            (118, 0, "1,3,0,0"),
            (100, 0, "0.,0.,0.,1.,0.,1.,0."),
            (142, 0, "0,5,0,7,2"),
            (144, 0, "5,0,1,0,9"),
        ]);
        let (n, missing) = read("t", &text).unwrap();
        assert!(missing.is_empty(), "{missing:?}");
        let want = (16.0 - std::f64::consts::PI) * 25.4 * 25.4;
        assert!((area(&n) / want - 1.0).abs() < 0.01, "{} {want}", area(&n));
    }

    #[test]
    fn the_written_file_has_its_sections_in_80_columns() {
        let m = seized_geom::view3d::Mesh::cuboid(
            v3(0.0, 0.0, 0.0),
            v3(1.0, 2.0, 1e-9 + 3.0),
            [1.0; 4],
        );
        let solid = Solid {
            name: "Gehäuse".into(),
            positions: m.positions,
            triangles: m.triangles,
            ..Solid::default()
        };
        let text = write("Box", &[solid], 1_766_500_000);
        assert!(text.lines().all(|l| l.len() == 80 && l.is_ascii()));
        assert!(text.contains("15H20251223.142640"), "{text}");
        let (n, _) = read("Box", &text).unwrap();
        assert_eq!(n.parts()[0].name, "Geh_use");
    }
}
