//! Materials on meshes (ADR-0164; spec HLIB-038): a material's colours folded into one
//! drawing colour, and a diffuse map baked into per-vertex colours by box mapping, the
//! viewport having no texture pipeline.

use crate::view3d::{Mesh, Vec3};

/// A decoded image, rows from the top.
#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<[u8; 4]>,
}

/// A texture repeats every this many millimetres.
pub const TILE: f64 = 100.0;

/// The colour a material is drawn in (ADR-0164): its diffuse colour, never darker than its
/// ambient colour, plus its emissive colour; transparency becomes the alpha.
pub fn shade(
    diffuse: [f32; 3],
    ambient: [f32; 3],
    emissive: [f32; 3],
    transparency: f64,
) -> [f32; 4] {
    let c = |k: usize| (diffuse[k].max(ambient[k]) + emissive[k]).clamp(0.0, 1.0);
    [
        c(0),
        c(1),
        c(2),
        (1.0 - transparency.clamp(0.0, 1.0)) as f32,
    ]
}

/// The pixel at `(u, v)`, both wrapping in 0..1, `v` up.
fn sample(img: &Image, u: f64, v: f64) -> [f32; 4] {
    if img.width == 0 || img.height == 0 || img.pixels.is_empty() {
        return [1.0; 4];
    }
    let x = ((u.rem_euclid(1.0) * f64::from(img.width)) as u32).min(img.width - 1);
    let y = (((1.0 - v.rem_euclid(1.0)) * f64::from(img.height)) as u32).min(img.height - 1);
    let p = img.pixels[(y * img.width + x) as usize];
    p.map(|c| f32::from(c) / 255.0)
}

/// Bakes `img` into `mesh`'s vertex colours (ADR-0164): each vertex samples the image in the
/// plane its normal faces most (box mapping), one tile per [`TILE`] mm, tinted by the mesh
/// colour (whose alpha is kept).
pub fn bake(mesh: &mut Mesh, img: &Image) {
    let mut normals = vec![Vec3::default(); mesh.positions.len()];
    for t in &mesh.triangles {
        let n = mesh.normal(*t);
        for k in t {
            normals[*k as usize] = normals[*k as usize] + n;
        }
    }
    let tint = mesh.color;
    mesh.vertex_colors = mesh
        .positions
        .iter()
        .zip(&normals)
        .map(|(p, n)| {
            let (ax, ay, az) = (n.x.abs(), n.y.abs(), n.z.abs());
            let (u, v) = if az >= ax && az >= ay {
                (p.x, p.y)
            } else if ax >= ay {
                (p.y, p.z)
            } else {
                (p.x, p.z)
            };
            let s = sample(img, u / TILE, v / TILE);
            [s[0] * tint[0], s[1] * tint[1], s[2] * tint[2], tint[3]]
        })
        .collect();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view3d::v3;

    #[test]
    fn a_texture_colours_the_vertices_by_where_they_lie() {
        // Left half red, right half blue, 2 × 1 pixels.
        let img = Image {
            width: 2,
            height: 1,
            pixels: vec![[255, 0, 0, 255], [0, 0, 255, 255]],
        };
        let mut m = Mesh::cuboid(
            v3(10.0, 10.0, 0.0),
            v3(60.0, 20.0, 5.0),
            [1.0, 1.0, 1.0, 0.5],
        );
        bake(&mut m, &img);
        assert_eq!(m.vertex_colors.len(), m.positions.len());
        // On the top face (seen along Z) x below 50 mm samples red, above blue.
        let top: Vec<(Vec3, [f32; 4])> = m
            .positions
            .iter()
            .zip(&m.vertex_colors)
            .filter(|(p, _)| p.z == 5.0)
            .map(|(p, c)| (*p, *c))
            .collect();
        assert!(
            top.iter()
                .any(|(p, c)| p.x == 10.0 && *c == [1.0, 0.0, 0.0, 0.5])
        );
        assert!(
            top.iter()
                .any(|(p, c)| p.x == 60.0 && *c == [0.0, 0.0, 1.0, 0.5])
        );
        // Transparency becomes the alpha; emissive lightens, ambient is the floor.
        assert_eq!(
            shade([0.2, 0.2, 0.2], [0.5, 0.0, 0.0], [0.0, 0.1, 0.0], 0.25),
            [0.5, 0.3, 0.2, 0.75]
        );
    }
}
