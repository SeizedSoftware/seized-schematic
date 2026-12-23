//! The 3D viewport's GPU side (T8.1, ADR-0118): the scene drawn into an offscreen target of
//! its own (depth buffer, multisampling at the workstation's sample count, resolved), then
//! blitted into egui's pass by a paint callback. Opaque triangles come first, then the edges,
//! then what is transparent from back to front (ADR-0245). Without a wgpu device (tests, the glow
//! backend) nothing is drawn and the viewport still works.

use std::collections::HashMap;
use std::sync::{Arc, Weak};

use eframe::{egui, egui_wgpu, wgpu};
use seized_geom::drawn::{Drawn, Placed, around, mesh_normals};
use seized_geom::model3d::Rigid;
use seized_geom::view3d::{Camera, Mesh, Vec3, basis};

const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Bytes of a vertex: position, normal, colour.
const VERTEX_SIZE: u64 = 10 * 4;
/// Bytes of an edge's vertex: position, length of the edge.
const EDGE_SIZE: u64 = 4 * 4;
/// Bytes of an instance: the three rows of its transform, colour, whether faces keep theirs.
const INSTANCE_SIZE: u64 = 17 * 4;
/// Bytes of the uniform block: the clip matrix, the light with the pixels per millimetre, the
/// two background colours.
const UNIFORM_SIZE: u64 = 16 * 4 + 3 * 4 * 4;

const SCENE_SHADER: &str = r#"
struct U { clip: mat4x4<f32>, light: vec4<f32>, top: vec4<f32>, bottom: vec4<f32> };
@group(0) @binding(0) var<uniform> u: U;
struct VOut { @builtin(position) pos: vec4<f32>, @location(0) color: vec4<f32> };

struct Instance {
    @location(4) x: vec4<f32>, @location(5) y: vec4<f32>, @location(6) z: vec4<f32>,
    @location(7) color: vec4<f32>, @location(8) own: f32,
};

fn place(i: Instance, p: vec4<f32>) -> vec3<f32> { return vec3<f32>(dot(i.x, p), dot(i.y, p), dot(i.z, p)); }

@vertex fn vs_mesh(@location(0) p: vec3<f32>, @location(1) n: vec3<f32>, @location(2) c: vec4<f32>, i: Instance) -> VOut {
    var o: VOut;
    o.pos = u.clip * vec4<f32>(place(i, vec4<f32>(p, 1.0)), 1.0);
    // A headlight: faces toward the eye are lit, both sides alike.
    let k = 0.3 + 0.7 * abs(dot(normalize(place(i, vec4<f32>(n, 0.0))), u.light.xyz));
    // A face without a colour of its own has a negative one.
    let own = i.own > 0.5 && c.a >= 0.0;
    let color = select(i.color, vec4<f32>(c.rgb, c.a * i.color.a), own);
    o.color = vec4<f32>(color.rgb * k, color.a);
    return o;
}

@vertex fn vs_edge(@location(0) p: vec3<f32>, @location(3) length: f32, i: Instance) -> VOut {
    var o: VOut;
    o.pos = u.clip * vec4<f32>(place(i, vec4<f32>(p, 1.0)), 1.0);
    // Edges of a few pixels would only blacken a small part, so they fade away.
    let a = smoothstep(3.0, 12.0, length * u.light.w);
    o.color = vec4<f32>(i.color.rgb * 0.25, i.color.a * a);
    // Faded out altogether: put outside the view, so nothing is rasterised.
    if a == 0.0 { o.pos = vec4<f32>(2.0, 2.0, 2.0, 1.0); }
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
    pub samples: u32,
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
        let (right, up, forward) = basis(self.camera.view);
        // The headlight comes from above and to the right of the eye, so faces at equal
        // angles to the view still differ in shade.
        let light = (-forward + right * 0.5 + up * 0.25).normalized();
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
            for v in c {
                out.extend_from_slice(&v.to_ne_bytes());
            }
        }
        out
    }
}

fn put(out: &mut Vec<u8>, values: impl IntoIterator<Item = f32>) {
    for v in values {
        out.extend_from_slice(&v.to_ne_bytes());
    }
}

fn put_vertex(out: &mut Vec<u8>, p: Vec3, n: Vec3, color: [f32; 4]) {
    put(out, [p.x, p.y, p.z, n.x, n.y, n.z].map(|v| v as f32));
    put(out, color);
}

/// The vertices of a scene's own mesh, each with its colour.
fn mesh_vertices(m: &Mesh, out: &mut Vec<u8>) {
    for (t, normals) in m.triangles.iter().zip(mesh_normals(m)) {
        for (i, n) in t.iter().zip(normals) {
            // ADR-0164: a baked texture's colour per vertex.
            let c = m.vertex_colors.get(*i as usize).unwrap_or(&m.color);
            put_vertex(out, m.positions[*i as usize], n, *c);
        }
    }
}

/// A part model's vertices; a face without a colour of its own has a negative one.
fn model_vertices(m: &Drawn) -> Vec<u8> {
    let mut out = Vec::with_capacity(m.corners.len() * VERTEX_SIZE as usize);
    for c in &m.corners {
        put_vertex(&mut out, c.position, c.normal, c.color.unwrap_or([-1.0; 4]));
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

fn put_instance(out: &mut Vec<u8>, at: &Rigid, color: [f32; 4], own_colors: bool) {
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
    put(out, [f32::from(u8::from(own_colors))]);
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
    put_instance(&mut instances, &Rigid::IDENTITY, [1.0; 4], true);
    let centre = |b: Option<(Vec3, Vec3)>| b.map(|(lo, hi)| (lo + hi) * 0.5);
    let transparent = |m: &Mesh| m.color[3] < 1.0 || m.vertex_colors.iter().any(|c| c[3] < 1.0);
    let end = |v: &[u8]| (v.len() as u64 / VERTEX_SIZE) as u32;
    for m in scene.meshes.iter().filter(|m| !transparent(m)) {
        mesh_vertices(m, &mut vertices);
    }
    if !vertices.is_empty() {
        out.opaque.push(Draw {
            model: None,
            vertices: 0..end(&vertices),
            instances: 0..1,
        });
    }
    for m in scene.meshes.iter().filter(|m| transparent(m)) {
        let from = end(&vertices);
        mesh_vertices(m, &mut vertices);
        if let Some(c) = centre(m.bounds()) {
            let draw = Draw {
                model: None,
                vertices: from..end(&vertices),
                instances: 0..1,
            };
            out.transparent.push((c, draw));
        }
    }
    // The placements of one model lie together, so one call draws them all.
    let mut order: Vec<&Placed> = scene.models.iter().collect();
    order.sort_by_key(|p| (p.transparent(), key(&p.model)));
    for (n, p) in (1u32..).zip(order) {
        put_instance(&mut instances, &p.at, p.color, p.own_colors);
        let model = Some(key(&p.model));
        let draw = Draw {
            model,
            vertices: 0..p.model.corners.len() as u32,
            instances: n..n + 1,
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
    scene_revision: Option<u64>,
}

/// The pipelines of one sample count.
struct Pipelines {
    background: wgpu::RenderPipeline,
    opaque: wgpu::RenderPipeline,
    /// The sides facing away, then the ones facing the eye: a transparent part's own order.
    transparent: [wgpu::RenderPipeline; 2],
    edges: wgpu::RenderPipeline,
}

/// The pipelines and targets, kept in egui-wgpu's callback resources.
pub struct Renderer3d {
    format: wgpu::TextureFormat,
    /// Sample counts the device renders both the colour and the depth format at.
    supported: Vec<u32>,
    scene_module: wgpu::ShaderModule,
    uniform_layout: wgpu::BindGroupLayout,
    scene_layout: wgpu::PipelineLayout,
    /// Per sample count.
    pipelines: HashMap<u32, Pipelines>,
    blit_layout: wgpu::BindGroupLayout,
    blit_pipeline: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    targets: HashMap<egui::Id, Target>,
    models: Models,
}

/// Installs the renderer into eframe's wgpu state (once, at start-up).
pub fn install(rs: &egui_wgpu::RenderState) {
    let r = Renderer3d::new(&rs.device, &rs.adapter, rs.target_format);
    rs.renderer.write().callback_resources.insert(r);
}

impl Renderer3d {
    fn new(device: &wgpu::Device, adapter: &wgpu::Adapter, format: wgpu::TextureFormat) -> Self {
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
        let blit_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("view3d_blit"),
            source: wgpu::ShaderSource::Wgsl(BLIT_SHADER.into()),
        });
        let blit_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("view3d_blit"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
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
        Renderer3d {
            format,
            supported,
            scene_module,
            uniform_layout,
            scene_layout,
            pipelines: HashMap::new(),
            blit_layout,
            blit_pipeline,
            sampler,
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
            buffers: &'a [Option<wgpu::VertexBufferLayout<'a>>],
            lines: bool,
            cull: Option<wgpu::Face>,
            depth_write: bool,
            depth_compare: wgpu::CompareFunction,
        }
        let make = |k: Kind| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(k.vertex),
                layout: Some(&self.scene_layout),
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
                    entry_point: Some("fs"),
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
            attributes: &wgpu::vertex_attr_array![4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4, 8 => Float32],
        };
        let mesh = [
            Some(wgpu::VertexBufferLayout {
                array_stride: VERTEX_SIZE,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x4],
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
        let faces = |cull, depth_write| {
            make(Kind {
                vertex: "vs_mesh",
                buffers: &mesh,
                lines: false,
                cull,
                depth_write,
                depth_compare: wgpu::CompareFunction::Less,
            })
        };
        let pipelines = Pipelines {
            background: make(Kind {
                vertex: "vs_background",
                buffers: &[],
                lines: false,
                cull: None,
                depth_write: false,
                depth_compare: wgpu::CompareFunction::Always,
            }),
            opaque: faces(None, true),
            transparent: [wgpu::Face::Front, wgpu::Face::Back].map(|f| faces(Some(f), false)),
            edges: make(Kind {
                vertex: "vs_edge",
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
        let samples = r.samples(self.samples);
        r.pipelines(device, samples);
        let stale = r.target(device, self, samples).scene_revision != Some(self.scene.revision);
        if stale {
            r.load_models(device, queue, &self.scene);
        }
        let t = r.target(device, self, samples);
        if stale {
            let (vertices, instances, batches) = batches(&self.scene);
            t.vertex = Vertices::new(device, queue, &vertices, VERTEX_SIZE);
            t.instance = Vertices::new(device, queue, &instances, INSTANCE_SIZE);
            t.batches = batches;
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
        let faces = |pass: &mut wgpu::RenderPass, d: &Draw| {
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
        pass.set_pipeline(&p.opaque);
        for d in &t.batches.opaque {
            faces(&mut pass, d);
        }
        pass.set_pipeline(&p.edges);
        for d in &t.batches.opaque {
            edges(&mut pass, d);
        }
        // The farthest first, as each covers what is behind it in part.
        let (_, _, forward) = basis(self.camera.view);
        let mut order: Vec<&(Vec3, Draw)> = t.batches.transparent.iter().collect();
        order.sort_by(|a, b| b.0.dot(forward).total_cmp(&a.0.dot(forward)));
        for (_, d) in order {
            for side in &p.transparent {
                pass.set_pipeline(side);
                faces(&mut pass, d);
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
            samples: 4,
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
            resources.insert(Renderer3d::new(&device, &adapter, format));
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
            4,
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
        // The two light the scene from slightly different sides and only one smooths the
        // edges, so they are alike on the whole, not pixel by pixel.
        let far = card
            .pixels()
            .zip(export.pixels())
            .filter(|(a, b)| (0..3).any(|k| a[k].abs_diff(b[k]) > 50))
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
                let f = view.frame(egui::Id::unique("t"), [1280, 800], 4, [[1.0; 4]; 2]);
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
