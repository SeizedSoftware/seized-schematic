//! Drawings and images behind a harness 3D document's contents (T10.34; spec HPRJ-047,
//! HPRJ-048): a DXF drawing or a bmp, gif, jpg or png image copied into the project folder,
//! lying in the X/Y plane at its lower-left corner, with width and height, rotation, a
//! border colour and the aspect-ratio lock (always on for drawings).

use std::sync::Arc;

use seized_geom::model3d::Quat;
use seized_geom::primitives::Placement;
use seized_geom::texture::{Image, Surface, TILE};
use seized_geom::view3d::{Mesh, Vec3, v3};

use crate::command::Change;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

pub const CLASS: &str = "harness_background";
/// [`Kind::key`].
pub const KIND_KEY: &str = "harness_background.kind";
/// The tree label.
pub const NAME_KEY: &str = "harness_background.name";
/// The copy's file name in the project folder's backgrounds folder.
pub const FILE_KEY: &str = "harness_background.file";
/// The lower-left corner, mm.
pub const X_KEY: &str = "harness_background.x";
pub const Y_KEY: &str = "harness_background.y";
/// Degrees, counter-clockwise about the lower-left corner.
pub const ROTATION_KEY: &str = "harness_background.rotation";
pub const WIDTH_KEY: &str = "harness_background.width";
pub const HEIGHT_KEY: &str = "harness_background.height";
/// The file's own width over height, which a locked aspect ratio keeps.
pub const RATIO_KEY: &str = "harness_background.ratio";
/// The file's own width, mm, for a drawing's scale.
pub const NATURAL_WIDTH_KEY: &str = "harness_background.natural_width";
/// Width over own width (HPRJ-047), kept with the width.
pub const SCALE_KEY: &str = "harness_background.scale";
pub const LOCKED_KEY: &str = "harness_background.aspect_locked";
pub const BORDER_KEY: &str = "harness_background.border_color";

/// What a background is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A DXF drawing (HPRJ-047).
    Drawing,
    /// A raster image (HPRJ-048).
    Image,
}

impl Kind {
    pub fn key(self) -> &'static str {
        match self {
            Kind::Drawing => "drawing",
            Kind::Image => "image",
        }
    }
}

/// The kind of background `o`.
pub fn kind(o: &Object) -> Kind {
    if o.text(KIND_KEY) == Kind::Image.key() {
        Kind::Image
    } else {
        Kind::Drawing
    }
}

fn dec(o: &Object, key: &str) -> f64 {
    o.get(key).and_then(Value::as_dec).unwrap_or(0.0)
}

/// Document `document`'s backgrounds.
pub fn backgrounds(doc: &Document, document: ObjectId) -> Vec<&Object> {
    doc.children(document)
        .filter(|o| o.class == CLASS)
        .collect()
}

/// A new background in `document` (HPRJ-047, HPRJ-048): `file` (the project's copy) of its
/// own size `natural` (width, height; mm for a drawing, pixels for an image), its lower-left
/// corner at `at`, `width` wide (the height following the aspect ratio).
pub fn add(
    document: ObjectId,
    kind: Kind,
    name: &str,
    file: &str,
    natural: (f64, f64),
    at: [f64; 2],
    width: f64,
) -> Result<(ObjectId, Change), String> {
    let (nw, nh) = natural;
    if !(nw > 0.0 && nh > 0.0) {
        return Err("The file has no size".into());
    }
    if width.is_nan() || width <= 0.0 {
        return Err("The width must be more than 0".into());
    }
    let ratio = nw / nh;
    let mut o = Object::new(CLASS);
    o.parent = Some(document);
    for (k, v) in [
        (KIND_KEY, Value::Text(kind.key().into())),
        (NAME_KEY, Value::Text(name.into())),
        (FILE_KEY, Value::Text(file.into())),
        (X_KEY, Value::Dec(at[0])),
        (Y_KEY, Value::Dec(at[1])),
        (ROTATION_KEY, Value::Dec(0.0)),
        (WIDTH_KEY, Value::Dec(width)),
        (HEIGHT_KEY, Value::Dec(width / ratio)),
        (RATIO_KEY, Value::Dec(ratio)),
        (NATURAL_WIDTH_KEY, Value::Dec(nw)),
        (SCALE_KEY, Value::Dec(width / natural_mm(kind, nw))),
        (LOCKED_KEY, Value::Bool(true)),
    ] {
        o.props.insert_raw(k, 0, v);
    }
    Ok((o.id, Change::Insert(o)))
}

/// An image placed by two opposite corners (HPRJ-048): its lower-left corner and width,
/// the height following the image's aspect ratio when locked (the default).
pub fn by_corners(a: [f64; 2], b: [f64; 2]) -> ([f64; 2], f64) {
    ([a[0].min(b[0]), a[1].min(b[1])], (b[0] - a[0]).abs())
}

/// Whether `o` keeps its aspect ratio: drawings always, images unless unlocked.
pub fn locked(o: &Object) -> bool {
    kind(o) == Kind::Drawing || o.get(LOCKED_KEY).and_then(Value::as_bool).unwrap_or(true)
}

/// Width or Height (HPRJ-047, HPRJ-048): the other follows while the aspect ratio is locked.
pub fn set_size(
    o: &Object,
    width: Option<f64>,
    height: Option<f64>,
) -> Result<Vec<Change>, String> {
    let ratio = dec(o, RATIO_KEY).max(1e-12);
    let bad = |v: f64| v.is_nan() || v <= 0.0;
    if width.is_some_and(bad) || height.is_some_and(bad) {
        return Err("Width and height must be more than 0".into());
    }
    let (w, h) = match (width, height, locked(o)) {
        (Some(w), _, true) => (w, w / ratio),
        (None, Some(h), true) => (h * ratio, h),
        (w, h, false) => (
            w.unwrap_or_else(|| dec(o, WIDTH_KEY)),
            h.unwrap_or_else(|| dec(o, HEIGHT_KEY)),
        ),
        (None, None, true) => return Ok(Vec::new()),
    };
    Ok(vec![
        Change::set(o.id, WIDTH_KEY, Value::Dec(w)),
        Change::set(o.id, HEIGHT_KEY, Value::Dec(h)),
        Change::set(
            o.id,
            SCALE_KEY,
            Value::Dec(w / natural_mm(kind(o), dec(o, NATURAL_WIDTH_KEY))),
        ),
    ])
}

/// The aspect-ratio lock (HPRJ-048); a drawing's cannot be released. Locking again gives
/// the height of the image's own ratio.
pub fn set_locked(o: &Object, on: bool) -> Result<Vec<Change>, String> {
    if kind(o) == Kind::Drawing && !on {
        return Err("A drawing keeps its aspect ratio".into());
    }
    let mut out = vec![Change::set(o.id, LOCKED_KEY, Value::Bool(on))];
    if on {
        let w = dec(o, WIDTH_KEY);
        out.push(Change::set(
            o.id,
            HEIGHT_KEY,
            Value::Dec(w / dec(o, RATIO_KEY).max(1e-12)),
        ));
    }
    Ok(out)
}

/// Own width `natural` in mm: a drawing's as it is, an image's from its pixels.
pub fn natural_mm(kind: Kind, natural: f64) -> f64 {
    match kind {
        Kind::Drawing => natural,
        Kind::Image => natural * 25.4 / crate::image::DPI,
    }
    .max(1e-12)
}

/// Background `o` at `scale` times its own size (HPRJ-047).
pub fn set_scale(o: &Object, scale: f64) -> Result<Vec<Change>, String> {
    let width = scale * natural_mm(kind(o), dec(o, NATURAL_WIDTH_KEY));
    set_size(o, Some(width), None)
}

/// Background `o`'s width and height, mm.
pub fn size(o: &Object) -> (f64, f64) {
    (dec(o, WIDTH_KEY), dec(o, HEIGHT_KEY))
}

/// Unit-square point `u` (0..1 across, 0..1 up) of background `o` in the document, at
/// height `z`.
pub fn place(o: &Object, u: [f64; 2], z: f64) -> Vec3 {
    let (s, c) = dec(o, ROTATION_KEY).to_radians().sin_cos();
    let (x, y) = (u[0] * dec(o, WIDTH_KEY), u[1] * dec(o, HEIGHT_KEY));
    v3(
        dec(o, X_KEY) + x * c - y * s,
        dec(o, Y_KEY) + x * s + y * c,
        z,
    )
}

/// Backgrounds lie just below the X/Y plane, under the parts and paths drawn on it.
pub const DEPTH: f64 = -0.5;

/// The box around the backgrounds of `document`; none without one.
pub fn extent(doc: &Document, document: ObjectId) -> Option<(Vec3, Vec3)> {
    backgrounds(doc, document)
        .into_iter()
        .flat_map(|o| [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]].map(|p| place(o, p, DEPTH)))
        .fold(None, |b, p| {
            let (lo, hi) = b.unwrap_or((p, p));
            Some((
                v3(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z)),
                v3(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z)),
            ))
        })
}

/// Drawing `o`'s lines as flat ribbons (`segments` in its unit square), `color`.
pub fn lines_mesh(o: &Object, segments: &[[[f64; 2]; 2]], color: [f32; 4]) -> Mesh {
    let half = (dec(o, WIDTH_KEY).max(dec(o, HEIGHT_KEY)) / 1000.0).max(0.05);
    let mut m = Mesh {
        positions: Vec::new(),
        triangles: Vec::new(),
        color,
        vertex_colors: Vec::new(),
        surface: None,
    };
    for [a, b] in segments {
        let (pa, pb) = (place(o, *a, DEPTH), place(o, *b, DEPTH));
        let d = pb - pa;
        let len = d.length();
        if len < 1e-9 {
            continue;
        }
        let n = v3(-d.y / len * half, d.x / len * half, 0.0);
        let base = m.positions.len() as u32;
        m.positions.extend([pa + n, pa - n, pb - n, pb + n]);
        // Both sides, so the line shows from above and below.
        m.triangles.extend([
            [base, base + 1, base + 2],
            [base, base + 2, base + 3],
            [base, base + 2, base + 1],
            [base, base + 3, base + 2],
        ]);
    }
    m
}

fn quad(corners: [Vec3; 4]) -> Mesh {
    Mesh {
        positions: corners.to_vec(),
        // Both sides, so it shows from below too.
        triangles: vec![[0, 1, 2], [0, 2, 3], [0, 2, 1], [0, 3, 2]],
        color: [1.0; 4],
        vertex_colors: Vec::new(),
        surface: None,
    }
}

/// `img` as the texture of an area `width` by `height`: a square whose lower left it fills to
/// the area's shape, `size` pixels wide. A texture's tile is square, an image is not.
pub fn squared(img: &Image, width: f64, height: f64, size: u32) -> Image {
    let long = width.max(height).max(1e-9);
    let (w, h) = (width / long, height / long);
    let last = |n: u32| f64::from(n.max(1) - 1);
    let pixels = (0..size * size)
        .map(|k| {
            let x = (f64::from(k % size) + 0.5) / f64::from(size) / w;
            let y = 1.0 - (f64::from(k / size) + 0.5) / f64::from(size);
            let v = 1.0 - y / h;
            // What lies beyond the image repeats its edge, so none of it bleeds in.
            let col = (x * f64::from(img.width))
                .floor()
                .clamp(0.0, last(img.width)) as u32;
            let row = (v * f64::from(img.height))
                .floor()
                .clamp(0.0, last(img.height)) as u32;
            let [r, g, b, a] = img.pixels[(row * img.width + col) as usize];
            // Transparent parts show white, as paper does.
            let over = |c: u8| {
                let (c, a) = (u32::from(c), u32::from(a));
                ((c * a + 255 * (255 - a)) / 255) as u8
            };
            [over(r), over(g), over(b), 255]
        })
        .collect();
    Image {
        width: size,
        height: size,
        pixels,
    }
}

/// Image `o`, drawn with `texture`, its picture [`squared`] to its width and height.
pub fn image_mesh(o: &Object, texture: Arc<Image>) -> Mesh {
    let corners = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]].map(|u| place(o, u, DEPTH));
    // From the image's lower-left corner and direction, its longer side one tile long.
    let long = dec(o, WIDTH_KEY).max(dec(o, HEIGHT_KEY)).max(1e-9);
    let lying = Placement {
        t: corners[0],
        q: Quat::axis_angle(v3(0.0, 0.0, 1.0), dec(o, ROTATION_KEY)),
        scale: long / TILE,
    };
    let mut m = quad(corners);
    m.surface = Some(Surface {
        // As it is, whatever the light.
        diffuse: [0.0; 3],
        ambient: [1.0; 3],
        emissive: [0.0; 3],
        specular: [0.0; 3],
        exponent: 1.0,
        image: Some(texture),
        relief: None,
        frame: lying.inverse(),
    });
    m
}

/// The border of background `o` in its colour, if it has one (HPRJ-048).
pub fn border_mesh(o: &Object) -> Option<Mesh> {
    let color = crate::connection_data::rgba(o.text(BORDER_KEY))?;
    let c = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    let sides = [0, 1, 2, 3].map(|k| [c[k], c[(k + 1) % 4]]);
    let mut m = lines_mesh(o, &sides, color);
    for p in &mut m.positions {
        // Over the image's edge.
        p.z += 0.05;
    }
    Some(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drawing_keeps_its_ratio_and_an_unlocked_image_does_not() {
        // HPRJ-047 AC: a drawing set to width 500 adjusts its height.
        let doc = ObjectId::new();
        let (_, c) = add(
            doc,
            Kind::Drawing,
            "Board",
            "b.dxf",
            (200.0, 100.0),
            [0.0; 2],
            200.0,
        )
        .unwrap();
        let Change::Insert(mut d) = c else { panic!() };
        let apply = |o: &mut Object, cs: Vec<Change>| {
            for c in cs {
                if let Change::SetProp { key, value, .. } = c {
                    o.props.insert_raw(&key, 0, value.unwrap());
                }
            }
        };
        let cs = set_size(&d, Some(500.0), None).unwrap();
        apply(&mut d, cs);
        assert_eq!(dec(&d, HEIGHT_KEY), 250.0);
        assert_eq!(dec(&d, SCALE_KEY), 2.5);
        let cs = set_scale(&d, 0.5).unwrap();
        apply(&mut d, cs);
        assert_eq!(size(&d), (100.0, 50.0));
        assert!(set_locked(&d, false).is_err());
        // HPRJ-048 AC: an image with the ratio unlocked takes different width and height.
        let (lower_left, width) = by_corners([40.0, 30.0], [10.0, 0.0]);
        assert_eq!((lower_left, width), ([10.0, 0.0], 30.0));
        let (_, c) = add(
            doc,
            Kind::Image,
            "Photo",
            "p.png",
            (640.0, 480.0),
            lower_left,
            width,
        )
        .unwrap();
        let Change::Insert(mut img) = c else { panic!() };
        assert_eq!(dec(&img, HEIGHT_KEY), 22.5);
        let cs = set_locked(&img, false).unwrap();
        apply(&mut img, cs);
        let cs = set_size(&img, Some(100.0), Some(20.0)).unwrap();
        apply(&mut img, cs);
        assert_eq!((dec(&img, WIDTH_KEY), dec(&img, HEIGHT_KEY)), (100.0, 20.0));
        assert!(set_size(&img, Some(-1.0), None).is_err());
        // Placed with rotation about the lower-left corner.
        img.props.insert_raw(ROTATION_KEY, 0, Value::Dec(90.0));
        let p = place(&img, [1.0, 0.0], 0.0);
        assert!((p.x - 10.0).abs() < 1e-9 && (p.y - 100.0).abs() < 1e-9);
        // 100 by 20: the picture lies in the lower fifth of its texture, and the mesh finds it
        // there, turned as the image is.
        let two = Image {
            width: 2,
            height: 1,
            pixels: vec![[255, 0, 0, 255], [0, 0, 255, 255]],
        };
        let m = image_mesh(&img, Arc::new(squared(&two, 100.0, 20.0, 50)));
        let up = v3(0.0, 0.0, 1.0);
        let at = |u: [f64; 2]| {
            let surface = m.surface.as_ref().unwrap();
            surface.lit(place(&img, u, DEPTH), up, up, -up)
        };
        assert_eq!(at([0.25, 0.5]), [1.0, 0.0, 0.0]);
        assert_eq!(at([0.75, 0.5]), [0.0, 0.0, 1.0]);
        assert!(border_mesh(&img).is_none());
        img.props
            .insert_raw(BORDER_KEY, 0, Value::Text("#ff0000".into()));
        assert_eq!(border_mesh(&img).unwrap().color, [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(
            lines_mesh(&d, &[[[0.0, 0.0], [1.0, 1.0]]], [0.0; 4])
                .triangles
                .len(),
            4
        );
    }
}
