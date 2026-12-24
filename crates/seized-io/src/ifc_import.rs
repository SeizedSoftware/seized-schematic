//! IFC import (HLIB-055, HPRJ-042): IFC 2x3, 4 and 4.3 in the clear text of ISO 10303-21. The
//! products stand in the tree as the file aggregates and contains them, with their property
//! sets; their bodies are extrusions, revolutions, swept discs, solids of flat faces and
//! tessellations. What else a file has is left out and named; openings are not cut.

use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;

use seized_core::export3d::ModelNode;
use seized_geom::primitives::Primitive;
use seized_geom::view3d::{Mesh, Vec3, v3};

use crate::mesh_formats::build::{self, Budget, Mat};
use crate::step::curve::Frame;
use crate::step::face;
use crate::step::part21::{Exchange, Param, Record, parse};
use crate::step::structure::{as_list, as_real, as_ref, as_text, is_false, refs, strings};
use crate::step::surface::Surface;

/// Segments round a full circle.
const ROUND: f64 = 32.0;
/// How far chords may leave a flat face's outline: nothing is curved there.
const FLAT: f64 = 0.01;

struct File<'a> {
    data: Exchange<'a>,
    /// What the file's plane angles are multiplied by to be radians.
    angle: f64,
    budget: Budget,
}

/// A cross-section: its outline and the holes in it, in its plane.
struct Profile {
    outline: Vec<[f64; 2]>,
    holes: Vec<Vec<[f64; 2]>>,
}

fn circle(r: f64) -> Vec<[f64; 2]> {
    arc([r, r], 0.0, TAU, false)
}

/// Points of an ellipse with half axes `r` from angle `a` to `b`; the last one only when
/// asked for.
fn arc(r: [f64; 2], a: f64, b: f64, end: bool) -> Vec<[f64; 2]> {
    let n = ((b - a).abs() / TAU * ROUND).ceil().max(2.0) as usize;
    (0..n + usize::from(end))
        .map(|k| a + (b - a) * k as f64 / n as f64)
        .map(|t| [r[0] * t.cos(), r[1] * t.sin()])
        .collect()
}

fn rectangle(x: f64, y: f64) -> Vec<[f64; 2]> {
    let (x, y) = (x / 2.0, y / 2.0);
    vec![[-x, -y], [x, -y], [x, y], [-x, y]]
}

fn append(out: &mut ModelNode, m: Mesh) {
    let base = out.positions.len() as u32;
    out.positions.extend(m.positions);
    out.triangles
        .extend(m.triangles.into_iter().map(|t| t.map(|k| k + base)));
}

/// The flat face within `loops`, the first of which is its outline.
fn flat(out: &mut ModelNode, mut loops: Vec<Vec<Vec3>>) -> Result<(), String> {
    loops.retain(|l| l.len() >= 3);
    let Some(outline) = loops.first() else {
        return Ok(());
    };
    if loops.len() == 1 {
        build::polygon(out, outline);
        return Ok(());
    }
    let normal = |l: &[Vec3]| {
        (0..l.len()).fold(v3(0.0, 0.0, 0.0), |n, k| {
            n + (l[k] - l[0]).cross(l[(k + 1) % l.len()] - l[0])
        })
    };
    let n = normal(outline);
    if n.length() < 1e-12 {
        return Ok(());
    }
    let f = Frame::new(outline[0], n.normalized(), outline[1] - outline[0]);
    // The face lies on every loop's left, so its holes run the other way round.
    for hole in &mut loops[1..] {
        if normal(hole).dot(n) > 0.0 {
            hole.reverse();
        }
    }
    let m = face::mesh(&Surface::Plane(f), false, &loops, FLAT)?;
    let base = out.positions.len() as u32;
    out.positions.extend(m.points);
    out.triangles
        .extend(m.triangles.into_iter().map(|t| t.map(|k| k + base)));
    Ok(())
}

impl<'a> File<'a> {
    fn record(&self, id: u64) -> Result<&Record<'a>, String> {
        self.data
            .entities
            .get(&id)
            .and_then(|r| r.first())
            .ok_or_else(|| format!("no entity #{id}"))
    }

    fn of(&self, r: &Record<'a>, k: usize) -> Result<&Record<'a>, String> {
        let id = as_ref(r.params.get(k)).ok_or_else(|| format!("{} is incomplete", r.name))?;
        self.record(id)
    }

    fn all(&self, name: &'static str) -> impl Iterator<Item = (u64, &Record<'a>)> {
        self.data
            .order
            .iter()
            .filter_map(|id| Some((*id, self.data.entities.get(id)?.first()?)))
            .filter(move |(_, r)| r.name == name)
    }

    fn real(&self, r: &Record<'a>, k: usize) -> Result<f64, String> {
        as_real(r.params.get(k)).ok_or_else(|| format!("{} is incomplete", r.name))
    }

    /// The coordinates of a point or direction; a flat one lies at 0.
    fn vector(&self, r: &Record<'a>) -> Vec3 {
        let c: Vec<f64> = as_list(r.params.first())
            .iter()
            .filter_map(|p| as_real(Some(p)))
            .collect();
        let at = |k: usize| c.get(k).copied().unwrap_or(0.0);
        v3(at(0), at(1), at(2))
    }

    /// The point or direction parameter `k` names, if any.
    fn vector_at(&self, r: &Record<'a>, k: usize) -> Option<Vec3> {
        Some(self.vector(self.of(r, k).ok()?))
    }

    /// An axis placement, flat or in space.
    fn placement(&self, r: &Record<'a>) -> Mat {
        let o = self.vector_at(r, 0).unwrap_or(v3(0.0, 0.0, 0.0));
        let up = v3(0.0, 0.0, 1.0);
        let (z, x) = if r.name == "IFCAXIS2PLACEMENT2D" {
            (up, self.vector_at(r, 1))
        } else {
            (self.vector_at(r, 1).unwrap_or(up), self.vector_at(r, 2))
        };
        let f = Frame::new(o, z.normalized(), x.unwrap_or(v3(1.0, 0.0, 0.0)));
        build::from_axes(f.x, f.y, f.z, f.o)
    }

    fn placement_at(&self, r: &Record<'a>, k: usize) -> Mat {
        self.of(r, k).map_or(build::IDENTITY, |p| self.placement(p))
    }

    /// Where the product placement `id` stands.
    fn stands(&self, id: u64, depth: usize) -> Result<Mat, String> {
        self.budget.spend(0, depth)?;
        let r = self.record(id)?;
        if r.name != "IFCLOCALPLACEMENT" {
            return Err(format!("the placement {}", r.name));
        }
        let own = self.placement_at(r, 1);
        match as_ref(r.params.first()) {
            Some(above) => Ok(build::mul(&self.stands(above, depth + 1)?, &own)),
            None => Ok(own),
        }
    }

    /// The transform of a mapped item.
    fn operator(&self, r: &Record<'a>) -> Mat {
        let scale = as_real(r.params.get(3)).unwrap_or(1.0);
        let x = self.vector_at(r, 0).unwrap_or(v3(1.0, 0.0, 0.0));
        let y = self.vector_at(r, 1);
        let z = self
            .vector_at(r, 4)
            .or_else(|| Some(x.cross(y?)))
            .unwrap_or(v3(0.0, 0.0, 1.0));
        let f = Frame::new(v3(0.0, 0.0, 0.0), z.normalized(), x);
        // A second axis against the right-handed one mirrors.
        let y = match y {
            Some(y) if y.dot(f.y) < 0.0 => f.y * -1.0,
            _ => f.y,
        };
        let uneven = |k: usize| as_real(r.params.get(k)).unwrap_or(scale);
        build::from_axes(
            f.x * scale,
            y * uneven(5),
            f.z * uneven(6),
            self.vector_at(r, 2).unwrap_or(v3(0.0, 0.0, 0.0)),
        )
    }

    /// The points of a curve, its last one included.
    fn curve(&self, r: &Record<'a>, depth: usize) -> Result<Vec<Vec3>, String> {
        self.budget.spend(0, depth)?;
        match r.name {
            "IFCPOLYLINE" => as_list(r.params.first())
                .iter()
                .map(|p| {
                    let id = as_ref(Some(p)).ok_or("a polyline without points")?;
                    Ok(self.vector(self.record(id)?))
                })
                .collect(),
            "IFCINDEXEDPOLYCURVE" => {
                let points = self.points(self.of(r, 0)?);
                let get = |k: &Param| -> Result<Vec3, String> {
                    as_real(Some(k))
                        .and_then(|k| points.get((k as usize).checked_sub(1)?).copied())
                        .ok_or_else(|| "a curve that names no point".into())
                };
                let segments = as_list(r.params.get(1));
                if segments.is_empty() {
                    return Ok(points);
                }
                let mut out: Vec<Vec3> = Vec::new();
                for s in segments {
                    let Param::Typed(kind, inner) = s else {
                        return Err("a curve without its segments".into());
                    };
                    let p = as_list(inner.first())
                        .iter()
                        .map(get)
                        .collect::<Result<Vec<_>, _>>()?;
                    out.extend(match (*kind, p.as_slice()) {
                        ("IFCARCINDEX", [a, b, c]) => through(*a, *b, *c),
                        _ => p,
                    });
                }
                Ok(out)
            }
            "IFCCOMPOSITECURVE" | "IFC2DCOMPOSITECURVE" => {
                let mut out: Vec<Vec3> = Vec::new();
                for s in as_list(r.params.first()) {
                    let s = self.record(as_ref(Some(s)).ok_or("a curve without its segments")?)?;
                    let mut p = self.curve(self.of(s, 2)?, depth + 1)?;
                    if is_false(s.params.get(1)) {
                        p.reverse();
                    }
                    out.extend(p);
                }
                Ok(out)
            }
            "IFCCIRCLE" | "IFCELLIPSE" => self.conic(r, 0.0, TAU),
            "IFCTRIMMEDCURVE" => {
                let basis = self.of(r, 0)?;
                let same = !is_false(r.params.get(3));
                let trim = |k: usize| -> (Option<f64>, Option<Vec3>) {
                    let t = as_list(r.params.get(k));
                    let value = t
                        .iter()
                        .find(|p| !matches!(p, Param::Ref(_)))
                        .and_then(|p| as_real(Some(p)));
                    let point = t
                        .iter()
                        .find_map(|p| Some(self.vector(self.record(as_ref(Some(p))?).ok()?)));
                    (value, point)
                };
                let (from, to) = (trim(1), trim(2));
                if basis.name == "IFCLINE" {
                    let o = self.vector_at(basis, 0).unwrap_or(v3(0.0, 0.0, 0.0));
                    let v = self.of(basis, 1)?;
                    let d = self
                        .vector_at(v, 0)
                        .unwrap_or(v3(1.0, 0.0, 0.0))
                        .normalized()
                        * self.real(v, 1)?;
                    let at = |t: (Option<f64>, Option<Vec3>)| t.1.or(t.0.map(|t| o + d * t));
                    return match (at(from), at(to)) {
                        (Some(a), Some(b)) => Ok(vec![a, b]),
                        _ => Err("a line without its ends".into()),
                    };
                }
                let m = self.placement_at(basis, 0);
                let radii = self.radii(basis)?;
                let angle = |t: (Option<f64>, Option<Vec3>)| {
                    t.0.map(|a| a * self.angle).or_else(|| {
                        let p = t.1? - build::apply(&m, v3(0.0, 0.0, 0.0));
                        let along = |k: usize| p.dot(v3(m[k], m[k + 1], m[k + 2]));
                        Some((along(4) / radii[1]).atan2(along(0) / radii[0]))
                    })
                };
                let (Some(mut a), Some(mut b)) = (angle(from), angle(to)) else {
                    return Err("an arc without its ends".into());
                };
                // Counter-clockwise when the sense agrees, clockwise when not.
                if same && b <= a {
                    b += TAU;
                } else if !same && a <= b {
                    a += TAU;
                }
                self.conic(basis, a, b)
            }
            other => Err(format!("the curve {other}")),
        }
    }

    fn radii(&self, r: &Record<'a>) -> Result<[f64; 2], String> {
        let a = self.real(r, 1)?;
        match r.name {
            "IFCCIRCLE" => Ok([a, a]),
            "IFCELLIPSE" => Ok([a, self.real(r, 2)?]),
            other => Err(format!("the curve {other}")),
        }
    }

    fn conic(&self, r: &Record<'a>, a: f64, b: f64) -> Result<Vec<Vec3>, String> {
        let m = self.placement_at(r, 0);
        Ok(arc(self.radii(r)?, a, b, true)
            .into_iter()
            .map(|p| build::apply(&m, v3(p[0], p[1], 0.0)))
            .collect())
    }

    /// The points of a point list.
    fn points(&self, r: &Record<'a>) -> Vec<Vec3> {
        as_list(r.params.first())
            .iter()
            .map(|p| {
                let c: Vec<f64> = as_list(Some(p))
                    .iter()
                    .filter_map(|c| as_real(Some(c)))
                    .collect();
                let at = |k: usize| c.get(k).copied().unwrap_or(0.0);
                v3(at(0), at(1), at(2))
            })
            .collect()
    }

    /// A closed curve as an outline, without its first point again.
    fn outline(&self, r: &Record<'a>) -> Result<Vec<[f64; 2]>, String> {
        let mut p = self.curve(r, 0)?;
        p.dedup_by(|a, b| (*a - *b).length() < 1e-9);
        while p.len() > 1 && (p[0] - p[p.len() - 1]).length() < 1e-9 {
            p.pop();
        }
        Ok(p.into_iter().map(|p| [p.x, p.y]).collect())
    }

    fn profile(&self, r: &Record<'a>) -> Result<Profile, String> {
        let n = |k: usize| self.real(r, k);
        let whole = |outline| Profile {
            outline,
            holes: Vec::new(),
        };
        let mut p = match r.name {
            "IFCARBITRARYCLOSEDPROFILEDEF" => return Ok(whole(self.outline(self.of(r, 2)?)?)),
            "IFCARBITRARYPROFILEDEFWITHVOIDS" => {
                let holes = as_list(r.params.get(3)).iter().map(|h| {
                    let id = as_ref(Some(h)).ok_or("a profile without its holes")?;
                    self.outline(self.record(id)?)
                });
                return Ok(Profile {
                    outline: self.outline(self.of(r, 2)?)?,
                    holes: holes.collect::<Result<_, _>>()?,
                });
            }
            "IFCRECTANGLEPROFILEDEF" | "IFCROUNDEDRECTANGLEPROFILEDEF" => {
                whole(rectangle(n(3)?, n(4)?))
            }
            "IFCRECTANGLEHOLLOWPROFILEDEF" => {
                let (x, y, wall) = (n(3)?, n(4)?, 2.0 * n(5)?);
                Profile {
                    outline: rectangle(x, y),
                    holes: vec![rectangle(x - wall, y - wall)],
                }
            }
            "IFCCIRCLEPROFILEDEF" => whole(circle(n(3)?)),
            "IFCCIRCLEHOLLOWPROFILEDEF" => Profile {
                outline: circle(n(3)?),
                holes: vec![circle(n(3)? - n(4)?)],
            },
            "IFCELLIPSEPROFILEDEF" => whole(arc([n(3)?, n(4)?], 0.0, TAU, false)),
            // Shapes of rolled steel, without their roundings.
            "IFCISHAPEPROFILEDEF" => {
                let (x, y) = (n(3)? / 2.0, n(4)? / 2.0);
                let (w, f) = (n(5)? / 2.0, y - n(6)?);
                whole(vec![
                    [-x, -y],
                    [x, -y],
                    [x, -f],
                    [w, -f],
                    [w, f],
                    [x, f],
                    [x, y],
                    [-x, y],
                    [-x, f],
                    [-w, f],
                    [-w, -f],
                    [-x, -f],
                ])
            }
            "IFCLSHAPEPROFILEDEF" => {
                let y = n(3)? / 2.0;
                let x = n(4).map_or(y, |w| w / 2.0);
                let t = n(5)?;
                whole(vec![
                    [-x, -y],
                    [x, -y],
                    [x, t - y],
                    [t - x, t - y],
                    [t - x, y],
                    [-x, y],
                ])
            }
            "IFCUSHAPEPROFILEDEF" => {
                let (y, x) = (n(3)? / 2.0, n(4)? / 2.0);
                let (w, f) = (n(5)? - x, y - n(6)?);
                whole(vec![
                    [-x, -y],
                    [x, -y],
                    [x, -f],
                    [w, -f],
                    [w, f],
                    [x, f],
                    [x, y],
                    [-x, y],
                ])
            }
            other => return Err(format!("the profile {other}")),
        };
        let m = self.placement_at(r, 2);
        for q in p.holes.iter_mut().chain([&mut p.outline]).flatten() {
            let at = build::apply(&m, v3(q[0], q[1], 0.0));
            *q = [at.x, at.y];
        }
        Ok(p)
    }

    /// The solid between two placements of `p`, or all round between many.
    fn swept(
        &self,
        out: &mut ModelNode,
        p: &Profile,
        steps: &[Mat],
        closed: bool,
    ) -> Result<(), String> {
        let area = |l: &[[f64; 2]]| -> f64 {
            (0..l.len())
                .map(|k| {
                    let (a, b) = (l[k], l[(k + 1) % l.len()]);
                    a[0] * b[1] - b[0] * a[1]
                })
                .sum()
        };
        // The outline counter-clockwise and the holes clockwise: material on the left.
        let mut loops = vec![p.outline.clone()];
        loops.extend(p.holes.iter().cloned());
        for (k, l) in loops.iter_mut().enumerate() {
            if (area(l) > 0.0) != (k == 0) {
                l.reverse();
            }
        }
        let corners: usize = loops.iter().map(Vec::len).sum();
        self.budget.spend(corners * steps.len(), 0)?;
        let at = |m: &Mat, q: [f64; 2]| build::apply(m, v3(q[0], q[1], 0.0));
        for w in steps.windows(2) {
            for l in &loops {
                for k in 0..l.len() {
                    let (a, b) = (l[k], l[(k + 1) % l.len()]);
                    let (c, d) = (at(&w[1], b), at(&w[1], a));
                    let (a, b) = (at(&w[0], a), at(&w[0], b));
                    build::polygon(out, &[a, b, c]);
                    build::polygon(out, &[a, c, d]);
                }
            }
        }
        if !closed && let [first, .., last] = steps {
            let cap = |m: &Mat, back: bool| -> Vec<Vec<Vec3>> {
                loops
                    .iter()
                    .map(|l| {
                        let mut v: Vec<Vec3> = l.iter().map(|q| at(m, *q)).collect();
                        if back {
                            v.reverse();
                        }
                        v
                    })
                    .collect()
            };
            flat(out, cap(first, true))?;
            flat(out, cap(last, false))?;
        }
        Ok(())
    }

    /// The faces of shell `id`; the first kind that cannot be read is told in the end.
    fn shell(&self, out: &mut ModelNode, id: u64) -> Result<(), String> {
        let mut trouble = Ok(());
        for f in as_list(self.record(id)?.params.first()) {
            let f = self.record(as_ref(Some(f)).ok_or("a shell without faces")?)?;
            if f.name != "IFCFACE"
                && self
                    .of(f, 1)
                    .is_ok_and(|surface| surface.name != "IFCPLANE")
            {
                trouble = Err("curved faces".into());
                continue;
            }
            let mut loops = Vec::new();
            for b in as_list(f.params.first()) {
                let b = self.record(as_ref(Some(b)).ok_or("a face without a boundary")?)?;
                let l = self.of(b, 0)?;
                let mut points = self.corners(l)?;
                if is_false(b.params.get(1)) {
                    points.reverse();
                }
                if b.name == "IFCFACEOUTERBOUND" {
                    loops.insert(0, points);
                } else {
                    loops.push(points);
                }
            }
            self.budget.spend(loops.iter().map(Vec::len).sum(), 0)?;
            flat(out, loops)?;
        }
        trouble
    }

    /// The corners of a face's loop, of points or of straight edges.
    fn corners(&self, l: &Record<'a>) -> Result<Vec<Vec3>, String> {
        let ids = as_list(l.params.first())
            .iter()
            .map(|p| as_ref(Some(p)).ok_or("a face without corners"));
        match l.name {
            "IFCPOLYLOOP" => ids.map(|p| Ok(self.vector(self.record(p?)?))).collect(),
            "IFCEDGELOOP" => ids
                .map(|e| {
                    // An oriented edge: its element, and which way it runs.
                    let e = self.record(e?)?;
                    let edge = self.of(e, 2)?;
                    if edge.name == "IFCEDGECURVE"
                        && !["IFCLINE", "IFCPOLYLINE"].contains(&self.of(edge, 2)?.name)
                    {
                        return Err("curved edges".to_string());
                    }
                    let start = self.of(edge, usize::from(is_false(e.params.get(3))))?;
                    self.vector_at(start, 0)
                        .ok_or_else(|| "an edge without its ends".into())
                })
                .collect(),
            other => Err(format!("the loop {other}")),
        }
    }

    /// Adds representation item `id` to `out`.
    fn item(&self, out: &mut ModelNode, id: u64, depth: usize) -> Result<(), String> {
        self.budget.spend(0, depth)?;
        let r = self.record(id)?;
        let mut own = ModelNode::default();
        let mut at = build::IDENTITY;
        let mut trouble = Ok(());
        let shells = |k: usize| {
            let mut ids = Vec::new();
            r.params.get(k).into_iter().for_each(|p| refs(p, &mut ids));
            ids
        };
        match r.name {
            "IFCMAPPEDITEM" => {
                let map = self.of(r, 0)?;
                at = build::mul(&self.operator(self.of(r, 1)?), &self.placement_at(map, 0));
                for i in as_list(self.of(map, 1)?.params.get(3)) {
                    let i = as_ref(Some(i)).ok_or("a shape without items")?;
                    trouble = trouble.and(self.item(&mut own, i, depth + 1));
                }
            }
            "IFCEXTRUDEDAREASOLID" | "IFCEXTRUDEDAREASOLIDTAPERED" => {
                at = self.placement_at(r, 1);
                let d = self.vector_at(r, 2).unwrap_or(v3(0.0, 0.0, 1.0));
                let d = d.normalized() * self.real(r, 3)?;
                let steps = [build::IDENTITY, build::translation(d)];
                self.swept(&mut own, &self.profile(self.of(r, 0)?)?, &steps, false)?;
                if d.z < 0.0 {
                    own.triangles.iter_mut().for_each(|t| t.swap(1, 2));
                }
            }
            "IFCREVOLVEDAREASOLID" => {
                at = self.placement_at(r, 1);
                let axis = self.of(r, 2)?;
                let o = self.vector_at(axis, 0).unwrap_or(v3(0.0, 0.0, 0.0));
                let z = self.vector_at(axis, 1).unwrap_or(v3(0.0, 0.0, 1.0));
                let angle = self.real(r, 3)? * self.angle;
                let n = (angle.abs() / TAU * ROUND).ceil().max(2.0) as usize;
                let steps: Vec<Mat> = (0..=n)
                    .map(|k| {
                        let turn = build::rotation(z, angle * k as f64 / n as f64);
                        let back = build::translation(o * -1.0);
                        build::mul(&build::mul(&build::translation(o), &turn), &back)
                    })
                    .collect();
                let p = self.profile(self.of(r, 0)?)?;
                self.swept(&mut own, &p, &steps, (angle.abs() - TAU).abs() < 1e-6)?;
                // Which way the section moves off its plane says which side is out.
                let c = p
                    .outline
                    .iter()
                    .fold([0.0; 2], |s, q| [s[0] + q[0], s[1] + q[1]]);
                let n = p.outline.len().max(1) as f64;
                let off = z.cross(v3(c[0] / n, c[1] / n, 0.0) - o).z * angle;
                if off < 0.0 {
                    own.triangles.iter_mut().for_each(|t| t.swap(1, 2));
                }
            }
            "IFCSWEPTDISKSOLID" | "IFCSWEPTDISKSOLIDPOLYGONAL" => {
                let mut path = self.curve(self.of(r, 0)?, 0)?;
                path.dedup_by(|a, b| (*a - *b).length() < 1e-9);
                self.budget.spend(path.len() * 32, 0)?;
                append(&mut own, Mesh::tube(&path, self.real(r, 1)?, 16, [1.0; 4]));
            }
            "IFCFACETEDBREP"
            | "IFCFACETEDBREPWITHVOIDS"
            | "IFCADVANCEDBREP"
            | "IFCADVANCEDBREPWITHVOIDS" => {
                for s in shells(0).into_iter().chain(shells(1)) {
                    trouble = trouble.and(self.shell(&mut own, s));
                }
            }
            "IFCSHELLBASEDSURFACEMODEL" | "IFCFACEBASEDSURFACEMODEL" => {
                for s in shells(0) {
                    trouble = trouble.and(self.shell(&mut own, s));
                }
            }
            "IFCTRIANGULATEDFACESET" | "IFCTRIANGULATEDIRREGULARNETWORK" => {
                own.positions = self.points(self.of(r, 0)?);
                let lookup = indices(r.params.get(4));
                for t in as_list(r.params.get(3)) {
                    let t = corner_numbers(t, &lookup, own.positions.len())?;
                    if let [a, b, c] = *t.as_slice() {
                        own.triangles.push([a, b, c].map(|k| k as u32));
                    }
                }
                self.budget.spend(own.triangles.len(), 0)?;
            }
            "IFCPOLYGONALFACESET" => {
                let points = self.points(self.of(r, 0)?);
                let lookup = indices(r.params.get(3));
                for f in as_list(r.params.get(2)) {
                    let f = self.record(as_ref(Some(f)).ok_or("a face without corners")?)?;
                    let run = |p: &Param| -> Result<Vec<Vec3>, String> {
                        let k = corner_numbers(p, &lookup, points.len())?;
                        Ok(k.into_iter().map(|k| points[k]).collect())
                    };
                    let outline = f.params.first().ok_or("a face without corners")?;
                    let mut loops = vec![run(outline)?];
                    for h in as_list(f.params.get(1)) {
                        loops.push(run(h)?);
                    }
                    flat(&mut own, loops)?;
                }
            }
            "IFCBOOLEANRESULT" | "IFCBOOLEANCLIPPINGRESULT" | "IFCCSGSOLID" => {
                // The parts put together; what would be cut away stays.
                let first = usize::from(r.name != "IFCCSGSOLID");
                let id = |k: usize| as_ref(r.params.get(k)).ok_or("a solid without its parts");
                trouble = self.item(&mut own, id(first)?, depth + 1);
                if first == 1 {
                    let cut = if matches!(r.params.first(), Some(Param::Enumeration("UNION"))) {
                        self.item(&mut own, id(2)?, depth + 1)
                    } else {
                        Err("cuts through solids".into())
                    };
                    trouble = trouble.and(cut);
                }
            }
            "IFCBLOCK" => {
                at = self.placement_at(r, 0);
                let corner = v3(self.real(r, 1)?, self.real(r, 2)?, self.real(r, 3)?);
                append(&mut own, Mesh::cuboid(v3(0.0, 0.0, 0.0), corner, [1.0; 4]));
            }
            "IFCRIGHTCIRCULARCYLINDER" | "IFCRIGHTCIRCULARCONE" | "IFCSPHERE" => {
                at = self.placement_at(r, 0);
                let a = self.real(r, 1)?;
                let solid = match r.name {
                    "IFCSPHERE" => Primitive::Sphere { r: a },
                    "IFCRIGHTCIRCULARCYLINDER" => Primitive::Cylinder {
                        r: self.real(r, 2)?,
                        h: a,
                    },
                    _ => Primitive::Cone {
                        r1: self.real(r, 2)?,
                        r2: 0.0,
                        h: a,
                    },
                };
                append(&mut own, solid.mesh([1.0; 4]));
            }
            other => return Err(format!("the shape {other}")),
        }
        self.budget.spend(own.positions.len(), 0)?;
        build::place(&mut own, &at);
        let base = out.positions.len() as u32;
        out.positions.extend(own.positions);
        out.triangles
            .extend(own.triangles.into_iter().map(|t| t.map(|k| k + base)));
        trouble
    }

    /// The items of the body a product's shape has.
    fn body(&self, shape: &Record<'a>) -> Vec<u64> {
        let all: Vec<&Record> = as_list(shape.params.get(2))
            .iter()
            .filter_map(|p| self.record(as_ref(Some(p))?).ok())
            .collect();
        let named = |n: &str| {
            all.iter()
                .find(|r| as_text(r.params.get(1)).eq_ignore_ascii_case(n))
        };
        ["Body", "Facetation", "Body-Fallback", "Tessellation"]
            .into_iter()
            .find_map(named)
            // Files of other programs leave the name out.
            .or_else(|| all.iter().find(|r| as_text(r.params.get(1)).is_empty()))
            .map(|r| as_list(r.params.get(3)))
            .unwrap_or_default()
            .iter()
            .filter_map(|p| as_ref(Some(p)))
            .collect()
    }

    /// The property sets of every object: names and values.
    fn properties(&self) -> HashMap<u64, Vec<(String, String)>> {
        let mut out: HashMap<u64, Vec<(String, String)>> = HashMap::new();
        for (_, r) in self.all("IFCRELDEFINESBYPROPERTIES") {
            let Ok(set) = self.of(r, 5) else { continue };
            if set.name != "IFCPROPERTYSET" {
                continue;
            }
            let values: Vec<(String, String)> = as_list(set.params.get(4))
                .iter()
                .filter_map(|p| self.record(as_ref(Some(p))?).ok())
                .filter(|p| p.name == "IFCPROPERTYSINGLEVALUE")
                .filter_map(|p| {
                    let value = shown(p.params.get(2)?);
                    (!value.is_empty()).then(|| (as_text(p.params.first()), value))
                })
                .collect();
            for o in as_list(r.params.get(4))
                .iter()
                .filter_map(|p| as_ref(Some(p)))
            {
                out.entry(o).or_default().extend(values.iter().cloned());
            }
        }
        out
    }

    /// Millimetres per length unit, and radians per angle unit.
    fn units(&self) -> (f64, f64) {
        let (mut length, mut angle) = (1000.0, 1.0);
        let si = |r: &Record| -> f64 {
            match r.params.get(2) {
                Some(Param::Enumeration("KILO")) => 1000.0,
                Some(Param::Enumeration("DECI")) => 0.1,
                Some(Param::Enumeration("CENTI")) => 0.01,
                Some(Param::Enumeration("MILLI")) => 0.001,
                Some(Param::Enumeration("MICRO")) => 1e-6,
                _ => 1.0,
            }
        };
        let assigned = self.all("IFCUNITASSIGNMENT").next();
        for u in assigned
            .into_iter()
            .flat_map(|(_, r)| as_list(r.params.first()))
            .filter_map(|p| self.record(as_ref(Some(p))?).ok())
        {
            let size = match u.name {
                "IFCSIUNIT" => si(u),
                "IFCCONVERSIONBASEDUNIT" => {
                    let Ok(measure) = self.of(u, 3) else { continue };
                    let base = self.of(measure, 1).map_or(1.0, si);
                    as_real(measure.params.first()).unwrap_or(1.0) * base
                }
                _ => continue,
            };
            match u.params.get(1) {
                Some(Param::Enumeration("LENGTHUNIT")) => length = size * 1000.0,
                Some(Param::Enumeration("PLANEANGLEUNIT")) => angle = size,
                _ => {}
            }
        }
        (length, angle)
    }
}

/// The arc from `a` through `b` to `c`, in the plane all are in.
fn through(a: Vec3, b: Vec3, c: Vec3) -> Vec<Vec3> {
    let (u, v) = (b - a, c - a);
    let n = u.cross(v);
    if n.length() < 1e-12 {
        return vec![a, b, c];
    }
    let o = a + (v.cross(n) * u.dot(u) * -1.0 + u.cross(n) * v.dot(v)) * (-0.5 / n.dot(n));
    let z = n.normalized();
    let f = Frame::new(o, z, a - o);
    let r = (a - o).length();
    let q = f.local(c);
    let end = q.y.atan2(q.x).rem_euclid(TAU);
    arc([r, r], 0.0, end, true)
        .into_iter()
        .map(|p| f.world(p[0], p[1], 0.0))
        .collect()
}

fn indices(p: Option<&Param>) -> Vec<usize> {
    as_list(p)
        .iter()
        .filter_map(|k| Some(as_real(Some(k))? as usize))
        .collect()
}

/// The corners a face names, from 0, through the list `lookup` if there is one.
fn corner_numbers(p: &Param, lookup: &[usize], count: usize) -> Result<Vec<usize>, String> {
    indices(Some(p))
        .into_iter()
        .map(|k| {
            let k = if lookup.is_empty() {
                k
            } else {
                k.checked_sub(1)
                    .and_then(|k| lookup.get(k).copied())
                    .unwrap_or(0)
            };
            k.checked_sub(1)
                .filter(|k| *k < count)
                .ok_or_else(|| "a face that names no corner".into())
        })
        .collect()
}

/// A property's value as text.
fn shown(p: &Param) -> String {
    match p {
        Param::Typed(_, inner) => inner.first().map(shown).unwrap_or_default(),
        Param::Text(t) => t.clone(),
        Param::Integer(i) => i.to_string(),
        Param::Real(x) => x.to_string(),
        Param::Enumeration("T") => "true".into(),
        Param::Enumeration("F") => "false".into(),
        Param::Enumeration(e) => (*e).to_string(),
        _ => String::new(),
    }
}

/// The entities of IFC file `text`.
fn open(text: &str) -> Result<File<'_>, String> {
    let data =
        parse(text, |_| Ok(())).map_err(|e| format!("This is not a readable IFC file: {e}"))?;
    let schema: Vec<String> = data
        .header
        .iter()
        .filter(|r| r.name == "FILE_SCHEMA")
        .flat_map(|r| &r.params)
        .flat_map(strings)
        .collect();
    if !schema
        .iter()
        .any(|s| s.to_ascii_uppercase().starts_with("IFC"))
    {
        return Err(format!("This is no IFC file but {}", schema.join(", ")));
    }
    Ok(File {
        data,
        angle: 1.0,
        budget: Budget::new(),
    })
}

/// The objects of the file as a table (MFG-035): the names of the columns, then a row for
/// each object that has a tag or properties, with a column for every property found.
pub fn table(text: &str) -> Result<Vec<Vec<String>>, String> {
    let file = open(text)?;
    let mut names: Vec<String> = ["GlobalId", "Name", "Description", "ObjectType", "Tag"]
        .map(String::from)
        .to_vec();
    let own = names.len();
    let properties = file.properties();
    let mut rows = Vec::new();
    for id in &file.data.order {
        let Ok(r) = file.record(*id) else { continue };
        // Only products stand somewhere: relations and types have a GlobalId too.
        let placed = file.of(r, 5).is_ok_and(|p| p.name == "IFCLOCALPLACEMENT");
        if !placed {
            continue;
        }
        let at = |k: usize| shown(r.params.get(k).unwrap_or(&Param::Unset));
        let mut row: Vec<String> = [0, 2, 3, 4, 7].map(at).to_vec();
        for (name, value) in properties.get(id).into_iter().flatten() {
            let k = match names.iter().skip(own).position(|n| n == name) {
                Some(k) => own + k,
                None => {
                    names.push(name.clone());
                    names.len() - 1
                }
            };
            if row.len() <= k {
                row.resize(k + 1, String::new());
            }
            row[k] = value.clone();
        }
        rows.push(row);
    }
    if rows.is_empty() {
        return Err("The IFC file has no objects".into());
    }
    rows.insert(0, names);
    Ok(rows)
}

/// One product by itself, and what of it is missing.
type NodeOf<'a> = dyn Fn(u64, &mut Vec<String>) -> Result<ModelNode, String> + 'a;

/// The products of the file, their lengths in millimetres, and what of them is left out.
pub fn read(name: &str, text: &str) -> Result<(ModelNode, Vec<String>), String> {
    let mut file = open(text)?;
    let (length, angle) = file.units();
    file.angle = angle;
    // What each object holds, in file order.
    let mut below: HashMap<u64, Vec<u64>> = HashMap::new();
    let mut held: HashSet<u64> = HashSet::new();
    for (relation, whole, parts) in [
        ("IFCRELAGGREGATES", 4, 5),
        ("IFCRELNESTS", 4, 5),
        ("IFCRELCONTAINEDINSPATIALSTRUCTURE", 5, 4),
    ] {
        for (_, r) in file.all(relation) {
            let Some(whole) = as_ref(r.params.get(whole)) else {
                continue;
            };
            for p in as_list(r.params.get(parts))
                .iter()
                .filter_map(|p| as_ref(Some(p)))
            {
                if held.insert(p) {
                    below.entry(whole).or_default().push(p);
                }
            }
        }
    }
    let cut: HashSet<u64> = file
        .all("IFCRELVOIDSELEMENT")
        .filter_map(|(_, r)| as_ref(r.params.get(5)))
        .collect();
    let mut missing: Vec<String> = Vec::new();
    if !cut.is_empty() {
        missing.push("openings cut into parts".into());
    }
    let properties = file.properties();
    let at = build::scaling(v3(length, length, length));
    let node = |id: u64, missing: &mut Vec<String>| -> Result<ModelNode, String> {
        let r = file.record(id)?;
        let mut out = ModelNode {
            name: as_text(r.params.get(2)),
            props: properties.get(&id).cloned().unwrap_or_default(),
            ..ModelNode::default()
        };
        // Rooms are space, not bodies.
        if let Ok(shape) = file.of(r, 6)
            && shape.name == "IFCPRODUCTDEFINITIONSHAPE"
            && r.name != "IFCSPACE"
        {
            for i in file.body(shape) {
                if let Err(why) = file.item(&mut out, i, 0)
                    && !missing.contains(&why)
                {
                    missing.push(why);
                }
            }
            let stands = match as_ref(r.params.get(5)) {
                Some(p) => file.stands(p, 0)?,
                None => build::IDENTITY,
            };
            build::place(&mut out, &build::mul(&at, &stands));
        }
        Ok(out)
    };
    // A tree without recursion into what holds itself: each object is held once.
    fn tree(
        id: u64,
        below: &HashMap<u64, Vec<u64>>,
        node: &NodeOf,
        missing: &mut Vec<String>,
        depth: usize,
    ) -> Result<ModelNode, String> {
        if depth > Budget::DEPTH {
            return Err("The file's parts are nested too deeply".into());
        }
        let mut out = node(id, missing)?;
        for c in below.get(&id).into_iter().flatten() {
            let c = tree(*c, below, node, missing, depth + 1)?;
            if !c.parts().is_empty() {
                out.children.push(c);
            }
        }
        Ok(out)
    }
    let mut tops: Vec<u64> = Vec::new();
    for id in &file.data.order {
        let Ok(r) = file.record(*id) else { continue };
        let drawn = file
            .of(r, 6)
            .is_ok_and(|s| s.name == "IFCPRODUCTDEFINITIONSHAPE");
        if !held.contains(id) && !cut.contains(id) && (drawn || below.contains_key(id)) {
            tops.push(*id);
        }
    }
    let mut out = super::mesh_formats::file_node(name, Vec::new());
    for id in tops {
        let n = tree(id, &below, &node, &mut missing, 0)?;
        if !n.parts().is_empty() {
            out.children.push(n);
        }
    }
    Ok((out, missing))
}
