//! Mesh exchange formats for library windows and harness 3D documents (T10.22, ADR-0161;
//! spec HLIB-055, HPRJ-041, HPRJ-042), each read into one tree of nodes and written from
//! solids by the file's extension: STL, Wavefront OBJ and glTF 2.0 here, the others in modules
//! of their own; and the formats refused by name.

pub(crate) mod build;
mod collada;
mod dxf3d;
#[cfg(test)]
mod tests;
mod three_ds;
mod three_mf;
mod vrml;

use std::fmt::Write as _;

use seized_core::export3d::{Aid, AidKind, ModelNode, Solid, StepVersion};
use seized_geom::model3d::Rigid;
use seized_geom::view3d::{Vec3, v3};

use build::Mat;

/// The extensions of the files `read` takes and `write` makes, the preferred ones first.
pub const READ: &[&str] = &[
    "step", "stp", "stpz", "igs", "iges", "ifc", "ifczip", "3mf", "glb", "gltf", "stl", "obj",
    "wrl", "vrml", "dae", "3ds", "dxf",
];
pub const WRITTEN: &[&str] = &[
    "step", "stp", "stpz", "3mf", "igs", "iges", "gltf", "stl", "obj", "wrl",
];

/// The formats the spec names that Seized Schematic does not read or write (ADR-0161): their
/// makers keep them to themselves, or nothing here could check what is read or written.
const REFUSED: &[(&str, &str)] = &[
    ("sab", "ACIS"),
    ("sat", "ACIS"),
    ("asat", "ACIS"),
    ("jt", "JT"),
    ("x_t", "Parasolid"),
    ("x_b", "Parasolid"),
    ("prc", "PRC"),
    ("u3d", "Universal 3D"),
    ("dwg", "AutoCAD 3D"),
    ("ipt", "Inventor"),
    ("iam", "Inventor"),
    ("catpart", "CATIA"),
    ("catproduct", "CATIA"),
    ("3dxml", "CATIA 3DXML"),
    ("prt", "Creo / NX"),
    ("asm", "Creo"),
    ("rvt", "Revit"),
    ("3dm", "Rhino"),
    ("par", "Solid Edge"),
    ("psm", "Solid Edge"),
    ("sldprt", "SolidWorks"),
    ("sldasm", "SolidWorks"),
    ("stpx", "STEP/XML"),
];

/// How 3D model files are read (HLIB-069).
#[derive(Debug, Clone, PartialEq)]
pub struct ReadOptions {
    /// How finely curved faces become triangles, 1 (coarse) to 5 (fine).
    pub detail: u8,
    /// The bodies of one part stay apart, numbered; else they become one.
    pub split_bodies: bool,
    /// Surface models are read as parts of their own.
    pub surfaces: bool,
    /// The size named coordinate systems and planes are given, mm; `None` leaves them out.
    pub coordinate_systems: Option<f64>,
    pub planes: Option<f64>,
    /// Millimetres in one unit of a VRML file.
    pub vrml_unit: f64,
    /// What nodes the file does not name are called: assemblies, bodies, surfaces.
    pub product: String,
    pub solid: String,
    pub surface: String,
}

impl Default for ReadOptions {
    fn default() -> Self {
        ReadOptions {
            detail: 3,
            split_bodies: true,
            surfaces: true,
            coordinate_systems: None,
            planes: None,
            vrml_unit: 1000.0,
            product: "Product".into(),
            solid: "Solid".into(),
            surface: "Surface".into(),
        }
    }
}

/// How they are written: the STEP protocol, and whether solids of one shape share it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct WriteOptions {
    pub step: StepVersion,
    pub shared: bool,
}

/// The message refusing a file of extension `ext`, if it is one of the refused formats.
pub fn refused(ext: &str) -> Option<String> {
    let e = ext.trim_start_matches('.').to_ascii_lowercase();
    REFUSED.iter().find(|(x, _)| *x == e).map(|(_, f)| {
        format!(
            "{f} files are not supported. Export the model as STEP in the program it comes from"
        )
    })
}

/// Binary STL of `solids` (HLIB-055): all triangles, with their facet normals.
pub fn stl(name: &str, solids: &[Solid]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut header = format!("Seized Schematic {name}").into_bytes();
    header.resize(80, b' ');
    out.extend_from_slice(&header);
    let count: usize = solids.iter().map(|s| s.triangles.len()).sum();
    out.extend_from_slice(&(count as u32).to_le_bytes());
    for s in solids {
        for t in &s.triangles {
            let [a, b, c] = t.map(|k| s.positions[k as usize]);
            let n = (b - a).cross(c - a).normalized();
            for p in [n, a, b, c] {
                for x in [p.x, p.y, p.z] {
                    out.extend_from_slice(&(x as f32).to_le_bytes());
                }
            }
            out.extend_from_slice(&0u16.to_le_bytes());
        }
    }
    out
}

/// Wavefront OBJ of `solids` (HLIB-055): one object per solid.
pub fn obj(name: &str, solids: &[Solid]) -> String {
    let mut out = format!("# Seized Schematic {name}\n");
    let mut base = 1usize;
    for s in solids {
        let _ = writeln!(out, "o {}", s.name.replace(char::is_whitespace, "_"));
        for p in &s.positions {
            let _ = writeln!(out, "v {} {} {}", p.x, p.y, p.z);
        }
        for t in &s.triangles {
            let [a, b, c] = t.map(|k| k as usize + base);
            let _ = writeln!(out, "f {a} {b} {c}");
        }
        base += s.positions.len();
    }
    out
}

pub(crate) fn file_node(name: &str, children: Vec<ModelNode>) -> ModelNode {
    ModelNode {
        name: name.to_string(),
        children,
        ..ModelNode::default()
    }
}

/// STL, binary or ASCII (HLIB-055): one part, no tree beneath the file node.
pub fn read_stl(name: &str, bytes: &[u8]) -> Result<ModelNode, String> {
    let ascii = bytes.starts_with(b"solid")
        && std::str::from_utf8(bytes).is_ok_and(|t| t.contains("facet"));
    let mut part = ModelNode {
        name: name.to_string(),
        ..ModelNode::default()
    };
    let mut push = |p: [Vec3; 3]| {
        let k = part.positions.len() as u32;
        part.positions.extend_from_slice(&p);
        part.triangles.push([k, k + 1, k + 2]);
    };
    if ascii {
        let text = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
        let mut tri = Vec::new();
        for line in text.lines() {
            let mut w = line.split_whitespace();
            if w.next() == Some("vertex") {
                let c: Vec<f64> = w.filter_map(|x| x.parse().ok()).collect();
                if c.len() != 3 {
                    return Err(format!("A bad STL vertex: {line}"));
                }
                tri.push(v3(c[0], c[1], c[2]));
                if tri.len() == 3 {
                    push([tri[0], tri[1], tri[2]]);
                    tri.clear();
                }
            }
        }
    } else {
        if bytes.len() < 84 {
            return Err("The STL file is too short".into());
        }
        let count = u32::from_le_bytes(bytes[80..84].try_into().expect("4 bytes")) as usize;
        if bytes.len() < 84 + count * 50 {
            return Err("The STL file is shorter than its triangle count".into());
        }
        let f = |o: usize| f64::from(f32::from_le_bytes(bytes[o..o + 4].try_into().expect("4")));
        for k in 0..count {
            let o = 84 + k * 50 + 12;
            let p = |i: usize| v3(f(o + i * 12), f(o + i * 12 + 4), f(o + i * 12 + 8));
            push([p(0), p(1), p(2)]);
        }
    }
    if part.triangles.is_empty() {
        return Err("The STL file holds no triangles".into());
    }
    Ok(file_node(name, vec![part]))
}

/// Wavefront OBJ (HLIB-055): each `o` or `g` group a part; polygons fanned into triangles.
pub fn read_obj(name: &str, text: &str) -> Result<ModelNode, String> {
    let mut all: Vec<Vec3> = Vec::new();
    let mut parts: Vec<(String, Vec<[usize; 3]>)> = vec![(name.to_string(), Vec::new())];
    for (n, line) in text.lines().enumerate() {
        let mut w = line.split_whitespace();
        match w.next() {
            Some("v") => {
                let c: Vec<f64> = w.take(3).filter_map(|x| x.parse().ok()).collect();
                if c.len() != 3 {
                    return Err(format!("Line {}: a bad vertex", n + 1));
                }
                all.push(v3(c[0], c[1], c[2]));
            }
            Some("o" | "g") => {
                let g = w.collect::<Vec<_>>().join(" ");
                parts.push((g, Vec::new()));
            }
            Some("f") => {
                let idx: Result<Vec<usize>, String> = w
                    .map(|t| {
                        let i: i64 = t
                            .split('/')
                            .next()
                            .and_then(|x| x.parse().ok())
                            .ok_or_else(|| format!("Line {}: a bad face", n + 1))?;
                        // Negative indices count back from the last vertex.
                        let k = if i < 0 { all.len() as i64 + i } else { i - 1 };
                        usize::try_from(k)
                            .ok()
                            .filter(|k| *k < all.len())
                            .ok_or_else(|| format!("Line {}: a face refers to no vertex", n + 1))
                    })
                    .collect();
                let idx = idx?;
                let tris = &mut parts.last_mut().expect("a group").1;
                for k in 1..idx.len().saturating_sub(1) {
                    tris.push([idx[0], idx[k], idx[k + 1]]);
                }
            }
            _ => {}
        }
    }
    let children: Vec<ModelNode> = parts
        .into_iter()
        .filter(|(_, t)| !t.is_empty())
        .map(|(g, tris)| {
            // Each part keeps only the vertices it uses.
            let mut map = std::collections::HashMap::new();
            let mut node = ModelNode {
                name: g,
                ..ModelNode::default()
            };
            for t in tris {
                let t = t.map(|k| {
                    *map.entry(k).or_insert_with(|| {
                        node.positions.push(all[k]);
                        node.positions.len() as u32 - 1
                    })
                });
                node.triangles.push(t);
            }
            node
        })
        .collect();
    if children.is_empty() {
        return Err("The OBJ file holds no faces".into());
    }
    Ok(file_node(name, children))
}

/// A glTF mesh's triangles in file coordinates: positions and index triples.
type Triangles = (Vec<Vec3>, Vec<[u32; 3]>);

/// From the metres, y upwards, that glTF and VRML prescribe to the project's millimetres, z
/// upwards.
const FROM_METRES: Mat = [
    1000.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1000.0, 0.0, 0.0, -1000.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

fn node_matrix(n: &serde_json::Value) -> Mat {
    if let Some(m) = n["matrix"].as_array().filter(|m| m.len() == 16) {
        let mut out = [0.0; 16];
        for (k, v) in m.iter().enumerate() {
            out[k] = v.as_f64().unwrap_or(0.0);
        }
        return out;
    }
    let get = |key: &str, d: &[f64]| -> Vec<f64> {
        n[key]
            .as_array()
            .map(|a| a.iter().map(|v| v.as_f64().unwrap_or(0.0)).collect())
            .unwrap_or_else(|| d.to_vec())
    };
    let t = get("translation", &[0.0, 0.0, 0.0]);
    let q = get("rotation", &[0.0, 0.0, 0.0, 1.0]);
    let s = get("scale", &[1.0, 1.0, 1.0]);
    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    let r = [
        1.0 - 2.0 * (y * y + z * z),
        2.0 * (x * y + z * w),
        2.0 * (x * z - y * w),
        2.0 * (x * y - z * w),
        1.0 - 2.0 * (x * x + z * z),
        2.0 * (y * z + x * w),
        2.0 * (x * z + y * w),
        2.0 * (y * z - x * w),
        1.0 - 2.0 * (x * x + y * y),
    ];
    [
        r[0] * s[0],
        r[1] * s[0],
        r[2] * s[0],
        0.0,
        r[3] * s[1],
        r[4] * s[1],
        r[5] * s[1],
        0.0,
        r[6] * s[2],
        r[7] * s[2],
        r[8] * s[2],
        0.0,
        t[0],
        t[1],
        t[2],
        1.0,
    ]
}

/// glTF 2.0 (HLIB-055, HPRJ-042), as `.gltf` JSON with embedded buffers or binary `.glb`:
/// its node tree, meshes turned from the format's metres with y upwards into millimetres with
/// z upwards, node `extras` as custom properties.
pub fn read_gltf(name: &str, bytes: &[u8]) -> Result<ModelNode, String> {
    let (json, bin): (serde_json::Value, Option<&[u8]>) = if bytes.starts_with(b"glTF") {
        if bytes.len() < 20 {
            return Err("The GLB file is too short".into());
        }
        let u = |o: usize| u32::from_le_bytes(bytes[o..o + 4].try_into().expect("4")) as usize;
        let jlen = u(12);
        let json = serde_json::from_slice(bytes.get(20..20 + jlen).ok_or("A truncated GLB")?)
            .map_err(|e| e.to_string())?;
        let rest = 20 + jlen;
        let bin = (bytes.len() >= rest + 8).then(|| {
            let blen = u(rest);
            &bytes[rest + 8..(rest + 8 + blen).min(bytes.len())]
        });
        (json, bin)
    } else {
        (
            serde_json::from_slice(bytes).map_err(|e| e.to_string())?,
            None,
        )
    };
    let buffers: Vec<Vec<u8>> = json["buffers"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|b| match b["uri"].as_str() {
            Some(uri) => {
                let data = uri
                    .strip_prefix("data:")
                    .and_then(|r| r.split_once(";base64,"))
                    .map(|(_, d)| d)
                    .ok_or(
                        "The glTF file refers to external buffer files; embed them or use GLB",
                    )?;
                seized_core::base64::decode(data)
            }
            None => bin
                .map(<[u8]>::to_vec)
                .ok_or_else(|| "The GLB file has no binary chunk".to_string()),
        })
        .collect::<Result<_, _>>()?;
    let accessor = |k: usize| -> Result<(usize, usize, Vec<u8>, usize), String> {
        let a = &json["accessors"][k];
        let view = &json["bufferViews"][a["bufferView"]
            .as_u64()
            .ok_or("An accessor without a view")? as usize];
        let buf = buffers
            .get(view["buffer"].as_u64().unwrap_or(0) as usize)
            .ok_or("A view on no buffer")?;
        let start = view["byteOffset"].as_u64().unwrap_or(0) as usize
            + a["byteOffset"].as_u64().unwrap_or(0) as usize;
        let len = view["byteLength"].as_u64().unwrap_or(0) as usize;
        let stride = view["byteStride"].as_u64().unwrap_or(0) as usize;
        let data = buf
            .get(start..(start + len).min(buf.len()))
            .ok_or("A view outside its buffer")?
            .to_vec();
        Ok((
            a["count"].as_u64().unwrap_or(0) as usize,
            a["componentType"].as_u64().unwrap_or(0) as usize,
            data,
            stride,
        ))
    };
    let mesh = |m: usize, at: &Mat| -> Result<Triangles, String> {
        let mut pos = Vec::new();
        let mut tris = Vec::new();
        for p in json["meshes"][m]["primitives"]
            .as_array()
            .cloned()
            .unwrap_or_default()
        {
            if p["mode"].as_u64().unwrap_or(4) != 4 {
                continue;
            }
            let base = pos.len() as u32;
            let (count, _, data, stride) = accessor(
                p["attributes"]["POSITION"]
                    .as_u64()
                    .ok_or("A primitive without positions")? as usize,
            )?;
            let step = if stride == 0 { 12 } else { stride };
            for k in 0..count {
                let o = k * step;
                let f = |i: usize| {
                    data.get(o + i * 4..o + i * 4 + 4)
                        .map(|b| f64::from(f32::from_le_bytes(b.try_into().expect("4"))))
                        .unwrap_or(0.0)
                };
                pos.push(build::apply(at, v3(f(0), f(1), f(2))));
            }
            let idx: Vec<u32> = match p["indices"].as_u64() {
                Some(i) => {
                    let (count, ty, data, _) = accessor(i as usize)?;
                    (0..count)
                        .map(|k| match ty {
                            5121 => u32::from(data.get(k).copied().unwrap_or(0)),
                            5123 => u32::from(u16::from_le_bytes(
                                data.get(k * 2..k * 2 + 2)
                                    .and_then(|b| b.try_into().ok())
                                    .unwrap_or([0; 2]),
                            )),
                            _ => u32::from_le_bytes(
                                data.get(k * 4..k * 4 + 4)
                                    .and_then(|b| b.try_into().ok())
                                    .unwrap_or([0; 4]),
                            ),
                        })
                        .collect()
                }
                None => (0..count as u32).collect(),
            };
            for t in idx.as_chunks::<3>().0 {
                if t.iter().all(|k| (*k as usize) < count) {
                    tris.push([base + t[0], base + t[1], base + t[2]]);
                }
            }
        }
        Ok((pos, tris))
    };
    fn walk(
        json: &serde_json::Value,
        k: usize,
        parent: &Mat,
        depth: usize,
        mesh: &dyn Fn(usize, &Mat) -> Result<Triangles, String>,
    ) -> Result<ModelNode, String> {
        if depth > 64 {
            return Err("The glTF node tree is too deep".into());
        }
        let n = &json["nodes"][k];
        let at = build::mul(parent, &node_matrix(n));
        let mut node = ModelNode {
            name: n["name"].as_str().unwrap_or("").to_string(),
            ..ModelNode::default()
        };
        if let Some(extras) = n["extras"].as_object() {
            node.props = extras
                .iter()
                .map(|(k, v)| {
                    (
                        k.clone(),
                        v.as_str().map_or_else(|| v.to_string(), String::from),
                    )
                })
                .collect();
        }
        if let Some(m) = n["mesh"].as_u64() {
            let (p, t) = mesh(m as usize, &at)?;
            node.positions = p;
            node.triangles = t;
            if node.name.is_empty() {
                node.name = json["meshes"][m as usize]["name"]
                    .as_str()
                    .unwrap_or("")
                    .to_string();
            }
        }
        for c in n["children"].as_array().cloned().unwrap_or_default() {
            node.children.push(walk(
                json,
                c.as_u64().ok_or("A bad child")? as usize,
                &at,
                depth + 1,
                mesh,
            )?);
        }
        Ok(node)
    }
    let scene = json["scene"].as_u64().unwrap_or(0) as usize;
    let roots: Vec<usize> = json["scenes"][scene]["nodes"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_u64())
                .map(|v| v as usize)
                .collect()
        })
        .unwrap_or_default();
    let children = roots
        .into_iter()
        .map(|k| walk(&json, k, &FROM_METRES, 0, &mesh))
        .collect::<Result<Vec<_>, _>>()?;
    let file = file_node(name, children);
    if file.parts().is_empty() {
        return Err("The glTF file holds no triangle meshes".into());
    }
    Ok(file)
}

/// STEP through ADR-0120's import, as a tree (HLIB-055): the file node, the assemblies and
/// parts of its product structure with their custom properties, one part per solid unless
/// `o` joins them, its reference objects; and the faces that could not be read.
pub fn read_step(
    name: &str,
    text: &str,
    o: &ReadOptions,
) -> Result<(ModelNode, Vec<String>), String> {
    let settings = crate::step::Settings {
        separate: true,
        detail: o.detail,
        surfaces: o.surfaces,
        ..crate::step::Settings::default()
    };
    let imp = crate::step::import(text, &settings)?;
    let mut bodies: Vec<Vec<ModelNode>> = vec![Vec::new(); imp.nodes.len()];
    let mut loose = Vec::new();
    for it in imp.items {
        let mesh = it.model.to_mesh(&it.placement, [1.0; 4]);
        let mut name = it.name;
        // A body without a name of its own came with its product's, as a surface did.
        let of_product = it.node.is_some_and(|n| imp.nodes[n].name == name);
        if it.surface && (name.is_empty() || of_product) {
            name.clone_from(&o.surface);
        } else if name.is_empty() {
            name.clone_from(&o.solid);
        }
        let body = ModelNode {
            name,
            positions: mesh.positions,
            triangles: mesh.triangles,
            ..ModelNode::default()
        };
        match it.node {
            Some(n) => bodies[n].push(body),
            None => loose.push(body),
        }
    }
    let mut aids: Vec<Vec<ModelNode>> = vec![Vec::new(); imp.nodes.len()];
    for a in imp.aids {
        let (kind, size, name) = if a.plane {
            (AidKind::Plane, o.planes, "Plane")
        } else {
            let k = AidKind::CoordinateSystem;
            (k, o.coordinate_systems, "Coordinate system")
        };
        let (Some(size), Some(node)) = (size, a.node) else {
            continue;
        };
        let aid = Aid {
            kind,
            at: a.at,
            size,
        };
        let mesh = aid.mesh();
        aids[node].push(ModelNode {
            name: if a.name.is_empty() {
                name.into()
            } else {
                a.name
            },
            positions: mesh.positions,
            triangles: mesh.triangles,
            aid: Some(aid),
            ..ModelNode::default()
        });
    }
    // Children come after their parents, so each node is whole when it joins its parent.
    let mut below: Vec<Vec<ModelNode>> = vec![Vec::new(); imp.nodes.len()];
    let mut top = Vec::new();
    for (k, n) in imp.nodes.into_iter().enumerate().rev() {
        let mut inner = std::mem::take(&mut bodies[k]);
        if o.split_bodies {
            number_bodies(&mut inner, &n.name, &o.solid);
        } else if inner.len() > 1 {
            inner = vec![joined(inner, &n.name)];
        }
        inner.append(&mut aids[k]);
        below[k].reverse();
        inner.append(&mut below[k]);
        let node = match inner.len() {
            // A product none of whose geometry could be read.
            0 => continue,
            // A part of one body is that body, by the product's name.
            1 if inner[0].is_part() && inner[0].aid.is_none() => {
                let mut body = inner.remove(0);
                if !n.name.is_empty() && imp.assembly {
                    body.name = n.name;
                }
                body.props = n.props;
                body
            }
            _ => ModelNode {
                name: n.name,
                props: n.props,
                children: inner,
                ..ModelNode::default()
            },
        };
        match n.parent {
            Some(p) => below[p].push(node),
            None => top.push(node),
        }
    }
    top.reverse();
    top.extend(loose);
    Ok((file_node(name, top), imp.missing))
}

/// Numbers the `bodies` of product `product` that have no name to tell them apart by: Solid:1,
/// Solid:2 (HLIB-069).
fn number_bodies(bodies: &mut [ModelNode], product: &str, solid: &str) {
    let names: Vec<String> = bodies.iter().map(|b| b.name.clone()).collect();
    let mut n = std::collections::HashMap::new();
    for b in bodies {
        let own = b.name != product && names.iter().filter(|x| **x == b.name).count() == 1;
        if names.len() == 1 || own {
            continue;
        }
        let base = if b.name == product {
            solid.to_string()
        } else {
            b.name.clone()
        };
        let k: &mut usize = n.entry(base.clone()).or_default();
        *k += 1;
        b.name = format!("{base}:{k}");
    }
}

/// The bodies of one part as one, named after the product.
fn joined(bodies: Vec<ModelNode>, product: &str) -> ModelNode {
    let mut bodies = bodies.into_iter();
    let mut all = bodies.next().unwrap_or_default();
    if !product.is_empty() {
        all.name = product.to_string();
    }
    for b in bodies {
        let first = all.positions.len() as u32;
        all.positions.extend(b.positions);
        all.triangles
            .extend(b.triangles.iter().map(|t| t.map(|k| k + first)));
    }
    all
}

/// Gives the nodes the file leaves without a name one.
fn name_nodes(n: &mut ModelNode, o: &ReadOptions) {
    if n.name.trim().is_empty() {
        n.name
            .clone_from(if n.is_part() { &o.solid } else { &o.product });
    }
    n.children.iter_mut().for_each(|c| name_nodes(c, o));
}

/// For each solid the one before it whose shape it repeats, and how that one is moved onto it;
/// `None` for the first of a shape (HLIB-069: each geometry written once and referred to).
pub(crate) fn repeats(solids: &[Solid]) -> Vec<Option<(usize, Rigid)>> {
    use std::hash::{Hash, Hasher};
    // A frame of the shape's own: its first corner that is one, and how large it is.
    let frame = |s: &Solid| {
        let size = s
            .bounds()
            .map_or(1.0, |(lo, hi)| (hi - lo).length())
            .max(1e-9);
        s.triangles.iter().enumerate().find_map(|(k, t)| {
            let [a, b, c] = t.map(|i| s.positions[i as usize]);
            let (x, n) = (b - a, (b - a).cross(c - a));
            // A sliver's direction says little, and an error in it grows over the shape.
            (n.length() > size * size * 1e-4).then(|| {
                let (x, z) = (x.normalized(), n.normalized());
                (k, Rigid::from_frame(a, x, z.cross(x), z), size)
            })
        })
    };
    let mut out: Vec<Option<(usize, Rigid)>> = Vec::with_capacity(solids.len());
    let mut firsts: std::collections::HashMap<u64, Vec<(usize, Rigid)>> = Default::default();
    for (k, s) in solids.iter().enumerate() {
        let Some((corner, at, size)) = frame(s) else {
            out.push(None);
            continue;
        };
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (s.positions.len(), corner, &s.triangles).hash(&mut h);
        let same = firsts.entry(h.finish()).or_default();
        let found = same.iter().find_map(|(f, from)| {
            let t = at.then_inner(&from.inverse());
            let first = &solids[*f];
            let fits = first.triangles == s.triangles
                && first
                    .positions
                    .iter()
                    .zip(&s.positions)
                    .all(|(a, b)| (t.apply(*a) - *b).length() < size * 1e-6);
            fits.then_some((*f, t))
        });
        if found.is_none() {
            same.push((k, at));
        }
        out.push(found);
    }
    out
}

/// Reads a 3D model file by its extension (HLIB-055, HPRJ-042): its tree, and the faces of a
/// STEP file that could not be read and are missing in it.
pub fn read(path: &std::path::Path, o: &ReadOptions) -> Result<(ModelNode, Vec<String>), String> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if let Some(msg) = refused(&ext) {
        return Err(msg);
    }
    let name = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    let whole = |node| (node, Vec::new());
    let (mut node, missing) = match ext.as_str() {
        "stl" => read_stl(&name, &bytes).map(whole),
        "obj" => read_obj(&name, &text(&bytes)).map(whole),
        "gltf" | "glb" => read_gltf(&name, &bytes).map(whole),
        "3mf" => three_mf::read(&name, &bytes).map(whole),
        "3ds" => three_ds::read(&name, &bytes).map(whole),
        "dxf" => dxf3d::read(&name, &bytes),
        "dae" => collada::read(&name, &text(&bytes)).map(whole),
        "wrl" | "vrml" => vrml::read(&name, &text(&unpacked(bytes, &["wrl"])?), o.vrml_unit),
        "stp" | "step" => read_step(&name, &text(&bytes), o),
        "stpz" => read_step(&name, &text(&unpacked(bytes, &["stp", "step", "p21"])?), o),
        "ifc" => crate::ifc_import::read(&name, &text(&bytes)),
        "ifczip" => crate::ifc_import::read(&name, &text(&unpacked(bytes, &["ifc"])?)),
        "igs" | "iges" => crate::iges::read(&name, &text(&bytes)),
        other => Err(format!(
            "{other} files are not 3D models Seized Schematic reads"
        )),
    }?;
    if node.parts().is_empty() {
        return Err(match missing.first() {
            Some(why) => format!("The file holds no bodies that can be read: {why}"),
            None => "The file holds no bodies".into(),
        });
    }
    name_nodes(&mut node, o);
    Ok((node, missing))
}

/// The file with one of `extensions` packed in `bytes` with ZIP, or the one packed with gzip;
/// `bytes` themselves when they are not packed.
fn unpacked(bytes: Vec<u8>, extensions: &[&str]) -> Result<Vec<u8>, String> {
    if bytes.starts_with(b"PK") {
        return crate::list_file::unzip(&bytes)?
            .into_iter()
            .find(|(n, _)| {
                let n = n.to_ascii_lowercase();
                extensions.iter().any(|e| n.ends_with(&format!(".{e}")))
            })
            .map(|(_, b)| b)
            .ok_or_else(|| format!("The archive holds no {} file", extensions[0]));
    }
    if bytes.starts_with(&[0x1f, 0x8b]) {
        return crate::list_file::gunzip(&bytes);
    }
    Ok(bytes)
}

/// Seconds since 1970 (UTC).
fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// Writes `solids` to a 3D model file by its extension (HLIB-055, HPRJ-041): STEP,
/// also compressed, 3MF, IGES, glTF, binary STL, OBJ, or VRML with its ID
/// side file.
pub fn write(
    path: &std::path::Path,
    name: &str,
    solids: &[Solid],
    o: &WriteOptions,
) -> Result<(), String> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if let Some(msg) = refused(&ext) {
        return Err(msg);
    }
    if solids.is_empty() {
        return Err("There is nothing to export".into());
    }
    let put = |p: &std::path::Path, bytes: &[u8]| {
        std::fs::write(p, bytes).map_err(|e| format!("{}: {e}", p.display()))
    };
    match ext.as_str() {
        "stp" | "step" => put(
            path,
            crate::export3d::step(name, solids, &[], o.step, o.shared).as_bytes(),
        ),
        "gltf" => put(
            path,
            crate::export3d::gltf(name, solids, o.shared).as_bytes(),
        ),
        "stpz" => {
            // The one file inside has the archive's name (CAx-IF, STEP file compression).
            let inner = path.with_extension("stp");
            let inner = inner.file_name().unwrap_or_default().to_string_lossy();
            let step = crate::export3d::step(name, solids, &[], o.step, o.shared);
            put(path, &crate::list_file::zip(&[(&inner, step.into_bytes())]))
        }
        "3mf" => put(path, &three_mf::write(name, solids)),
        "igs" | "iges" => put(path, crate::iges::write(name, solids, now()).as_bytes()),
        "stl" => put(path, &stl(name, solids)),
        "obj" => put(path, obj(name, solids).as_bytes()),
        "wrl" | "vrml" => {
            let (wrl, wri) = crate::export3d::vrml(solids);
            put(&path.with_extension("wri"), wri.as_bytes())?;
            put(path, wrl.as_bytes())
        }
        other => Err(format!(
            "{other} is not a 3D format Seized Schematic writes: use STEP, 3MF, glTF, IGES, \
             STL, OBJ or VRML"
        )),
    }
}
