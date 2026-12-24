//! Tessellating a B-rep face (ADR-0241): its boundary loops are taken into the surface's
//! parameters, closed over seams and poles, and triangulated there.
//!
//! The boundary's points are used as they are, so faces sharing an edge share its points and
//! a closed shell gives a closed mesh. Parameters are measured in steps that keep the
//! tolerance, which makes the Delaunay triangulation follow the curvature.

use std::collections::HashMap;

use seized_geom::view3d::{Vec3, v3};
use spade::handles::DirectedEdgeHandle;
use spade::{ConstrainedDelaunayTriangulation, Point2, Triangulation};

use super::curve::distance_to_segment;
use super::surface::{Pole, Surface, Uv, extent};

/// The most points placed inside one face.
const MAX_INNER: usize = 40_000;

/// A face's triangles, counter-clockwise seen from the side it faces.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Mesh {
    pub points: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
    /// The boundary's chords cross each other: they are too coarse for how close it comes
    /// to itself.
    pub crossed: bool,
}

/// A boundary in parameters: each corner with its point in space.
type Loop = Vec<(Uv, Vec3)>;

struct Bound {
    corners: Loop,
    /// Whole periods it runs through along u and v before it closes.
    turns: [i32; 2],
}

/// The part of `surface` inside `loops` (each a closed polyline without its last point
/// repeated, the face on its left), within `tol`. `flip`: the face looks against the
/// surface's normal. No loops: the whole surface, which must be closed.
pub fn mesh(surface: &Surface, flip: bool, loops: &[Vec<Vec3>], tol: f64) -> Result<Mesh, String> {
    let poles = surface.poles();
    let mut bounds = Vec::new();
    for l in loops {
        bounds.push(bound(surface, &poles, flip, l)?);
    }
    // How far apart parameters may be, over the region the boundary covers.
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for (uv, _) in bounds.iter().flat_map(|b| &b.corners) {
        for k in 0..2 {
            lo[k] = lo[k].min(uv[k]);
            hi[k] = hi[k].max(uv[k]);
        }
    }
    let whole = bounds.is_empty() || wraps_all(surface, &poles, flip, &bounds);
    for k in 0..2 {
        let turns = bounds.iter().any(|b| b.turns[1 - k] != 0);
        if whole || (turns && !poles.is_empty()) {
            let (a, b) = surface.range(k);
            lo[k] = lo[k].min(a);
            hi[k] = hi[k].max(b);
        }
    }
    let steps = surface.steps(lo, hi, tol);
    let region = Region {
        surface,
        poles: &poles,
        steps: scales(surface, lo, hi, steps),
        curved: steps.map(f64::is_finite),
    };
    let loops = region.close(bounds, flip, whole)?;
    let mut m = region.triangulate(&loops, tol)?;
    if flip {
        for t in &mut m.triangles {
            t.swap(1, 2);
        }
    }
    Ok(m)
}

/// The unit of each parameter in the triangulation. A straight direction gets its whole
/// extent as one unit, so points beside each other across it are joined.
fn scales(surface: &Surface, lo: Uv, hi: Uv, steps: Uv) -> Uv {
    if let Surface::Plane(_) = surface {
        let size = (hi[0] - lo[0]).max(hi[1] - lo[1]).max(1e-9);
        return [size; 2];
    }
    [0, 1].map(|k| {
        if steps[k].is_finite() {
            steps[k]
        } else {
            (hi[k] - lo[k]).max(1e-9)
        }
    })
}

/// Whether the boundary only cuts holes into a closed surface: no loop runs round it, and
/// together they leave the face outside.
fn wraps_all(surface: &Surface, poles: &[Pole], flip: bool, bounds: &[Bound]) -> bool {
    let closed = (0..2)
        .all(|k| surface.period(k).is_some() || poles.iter().filter(|p| p.axis == k).count() == 2);
    if !closed || bounds.iter().any(|b| b.turns != [0, 0]) {
        return false;
    }
    // A loop reaching all the way round runs along a seam: it outlines the face itself.
    let seam = (0..2).any(|k| {
        surface.period(k).is_some_and(|p| {
            bounds.iter().any(|b| {
                let v = b.corners.iter().map(|c| c.0[k]);
                let lo = v.clone().fold(f64::INFINITY, f64::min);
                v.fold(f64::NEG_INFINITY, f64::max) - lo > p * (1.0 - 1e-6)
            })
        })
    });
    if seam {
        return false;
    }
    let area: f64 = bounds.iter().map(|b| area(&b.corners)).sum();
    (area < 0.0) != flip
}

fn area(l: &Loop) -> f64 {
    let n = l.len();
    (0..n)
        .map(|i| {
            let (a, b) = (l[i].0, l[(i + 1) % n].0);
            (a[0] * b[1] - b[0] * a[1]) / 2.0
        })
        .sum()
}

/// Takes the polyline `points` into the surface's parameters, without jumps where it
/// crosses a seam and with both sides of a pole where it passes one.
fn bound(surface: &Surface, poles: &[Pole], flip: bool, points: &[Vec3]) -> Result<Bound, String> {
    let near = |p: Vec3| 1e-6 * (1.0 + p.length()).min(100.0);
    let pole = |p: Vec3| poles.iter().find(|o| (o.p - p).length() < near(p));
    let start = points
        .iter()
        .position(|p| pole(*p).is_none())
        .ok_or("a boundary that is one point")?;
    let n = points.len();
    let mut corners: Loop = Vec::with_capacity(n + 2);
    let mut at_pole: Option<(&Pole, Vec3)> = None;
    let mut last: Option<Uv> = None;
    // The first point again at the end tells how often the loop ran round.
    for i in 0..=n {
        let p = points[(start + i) % n];
        if let Some(o) = pole(p) {
            at_pole = Some((o, p));
            if let Some(uv) = last {
                let mut c = uv;
                c[o.axis] = o.t;
                if corners.last().is_none_or(|x| x.0 != c) {
                    corners.push((c, p));
                }
            }
            continue;
        }
        let mut uv = surface.invert(p, last);
        if uv.iter().any(|x| !x.is_finite()) {
            return Err("a boundary point off its surface".into());
        }
        if let (Some((o, tip)), Some(before)) = (at_pole.take(), last) {
            // The boundary keeps the face on its left, which says which way round the pole
            // it goes: against the free parameter at its upper end, with it at the lower.
            let free = 1 - o.axis;
            if let Some(period) = surface.period(free) {
                let upper = o.t > before[o.axis];
                let forward = (upper != (free == 0)) != flip;
                let d = (uv[free] - before[free]).rem_euclid(period);
                // Leaving as it came, along a seam, it goes all the way round.
                let seam = d.min(period - d) < period * 1e-6;
                uv[free] = before[free]
                    + match (forward, seam) {
                        (true, true) => period,
                        (false, true) => -period,
                        (true, false) => d,
                        (false, false) => d - period,
                    };
            }
            let mut c = uv;
            c[o.axis] = o.t;
            corners.push((c, tip));
        }
        last = Some(uv);
        corners.push((uv, p));
    }
    let (end, _) = corners.pop().expect("the first point again");
    let turns = [0, 1].map(|k| match surface.period(k) {
        Some(p) => ((end[k] - corners[0].0[k]) / p).round() as i32,
        None => 0,
    });
    if turns[0] != 0 && turns[1] != 0 || turns.iter().any(|t| t.abs() > 1) {
        return Err("a boundary running round its surface more than once".into());
    }
    Ok(Bound { corners, turns })
}

struct Region<'a> {
    surface: &'a Surface,
    poles: &'a [Pole],
    steps: Uv,
    curved: [bool; 2],
}

impl Region<'_> {
    /// The boundary as loops that close in the parameter plane: loops running round the
    /// surface are joined in pairs along a seam, or with a pole; the rest is moved by whole
    /// periods into the region so formed.
    fn close(&self, bounds: Vec<Bound>, flip: bool, whole: bool) -> Result<Vec<Loop>, String> {
        let (round, mut flat): (Vec<Bound>, Vec<Bound>) =
            bounds.into_iter().partition(|b| b.turns != [0, 0]);
        let mut out: Vec<Loop> = Vec::new();
        if whole {
            out.push(self.whole(&flat)?);
        } else if !round.is_empty() {
            let along = if round[0].turns[0] != 0 { 0 } else { 1 };
            if round.iter().any(|b| b.turns[along] == 0) {
                return Err("boundaries running round their surface both ways".into());
            }
            self.join(round, along, flip, &flat, &mut out)?;
        } else {
            // The largest loop is the outer one.
            flat.sort_by(|a, b| area(&b.corners).abs().total_cmp(&area(&a.corners).abs()));
            if flat.is_empty() {
                return Err("a face without a boundary on an open surface".into());
            }
            out.push(flat.remove(0).corners);
        }
        let outer = out.len();
        for b in flat {
            let mut l = b.corners;
            let inside = |l: &Loop| {
                let c = l[0].0;
                out[..outer].iter().any(|o| contains(o, c))
                    || out[..outer].iter().any(|o| contains(o, middle(l)))
            };
            if !inside(&l)
                && let Some(moved) = self.shifts().into_iter().find_map(|s| {
                    let m = shifted(&l, s);
                    inside(&m).then_some(m)
                })
            {
                l = moved;
            }
            out.push(l);
        }
        Ok(out)
    }

    /// Moves by whole periods, the shortest first.
    fn shifts(&self) -> Vec<Uv> {
        let mut v = Vec::new();
        let p = [0, 1].map(|k| self.surface.period(k));
        for i in [0.0, 1.0, -1.0, 2.0, -2.0] {
            for j in [0.0, 1.0, -1.0, 2.0, -2.0] {
                if (i != 0.0 && p[0].is_none()) || (j != 0.0 && p[1].is_none()) {
                    continue;
                }
                v.push([i * p[0].unwrap_or(0.0), j * p[1].unwrap_or(0.0)]);
            }
        }
        v
    }

    /// The point at `uv`, exactly the pole's where the surface has one.
    fn point(&self, uv: Uv) -> Vec3 {
        match self
            .poles
            .iter()
            .find(|p| (uv[p.axis] - p.t).abs() < 1e-9 * (1.0 + p.t.abs()))
        {
            Some(p) => p.p,
            None => self.surface.point(uv[0], uv[1]),
        }
    }

    /// The points between `a` and `b` in parameters, both excluded.
    fn between(&self, a: Uv, b: Uv) -> Loop {
        let n = (0..2)
            .map(|k| {
                if self.curved[k] {
                    (b[k] - a[k]).abs() / self.steps[k]
                } else {
                    0.0
                }
            })
            .fold(1.0, f64::max)
            .ceil()
            .min(512.0) as usize;
        (1..n)
            .map(|i| {
                let f = i as f64 / n as f64;
                let uv = [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f];
                (uv, self.point(uv))
            })
            .collect()
    }

    /// The outline of the whole closed surface, its seams where they cut no loop of `flat`.
    fn whole(&self, flat: &[Bound]) -> Result<Loop, String> {
        let mut lo = [0.0; 2];
        let mut hi = [0.0; 2];
        for k in 0..2 {
            let (a, b) = self.surface.range(k);
            let start = match self.surface.period(k) {
                Some(p) => gap(flat, k, p).unwrap_or(a),
                None => a,
            };
            (lo[k], hi[k]) = (start, start + b - a);
            let ends = self.poles.iter().filter(|p| p.axis == k).count();
            if self.surface.period(k).is_none() && ends != 2 {
                return Err("a face without a boundary on an open surface".into());
            }
        }
        let point = |uv: Uv| (uv, self.point(uv));
        let side = |a: Uv, b: Uv| {
            let mut v = vec![point(a)];
            v.extend(self.between(a, b));
            v
        };
        // Opposite sides are one line in space: the second takes the first one's points.
        let bottom = side(lo, [hi[0], lo[1]]);
        let left = side(lo, [lo[0], hi[1]]);
        let over = |l: &Loop, k: usize, first: Vec3| -> Loop {
            let mut v: Loop = l
                .iter()
                .skip(1)
                .rev()
                .map(|(uv, p)| {
                    let mut uv = *uv;
                    uv[k] = hi[k];
                    let own = self.surface.period(k).is_some();
                    (uv, if own { *p } else { self.point(uv) })
                })
                .collect();
            v.insert(0, (hi, first));
            v
        };
        let corner = point(hi).1;
        let mut right = over(&left, 0, corner);
        right.remove(0);
        right.reverse();
        let mut out = bottom.clone();
        out.push(point([hi[0], lo[1]]));
        out.extend(right);
        out.extend(over(&bottom, 1, corner));
        out.push(point([lo[0], hi[1]]));
        out.extend(left.into_iter().skip(1).rev());
        Ok(out)
    }

    /// Joins the loops running round the surface along axis `along` into closed outlines.
    fn join(
        &self,
        round: Vec<Bound>,
        along: usize,
        flip: bool,
        holes: &[Bound],
        out: &mut Vec<Loop>,
    ) -> Result<(), String> {
        let across = 1 - along;
        let period = self.surface.period(along).unwrap_or(0.0);
        // Each as a line one period long, the parameter rising, and whether the face lies
        // on its upper side.
        let mut lines: Vec<(Loop, bool)> = round
            .into_iter()
            .map(|b| {
                let forward = b.turns[along] > 0;
                let mut l = b.corners;
                if !forward {
                    l.reverse();
                }
                (l, (forward == (along == 0)) != flip)
            })
            .collect();
        let height = |l: &Loop| l.iter().map(|c| c.0[across]).sum::<f64>() / l.len() as f64;
        lines.sort_by(|a, b| height(&a.0).total_cmp(&height(&b.0)));
        while let Some(k) =
            lines
                .iter()
                .position(|l| l.1)
                .or(if lines.is_empty() { None } else { Some(0) })
        {
            let (low, up) = lines.remove(k);
            let h = height(&low);
            if up {
                // The nearest line above that closes it, a turn further on if need be.
                let turn = self.surface.period(across);
                let partner = lines
                    .iter()
                    .enumerate()
                    .filter(|(_, l)| !l.1)
                    .filter_map(|(i, l)| {
                        let d = height(&l.0) - h;
                        match turn {
                            Some(t) => Some((i, d.rem_euclid(t), d.rem_euclid(t) - d)),
                            None => (d >= -1e-9).then_some((i, d, 0.0)),
                        }
                    })
                    .min_by(|a, b| a.1.total_cmp(&b.1));
                if let Some((i, _, shift)) = partner {
                    let (mut high, _) = lines.remove(i);
                    for c in &mut high {
                        c.0[across] += shift;
                    }
                    out.push(self.strip(&low, &high, along, period, holes));
                    continue;
                }
            }
            // No partner: the face closes at the pole on its side.
            let pole = self
                .poles
                .iter()
                .filter(|p| p.axis == across && (p.t > h) == up)
                .min_by(|a, b| (a.t - h).abs().total_cmp(&(b.t - h).abs()))
                .ok_or("a boundary running round a surface that does not close")?;
            let mut l = low;
            let first = l[0];
            let mut end = first;
            end.0[along] += period;
            let mut top = [end.0, first.0];
            top.iter_mut().for_each(|c| c[across] = pole.t);
            let seam = self.between(first.0, top[1]);
            l.push(end);
            l.extend(seam.iter().map(|(uv, p)| {
                let mut uv = *uv;
                uv[along] += period;
                (uv, *p)
            }));
            l.push((top[0], pole.p));
            l.extend(
                self.between(top[0], top[1])
                    .into_iter()
                    .map(|c| (c.0, pole.p)),
            );
            l.push((top[1], pole.p));
            l.extend(seam.into_iter().rev());
            out.push(l);
        }
        Ok(())
    }

    /// The outline between two lines round the surface, cut open where it is narrowest and
    /// the cut meets no boundary.
    fn strip(&self, low: &Loop, high: &Loop, along: usize, period: f64, holes: &[Bound]) -> Loop {
        let unit = |uv: Uv| [uv[0] / self.steps[0], uv[1] / self.steps[1]];
        let mut cuts: Vec<(f64, usize, usize, f64)> = Vec::new();
        for (i, a) in low.iter().enumerate() {
            let best = high
                .iter()
                .enumerate()
                .map(|(j, b)| {
                    let shift = ((a.0[along] - b.0[along]) / period).round() * period;
                    let mut b = b.0;
                    b[along] += shift;
                    let (p, q) = (unit(a.0), unit(b));
                    ((p[0] - q[0]).hypot(p[1] - q[1]), i, j, shift)
                })
                .min_by(|a, b| a.0.total_cmp(&b.0));
            cuts.extend(best);
        }
        cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
        let free = |c: &(f64, usize, usize, f64)| {
            let a = low[c.1].0;
            let mut b = high[c.2].0;
            b[along] += c.3;
            [low, high]
                .into_iter()
                .map(|l| (l, true))
                .chain(holes.iter().map(|h| (&h.corners, false)))
                .all(|(l, open)| {
                    let n = l.len();
                    (0..n).all(|k| {
                        let p = l[k].0;
                        let mut q = l[(k + 1) % n].0;
                        if open && k + 1 == n {
                            q[along] += period;
                        }
                        [-2.0, -1.0, 0.0, 1.0, 2.0].iter().all(|s| {
                            let mv = |mut x: Uv| {
                                x[along] += s * period;
                                x
                            };
                            !crosses(a, b, mv(p), mv(q))
                        })
                    })
                })
        };
        let cut = *cuts.iter().find(|c| free(c)).unwrap_or(&cuts[0]);
        // Each line from its cut round to its cut again.
        let from = |l: &Loop, k: usize, shift: f64| -> Loop {
            let n = l.len();
            (0..=n)
                .map(|i| {
                    let (mut uv, p) = l[(k + i) % n];
                    uv[along] += shift + if k + i >= n { period } else { 0.0 };
                    (uv, p)
                })
                .collect()
        };
        let mut l = from(low, cut.1, 0.0);
        let top = from(high, cut.2, cut.3);
        let seam = self.between(l[0].0, top[0].0);
        l.extend(seam.iter().map(|(uv, p)| {
            let mut uv = *uv;
            uv[along] += period;
            (uv, *p)
        }));
        l.extend(top.into_iter().rev());
        l.extend(seam.into_iter().rev());
        l
    }

    fn triangulate(&self, loops: &[Loop], tol: f64) -> Result<Mesh, String> {
        let unit = |uv: Uv| Point2::new(uv[0] / self.steps[0], uv[1] / self.steps[1]);
        let fail = |_| "a boundary that is not finite".to_string();
        let mut cdt: ConstrainedDelaunayTriangulation<Point2<f64>> =
            ConstrainedDelaunayTriangulation::new();
        let mut points: HashMap<usize, Vec3> = HashMap::new();
        let mut sides = Vec::new();
        for l in loops {
            let mut handles = Vec::with_capacity(l.len());
            for (uv, p) in l {
                let h = cdt.insert(round(unit(*uv))).map_err(fail)?;
                points.entry(h.index()).or_insert(*p);
                handles.push(h);
            }
            for k in 0..handles.len() {
                let (a, b) = (handles[k], handles[(k + 1) % handles.len()]);
                if a != b {
                    sides.push((a, b));
                }
            }
        }
        // The outline as triangulated, so that inside means the same for both.
        let outline: Vec<[Point2<f64>; 2]> = sides
            .iter()
            .map(|(a, b)| [cdt.vertex(*a).position(), cdt.vertex(*b).position()])
            .collect();
        let mut out = Mesh::default();
        for &(a, b) in &sides {
            // Boundaries that cross are split where they do.
            if cdt.can_add_constraint(a, b) {
                cdt.add_constraint(a, b);
                // A corner on the chord: the next face would not have it there.
                out.crossed |= !cdt.exists_constraint(a, b);
            } else {
                cdt.add_constraint_and_split(a, b, |v| v);
                out.crossed = true;
            }
        }
        let inside = Inside::new(&outline);
        if self.curved == [true, true] {
            for q in inside.grid() {
                cdt.insert(q).map_err(fail)?;
            }
        }
        let at = |q: Point2<f64>| self.point([q.x * self.steps[0], q.y * self.steps[1]]);
        // Edges that stray from the surface get a point in their middle.
        if self.curved != [false, false] {
            for _ in 0..6 {
                let mut more = Vec::new();
                for e in cdt.undirected_edges() {
                    if e.is_constraint_edge() {
                        continue;
                    }
                    let [a, b] = e.vertices();
                    let (p, q) = (a.position(), b.position());
                    let m = Point2::new((p.x + q.x) / 2.0, (p.y + q.y) / 2.0);
                    let space = |h: usize, p| points.get(&h).copied().unwrap_or_else(|| at(p));
                    let (c, d) = (space(a.index(), p), space(b.index(), q));
                    if (at(m) - (c + d) * 0.5).length() > tol * 1.5
                        && (p.x - q.x).hypot(p.y - q.y) > 0.05
                        && inside.contains(m)
                        // On a side it would split an edge the next face has whole.
                        && !inside.close(m, 0.02)
                    {
                        more.push(m);
                    }
                }
                if more.is_empty() || cdt.num_vertices() + more.len() > MAX_INNER {
                    break;
                }
                for m in more {
                    cdt.insert(m).map_err(fail)?;
                }
            }
        }
        let sorted = |a: usize, b: usize| (a.min(b), a.max(b));
        // A line the outline runs along twice (a slit) parts nothing.
        let mut runs: HashMap<(usize, usize), usize> = HashMap::new();
        for (a, b) in &sides {
            *runs.entry(sorted(a.index(), b.index())).or_default() += 1;
        }
        let filled = fill(&cdt, |a, b| {
            runs.get(&sorted(a, b)).is_none_or(|n| n % 2 == 1)
        });
        let mut index: HashMap<usize, u32> = HashMap::new();
        for f in cdt.inner_faces() {
            let v = f.vertices();
            let c = v.map(|v| v.position());
            let centre = Point2::new(
                (c[0].x + c[1].x + c[2].x) / 3.0,
                (c[0].y + c[1].y + c[2].y) / 3.0,
            );
            if !filled
                .as_ref()
                .map_or_else(|| inside.contains(centre), |x| x[f.index()])
            {
                continue;
            }
            let t = v.map(|v| {
                *index.entry(v.index()).or_insert_with(|| {
                    out.points.push(
                        points
                            .get(&v.index())
                            .copied()
                            .unwrap_or_else(|| at(v.position())),
                    );
                    out.points.len() as u32 - 1
                })
            });
            // At a pole a triangle's side shrinks to nothing, and the triangle with it.
            let [a, b, c] = t.map(|i| out.points[i as usize]);
            if a != b && b != c && c != a {
                out.triangles.push(t);
            }
        }
        if out.triangles.is_empty() && loops.iter().any(|l| l.len() > 2) {
            let size = extent(loops.iter().flatten().map(|c| c.1));
            if size > tol {
                return Err("a boundary enclosing nothing".into());
            }
        }
        Ok(out)
    }
}

/// Which triangles lie inside, by index: counted from the outside over the boundary's edges.
/// Unlike a test of their centres this holds for slivers along a side, too. None when the
/// boundary does not part the plane, as where it crosses itself along a line.
fn fill(
    cdt: &ConstrainedDelaunayTriangulation<Point2<f64>>,
    parts: impl Fn(usize, usize) -> bool,
) -> Option<Vec<bool>> {
    let mut inside: Vec<Option<bool>> = vec![None; cdt.num_all_faces()];
    let outer = cdt.outer_face();
    inside[outer.index()] = Some(false);
    let mut stack = Vec::new();
    let mut visit = |e: DirectedEdgeHandle<'_, _, _, _, _>, from: bool, stack: &mut Vec<_>| {
        let [a, b] = e.vertices().map(|v| v.index());
        let wall = e.as_undirected().is_constraint_edge() && parts(a, b);
        let to = e.rev().face();
        match inside[to.index()] {
            Some(known) => known == (from != wall),
            None => {
                inside[to.index()] = Some(from != wall);
                stack.push((to.fix(), from != wall));
                true
            }
        }
    };
    for e in cdt.convex_hull() {
        // The hull's edges have the outer face on their left.
        let e = if e.face() == outer { e } else { e.rev() };
        if !visit(e, false, &mut stack) {
            return None;
        }
    }
    while let Some((f, side)) = stack.pop() {
        if let Some(f) = cdt.face(f).as_inner() {
            for e in f.adjacent_edges() {
                if !visit(e, side, &mut stack) {
                    return None;
                }
            }
        }
    }
    Some(inside.into_iter().map(|x| x == Some(true)).collect())
}

/// Values too small for the triangulation are zero.
fn round(p: Point2<f64>) -> Point2<f64> {
    let r = |x: f64| if x.abs() < 1e-30 { 0.0 } else { x };
    Point2::new(r(p.x), r(p.y))
}

fn middle(l: &Loop) -> Uv {
    let n = l.len() as f64;
    [0, 1].map(|k| l.iter().map(|c| c.0[k]).sum::<f64>() / n)
}

fn shifted(l: &Loop, s: Uv) -> Loop {
    l.iter()
        .map(|(uv, p)| ([uv[0] + s[0], uv[1] + s[1]], *p))
        .collect()
}

fn contains(l: &Loop, p: Uv) -> bool {
    let n = l.len();
    (0..n)
        .filter(|i| {
            let (a, b) = (l[*i].0, l[(i + 1) % n].0);
            (a[1] > p[1]) != (b[1] > p[1])
                && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
        })
        .count()
        % 2
        == 1
}

/// Whether the segments cross, or `p` lies on `a..b`, other than at the ends of `a..b`.
fn crosses(a: Uv, b: Uv, p: Uv, q: Uv) -> bool {
    let side = |a: Uv, b: Uv, c: Uv| {
        let v = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        let size = (b[0] - a[0]).hypot(b[1] - a[1]) * (c[0] - a[0]).hypot(c[1] - a[1]);
        if v.abs() <= 1e-10 * size { 0.0 } else { v }
    };
    let on = side(a, b, p);
    if on == 0.0 {
        let d = [b[0] - a[0], b[1] - a[1]];
        let t = ((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1]);
        return t > 1e-6 && t < 1.0 - 1e-6;
    }
    on * side(a, b, q) < 0.0 && side(p, q, a) * side(p, q, b) < 0.0
}

/// A value of parameter `k` that no loop covers, for the seam.
fn gap(flat: &[Bound], k: usize, period: f64) -> Option<f64> {
    let mut spans: Vec<(f64, f64)> = flat
        .iter()
        .map(|b| {
            let v = b.corners.iter().map(|c| c.0[k]);
            let lo = v.clone().fold(f64::INFINITY, f64::min);
            let hi = v.fold(f64::NEG_INFINITY, f64::max);
            let start = lo.rem_euclid(period);
            (start, start + hi - lo)
        })
        .collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let first = spans.first()?.0;
    let mut reach = spans[0].1;
    let mut best: Option<(f64, f64)> = None;
    for s in spans.iter().skip(1).copied().chain([(first + period, 0.0)]) {
        let free = s.0 - reach;
        if free > 0.0 && best.is_none_or(|b| free > b.0) {
            best = Some((free, reach + free / 2.0));
        }
        reach = reach.max(s.1);
    }
    best.map(|b| b.1)
}

/// Tests points against the outline, its sides sorted into horizontal bands.
struct Inside {
    lo: Point2<f64>,
    hi: Point2<f64>,
    bands: Vec<Vec<[Point2<f64>; 2]>>,
}

impl Inside {
    fn new(sides: &[[Point2<f64>; 2]]) -> Inside {
        let mut lo = Point2::new(f64::INFINITY, f64::INFINITY);
        let mut hi = Point2::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
        for p in sides.iter().flatten() {
            lo = Point2::new(lo.x.min(p.x), lo.y.min(p.y));
            hi = Point2::new(hi.x.max(p.x), hi.y.max(p.y));
        }
        let mut out = Inside {
            lo,
            hi,
            bands: vec![Vec::new(); (sides.len() / 4).clamp(1, 1024)],
        };
        for s in sides {
            let (a, b) = (out.band(s[0].y.min(s[1].y)), out.band(s[0].y.max(s[1].y)));
            for band in &mut out.bands[a..=b] {
                band.push(*s);
            }
        }
        out
    }

    fn band(&self, y: f64) -> usize {
        let n = self.bands.len();
        let f = (y - self.lo.y) / (self.hi.y - self.lo.y).max(f64::MIN_POSITIVE);
        ((f * n as f64) as usize).min(n - 1)
    }

    fn contains(&self, p: Point2<f64>) -> bool {
        if p.y < self.lo.y || p.y > self.hi.y {
            return false;
        }
        self.bands[self.band(p.y)]
            .iter()
            .filter(|[a, b]| {
                (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x)
            })
            .count()
            % 2
            == 1
    }

    /// Whether a side comes within `d` of `p`.
    fn close(&self, p: Point2<f64>, d: f64) -> bool {
        self.bands[self.band(p.y - d)..=self.band(p.y + d)]
            .iter()
            .flatten()
            .any(|[a, b]| {
                let q = |p: &Point2<f64>| v3(p.x, p.y, 0.0);
                distance_to_segment(q(&p), q(a), q(b)) < d
            })
    }

    /// Points a unit apart inside the outline, coarser where that would be too many, and
    /// none close to a side.
    fn grid(&self) -> Vec<Point2<f64>> {
        let size = [self.hi.x - self.lo.x, self.hi.y - self.lo.y];
        let mut n = size.map(|s| s.ceil().max(1.0));
        let many = n[0] * n[1] / (MAX_INNER as f64 / 2.0);
        if many > 1.0 {
            n = n.map(|n| (n / many.sqrt()).ceil().max(1.0));
        }
        let h = [size[0] / n[0], size[1] / n[1]];
        let mut out = Vec::new();
        for i in 1..n[0] as usize {
            for j in 1..n[1] as usize {
                let p = Point2::new(self.lo.x + h[0] * i as f64, self.lo.y + h[1] * j as f64);
                if !self.contains(p) {
                    continue;
                }
                if !self.close(p, 0.25) {
                    out.push(p);
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::super::curve::{Curve, Frame};
    use super::*;
    use std::f64::consts::{PI, TAU};

    const TOL: f64 = 0.02;

    fn frame() -> Frame {
        Frame::new(v3(0.0, 0.0, 0.0), v3(0.0, 0.0, 1.0), v3(1.0, 0.0, 0.0))
    }

    /// The surface's points along a line in its parameters.
    fn walk(s: &Surface, from: Uv, to: Uv, n: usize) -> Vec<Vec3> {
        (0..n)
            .map(|i| {
                let f = i as f64 / n as f64;
                s.point(
                    from[0] + (to[0] - from[0]) * f,
                    from[1] + (to[1] - from[1]) * f,
                )
            })
            .collect()
    }

    fn area(m: &Mesh) -> f64 {
        m.triangles
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| m.points[i as usize]);
                (b - a).cross(c - a).length() / 2.0
            })
            .sum()
    }

    /// Every triangle looks to the surface's own side, or away from it when flipped.
    fn faces(m: &Mesh, s: &Surface, flip: bool) {
        for t in &m.triangles {
            let [a, b, c] = t.map(|i| m.points[i as usize]);
            let n = (b - a).cross(c - a);
            if n.length() < 1e-9 {
                continue;
            }
            let uv = s.invert((a + b + c) * (1.0 / 3.0), None);
            assert_eq!(n.dot(s.normal(uv[0], uv[1])) < 0.0, flip);
        }
    }

    /// The edges with a triangle on one side only.
    fn open(m: &Mesh) -> usize {
        let key = |i: u32| {
            let p = m.points[i as usize];
            [p.x, p.y, p.z].map(|c| (c * 1e6).round() as i64)
        };
        let mut e: HashMap<_, i32> = HashMap::new();
        for t in &m.triangles {
            for k in 0..3 {
                let (a, b) = (key(t[k]), key(t[(k + 1) % 3]));
                *e.entry((a.min(b), a.max(b))).or_default() += if a < b { 1 } else { -1 };
            }
        }
        e.values().filter(|n| **n != 0).count()
    }

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < b * 0.02, "{a} instead of {b}");
    }

    #[test]
    fn a_plane_with_a_hole_keeps_the_hole() {
        let s = Surface::Plane(frame());
        let square = |r: f64| {
            vec![
                v3(-r, -r, 0.0),
                v3(r, -r, 0.0),
                v3(r, r, 0.0),
                v3(-r, r, 0.0),
            ]
        };
        let mut hole = square(1.0);
        hole.reverse();
        let m = mesh(&s, false, &[square(5.0), hole], TOL).unwrap();
        close(area(&m), 96.0);
        faces(&m, &s, false);
        assert_eq!(open(&m), 8, "only the boundary's sides are open");
    }

    #[test]
    fn a_cylinder_is_closed_round_by_two_circles_or_by_a_seam() {
        let s = Surface::Cylinder { f: frame(), r: 5.0 };
        let n = 60;
        let bottom = walk(&s, [0.0, 0.0], [TAU, 0.0], n);
        let top = walk(&s, [TAU + 1.0, 40.0], [1.0, 40.0], n);
        let two = mesh(&s, false, &[bottom.clone(), top.clone()], TOL).unwrap();
        close(area(&two), TAU * 5.0 * 40.0);
        faces(&two, &s, false);
        assert_eq!(open(&two), 2 * n);
        let mut one = bottom;
        one.push(s.point(0.0, 0.0));
        one.extend(walk(&s, [TAU, 40.0], [0.0, 40.0], n));
        one.push(s.point(0.0, 40.0));
        let seam = mesh(&s, false, &[one], TOL).unwrap();
        close(area(&seam), TAU * 5.0 * 40.0);
        assert_eq!(open(&seam), 2 * n);
        // A bore: the same boundaries the other way round, the face looking inward.
        let bore: Vec<Vec<Vec3>> = [walk(&s, [TAU, 0.0], [0.0, 0.0], n), {
            let mut t = top;
            t.reverse();
            t
        }]
        .into();
        let m = mesh(&s, true, &bore, TOL).unwrap();
        close(area(&m), TAU * 5.0 * 40.0);
        faces(&m, &s, true);
    }

    #[test]
    fn a_hole_across_a_cylinders_seam_is_cut() {
        let s = Surface::Cylinder { f: frame(), r: 5.0 };
        let n = 60;
        // A window 1 rad wide and 10 mm high over the angle 0, where the parameter jumps.
        let mut hole = Vec::new();
        for (a, b) in [
            ([-0.5, 15.0], [-0.5, 25.0]),
            ([-0.5, 25.0], [0.5, 25.0]),
            ([0.5, 25.0], [0.5, 15.0]),
            ([0.5, 15.0], [-0.5, 15.0]),
        ] {
            hole.extend(walk(&s, a, b, 10));
        }
        let m = mesh(
            &s,
            false,
            &[
                walk(&s, [0.0, 0.0], [TAU, 0.0], n),
                walk(&s, [TAU, 40.0], [0.0, 40.0], n),
                hole,
            ],
            TOL,
        )
        .unwrap();
        close(area(&m), TAU * 5.0 * 40.0 - 50.0);
        assert_eq!(open(&m), 2 * n + 40);
    }

    #[test]
    fn spheres_and_cones_close_at_their_poles() {
        let s = Surface::Sphere { f: frame(), r: 5.0 };
        let whole = mesh(&s, false, &[], TOL).unwrap();
        close(area(&whole), 4.0 * PI * 25.0);
        faces(&whole, &s, false);
        assert_eq!(open(&whole), 0);
        // The cap above, then the rest below the same circle.
        let n = 60;
        let v = 0.5_f64;
        let ring = walk(&s, [0.0, v], [TAU, v], n);
        let cap = mesh(&s, false, std::slice::from_ref(&ring), TOL).unwrap();
        close(area(&cap), TAU * 25.0 * (1.0 - v.sin()));
        assert_eq!(open(&cap), n);
        let back: Vec<Vec3> = ring.into_iter().rev().collect();
        let rest = mesh(&s, false, &[back], TOL).unwrap();
        close(area(&rest), TAU * 25.0 * (1.0 + v.sin()));
        // The whole sphere bounded by its seam, up and down again.
        let mut seam = walk(&s, [0.0, -PI / 2.0], [0.0, PI / 2.0], 20);
        seam.extend(walk(&s, [0.0, PI / 2.0], [0.0, -PI / 2.0], 20));
        let sewn = mesh(&s, false, &[seam], TOL).unwrap();
        close(area(&sewn), 4.0 * PI * 25.0);
        assert_eq!(open(&sewn), 0);
        // An eighth, through the pole.
        let mut eighth = walk(&s, [0.0, 0.0], [PI / 2.0, 0.0], 16);
        eighth.extend(walk(&s, [PI / 2.0, 0.0], [PI / 2.0, PI / 2.0], 16));
        eighth.extend(walk(&s, [0.0, PI / 2.0], [0.0, 0.0], 16));
        close(
            area(&mesh(&s, false, &[eighth], TOL).unwrap()),
            4.0 * PI * 25.0 / 8.0,
        );
        // A hole beside the poles, the face outside it.
        let mut hole = Vec::new();
        for (a, b) in [
            ([-0.3, -0.3], [-0.3, 0.3]),
            ([-0.3, 0.3], [0.3, 0.3]),
            ([0.3, 0.3], [0.3, -0.3]),
            ([0.3, -0.3], [-0.3, -0.3]),
        ] {
            hole.extend(walk(&s, a, b, 8));
        }
        let m = mesh(&s, false, &[hole], TOL).unwrap();
        close(area(&m), 25.0 * (4.0 * PI - 0.6 * 2.0 * 0.3_f64.sin()));
        assert_eq!(open(&m), 32);
        let c = Surface::Cone {
            f: frame(),
            r: 5.0,
            slope: -0.5,
        };
        let m = mesh(&c, false, &[walk(&c, [0.0, 0.0], [TAU, 0.0], n)], TOL).unwrap();
        close(area(&m), PI * 5.0 * 5.0_f64.hypot(10.0));
        assert_eq!(open(&m), n);
        faces(&m, &c, false);
    }

    #[test]
    fn a_torus_is_whole_or_cut_across_either_way() {
        let s = Surface::Torus {
            f: frame(),
            major: 10.0,
            minor: 2.0,
        };
        let whole = 4.0 * PI * PI * 20.0;
        let m = mesh(&s, false, &[], TOL).unwrap();
        close(area(&m), whole);
        assert_eq!(open(&m), 0);
        // A quarter bend between two circles round the tube.
        let n = 40;
        let m = mesh(
            &s,
            false,
            &[
                walk(&s, [0.0, TAU], [0.0, 0.0], n),
                walk(&s, [PI / 2.0, 0.0], [PI / 2.0, TAU], n),
            ],
            TOL,
        )
        .unwrap();
        close(area(&m), whole / 4.0);
        faces(&m, &s, false);
        assert_eq!(open(&m), 2 * n);
        // The outer half, between the circles over and under the tube's middle.
        let n = 80;
        let m = mesh(
            &s,
            false,
            &[
                walk(&s, [0.0, -PI / 2.0], [TAU, -PI / 2.0], n),
                walk(&s, [TAU, PI / 2.0], [0.0, PI / 2.0], n),
            ],
            TOL,
        )
        .unwrap();
        close(area(&m), TAU * 2.0 * (PI * 10.0 + 2.0 * 2.0));
        // The inner half, across the parameter's jump.
        let m = mesh(
            &s,
            false,
            &[
                walk(&s, [0.0, PI / 2.0], [TAU, PI / 2.0], n),
                walk(&s, [TAU, -PI / 2.0], [0.0, -PI / 2.0], n),
            ],
            TOL,
        )
        .unwrap();
        close(area(&m), TAU * 2.0 * (PI * 10.0 - 2.0 * 2.0));
    }

    #[test]
    fn a_turned_profile_ending_on_its_axis_closes_there() {
        // A half circle turned about its diameter is a sphere.
        let profile = Curve::Trimmed {
            basis: Box::new(Curve::Ellipse {
                f: Frame::new(v3(0.0, 0.0, 0.0), v3(0.0, -1.0, 0.0), v3(1.0, 0.0, 0.0)),
                a: 4.0,
                b: 4.0,
            }),
            from: -PI / 2.0,
            to: PI / 2.0,
        };
        let (s, _) = Surface::revolution(profile, v3(0.0, 0.0, 0.0), v3(0.0, 0.0, 1.0));
        let m = mesh(&s, false, &[], TOL).unwrap();
        close(area(&m), 4.0 * PI * 16.0);
        assert_eq!(open(&m), 0);
    }

    #[test]
    fn a_face_on_an_open_surface_needs_a_boundary() {
        assert!(mesh(&Surface::Plane(frame()), false, &[], TOL).is_err());
        let c = Surface::Cylinder { f: frame(), r: 1.0 };
        assert!(mesh(&c, false, &[walk(&c, [0.0, 0.0], [TAU, 0.0], 12)], TOL).is_err());
    }
}
