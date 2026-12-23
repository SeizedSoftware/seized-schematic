//! What a 3D view draws of a part model (T14.11, ADR-0245): its triangles with smooth
//! normals and the file's colours, and its feature edges, made once per model and placed as
//! often as the scene needs.

use std::collections::HashMap;
use std::sync::Arc;

use crate::model3d::{Model, Rigid};
use crate::view3d::{Mesh, Vec3, v3};

/// Triangles of one surface are shaded as a curve up to this angle: a wire's tube of six
/// sides turns by 60° from side to side.
const WITHIN_COS: f64 = 0.48;
/// Triangles of different faces are only when the faces run on into each other: halves of a
/// cylinder divided coarsely turn by up to 30°, a chamfer by 45°.
const ACROSS_COS: f64 = 0.85;

/// A corner of a triangle as it is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Corner {
    pub position: Vec3,
    pub normal: Vec3,
    /// The colour the part's file gives the face.
    pub color: Option<[f32; 4]>,
}

/// A model ready to be drawn, in its own coordinates.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Drawn {
    /// Three for each triangle.
    pub corners: Vec<Corner>,
    /// The feature edges as polylines.
    pub edges: Vec<Vec<Vec3>>,
    pub bounds: Option<(Vec3, Vec3)>,
    /// Some face's own colour lets what is behind it show through.
    pub see_through: bool,
}

/// A drawn model in the scene.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub model: Arc<Drawn>,
    pub at: Rigid,
    /// RGBA, 0..1; faces with a colour of their own take only the opacity when `own_colors`.
    pub color: [f32; 4],
    pub own_colors: bool,
}

impl Placed {
    /// The colour `corner` is drawn in, before shading.
    pub fn color_of(&self, corner: &Corner) -> [f32; 4] {
        match corner.color {
            Some([r, g, b, a]) if self.own_colors => [r, g, b, a * self.color[3]],
            _ => self.color,
        }
    }

    /// Whether something behind it shows through.
    pub fn transparent(&self) -> bool {
        self.color[3] < 1.0 || (self.own_colors && self.model.see_through)
    }

    /// Its bounding box in the scene.
    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        let (lo, hi) = self.model.bounds?;
        around((0..8).map(|k| {
            let c = |bit: u8, a: f64, b: f64| if k >> bit & 1 == 0 { a } else { b };
            self.at
                .apply(v3(c(0, lo.x, hi.x), c(1, lo.y, hi.y), c(2, lo.z, hi.z)))
        }))
    }
}

/// The box around `points`.
pub fn around(points: impl IntoIterator<Item = Vec3>) -> Option<(Vec3, Vec3)> {
    points.into_iter().map(|p| (p, p)).reduce(|(a, b), (c, d)| {
        (
            v3(a.x.min(c.x), a.y.min(c.y), a.z.min(c.z)),
            v3(b.x.max(d.x), b.y.max(d.y), b.z.max(d.z)),
        )
    })
}

/// The normal at each triangle's corners: the mean, by area, of the triangles that meet
/// there and belong to the same curve. `corners` numbers the points, `face` tells which
/// face a triangle is of.
fn normals(
    positions: &[Vec3],
    triangles: &[[u32; 3]],
    corners: &[[u32; 3]],
    face: impl Fn(usize) -> usize,
) -> Vec<[Vec3; 3]> {
    let count = corners
        .iter()
        .flatten()
        .max()
        .map_or(0, |m| *m as usize + 1);
    // The triangles at each point, one after the other: a list per point costs more.
    let mut start = vec![0u32; count + 1];
    for c in corners.iter().flatten() {
        start[*c as usize + 1] += 1;
    }
    for k in 0..count {
        start[k + 1] += start[k];
    }
    let mut next = start.clone();
    let mut at = vec![0u32; corners.len() * 3];
    for (t, c) in corners.iter().enumerate() {
        for c in c {
            at[next[*c as usize] as usize] = t as u32;
            next[*c as usize] += 1;
        }
    }
    let area: Vec<Vec3> = triangles
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|i| positions[i as usize]);
            (b - a).cross(c - a)
        })
        .collect();
    let unit: Vec<Vec3> = area.iter().map(|n| n.normalized()).collect();
    corners
        .iter()
        .enumerate()
        .map(|(t, c)| {
            c.map(|c| {
                let around = &at[start[c as usize] as usize..start[c as usize + 1] as usize];
                let sum = around
                    .iter()
                    .map(|u| *u as usize)
                    .filter(|u| {
                        let limit = if face(*u) == face(t) {
                            WITHIN_COS
                        } else {
                            ACROSS_COS
                        };
                        unit[t].dot(unit[*u]) > limit
                    })
                    .fold(v3(0.0, 0.0, 0.0), |s, u| s + area[u]);
                // A triangle without an area has no neighbours by the rule above.
                if sum.length() > 0.0 {
                    sum.normalized()
                } else {
                    unit[t]
                }
            })
        })
        .collect()
}

/// The normals of a mesh's corners. Triangles that share a point by its number are one
/// surface there; points that only lie in the same place are an edge.
pub fn mesh_normals(m: &Mesh) -> Vec<[Vec3; 3]> {
    normals(&m.positions, &m.triangles, &m.triangles, |_| 0)
}

impl Drawn {
    pub fn new(m: &Model) -> Drawn {
        // Each face has points of its own, so the ones in the same place are found first.
        let mut points: HashMap<[i64; 3], u32> = HashMap::new();
        let of: Vec<u32> = m
            .positions
            .iter()
            .map(|p| {
                // Stored models hold single precision: about 0.0001 mm at 1 m.
                let key = [p.x, p.y, p.z].map(|c| (c * 1e3).round() as i64);
                let n = points.len() as u32;
                *points.entry(key).or_insert(n)
            })
            .collect();
        let welded: Vec<[u32; 3]> = m
            .triangles
            .iter()
            .map(|t| t.map(|i| of[i as usize]))
            .collect();
        // A triangle outside every face is one by itself.
        let mut face: Vec<usize> = (0..m.triangles.len()).map(|t| m.faces.len() + t).collect();
        let mut color = vec![None; m.triangles.len()];
        for (k, f) in m.faces.iter().enumerate() {
            for t in (f.first as usize..).take(f.count as usize) {
                if t < face.len() {
                    face[t] = k;
                    color[t] = f.color.map(|c| c.map(|v| f32::from(v) / 255.0));
                }
            }
        }
        let normals = normals(&m.positions, &m.triangles, &welded, |t| face[t]);
        let corners = m
            .triangles
            .iter()
            .zip(normals)
            .zip(color)
            .flat_map(|((t, n), color)| {
                [0, 1, 2].map(|k| Corner {
                    position: m.positions[t[k] as usize],
                    normal: n[k],
                    color,
                })
            })
            .collect();
        Drawn {
            corners,
            edges: m.edges.clone(),
            bounds: m.bounds(),
            see_through: m.faces.iter().any(|f| f.color.is_some_and(|c| c[3] < 255)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model3d::{FaceGroup, FaceKind};

    /// A cylinder of radius 1 and height 1 in 12 parts: two half sides and two caps, each
    /// with points of its own, as a STEP import gives it.
    fn cylinder() -> Model {
        let mut m = Model::default();
        let rim = |k: u32, z: f64| {
            let a = f64::from(k) * std::f64::consts::TAU / 12.0;
            v3(a.cos(), a.sin(), z)
        };
        let mut face = |points: Vec<Vec3>, triangles: Vec<[u32; 3]>, color| {
            let base = m.positions.len() as u32;
            m.faces.push(FaceGroup {
                first: m.triangles.len() as u32,
                count: triangles.len() as u32,
                kind: FaceKind::Other,
                color,
            });
            m.positions.extend(points);
            m.triangles
                .extend(triangles.iter().map(|t| t.map(|i| i + base)));
        };
        for half in 0..2 {
            let points = (0..=6)
                .flat_map(|k| [rim(half * 6 + k, 0.0), rim(half * 6 + k, 1.0)])
                .collect();
            let triangles = (0..6)
                .flat_map(|k| {
                    let a = 2 * k;
                    [[a, a + 2, a + 3], [a, a + 3, a + 1]]
                })
                .collect();
            face(points, triangles, None);
        }
        for (z, up) in [(0.0, false), (1.0, true)] {
            let points = (0..12).map(|k| rim(k, z)).collect();
            let triangles = (1..11)
                .map(|k| if up { [0, k, k + 1] } else { [0, k + 1, k] })
                .collect();
            face(points, triangles, Some([255, 0, 0, 255]));
        }
        m
    }

    #[test]
    fn a_cylinder_is_round_and_its_rim_sharp() {
        let d = Drawn::new(&cylinder());
        assert_eq!(d.corners.len(), 3 * (24 + 20));
        for c in &d.corners {
            if c.color.is_some() {
                assert!(c.normal.z.abs() > 0.999, "a cap is flat: {:?}", c.normal);
            } else {
                // The side's normals point away from the axis, over the halves' seam too.
                // The two triangles beside a point differ in area there, so not exactly.
                let out = v3(c.position.x, c.position.y, 0.0);
                assert!(c.normal.dot(out) > 0.99, "{c:?}");
            }
        }
    }

    #[test]
    fn a_box_keeps_its_corners_and_a_wire_is_round() {
        let b = Model::cuboid(v3(0.0, 0.0, 0.0), v3(1.0, 2.0, 3.0));
        for c in Drawn::new(&b).corners {
            let n = c.normal;
            assert!((n.x.abs() + n.y.abs() + n.z.abs() - 1.0).abs() < 1e-9);
        }
        let wire = Mesh::tube(&[v3(0.0, 0.0, 0.0), v3(9.0, 0.0, 0.0)], 1.0, 6, [1.0; 4]);
        for (t, n) in wire.triangles.iter().zip(mesh_normals(&wire)) {
            for (i, n) in t.iter().zip(n) {
                let p = wire.positions[*i as usize];
                assert!(n.dot(v3(0.0, p.y, p.z)) > 0.95);
            }
        }
    }

    #[test]
    fn a_highlight_covers_the_files_colours() {
        let mut p = Placed {
            model: Arc::new(Drawn::new(&cylinder())),
            at: Rigid::IDENTITY,
            color: [0.0, 1.0, 0.0, 0.5],
            own_colors: true,
        };
        let cap = *p.model.corners.last().unwrap();
        assert_eq!(p.color_of(&cap), [1.0, 0.0, 0.0, 0.5]);
        assert!(p.transparent());
        p.own_colors = false;
        assert_eq!(p.color_of(&cap), [0.0, 1.0, 0.0, 0.5]);
        let (lo, hi) = p.bounds().unwrap();
        assert!(lo.x < -0.99 && hi.z > 0.99);
    }
}
