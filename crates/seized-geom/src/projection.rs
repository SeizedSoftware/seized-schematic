//! Model views on the CPU (T8.15, ADR-0124): models projected onto a view plane, their edges
//! split into visible and hidden runs by a depth buffer, and their triangles for shading.
//! No GPU is involved, so printing, PDF and DXF can draw the result.

use std::collections::HashMap;

use crate::model3d::{FaceKind, Model, Rigid};
use crate::view3d::Vec3;

/// A point on the view plane (model millimetres, x right, y up).
pub type P2 = (f64, f64);

/// The view plane's axes in world coordinates: right, up, and towards the viewer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Basis {
    pub right: Vec3,
    pub up: Vec3,
    pub toward: Vec3,
}

impl Basis {
    /// From the viewport's basis (right, up, forward).
    pub fn from_view(view: crate::view3d::View) -> Basis {
        let (right, up, forward) = crate::view3d::basis(view);
        Basis {
            right,
            up,
            toward: -forward,
        }
    }

    /// Looking at a plane with normal `normal` (towards the viewer) and in-plane axis `x`.
    pub fn facing(normal: Vec3, x: Vec3) -> Basis {
        let toward = normal * (1.0 / normal.length().max(1e-12));
        let right = x * (1.0 / x.length().max(1e-12));
        Basis {
            right,
            up: toward.cross(right),
            toward,
        }
    }

    /// Point `p` on the view plane, with its depth (larger is nearer).
    pub fn project(&self, p: Vec3) -> (f64, f64, f64) {
        (p.dot(self.right), p.dot(self.up), p.dot(self.toward))
    }
}

/// A model placed in the world.
#[derive(Debug, Clone, Copy)]
pub struct Instance<'a> {
    pub model: &'a Model,
    pub transform: Rigid,
    /// Its own index, returned with what it produced.
    pub tag: usize,
}

/// A projected line run.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub a: P2,
    pub b: P2,
    pub visible: bool,
    pub tag: usize,
}

/// A projected triangle for shading: its corners, mean depth (larger is nearer) and the
/// cosine of its normal with the view direction.
#[derive(Debug, Clone, PartialEq)]
pub struct Facet {
    pub corners: [P2; 3],
    pub depth: f64,
    pub light: f64,
    pub tag: usize,
}

/// What a projection produced.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Projected {
    pub runs: Vec<Run>,
    /// Front-facing triangles, far to near.
    pub facets: Vec<Facet>,
    /// The bounds of everything on the view plane: min, max.
    pub bounds: Option<(P2, P2)>,
}

/// The projected bounds of `instances` (their vertices) on `basis`.
pub fn bounds(instances: &[Instance<'_>], basis: &Basis) -> Option<(P2, P2)> {
    let mut out: Option<(P2, P2)> = None;
    for i in instances {
        for p in &i.model.positions {
            let (x, y, _) = basis.project(i.transform.apply(*p));
            out = Some(match out {
                None => ((x, y), (x, y)),
                Some((lo, hi)) => ((lo.0.min(x), lo.1.min(y)), (hi.0.max(x), hi.1.max(y))),
            });
        }
    }
    out
}

/// The most cells along one side of the depth buffer: beyond it the cell grows.
const MAX_CELLS: f64 = 2048.0;

struct DepthBuffer {
    origin: P2,
    cell: f64,
    w: usize,
    h: usize,
    depth: Vec<f64>,
}

impl DepthBuffer {
    fn new((lo, hi): (P2, P2), cell: f64) -> DepthBuffer {
        let span = (hi.0 - lo.0).max(hi.1 - lo.1).max(1e-9);
        let cell = cell.max(span / MAX_CELLS);
        let w = ((hi.0 - lo.0) / cell).ceil() as usize + 2;
        let h = ((hi.1 - lo.1) / cell).ceil() as usize + 2;
        DepthBuffer {
            origin: (lo.0 - cell, lo.1 - cell),
            cell,
            w,
            h,
            depth: vec![f64::NEG_INFINITY; w * h],
        }
    }

    fn cell_of(&self, (x, y): P2) -> Option<(usize, usize)> {
        let i = ((x - self.origin.0) / self.cell).floor();
        let j = ((y - self.origin.1) / self.cell).floor();
        (i >= 0.0 && j >= 0.0 && (i as usize) < self.w && (j as usize) < self.h)
            .then_some((i as usize, j as usize))
    }

    /// Rasterises a triangle: each cell centre inside keeps the nearest depth.
    fn fill(&mut self, t: [(f64, f64, f64); 3]) {
        let [a, b, c] = t;
        let area = (b.0 - a.0) * (c.1 - a.1) - (c.0 - a.0) * (b.1 - a.1);
        if area.abs() < 1e-12 {
            return;
        }
        let min_x = a.0.min(b.0).min(c.0);
        let max_x = a.0.max(b.0).max(c.0);
        let min_y = a.1.min(b.1).min(c.1);
        let max_y = a.1.max(b.1).max(c.1);
        let (Some((i0, j0)), Some((i1, j1))) =
            (self.cell_of((min_x, min_y)), self.cell_of((max_x, max_y)))
        else {
            return;
        };
        for j in j0..=j1 {
            let y = self.origin.1 + (j as f64 + 0.5) * self.cell;
            for i in i0..=i1 {
                let x = self.origin.0 + (i as f64 + 0.5) * self.cell;
                let w0 = ((b.0 - x) * (c.1 - y) - (c.0 - x) * (b.1 - y)) / area;
                let w1 = ((c.0 - x) * (a.1 - y) - (a.0 - x) * (c.1 - y)) / area;
                let w2 = 1.0 - w0 - w1;
                if w0 < -1e-9 || w1 < -1e-9 || w2 < -1e-9 {
                    continue;
                }
                let z = w0 * a.2 + w1 * b.2 + w2 * c.2;
                let k = j * self.w + i;
                if z > self.depth[k] {
                    self.depth[k] = z;
                }
            }
        }
    }

    /// Whether a point at depth `z` is in front of everything at its cell (within a few
    /// cells' worth of depth, so a surface's own edges stay visible).
    fn visible(&self, p: P2, z: f64, tolerance: f64) -> bool {
        // The nearest of the cell and its neighbours: an edge lies on the border of the
        // triangles it bounds, so its own cell may belong to a neighbour face.
        let Some((i, j)) = self.cell_of(p) else {
            return true;
        };
        let mut front = f64::NEG_INFINITY;
        for dj in [-1i64, 0, 1] {
            for di in [-1i64, 0, 1] {
                let (x, y) = (i as i64 + di, j as i64 + dj);
                if x < 0 || y < 0 || x as usize >= self.w || y as usize >= self.h {
                    continue;
                }
                let d = self.depth[y as usize * self.w + x as usize];
                // The minimum over neighbours that are covered at all decides: an edge is
                // hidden only when every surrounding cell lies clearly in front of it.
                if d > f64::NEG_INFINITY && (front == f64::NEG_INFINITY || d < front) {
                    front = d;
                }
            }
        }
        front == f64::NEG_INFINITY || z >= front - tolerance
    }
}

/// Two flat triangles meet in an edge where they bend by more than this (cosine of 30°).
const CREASE: f64 = 0.866;

/// The edges of a model in its own coordinates: its B-rep edges, plus the silhouette edges
/// of curved faces as seen along `toward_local` (mesh edges between a front- and a
/// back-facing triangle where either is not planar). A model without B-rep edges, such as an
/// imported mesh, has its open borders, creases and every silhouette edge instead.
fn edges(model: &Model, toward_local: Vec3) -> Vec<(Vec3, Vec3)> {
    let mut out: Vec<(Vec3, Vec3)> = Vec::new();
    for poly in &model.edges {
        for w in poly.windows(2) {
            out.push((w[0], w[1]));
        }
    }
    let mesh = model.edges.is_empty();
    let mut curved = vec![mesh; model.triangles.len()];
    for f in &model.faces {
        if !matches!(f.kind, FaceKind::Plane { .. }) {
            let end = (f.first + f.count) as usize;
            for c in curved
                .iter_mut()
                .take(end.min(model.triangles.len()))
                .skip(f.first as usize)
            {
                *c = true;
            }
        }
    }
    if !curved.iter().any(|c| *c) {
        return out;
    }
    // Faces and imported meshes repeat the corners they share: one index per place.
    let mut places: HashMap<[i64; 3], u32> = HashMap::new();
    let welded: Vec<u32> = model
        .positions
        .iter()
        .enumerate()
        .map(|(k, p)| {
            let key = [p.x, p.y, p.z].map(|v| (v * 1e4).round() as i64);
            *places.entry(key).or_insert(k as u32)
        })
        .collect();
    let normals: Vec<Vec3> = model
        .triangles
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|k| model.positions[k as usize]);
            let n = (b - a).cross(c - a);
            n * (1.0 / n.length().max(1e-12))
        })
        .collect();
    let facing: Vec<bool> = normals.iter().map(|n| n.dot(toward_local) > 1e-9).collect();
    let mut by_edge: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    for (k, t) in model.triangles.iter().enumerate() {
        // Triangles without an area say nothing about edges.
        if normals[k].length() < 0.5 {
            continue;
        }
        let t = t.map(|k| welded[k as usize]);
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            if a != b {
                by_edge.entry((a.min(b), a.max(b))).or_default().push(k);
            }
        }
    }
    let mut keys: Vec<&(u32, u32)> = by_edge.keys().collect();
    keys.sort();
    for key in keys {
        let drawn = match by_edge[key][..] {
            [t, u] => {
                (facing[t] != facing[u] && (curved[t] || curved[u]))
                    || (mesh && normals[t].dot(normals[u]) < CREASE)
            }
            // An open border; where more than two meet, bodies touch.
            _ => mesh,
        };
        if drawn {
            out.push((
                model.positions[key.0 as usize],
                model.positions[key.1 as usize],
            ));
        }
    }
    out
}

/// Projects `instances` on `basis` (ADR-0124): every edge split into visible and hidden runs
/// sampled every `cell` (model millimetres), and the front-facing triangles far to near.
pub fn project(instances: &[Instance<'_>], basis: &Basis, cell: f64) -> Projected {
    let Some(b) = bounds(instances, basis) else {
        return Projected::default();
    };
    let mut buffer = DepthBuffer::new(b, cell);
    let mut facets = Vec::new();
    for i in instances {
        for t in &i.model.triangles {
            let world = t.map(|k| i.transform.apply(i.model.positions[k as usize]));
            let p = world.map(|w| basis.project(w));
            buffer.fill(p);
            let n = (world[1] - world[0]).cross(world[2] - world[0]);
            let len = n.length();
            if len < 1e-12 {
                continue;
            }
            let light = n.dot(basis.toward) / len;
            // Faces seen edge-on (cosine ~1e-16) add nothing.
            if light > 1e-9 {
                facets.push(Facet {
                    corners: p.map(|q| (q.0, q.1)),
                    depth: (p[0].2 + p[1].2 + p[2].2) / 3.0,
                    light,
                    tag: i.tag,
                });
            }
        }
    }
    facets.sort_by(|a, b| a.depth.total_cmp(&b.depth));
    let step = buffer.cell;
    let tolerance = 3.0 * step;
    let mut runs = Vec::new();
    for i in instances {
        let toward_local = i.transform.inverse().apply_direction(basis.toward);
        for (a, b) in edges(i.model, toward_local) {
            let pa = basis.project(i.transform.apply(a));
            let pb = basis.project(i.transform.apply(b));
            let len = ((pb.0 - pa.0).powi(2) + (pb.1 - pa.1).powi(2)).sqrt();
            // An edge seen end-on is a point.
            if len < 1e-6 {
                continue;
            }
            let n = ((len / step).ceil() as usize).max(1);
            let at = |s: f64| {
                (
                    pa.0 + (pb.0 - pa.0) * s,
                    pa.1 + (pb.1 - pa.1) * s,
                    pa.2 + (pb.2 - pa.2) * s,
                )
            };
            // Runs of equal visibility, judged at the middle of each step.
            let mut start = 0.0;
            let mut state: Option<bool> = None;
            for k in 0..n {
                let s = (k as f64 + 0.5) / n as f64;
                let q = at(s);
                let v = buffer.visible((q.0, q.1), q.2, tolerance);
                match state {
                    None => state = Some(v),
                    Some(prev) if prev != v => {
                        let cut = k as f64 / n as f64;
                        let (p, q) = (at(start), at(cut));
                        runs.push(Run {
                            a: (p.0, p.1),
                            b: (q.0, q.1),
                            visible: prev,
                            tag: i.tag,
                        });
                        start = cut;
                        state = Some(v);
                    }
                    _ => {}
                }
            }
            let (p, q) = (at(start), at(1.0));
            runs.push(Run {
                a: (p.0, p.1),
                b: (q.0, q.1),
                visible: state.unwrap_or(true),
                tag: i.tag,
            });
        }
    }
    // Edges of one item that lie behind each other are one line, visible if any is.
    let key = |r: &Run| {
        let [a, b] = [r.a, r.b].map(|p| [p.0, p.1].map(|v| (v * 1e4).round() as i64));
        (r.tag, a.min(b), a.max(b))
    };
    runs.sort_by_key(|r| !r.visible);
    let mut seen = std::collections::HashSet::new();
    runs.retain(|r| seen.insert(key(r)));
    Projected {
        runs,
        facets,
        bounds: Some(b),
    }
}

/// The scales of the standard series (P3D-050: automatic scale), as 1:n, from 1:1 down to
/// 1:10000: 1, 2, 2.5, 5 and their decades.
pub fn standard_scales() -> Vec<f64> {
    let mut out = Vec::new();
    let mut decade = 1.0;
    while decade <= 1000.0 {
        for f in [1.0, 2.0, 2.5, 5.0] {
            out.push(f * decade);
        }
        decade *= 10.0;
    }
    out.push(10000.0);
    out
}

/// The 1:n at which content of `size` (model mm) fits `frame` (paper mm): the smallest
/// standard n with `fit_integer` false, the smallest whole n otherwise.
pub fn fitting_scale(size: P2, frame: P2, fit_integer: bool) -> f64 {
    let need = (size.0 / frame.0.max(1e-9)).max(size.1 / frame.1.max(1e-9));
    if fit_integer {
        return need.ceil().max(1.0);
    }
    standard_scales()
        .into_iter()
        .find(|n| *n >= need - 1e-9)
        .unwrap_or(10000.0)
}

/// A point turned by `quarter` × 90° counter-clockwise about the origin.
pub fn turn((x, y): P2, quarter: u8) -> P2 {
    match quarter % 4 {
        0 => (x, y),
        1 => (-y, x),
        2 => (-x, -y),
        _ => (y, -x),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model3d::Quat;
    use crate::view3d::{View, Viewpoint, v3};

    fn at(x: f64, y: f64, z: f64) -> Rigid {
        Rigid {
            translation: v3(x, y, z),
            rotation: Quat::IDENTITY,
        }
    }

    #[test]
    fn a_box_behind_another_shows_only_its_uncovered_edges() {
        // Front view: x right, z up. A big box in front of a small one hides it entirely;
        // in wire frame its edges remain as hidden runs.
        let front = Basis::from_view(Viewpoint::Front.view());
        let big = Model::cuboid(v3(0.0, 0.0, 0.0), v3(100.0, 10.0, 100.0));
        let small = Model::cuboid(v3(0.0, 0.0, 0.0), v3(20.0, 10.0, 20.0));
        let inst = [
            Instance {
                model: &big,
                transform: at(0.0, 0.0, 0.0),
                tag: 0,
            },
            Instance {
                model: &small,
                transform: at(40.0, 50.0, 40.0),
                tag: 1,
            },
        ];
        let p = project(&inst, &front, 0.5);
        let ((x0, y0), (x1, y1)) = p.bounds.unwrap();
        assert!((x1 - x0 - 100.0).abs() < 1e-9 && (y1 - y0 - 100.0).abs() < 1e-9);
        assert!(p.runs.iter().filter(|r| r.tag == 1).all(|r| !r.visible));
        assert!(p.runs.iter().filter(|r| r.tag == 0).any(|r| r.visible));
        // The big box's front face outline is visible all round.
        let visible: f64 = p
            .runs
            .iter()
            .filter(|r| r.tag == 0 && r.visible)
            .map(|r| ((r.b.0 - r.a.0).powi(2) + (r.b.1 - r.a.1).powi(2)).sqrt())
            .sum();
        assert!(visible >= 400.0 - 1.0, "{visible}");
        // The rear edges behind the front ones are not drawn again, nor those seen end-on.
        assert_eq!(p.runs.iter().filter(|r| r.tag == 0).count(), 4);
        // Only front-facing triangles: the front face's two.
        assert_eq!(p.facets.iter().filter(|f| f.tag == 0).count(), 2);
    }

    #[test]
    fn a_box_beside_another_is_visible_and_scales_fit() {
        let top = Basis::from_view(Viewpoint::Top.view());
        let a = Model::cuboid(v3(0.0, 0.0, 0.0), v3(10.0, 10.0, 10.0));
        let inst = [
            Instance {
                model: &a,
                transform: at(0.0, 0.0, 0.0),
                tag: 0,
            },
            Instance {
                model: &a,
                transform: at(50.0, 0.0, 0.0),
                tag: 1,
            },
        ];
        let p = project(&inst, &top, 0.25);
        assert!(p.runs.iter().filter(|r| r.tag == 1).any(|r| r.visible));
        assert_eq!(fitting_scale((600.0, 800.0), (180.0, 250.0), false), 5.0);
        assert_eq!(fitting_scale((600.0, 800.0), (180.0, 250.0), true), 4.0);
        assert_eq!(turn((1.0, 0.0), 1), (0.0, 1.0));
        let _ = View::default();
    }

    #[test]
    fn an_imported_mesh_shows_its_outline_but_not_its_triangles() {
        // P3D-050: a drum of 48 sides without B-rep edges, each triangle with its own
        // corners as mesh files give them.
        let mut drum = Model::default();
        let rim = |k: usize, z: f64| {
            let a = k as f64 * std::f64::consts::TAU / 48.0;
            v3(50.0 * a.cos(), 50.0 * a.sin(), z)
        };
        let mut add = |c: [Vec3; 3]| {
            let n = drum.positions.len() as u32;
            drum.positions.extend(c);
            drum.triangles.push([n, n + 1, n + 2]);
        };
        for k in 0..48 {
            let (a, b) = (rim(k, 0.0), rim(k + 1, 0.0));
            let (c, d) = (rim(k, 100.0), rim(k + 1, 100.0));
            add([a, b, d]);
            add([a, d, c]);
            add([v3(0.0, 0.0, 0.0), b, a]);
            add([v3(0.0, 0.0, 100.0), c, d]);
        }
        let front = Basis::from_view(Viewpoint::Front.view());
        // Both rims, and the two outlines of the round side.
        let lines = edges(&drum, front.toward);
        let upright = lines
            .iter()
            .filter(|(a, b)| (a.z - b.z).abs() > 1.0)
            .count();
        assert_eq!((lines.len(), upright), (98, 2));
    }
}
