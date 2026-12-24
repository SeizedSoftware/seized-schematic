//! The 3D objects of DXF files (HPRJ-042), as text or binary: faces, polyface meshes, polygon
//! meshes and meshes, also in blocks. Solids are ACIS data inside a DXF file, which is not
//! public, and are named as missing. The drawing import (`crate::dxf`) goes through the `dxf`
//! crate; that one knows no meshes and would drop them unsaid.

use std::collections::BTreeMap;

use seized_core::export3d::ModelNode;
use seized_geom::view3d::{Vec3, v3};

use super::build::{self, Budget, Mat};

/// The kinds that hold ACIS data.
const ACIS: &[&str] = &[
    "3DSOLID",
    "BODY",
    "REGION",
    "SURFACE",
    "EXTRUDEDSURFACE",
    "LOFTEDSURFACE",
    "REVOLVEDSURFACE",
    "SWEPTSURFACE",
    "PLANESURFACE",
];

/// A group code and its value.
type Pair = (i32, String);

/// An object of the file: its kind and the pairs up to the next one.
struct Entity {
    kind: String,
    pairs: Vec<Pair>,
}

impl Entity {
    fn text(&self, code: i32) -> &str {
        let found = self.pairs.iter().find(|(c, _)| *c == code);
        found.map_or("", |(_, v)| v)
    }

    fn real(&self, code: i32, default: f64) -> f64 {
        self.text(code).parse().unwrap_or(default)
    }

    fn whole(&self, code: i32) -> i64 {
        self.text(code).parse().unwrap_or(0)
    }

    /// The point whose X has `code`.
    fn point(&self, code: i32) -> Vec3 {
        v3(
            self.real(code, 0.0),
            self.real(code + 10, 0.0),
            self.real(code + 20, 0.0),
        )
    }
}

fn text_pairs(text: &str) -> Vec<Pair> {
    let mut lines = text.lines();
    let mut out = Vec::new();
    while let (Some(code), Some(value)) = (lines.next(), lines.next()) {
        let Ok(code) = code.trim().parse() else { break };
        out.push((code, value.trim().to_string()));
    }
    out
}

/// The pairs of a binary file, whose value types follow from their codes.
fn binary_pairs(bytes: &[u8]) -> Result<Vec<Pair>, String> {
    let cut = || "The DXF file is cut off".to_string();
    // Before release 13 a code took one byte, and the first one, 0, stands before a text.
    let short = bytes.get(1).is_some_and(|b| *b != 0);
    let mut at = 0;
    let mut take = |n: usize| -> Result<&[u8], String> {
        let b = bytes.get(at..at + n).ok_or_else(cut)?;
        at += n;
        Ok(b)
    };
    let mut out = Vec::new();
    loop {
        let code = if short {
            match take(1)?[0] {
                255 => {
                    let b = take(2)?;
                    i32::from(i16::from_le_bytes([b[0], b[1]]))
                }
                b => i32::from(b),
            }
        } else {
            let b = take(2)?;
            i32::from(i16::from_le_bytes([b[0], b[1]]))
        };
        let value = match code {
            10..=59 | 110..=149 | 210..=239 | 460..=469 | 1010..=1059 => {
                let b = take(8)?.try_into().map_err(|_| cut())?;
                f64::from_le_bytes(b).to_string()
            }
            60..=79 | 170..=179 | 270..=289 | 370..=389 | 400..=409 | 1060..=1070 => {
                let b = take(2)?;
                i16::from_le_bytes([b[0], b[1]]).to_string()
            }
            90..=99 | 420..=429 | 440..=459 | 1071 => {
                let b = take(4)?.try_into().map_err(|_| cut())?;
                i32::from_le_bytes(b).to_string()
            }
            160..=169 => {
                let b = take(8)?.try_into().map_err(|_| cut())?;
                i64::from_le_bytes(b).to_string()
            }
            290..=299 => take(1)?[0].to_string(),
            310..=319 | 1004 => {
                let n = usize::from(take(1)?[0]);
                take(n)?;
                String::new()
            }
            _ => {
                let mut t = Vec::new();
                loop {
                    match take(1)?[0] {
                        0 => break,
                        b => t.push(b),
                    }
                }
                String::from_utf8_lossy(&t).into_owned()
            }
        };
        let end = code == 0 && value == "EOF";
        out.push((code, value));
        if end {
            return Ok(out);
        }
    }
}

struct Block {
    base: Vec3,
    entities: Vec<Entity>,
}

struct File {
    blocks: BTreeMap<String, Block>,
    budget: Budget,
    missing: Vec<String>,
}

/// The faces of a polyline: a net of rows and columns, or corners and faces that name them.
fn polyline(line: &Entity, vertices: &[&Entity], out: &mut ModelNode) {
    let flags = line.whole(70);
    let at = |v: &&Entity| v.point(10);
    if flags & 64 != 0 {
        let corners: Vec<Vec3> = vertices
            .iter()
            .filter(|v| v.whole(70) & 64 != 0)
            .map(at)
            .collect();
        for f in vertices.iter().filter(|v| v.whole(70) & 192 == 128) {
            // A minus sign hides an edge.
            let face: Vec<Vec3> = (71..=74)
                .map(|c| f.whole(c).unsigned_abs() as usize)
                .filter_map(|k| corners.get(k.checked_sub(1)?).copied())
                .collect();
            build::polygon(out, &face);
        }
    } else if flags & 16 != 0 {
        // A smoothed net has its own points next to those that shape it.
        let smooth = vertices.iter().any(|v| v.whole(70) & 8 != 0);
        let (m, n) = if smooth { (73, 74) } else { (71, 72) };
        let (m, n) = (line.whole(m).max(0) as usize, line.whole(n).max(0) as usize);
        let points: Vec<Vec3> = vertices
            .iter()
            .filter(|v| !smooth || v.whole(70) & 8 != 0)
            .map(at)
            .collect();
        if m < 2 || n < 2 || m.checked_mul(n).is_none_or(|k| k > points.len()) {
            return;
        }
        let rows = m - usize::from(flags & 1 == 0);
        let columns = n - usize::from(flags & 32 == 0);
        for i in 0..rows {
            for j in 0..columns {
                let p = |i: usize, j: usize| points[(i % m) * n + j % n];
                build::polygon(out, &[p(i, j), p(i + 1, j), p(i + 1, j + 1), p(i, j + 1)]);
            }
        }
    }
}

/// The faces of a MESH, at its coarsest level. Several of its lists use the same code, so
/// their counts say which is which.
fn mesh(e: &Entity, out: &mut ModelNode) {
    let mut corners: Vec<Vec3> = Vec::new();
    let mut faces: Vec<usize> = Vec::new();
    let mut open = 0usize;
    for (code, value) in &e.pairs {
        let real = || value.parse::<f64>().unwrap_or(0.0);
        match code {
            10 => corners.push(v3(real(), 0.0, 0.0)),
            20 => corners
                .iter_mut()
                .last()
                .into_iter()
                .for_each(|c| c.y = real()),
            30 => corners
                .iter_mut()
                .last()
                .into_iter()
                .for_each(|c| c.z = real()),
            93 => open = value.parse().unwrap_or(0),
            90 if open > 0 => {
                open -= 1;
                faces.push(value.parse().unwrap_or(usize::MAX));
            }
            _ => {}
        }
    }
    let mut rest = faces.as_slice();
    while let [n, after @ ..] = rest {
        let Some((face, after)) = after.split_at_checked(*n) else {
            break;
        };
        let face: Vec<Vec3> = face
            .iter()
            .filter_map(|k| corners.get(*k).copied())
            .collect();
        build::polygon(out, &face);
        rest = after;
    }
}

/// The axes of an object's own coordinates from its extrusion direction, by the rule of the
/// format ("arbitrary axis algorithm").
fn axes(e: &Entity) -> Mat {
    let z = v3(e.real(210, 0.0), e.real(220, 0.0), e.real(230, 1.0));
    if z.length() < 1e-12 {
        return build::IDENTITY;
    }
    let z = z.normalized();
    let near = z.x.abs() < 1.0 / 64.0 && z.y.abs() < 1.0 / 64.0;
    let up = if near {
        v3(0.0, 1.0, 0.0)
    } else {
        v3(0.0, 0.0, 1.0)
    };
    let x = up.cross(z).normalized();
    build::from_axes(x, z.cross(x), z, v3(0.0, 0.0, 0.0))
}

impl File {
    /// What `entities` show, placed at `at`.
    fn objects(
        &mut self,
        entities: &[Entity],
        at: &Mat,
        depth: usize,
    ) -> Result<Vec<ModelNode>, String> {
        self.budget.spend(0, depth)?;
        let mut out = Vec::new();
        // Single faces, of one layer together.
        let mut loose: BTreeMap<&str, ModelNode> = BTreeMap::new();
        let mut k = 0;
        while k < entities.len() {
            let e = &entities[k];
            k += 1;
            let mut own = ModelNode {
                name: e.text(8).to_string(),
                ..ModelNode::default()
            };
            match e.kind.as_str() {
                "3DFACE" => {
                    let layer = loose.entry(e.text(8)).or_default();
                    build::polygon(layer, &[10, 11, 12, 13].map(|c| e.point(c)));
                    continue;
                }
                "POLYLINE" => {
                    let rest = &entities[k..];
                    let n = rest.iter().take_while(|v| v.kind == "VERTEX").count();
                    let vertices: Vec<&Entity> = rest[..n].iter().collect();
                    self.budget.spend(n, 0)?;
                    polyline(e, &vertices, &mut own);
                    k += n;
                }
                "MESH" => {
                    self.budget.spend(e.pairs.len(), 0)?;
                    mesh(e, &mut own);
                }
                "INSERT" => {
                    if e.whole(66) != 0 {
                        let rest = &entities[k..];
                        let n = rest.iter().take_while(|v| v.kind == "ATTRIB").count();
                        own.props = rest[..n]
                            .iter()
                            .map(|a| (a.text(2).to_string(), a.text(1).to_string()))
                            .collect();
                        k += n;
                    }
                    own.name = e.text(2).to_string();
                    // Taken out while its contents are read: a block cannot hold itself.
                    let Some(block) = self.blocks.remove(&own.name) else {
                        continue;
                    };
                    let turn = build::rotation(v3(0.0, 0.0, 1.0), e.real(50, 0.0).to_radians());
                    let size = v3(e.real(41, 1.0), e.real(42, 1.0), e.real(43, 1.0));
                    let place = build::mul(&axes(e), &build::translation(e.point(10)));
                    let place = build::mul(&build::mul(at, &place), &turn);
                    let (columns, rows) = (e.whole(70).max(1), e.whole(71).max(1));
                    for c in 0..columns {
                        for r in 0..rows {
                            self.budget.spend(1, 0)?;
                            let step =
                                v3(c as f64 * e.real(44, 0.0), r as f64 * e.real(45, 0.0), 0.0);
                            let inner = [
                                build::translation(step),
                                build::scaling(size),
                                build::translation(block.base * -1.0),
                            ]
                            .iter()
                            .fold(place, |m, n| build::mul(&m, n));
                            own.children.extend(self.objects(
                                &block.entities,
                                &inner,
                                depth + 1,
                            )?);
                        }
                    }
                    self.blocks.insert(own.name.clone(), block);
                    if !own.children.is_empty() {
                        out.push(own);
                    }
                    continue;
                }
                kind if ACIS.contains(&kind) => {
                    let what = format!("the ACIS data of {kind}");
                    if !self.missing.contains(&what) {
                        self.missing.push(what);
                    }
                }
                _ => {}
            }
            if own.is_part() {
                self.budget.spend(own.positions.len(), 0)?;
                build::place(&mut own, at);
                out.push(own);
            }
        }
        for (layer, mut faces) in loose {
            self.budget.spend(faces.positions.len(), 0)?;
            faces.name = layer.to_string();
            build::place(&mut faces, at);
            if faces.is_part() {
                out.push(faces);
            }
        }
        Ok(out)
    }
}

/// Millimetres per unit of `$INSUNITS`; a file that names none is taken as millimetres.
fn unit(code: i64) -> f64 {
    match code {
        1 => 25.4,
        2 => 304.8,
        3 => 1_609_344.0,
        5 => 10.0,
        6 => 1000.0,
        7 => 1e6,
        8 => 25.4e-6,
        9 => 0.0254,
        10 => 914.4,
        13 => 1e-3,
        14 => 100.0,
        15 => 1e4,
        16 => 1e5,
        _ => 1.0,
    }
}

pub fn read(name: &str, bytes: &[u8]) -> Result<(ModelNode, Vec<String>), String> {
    let pairs = match bytes.strip_prefix(b"AutoCAD Binary DXF\r\n\x1a\0") {
        Some(rest) => binary_pairs(rest)?,
        None => text_pairs(&String::from_utf8_lossy(bytes)),
    };
    let mm = pairs
        .windows(2)
        .find(|w| w[0] == (9, "$INSUNITS".to_string()))
        .map_or(1.0, |w| unit(w[1].1.parse().unwrap_or(0)));
    let mut file = File {
        blocks: BTreeMap::new(),
        budget: Budget::new(),
        missing: Vec::new(),
    };
    let mut section = String::new();
    let mut top: Vec<Entity> = Vec::new();
    let mut block: Option<(String, Block)> = None;
    let mut pairs = pairs.into_iter().peekable();
    while let Some((code, kind)) = pairs.next() {
        if code != 0 {
            continue;
        }
        let mut e = Entity {
            kind,
            pairs: Vec::new(),
        };
        while let Some(p) = pairs.next_if(|p| p.0 != 0) {
            e.pairs.push(p);
        }
        match (e.kind.as_str(), section.as_str()) {
            ("SECTION", _) => section = e.text(2).to_string(),
            ("ENDSEC", _) => section.clear(),
            ("BLOCK", "BLOCKS") => {
                let empty = Block {
                    base: e.point(10),
                    entities: Vec::new(),
                };
                block = Some((e.text(2).to_string(), empty));
            }
            ("ENDBLK", "BLOCKS") => file.blocks.extend(block.take()),
            (_, "BLOCKS") => {
                if let Some((_, b)) = &mut block {
                    b.entities.push(e);
                }
            }
            // Paper space shows the model again, on sheets.
            (_, "ENTITIES") if e.whole(67) == 0 => top.push(e),
            _ => {}
        }
    }
    let parts = file.objects(&top, &build::scaling(v3(mm, mm, mm)), 0)?;
    Ok((super::file_node(name, parts), file.missing))
}
