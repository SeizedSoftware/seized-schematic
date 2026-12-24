//! Materials on meshes (ADR-0164, ADR-0287; spec HLIB-038): how a body in a material takes
//! light, with its images laid on by box mapping. The 3D view's shader does the same sums on
//! the graphics card; what is drawn without one (image exports, the editor's preview) uses
//! [`Surface::lit`].

use std::sync::Arc;

use crate::primitives::Placement;
use crate::view3d::{Vec3, v3};

/// A decoded image, rows from the top.
#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<[u8; 4]>,
}

impl Image {
    /// Half as wide and high, each pixel the mean of four: the next of the smaller images a
    /// texture is drawn from where it is far away.
    pub fn half(&self) -> Image {
        let (width, height) = ((self.width / 2).max(1), (self.height / 2).max(1));
        let at = |x: u32, y: u32| {
            let (x, y) = (x.min(self.width - 1), y.min(self.height - 1));
            self.pixels[(y * self.width + x) as usize]
        };
        let pixels = (0..width * height)
            .map(|k| {
                let (x, y) = (k % width * 2, k / width * 2);
                let four = [at(x, y), at(x + 1, y), at(x, y + 1), at(x + 1, y + 1)];
                std::array::from_fn(|c| {
                    let sum: u32 = four.iter().map(|p| u32::from(p[c])).sum();
                    ((sum + 2) / 4) as u8
                })
            })
            .collect();
        Image {
            width,
            height,
            pixels,
        }
    }
}

/// A texture repeats every this many millimetres.
pub const TILE: f64 = 100.0;

/// The light of a scene: a headlight from above and to the right of the eye, so faces at
/// equal angles to the view still differ in shade.
pub fn headlight(camera: &crate::view3d::Camera) -> Vec3 {
    let (right, up, forward) = camera.basis();
    (-forward + right * 0.5 + up * 0.25).normalized()
}

/// How bright a face with normal `n` is under `light`, both its sides alike.
pub fn brightness(n: Vec3, light: Vec3) -> f32 {
    (0.3 + 0.7 * n.dot(light).abs()) as f32
}

/// The colour a material is drawn in where a scene has one colour per body: its diffuse
/// colour, never darker than its ambient colour, plus its emissive colour; transparency
/// becomes the alpha.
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

/// The second image of a material (HLIB-038).
#[derive(Debug, Clone, PartialEq)]
pub enum Relief {
    /// Turns the normals, so an even face looks bumpy.
    Normal(Arc<Image>),
    /// The surroundings the body mirrors, a panorama: its width once round the horizon, its
    /// height from straight up to straight down.
    Reflection(Arc<Image>),
}

/// A body's material, ready to be drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct Surface {
    pub diffuse: [f32; 3],
    pub ambient: [f32; 3],
    pub emissive: [f32; 3],
    pub specular: [f32; 3],
    /// How small the highlight is.
    pub exponent: f32,
    pub image: Option<Arc<Image>>,
    pub relief: Option<Relief>,
    /// From the scene to the body's own coordinates, so its images move along with it.
    pub frame: Placement,
}

/// The directions of the body's coordinates that an image runs along (its u and v) where the
/// normal is `n`: those of the plane the face lies nearest to.
fn plane(n: Vec3) -> (Vec3, Vec3) {
    let (x, y, z) = (n.x.abs(), n.y.abs(), n.z.abs());
    if z >= x && z >= y {
        (v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0))
    } else if x >= y {
        (v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0))
    } else {
        (v3(1.0, 0.0, 0.0), v3(0.0, 0.0, 1.0))
    }
}

/// The pixel of `img` at `(u, v)`, both wrapping in 0..1, `v` up.
fn sample(img: &Image, u: f64, v: f64) -> [f32; 3] {
    if img.width == 0 || img.height == 0 || img.pixels.is_empty() {
        return [1.0; 3];
    }
    let x = ((u.rem_euclid(1.0) * f64::from(img.width)) as u32).min(img.width - 1);
    let y = (((1.0 - v.rem_euclid(1.0)) * f64::from(img.height)) as u32).min(img.height - 1);
    let p = img.pixels[(y * img.width + x) as usize];
    [0, 1, 2].map(|k| f32::from(p[k]) / 255.0)
}

impl Surface {
    /// The colour at `p` with normal `n` under `light`, looked at along `forward`.
    pub fn lit(&self, p: Vec3, n: Vec3, light: Vec3, forward: Vec3) -> [f32; 3] {
        let at = self.frame.apply(p) * (1.0 / TILE);
        let own = self.frame.q.rotate(n);
        let (du, dv) = plane(own);
        let uv = (at.dot(du), at.dot(dv));
        // The side facing the eye.
        let mut n = if n.dot(forward) > 0.0 { -n } else { n };
        if let Some(Relief::Normal(img)) = &self.relief {
            let [x, y, z] = sample(img, uv.0, uv.1).map(|c| f64::from(c) * 2.0 - 1.0);
            let back = self.frame.q.conjugate();
            n = (back.rotate(du) * x + back.rotate(dv) * y + n * z.max(0.01)).normalized();
        }
        let image = self
            .image
            .as_ref()
            .map_or([1.0; 3], |img| sample(img, uv.0, uv.1));
        let k = brightness(n, light);
        let half = (light - forward).normalized();
        let highlight = (n.dot(half).max(0.0) as f32).powf(self.exponent);
        let mirrored = match &self.relief {
            Some(Relief::Reflection(img)) => {
                let r = forward - n * (2.0 * n.dot(forward));
                let u = r.y.atan2(r.x) / std::f64::consts::TAU;
                // Not quite the edge, where the image would wrap to its other end.
                let v = (r.z.clamp(-1.0, 1.0).asin() / std::f64::consts::PI + 0.5)
                    .clamp(0.0005, 0.9995);
                sample(img, u, v)
            }
            _ => [0.0; 3],
        };
        std::array::from_fn(|i| {
            let own = (self.diffuse[i] * k).max(self.ambient[i]) * image[i];
            (own + self.emissive[i] + self.specular[i] * (highlight + mirrored[i])).clamp(0.0, 1.0)
        })
    }

    /// Tells surfaces apart in `h`; images by where they lie, as each is decoded once.
    pub fn hash_into(&self, h: &mut impl std::hash::Hasher) {
        use std::hash::Hash;
        for c in [self.diffuse, self.ambient, self.emissive, self.specular] {
            c.map(f32::to_bits).hash(h);
        }
        self.exponent.to_bits().hash(h);
        self.image.as_ref().map(Arc::as_ptr).hash(h);
        match &self.relief {
            None => 0u8.hash(h),
            Some(Relief::Normal(i)) => (1u8, Arc::as_ptr(i)).hash(h),
            Some(Relief::Reflection(i)) => (2u8, Arc::as_ptr(i)).hash(h),
        }
        let Placement { t, q, scale } = self.frame;
        [t.x, t.y, t.z, q.w, q.x, q.y, q.z, scale]
            .map(f64::to_bits)
            .hash(h);
    }

    /// This material on a ball, `size` pixels each way, for the editor's preview; outside the
    /// ball nothing. One image tile is as wide as the ball.
    pub fn ball(&self, size: u32, alpha: f32) -> Image {
        let light = v3(0.5, 0.25, 1.0).normalized();
        let forward = v3(0.0, 0.0, -1.0);
        let r = f64::from(size) / 2.0;
        let pixels = (0..size * size)
            .map(|k| {
                let x = (f64::from(k % size) + 0.5 - r) / r;
                let y = (r - f64::from(k / size) - 0.5) / r;
                let d = x * x + y * y;
                if d > 1.0 {
                    return [0; 4];
                }
                let n = v3(x, y, (1.0 - d).sqrt());
                let [a, b, c] = self.lit(n * (TILE / 2.0), n, light, forward);
                [a, b, c, alpha].map(|v| (v * 255.0).round() as u8)
            })
            .collect();
        Image {
            width: size,
            height: size,
            pixels,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain() -> Surface {
        Surface {
            diffuse: [1.0; 3],
            ambient: [0.0; 3],
            emissive: [0.0; 3],
            specular: [0.0; 3],
            exponent: 20.0,
            image: None,
            relief: None,
            frame: Placement::default(),
        }
    }

    const UP: Vec3 = Vec3 {
        x: 0.0,
        y: 0.0,
        z: 1.0,
    };

    fn image(pixels: Vec<[u8; 4]>) -> Arc<Image> {
        Arc::new(Image {
            width: pixels.len() as u32,
            height: 1,
            pixels,
        })
    }

    #[test]
    fn an_image_lies_on_a_face_and_moves_with_the_body() {
        // Left half red, right half blue.
        let s = Surface {
            image: Some(image(vec![[255, 0, 0, 255], [0, 0, 255, 255]])),
            ..plain()
        };
        let top = |s: &Surface, x: f64| s.lit(v3(x, 0.0, 5.0), UP, UP, -UP);
        assert_eq!(top(&s, 10.0), [1.0, 0.0, 0.0]);
        assert_eq!(top(&s, 60.0), [0.0, 0.0, 1.0]);
        // The next tile.
        assert_eq!(top(&s, 110.0), [1.0, 0.0, 0.0]);
        // The body moved by half a tile: the image with it.
        let moved = Surface {
            frame: Placement {
                t: v3(50.0, 0.0, 0.0),
                ..Placement::default()
            }
            .inverse(),
            ..s
        };
        assert_eq!(top(&moved, 60.0), [1.0, 0.0, 0.0]);
    }

    #[test]
    fn light_ambient_emissive_and_highlight_add_up() {
        let side = v3(1.0, 0.0, 0.0);
        let dark = plain().lit(Vec3::default(), side, UP, -UP);
        assert!((dark[0] - 0.3).abs() < 1e-6);
        let s = Surface {
            ambient: [0.5, 0.0, 0.0],
            emissive: [0.0, 0.1, 0.0],
            ..plain()
        };
        let c = s.lit(Vec3::default(), side, UP, -UP);
        assert!((c[0] - 0.5).abs() < 1e-6 && (c[1] - 0.4).abs() < 1e-6);
        // Straight back to the eye the highlight is whole, aside it is gone.
        let s = Surface {
            diffuse: [0.0; 3],
            specular: [1.0; 3],
            ..plain()
        };
        assert_eq!(s.lit(Vec3::default(), UP, UP, -UP), [1.0; 3]);
        assert!(s.lit(Vec3::default(), side, UP, -UP)[0] < 1e-3);
        assert_eq!(
            shade([0.2, 0.2, 0.2], [0.5, 0.0, 0.0], [0.0, 0.1, 0.0], 0.25),
            [0.5, 0.3, 0.2, 0.75]
        );
    }

    #[test]
    fn a_normal_map_turns_the_light_and_a_reflection_map_mirrors_the_surroundings() {
        // Leaning right in the left half, even in the right half.
        let bumps = image(vec![[255, 128, 128, 255], [128, 128, 255, 255]]);
        let s = Surface {
            relief: Some(Relief::Normal(bumps)),
            ..plain()
        };
        let at = |x: f64| s.lit(v3(x, 0.0, 0.0), UP, UP, -UP)[0];
        assert!(at(10.0) < 0.35 && at(60.0) > 0.99);
        // Green above, red below: a face looked straight at mirrors what is behind the eye.
        let sky = Arc::new(Image {
            width: 1,
            height: 2,
            pixels: vec![[0, 255, 0, 255], [255, 0, 0, 255]],
        });
        let s = Surface {
            diffuse: [0.0; 3],
            specular: [1.0; 3],
            exponent: 1e6,
            relief: Some(Relief::Reflection(sky)),
            ..plain()
        };
        let aside = v3(0.3, 0.0, 1.0).normalized();
        assert_eq!(s.lit(Vec3::default(), aside, UP, -UP), [0.0, 1.0, 0.0]);
        let ball = s.ball(9, 0.5);
        assert_eq!(ball.pixels[0], [0; 4]);
        assert_eq!(ball.pixels[40][3], 128);
    }
}
