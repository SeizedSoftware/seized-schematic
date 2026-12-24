//! What the readers of 3D formats share: a file's transforms, polygons cut into triangles,
//! and a bound on how far a file may unfold.

use std::cell::Cell;

use seized_core::export3d::ModelNode;
use seized_geom::view3d::{Vec3, v3};
use seized_geom::{Point, pt};

/// A 4 × 4 matrix by columns.
pub type Mat = [f64; 16];

pub const IDENTITY: Mat = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

pub fn mul(a: &Mat, b: &Mat) -> Mat {
    let mut m = [0.0; 16];
    for c in 0..4 {
        for r in 0..4 {
            m[c * 4 + r] = (0..4).map(|k| a[k * 4 + r] * b[c * 4 + k]).sum();
        }
    }
    m
}

pub fn apply(m: &Mat, p: Vec3) -> Vec3 {
    v3(
        m[0] * p.x + m[4] * p.y + m[8] * p.z + m[12],
        m[1] * p.x + m[5] * p.y + m[9] * p.z + m[13],
        m[2] * p.x + m[6] * p.y + m[10] * p.z + m[14],
    )
}

/// The matrix whose axes and origin are `x`, `y`, `z` and `o`.
pub fn from_axes(x: Vec3, y: Vec3, z: Vec3, o: Vec3) -> Mat {
    [
        x.x, x.y, x.z, 0.0, y.x, y.y, y.z, 0.0, z.x, z.y, z.z, 0.0, o.x, o.y, o.z, 1.0,
    ]
}

pub fn translation(t: Vec3) -> Mat {
    from_axes(v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0), t)
}

pub fn scaling(s: Vec3) -> Mat {
    from_axes(
        v3(s.x, 0.0, 0.0),
        v3(0.0, s.y, 0.0),
        v3(0.0, 0.0, s.z),
        v3(0.0, 0.0, 0.0),
    )
}

/// The turn by `angle` radians about `axis`; none about an axis without a direction.
pub fn rotation(axis: Vec3, angle: f64) -> Mat {
    if axis.length() < 1e-12 {
        return IDENTITY;
    }
    let a = axis.normalized();
    let (s, c) = angle.sin_cos();
    let turned = |p: Vec3| p * c + a.cross(p) * s + a * (a.dot(p) * (1.0 - c));
    from_axes(
        turned(v3(1.0, 0.0, 0.0)),
        turned(v3(0.0, 1.0, 0.0)),
        turned(v3(0.0, 0.0, 1.0)),
        v3(0.0, 0.0, 0.0),
    )
}

/// Whether `m` turns solids inside out, so their triangles must be turned round.
pub fn mirrors(m: &Mat) -> bool {
    let axis = |k: usize| v3(m[k], m[k + 1], m[k + 2]);
    axis(0).cross(axis(4)).dot(axis(8)) < 0.0
}

/// Adds the planar polygon `corners`, counter-clockwise from its front, to `node`; a concave
/// one is cut without leaving it. Corners that repeat the one before are left out: formats
/// with faces of four corners write triangles so.
pub fn polygon(node: &mut ModelNode, corners: &[Vec3]) {
    let mut corners = corners.to_vec();
    corners.dedup();
    while corners.len() > 1 && corners.first() == corners.last() {
        corners.pop();
    }
    let base = node.positions.len() as u32;
    let n = corners.len();
    if n < 3 {
        return;
    }
    node.positions.extend_from_slice(&corners);
    if n == 3 {
        node.triangles.push([base, base + 1, base + 2]);
        return;
    }
    // Newell's normal; the polygon is cut in the coordinate plane it lies flattest in.
    let mut normal = v3(0.0, 0.0, 0.0);
    for k in 0..n {
        let (a, b) = (corners[k], corners[(k + 1) % n]);
        normal.x += (a.y - b.y) * (a.z + b.z);
        normal.y += (a.z - b.z) * (a.x + b.x);
        normal.z += (a.x - b.x) * (a.y + b.y);
    }
    let (x, y, z) = (normal.x.abs(), normal.y.abs(), normal.z.abs());
    let flat: Vec<Point> = corners
        .iter()
        .map(|p| {
            if z >= x && z >= y {
                pt(p.x, p.y)
            } else if x >= y {
                pt(p.y, p.z)
            } else {
                pt(p.z, p.x)
            }
        })
        .collect();
    for [a, b, c] in seized_geom::triangulate(&flat) {
        let front = (corners[b] - corners[a])
            .cross(corners[c] - corners[a])
            .dot(normal)
            >= 0.0;
        let t = if front { [a, b, c] } else { [a, c, b] };
        node.triangles.push(t.map(|k| base + k as u32));
    }
}

/// The mesh of `node` moved by `m`.
pub fn place(node: &mut ModelNode, m: &Mat) {
    for p in &mut node.positions {
        *p = apply(m, *p);
    }
    if mirrors(m) {
        for t in &mut node.triangles {
            t.swap(1, 2);
        }
    }
}

/// How much a file may still unfold: its parts can name each other again and again, and a
/// file comes from outside.
pub struct Budget(Cell<usize>);

impl Budget {
    /// The deepest a tree may nest.
    pub const DEPTH: usize = 64;

    pub fn new() -> Budget {
        Budget(Cell::new(20_000_000))
    }

    /// Takes `cost` corners and triangles at depth `depth`.
    pub fn spend(&self, cost: usize, depth: usize) -> Result<(), String> {
        if depth > Self::DEPTH {
            return Err("The file's parts are nested too deeply".into());
        }
        let left = self
            .0
            .get()
            .checked_sub(cost + 1)
            .ok_or("The file unfolds to too much geometry")?;
        self.0.set(left);
        Ok(())
    }
}

/// The numbers in `text`, whatever blanks or commas are between them.
pub fn numbers(text: &str) -> Vec<f64> {
    text.split(|c: char| c.is_whitespace() || c == ',')
        .filter_map(|w| w.parse().ok())
        .collect()
}
