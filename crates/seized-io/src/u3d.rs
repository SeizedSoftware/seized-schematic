//! Universal 3D files (ECMA-363; ADR-0249): the models a PDF shows as 3D content (PAGE-045).
//! Only what a scene of coloured bodies needs is written: a node, a shading and a mesh for
//! each body, a shader and a material for each colour. The meshes are complete base meshes,
//! never refined progressively, so nothing of the format's level-of-detail coding is used
//! but its number compression.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use seized_geom::drawn::{Corner, Drawn, Placed};
use seized_geom::model3d::{Model, Rigid};
use seized_geom::view3d::{Mesh, v3};

/// One body of the scene with the name a reader's model tree shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Body {
    pub name: String,
    pub shape: Placed,
}

impl Body {
    /// `mesh` as a body in its main colour.
    pub fn of_mesh(name: String, mesh: &Mesh) -> Body {
        Body {
            name,
            shape: Placed {
                model: Arc::new(Drawn::new(&Model {
                    positions: mesh.positions.clone(),
                    triangles: mesh.triangles.clone(),
                    ..Model::default()
                })),
                at: Rigid::IDENTITY,
                color: mesh.color,
                own_colors: false,
            },
        }
    }
}

/// The file's block types.
mod block {
    pub const FILE_HEADER: u32 = 0x0044_3355;
    pub const MODIFIER_CHAIN: u32 = 0xFFFF_FF14;
    pub const PRIORITY_UPDATE: u32 = 0xFFFF_FF15;
    pub const MODEL_NODE: u32 = 0xFFFF_FF22;
    pub const MESH_DECLARATION: u32 = 0xFFFF_FF31;
    pub const MESH_CONTINUATION: u32 = 0xFFFF_FF3B;
    pub const SHADING_MODIFIER: u32 = 0xFFFF_FF45;
    pub const SHADER: u32 = 0xFFFF_FF53;
    pub const MATERIAL: u32 = 0xFFFF_FF54;
}

/// Texts are UTF-8.
const UTF_8: u32 = 106;
/// The modifier chains of nodes and of the meshes nodes show.
const NODE_CHAIN: u32 = 0;
const MODEL_CHAIN: u32 = 1;
/// The context shading numbers are compressed in: it learns which come often.
const SHADING_CONTEXT: u32 = 1;
/// Numbers of a range from this one on are not compressed.
const UNIFORM_MAX: u32 = 0x3FFF;
/// A learning context halves its counts when it has seen this many numbers.
const LEARNED_MAX: u32 = 0x1FFF;
/// Longer names than this are cut; the format's limit is far above it.
const NAME_MAX: usize = 200;

/// The bits of a block (ECMA-363, 9.4 and 10): numbers pass through an arithmetic coder of
/// 16 bits; a plain byte is one of 256 equally likely symbols, which the coder writes as it
/// is while it holds nothing back.
struct Bits {
    bytes: Vec<u8>,
    /// Bits used of the last byte, 0 when it is full.
    used: u8,
    low: u32,
    high: u32,
    /// Bits held back until it is known which way they go.
    pending: u32,
    compressed: bool,
    /// How often each symbol came in the learning contexts; 0 stands for a new one.
    learned: HashMap<u32, BTreeMap<u32, u32>>,
}

impl Bits {
    fn new() -> Bits {
        Bits {
            bytes: Vec::new(),
            used: 0,
            low: 0,
            high: 0xFFFF,
            pending: 0,
            compressed: false,
            learned: HashMap::new(),
        }
    }

    fn bit(&mut self, on: bool) {
        if self.used == 0 {
            self.bytes.push(0);
        }
        if let Some(last) = self.bytes.last_mut() {
            *last |= u8::from(on) << self.used;
        }
        self.used = (self.used + 1) % 8;
    }

    /// Codes the symbol that takes `count` of `total` after the `before` ones below it.
    fn symbol(&mut self, before: u32, count: u32, total: u32) {
        let range = self.high + 1 - self.low;
        self.high = self.low + range * (before + count) / total - 1;
        self.low += range * before / total;
        while (self.low ^ self.high) & 0x8000 == 0 {
            let top = self.low & 0x8000 != 0;
            self.bit(top);
            for _ in 0..std::mem::take(&mut self.pending) {
                self.bit(!top);
            }
            self.low = (self.low & 0x7FFF) << 1;
            self.high = ((self.high & 0x7FFF) << 1) | 1;
        }
        while self.low & 0x4000 != 0 && self.high & 0x4000 == 0 {
            self.pending += 1;
            self.low = (self.low & 0x3FFF) << 1;
            self.high = ((self.high & 0x3FFF) << 1) | 0x8001;
        }
    }

    fn u8(&mut self, v: u8) {
        self.symbol(u32::from(v.reverse_bits()), 1, 256);
    }

    fn u32(&mut self, v: u32) {
        for b in v.to_le_bytes() {
            self.u8(b);
        }
    }

    fn f32(&mut self, v: f32) {
        self.u32(v.to_bits());
    }

    fn text(&mut self, s: &str) {
        // `named` keeps names far below the length's 16 bits.
        for b in (s.len() as u16).to_le_bytes() {
            self.u8(b);
        }
        for b in s.bytes() {
            self.u8(b);
        }
    }

    /// `v`, one of `count` equally likely numbers.
    fn index(&mut self, v: u32, count: u32) {
        self.compressed = true;
        if count >= UNIFORM_MAX {
            self.u32(v);
        } else {
            self.symbol(v, 1, count);
        }
    }

    /// `v` in the learning context `context`: a number new to it is announced and written
    /// plainly.
    fn learned(&mut self, context: u32, v: u32) {
        self.compressed = true;
        let counts = self
            .learned
            .entry(context)
            .or_insert_with(|| BTreeMap::from([(0, 1)]));
        let known = counts.contains_key(&(v + 1));
        let s = if known { v + 1 } else { 0 };
        let before = counts.range(..s).map(|(_, n)| n).sum();
        let (count, total) = (counts[&s], counts.values().sum());
        self.symbol(before, count, total);
        self.count(context, s);
        if !known {
            self.u32(v);
            self.count(context, v + 1);
        }
    }

    fn count(&mut self, context: u32, symbol: u32) {
        let counts = self.learned.entry(context).or_default();
        if counts.values().sum::<u32>() >= LEARNED_MAX {
            counts.values_mut().for_each(|n| *n /= 2);
            counts.retain(|_, n| *n > 0);
            *counts.entry(0).or_default() += 1;
        }
        *counts.entry(symbol).or_default() += 1;
    }

    /// The bytes; after compressed numbers what the coder still holds is driven out.
    fn finish(mut self) -> Vec<u8> {
        if self.compressed {
            self.u32(0);
        }
        self.bytes
    }
}

fn pad(out: &mut Vec<u8>) {
    out.resize(out.len().next_multiple_of(4), 0);
}

fn put(out: &mut Vec<u8>, kind: u32, data: &[u8]) {
    for v in [kind, data.len() as u32, 0] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(data);
    pad(out);
}

/// A chain of kind `kind` holding the blocks `modifiers`.
fn put_chain(out: &mut Vec<u8>, name: &str, kind: u32, modifiers: &[(u32, Vec<u8>)]) {
    let mut b = Bits::new();
    b.text(name);
    b.u32(kind);
    b.u32(0); // no bounds
    let mut data = b.finish();
    pad(&mut data);
    data.extend_from_slice(&(modifiers.len() as u32).to_le_bytes());
    for (t, d) in modifiers {
        put(&mut data, *t, d);
    }
    put(out, block::MODIFIER_CHAIN, &data);
}

/// A mesh as the file holds it: points and normals once each, and its colours as shadings.
struct Shape {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    /// Per triangle its shading and the point and normal of each corner.
    faces: Vec<(u32, [(u32, u32); 3])>,
    /// A corner of each shading, for its colour.
    shadings: Vec<Corner>,
}

impl Shape {
    fn of(m: &Drawn) -> Shape {
        fn once(
            all: &mut Vec<[f32; 3]>,
            seen: &mut HashMap<[u32; 3], u32>,
            v: seized_geom::view3d::Vec3,
        ) -> u32 {
            // 0 and -0 are one value.
            let v = [v.x, v.y, v.z].map(|x| x as f32 + 0.0);
            *seen.entry(v.map(f32::to_bits)).or_insert_with(|| {
                all.push(v);
                all.len() as u32 - 1
            })
        }
        let mut s = Shape {
            positions: Vec::new(),
            normals: Vec::new(),
            faces: Vec::new(),
            shadings: Vec::new(),
        };
        let (mut points, mut directions) = (HashMap::new(), HashMap::new());
        for t in m.corners.as_chunks::<3>().0 {
            let shading = match s.shadings.iter().position(|c| c.color == t[0].color) {
                Some(k) => k,
                None => {
                    s.shadings.push(t[0]);
                    s.shadings.len() - 1
                }
            };
            let corners = t.map(|c| {
                (
                    once(&mut s.positions, &mut points, c.position),
                    once(&mut s.normals, &mut directions, c.normal),
                )
            });
            s.faces.push((shading as u32, corners));
        }
        s
    }

    fn declaration(&self, name: &str) -> Vec<u8> {
        let points = self.positions.len() as u32;
        let mut b = Bits::new();
        b.text(name);
        b.u32(0); // its place in the chain
        b.u32(0); // with normals
        for n in [self.faces.len(), self.positions.len(), self.normals.len()] {
            b.u32(n as u32);
        }
        for _colours_and_textures in 0..3 {
            b.u32(0);
        }
        b.u32(self.shadings.len() as u32);
        for k in 0..self.shadings.len() as u32 {
            b.u32(0); // no colours at the corners
            b.u32(0); // no texture layers
            b.u32(k);
        }
        // Everything is in the base mesh: the least and the full resolution are the same.
        b.u32(points);
        b.u32(points);
        for _quality in 0..3 {
            b.u32(1000);
        }
        // What refinements would be scaled by and shown with; there are none.
        for _step in 0..5 {
            b.f32(1.0 / 16384.0);
        }
        for v in [0.9, 0.5, 0.985] {
            b.f32(v);
        }
        b.u32(0); // no skeleton
        b.finish()
    }

    fn mesh(&self, name: &str) -> Vec<u8> {
        let (points, normals) = (self.positions.len() as u32, self.normals.len() as u32);
        let mut b = Bits::new();
        b.text(name);
        b.u32(0); // its place in the chain
        for n in [self.faces.len() as u32, points, normals, 0, 0, 0] {
            b.u32(n);
        }
        for v in self.positions.iter().chain(&self.normals).flatten() {
            b.f32(*v);
        }
        for (shading, corners) in &self.faces {
            b.learned(SHADING_CONTEXT, *shading);
            for (p, n) in corners {
                b.index(*p, points);
                b.index(*n, normals);
            }
        }
        b.finish()
    }
}

/// `name`, or a number after it, that no other object of its kind has: objects are found by
/// their names.
fn named(taken: &mut HashSet<String>, name: &str) -> String {
    let name = name.trim();
    let name: String = if name.is_empty() { "Part" } else { name }
        .chars()
        .take(NAME_MAX)
        .collect();
    let free = std::iter::once(name.clone())
        .chain((2..).map(|k| format!("{name} ({k})")))
        .find(|n| !taken.contains(n))
        .unwrap_or(name);
    taken.insert(free.clone());
    free
}

/// Body `name` standing at `at`, showing mesh `shape`.
fn node(name: &str, at: &Rigid, shape: &str) -> Vec<u8> {
    let mut b = Bits::new();
    b.text(name);
    b.u32(1);
    b.text(""); // its parent is the world
    let origin = at.apply(v3(0.0, 0.0, 0.0));
    let axes = [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)];
    let columns = axes.map(|a| (at.apply(a) - origin, 0.0));
    for (v, w) in columns.into_iter().chain([(origin, 1.0)]) {
        for x in [v.x as f32, v.y as f32, v.z as f32, w] {
            b.f32(x);
        }
    }
    b.text(shape);
    b.u32(1); // seen from the front
    b.finish()
}

fn shading(name: &str, shaders: &[String]) -> Vec<u8> {
    let mut b = Bits::new();
    b.text(name);
    b.u32(1); // its place in the chain
    b.u32(0b1111); // of meshes, lines, points and glyphs
    b.u32(shaders.len() as u32);
    for s in shaders {
        b.u32(1);
        b.text(s);
    }
    b.finish()
}

/// The shader and the material of `color`, both named `name`.
fn put_color(out: &mut Vec<u8>, name: &str, [r, g, b, alpha]: [f32; 4]) {
    let mut s = Bits::new();
    s.text(name);
    s.u32(1); // lit
    s.f32(0.0);
    s.u32(0x617); // every pixel passes the alpha test
    s.u32(0x606); // what is behind shows through by the opacity
    s.u32(1); // drawn in the first pass
    s.u32(0); // no textures
    s.u32(0);
    s.text(name);
    put(out, block::SHADER, &s.finish());
    let mut m = Bits::new();
    m.text(name);
    m.u32(0b11_1111); // every value below counts
    for part in [
        [r * 0.2, g * 0.2, b * 0.2],
        [r, g, b],
        [0.1; 3], // specular
        [0.0; 3], // emissive
    ] {
        for v in part {
            m.f32(v);
        }
    }
    m.f32(0.1); // reflectivity
    m.f32(alpha);
    put(out, block::MATERIAL, &m.finish());
}

fn put_priority(out: &mut Vec<u8>, priority: u32) {
    put(out, block::PRIORITY_UPDATE, &priority.to_le_bytes());
}

/// The file of `bodies`, in their millimetres; bodies without a surface are left out.
pub fn write(bodies: &[Body]) -> Vec<u8> {
    /// The header block with its own header.
    const HEADER: usize = 36;
    let mut out = vec![0; HEADER];
    put_priority(&mut out, 0);
    let mut names = HashSet::new();
    // A model placed several times is written once.
    let mut shapes: HashMap<*const Drawn, usize> = HashMap::new();
    let mut written: Vec<(String, Shape)> = Vec::new();
    let mut colors: Vec<([f32; 4], String)> = Vec::new();
    for body in bodies.iter().filter(|b| !b.shape.model.corners.is_empty()) {
        let k = *shapes
            .entry(Arc::as_ptr(&body.shape.model))
            .or_insert_with(|| {
                let name = format!("Mesh {}", written.len() + 1);
                written.push((name, Shape::of(&body.shape.model)));
                written.len() - 1
            });
        let (shape_name, shape) = &written[k];
        let shaders: Vec<String> = shape
            .shadings
            .iter()
            .map(|c| {
                let color = body.shape.color_of(c);
                match colors.iter().find(|(x, _)| *x == color) {
                    Some((_, name)) => name.clone(),
                    None => {
                        let name = format!("Colour {}", colors.len() + 1);
                        colors.push((color, name.clone()));
                        name
                    }
                }
            })
            .collect();
        let name = named(&mut names, &body.name);
        let modifiers = [
            (block::MODEL_NODE, node(&name, &body.shape.at, shape_name)),
            (block::SHADING_MODIFIER, shading(&name, &shaders)),
        ];
        put_chain(&mut out, &name, NODE_CHAIN, &modifiers);
    }
    for (name, shape) in &written {
        let mesh = (block::MESH_DECLARATION, shape.declaration(name));
        put_chain(&mut out, name, MODEL_CHAIN, &[mesh]);
    }
    for (color, name) in &colors {
        put_color(&mut out, name, *color);
    }
    // The meshes themselves come after all declarations.
    put_priority(&mut out, 256);
    for (name, shape) in &written {
        put(&mut out, block::MESH_CONTINUATION, &shape.mesh(name));
    }
    let mut header = Vec::with_capacity(HEADER);
    let mut data = Vec::new();
    for v in [0, 0, HEADER as u32] {
        data.extend_from_slice(&v.to_le_bytes());
    }
    data.extend_from_slice(&(out.len() as u64).to_le_bytes());
    data.extend_from_slice(&UTF_8.to_le_bytes());
    put(&mut header, block::FILE_HEADER, &data);
    out[..HEADER].copy_from_slice(&header);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads what [`Bits`] writes: the decoder of ECMA-363, which finds the symbol whose
    /// share of the range holds the next 16 bits.
    struct Reader<'a> {
        bytes: &'a [u8],
        at: usize,
        low: u32,
        high: u32,
        pending: usize,
        learned: BTreeMap<u32, u32>,
    }

    impl<'a> Reader<'a> {
        fn new(bytes: &'a [u8]) -> Self {
            Reader {
                bytes,
                at: 0,
                low: 0,
                high: 0xFFFF,
                pending: 0,
                learned: BTreeMap::from([(0, 1)]),
            }
        }

        fn bit(&self, k: usize) -> u32 {
            self.bytes
                .get(k / 8)
                .map_or(0, |b| u32::from(b >> (k % 8) & 1))
        }

        fn symbol(&mut self, total: u32, find: impl Fn(u32) -> (u32, u32, u32)) -> u32 {
            let start = self.at + 1 + self.pending;
            let code = (0..15).fold(self.bit(self.at), |c, k| c << 1 | self.bit(start + k));
            let range = self.high + 1 - self.low;
            let (symbol, before, count) = find((total * (1 + code - self.low) - 1) / range);
            self.high = self.low + range * (before + count) / total - 1;
            self.low += range * before / total;
            let mut taken = 0;
            while (self.low ^ self.high) & 0x8000 == 0 {
                self.low = (self.low & 0x7FFF) << 1;
                self.high = ((self.high & 0x7FFF) << 1) | 1;
                taken += 1;
            }
            if taken > 0 {
                taken += std::mem::take(&mut self.pending);
            }
            while self.low & 0x4000 != 0 && self.high & 0x4000 == 0 {
                self.low = (self.low & 0x3FFF) << 1;
                self.high = ((self.high & 0x3FFF) << 1) | 0x8001;
                self.pending += 1;
            }
            self.at += taken;
            symbol
        }

        fn u8(&mut self) -> u8 {
            (self.symbol(256, |c| (c, c, 1)) as u8).reverse_bits()
        }

        fn u32(&mut self) -> u32 {
            u32::from_le_bytes(std::array::from_fn(|_| self.u8()))
        }

        fn f32(&mut self) -> f32 {
            f32::from_bits(self.u32())
        }

        fn text(&mut self) -> String {
            let n = u16::from_le_bytes([self.u8(), self.u8()]);
            String::from_utf8((0..n).map(|_| self.u8()).collect()).unwrap()
        }

        fn index(&mut self, count: u32) -> u32 {
            if count >= UNIFORM_MAX {
                self.u32()
            } else {
                self.symbol(count, |c| (c, c, 1))
            }
        }

        fn shading(&mut self) -> u32 {
            let counts = self.learned.clone();
            let s = self.symbol(counts.values().sum(), |c| {
                let mut before = 0;
                for (s, n) in &counts {
                    if c < before + n {
                        return (*s, before, *n);
                    }
                    before += n;
                }
                panic!("outside the counts")
            });
            self.count(s);
            if s > 0 {
                return s - 1;
            }
            let v = self.u32();
            self.count(v + 1);
            v
        }

        fn count(&mut self, s: u32) {
            if self.learned.values().sum::<u32>() >= LEARNED_MAX {
                self.learned.values_mut().for_each(|n| *n /= 2);
                *self.learned.entry(0).or_default() += 1;
            }
            *self.learned.entry(s).or_default() += 1;
        }
    }

    fn blocks(mut b: &[u8]) -> Vec<(u32, &[u8])> {
        let number = |b: &[u8], k: usize| u32::from_le_bytes(b[k..k + 4].try_into().unwrap());
        let mut out = Vec::new();
        while !b.is_empty() {
            let n = number(b, 4) as usize;
            assert_eq!(number(b, 8), 0, "no metadata");
            out.push((number(b, 0), &b[12..12 + n]));
            b = &b[12 + n.next_multiple_of(4)..];
        }
        out
    }

    fn cube(name: &str, at: f64, color: [f32; 4]) -> Body {
        let mesh = Mesh::cuboid(v3(at, 0.0, 0.0), v3(at + 10.0, 20.0, 30.0), color);
        Body::of_mesh(name.into(), &mesh)
    }

    #[test]
    fn numbers_come_back_from_every_context() {
        let mut b = Bits::new();
        let mut seed = 1u32;
        let mut random = || {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            seed >> 8
        };
        // Longer than a learning context counts, so that it halves its counts on the way.
        let numbers: Vec<(u32, u32, u32)> = (0..20_000)
            .map(|k| {
                let count = [1, 2, 7, 5_000, 16_382, 16_383, 70_000][k % 7];
                let rare = random() % 50 == 0;
                (
                    if rare { random() % 40 } else { random() % 3 },
                    random() % count,
                    count,
                )
            })
            .collect();
        for (shading, v, count) in &numbers {
            b.learned(SHADING_CONTEXT, *shading);
            b.index(*v, *count);
        }
        b.u32(0xDEAD_BEEF);
        let bytes = b.finish();
        let mut r = Reader::new(&bytes);
        for (k, (shading, v, count)) in numbers.iter().enumerate() {
            assert_eq!((r.shading(), r.index(*count)), (*shading, *v), "number {k}");
        }
        assert_eq!(r.u32(), 0xDEAD_BEEF);
    }

    #[test]
    fn plain_values_are_written_as_they_are() {
        let mut b = Bits::new();
        b.u32(0x0102_0304);
        b.text("-K1");
        assert_eq!(b.finish(), [4, 3, 2, 1, 3, 0, b'-', b'K', b'1']);
    }

    #[test]
    fn a_scene_holds_its_bodies_once_each() {
        let grey = [0.5, 0.5, 0.5, 1.0];
        let first = cube("-K1", 0.0, grey);
        let mut second = first.clone();
        second.shape.at.translation = v3(100.0, 0.0, 0.0);
        let empty = Body::of_mesh("nothing".into(), &Mesh::default());
        let file = write(&[first, second, cube("", 50.0, [1.0, 0.0, 0.0, 0.25]), empty]);
        let all = blocks(&file);
        assert_eq!(all[0].0, block::FILE_HEADER);
        assert_eq!(all[0].1[12..20], (file.len() as u64).to_le_bytes());
        let of = |t: u32| all.iter().filter(move |b| b.0 == t).map(|b| b.1);
        let names: Vec<String> = of(block::MODIFIER_CHAIN)
            .map(|d| Reader::new(d).text())
            .collect();
        assert_eq!(names, ["-K1", "-K1 (2)", "Part", "Mesh 1", "Mesh 2"]);
        let opacities: Vec<f32> = of(block::MATERIAL)
            .map(|d| f32::from_le_bytes(d[d.len() - 4..].try_into().unwrap()))
            .collect();
        assert_eq!(opacities, [1.0, 0.25]);
        // The mesh: the cuboid's 8 points and 6 directions, its faces turned outwards.
        let mesh = of(block::MESH_CONTINUATION).next().unwrap();
        let mut r = Reader::new(mesh);
        assert_eq!((r.text(), r.u32()), ("Mesh 1".into(), 0));
        let counts: [u32; 6] = std::array::from_fn(|_| r.u32());
        assert_eq!(counts, [12, 8, 6, 0, 0, 0]);
        let mut vectors = |n: u32| -> Vec<seized_geom::view3d::Vec3> {
            (0..n)
                .map(|_| {
                    let [x, y, z] = std::array::from_fn(|_| f64::from(r.f32()));
                    v3(x, y, z)
                })
                .collect()
        };
        let (points, normals) = (vectors(8), vectors(6));
        assert!(points.contains(&v3(10.0, 20.0, 30.0)));
        for _ in 0..12 {
            assert_eq!(r.shading(), 0);
            let corners: [(u32, u32); 3] = std::array::from_fn(|_| (r.index(8), r.index(6)));
            let [a, b, c] = corners.map(|(p, _)| points[p as usize]);
            let across = (b - a).cross(c - a).normalized();
            for (_, n) in corners {
                assert!(across.dot(normals[n as usize]) > 0.999);
            }
        }
    }
}
