//! The 3D viewport's GPU side (T8.1, ADR-0118): the scene drawn into an offscreen target of
//! its own (depth buffer, multisampling at the workstation's sample count, resolved), then
//! blitted into egui's pass by a paint callback. Opaque triangles come first, then the edges,
//! then what is transparent from back to front (ADR-0245). Bodies in a material are lit per
//! pixel with their images (ADR-0287). Without a wgpu device (tests, the glow
//! backend) nothing is drawn and the viewport still works.

use std::collections::HashMap;
use std::sync::{Arc, Weak};

use eframe::{egui, egui_wgpu, wgpu};
use seized_geom::drawn::{Drawn, Placed, around, mesh_normals};
use seized_geom::model3d::Rigid;
use seized_geom::texture::{Image, Relief, Surface, TILE, headlight};
use seized_geom::view3d::{Camera, Mesh, Vec3, v3};

const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Bytes of a vertex: position, normal, colour, extent of its own mesh.
const VERTEX_SIZE: u64 = 11 * 4;
/// Bytes of an edge's vertex: position, length of the edge.
const EDGE_SIZE: u64 = 4 * 4;
/// Bytes of an instance: the three rows of its transform, colour, whether faces keep theirs,
/// extent.
const INSTANCE_SIZE: u64 = 18 * 4;
/// Bytes of the uniform block: the clip matrix, the light with the pixels per millimetre, the
/// two background colours, the direction to the eye, how it is drawn.
const UNIFORM_SIZE: u64 = 16 * 4 + 5 * 4 * 4;

/// Bytes of a material: the three rows from the scene to its body in image tiles; the diffuse
/// colour with the alpha; the ambient colour with what the second image is; the emissive
/// colour; the specular colour with its exponent.
const MATERIAL_SIZE: u64 = 7 * 4 * 4;

const SCENE_SHADER: &str = r#"
struct U { clip: mat4x4<f32>, light: vec4<f32>, top: vec4<f32>, bottom: vec4<f32>, eye: vec4<f32>,
    // The shading model, the pixels smaller objects are left out below, whether faces seen
    // from behind are left out, whether transparent faces are dotted.
    style: vec4<f32> };
@group(0) @binding(0) var<uniform> u: U;
struct VOut { @builtin(position) pos: vec4<f32>, @location(0) color: vec4<f32> };
struct Face { @builtin(position) pos: vec4<f32>, @location(0) color: vec4<f32>, @location(1) shade: f32,
    @location(2) normal: vec3<f32>, @location(3) at: vec3<f32> };

struct Instance {
    @location(4) x: vec4<f32>, @location(5) y: vec4<f32>, @location(6) z: vec4<f32>,
    @location(7) color: vec4<f32>, @location(8) own: f32, @location(10) extent: f32,
};

fn place(i: Instance, p: vec4<f32>) -> vec3<f32> { return vec3<f32>(dot(i.x, p), dot(i.y, p), dot(i.z, p)); }

fn too_small(extent: f32) -> bool { return extent > 0.0 && extent * u.light.w < u.style.y; }

// A headlight: faces toward the eye are lit, both sides alike.
fn headlight(n: vec3<f32>) -> f32 { return 0.3 + 0.7 * abs(dot(n, u.light.xyz)); }

@vertex fn vs_mesh(@location(0) p: vec3<f32>, @location(1) n: vec3<f32>, @location(2) c: vec4<f32>,
    @location(9) extent: f32, i: Instance) -> Face {
    var o: Face;
    o.at = place(i, vec4<f32>(p, 1.0));
    o.pos = u.clip * vec4<f32>(o.at, 1.0);
    if too_small(max(extent, i.extent)) { o.pos = vec4<f32>(2.0, 2.0, 2.0, 1.0); }
    o.normal = normalize(place(i, vec4<f32>(n, 0.0)));
    o.shade = headlight(o.normal);
    // A face without a colour of its own has a negative one.
    let own = i.own > 0.5 && c.a >= 0.0;
    let color = select(i.color, vec4<f32>(c.rgb, c.a * i.color.a), own);
    o.color = color;
    return o;
}

@vertex fn vs_edge(@location(0) p: vec3<f32>, @location(3) length: f32, i: Instance) -> VOut {
    var o: VOut;
    o.pos = u.clip * vec4<f32>(place(i, vec4<f32>(p, 1.0)), 1.0);
    // Edges of a few pixels would only blacken a small part, so they fade away.
    let a = smoothstep(3.0, 12.0, length * u.light.w);
    o.color = vec4<f32>(i.color.rgb * 0.25, i.color.a * a);
    // Faded out altogether: put outside the view, so nothing is rasterised.
    if a == 0.0 || too_small(i.extent) { o.pos = vec4<f32>(2.0, 2.0, 2.0, 1.0); }
    return o;
}

@vertex fn vs_background(@builtin(vertex_index) i: u32) -> VOut {
    let x = f32((i << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(i & 2u) * 2.0 - 1.0;
    var o: VOut;
    o.pos = vec4<f32>(x, y, 1.0, 1.0);
    o.color = mix(u.top, u.bottom, (1.0 - y) * 0.5);
    return o;
}

@fragment fn fs(v: VOut) -> @location(0) vec4<f32> { return v.color; }

// Whether a pixel of alpha `a` is left out, so that what is left covers as much as it hides:
// a four by four pattern of thresholds, each once.
fn dotted_away(pos: vec4<f32>, a: f32) -> bool {
    if u.style.w <= 0.5 || a >= 1.0 { return false; }
    var order = array<u32, 16>(0u, 8u, 2u, 10u, 12u, 4u, 14u, 6u, 3u, 11u, 1u, 9u, 15u, 7u, 13u, 5u);
    return a <= (f32(order[(u32(pos.y) & 3u) * 4u + (u32(pos.x) & 3u)]) + 0.5) / 16.0;
}

@fragment fn fs_mesh(v: Face) -> @location(0) vec4<f32> {
    // Asked for before anything is discarded: neighbouring pixels take part.
    let side = normalize(cross(dpdx(v.at), dpdy(v.at)));
    let toward = dot(normalize(v.normal), u.eye.xyz);
    if u.style.z > 0.5 && toward < 0.0 { discard; }
    var color = v.color;
    if dotted_away(v.pos, color.a) { discard; }
    if u.style.w > 0.5 { color.a = 1.0; }
    let mode = u32(u.style.x);
    if mode == 0u { return vec4<f32>(color.rgb * headlight(side), color.a); }
    if mode == 1u { return vec4<f32>(color.rgb * v.shade, color.a); }
    // The side that is seen.
    let n = normalize(v.normal) * select(-1.0, 1.0, toward >= 0.0);
    let lit = dot(n, u.light.xyz);
    if mode == 2u {
        let gloss = pow(max(dot(n, normalize(u.light.xyz + u.eye.xyz)), 0.0), 40.0);
        return vec4<f32>(color.rgb * (0.3 + 0.7 * max(lit, 0.0)) + vec3<f32>(0.35 * gloss), color.a);
    }
    let cool = vec3<f32>(0.0, 0.0, 0.4) + 0.25 * color.rgb;
    let warm = vec3<f32>(0.35, 0.3, 0.0) + 0.6 * color.rgb;
    return vec4<f32>(mix(cool, warm, (1.0 + lit) * 0.5), color.a);
}

// A body in a material: the sums of seized_geom::texture::Surface::lit. A material says itself
// how it takes the light, so the shading model does not change it.
struct M {
    x: vec4<f32>, y: vec4<f32>, z: vec4<f32>,
    diffuse: vec4<f32>, ambient: vec4<f32>, emissive: vec4<f32>, specular: vec4<f32>,
};
@group(1) @binding(0) var<uniform> m: M;
@group(1) @binding(1) var image: texture_2d<f32>;
@group(1) @binding(2) var relief: texture_2d<f32>;
@group(1) @binding(3) var smp: sampler;
struct SOut { @builtin(position) pos: vec4<f32>, @location(0) p: vec3<f32>, @location(1) n: vec3<f32> };

@vertex fn vs_surface(@location(0) p: vec3<f32>, @location(1) n: vec3<f32>, @location(9) extent: f32,
    i: Instance) -> SOut {
    var o: SOut;
    o.p = place(i, vec4<f32>(p, 1.0));
    o.n = place(i, vec4<f32>(n, 0.0));
    o.pos = u.clip * vec4<f32>(o.p, 1.0);
    if too_small(max(extent, i.extent)) { o.pos = vec4<f32>(2.0, 2.0, 2.0, 1.0); }
    return o;
}

@fragment fn fs_surface(v: SOut) -> @location(0) vec4<f32> {
    let forward = -u.eye.xyz;
    let raw = normalize(v.n);
    var n = select(raw, -raw, dot(raw, forward) > 0.0);
    // The body's axes in the scene; an image runs along two of them.
    let axes = mat3x3<f32>(normalize(m.x.xyz), normalize(m.y.xyz), normalize(m.z.xyz));
    let own = abs(raw * axes);
    let p = vec4<f32>(v.p, 1.0);
    let at = vec3<f32>(dot(m.x, p), dot(m.y, p), dot(m.z, p));
    // Taken before the plane is chosen: at the plane's edge the image position jumps.
    let dx = dpdx(at);
    let dy = dpdy(at);
    var a = 0u;
    var b = 1u;
    if !(own.z >= own.x && own.z >= own.y) {
        a = select(0u, 1u, own.x >= own.y);
        b = 2u;
    }
    // An image's rows run from its top.
    let uv = vec2<f32>(at[a], -at[b]);
    let ddx = vec2<f32>(dx[a], -dx[b]);
    let ddy = vec2<f32>(dy[a], -dy[b]);
    let second = textureSampleGrad(relief, smp, uv, ddx, ddy).rgb;
    if m.ambient.w == 1.0 {
        let t = second * 2.0 - 1.0;
        n = normalize(axes[a] * t.x + axes[b] * t.y + n * max(t.z, 0.01));
    }
    if u.style.z > 0.5 && dot(raw, forward) > 0.0 { discard; }
    if dotted_away(v.pos, m.diffuse.a) { discard; }
    let alpha = select(m.diffuse.a, 1.0, u.style.w > 0.5);
    let color = textureSampleGrad(image, smp, uv, ddx, ddy).rgb;
    let k = 0.3 + 0.7 * abs(dot(n, u.light.xyz));
    var shine = vec3<f32>(pow(max(dot(n, normalize(u.light.xyz - forward)), 0.0), m.specular.w));
    if m.ambient.w == 2.0 {
        let r = reflect(forward, n);
        let round = atan2(r.y, r.x) / 6.283185307;
        // Not quite the edge, where the image would wrap to its other end.
        let height = clamp(0.5 - asin(clamp(r.z, -1.0, 1.0)) / 3.141592654, 0.0005, 0.9995);
        shine += textureSampleLevel(relief, smp, vec2<f32>(round, height), 0.0).rgb;
    }
    let body = max(m.diffuse.rgb * k, m.ambient.rgb) * color;
    return vec4<f32>(min(body + m.emissive.rgb + m.specular.rgb * shine, vec3<f32>(1.0)), alpha);
}
"#;

const BLIT_SHADER: &str = r#"
@group(0) @binding(0) var tex: texture_2d<f32>;
@group(0) @binding(1) var smp: sampler;
struct BOut { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> };

@vertex fn vs(@builtin(vertex_index) i: u32) -> BOut {
    let x = f32((i << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(i & 2u) * 2.0 - 1.0;
    var o: BOut;
    o.pos = vec4<f32>(x, y, 0.0, 1.0);
    o.uv = vec2<f32>((x + 1.0) * 0.5, (1.0 - y) * 0.5);
    return o;
}

@fragment fn fs(b: BOut) -> @location(0) vec4<f32> { return textureSample(tex, smp, b.uv); }
"#;

/// What a viewport draws, and a revision that changes with it.
#[derive(Debug, Default)]
pub struct Scene {
    /// Meshes made for this scene, in its coordinates.
    pub meshes: Vec<Mesh>,
    /// Part models, each drawn as often as it is placed.
    pub models: Vec<Placed>,
    pub revision: u64,
    pub bounds: Option<(Vec3, Vec3)>,
}

impl Scene {
    pub fn new(meshes: Vec<Mesh>, models: Vec<Placed>, revision: u64) -> Scene {
        // Every frame asks for the bounds: found once.
        let bounds = around(
            meshes
                .iter()
                .filter_map(Mesh::bounds)
                .chain(models.iter().filter_map(Placed::bounds))
                .flat_map(|(lo, hi)| [lo, hi]),
        );
        Scene {
            meshes,
            models,
            revision,
            bounds,
        }
    }

    /// Half the depth range that holds the scene, mm: its extent about `camera`'s target, with
    /// room.
    pub fn depth(&self, camera: &Camera) -> f64 {
        self.bounds.map_or(1000.0, |(lo, hi)| {
            let centre = (lo + hi) * 0.5;
            ((hi - lo).length() + (centre - camera.target).length()) * 1.5 + 1.0
        })
    }
}

/// One frame of a viewport, handed to the paint callback.
pub struct Frame3d {
    /// The viewport's key: one offscreen target each.
    pub key: egui::Id,
    pub size_px: [u32; 2],
    pub quality: seized_core::view3d_settings::Quality,
    pub camera: Camera,
    /// Half the depth range, mm, about the camera's target.
    pub depth: f64,
    pub background: [[f32; 4]; 2],
    pub scene: Arc<Scene>,
}

impl Frame3d {
    /// The uniform block's bytes.
    fn uniforms(&self) -> Vec<u8> {
        let size = (f64::from(self.size_px[0]), f64::from(self.size_px[1]));
        let m = self.camera.clip_matrix(size, self.depth);
        let (_, _, forward) = self.camera.basis();
        let light = headlight(&self.camera);
        let mut out = Vec::with_capacity(UNIFORM_SIZE as usize);
        for col in m {
            for v in col {
                out.extend_from_slice(&v.to_ne_bytes());
            }
        }
        let scale = 1.0 / self.camera.scale;
        for v in [light.x, light.y, light.z, scale].map(|v| v as f32) {
            out.extend_from_slice(&v.to_ne_bytes());
        }
        for c in self.background {
            put(&mut out, c);
        }
        let q = self.quality;
        put(
            &mut out,
            [-forward.x, -forward.y, -forward.z, 0.0].map(|v| v as f32),
        );
        let flag = |on: bool| f32::from(u8::from(on));
        put(
            &mut out,
            [
                q.shading as f32,
                q.culling,
                flag(q.cull_backfaces),
                flag(q.alternate_transparency),
            ],
        );
        out
    }
}

fn put(out: &mut Vec<u8>, values: impl IntoIterator<Item = f32>) {
    for v in values {
        out.extend_from_slice(&v.to_ne_bytes());
    }
}

fn put_vertex(out: &mut Vec<u8>, p: Vec3, n: Vec3, color: [f32; 4], extent: f32) {
    put(out, [p.x, p.y, p.z, n.x, n.y, n.z].map(|v| v as f32));
    put(out, color);
    put(out, [extent]);
}

/// How large what lies in `bounds` is at most, seen from any side (mm).
fn extent(bounds: Option<(Vec3, Vec3)>) -> f32 {
    bounds.map_or(0.0, |(lo, hi)| (hi - lo).length() as f32)
}

/// The vertices of a scene's own mesh, each with its colour.
fn mesh_vertices(m: &Mesh, out: &mut Vec<u8>) {
    let extent = extent(m.bounds());
    for (t, normals) in m.triangles.iter().zip(mesh_normals(m)) {
        for (i, n) in t.iter().zip(normals) {
            // ADR-0164: a baked texture's colour per vertex.
            let c = m.vertex_colors.get(*i as usize).unwrap_or(&m.color);
            put_vertex(out, m.positions[*i as usize], n, *c, extent);
        }
    }
}

/// A part model's vertices; a face without a colour of its own has a negative one.
fn model_vertices(m: &Drawn) -> Vec<u8> {
    let mut out = Vec::with_capacity(m.corners.len() * VERTEX_SIZE as usize);
    for c in &m.corners {
        let color = c.color.unwrap_or([-1.0; 4]);
        // Its size is the instance's.
        put_vertex(&mut out, c.position, c.normal, color, 0.0);
    }
    out
}

/// A part model's edges as separate lines, each point with its edge's length.
fn edge_vertices(m: &Drawn) -> Vec<u8> {
    let mut out = Vec::new();
    for e in &m.edges {
        let length: f64 = e.windows(2).map(|w| (w[1] - w[0]).length()).sum();
        for p in e.windows(2).flatten() {
            put(&mut out, [p.x, p.y, p.z, length].map(|v| v as f32));
        }
    }
    out
}

fn put_instance(out: &mut Vec<u8>, at: &Rigid, color: [f32; 4], own_colors: bool, extent: f32) {
    let [x, y, z] = [(1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, 1.0)]
        .map(|(x, y, z)| at.apply_direction(seized_geom::view3d::v3(x, y, z)));
    let t = at.translation;
    for row in [
        [x.x, y.x, z.x, t.x],
        [x.y, y.y, z.y, t.y],
        [x.z, y.z, z.z, t.z],
    ] {
        put(out, row.map(|v| v as f32));
    }
    put(out, color);
    put(out, [f32::from(u8::from(own_colors)), extent]);
}

/// A material's uniform block; `alpha` is its body's.
fn material_bytes(s: &Surface, alpha: f32) -> Vec<u8> {
    let mut out = Vec::with_capacity(MATERIAL_SIZE as usize);
    // The columns of the way from the scene to the body, in tiles.
    let origin = s.frame.apply(Vec3::default());
    let [x, y, z] = [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)]
        .map(|e| s.frame.apply(e) - origin);
    for row in [
        [x.x, y.x, z.x, origin.x],
        [x.y, y.y, z.y, origin.y],
        [x.z, y.z, z.z, origin.z],
    ] {
        put(&mut out, row.map(|v| (v / TILE) as f32));
    }
    let relief = match s.relief {
        None => 0.0,
        Some(Relief::Normal(_)) => 1.0,
        Some(Relief::Reflection(_)) => 2.0,
    };
    for (c, w) in [
        (s.diffuse, alpha),
        (s.ambient, relief),
        (s.emissive, 0.0),
        (s.specular, s.exponent),
    ] {
        put(&mut out, c);
        put(&mut out, [w]);
    }
    out
}

/// Vertices on the graphics card.
struct Vertices {
    buffer: wgpu::Buffer,
    count: u32,
}

impl Vertices {
    /// None when there is nothing in `bytes`: an empty buffer cannot be bound.
    fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bytes: &[u8],
        size: u64,
    ) -> Option<Vertices> {
        (!bytes.is_empty()).then(|| {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("view3d_vertices"),
                size: bytes.len() as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            queue.write_buffer(&buffer, 0, bytes);
            Vertices {
                buffer,
                count: (bytes.len() as u64 / size) as u32,
            }
        })
    }
}

/// A part model on the graphics card, as long as some scene holds the model.
struct ModelBuffers {
    model: Weak<Drawn>,
    triangles: Option<Vertices>,
    edges: Option<Vertices>,
}

/// The part models on the graphics card, by [`key`].
type Models = HashMap<usize, ModelBuffers>;

/// An image on the graphics card, as long as some scene holds it.
struct Texture {
    image: Weak<Image>,
    view: wgpu::TextureView,
}

/// `img` with its smaller copies, the first within what the card takes. An empty image is
/// white.
fn upload(device: &wgpu::Device, queue: &wgpu::Queue, img: &Image) -> wgpu::TextureView {
    let mut level =
        if img.pixels.len() == img.width as usize * img.height as usize && !img.pixels.is_empty() {
            img.clone()
        } else {
            Image {
                width: 1,
                height: 1,
                pixels: vec![[255; 4]],
            }
        };
    let most = device.limits().max_texture_dimension_2d;
    while level.width.max(level.height) > most {
        level = level.half();
    }
    let extent = |i: &Image| wgpu::Extent3d {
        width: i.width,
        height: i.height,
        depth_or_array_layers: 1,
    };
    let count = level.width.max(level.height).ilog2() + 1;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("view3d_image"),
        size: extent(&level),
        mip_level_count: count,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for n in 0..count {
        if n > 0 {
            level = level.half();
        }
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                mip_level: n,
                ..texture.as_image_copy()
            },
            level.pixels.as_flattened(),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(level.width * 4),
                rows_per_image: None,
            },
            extent(&level),
        );
    }
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

/// A model's address. No other model gets it while the weak reference beside its buffers
/// lives.
fn key(m: &Arc<Drawn>) -> usize {
    Arc::as_ptr(m).addr()
}

/// Something to draw: vertices with the instances they are drawn for.
#[derive(Debug, Clone, PartialEq)]
struct Draw {
    /// None: the scene's own meshes.
    model: Option<usize>,
    vertices: std::ops::Range<u32>,
    instances: std::ops::Range<u32>,
    /// The scene's mesh whose material this is drawn in.
    material: Option<usize>,
}

/// A scene in the order it is drawn.
#[derive(Debug, Default, PartialEq)]
struct Batches {
    opaque: Vec<Draw>,
    /// With the centre, for sorting by the distance to the eye.
    transparent: Vec<(Vec3, Draw)>,
}

/// The scene's own vertices, its instances, and what is drawn from them. Instance 0 is the
/// one of the scene's own meshes, whose vertices have the colours.
fn batches(scene: &Scene) -> (Vec<u8>, Vec<u8>, Batches) {
    let (mut vertices, mut instances) = (Vec::new(), Vec::new());
    let mut out = Batches::default();
    put_instance(&mut instances, &Rigid::IDENTITY, [1.0; 4], true, 0.0);
    let centre = |b: Option<(Vec3, Vec3)>| b.map(|(lo, hi)| (lo + hi) * 0.5);
    let transparent = |m: &Mesh| m.color[3] < 1.0 || m.vertex_colors.iter().any(|c| c[3] < 1.0);
    let end = |v: &[u8]| (v.len() as u64 / VERTEX_SIZE) as u32;
    let plain = |m: &&Mesh| !transparent(m) && m.surface.is_none();
    for m in scene.meshes.iter().filter(plain) {
        mesh_vertices(m, &mut vertices);
    }
    if !vertices.is_empty() {
        out.opaque.push(Draw {
            model: None,
            vertices: 0..end(&vertices),
            instances: 0..1,
            material: None,
        });
    }
    for (k, m) in scene.meshes.iter().enumerate().filter(|(_, m)| !plain(m)) {
        let from = end(&vertices);
        mesh_vertices(m, &mut vertices);
        let Some(c) = centre(m.bounds()) else {
            continue;
        };
        let draw = Draw {
            model: None,
            vertices: from..end(&vertices),
            instances: 0..1,
            material: m.surface.is_some().then_some(k),
        };
        if transparent(m) {
            out.transparent.push((c, draw));
        } else {
            out.opaque.push(draw);
        }
    }
    // The placements of one model lie together, so one call draws them all.
    let mut order: Vec<&Placed> = scene.models.iter().collect();
    order.sort_by_key(|p| (p.transparent(), key(&p.model)));
    for (n, p) in (1u32..).zip(order) {
        put_instance(
            &mut instances,
            &p.at,
            p.color,
            p.own_colors,
            extent(p.bounds()),
        );
        let model = Some(key(&p.model));
        let draw = Draw {
            model,
            vertices: 0..p.model.corners.len() as u32,
            instances: n..n + 1,
            material: None,
        };
        if p.transparent() {
            out.transparent
                .extend(centre(p.bounds()).map(|c| (c, draw)));
        } else if let Some(last) = out.opaque.last_mut().filter(|d| d.model == model) {
            last.instances.end = n + 1;
        } else {
            out.opaque.push(draw);
        }
    }
    (vertices, instances, out)
}

/// A viewport's offscreen target and buffers.
struct Target {
    size: [u32; 2],
    samples: u32,
    color: wgpu::TextureView,
    msaa: Option<wgpu::TextureView>,
    depth: wgpu::TextureView,
    blit: wgpu::BindGroup,
    uniform: wgpu::Buffer,
    uniform_bind: wgpu::BindGroup,
    /// The scene's own meshes.
    vertex: Option<Vertices>,
    instance: Option<Vertices>,
    batches: Batches,
    /// The materials of the scene's meshes, by the mesh.
    materials: HashMap<usize, wgpu::BindGroup>,
    scene_revision: Option<u64>,
}

/// The pipelines of one sample count.
struct Pipelines {
    background: wgpu::RenderPipeline,
    opaque: wgpu::RenderPipeline,
    /// The sides facing away, then the ones facing the eye: a transparent part's own order.
    transparent: [wgpu::RenderPipeline; 2],
    edges: wgpu::RenderPipeline,
    /// The same for bodies in a material.
    opaque_material: wgpu::RenderPipeline,
    transparent_material: [wgpu::RenderPipeline; 2],
}

/// The pipelines and targets, kept in egui-wgpu's callback resources.
pub struct Renderer3d {
    format: wgpu::TextureFormat,
    /// Sample counts the device renders both the colour and the depth format at.
    supported: Vec<u32>,
    scene_module: wgpu::ShaderModule,
    uniform_layout: wgpu::BindGroupLayout,
    scene_layout: wgpu::PipelineLayout,
    material_layout: wgpu::BindGroupLayout,
    material_pipeline_layout: wgpu::PipelineLayout,
    /// Per sample count.
    pipelines: HashMap<u32, Pipelines>,
    blit_layout: wgpu::BindGroupLayout,
    blit_pipeline: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    /// For the images of materials: repeated, and even from afar.
    image_sampler: wgpu::Sampler,
    white: wgpu::TextureView,
    /// The images of materials, by address as the models.
    images: HashMap<usize, Texture>,
    targets: HashMap<egui::Id, Target>,
    models: Models,
}

/// Whether an adapter of kind `kind` at `backend` is what driver setting `driver` asks for.
fn is_driver(driver: &str, backend: wgpu::Backend, kind: wgpu::DeviceType) -> bool {
    match driver {
        "software" => kind == wgpu::DeviceType::Cpu,
        "vulkan" => backend == wgpu::Backend::Vulkan,
        "direct3d" => backend == wgpu::Backend::Dx12,
        "metal" => backend == wgpu::Backend::Metal,
        "opengl" => backend == wgpu::Backend::Gl,
        _ => false,
    }
}

/// How the window is drawn with driver setting `driver` (HDOC-064); none: as eframe decides.
/// A driver that is missing or cannot draw to the window must not keep the program from
/// starting, so then the fastest adapter that can is taken.
pub fn driver(driver: &str) -> Option<egui_wgpu::WgpuConfiguration> {
    if driver == "automatic" {
        return None;
    }
    let wanted = driver.to_string();
    let mut setup = egui_wgpu::WgpuSetupCreateNew::without_display_handle();
    setup.native_adapter_selector = Some(Arc::new(move |adapters, surface| {
        let fits = |a: &&wgpu::Adapter| surface.is_none_or(|s| a.is_surface_supported(s));
        let speed = |a: &wgpu::Adapter| match a.get_info().device_type {
            wgpu::DeviceType::DiscreteGpu => 0,
            wgpu::DeviceType::IntegratedGpu => 1,
            wgpu::DeviceType::VirtualGpu => 2,
            wgpu::DeviceType::Other => 3,
            wgpu::DeviceType::Cpu => 4,
        };
        let asked = |a: &wgpu::Adapter| {
            let i = a.get_info();
            is_driver(&wanted, i.backend, i.device_type)
        };
        adapters
            .iter()
            .filter(fits)
            .min_by_key(|a| (!asked(a), speed(a)))
            .cloned()
            .ok_or_else(|| "No graphics driver can draw to the window".to_string())
    }));
    Some(egui_wgpu::WgpuConfiguration {
        wgpu_setup: setup.into(),
        ..Default::default()
    })
}

/// Installs the renderer into eframe's wgpu state (once, at start-up).
pub fn install(rs: &egui_wgpu::RenderState) {
    let r = Renderer3d::new(&rs.device, &rs.queue, &rs.adapter, rs.target_format);
    rs.renderer.write().callback_resources.insert(r);
}

impl Renderer3d {
    fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        adapter: &wgpu::Adapter,
        format: wgpu::TextureFormat,
    ) -> Self {
        // UI-051: 1 and 4 samples every device renders; 2 and 8 only where the adapter says.
        let specific = device
            .features()
            .contains(wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES);
        let color = adapter.get_texture_format_features(format).flags;
        let depth = adapter.get_texture_format_features(DEPTH_FORMAT).flags;
        let supported = [1u32, 2, 4, 8]
            .into_iter()
            .filter(|n| {
                matches!(n, 1 | 4)
                    || (specific
                        && color.sample_count_supported(*n)
                        && depth.sample_count_supported(*n))
            })
            .collect();
        let scene_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("view3d_scene"),
            source: wgpu::ShaderSource::Wgsl(SCENE_SHADER.into()),
        });
        let uniform_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("view3d_uniforms"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(UNIFORM_SIZE),
                },
                count: None,
            }],
        });
        let scene_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("view3d_scene"),
            bind_group_layouts: &[Some(&uniform_layout)],
            immediate_size: 0,
        });
        let image = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let sampling = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        };
        let material_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("view3d_material"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(MATERIAL_SIZE),
                    },
                    count: None,
                },
                image(1),
                image(2),
                sampling(3),
            ],
        });
        let material_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("view3d_material"),
                bind_group_layouts: &[Some(&uniform_layout), Some(&material_layout)],
                immediate_size: 0,
            });
        let blit_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("view3d_blit"),
            source: wgpu::ShaderSource::Wgsl(BLIT_SHADER.into()),
        });
        let blit_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("view3d_blit"),
            entries: &[image(0), sampling(1)],
        });
        let blit_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("view3d_blit"),
            bind_group_layouts: &[Some(&blit_layout)],
            immediate_size: 0,
        });
        let blit_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("view3d_blit"),
            layout: Some(&blit_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &blit_module,
                entry_point: Some("vs"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &blit_module,
                entry_point: Some("fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("view3d_blit"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let image_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("view3d_image"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let white = upload(
            device,
            queue,
            &Image {
                width: 1,
                height: 1,
                pixels: vec![[255; 4]],
            },
        );
        Renderer3d {
            format,
            supported,
            scene_module,
            uniform_layout,
            scene_layout,
            material_layout,
            material_pipeline_layout,
            pipelines: HashMap::new(),
            blit_layout,
            blit_pipeline,
            sampler,
            image_sampler,
            white,
            images: HashMap::new(),
            targets: HashMap::new(),
            models: Models::new(),
        }
    }

    /// The sample count the device renders nearest below `wanted` (UI-051).
    fn samples(&self, wanted: u32) -> u32 {
        self.supported
            .iter()
            .copied()
            .filter(|n| *n <= wanted.max(1))
            .max()
            .unwrap_or(1)
    }

    fn pipelines(&mut self, device: &wgpu::Device, samples: u32) {
        if self.pipelines.contains_key(&samples) {
            return;
        }
        struct Kind<'a> {
            vertex: &'a str,
            /// The fragment stage, and whether it draws a material.
            fragment: (&'a str, bool),
            buffers: &'a [Option<wgpu::VertexBufferLayout<'a>>],
            lines: bool,
            cull: Option<wgpu::Face>,
            depth_write: bool,
            depth_compare: wgpu::CompareFunction,
        }
        let make = |k: Kind| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(k.vertex),
                layout: Some(if k.fragment.1 {
                    &self.material_pipeline_layout
                } else {
                    &self.scene_layout
                }),
                vertex: wgpu::VertexState {
                    module: &self.scene_module,
                    entry_point: Some(k.vertex),
                    buffers: k.buffers,
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                },
                primitive: wgpu::PrimitiveState {
                    topology: if k.lines {
                        wgpu::PrimitiveTopology::LineList
                    } else {
                        wgpu::PrimitiveTopology::TriangleList
                    },
                    cull_mode: k.cull,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(k.depth_write),
                    depth_compare: Some(k.depth_compare),
                    stencil: wgpu::StencilState::default(),
                    // Faces step back a little, so the edges on them are seen whole.
                    bias: if k.lines {
                        wgpu::DepthBiasState::default()
                    } else {
                        wgpu::DepthBiasState {
                            constant: 2,
                            slope_scale: 1.5,
                            clamp: 0.0,
                        }
                    },
                }),
                multisample: wgpu::MultisampleState {
                    count: samples,
                    mask: !0,
                    alpha_to_coverage_enabled: false,
                },
                fragment: Some(wgpu::FragmentState {
                    module: &self.scene_module,
                    entry_point: Some(k.fragment.0),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: self.format,
                        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let instance = wgpu::VertexBufferLayout {
            array_stride: INSTANCE_SIZE,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4, 8 => Float32, 10 => Float32],
        };
        let mesh = [
            Some(wgpu::VertexBufferLayout {
                array_stride: VERTEX_SIZE,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x4, 9 => Float32],
            }),
            Some(instance.clone()),
        ];
        let edge = [
            Some(wgpu::VertexBufferLayout {
                array_stride: EDGE_SIZE,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x3, 3 => Float32],
            }),
            Some(instance),
        ];
        let faces = |material: bool, cull, depth_write| {
            make(Kind {
                vertex: if material { "vs_surface" } else { "vs_mesh" },
                fragment: (if material { "fs_surface" } else { "fs_mesh" }, material),
                buffers: &mesh,
                lines: false,
                cull,
                depth_write,
                depth_compare: wgpu::CompareFunction::Less,
            })
        };
        let sides = [wgpu::Face::Front, wgpu::Face::Back];
        let pipelines = Pipelines {
            background: make(Kind {
                vertex: "vs_background",
                fragment: ("fs", false),
                buffers: &[],
                lines: false,
                cull: None,
                depth_write: false,
                depth_compare: wgpu::CompareFunction::Always,
            }),
            opaque: faces(false, None, true),
            transparent: sides.map(|f| faces(false, Some(f), false)),
            opaque_material: faces(true, None, true),
            transparent_material: sides.map(|f| faces(true, Some(f), false)),
            edges: make(Kind {
                vertex: "vs_edge",
                fragment: ("fs", false),
                buffers: &edge,
                lines: true,
                cull: None,
                depth_write: false,
                depth_compare: wgpu::CompareFunction::LessEqual,
            }),
        };
        self.pipelines.insert(samples, pipelines);
    }

    /// Brings the part models of `scene` to the graphics card and drops the ones no scene
    /// holds any more.
    fn load_models(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, scene: &Scene) {
        self.models.retain(|_, m| m.model.strong_count() > 0);
        for p in &scene.models {
            self.models
                .entry(key(&p.model))
                .or_insert_with(|| ModelBuffers {
                    model: Arc::downgrade(&p.model),
                    triangles: Vertices::new(device, queue, &model_vertices(&p.model), VERTEX_SIZE),
                    edges: Vertices::new(device, queue, &edge_vertices(&p.model), EDGE_SIZE),
                });
        }
    }

    /// The materials of `scene`'s meshes for drawing, their images brought to the graphics card
    /// and the ones no scene holds any more dropped.
    fn load_materials(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &Scene,
    ) -> HashMap<usize, wgpu::BindGroup> {
        self.images.retain(|_, t| t.image.strong_count() > 0);
        let address = |i: &Arc<Image>| Arc::as_ptr(i).addr();
        let mut out = HashMap::new();
        for (k, m) in scene.meshes.iter().enumerate() {
            let Some(s) = &m.surface else { continue };
            let relief = s.relief.as_ref().map(|r| match r {
                Relief::Normal(i) | Relief::Reflection(i) => i,
            });
            for i in s.image.iter().chain(relief) {
                self.images.entry(address(i)).or_insert_with(|| Texture {
                    image: Arc::downgrade(i),
                    view: upload(device, queue, i),
                });
            }
            let view = |i: Option<&Arc<Image>>| {
                let t = i.and_then(|i| self.images.get(&address(i)));
                wgpu::BindingResource::TextureView(t.map_or(&self.white, |t| &t.view))
            };
            let uniform = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("view3d_material"),
                size: MATERIAL_SIZE,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            queue.write_buffer(&uniform, 0, &material_bytes(s, m.color[3]));
            let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("view3d_material"),
                layout: &self.material_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: uniform.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: view(s.image.as_ref()),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: view(relief),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::Sampler(&self.image_sampler),
                    },
                ],
            });
            out.insert(k, bind);
        }
        out
    }

    /// The target of `f`, made anew when its size or sample count changed.
    fn target(&mut self, device: &wgpu::Device, f: &Frame3d, samples: u32) -> &mut Target {
        let fits = self
            .targets
            .get(&f.key)
            .is_some_and(|t| t.size == f.size_px && t.samples == samples);
        if !fits {
            let t = self.new_target(device, f.size_px, samples);
            self.targets.insert(f.key, t);
        }
        self.targets.get_mut(&f.key).expect("just made")
    }

    fn new_target(&self, device: &wgpu::Device, size: [u32; 2], samples: u32) -> Target {
        let extent = wgpu::Extent3d {
            width: size[0].max(1),
            height: size[1].max(1),
            depth_or_array_layers: 1,
        };
        let texture = |label, format, count, usage| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: extent,
                    mip_level_count: 1,
                    sample_count: count,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage,
                    view_formats: &[],
                })
                .create_view(&wgpu::TextureViewDescriptor::default())
        };
        let color = texture(
            "view3d_color",
            self.format,
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let msaa = (samples > 1).then(|| {
            texture(
                "view3d_msaa",
                self.format,
                samples,
                wgpu::TextureUsages::RENDER_ATTACHMENT,
            )
        });
        let depth = texture(
            "view3d_depth",
            DEPTH_FORMAT,
            samples,
            wgpu::TextureUsages::RENDER_ATTACHMENT,
        );
        let blit = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("view3d_blit"),
            layout: &self.blit_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&color),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("view3d_uniforms"),
            size: UNIFORM_SIZE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let uniform_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("view3d_uniforms"),
            layout: &self.uniform_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        Target {
            size,
            samples,
            color,
            msaa,
            depth,
            blit,
            uniform,
            uniform_bind,
            vertex: None,
            instance: None,
            batches: Batches::default(),
            materials: HashMap::new(),
            scene_revision: None,
        }
    }
}

impl egui_wgpu::CallbackTrait for Frame3d {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen: &egui_wgpu::ScreenDescriptor,
        encoder: &mut wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let Some(r) = resources.get_mut::<Renderer3d>() else {
            return Vec::new();
        };
        let samples = r.samples(self.quality.samples);
        r.pipelines(device, samples);
        let stale = r.target(device, self, samples).scene_revision != Some(self.scene.revision);
        let materials = if stale {
            r.load_models(device, queue, &self.scene);
            r.load_materials(device, queue, &self.scene)
        } else {
            HashMap::new()
        };
        let t = r.target(device, self, samples);
        if stale {
            let (vertices, instances, batches) = batches(&self.scene);
            t.vertex = Vertices::new(device, queue, &vertices, VERTEX_SIZE);
            t.instance = Vertices::new(device, queue, &instances, INSTANCE_SIZE);
            t.batches = batches;
            t.materials = materials;
            t.scene_revision = Some(self.scene.revision);
        }
        queue.write_buffer(&t.uniform, 0, &self.uniforms());
        // The rest only reads.
        let r: &Renderer3d = r;
        let (Some(p), Some(t)) = (r.pipelines.get(&samples), r.targets.get(&self.key)) else {
            return Vec::new();
        };
        let (view, resolve) = match &t.msaa {
            Some(m) => (m, Some(&t.color)),
            None => (&t.color, None),
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("view3d"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                resolve_target: resolve,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
                depth_slice: None,
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &t.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_bind_group(0, &t.uniform_bind, &[]);
        pass.set_pipeline(&p.background);
        pass.draw(0..3, 0..1);
        let Some(instance) = &t.instance else {
            return Vec::new();
        };
        pass.set_vertex_buffer(1, instance.buffer.slice(..));
        // `plain` or `material` by what `d` is drawn in.
        let faces = |pass: &mut wgpu::RenderPass, d: &Draw, plain, material| {
            match d.material.and_then(|m| t.materials.get(&m)) {
                Some(m) => {
                    pass.set_pipeline(material);
                    pass.set_bind_group(1, m, &[]);
                }
                None => pass.set_pipeline(plain),
            }
            let v = match d.model {
                Some(m) => r.models.get(&m).and_then(|m| m.triangles.as_ref()),
                None => t.vertex.as_ref(),
            };
            if let Some(v) = v {
                pass.set_vertex_buffer(0, v.buffer.slice(..));
                pass.draw(d.vertices.clone(), d.instances.clone());
            }
        };
        let edges = |pass: &mut wgpu::RenderPass, d: &Draw| {
            let m = d.model.and_then(|m| r.models.get(&m));
            if let Some(v) = m.and_then(|m| m.edges.as_ref()) {
                pass.set_vertex_buffer(0, v.buffer.slice(..));
                pass.draw(0..v.count, d.instances.clone());
            }
        };
        for d in &t.batches.opaque {
            faces(&mut pass, d, &p.opaque, &p.opaque_material);
        }
        pass.set_pipeline(&p.edges);
        for d in &t.batches.opaque {
            edges(&mut pass, d);
        }
        // The farthest first, as each covers what is behind it in part.
        let (_, _, forward) = self.camera.basis();
        let mut order: Vec<&(Vec3, Draw)> = t.batches.transparent.iter().collect();
        order.sort_by(|a, b| b.0.dot(forward).total_cmp(&a.0.dot(forward)));
        for (_, d) in order {
            for (plain, material) in p.transparent.iter().zip(&p.transparent_material) {
                faces(&mut pass, d, plain, material);
            }
            pass.set_pipeline(&p.edges);
            edges(&mut pass, d);
        }
        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &egui_wgpu::CallbackResources,
    ) {
        let Some(r) = resources.get::<Renderer3d>() else {
            return;
        };
        let Some(t) = r.targets.get(&self.key) else {
            return;
        };
        pass.set_pipeline(&r.blit_pipeline);
        pass.set_bind_group(0, &t.blit, &[]);
        pass.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui_wgpu::CallbackTrait;
    use seized_geom::view3d::v3;

    #[test]
    fn a_box_makes_36_vertices_and_the_uniforms_their_block() {
        let cube = Mesh::cuboid(v3(0.0, 0.0, 0.0), v3(1.0, 1.0, 1.0), [0.5, 0.5, 0.5, 1.0]);
        let scene = Scene::new(vec![cube], Vec::new(), 1);
        assert_eq!(batches(&scene).0.len() as u64, 36 * VERTEX_SIZE);
        let f = Frame3d {
            key: egui::Id::unique("t"),
            size_px: [100, 100],
            quality: Default::default(),
            camera: Camera::default(),
            depth: 100.0,
            background: [[1.0; 4], [0.0, 0.0, 0.0, 1.0]],
            scene: Arc::new(scene),
        };
        assert_eq!(f.uniforms().len() as u64, UNIFORM_SIZE);
    }

    #[test]
    fn opaque_models_are_drawn_together_and_transparent_ones_apart() {
        let model = |size: f64| {
            let m = seized_geom::model3d::Model::cuboid(v3(0.0, 0.0, 0.0), v3(size, size, size));
            Arc::new(Drawn::new(&m))
        };
        let (a, b) = (model(1.0), model(2.0));
        let put = |m: &Arc<Drawn>, x: f64, alpha: f32| Placed {
            model: m.clone(),
            at: Rigid {
                translation: v3(x, 0.0, 0.0),
                ..Rigid::IDENTITY
            },
            color: [0.5, 0.5, 0.5, alpha],
            own_colors: true,
        };
        let glass = Mesh::cuboid(v3(0.0, 0.0, 0.0), v3(1.0, 1.0, 1.0), [1.0, 1.0, 1.0, 0.5]);
        let scene = Scene::new(
            vec![glass],
            vec![put(&a, 0.0, 1.0), put(&b, 9.0, 0.5), put(&a, 5.0, 1.0)],
            1,
        );
        let (vertices, instances, got) = batches(&scene);
        assert_eq!(vertices.len() as u64, 36 * VERTEX_SIZE);
        assert_eq!(instances.len() as u64, 4 * INSTANCE_SIZE);
        assert_eq!(
            got.opaque,
            [Draw {
                model: Some(key(&a)),
                vertices: 0..36,
                instances: 1..3,
                material: None,
            }]
        );
        let centres: Vec<f64> = got.transparent.iter().map(|(c, _)| c.x).collect();
        assert_eq!(centres, [0.5, 10.0]);
        assert_eq!(scene.bounds.unwrap().1, v3(11.0, 2.0, 2.0));
    }

    /// The model of a small device, about 2,600 triangles: a body with 24 round terminals.
    fn device() -> seized_geom::model3d::Model {
        use seized_geom::model3d::{FaceGroup, FaceKind, Model};
        let mut m = Model::default();
        let mut add = |mesh: Mesh, edges: Vec<Vec<seized_geom::view3d::Vec3>>| {
            m.append(&Model {
                faces: vec![FaceGroup {
                    first: 0,
                    count: mesh.triangles.len() as u32,
                    kind: FaceKind::Other,
                    color: None,
                }],
                positions: mesh.positions,
                triangles: mesh.triangles,
                edges,
            });
        };
        add(
            Mesh::cuboid(v3(0.0, 0.0, 0.0), v3(45.0, 80.0, 90.0), [1.0; 4]),
            Vec::new(),
        );
        for k in 0..24 {
            let (x, z) = (4.0 + 7.0 * f64::from(k % 6), 10.0 + 20.0 * f64::from(k / 6));
            let ring = |y: f64| {
                (0..=24)
                    .map(|a| {
                        let a = f64::from(a) * std::f64::consts::TAU / 24.0;
                        v3(x + 2.5 * a.cos(), y, z + 2.5 * a.sin())
                    })
                    .collect()
            };
            add(
                Mesh::tube(&[v3(x, 80.0, z), v3(x, 84.0, z)], 2.5, 24, [1.0; 4]),
                vec![ring(80.0), ring(84.0)],
            );
        }
        m
    }

    /// A device to draw with outside the application.
    struct Gpu {
        name: String,
        device: wgpu::Device,
        queue: wgpu::Queue,
        resources: egui_wgpu::CallbackResources,
    }

    impl Gpu {
        fn new() -> Gpu {
            let instance = wgpu::Instance::default();
            let adapter =
                pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
            let (device, queue) =
                pollster::block_on(adapter.request_device(&Default::default())).unwrap();
            let mut resources = egui_wgpu::CallbackResources::default();
            let format = wgpu::TextureFormat::Rgba8Unorm;
            resources.insert(Renderer3d::new(&device, &queue, &adapter, format));
            Gpu {
                name: adapter.get_info().name,
                device,
                queue,
                resources,
            }
        }

        fn prepare(&mut self, f: &Frame3d, encoder: &mut wgpu::CommandEncoder) {
            let screen = egui_wgpu::ScreenDescriptor {
                size_in_pixels: f.size_px,
                pixels_per_point: 1.0,
            };
            f.prepare(
                &self.device,
                &self.queue,
                &screen,
                encoder,
                &mut self.resources,
            );
        }

        fn finish(&self, encoder: wgpu::CommandEncoder) {
            self.queue.submit([encoder.finish()]);
            self.wait();
        }

        fn wait(&self) {
            self.device
                .poll(wgpu::PollType::wait_indefinitely())
                .unwrap();
        }

        /// The picture `f` puts on the screen; its width a multiple of 64, as copying needs.
        fn picture(&mut self, f: &Frame3d) -> image::RgbaImage {
            let [width, height] = f.size_px;
            let size = wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            };
            let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: u64::from(width * height * 4),
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            let mut encoder = self.device.create_command_encoder(&Default::default());
            self.prepare(f, &mut encoder);
            {
                let mut pass = encoder
                    .begin_render_pass(&wgpu::RenderPassDescriptor {
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &view,
                            resolve_target: None,
                            ops: wgpu::Operations::default(),
                            depth_slice: None,
                        })],
                        ..Default::default()
                    })
                    .forget_lifetime();
                let rect = egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width as f32, height as f32),
                );
                let info = egui::PaintCallbackInfo {
                    viewport: rect,
                    clip_rect: rect,
                    pixels_per_point: 1.0,
                    screen_size_px: f.size_px,
                };
                f.paint(info, &mut pass, &self.resources);
            }
            encoder.copy_texture_to_buffer(
                texture.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &buffer,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(width * 4),
                        rows_per_image: None,
                    },
                },
                size,
            );
            self.queue.submit([encoder.finish()]);
            buffer.map_async(wgpu::MapMode::Read, .., |r| r.unwrap());
            self.wait();
            let bytes = buffer.get_mapped_range(..).unwrap().to_vec();
            image::RgbaImage::from_raw(width, height, bytes).unwrap()
        }
    }

    /// The card's picture against the one the image export makes without it: a device with
    /// round terminals behind a glass cube, whose far side and content show through.
    #[test]
    #[ignore = "needs a Vulkan device (mesa's llvmpipe does)"]
    fn the_card_draws_what_the_image_export_draws() {
        let put = |m: &seized_geom::model3d::Model, at: Vec3, color: [f32; 4]| Placed {
            model: Arc::new(Drawn::new(m)),
            at: Rigid {
                translation: at,
                ..Rigid::IDENTITY
            },
            color,
            own_colors: true,
        };
        let glass = seized_geom::model3d::Model::cuboid(v3(0.0, 0.0, 0.0), v3(60.0, 50.0, 60.0));
        let mut view = crate::viewport3d::Viewport3d::default();
        view.set_items(
            Vec::new(),
            Vec::new(),
            vec![
                put(&glass, v3(20.0, 60.0, 0.0), [1.0, 0.2, 0.2, 0.4]),
                put(&device(), v3(0.0, 0.0, 0.0), [0.75, 0.76, 0.8, 1.0]),
                put(&glass, v3(-50.0, 90.0, 0.0), [0.2, 0.2, 1.0, 0.4]),
            ],
        );
        view.camera.view = seized_geom::view3d::Viewpoint::NorthEast.view();
        view.camera.target = v3(20.0, 60.0, 40.0);
        view.camera.scale = 0.4;
        let size = [640, 480];
        let f = view.frame(
            egui::Id::unique("p"),
            size,
            seized_core::view3d_settings::Quality::default(),
            [[0.9, 0.9, 0.9, 1.0], [0.6, 0.6, 0.6, 1.0]],
        );
        let card = Gpu::new().picture(&f);
        let export = seized_io::raster3d::render(
            &view.scene.meshes,
            &view.scene.models,
            &view.camera,
            (size[0], size[1]),
            f.background,
        );
        if let Some(dir) = std::env::var_os("SEIZED_PICTURES") {
            let dir = std::path::Path::new(&dir);
            card.save(dir.join("card.png")).unwrap();
            export.save(dir.join("export.png")).unwrap();
        }
        // Only the card smooths the edges, so they are alike on the whole, not pixel by pixel.
        let far = card
            .pixels()
            .zip(export.pixels())
            .filter(|(a, b)| (0..3).any(|k| a[k].abs_diff(b[k]) > 50))
            .count();
        assert!(far * 50 < card.pixels().len(), "{far} pixels differ");
    }

    /// HDOC-064: every shading model, culling and dotted transparency on the card.
    #[test]
    #[ignore = "needs a Vulkan device (mesa's llvmpipe does)"]
    fn the_quality_settings_change_the_picture() {
        use seized_core::view3d_settings::Quality;
        let mut view = crate::viewport3d::Viewport3d::default();
        let own = Mesh::cuboid(
            v3(60.0, 90.0, 0.0),
            v3(64.0, 94.0, 4.0),
            [0.1, 0.8, 0.1, 1.0],
        );
        let glass = Mesh::cuboid(
            v3(-10.0, 100.0, 0.0),
            v3(20.0, 110.0, 60.0),
            [0.8, 0.2, 0.2, 0.5],
        );
        let device = Placed {
            model: Arc::new(Drawn::new(&device())),
            at: Rigid::IDENTITY,
            color: [0.4, 0.5, 0.8, 1.0],
            own_colors: true,
        };
        view.set_items(Vec::new(), vec![own, glass], vec![device]);
        view.camera.view = seized_geom::view3d::Viewpoint::NorthEast.view();
        view.camera.target = v3(20.0, 40.0, 45.0);
        view.camera.scale = 0.5;
        let mut gpu = Gpu::new();
        let mut picture = |name: &str, q: Quality| {
            let f = view.frame(
                egui::Id::unique(name),
                [448, 320],
                q,
                [[0.9, 0.9, 0.9, 1.0]; 2],
            );
            let p = gpu.picture(&f);
            if let Some(dir) = std::env::var_os("SEIZED_PICTURES") {
                let file = format!("quality_{name}.png");
                p.save(std::path::Path::new(&dir).join(file)).unwrap();
            }
            p
        };
        let differ = |a: &image::RgbaImage, b: &image::RgbaImage| {
            let far = |(a, b): &(&image::Rgba<u8>, &image::Rgba<u8>)| {
                (0..3).any(|k| a[k].abs_diff(b[k]) > 12)
            };
            a.pixels().zip(b.pixels()).filter(far).count()
        };
        let usual = picture("gouraud", Quality::default());
        let with = |change: &dyn Fn(&mut Quality)| {
            let mut q = Quality::default();
            change(&mut q);
            q
        };
        for (name, q) in [
            ("flat", with(&|q| q.shading = 0)),
            ("phong", with(&|q| q.shading = 2)),
            ("gooch", with(&|q| q.shading = 3)),
            ("culled", with(&|q| q.culling = 20.0)),
            ("dotted", with(&|q| q.alternate_transparency = true)),
        ] {
            let n = differ(&usual, &picture(name, q));
            assert!(n > 5, "{name}: {n} pixels");
        }
        // Closed bodies look the same without the faces behind.
        let q = with(&|q| q.cull_backfaces = true);
        assert!(differ(&usual, &picture("front", q)) < 6000);
    }

    /// Bodies in materials, on the card and in the image export: images, a bumpy one, a
    /// mirroring one, a transparent one, a turned one.
    #[test]
    #[ignore = "needs a Vulkan device (mesa's llvmpipe does)"]
    fn the_card_draws_materials_as_the_image_export_does() {
        use seized_geom::primitives::{Placement, Primitive};
        let image = |f: &dyn Fn(u32, u32) -> [u8; 4]| {
            Arc::new(Image {
                width: 64,
                height: 64,
                pixels: (0..64 * 64).map(|k| f(k % 64, k / 64)).collect(),
            })
        };
        // An arrow-like pattern that is no mirror image of itself.
        let marks = image(&|x, y| {
            if y < 32 && x < 32 {
                [220, 40, 40, 255]
            } else if y < 32 {
                [240, 220, 60, 255]
            } else {
                [60, 90, 200, 255]
            }
        });
        let bumps = image(&|x, _| {
            if x % 32 < 16 {
                [200, 128, 220, 255]
            } else {
                [56, 128, 220, 255]
            }
        });
        let sky = image(&|_, y| {
            if y < 32 {
                [120, 180, 250, 255]
            } else {
                [90, 70, 40, 255]
            }
        });
        let surface = |image: Option<&Arc<Image>>, relief: Option<Relief>| Surface {
            diffuse: [0.8, 0.8, 0.8],
            ambient: [0.1; 3],
            emissive: [0.0; 3],
            specular: [0.4; 3],
            exponent: 30.0,
            image: image.cloned(),
            relief,
            frame: Placement::default(),
        };
        let ball = Primitive::Sphere { r: 45.0 }.mesh([1.0; 4]);
        let cube = Mesh::cuboid(v3(-40.0, -40.0, -40.0), v3(40.0, 40.0, 40.0), [1.0; 4]);
        let about_z = |degrees: f64| {
            let (y, x) = degrees.to_radians().sin_cos();
            let z = v3(0.0, 0.0, 1.0);
            seized_geom::model3d::Quat::from_axes(v3(x, y, 0.0), v3(-y, x, 0.0), z)
        };
        let put = |m: &Mesh, x: f64, turn: f64, alpha: f32, s: Surface| {
            let mut m = m.clone();
            m.surface = Some(s);
            m.color[3] = alpha;
            Placement {
                t: v3(x, -x, 0.0),
                q: about_z(turn),
                scale: 1.0,
            }
            .mesh(&m)
        };
        let mut view = crate::viewport3d::Viewport3d::default();
        view.set_items(
            Vec::new(),
            vec![
                put(&cube, -150.0, 0.0, 1.0, surface(Some(&marks), None)),
                put(&cube, -75.0, 30.0, 1.0, surface(Some(&marks), None)),
                put(
                    &ball,
                    0.0,
                    0.0,
                    1.0,
                    surface(None, Some(Relief::Normal(bumps))),
                ),
                put(
                    &ball,
                    75.0,
                    0.0,
                    1.0,
                    surface(None, Some(Relief::Reflection(sky))),
                ),
                put(&cube, 150.0, 0.0, 0.5, surface(Some(&marks), None)),
            ],
            Vec::new(),
        );
        view.camera.view = seized_geom::view3d::Viewpoint::SouthWest.view();
        view.camera.target = v3(0.0, 0.0, 0.0);
        view.camera.scale = 0.9;
        let size = [640, 256];
        let f = view.frame(
            egui::Id::unique("m"),
            size,
            Default::default(),
            [[0.9; 4]; 2],
        );
        let card = Gpu::new().picture(&f);
        let export = seized_io::raster3d::render(
            &view.scene.meshes,
            &[],
            &view.camera,
            (size[0], size[1]),
            f.background,
        );
        if let Some(dir) = std::env::var_os("SEIZED_PICTURES") {
            let dir = std::path::Path::new(&dir);
            card.save(dir.join("materials_card.png")).unwrap();
            export.save(dir.join("materials_export.png")).unwrap();
        }
        // Only the card smooths edges and images.
        let far = card
            .pixels()
            .zip(export.pixels())
            .filter(|(a, b)| (0..3).any(|k| a[k].abs_diff(b[k]) > 40))
            .count();
        assert!(far * 50 < card.pixels().len(), "{far} pixels differ");
    }

    /// The frame times of a cabinet of 500 items (T14.11's acceptance, ADR-0245):
    ///
    /// ```sh
    /// cargo test --release -p seized-schematic --lib frame_times -- --ignored --nocapture
    /// ```
    #[test]
    #[ignore = "a measurement; needs a Vulkan device (mesa's llvmpipe does)"]
    fn frame_times_of_500_items() {
        use std::time::Instant;
        let model = Arc::new(Drawn::new(&device()));
        let place = |k: u32| seized_geom::model3d::Rigid {
            translation: v3(
                f64::from(k % 25) * 60.0,
                f64::from(k / 25) * 100.0,
                f64::from(k % 7),
            ),
            ..seized_geom::model3d::Rigid::IDENTITY
        };
        let mut gpu = Gpu::new();
        println!("{}", gpu.name);
        let mut view = crate::viewport3d::Viewport3d::default();
        // The cabinet about fills the view.
        view.camera.target = v3(750.0, 1000.0, 0.0);
        view.camera.scale = 2.5;
        for (round, (what, alpha)) in [
            ("first", 1.0),
            ("after a selection", 1.0),
            ("transparent", 0.5),
        ]
        .into_iter()
        .enumerate()
        {
            let t = Instant::now();
            let models: Vec<Placed> = (0..500)
                .map(|k| Placed {
                    model: model.clone(),
                    at: place(k),
                    color: [if k == round as u32 { 0.4 } else { 0.7 }, 0.7, 0.7, alpha],
                    own_colors: true,
                })
                .collect();
            let triangles = 500 * model.corners.len() / 3;
            view.set_items(Vec::new(), Vec::new(), models);
            let built = t.elapsed();
            for frame in 0..3 {
                let t = Instant::now();
                let f = view.frame(
                    egui::Id::unique("t"),
                    [1280, 800],
                    Default::default(),
                    [[1.0; 4]; 2],
                );
                let mut encoder = gpu.device.create_command_encoder(&Default::default());
                gpu.prepare(&f, &mut encoder);
                let cpu = t.elapsed();
                gpu.finish(encoder);
                println!(
                    "{what}: {triangles} triangles, scene {built:.1?}, frame {frame}: \
                     prepared {cpu:.1?}, drawn {:.1?}",
                    t.elapsed()
                );
            }
        }
    }
}
