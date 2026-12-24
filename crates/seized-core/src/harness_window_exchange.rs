//! 3D model exchange of a library part's window (T10.22, ADR-0161; spec HLIB-055): imported
//! models as window objects (the file and its assemblies as groups, its parts as mesh bodies
//! embedded in the part-model encoding, their custom properties as free properties), and the
//! window's exportable bodies as world-space solids.

use seized_geom::design::Aux;
use seized_geom::model3d::{Model, Rigid};
use seized_geom::primitives::Placement;

use crate::command::Change;
use crate::export3d::{AidKind, ModelNode, Solid};
use crate::harness_part_extras::{Free, FreeType};
use crate::harness_window3d as w3;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// An imported part's mesh: base64 of [`Model::encode`] (ADR-0161).
pub const MESH_KEY: &str = "harness_w3d.mesh";
/// An imported node's custom properties, as free properties (HPRT-007) JSON.
pub const FREE_KEY: &str = "harness_w3d.free";
/// The file an imported model came from, kept to be saved again (HLIB-069): its name, and
/// its bytes as base64, so that they travel with the part as its meshes do (ADR-0161).
pub const ORIGINAL_NAME_KEY: &str = "harness_w3d.original_name";
pub const ORIGINAL_KEY: &str = "harness_w3d.original";
/// Where it was read from and the hash of what it held then (HWS-040).
pub const SOURCE_PATH_KEY: &str = "harness_w3d.model_path";
pub const SOURCE_HASH_KEY: &str = "harness_w3d.model_hash";

/// The change keeping file `name` with its `bytes` on imported node `id`.
pub fn keep_original(id: ObjectId, name: &str, bytes: &[u8]) -> Vec<Change> {
    vec![
        Change::set(id, ORIGINAL_NAME_KEY, Value::Text(name.into())),
        Change::set(id, ORIGINAL_KEY, Value::Text(crate::base64::encode(bytes))),
    ]
}

/// The file kept with imported node `o`: its name and bytes.
pub fn original(o: &Object) -> Option<(String, Vec<u8>)> {
    let bytes = crate::base64::decode(o.text(ORIGINAL_KEY)).ok()?;
    (!bytes.is_empty()).then(|| (o.text(ORIGINAL_NAME_KEY).to_string(), bytes))
}

/// Window object `o`'s imported mesh, if it is an imported part.
pub fn mesh_body(o: &Object) -> Option<Model> {
    let t = o.text(MESH_KEY);
    if t.is_empty() {
        return None;
    }
    crate::base64::decode(t)
        .ok()
        .and_then(|b| Model::decode(&b).ok())
}

/// Imports model tree `node` into the window of part (or group) `parent` (HLIB-055): the
/// node and every assembly below it a group, every part a mesh body at the identity
/// placement (the meshes are in the file's coordinates).
pub fn import(parent: ObjectId, node: &ModelNode) -> Result<(ObjectId, Vec<Change>), String> {
    if !node.has_geometry() {
        return Err("The model holds no geometry".into());
    }
    let mut out = Vec::new();
    let id = add_node(parent, node, &mut out);
    Ok((id, out))
}

fn add_node(parent: ObjectId, node: &ModelNode, out: &mut Vec<Change>) -> ObjectId {
    // HLIB-069: planes and coordinate systems of the file are the window's own (HLIB-051).
    if let Some(aid) = &node.aid {
        let aux = match aid.kind {
            AidKind::CoordinateSystem => Aux::CoordinateSystem { size: aid.size },
            AidKind::Plane => Aux::Plane {
                width: aid.size,
                height: aid.size,
            },
        };
        let at = Placement {
            t: aid.at.translation,
            q: aid.at.rotation,
            scale: 1.0,
        };
        let (id, cs) = w3::add_body(
            parent,
            w3::AUX_KEY,
            serde_json::to_string(&aux).expect("an auxiliary object serializes"),
            &at,
            &node.name,
        );
        out.extend(cs);
        return id;
    }
    let mut o = Object::new(w3::CLASS);
    o.parent = Some(parent);
    let name = if node.name.trim().is_empty() {
        "Imported".to_string()
    } else {
        node.name.clone()
    };
    o.props.insert_raw(w3::NAME_KEY, 0, Value::Text(name));
    if !node.props.is_empty() {
        o.props
            .insert_raw(FREE_KEY, 0, Value::Text(free_json(&node.props)));
    }
    if node.is_part() {
        let model = Model {
            positions: node.positions.clone(),
            triangles: node.triangles.clone(),
            ..Model::default()
        };
        o.props.insert_raw(
            MESH_KEY,
            0,
            Value::Text(crate::base64::encode(&model.encode())),
        );
    }
    let id = o.id;
    out.push(Change::Insert(o));
    out.extend(w3::set_placement(id, &Placement::default()));
    for c in &node.children {
        add_node(id, c, out);
    }
    id
}

/// Custom properties of an imported node as free properties JSON: text values, the names
/// as the file gives them (ADR-0161).
pub fn free_json(props: &[(String, String)]) -> String {
    let free: Vec<Free> = props
        .iter()
        .map(|(n, v)| Free {
            name: n.clone(),
            kind: FreeType::Text,
            value: v.clone(),
            unit: String::new(),
            edited: false,
        })
        .collect();
    serde_json::to_string(&free).expect("free properties serialize")
}

/// The window's exportable bodies in window coordinates (HLIB-055): solids, imported parts
/// and graphical inserted items, visible ones only; logic and auxiliary objects and pins are
/// never exported.
pub fn solids(doc: &Document, part: ObjectId) -> Vec<Solid> {
    solid_bodies(doc, part, [1.0; 4])
        .into_iter()
        .map(|b| Solid {
            item: Some(b.id),
            name: doc
                .get(b.id)
                .map(|o| o.text(w3::NAME_KEY).to_string())
                .unwrap_or_default(),
            device_tag: String::new(),
            part: String::new(),
            enclosure: false,
            positions: b.mesh.positions,
            triangles: b.mesh.triangles,
            colors: Vec::new(),
        })
        .collect()
}

/// The bodies [`solids`] exports, as the window draws them: what a placed part shows.
pub fn solid_bodies(doc: &Document, part: ObjectId, color: [f32; 4]) -> Vec<w3::Body> {
    let mut out = w3::bodies(doc, part, color, None);
    out.retain(|b| {
        doc.get(b.id)
            .filter(|o| o.class == w3::CLASS)
            .is_some_and(|o| {
                w3::primitive(o).is_some()
                    || mesh_body(o).is_some()
                    || crate::harness_part_logic::inserted(o).is_some()
            })
    });
    out
}

/// An imported part's mesh, placed (used by the window's drawing).
pub fn placed_mesh(
    doc: &Document,
    o: &Object,
    color: [f32; 4],
) -> Option<seized_geom::view3d::Mesh> {
    let m = mesh_body(o)?;
    Some(w3::world(doc, o).mesh(&m.to_mesh(&Rigid::IDENTITY, color)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use seized_geom::view3d::v3;

    #[test]
    fn an_imported_tree_is_drawn_exported_and_keeps_its_properties() {
        let mut doc = Document::new();
        let part = Object::new(crate::parts::CLASS);
        let pid = part.id;
        doc.insert(part);
        let cube =
            seized_geom::view3d::Mesh::cuboid(v3(0.0, 0.0, 0.0), v3(10.0, 10.0, 10.0), [1.0; 4]);
        let tree = ModelNode {
            name: "housing.step".into(),
            children: vec![ModelNode {
                name: "Assembly".into(),
                children: vec![ModelNode {
                    name: "Cover".into(),
                    props: vec![("Material".into(), "PA66".into())],
                    positions: cube.positions.clone(),
                    triangles: cube.triangles.clone(),
                    ..ModelNode::default()
                }],
                ..ModelNode::default()
            }],
            ..ModelNode::default()
        };
        let (top, cs) = import(pid, &tree).unwrap();
        apply_raw(&mut doc, cs);
        // The file and assembly are groups; the part a mesh body with its property.
        assert!(w3::is_group(doc.get(top).unwrap()));
        let objs = w3::objects(&doc, pid);
        assert_eq!(objs.len(), 3);
        let cover = objs
            .iter()
            .find(|o| o.text(w3::NAME_KEY) == "Cover")
            .unwrap();
        assert!(!w3::is_group(cover));
        let free = crate::harness_part_extras::free_list(cover.text(FREE_KEY));
        assert_eq!(free[0].value, "PA66");
        let s = solids(&doc, pid);
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].triangles.len(), 12);
        assert!(import(pid, &ModelNode::default()).is_err());
    }
}
