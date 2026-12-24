//! A 3D view as an image without a graphics card (T10.82; spec HPRJ-050): the scene's
//! meshes and part models through the view's orthographic camera into a depth buffer, lit and in
//! their materials as in the 3D view (ADR-0287), with their edges and what shows through transparent parts
//! (ADR-0245), over the view's background gradient. What the export needs is the picture the
//! view shows, not the renderer's speed, and a CPU raster gives the same image on every
//! computer and in tests.

use image::{Rgba, RgbaImage};
use seized_geom::drawn::{Placed, mesh_normals};
use seized_geom::texture::{Surface, brightness, headlight};
use seized_geom::view3d::{Camera, Mesh, Vec3};

/// A corner on the screen: x, y and depth, its shaded colour, and for a material where it lies
/// and its normal.
#[derive(Clone, Copy)]
struct Corner {
    at: (f64, f64, f64),
    color: [f32; 4],
    place: Vec3,
    normal: Vec3,
}

/// A material under the light of the view.
struct Lit<'a> {
    surface: &'a Surface,
    alpha: f32,
    light: Vec3,
    forward: Vec3,
}

/// A part of the scene on the screen.
struct Part<'a> {
    material: Option<Lit<'a>>,
    transparent: bool,
    /// The centre's depth: transparent parts are drawn from back to front.
    depth: f64,
    triangles: Vec<[Corner; 3]>,
    edges: Vec<[Corner; 2]>,
}

/// An edge fades away below the first length in pixels and is whole from the second, as in
/// the 3D view's shader.
const EDGE_FADE: (f64, f64) = (3.0, 12.0);

/// The image of `meshes` and `models` as `camera` shows them in a viewport of `size`
/// pixels, over `background` (top and bottom colour, RGBA 0..1).
pub fn render(
    meshes: &[Mesh],
    models: &[Placed],
    camera: &Camera,
    size: (u32, u32),
    background: [[f32; 4]; 2],
) -> RgbaImage {
    let (w, h) = (size.0.max(1), size.1.max(1));
    let mut img = RgbaImage::new(w, h);
    for y in 0..h {
        let t = f64::from(y) / f64::from((h - 1).max(1));
        let c: [f32; 4] = std::array::from_fn(|k| {
            background[0][k] + (background[1][k] - background[0][k]) * t as f32
        });
        for x in 0..w {
            img.put_pixel(x, y, rgba(c));
        }
    }
    let (_, _, forward) = camera.basis();
    let (cx, cy) = (f64::from(w) / 2.0, f64::from(h) / 2.0);
    let on_screen = |p: Vec3| {
        let (sx, sy) = camera.to_screen(p);
        (cx + sx, cy + sy, (p - camera.target).dot(forward))
    };
    let light = headlight(camera);
    let corner = |p: Vec3, n: Vec3, c: [f32; 4]| {
        let k = brightness(n, light);
        Corner {
            at: on_screen(p),
            color: [c[0] * k, c[1] * k, c[2] * k, c[3]],
            place: p,
            normal: n,
        }
    };
    let depth_of = |b: Option<(Vec3, Vec3)>| {
        b.map_or(0.0, |(lo, hi)| {
            ((lo + hi) * 0.5 - camera.target).dot(forward)
        })
    };
    let mut parts: Vec<Part> = Vec::new();
    for m in meshes {
        let color = |i: u32| *m.vertex_colors.get(i as usize).unwrap_or(&m.color);
        parts.push(Part {
            material: m.surface.as_ref().map(|surface| Lit {
                surface,
                alpha: m.color[3],
                light,
                forward,
            }),
            transparent: m.color[3] < 1.0 || m.vertex_colors.iter().any(|c| c[3] < 1.0),
            depth: depth_of(m.bounds()),
            triangles: m
                .triangles
                .iter()
                .zip(mesh_normals(m))
                .map(|(t, n)| {
                    [0, 1, 2].map(|k| corner(m.positions[t[k] as usize], n[k], color(t[k])))
                })
                .collect(),
            edges: Vec::new(),
        });
    }
    for p in models {
        let mut edges = Vec::new();
        for e in &p.model.edges {
            let length: f64 = e.windows(2).map(|w| (w[1] - w[0]).length()).sum();
            let (from, to) = EDGE_FADE;
            let t = ((length / camera.scale - from) / (to - from)).clamp(0.0, 1.0);
            let c = p.color;
            let alpha = c[3] * (t * t * (3.0 - 2.0 * t)) as f32;
            if alpha > 0.0 {
                let color = [c[0] * 0.25, c[1] * 0.25, c[2] * 0.25, alpha];
                edges.extend(e.windows(2).map(|w| {
                    [w[0], w[1]].map(|q| Corner {
                        at: on_screen(p.at.apply(q)),
                        color,
                        place: q,
                        normal: forward,
                    })
                }));
            }
        }
        parts.push(Part {
            material: None,
            transparent: p.transparent(),
            depth: depth_of(p.bounds()),
            triangles: p
                .model
                .corners
                .as_chunks::<3>()
                .0
                .iter()
                .map(|t| {
                    [0, 1, 2].map(|k| {
                        let c = &t[k];
                        corner(
                            p.at.apply(c.position),
                            p.at.apply_direction(c.normal),
                            p.color_of(c),
                        )
                    })
                })
                .collect(),
            edges,
        });
    }
    let mut picture = Picture {
        depth: vec![f64::INFINITY; (w * h) as usize],
        img,
        // An edge lies on its faces: a pixel's width nearer, so it is not hidden by them.
        lift: camera.scale,
    };
    parts.sort_by(|a, b| (a.transparent.cmp(&b.transparent)).then(b.depth.total_cmp(&a.depth)));
    let split = parts.partition_point(|p| !p.transparent);
    for p in &parts[..split] {
        p.triangles
            .iter()
            .for_each(|t| picture.triangle(t, p.material.as_ref(), true));
    }
    for p in &parts[..split] {
        p.edges.iter().for_each(|e| picture.line(e));
    }
    for p in &parts[split..] {
        // The sides facing away first: they are behind the ones facing the viewer.
        let away = |t: &[Corner; 3]| area(t[0].at, t[1].at, t[2].at.0, t[2].at.1) > 0.0;
        for t in p.triangles.iter().filter(|t| away(t)) {
            picture.triangle(t, p.material.as_ref(), false);
        }
        for t in p.triangles.iter().filter(|t| !away(t)) {
            picture.triangle(t, p.material.as_ref(), false);
        }
        p.edges.iter().for_each(|e| picture.line(e));
    }
    picture.img
}

fn rgba(c: [f32; 4]) -> Rgba<u8> {
    Rgba(c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8))
}

/// Twice the area of `a`, `b` and the point `x`, `y`, signed: screen y runs down, so a
/// triangle seen from its front has a negative one.
fn area(a: (f64, f64, f64), b: (f64, f64, f64), x: f64, y: f64) -> f64 {
    (b.0 - a.0) * (y - a.1) - (b.1 - a.1) * (x - a.0)
}

struct Picture {
    img: RgbaImage,
    depth: Vec<f64>,
    /// How far edges are drawn before their faces (mm).
    lift: f64,
}

impl Picture {
    /// Draws `c` over pixel `x`, `y` where `z` is nearer than what is there.
    fn put(&mut self, x: u32, y: u32, z: f64, c: [f32; 4], write_depth: bool) {
        let k = (y * self.img.width() + x) as usize;
        if z >= self.depth[k] {
            return;
        }
        if write_depth {
            self.depth[k] = z;
        }
        let under = self.img.get_pixel(x, y).0.map(|v| f32::from(v) / 255.0);
        let a = c[3].clamp(0.0, 1.0);
        let mix = |k: usize| c[k] * a + under[k] * (1.0 - a);
        self.img.put_pixel(
            x,
            y,
            rgba([mix(0), mix(1), mix(2), a + under[3] * (1.0 - a)]),
        );
    }

    fn triangle(&mut self, t: &[Corner; 3], material: Option<&Lit>, write_depth: bool) {
        let v = t.map(|c| c.at);
        let whole = area(v[0], v[1], v[2].0, v[2].1);
        if whole.abs() < 1e-12 {
            return;
        }
        let range = |values: [f64; 3], end: u32| {
            let lo = values.into_iter().fold(f64::INFINITY, f64::min);
            let hi = values.into_iter().fold(f64::NEG_INFINITY, f64::max);
            (
                lo.floor().max(0.0) as i64,
                hi.ceil().min(f64::from(end) - 1.0) as i64,
            )
        };
        let (min_x, max_x) = range(v.map(|p| p.0), self.img.width());
        let (min_y, max_y) = range(v.map(|p| p.1), self.img.height());
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
                let w = [
                    area(v[1], v[2], px, py) / whole,
                    area(v[2], v[0], px, py) / whole,
                    area(v[0], v[1], px, py) / whole,
                ];
                if w.iter().any(|w| *w < 0.0) {
                    continue;
                }
                let z = w[0] * v[0].2 + w[1] * v[1].2 + w[2] * v[2].2;
                // What is hidden needs no colour, and a material's costs the most.
                if z >= self.depth[(y as u32 * self.img.width() + x as u32) as usize] {
                    continue;
                }
                let blend =
                    |f: fn(&Corner) -> Vec3| f(&t[0]) * w[0] + f(&t[1]) * w[1] + f(&t[2]) * w[2];
                let c = match material {
                    Some(m) => {
                        let n = blend(|c| c.normal).normalized();
                        let [r, g, b] = m.surface.lit(blend(|c| c.place), n, m.light, m.forward);
                        [r, g, b, m.alpha]
                    }
                    None => std::array::from_fn(|k| {
                        (0..3).map(|i| t[i].color[k] * w[i] as f32).sum::<f32>()
                    }),
                };
                self.put(x as u32, y as u32, z, c, write_depth);
            }
        }
    }

    fn line(&mut self, [a, b]: &[Corner; 2]) {
        let (w, h) = (f64::from(self.img.width()), f64::from(self.img.height()));
        let (dx, dy) = (b.at.0 - a.at.0, b.at.1 - a.at.1);
        let steps = dx.abs().max(dy.abs()).ceil().max(1.0);
        // The stretch inside the picture only: an edge can run far outside it.
        let (mut from, mut to) = (0.0f64, 1.0f64);
        for (start, d, end) in [(a.at.0, dx, w), (a.at.1, dy, h)] {
            if d.abs() > 1e-12 {
                let (p, q) = (-start / d, (end - start) / d);
                (from, to) = (from.max(p.min(q)), to.min(p.max(q)));
            } else if start < 0.0 || start >= end {
                return;
            }
        }
        let mut k = (from * steps).ceil();
        // Up to the last point: the next line begins there.
        while k <= to * steps && k < steps {
            let t = k / steps;
            let (x, y) = (a.at.0 + dx * t, a.at.1 + dy * t);
            if x >= 0.0 && y >= 0.0 && x < w && y < h {
                let z = a.at.2 + (b.at.2 - a.at.2) * t - self.lift;
                self.put(x as u32, y as u32, z, a.color, false);
            }
            k += 1.0;
        }
    }
}

/// The image as a PNG file's bytes.
pub fn png(img: &RgbaImage) -> Result<Vec<u8>, String> {
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_geom::view3d::{Viewpoint, v3};

    #[test]
    fn the_nearer_face_is_drawn_and_the_background_shows_round_it() {
        // HPRJ-050 AC: the image shows the current view.
        let square = |z: f64, color: [f32; 4]| Mesh {
            positions: vec![
                v3(-10.0, -10.0, z),
                v3(10.0, -10.0, z),
                v3(10.0, 10.0, z),
                v3(-10.0, 10.0, z),
            ],
            triangles: vec![[0, 1, 2], [0, 2, 3]],
            color,
            vertex_colors: Vec::new(),
            surface: None,
        };
        let red = square(5.0, [1.0, 0.0, 0.0, 1.0]);
        let blue = square(-5.0, [0.0, 0.0, 1.0, 1.0]);
        let camera = Camera {
            target: v3(0.0, 0.0, 0.0),
            view: Viewpoint::Top.view(),
            scale: 0.5,
            ..Camera::default()
        };
        let bg = [[1.0, 1.0, 1.0, 1.0], [1.0, 1.0, 1.0, 1.0]];
        let img = render(&[blue.clone(), red.clone()], &[], &camera, (100, 100), bg);
        // From the top, the square at z 5 hides the one at z -5, in either order.
        let centre = img.get_pixel(50, 50);
        assert!(centre[0] > 200 && centre[2] < 50, "{centre:?}");
        assert_eq!(img, render(&[red, blue], &[], &camera, (100, 100), bg));
        assert_eq!(*img.get_pixel(2, 2), Rgba([255, 255, 255, 255]));
        let bytes = png(&img).unwrap();
        assert_eq!(&bytes[1..4], b"PNG");
    }

    #[test]
    fn a_transparent_model_shows_what_is_behind_it_and_its_edges() {
        use seized_geom::drawn::Drawn;
        use seized_geom::model3d::{Model, Rigid};
        let cube = std::sync::Arc::new(Drawn::new(&Model::cuboid(
            v3(-10.0, -10.0, 0.0),
            v3(10.0, 10.0, 10.0),
        )));
        let place = |z: f64, color: [f32; 4]| Placed {
            model: cube.clone(),
            at: Rigid {
                translation: v3(0.0, 0.0, z),
                ..Rigid::IDENTITY
            },
            color,
            own_colors: true,
        };
        let camera = Camera {
            target: v3(0.0, 0.0, 0.0),
            view: Viewpoint::Top.view(),
            scale: 0.5,
            ..Camera::default()
        };
        let bg = [[1.0; 4]; 2];
        let blue = place(-30.0, [0.0, 0.0, 1.0, 1.0]);
        let img = |alpha: f32| {
            render(
                &[],
                &[place(0.0, [1.0, 0.0, 0.0, alpha]), blue.clone()],
                &camera,
                (100, 100),
                bg,
            )
        };
        let solid = *img(1.0).get_pixel(50, 50);
        assert!(solid[0] > 200 && solid[2] == 0, "{solid:?}");
        let glass = img(0.5);
        let centre = glass.get_pixel(50, 50);
        // Bottom and top of the glass leave a quarter of the blue.
        assert!(
            centre[0] > 150 && (30..100).contains(&centre[2]),
            "{centre:?}"
        );
        let rim = (28..=32)
            .map(|x| img(1.0).get_pixel(x, 50)[0])
            .min()
            .unwrap();
        assert!(rim < 80, "the edge is dark: {rim}");
    }
}
