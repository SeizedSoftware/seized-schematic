//! From the file's topology to models (ADR-0244): curves, surfaces, edges and faces built
//! from their entities, and each solid's faces meshed over shared edges.

use std::collections::{HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};

use seized_geom::model3d::{FaceGroup, FaceKind, Model};
use seized_geom::view3d::Vec3;

use super::Progress;
use super::curve::{Curve, Frame, Homogeneous, Knots, homogeneous};
use super::face;
use super::part21::{Param, Record};
use super::structure::{File, Solid, as_list, as_real, as_ref, is_false, refs};
use super::surface::{Nurbs, Surface, extent};

/// How deep curves and surfaces may be built on each other. Real files stay below five;
/// a cyclic one never ends.
const MAX_DEPTH: usize = 16;

/// An edge as a curve between two parameters, and its exact ends.
struct Edge {
    curve: Curve,
    range: (f64, f64),
    ends: (Vec3, Vec3),
}

impl Edge {
    fn polyline(&self, tol: f64) -> Vec<Vec3> {
        let (from, to) = self.range;
        let mut v: Vec<Vec3> = self
            .curve
            .divide(from, to, tol)
            .into_iter()
            .map(|t| self.curve.point(self.curve.wrap(t)))
            .collect();
        // The vertices are where the neighbouring edges end, too.
        v[0] = self.ends.0;
        *v.last_mut().expect("two ends") = self.ends.1;
        v
    }
}

/// The edges' points, once for all faces that have the edge.
struct Lines {
    tol: f64,
    /// The share of the tolerance for edges that need a finer one.
    finer: HashMap<u64, f64>,
    points: HashMap<u64, Vec<Vec3>>,
}

/// The cosine of the angle (about 0.8 degrees) up to which two planes are one flat face:
/// faceted files round their coordinates.
const FLAT: f64 = 0.9999;

/// How often edges are divided more finely, five times each.
const FINER_ROUNDS: usize = 3;

/// A face's triangles, its tag and the edges it used, once for each time.
struct Meshed {
    mesh: face::Mesh,
    kind: FaceKind,
    used: Vec<u64>,
}

/// A face as the shell uses it.
struct Face {
    id: u64,
    /// The colour of the shell or solid around it.
    around: Option<[u8; 4]>,
    turned: bool,
}

pub struct Shapes<'f, 'a> {
    file: &'f File<'a>,
    colors: HashMap<u64, [u8; 4]>,
    edges: HashMap<u64, Result<Edge, String>>,
    /// Faces that could not be meshed, and why.
    pub missing: Vec<String>,
    faces_read: usize,
}

impl<'f, 'a> Shapes<'f, 'a> {
    pub fn new(file: &'f File<'a>) -> Self {
        Shapes {
            file,
            colors: file.colors(),
            edges: HashMap::new(),
            missing: Vec::new(),
            faces_read: 0,
        }
    }

    /// The solids' models in their representations' coordinates, tessellated to `share` of
    /// their size. Faces that cannot be read are left out and named in `missing`; a file
    /// none of whose faces can be read is an error.
    pub fn models(
        &mut self,
        solids: &[Solid],
        share: f64,
        progress: &Progress,
    ) -> Result<Vec<Model>, String> {
        let faces: Vec<Vec<Face>> = solids.iter().map(|s| self.faces(s)).collect();
        let total: usize = faces.iter().map(Vec::len).sum();
        let mut out = Vec::new();
        let mut done = 0;
        for f in &faces {
            out.push(self.model(f, share, &mut |k| {
                progress.step(
                    Progress::PARSED,
                    1.0,
                    (done + k) as f64 / total.max(1) as f64,
                )
            })?);
            done += f.len();
        }
        if self.faces_read == 0 {
            return Err(match self.missing.first() {
                Some(e) => format!("The STEP file's geometry cannot be imported: {e}"),
                None => "The STEP file has no faces".into(),
            });
        }
        progress.step(Progress::PARSED, 1.0, 1.0)?;
        Ok(out)
    }

    /// The faces of a solid's shells. A void's shell is turned, so its faces look into it.
    fn faces(&self, solid: &Solid) -> Vec<Face> {
        let mut out = Vec::new();
        let around = self.colors.get(&solid.id).copied();
        let mut stack: Vec<(u64, bool, Option<[u8; 4]>, usize)> = solid
            .shells
            .iter()
            .rev()
            .map(|s| (*s, false, around, 0))
            .collect();
        while let Some((id, turned, around, depth)) = stack.pop() {
            let Some(r) = self.file.records(id).first() else {
                continue;
            };
            let around = self.colors.get(&id).copied().or(around);
            if r.name.starts_with("ORIENTED_") && depth < MAX_DEPTH {
                let turned = turned != is_false(r.params.get(3));
                let inner = as_ref(r.params.get(2));
                stack.extend(inner.map(|i| (i, turned, around, depth + 1)));
            } else if r.name.ends_with("SHELL") || r.name == "CONNECTED_FACE_SET" {
                let mut v = Vec::new();
                r.params.iter().for_each(|p| refs(p, &mut v));
                if depth < MAX_DEPTH {
                    stack.extend(v.into_iter().rev().map(|f| (f, turned, around, depth + 1)));
                }
            } else {
                out.push(Face { id, around, turned });
            }
        }
        out
    }

    fn model(
        &mut self,
        faces: &[Face],
        share: f64,
        step: &mut dyn FnMut(usize) -> Result<(), String>,
    ) -> Result<Model, String> {
        // The edges first, coarsely, for the size the tolerance is a share of.
        let mut corners = Vec::new();
        for f in faces {
            self.read_edges(f.id, &mut corners);
        }
        let mut size = extent(corners.iter().copied());
        if size == 0.0 {
            // Closed surfaces without edges, as a ball.
            size = faces
                .iter()
                .filter_map(|f| self.surface_of(f.id).ok())
                .map(|(s, _)| {
                    let (u, v) = (s.range(0), s.range(1));
                    let at = |a: f64, b: f64| s.point(u.0 + (u.1 - u.0) * a, v.0 + (v.1 - v.0) * b);
                    extent([at(0.0, 0.5), at(0.5, 0.5), at(0.25, 1.0), at(0.75, 0.0)].into_iter())
                })
                .fold(0.0, f64::max);
        }
        let tol = (size * share).max(1e-6);
        let mut lines = Lines {
            tol,
            finer: HashMap::new(),
            points: HashMap::new(),
        };
        // Chords that cross say an edge comes closer to another than the tolerance: such
        // edges are divided more finely, for every face that has them.
        let mut made: Vec<Option<Result<Meshed, String>>> = faces.iter().map(|_| None).collect();
        for round in 0..=FINER_ROUNDS {
            for (k, f) in faces.iter().enumerate() {
                if k % 16 == 0 {
                    step(if round == 0 { k } else { faces.len() })?;
                }
                if made[k].is_none() {
                    // The triangulation runs on untrusted input: should it panic, the face
                    // is missing, but the program goes on.
                    let m = catch_unwind(AssertUnwindSafe(|| self.face(f, tol, &mut lines)))
                        .unwrap_or_else(|_| Err("its boundary could not be triangulated".into()));
                    made[k] = Some(m);
                }
            }
            let close: HashSet<u64> = made
                .iter()
                .flatten()
                .flatten()
                .filter(|m| m.mesh.crossed)
                .flat_map(|m| m.used.iter().copied())
                .collect();
            if close.is_empty() || round == FINER_ROUNDS {
                break;
            }
            for e in &close {
                *lines.finer.entry(*e).or_insert(1.0) *= 0.2;
                lines.points.remove(e);
            }
            for m in &mut made {
                if let Some(Ok(x)) = m
                    && x.used.iter().any(|e| close.contains(e))
                {
                    *m = None;
                }
            }
        }
        let mut drawn = Vec::new();
        let mut m = Model::default();
        for (f, made) in faces.iter().zip(made.into_iter().flatten()) {
            let Meshed { mesh, kind, used } = match made {
                Ok(x) => x,
                Err(e) => {
                    self.missing
                        .push(format!("{}: {e}", self.file.describe(f.id)));
                    continue;
                }
            };
            self.faces_read += 1;
            // An edge a face meets twice is a seam, not an edge one sees.
            for e in &used {
                if used.iter().filter(|x| *x == e).count() == 1 {
                    drawn.push((*e, kind));
                }
            }
            let base = m.positions.len() as u32;
            m.faces.push(FaceGroup {
                first: m.triangles.len() as u32,
                count: mesh.triangles.len() as u32,
                kind,
                color: self.colors.get(&f.id).copied().or(f.around),
            });
            m.positions.extend(mesh.points);
            m.triangles
                .extend(mesh.triangles.iter().map(|t| t.map(|i| i + base)));
        }
        // Neither is one between two parts of a flat face: faceted files have a face for each
        // triangle.
        let mut normals: HashMap<u64, Vec<Option<Vec3>>> = HashMap::new();
        for (e, kind) in &drawn {
            normals.entry(*e).or_default().push(match kind {
                FaceKind::Plane { normal, .. } => Some(*normal),
                _ => None,
            });
        }
        let flat = |e: &u64| matches!(normals[e][..], [Some(a), Some(b)] if a.dot(b).abs() > FLAT);
        let mut seen = HashSet::new();
        for (e, _) in drawn {
            if seen.insert(e)
                && !flat(&e)
                && let Some(l) = lines.points.remove(&e)
            {
                m.edges.push(l);
            }
        }
        Ok(m)
    }

    /// Reads the edges of face `id` that are not read yet and adds points along its
    /// boundary to `corners`.
    fn read_edges(&mut self, id: u64, corners: &mut Vec<Vec3>) {
        let Some(r) = self.file.simple(id) else {
            return;
        };
        for b in as_list(r.params.get(1)) {
            let Some(l) = as_ref(Some(b))
                .and_then(|b| self.file.simple(b))
                .and_then(|b| as_ref(b.params.get(1)))
                .and_then(|l| self.file.simple(l))
            else {
                continue;
            };
            for e in as_list(l.params.get(1)) {
                let Some(e) = as_ref(Some(e)) else { continue };
                if let Some(p) = self.file.point(e) {
                    corners.push(p);
                } else if let Some(e) = self.file.simple(e).and_then(|o| as_ref(o.params.get(3)))
                    && !self.edges.contains_key(&e)
                {
                    let edge = self.edge(e);
                    if let Ok(e) = &edge {
                        corners.extend(e.polyline(f64::INFINITY));
                    }
                    self.edges.insert(e, edge);
                }
            }
        }
    }

    fn vertex(&self, id: Option<u64>) -> Result<Vec3, String> {
        id.and_then(|v| self.file.part(v, "VERTEX_POINT"))
            .and_then(|r| r.params.iter().find_map(|p| as_ref(Some(p))))
            .and_then(|p| self.file.point(p))
            .ok_or_else(|| "a vertex without a point".into())
    }

    fn edge(&self, id: u64) -> Result<Edge, String> {
        let r = self
            .file
            .simple(id)
            .filter(|r| r.name == "EDGE_CURVE")
            .ok_or_else(|| self.unsupported(id))?;
        let (v0, v1) = (as_ref(r.params.get(1)), as_ref(r.params.get(2)));
        let ends = (self.vertex(v0)?, self.vertex(v1)?);
        let curve = self.curve(as_ref(r.params.get(3)).ok_or("an edge without a curve")?, 0)?;
        let back = is_false(r.params.get(4));
        let gap = 1e-9 * (1.0 + ends.0.length());
        let closed = v0 == v1 || (ends.0 - ends.1).length() < gap;
        let from = curve.nearest(ends.0, None);
        let range = match (curve.period(), closed) {
            (Some(p), true) => (from, if back { from - p } else { from + p }),
            (Some(p), false) => {
                let to = curve.nearest(ends.1, None);
                let turn = (to - from).rem_euclid(p);
                (from, if back { from + turn - p } else { from + turn })
            }
            (None, true) => {
                let (a, b) = curve.range();
                match curve {
                    // A point drawn as an edge.
                    Curve::Line { .. } => (from, from),
                    _ if back => (b, a),
                    _ => (a, b),
                }
            }
            (None, false) => (from, curve.nearest(ends.1, None)),
        };
        Ok(Edge { curve, range, ends })
    }

    fn unsupported(&self, id: u64) -> String {
        format!("{}, which cannot be imported", self.file.describe(id))
    }

    /// The surface of face `id`, and whether the face looks against its normal.
    fn surface_of(&self, id: u64) -> Result<(Surface, bool), String> {
        let r = self
            .file
            .simple(id)
            .filter(|r| matches!(r.name, "ADVANCED_FACE" | "FACE_SURFACE"))
            .ok_or_else(|| self.unsupported(id))?;
        let (s, flip) = self.surface(
            as_ref(r.params.get(2)).ok_or("a face without a surface")?,
            0,
        )?;
        Ok((s, flip != is_false(r.params.get(3))))
    }

    fn face(&self, f: &Face, tol: f64, lines: &mut Lines) -> Result<Meshed, String> {
        let r = self
            .file
            .simple(f.id)
            .ok_or_else(|| self.unsupported(f.id))?;
        let mut loops = Vec::new();
        let mut used = Vec::new();
        for b in as_list(r.params.get(1)) {
            let b = as_ref(Some(b)).ok_or("a face with a broken boundary")?;
            let bound = self.file.simple(b).ok_or_else(|| self.unsupported(b))?;
            let l = as_ref(bound.params.get(1)).ok_or("a face with a broken boundary")?;
            let mut points = self.bound(l, lines, &mut used)?;
            if is_false(bound.params.get(2)) {
                points.reverse();
            }
            points.dedup();
            while points.len() > 1 && points.first() == points.last() {
                points.pop();
            }
            // A loop that is one vertex only marks a pole.
            if points.len() > 1 {
                loops.push(points);
            }
        }
        // A facet needs no surface: its corners say the plane.
        let (surface, flip) = if r.name == "FACE" {
            (plane_through(loops.first().ok_or("an empty face")?)?, false)
        } else {
            self.surface_of(f.id)?
        };
        let mut mesh = face::mesh(&surface, flip, &loops, tol)?;
        if f.turned {
            for t in &mut mesh.triangles {
                t.swap(1, 2);
            }
        }
        let kind = match &surface {
            Surface::Plane(p) => FaceKind::Plane {
                origin: p.o,
                normal: if flip != f.turned { -p.z } else { p.z },
            },
            Surface::Cylinder { f, r } => FaceKind::Cylinder {
                origin: f.o,
                axis: f.z,
                radius: *r,
            },
            _ => FaceKind::Other,
        };
        Ok(Meshed { mesh, kind, used })
    }

    /// The points along a boundary loop, the last one short of the first.
    fn bound(&self, id: u64, lines: &mut Lines, used: &mut Vec<u64>) -> Result<Vec<Vec3>, String> {
        let r = self.file.simple(id).ok_or_else(|| self.unsupported(id))?;
        let mut out: Vec<Vec3> = Vec::new();
        match r.name {
            "VERTEX_LOOP" => {}
            "POLY_LOOP" => {
                for p in as_list(r.params.get(1)) {
                    let p = as_ref(Some(p)).and_then(|p| self.file.point(p));
                    out.push(p.ok_or("a polygon with a broken corner")?);
                }
            }
            "EDGE_LOOP" => {
                let mut parts: Vec<Vec<Vec3>> = Vec::new();
                for o in as_list(r.params.get(1)) {
                    let o = as_ref(Some(o)).and_then(|o| self.file.simple(o));
                    let o = o
                        .filter(|o| o.name == "ORIENTED_EDGE")
                        .ok_or("a boundary with a broken edge")?;
                    let e = as_ref(o.params.get(3)).ok_or("a boundary with a broken edge")?;
                    let line = match lines.points.get(&e) {
                        Some(l) => l,
                        None => {
                            let edge = match self.edges.get(&e) {
                                Some(Ok(x)) => x,
                                Some(Err(why)) => return Err(why.clone()),
                                None => return Err("a boundary with a broken edge".into()),
                            };
                            let tol = lines.tol * lines.finer.get(&e).unwrap_or(&1.0);
                            lines.points.entry(e).or_insert_with(|| edge.polyline(tol))
                        }
                    };
                    used.push(e);
                    let mut part = line.clone();
                    if is_false(o.params.get(4)) {
                        part.reverse();
                    }
                    parts.push(part);
                }
                chain(&mut parts);
                for p in parts {
                    out.extend(&p[..p.len() - 1]);
                }
            }
            _ => return Err(self.unsupported(id)),
        }
        Ok(out)
    }

    fn reals(&self, p: Option<&Param>) -> Vec<f64> {
        as_list(p).iter().filter_map(|x| as_real(Some(x))).collect()
    }

    /// A knot vector from its multiplicities and values.
    fn knots(
        &self,
        degree: usize,
        mults: Option<&Param>,
        knots: Option<&Param>,
        n: usize,
    ) -> Result<Knots, String> {
        let mults = self.reals(mults);
        let values = self.reals(knots);
        if mults.iter().sum::<f64>() > (n + degree + 2) as f64 {
            return Err("a B-spline whose knots do not fit its control points".into());
        }
        let k = mults
            .iter()
            .zip(&values)
            .flat_map(|(m, k)| std::iter::repeat_n(*k, m.max(0.0) as usize))
            .collect();
        Knots::new(degree, k, n)
    }

    /// The knots a B-spline without its own has by its kind.
    fn implied(kind: &str, degree: usize, n: usize) -> Result<Knots, String> {
        if degree == 0 || n <= degree {
            return Err("a B-spline whose knots do not fit its control points".into());
        }
        let k: Vec<f64> = match kind {
            "UNIFORM" => (0..n + degree + 1)
                .map(|i| i as f64 - degree as f64)
                .collect(),
            // Full multiplicity at the ends; between them single knots, or for a Bézier
            // spline as many as its degree.
            _ => {
                let bezier = kind == "BEZIER";
                (0..n + degree + 1)
                    .map(|i| {
                        let inner = if bezier { (n - 1) / degree } else { n - degree };
                        let at = if i <= degree {
                            0
                        } else if bezier {
                            1 + (i - degree - 1) / degree
                        } else {
                            i - degree
                        };
                        at.min(inner) as f64
                    })
                    .collect()
            }
        };
        Knots::new(degree, k, n)
    }

    fn control(
        &self,
        points: &[Param],
        weights: Option<&[f64]>,
    ) -> Result<Vec<Homogeneous>, String> {
        points
            .iter()
            .enumerate()
            .map(|(k, p)| {
                let p = as_ref(Some(p)).and_then(|p| self.file.point(p));
                let w = match weights {
                    Some(w) => *w.get(k).unwrap_or(&0.0),
                    None => 1.0,
                };
                if w <= 0.0 {
                    return Err("a B-spline with a weight that is not positive".into());
                }
                Ok(homogeneous(p.ok_or("a B-spline with a broken point")?, w))
            })
            .collect()
    }

    /// The B-spline's parts whichever way it is written: its own record without the name,
    /// its knot record, its weights and its kind.
    fn spline<'s>(&'s self, id: u64, what: &str) -> Option<Spline<'s, 'a>> {
        let records = self.file.records(id);
        let base = format!("B_SPLINE_{what}");
        let with_knots = format!("{base}_WITH_KNOTS");
        let rational = format!("RATIONAL_{base}");
        let kind = ["QUASI_UNIFORM", "BEZIER", "UNIFORM"]
            .into_iter()
            .find(|k| records.iter().any(|r| r.name == format!("{k}_{what}")));
        if let [r] = records {
            // The curve's own parameters come before the knots: 5 or 7, after the name.
            let own = if what == "CURVE" { 5 } else { 7 };
            if r.name != with_knots && kind.is_none() {
                return None;
            }
            let p = r.params.get(1..)?;
            return Some(Spline {
                own: p,
                knots: (r.name == with_knots).then(|| p.get(own..)).flatten(),
                weights: None,
                kind,
            });
        }
        let find = |n: &str| records.iter().find(|r| r.name == n);
        Some(Spline {
            own: &find(&base)?.params,
            knots: find(&with_knots).map(|r| r.params.as_slice()),
            weights: find(&rational).and_then(|r| r.params.first()),
            kind,
        })
    }

    fn real(&self, r: &Record, k: usize) -> Result<f64, String> {
        as_real(r.params.get(k)).ok_or_else(|| format!("{} without a value", r.name))
    }

    fn frame(&self, r: &Record) -> Result<Frame, String> {
        as_ref(r.params.get(1))
            .and_then(|a| self.file.frame(a))
            .ok_or_else(|| format!("{} without its placement", r.name))
    }

    /// A vector in mm.
    fn vector(&self, id: Option<u64>) -> Option<Vec3> {
        let r = self.file.simple(id?).filter(|r| r.name == "VECTOR")?;
        let size = as_real(r.params.get(2))? * self.file.length;
        (size != 0.0)
            .then(|| self.file.direction(as_ref(r.params.get(1))))
            .flatten()
            .map(|d| d * size)
    }

    fn curve(&self, id: u64, depth: usize) -> Result<Curve, String> {
        if depth > MAX_DEPTH {
            return Err("curves built on themselves".into());
        }
        if let Some(s) = self.spline(id, "CURVE") {
            let degree = as_real(s.own.first()).unwrap_or(0.0) as usize;
            let points = as_list(s.own.get(1));
            let weights = s.weights.map(|w| self.reals(Some(w)));
            let knots = match (s.knots, s.kind) {
                (Some(k), _) => self.knots(degree, k.first(), k.get(1), points.len())?,
                (None, Some(kind)) => Self::implied(kind, degree, points.len())?,
                (None, None) => return Err(self.unsupported(id)),
            };
            return Ok(Curve::Nurbs {
                knots,
                points: self.control(points, weights.as_deref())?,
            });
        }
        let r = self.file.simple(id).ok_or_else(|| self.unsupported(id))?;
        let inner = |k: usize| {
            let c =
                as_ref(r.params.get(k)).ok_or_else(|| format!("{} without its curve", r.name))?;
            self.curve(c, depth + 1)
        };
        let size = |k: usize| {
            let x = self.real(r, k)? * self.file.length;
            if x > 0.0 {
                Ok(x)
            } else {
                Err(format!("{} without a size", r.name))
            }
        };
        Ok(match r.name {
            "LINE" => Curve::Line {
                p: as_ref(r.params.get(1))
                    .and_then(|p| self.file.point(p))
                    .ok_or("a line without its point")?,
                d: self
                    .vector(as_ref(r.params.get(2)))
                    .ok_or("a line without its direction")?,
            },
            "CIRCLE" => Curve::Ellipse {
                f: self.frame(r)?,
                a: size(2)?,
                b: size(2)?,
            },
            "ELLIPSE" => Curve::Ellipse {
                f: self.frame(r)?,
                a: size(2)?,
                b: size(3)?,
            },
            "HYPERBOLA" => Curve::Hyperbola {
                f: self.frame(r)?,
                a: size(2)?,
                b: size(3)?,
            },
            "PARABOLA" => Curve::Parabola {
                f: self.frame(r)?,
                focal: size(2)?,
            },
            "POLYLINE" => {
                let p: Option<Vec<Vec3>> = as_list(r.params.get(1))
                    .iter()
                    .map(|p| self.file.point(as_ref(Some(p))?))
                    .collect();
                Curve::Polyline(p.filter(|p| p.len() > 1).ok_or("a broken polyline")?)
            }
            "SURFACE_CURVE" | "SEAM_CURVE" | "INTERSECTION_CURVE" => inner(1)?,
            "TRIMMED_CURVE" => {
                let basis = inner(1)?;
                let angular = matches!(basis, Curve::Ellipse { .. });
                let by_point = matches!(r.params.get(5), Some(Param::Enumeration("CARTESIAN")));
                let at = |k: usize| {
                    let l = as_list(r.params.get(k));
                    let point = l
                        .iter()
                        .find_map(|p| self.file.point(as_ref(Some(p))?))
                        .map(|p| basis.nearest(p, None));
                    let value = l
                        .iter()
                        .find_map(|p| as_real(Some(p)))
                        .map(|t| if angular { t * self.file.angle } else { t });
                    if by_point {
                        point.or(value)
                    } else {
                        value.or(point)
                    }
                    .ok_or("a trimmed curve without its ends")
                };
                let (from, mut to) = (at(2)?, at(3)?);
                let forward = !is_false(r.params.get(4));
                if let Some(p) = basis.period() {
                    let turn = (to - from).rem_euclid(p);
                    to = match (forward, turn < p * 1e-9) {
                        (true, true) => from + p,
                        (true, false) => from + turn,
                        (false, _) => from + turn - p,
                    };
                }
                Curve::Trimmed {
                    basis: Box::new(basis),
                    from,
                    to,
                }
            }
            "COMPOSITE_CURVE" => {
                let mut parts = Vec::new();
                for s in as_list(r.params.get(1)) {
                    let s = as_ref(Some(s))
                        .and_then(|s| self.file.simple(s))
                        .ok_or("a broken composite curve")?;
                    let c = as_ref(s.params.get(2)).ok_or("a broken composite curve")?;
                    let c = self.curve(c, depth + 1)?;
                    parts.push(if is_false(s.params.get(1)) {
                        let (from, to) = c.range();
                        Curve::Trimmed {
                            basis: Box::new(c),
                            from: to,
                            to: from,
                        }
                    } else {
                        c
                    });
                }
                if parts.is_empty() {
                    return Err("a broken composite curve".into());
                }
                Curve::Composite(parts)
            }
            "OFFSET_CURVE_3D" => Curve::Offset {
                basis: Box::new(inner(1)?),
                distance: self.real(r, 2)? * self.file.length,
                reference: self
                    .file
                    .direction(as_ref(r.params.get(4)))
                    .ok_or("an offset curve without its direction")?,
            },
            _ => return Err(self.unsupported(id)),
        })
    }

    /// The surface `id`, and whether it stands for one that looks the other way.
    fn surface(&self, id: u64, depth: usize) -> Result<(Surface, bool), String> {
        if depth > MAX_DEPTH {
            return Err("surfaces built on themselves".into());
        }
        if let Some(s) = self.spline(id, "SURFACE") {
            let degree = |k: usize| as_real(s.own.get(k)).unwrap_or(0.0) as usize;
            let rows = as_list(s.own.get(2));
            let nv = as_list(rows.first()).len();
            let mut points = Vec::with_capacity(rows.len() * nv);
            for (k, row) in rows.iter().enumerate() {
                let row = as_list(Some(row));
                if row.len() != nv {
                    return Err("a B-spline surface with uneven rows".into());
                }
                let weights = s.weights.map(|w| self.reals(as_list(Some(w)).get(k)));
                points.extend(self.control(row, weights.as_deref())?);
            }
            let (u, v) = match (s.knots, s.kind) {
                (Some(k), _) => (
                    self.knots(degree(0), k.first(), k.get(2), rows.len())?,
                    self.knots(degree(1), k.get(1), k.get(3), nv)?,
                ),
                (None, Some(kind)) => (
                    Self::implied(kind, degree(0), rows.len())?,
                    Self::implied(kind, degree(1), nv)?,
                ),
                (None, None) => return Err(self.unsupported(id)),
            };
            return Ok((
                Surface::Nurbs(Box::new(Nurbs::new(u, v, points, nv))),
                false,
            ));
        }
        let r = self.file.simple(id).ok_or_else(|| self.unsupported(id))?;
        let size = |k: usize| {
            let x = self.real(r, k)? * self.file.length;
            if x > 0.0 {
                Ok(x)
            } else {
                Err(format!("{} without a size", r.name))
            }
        };
        let inner = || {
            let s =
                as_ref(r.params.get(1)).ok_or_else(|| format!("{} without its surface", r.name))?;
            self.surface(s, depth + 1)
        };
        let profile = || {
            let c =
                as_ref(r.params.get(1)).ok_or_else(|| format!("{} without its curve", r.name))?;
            self.curve(c, depth + 1)
        };
        let plain = |s: Surface| Ok((s, false));
        match r.name {
            "PLANE" => plain(Surface::Plane(self.frame(r)?)),
            "CYLINDRICAL_SURFACE" => plain(Surface::Cylinder {
                f: self.frame(r)?,
                r: size(2)?,
            }),
            "CONICAL_SURFACE" => {
                let slope = (self.real(r, 3)? * self.file.angle).tan();
                let f = self.frame(r)?;
                let radius = self.real(r, 2)? * self.file.length;
                if slope.abs() < 1e-9 {
                    return plain(Surface::Cylinder { f, r: radius });
                }
                plain(Surface::Cone {
                    f,
                    r: radius,
                    slope,
                })
            }
            "SPHERICAL_SURFACE" => plain(Surface::Sphere {
                f: self.frame(r)?,
                r: size(2)?,
            }),
            "TOROIDAL_SURFACE" | "DEGENERATE_TOROIDAL_SURFACE" => plain(Surface::Torus {
                f: self.frame(r)?,
                major: self.real(r, 2)? * self.file.length,
                minor: size(3)?,
            }),
            "SURFACE_OF_LINEAR_EXTRUSION" => {
                let d = self
                    .vector(as_ref(r.params.get(2)))
                    .ok_or("an extrusion without its direction")?;
                Ok(Surface::extrusion(profile()?, d))
            }
            "SURFACE_OF_REVOLUTION" => {
                let axis = as_ref(r.params.get(2))
                    .and_then(|a| self.file.frame(a))
                    .ok_or("a revolution without its axis")?;
                Ok(Surface::revolution(profile()?, axis.o, axis.z))
            }
            "OFFSET_SURFACE" => {
                let (s, flip) = inner()?;
                let d = self.real(r, 2)? * self.file.length;
                // The distance counts along the normal of the surface as the file has it.
                let (s, turned) = Surface::offset(s, if flip { -d } else { d });
                Ok((s, flip != turned))
            }
            // The face's own boundary lies within these.
            "RECTANGULAR_TRIMMED_SURFACE" => {
                let (s, flip) = inner()?;
                let turned = is_false(r.params.get(6)) != is_false(r.params.get(7));
                Ok((s, flip != turned))
            }
            "CURVE_BOUNDED_SURFACE" => inner(),
            _ => Err(self.unsupported(id)),
        }
    }
}

struct Spline<'s, 'a> {
    own: &'s [Param<'a>],
    knots: Option<&'s [Param<'a>]>,
    weights: Option<&'s Param<'a>>,
    kind: Option<&'static str>,
}

/// Turns the parts of a loop that run against the ones around them: some files say the
/// wrong direction for an edge.
fn chain(parts: &mut [Vec<Vec3>]) {
    let n = parts.len();
    let ends = |p: &[Vec3]| (p[0], p[p.len() - 1]);
    let meet = |a: Vec3, b: Vec3| (a - b).length() < 1e-4;
    for k in 0..n {
        let before = ends(&parts[(k + n - 1) % n]).1;
        let after = ends(&parts[(k + 1) % n]).0;
        let (from, to) = ends(&parts[k]);
        if !meet(before, from) && !meet(to, after) && meet(before, to) && meet(from, after) {
            parts[k].reverse();
        }
    }
}

/// The plane of a polygon, its normal seeing the corners counter-clockwise (Newell).
fn plane_through(points: &[Vec3]) -> Result<Surface, String> {
    let o = points[0];
    let n = points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .fold(Vec3::default(), |n, (a, b)| n + (*a - o).cross(*b - o));
    if n.length() < 1e-12 {
        return Err("a facet without an area".into());
    }
    Ok(Surface::Plane(Frame::new(o, n.normalized(), points[1] - o)))
}
