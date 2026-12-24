//! 3D export writers (T8.29, ADR-0143, ADR-0246; spec P3D-047): STEP as a faceted planar B-rep
//! our own import reads back, VRML 97 with its ID side file, IFC 2x3, 4 and 4.3 (in `ifc`), and
//! glTF 2.0 with an embedded buffer, all from the same solids.

use std::collections::HashMap;
use std::fmt::Write as _;

use seized_core::export3d::{Curve, Solid, StepVersion};
use seized_geom::model3d::Rigid;
use seized_geom::view3d::{Vec3, v3};

use crate::mesh_formats::build::{self, Mat};

mod ifc;

pub use ifc::{Building, ifc};

fn n(x: f64) -> String {
    // STEP and IFC reals need a decimal point.
    let t = format!("{x:.6}");
    let t = t.trim_end_matches('0');
    if t.ends_with('.') {
        format!("{t}0")
    } else {
        t.to_string()
    }
}

/// `s` as the inside of a Part 21 string: quotes and backslashes doubled, and everything
/// outside printable ASCII as the UTF-16 escape `\X2\…\X0\`. Readers take the raw UTF-8 some
/// programs write as one character per byte.
fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut wide = false;
    for c in s.chars() {
        let plain = matches!(c, ' '..='~');
        if wide && plain {
            out.push_str("\\X0\\");
        } else if !wide && !plain {
            out.push_str("\\X2\\");
        }
        wide = !plain;
        match c {
            '\\' => out.push_str("\\\\"),
            '\'' => out.push_str("''"),
            c if plain => out.push(c),
            c => {
                for unit in c.encode_utf16(&mut [0; 2]) {
                    let _ = write!(out, "{unit:04X}");
                }
            }
        }
    }
    if wide {
        out.push_str("\\X0\\");
    }
    out
}

/// For each of `positions` the first one written with the same coordinates. A model has a
/// vertex per face at a sharp edge, for its normals; faces that do not share theirs in the
/// file are loose sheets to the reader, not a solid.
fn welded(positions: &[Vec3]) -> Vec<u32> {
    let mut first: HashMap<[i64; 3], u32> = HashMap::new();
    positions
        .iter()
        .zip(0..)
        .map(|(p, k)| {
            let written = [p.x, p.y, p.z].map(|x| (x * 1e6).round() as i64);
            *first.entry(written).or_insert(k)
        })
        .collect()
}

fn triple(v: Vec3) -> String {
    format!("({},{},{})", n(v.x), n(v.y), n(v.z))
}

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    Vec3 {
        x: a.x - b.x,
        y: a.y - b.y,
        z: a.z - b.z,
    }
}

/// The application context, the protocol definition's status, name and year, and the file
/// schema of `version` (P3D-047, ADR-0161).
fn step_header(
    version: StepVersion,
) -> (&'static str, &'static str, &'static str, u32, &'static str) {
    let ap214 = "core data for automotive mechanical design processes";
    match version {
        StepVersion::Ap203 => (
            "configuration controlled 3D designs of mechanical parts and assemblies",
            "international standard",
            "config_control_design",
            1994,
            "CONFIG_CONTROL_DESIGN",
        ),
        StepVersion::Ap214Cd => (
            ap214,
            "committee draft",
            "automotive_design",
            1997,
            "AUTOMOTIVE_DESIGN_CC2 { 1 2 10303 214 -1 1 5 4 }",
        ),
        StepVersion::Ap214Dis => (
            ap214,
            "draft international standard",
            "automotive_design",
            1998,
            "AUTOMOTIVE_DESIGN { 1 2 10303 214 0 1 1 1 }",
        ),
        StepVersion::Ap214Is => (
            ap214,
            "international standard",
            "automotive_design",
            2000,
            "AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }",
        ),
        StepVersion::Ap242 => (
            "managed model based 3d engineering",
            "international standard",
            "ap242_managed_model_based_3d_engineering",
            2014,
            "AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF { 1 0 10303 442 1 1 4 }",
        ),
    }
}

/// The STEP file of `solids` and `curves` (P3D-047, HLIB-055) in `version`: one product named
/// `name`, each solid a manifold solid B-rep of planar triangular faces sharing their
/// vertices and edges, the curves as polylines in a wireframe representation of its own. With
/// `shared` a solid repeating another's shape refers to it as a mapped item (HLIB-069).
pub fn step(
    name: &str,
    solids: &[Solid],
    curves: &[Curve],
    version: StepVersion,
    shared: bool,
) -> String {
    let (context, status, protocol, year, schema) = step_header(version);
    let mut d = String::new();
    let mut id = 0usize;
    let mut next = |d: &mut String, entity: String| -> usize {
        id += 1;
        let _ = writeln!(d, "#{id} = {entity};");
        id
    };
    let app = next(&mut d, format!("APPLICATION_CONTEXT('{context}')"));
    next(
        &mut d,
        format!("APPLICATION_PROTOCOL_DEFINITION('{status}','{protocol}',{year},#{app})"),
    );
    // Context with millimetres.
    // The context (#3) refers forward to the units #4…#6 and the uncertainty #7.
    let mm = 4;
    let ctx = next(
        &mut d,
        format!(
            "( GEOMETRIC_REPRESENTATION_CONTEXT(3) GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{})) GLOBAL_UNIT_ASSIGNED_CONTEXT((#{mm},#{},#{})) REPRESENTATION_CONTEXT('Context3D','3D Context') )",
            mm + 3,
            mm + 1,
            mm + 2
        ),
    );
    next(
        &mut d,
        "( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.) )".into(),
    );
    next(
        &mut d,
        "( NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.) )".into(),
    );
    next(
        &mut d,
        "( NAMED_UNIT(*) SI_UNIT($,.STERADIAN.) SOLID_ANGLE_UNIT() )".into(),
    );
    next(
        &mut d,
        format!(
            "UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-06),#{mm},'distance_accuracy_value','confusion accuracy')"
        ),
    );
    let pctx = next(&mut d, format!("PRODUCT_CONTEXT('',#{app},'mechanical')"));
    let product = next(
        &mut d,
        format!("PRODUCT('{0}','{0}','',(#{pctx}))", esc(name)),
    );
    let formation = next(
        &mut d,
        format!("PRODUCT_DEFINITION_FORMATION('','',#{product})"),
    );
    let dctx = next(
        &mut d,
        format!("PRODUCT_DEFINITION_CONTEXT('part definition',#{app},'design')"),
    );
    let def = next(
        &mut d,
        format!("PRODUCT_DEFINITION('design','',#{formation},#{dctx})"),
    );
    let shape = next(&mut d, format!("PRODUCT_DEFINITION_SHAPE('','',#{def})"));
    let o = next(&mut d, "CARTESIAN_POINT('',(0.0,0.0,0.0))".into());
    let z = next(&mut d, "DIRECTION('',(0.0,0.0,1.0))".into());
    let x = next(&mut d, "DIRECTION('',(1.0,0.0,0.0))".into());
    let origin = next(&mut d, format!("AXIS2_PLACEMENT_3D('',#{o},#{z},#{x})"));
    let mut items = vec![origin];
    let repeated = if shared {
        crate::mesh_formats::repeats(solids)
    } else {
        vec![None; solids.len()]
    };
    // A shape others repeat gets a representation of its own, which they and it map.
    let mut maps: HashMap<usize, usize> = HashMap::new();
    for (k, s) in solids.iter().enumerate() {
        if let Some((first, at)) = &repeated[k]
            && let Some(map) = maps.get(first)
        {
            let axis = |v: Vec3| at.apply_direction(v);
            let place = [
                format!("CARTESIAN_POINT('',{})", triple(at.translation)),
                format!("DIRECTION('',{})", triple(axis(v3(0.0, 0.0, 1.0)))),
                format!("DIRECTION('',{})", triple(axis(v3(1.0, 0.0, 0.0)))),
            ]
            .map(|e| next(&mut d, e));
            let [o, z, x] = place;
            let to = next(&mut d, format!("AXIS2_PLACEMENT_3D('',#{o},#{z},#{x})"));
            items.push(next(
                &mut d,
                format!("MAPPED_ITEM('{}',#{map},#{to})", esc(&s.name)),
            ));
            continue;
        }
        // Shared vertices and edges, as a closed faceted solid needs.
        let mut vertex: HashMap<u32, (usize, usize)> = HashMap::new();
        let mut edges: HashMap<(u32, u32), usize> = HashMap::new();
        let mut faces = Vec::new();
        let same = welded(&s.positions);
        for tri in &s.triangles {
            let tri = &tri.map(|i| same[i as usize]);
            let (a, b, c) = (
                s.positions[tri[0] as usize],
                s.positions[tri[1] as usize],
                s.positions[tri[2] as usize],
            );
            let nrm = sub(b, a).cross(sub(c, a));
            let len = nrm.length();
            if len < 1e-12 {
                continue;
            }
            let mut oriented = Vec::new();
            for k in 0..3 {
                let (i, j) = (tri[k], tri[(k + 1) % 3]);
                for v in [i, j] {
                    if let std::collections::hash_map::Entry::Vacant(e) = vertex.entry(v) {
                        let p = s.positions[v as usize];
                        let cp = next(
                            &mut d,
                            format!("CARTESIAN_POINT('',({},{},{}))", n(p.x), n(p.y), n(p.z)),
                        );
                        let vp = next(&mut d, format!("VERTEX_POINT('',#{cp})"));
                        e.insert((cp, vp));
                    }
                }
                let key = (i.min(j), i.max(j));
                let edge = match edges.get(&key) {
                    Some(e) => *e,
                    None => {
                        let (pa, pb) = (s.positions[key.0 as usize], s.positions[key.1 as usize]);
                        let dv = sub(pb, pa);
                        let l = dv.length().max(1e-12);
                        let dir = next(
                            &mut d,
                            format!(
                                "DIRECTION('',({},{},{}))",
                                n(dv.x / l),
                                n(dv.y / l),
                                n(dv.z / l)
                            ),
                        );
                        let vec = next(&mut d, format!("VECTOR('',#{dir},{})", n(l)));
                        let line = next(&mut d, format!("LINE('',#{},#{vec})", vertex[&key.0].0));
                        let e = next(
                            &mut d,
                            format!(
                                "EDGE_CURVE('',#{},#{},#{line},.T.)",
                                vertex[&key.0].1, vertex[&key.1].1
                            ),
                        );
                        edges.insert(key, e);
                        e
                    }
                };
                let same = i == key.0;
                oriented.push(next(
                    &mut d,
                    format!(
                        "ORIENTED_EDGE('',*,*,#{edge},{})",
                        if same { ".T." } else { ".F." }
                    ),
                ));
            }
            let lp = next(
                &mut d,
                format!(
                    "EDGE_LOOP('',({}))",
                    oriented
                        .iter()
                        .map(|e| format!("#{e}"))
                        .collect::<Vec<_>>()
                        .join(",")
                ),
            );
            let bound = next(&mut d, format!("FACE_OUTER_BOUND('',#{lp},.T.)"));
            let ab = sub(b, a);
            let abl = ab.length().max(1e-12);
            let pn = next(
                &mut d,
                format!(
                    "DIRECTION('',({},{},{}))",
                    n(nrm.x / len),
                    n(nrm.y / len),
                    n(nrm.z / len)
                ),
            );
            let px = next(
                &mut d,
                format!(
                    "DIRECTION('',({},{},{}))",
                    n(ab.x / abl),
                    n(ab.y / abl),
                    n(ab.z / abl)
                ),
            );
            let pp = next(
                &mut d,
                format!("AXIS2_PLACEMENT_3D('',#{},#{pn},#{px})", vertex[&tri[0]].0),
            );
            let plane = next(&mut d, format!("PLANE('',#{pp})"));
            faces.push(next(
                &mut d,
                format!("ADVANCED_FACE('',(#{bound}),#{plane},.T.)"),
            ));
        }
        if faces.is_empty() {
            continue;
        }
        let shell = next(
            &mut d,
            format!(
                "CLOSED_SHELL('',({}))",
                faces
                    .iter()
                    .map(|f| format!("#{f}"))
                    .collect::<Vec<_>>()
                    .join(",")
            ),
        );
        let brep = next(
            &mut d,
            format!("MANIFOLD_SOLID_BREP('{}',#{shell})", esc(&s.name)),
        );
        if !repeated.iter().flatten().any(|(first, _)| *first == k) {
            items.push(brep);
            continue;
        }
        let own = next(
            &mut d,
            format!("ADVANCED_BREP_SHAPE_REPRESENTATION('',(#{origin},#{brep}),#{ctx})"),
        );
        let map = next(&mut d, format!("REPRESENTATION_MAP(#{origin},#{own})"));
        maps.insert(k, map);
        items.push(next(
            &mut d,
            format!("MAPPED_ITEM('{}',#{map},#{origin})", esc(&s.name)),
        ));
    }
    let rep = next(
        &mut d,
        format!(
            "ADVANCED_BREP_SHAPE_REPRESENTATION('',({}),#{ctx})",
            items
                .iter()
                .map(|i| format!("#{i}"))
                .collect::<Vec<_>>()
                .join(",")
        ),
    );
    next(
        &mut d,
        format!("SHAPE_DEFINITION_REPRESENTATION(#{shape},#{rep})"),
    );
    if !curves.is_empty() {
        let mut lines = Vec::new();
        for c in curves.iter().filter(|c| c.points.len() > 1) {
            let closed = c.points.first() == c.points.last();
            let count = c.points.len() - usize::from(closed);
            let mut points: Vec<String> = c.points[..count]
                .iter()
                .map(|p| {
                    let p = next(
                        &mut d,
                        format!("CARTESIAN_POINT('',({},{},{}))", n(p.x), n(p.y), n(p.z)),
                    );
                    format!("#{p}")
                })
                .collect();
            if closed {
                points.push(points[0].clone());
            }
            let line = next(
                &mut d,
                format!("POLYLINE('{}',({}))", esc(&c.name), points.join(",")),
            );
            lines.push(format!("#{line}"));
        }
        let set = next(
            &mut d,
            format!("GEOMETRIC_CURVE_SET('',({}))", lines.join(",")),
        );
        let wires = next(
            &mut d,
            format!(
                "GEOMETRICALLY_BOUNDED_WIREFRAME_SHAPE_REPRESENTATION('',(#{origin},#{set}),#{ctx})"
            ),
        );
        next(
            &mut d,
            format!("SHAPE_REPRESENTATION_RELATIONSHIP('','',#{rep},#{wires})"),
        );
    }
    format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('Seized Schematic 3D export'),'2;1');\n\
         FILE_NAME('{0}','',(''),(''),'Seized Schematic','','');\n\
         FILE_SCHEMA(('{schema}'));\nENDSEC;\nDATA;\n{d}ENDSEC;\nEND-ISO-10303-21;\n",
        esc(name)
    )
}

/// Metres in a millimetre, for the formats that prescribe metres and y upwards (VRML 97,
/// glTF 2.0) where the project has millimetres and z upwards.
const METRES: f64 = 0.001;

/// The VRML 97 file of `solids` and its side file (P3D-047): items with a part number or a
/// device tag numbered `ID000001…`, the same ids naming their nodes.
pub fn vrml(solids: &[Solid]) -> (String, String) {
    let mut wrl = String::from("#VRML V2.0 utf8\n# Seized Schematic 3D export\n");
    let _ = writeln!(
        wrl,
        "Transform {{\nrotation 1 0 0 {}\nscale {METRES} {METRES} {METRES}\nchildren [",
        -std::f64::consts::FRAC_PI_2
    );
    let mut wri = String::from("ID;Device tag;Part number;Name\n");
    let mut k = 0;
    for s in solids {
        let def = if s.part.is_empty() && s.device_tag.is_empty() {
            String::new()
        } else {
            k += 1;
            let id = format!("ID{k:06}");
            let _ = writeln!(wri, "{id};{};{};{}", s.device_tag, s.part, s.name);
            format!("DEF {id} ")
        };
        let points: Vec<String> = s
            .positions
            .iter()
            .map(|p| format!("{} {} {}", n(p.x), n(p.y), n(p.z)))
            .collect();
        let index: Vec<String> = s
            .triangles
            .iter()
            .map(|t| format!("{} {} {} -1", t[0], t[1], t[2]))
            .collect();
        let _ = writeln!(
            wrl,
            "{def}Shape {{\n  appearance Appearance {{ material Material {{ diffuseColor 0.7 0.7 0.7 }} }}\n  geometry IndexedFaceSet {{\n    coord Coordinate {{ point [ {} ] }}\n    coordIndex [ {} ]\n  }}\n}}",
            points.join(", "),
            index.join(", ")
        );
    }
    wrl.push_str("]\n}\n");
    (wrl, wri)
}

/// From the project's millimetres, z upwards, to glTF's metres, y upwards; by columns.
const TO_GLTF: Mat = [
    METRES, 0.0, 0.0, 0.0, 0.0, 0.0, -METRES, 0.0, 0.0, METRES, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

/// Placement `at` as a matrix by columns.
fn by_columns(at: &Rigid) -> Mat {
    let axis = |d: Vec3| at.apply_direction(d);
    let (x, y, z) = (
        axis(v3(1.0, 0.0, 0.0)),
        axis(v3(0.0, 1.0, 0.0)),
        axis(v3(0.0, 0.0, 1.0)),
    );
    let t = at.translation;
    [
        x.x, x.y, x.z, 0.0, y.x, y.y, y.z, 0.0, z.x, z.y, z.z, 0.0, t.x, t.y, t.z, 1.0,
    ]
}

/// Triangles of a solid and their colour, none for the solid's own.
type Colored = (Option<[u8; 4]>, Vec<[u32; 3]>);

/// The triangles of `s` by their faces' colour, those without one first; a solid without
/// triangles has one empty group.
fn by_color(s: &Solid) -> Vec<Colored> {
    let mut color = vec![None; s.triangles.len()];
    for f in &s.colors {
        let faces = color.iter_mut().skip(f.first as usize);
        faces.take(f.count as usize).for_each(|c| *c = Some(f.rgba));
    }
    let mut groups = std::collections::BTreeMap::new();
    if s.triangles.is_empty() {
        groups.insert(None, Vec::new());
    }
    for (c, t) in color.into_iter().zip(&s.triangles) {
        groups.entry(c).or_insert_with(Vec::new).push(*t);
    }
    groups.into_iter().collect()
}

/// A plain material in colour `c` (sRGB), as glTF has it: linear, see-through where the colour
/// is.
fn gltf_material(c: [u8; 4]) -> serde_json::Value {
    let linear = |v: u8| {
        let v = f64::from(v) / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let factor = [
        linear(c[0]),
        linear(c[1]),
        linear(c[2]),
        f64::from(c[3]) / 255.0,
    ];
    let mut material = serde_json::json!({"doubleSided": true, "pbrMetallicRoughness": {
        "baseColorFactor": factor, "metallicFactor": 0.0, "roughnessFactor": 0.6}});
    if c[3] < 255 {
        material["alphaMode"] = "BLEND".into();
    }
    material
}

/// The glTF 2.0 file of `solids` (P3D-047): one mesh per solid, the buffer embedded. The
/// meshes stay in the project's coordinates, which our own viewers read; each node's matrix
/// turns them into those of glTF. With `shared` a solid repeating another's shape is a node
/// placing that one's mesh (HLIB-069). Faces in a colour of their own are a primitive with its
/// material.
pub fn gltf(name: &str, solids: &[Solid], shared: bool) -> String {
    let mut buffer: Vec<u8> = Vec::new();
    let mut views = Vec::new();
    let mut accessors = Vec::new();
    let mut meshes = Vec::new();
    let mut nodes = Vec::new();
    let mut materials: Vec<[u8; 4]> = Vec::new();
    let repeated = if shared {
        crate::mesh_formats::repeats(solids)
    } else {
        vec![None; solids.len()]
    };
    let mut mesh_of = Vec::with_capacity(solids.len());
    for (s, repeats) in solids.iter().zip(repeated) {
        if let Some((first, at)) = repeats {
            let mesh = mesh_of[first];
            let matrix = build::mul(&TO_GLTF, &by_columns(&at));
            mesh_of.push(mesh);
            nodes.push(serde_json::json!({"name": s.name, "mesh": mesh, "matrix": matrix}));
            continue;
        }
        let k = meshes.len();
        mesh_of.push(k);
        let start = buffer.len();
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for p in &s.positions {
            for (i, v) in [p.x as f32, p.y as f32, p.z as f32].into_iter().enumerate() {
                buffer.extend_from_slice(&v.to_le_bytes());
                lo[i] = lo[i].min(v);
                hi[i] = hi[i].max(v);
            }
        }
        let pos_len = buffer.len() - start;
        let position = accessors.len();
        accessors.push(serde_json::json!({"bufferView": views.len(), "componentType": 5126, "count": s.positions.len(), "type": "VEC3", "min": lo, "max": hi}));
        views.push(serde_json::json!({"buffer": 0, "byteOffset": start, "byteLength": pos_len, "target": 34962}));
        let mut primitives = Vec::new();
        for (color, triangles) in by_color(s) {
            let start = buffer.len();
            for i in triangles.iter().flatten() {
                buffer.extend_from_slice(&i.to_le_bytes());
            }
            let mut primitive = serde_json::json!({"attributes": {"POSITION": position}, "indices": accessors.len()});
            if let Some(c) = color {
                let at = materials.iter().position(|m| *m == c).unwrap_or_else(|| {
                    materials.push(c);
                    materials.len() - 1
                });
                primitive["material"] = at.into();
            }
            primitives.push(primitive);
            accessors.push(serde_json::json!({"bufferView": views.len(), "componentType": 5125, "count": triangles.len() * 3, "type": "SCALAR"}));
            views.push(serde_json::json!({"buffer": 0, "byteOffset": start, "byteLength": buffer.len() - start, "target": 34963}));
        }
        meshes.push(serde_json::json!({"name": s.name, "primitives": primitives}));
        nodes.push(serde_json::json!({"name": s.name, "mesh": k, "matrix": TO_GLTF}));
    }
    let mut doc = serde_json::json!({
        "asset": {"version": "2.0", "generator": "Seized Schematic"},
        "scene": 0,
        "scenes": [{"name": name, "nodes": (0..nodes.len()).collect::<Vec<_>>()}],
        "nodes": nodes,
        "meshes": meshes,
        "accessors": accessors,
        "bufferViews": views,
        "buffers": [{"byteLength": buffer.len(), "uri": format!("data:application/octet-stream;base64,{}", seized_core::base64::encode(&buffer))}],
    });
    // An empty list is not allowed.
    if !materials.is_empty() {
        doc["materials"] = materials.iter().map(|c| gltf_material(*c)).collect();
    }
    serde_json::to_string_pretty(&doc).unwrap_or_default()
}

fn xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The design space XML of layout space `space` (MFG-040, ADR-0143): every placed part with
/// its name, device tag, part number and STEP file, with `mounting` its world placement
/// (translation in mm, rotation as a unit quaternion), and with `nc` its cut-outs in
/// machining-list field coordinates. A layout of our own; the CAD-side add-ins that read it
/// were not available.
pub fn design_space_xml(
    space: &str,
    parts: &[seized_core::design_space::Placed],
    mounting: bool,
    nc: bool,
) -> String {
    use seized_core::format::Choice as _;
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!-- Seized Schematic design space (layout of ADR-0143) -->\n\
         <DesignSpace Name=\"{}\">\n",
        xml(space)
    );
    for p in parts {
        let _ = writeln!(
            out,
            "  <Part Name=\"{}\" DeviceTag=\"{}\" PartNumber=\"{}\" Enclosure=\"{}\" StepFile=\"{}\">",
            xml(&p.name),
            xml(&p.device_tag),
            xml(&p.part),
            p.enclosure,
            xml(&p.file),
        );
        if mounting {
            let (t, r) = (p.placement.translation, p.placement.rotation);
            let _ = writeln!(
                out,
                "    <Placement X=\"{}\" Y=\"{}\" Z=\"{}\" QW=\"{}\" QX=\"{}\" QY=\"{}\" QZ=\"{}\"/>",
                n(t.x),
                n(t.y),
                n(t.z),
                n(r.w),
                n(r.x),
                n(r.y),
                n(r.z)
            );
        }
        for f in p.fields.iter().filter(|_| nc) {
            let _ = writeln!(
                out,
                "    <Field Name=\"{}\" Width=\"{}\" Height=\"{}\">",
                xml(&f.label),
                n(f.size.0),
                n(f.size.1)
            );
            for feature in &f.features {
                let c = &feature.cutout;
                let _ = writeln!(
                    out,
                    "      <Cutout Type=\"{}\" X=\"{}\" Y=\"{}\" Angle=\"{}\" D1=\"{}\" D2=\"{}\" D3=\"{}\"/>",
                    xml(c.kind.name()),
                    n(c.at.0),
                    n(c.at.1),
                    n(c.angle),
                    n(c.dimensions[0]),
                    n(c.dimensions[1]),
                    n(c.dimensions[2])
                );
            }
            out.push_str("    </Field>\n");
        }
        out.push_str("  </Part>\n");
    }
    out.push_str("</DesignSpace>\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_geom::model3d::Model;
    use seized_geom::view3d::v3;

    fn solid(name: &str, at: f64, enclosure: bool) -> Solid {
        let m = Model::cuboid(v3(at, 0.0, 0.0), v3(at + 100.0, 50.0, 20.0));
        Solid {
            item: None,
            name: name.into(),
            device_tag: if enclosure {
                String::new()
            } else {
                "K1".into()
            },
            part: String::new(),
            enclosure,
            positions: m.positions,
            triangles: m.triangles,
            colors: Vec::new(),
        }
    }

    #[test]
    fn a_step_export_reads_back_with_our_import() {
        // ADR-0143, ADR-0161: the faceted STEP export is readable by ADR-0120's import in
        // every protocol.
        let solids = [solid("Box A", 0.0, false), solid("Box B", 200.0, false)];
        // Auxiliary lines are no items: the import leaves them out.
        let lines = [Curve {
            name: "Routing path".into(),
            points: vec![v3(0.0, 0.0, 0.0), v3(50.0, 0.0, 0.0), v3(50.0, 9.0, 0.0)],
        }];
        for version in StepVersion::ALL {
            let text = step("BR1", &solids, &lines, version, false);
            // Closed solids: 8 vertices and 18 edges each, 12 of the cuboid and 6 diagonals.
            assert_eq!(text.matches("VERTEX_POINT").count(), 16);
            assert_eq!(text.matches("EDGE_CURVE").count(), 36);
            // Kept for an independent reader (ADR-0246).
            if let Ok(dir) = std::env::var("SEIZED_EXPORTS") {
                let file = std::path::Path::new(&dir).join(format!("{version:?}.stp"));
                std::fs::write(file, &text).unwrap();
            }
            let back = crate::step::import(
                &text,
                &crate::step::Settings {
                    separate: true,
                    ..crate::step::Settings::default()
                },
            )
            .unwrap_or_else(|e| panic!("{}: {e}", version.label()));
            assert_eq!(
                back.items.len(),
                2,
                "{:?}",
                back.items.iter().map(|i| &i.name).collect::<Vec<_>>()
            );
            // The diagonals lie inside flat faces: no edges one sees.
            assert!(back.items.iter().all(|i| i.model.edges.len() == 12));
            let (lo, hi) = back.items[1].model.bounds().unwrap();
            assert!((hi.x - lo.x - 100.0).abs() < 1e-3, "{lo:?} {hi:?}");
        }
    }

    #[test]
    fn part_21_strings_are_ascii() {
        assert_eq!(
            esc("Schütz 'K1' \\ Ω𝄞"),
            "Sch\\X2\\00FC\\X0\\tz ''K1'' \\\\ \\X2\\03A9D834DD1E\\X0\\"
        );
        // Our own reader takes it back.
        let mut named = solid("Schütz 'K1'", 0.0, false);
        named.name = "Schütz 'K1'".into();
        let text = step("Gehäuse", &[named], &[], StepVersion::Ap242, false);
        assert!(text.is_ascii());
        let back = crate::step::import(&text, &crate::step::Settings::default()).unwrap();
        assert!(
            back.items[0].name.contains('ä') || back.items[0].name.contains('ü'),
            "{}",
            back.items[0].name
        );
    }

    #[test]
    fn vrml_ids_and_gltf() {
        let solids = [solid("S1", 0.0, true), solid("K1", 200.0, false)];
        let (wrl, wri) = vrml(&solids);
        assert!(wrl.contains("DEF ID000001 Shape"));
        assert!(wrl.contains("scale 0.001 0.001 0.001"), "in metres");
        assert_eq!(
            wri.lines().count(),
            2,
            "only the item with a device tag is numbered"
        );
        let g: serde_json::Value = serde_json::from_str(&gltf("BR1", &solids, false)).unwrap();
        assert_eq!(g["meshes"].as_array().unwrap().len(), 2);
        assert!(g["materials"].is_null());
    }

    #[test]
    fn coloured_faces_are_primitives_with_a_material() {
        let color = |first, rgba| seized_core::export3d::FaceColor {
            first,
            count: 2,
            rgba,
        };
        let mut s = solid("K1", 0.0, false);
        s.colors = vec![
            color(0, [255, 0, 0, 255]),
            color(4, [0, 0, 255, 128]),
            color(8, [255, 0, 0, 255]),
        ];
        let text = gltf("BR1", &[s, solid("K2", 200.0, false)], false);
        let g: serde_json::Value = serde_json::from_str(&text).unwrap();
        let of = |p: &serde_json::Value| {
            let k = usize::try_from(p["indices"].as_u64().unwrap()).unwrap();
            (g["accessors"][k]["count"].clone(), p["material"].clone())
        };
        let parts: Vec<_> = g["meshes"][0]["primitives"]
            .as_array()
            .unwrap()
            .iter()
            .map(of)
            .collect();
        let expected = [
            (18.into(), serde_json::Value::Null),
            (6.into(), 0.into()),
            (12.into(), 1.into()),
        ];
        assert_eq!(parts, expected);
        assert_eq!(g["materials"][0]["alphaMode"], "BLEND");
        let red = &g["materials"][1]["pbrMetallicRoughness"]["baseColorFactor"];
        assert_eq!(*red, serde_json::json!([1.0, 0.0, 0.0, 1.0]));
        assert_eq!(g["meshes"][1]["primitives"].as_array().unwrap().len(), 1);
        // Every triangle is there when it is read back.
        let n = crate::mesh_formats::read_gltf("BR1", text.as_bytes()).unwrap();
        assert_eq!(n.parts()[0].triangles.len(), 12);
    }
}
