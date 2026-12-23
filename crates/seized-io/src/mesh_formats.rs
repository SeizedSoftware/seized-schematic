//! Mesh exchange formats for library windows and harness 3D documents (T10.22, ADR-0161;
//! spec HLIB-055, HPRJ-041, HPRJ-042): binary STL out and STL (binary or ASCII), Wavefront OBJ
//! and glTF 2.0 in, each read into one tree of nodes; and the formats refused by name.

use std::fmt::Write as _;

use seized_core::export3d::{ModelNode, Solid};
use seized_geom::view3d::{Vec3, v3};

/// The formats the spec names that Seized Schematic does not read or write: no public
/// specification, or no reader without a large native dependency (ADR-0161).
const REFUSED: &[(&str, &str)] = &[
    ("3mf", "3MF"),
    ("sab", "ACIS"),
    ("sat", "ACIS"),
    ("igs", "IGES"),
    ("iges", "IGES"),
    ("jt", "JT"),
    ("x_t", "Parasolid"),
    ("x_b", "Parasolid"),
    ("prc", "PRC"),
    ("u3d", "Universal 3D"),
    ("dwg", "AutoCAD 3D"),
    ("3ds", "3D Studio"),
    ("ipt", "Inventor"),
    ("iam", "Inventor"),
    ("catpart", "CATIA"),
    ("catproduct", "CATIA"),
    ("3dxml", "CATIA 3DXML"),
    ("dae", "Collada"),
    ("prt", "Creo / NX"),
    ("asm", "Creo"),
    ("rvt", "Revit"),
    ("3dm", "Rhino"),
    ("par", "Solid Edge"),
    ("psm", "Solid Edge"),
    ("sldprt", "SolidWorks"),
    ("sldasm", "SolidWorks"),
    ("ifc", "IFC (import)"),
    ("stpx", "STEP/XML"),
    ("stpz", "compressed STEP"),
];

/// The message refusing a file of extension `ext`, if it is one of the refused formats.
pub fn refused(ext: &str) -> Option<String> {
    let e = ext.trim_start_matches('.').to_ascii_lowercase();
    REFUSED.iter().find(|(x, _)| *x == e).map(|(_, f)| {
        format!(
            "{f} files are not supported: the format has no public specification Seized \
             Schematic can read or write"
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

fn file_node(name: &str, children: Vec<ModelNode>) -> ModelNode {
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

/// A glTF node's transform as a column-major 4 × 4 matrix.
type Mat = [f64; 16];

/// A glTF mesh's triangles in file coordinates: positions and index triples.
type Triangles = (Vec<Vec3>, Vec<[u32; 3]>);

/// From glTF's metres, y upwards, to the project's millimetres, z upwards.
const FROM_GLTF: Mat = [
    1000.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1000.0, 0.0, 0.0, -1000.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

fn mat_mul(a: &Mat, b: &Mat) -> Mat {
    let mut m = [0.0; 16];
    for c in 0..4 {
        for r in 0..4 {
            m[c * 4 + r] = (0..4).map(|k| a[k * 4 + r] * b[c * 4 + k]).sum();
        }
    }
    m
}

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

fn apply(m: &Mat, p: Vec3) -> Vec3 {
    v3(
        m[0] * p.x + m[4] * p.y + m[8] * p.z + m[12],
        m[1] * p.x + m[5] * p.y + m[9] * p.z + m[13],
        m[2] * p.x + m[6] * p.y + m[10] * p.z + m[14],
    )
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
                pos.push(apply(at, v3(f(0), f(1), f(2))));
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
        let at = mat_mul(parent, &node_matrix(n));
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
        .map(|k| walk(&json, k, &FROM_GLTF, 0, &mesh))
        .collect::<Result<Vec<_>, _>>()?;
    let file = file_node(name, children);
    if file.parts().is_empty() {
        return Err("The glTF file holds no triangle meshes".into());
    }
    Ok(file)
}

/// STEP through ADR-0120's import, as a tree (HLIB-055): the file node, the assemblies and
/// parts of its product structure with their custom properties, and one part per solid (the
/// bodies stay apart, as ADR-0161's round trip needs); and the faces that could not be read.
pub fn read_step(name: &str, text: &str) -> Result<(ModelNode, Vec<String>), String> {
    let settings = crate::step::Settings {
        separate: true,
        ..crate::step::Settings::default()
    };
    let imp = crate::step::import(text, &settings)?;
    let mut bodies: Vec<Vec<ModelNode>> = vec![Vec::new(); imp.nodes.len()];
    let mut loose = Vec::new();
    for it in imp.items {
        let mesh = it.model.to_mesh(&it.placement, [1.0; 4]);
        let body = ModelNode {
            name: it.name,
            positions: mesh.positions,
            triangles: mesh.triangles,
            ..ModelNode::default()
        };
        match it.node {
            Some(n) => bodies[n].push(body),
            None => loose.push(body),
        }
    }
    // Children come after their parents, so each node is whole when it joins its parent.
    let mut below: Vec<Vec<ModelNode>> = vec![Vec::new(); imp.nodes.len()];
    let mut top = Vec::new();
    for (k, n) in imp.nodes.into_iter().enumerate().rev() {
        let mut inner = std::mem::take(&mut bodies[k]);
        below[k].reverse();
        inner.append(&mut below[k]);
        let node = match inner.len() {
            // A product none of whose geometry could be read.
            0 => continue,
            // A part of one body is that body, by the product's name.
            1 if inner[0].is_part() => {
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

/// Reads a 3D model file by its extension (HLIB-055, HPRJ-042): its tree, and the faces of a
/// STEP file that could not be read and are missing in it.
pub fn read(path: &std::path::Path) -> Result<(ModelNode, Vec<String>), String> {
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
    let node = match ext.as_str() {
        "stl" => read_stl(&name, &bytes),
        "obj" => read_obj(&name, &String::from_utf8_lossy(&bytes)),
        "gltf" | "glb" => read_gltf(&name, &bytes),
        "stp" | "step" => return read_step(&name, &String::from_utf8_lossy(&bytes)),
        other => Err(format!(
            "{other} files are not 3D models Seized Schematic reads"
        )),
    }?;
    Ok((node, Vec::new()))
}

/// Writes `solids` to a 3D model file by its extension (HLIB-055, HPRJ-041): STEP (in
/// protocol `ap`), glTF, binary STL, OBJ, or VRML with its ID side file.
pub fn write(
    path: &std::path::Path,
    name: &str,
    solids: &[Solid],
    ap: seized_core::export3d::StepVersion,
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
            crate::export3d::step(name, solids, &[], ap).as_bytes(),
        ),
        "gltf" => put(path, crate::export3d::gltf(name, solids).as_bytes()),
        "stl" => put(path, &stl(name, solids)),
        "obj" => put(path, obj(name, solids).as_bytes()),
        "wrl" | "vrml" => {
            let (wrl, wri) = crate::export3d::vrml(solids);
            put(&path.with_extension("wri"), wri.as_bytes())?;
            put(path, wrl.as_bytes())
        }
        other => Err(format!(
            "{other} is not a 3D format Seized Schematic writes: use STEP, glTF, STL, OBJ or VRML"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube() -> Solid {
        let m =
            seized_geom::view3d::Mesh::cuboid(v3(0.0, 0.0, 0.0), v3(10.0, 20.0, 30.0), [1.0; 4]);
        Solid {
            item: None,
            name: "Body 1".into(),
            device_tag: String::new(),
            part: String::new(),
            enclosure: false,
            positions: m.positions,
            triangles: m.triangles,
        }
    }

    fn bounds(n: &ModelNode) -> (Vec3, Vec3) {
        let ps: Vec<Vec3> = n.parts().iter().flat_map(|p| p.positions.clone()).collect();
        ps.iter().fold((ps[0], ps[0]), |(lo, hi), p| {
            (
                v3(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z)),
                v3(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z)),
            )
        })
    }

    #[test]
    fn stl_obj_and_gltf_round_trip_and_stl_has_no_tree() {
        let s = [cube()];
        // T10.22 AC: an STL import has no tree structure.
        let n = read_stl("Box", &stl("Box", &s)).unwrap();
        assert_eq!(n.children.len(), 1);
        assert!(n.children[0].children.is_empty());
        assert_eq!(n.parts()[0].triangles.len(), 12);
        assert_eq!(bounds(&n).1, v3(10.0, 20.0, 30.0));
        let ascii = "solid x\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid x\n";
        assert_eq!(
            read_stl("A", ascii.as_bytes()).unwrap().parts()[0]
                .triangles
                .len(),
            1
        );
        // OBJ keeps its objects.
        let n = read_obj("Box", &obj("Box", &[cube(), cube()])).unwrap();
        assert_eq!(n.children.len(), 2);
        assert_eq!(n.children[0].name, "Body_1");
        let quad = "v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nf -4 -3 -2 -1\n";
        assert_eq!(read_obj("Q", quad).unwrap().parts()[0].triangles.len(), 2);
        assert!(read_obj("Q", "f 1 2 3\n").is_err());
        // glTF from ADR-0143's writer, with a node translation and extras.
        let text = crate::export3d::gltf("Box", &s);
        let n = read_gltf("Box", text.as_bytes()).unwrap();
        assert_eq!(n.parts().len(), 1);
        assert_eq!(bounds(&n).1, v3(10.0, 20.0, 30.0));
        let mut j: serde_json::Value = serde_json::from_str(&text).unwrap();
        // A node of another program: metres, y upwards.
        let node = j["nodes"][0].as_object_mut().unwrap();
        node.remove("matrix");
        j["nodes"][0]["translation"] = serde_json::json!([0.0, 2.0, 0.0]);
        j["nodes"][0]["extras"] = serde_json::json!({"Supplier": "ACME"});
        let n = read_gltf("Box", j.to_string().as_bytes()).unwrap();
        assert_eq!(bounds(&n).0, v3(0.0, -30000.0, 2000.0));
        assert_eq!(bounds(&n).1, v3(10000.0, 0.0, 22000.0));
        assert_eq!(
            n.children[0].props,
            vec![("Supplier".to_string(), "ACME".to_string())]
        );
        j["buffers"][0]["uri"] = serde_json::json!("box.bin");
        assert!(read_gltf("Box", j.to_string().as_bytes()).is_err());
    }

    #[test]
    fn files_are_written_by_extension_and_read_back() {
        let tmp = tempfile::tempdir().unwrap();
        for ext in ["step", "gltf", "obj"] {
            let p = tmp.path().join(format!("box.{ext}"));
            write(
                &p,
                "Box",
                &[cube(), cube()],
                seized_core::export3d::StepVersion::Ap242,
            )
            .unwrap();
            let (n, missing) = read(&p).unwrap();
            assert!(missing.is_empty(), "{missing:?}");
            assert_eq!(n.parts().len(), 2, "{ext}");
        }
        // STL has no structure: one part.
        let p = tmp.path().join("box.stl");
        write(
            &p,
            "Box",
            &[cube(), cube()],
            seized_core::export3d::StepVersion::Ap242,
        )
        .unwrap();
        assert_eq!(read(&p).unwrap().0.parts().len(), 1);
        let p = tmp.path().join("box.wrl");
        write(
            &p,
            "Box",
            &[cube()],
            seized_core::export3d::StepVersion::Ap242,
        )
        .unwrap();
        assert!(p.with_extension("wri").exists());
        assert!(
            write(
                &tmp.path().join("box.jt"),
                "Box",
                &[cube()],
                Default::default()
            )
            .is_err()
        );
        assert!(write(&tmp.path().join("box.stl"), "Box", &[], Default::default()).is_err());
    }

    #[test]
    fn a_step_assembly_keeps_its_structure_and_custom_properties() {
        let text = include_str!("../tests/data/step/assembly.step");
        // A custom property of the first part, as CAD systems write one.
        let part = text
            .lines()
            .rfind(|l| l.contains("PRODUCT_DEFINITION('"))
            .and_then(|l| l.split('=').next())
            .unwrap()
            .trim();
        let added = format!(
            "#900001=PROPERTY_DEFINITION('user defined attribute','',{part});\n\
             #900002=DESCRIPTIVE_REPRESENTATION_ITEM('Material','PA66');\n\
             #900003=REPRESENTATION('',(#900002),$);\n\
             #900004=PROPERTY_DEFINITION_REPRESENTATION(#900001,#900003);\nENDSEC;\nEND-ISO"
        );
        let text = text.replacen("ENDSEC;\nEND-ISO", &added, 1);
        let (file, missing) = read_step("asm", &text).unwrap();
        assert!(missing.is_empty(), "{missing:?}");
        fn list(n: &ModelNode, depth: usize, out: &mut Vec<(usize, String, usize)>) {
            out.push((depth, n.name.clone(), n.props.len()));
            for c in &n.children {
                list(c, depth + 1, out);
            }
        }
        let mut out = Vec::new();
        list(&file, 0, &mut out);
        let row = |d: usize, n: &str, p: usize| (d, n.to_string(), p);
        assert_eq!(
            out,
            [
                row(0, "asm", 0),
                row(1, "Rail assembly", 0),
                row(2, "Pin", 1),
                row(2, "Pin", 1)
            ]
        );
        let pin = &file.children[0].children[0];
        assert_eq!(pin.props, [("Material".to_string(), "PA66".to_string())]);
    }

    #[test]
    fn proprietary_formats_are_refused_by_name() {
        let m = refused("SLDPRT").unwrap();
        assert!(m.contains("SolidWorks") && m.contains("no public specification"));
        assert!(refused("stl").is_none());
    }
}
