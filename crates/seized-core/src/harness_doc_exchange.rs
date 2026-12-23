//! 3D model exchange of harness 3D documents (T10.22, ADR-0161; spec HPRJ-041, HPRJ-042): what
//! a placement draws (its part's 3D window, with its main handle at the placement, or a box),
//! the "3D exportable" flag with per-type defaults, the document's exportable solids, and
//! imported models as placements under Parts with transparency, Allow cutting and scale.

use std::sync::Arc;

use seized_geom::model3d::{Model, Rigid};
use seized_geom::view3d::{Mesh, Vec3, v3};

use crate::command::Change;
use crate::export3d::{ModelNode, Solid};
use crate::harness_doc as hd;
use crate::harness_library::ItemType;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// A placement's own "3D exportable" flag (HPRJ-041); unset: the type's default.
pub const EXPORTABLE_KEY: &str = "harness_placement.exportable";
/// The data exchange settings (HLIB-055, HPRJ-041): the item types not exported by default
/// (keys, comma-separated), and the STEP application protocol.
pub const NOT_EXPORTED_SETTING: &str = "project.harness.export.not_exported_types";
pub const STEP_PROTOCOL_SETTING: &str = "project.harness.export.step_protocol";
/// The type of an imported model's placement (HPRJ-042).
pub const IMPORTED_TYPE: &str = "imported_model";
/// An imported model's part: its mesh file's hash (ADR-0120) and name.
pub const IMPORTED_PART_CLASS: &str = "harness_imported_part";
pub const MODEL_KEY: &str = "harness_imported_part.model";
pub const PART_NAME_KEY: &str = "harness_imported_part.name";
/// Its custom properties from the file, as free properties (HPRT-007) JSON (ADR-0161).
pub const PART_PROPS_KEY: &str = "harness_imported_part.properties";
/// Transparency in [0, 1], on the model or one of its parts (which then overrides it).
pub const TRANSPARENCY_KEY: &str = "harness.transparency";
/// Allow cutting (on unless cleared) and the uniform scale of an imported model.
pub const CUTTING_KEY: &str = "harness_placement.allow_cutting";
pub const SCALE_KEY: &str = "harness_placement.scale";
/// The box a placement without geometry is drawn as, mm.
pub const DEFAULT_SIZE: f64 = 20.0;

/// The model a mesh file hash stands for, loaded by the caller (it caches them).
pub type Loader<'a> = dyn Fn(&str) -> Option<Arc<Model>> + 'a;

pub fn is_imported(o: &Object) -> bool {
    o.class == hd::PLACEMENT_CLASS && o.text(hd::TYPE_KEY) == IMPORTED_TYPE
}

/// The item types not exported by default, from the settings text.
pub fn not_exported(setting: &str) -> Vec<ItemType> {
    setting
        .split(',')
        .filter_map(|k| ItemType::of(k.trim()))
        .collect()
}

/// Whether placement `o` is exported (HPRJ-041): its own flag, else its type's default.
pub fn exportable(o: &Object, not_exported: &[ItemType]) -> bool {
    match o.get(EXPORTABLE_KEY).and_then(Value::as_bool) {
        Some(b) => b,
        None => hd::item_type(o).is_none_or(|t| !not_exported.contains(&t)),
    }
}

fn dec(o: &Object, key: &str) -> Option<f64> {
    o.get(key).and_then(Value::as_dec)
}

pub fn transparency(o: &Object) -> f64 {
    dec(o, TRANSPARENCY_KEY).unwrap_or(0.0).clamp(0.0, 1.0)
}

pub fn scale(o: &Object) -> f64 {
    dec(o, SCALE_KEY).filter(|s| *s > 0.0).unwrap_or(1.0)
}

pub fn allow_cutting(o: &Object) -> bool {
    o.get(CUTTING_KEY).and_then(Value::as_bool) != Some(false)
}

/// What placement `o` draws in `color` (ADR-0160, ADR-0161): an imported model's parts,
/// scaled and with their transparency; a library part's 3D window bodies with its main
/// handle at the placement; or a box. Each mesh comes with the object it picks as.
pub fn placement_meshes(
    project: &Document,
    o: &Object,
    color: [f32; 4],
    load: &Loader,
) -> Vec<(ObjectId, Mesh)> {
    let [x, y, z] = hd::position(o);
    let at = v3(x, y, z);
    if is_imported(o) {
        let s = scale(o);
        let base = transparency(o);
        return project
            .children(o.id)
            .filter(|p| p.class == IMPORTED_PART_CLASS)
            .filter_map(|p| {
                let m = load(p.text(MODEL_KEY))?;
                let alpha = 1.0 - dec(p, TRANSPARENCY_KEY).map_or(base, |t| t.clamp(0.0, 1.0));
                let mut mesh = m.to_mesh(&Rigid::IDENTITY, color);
                mesh.color[3] = alpha as f32;
                for q in &mut mesh.positions {
                    *q = *q * s + at;
                }
                Some((p.id, mesh))
            })
            .collect();
    }
    if let Some(part) =
        crate::part_reference::stored(project, o.text(hd::PART_KEY), o.text(hd::VARIANT_KEY))
    {
        let (origin, _) = crate::harness_part_logic::main_handle(project, part.id);
        let bodies = crate::harness_window_exchange::solids(project, part.id);
        if !bodies.is_empty() {
            return bodies
                .into_iter()
                .map(|b| {
                    let positions = b.positions.iter().map(|q| *q - origin + at).collect();
                    (
                        o.id,
                        Mesh {
                            positions,
                            triangles: b.triangles,
                            color,
                            vertex_colors: Vec::new(),
                        },
                    )
                })
                .collect();
        }
    }
    let h = DEFAULT_SIZE / 2.0;
    vec![(
        o.id,
        Mesh::cuboid(at - v3(h, h, h), at + v3(h, h, h), color),
    )]
}

/// The box around what placement `o` draws, for picking and snapping.
pub fn bounds(project: &Document, o: &Object, load: &Loader) -> (Vec3, Vec3) {
    let ms = placement_meshes(project, o, [1.0; 4], load);
    let mut b: Option<(Vec3, Vec3)> = None;
    for (_, m) in &ms {
        if let Some((lo, hi)) = m.bounds() {
            b = Some(match b {
                None => (lo, hi),
                Some((a, c)) => (
                    v3(a.x.min(lo.x), a.y.min(lo.y), a.z.min(lo.z)),
                    v3(c.x.max(hi.x), c.y.max(hi.y), c.z.max(hi.z)),
                ),
            });
        }
    }
    b.unwrap_or_else(|| {
        let [x, y, z] = hd::position(o);
        (v3(x, y, z), v3(x, y, z))
    })
}

/// Document `document`'s exportable solids (HPRJ-041): each exportable, visible placement's
/// meshes, named by the placement.
pub fn solids(
    project: &Document,
    document: ObjectId,
    not_exported: &[ItemType],
    load: &Loader,
) -> Vec<Solid> {
    project
        .children(document)
        .filter(|o| o.class == hd::PLACEMENT_CLASS && !hd::hidden(o) && exportable(o, not_exported))
        .flat_map(|o| {
            placement_meshes(project, o, [1.0; 4], load)
                .into_iter()
                .map(move |(_, m)| Solid {
                    item: Some(o.id),
                    name: o.text(hd::NAME_KEY).to_string(),
                    device_tag: String::new(),
                    part: o.text(hd::PART_KEY).to_string(),
                    enclosure: false,
                    positions: m.positions,
                    triangles: m.triangles,
                })
        })
        .collect()
}

/// An imported model (HPRJ-042) in document `document` at `at`: a placement named after the
/// file, under Parts, with Allow cutting on; one part object per model part, referring to
/// the mesh file `hashes[k]` holds for the `k`-th part of `node.parts()`, with its name and
/// custom properties as free properties.
pub fn imported_model(
    document: ObjectId,
    node: &ModelNode,
    hashes: &[String],
    at: [f64; 3],
) -> Result<(ObjectId, Vec<Change>), String> {
    let parts = node.parts();
    if parts.is_empty() {
        return Err("The model holds no geometry".into());
    }
    if parts.len() != hashes.len() {
        return Err("Every part needs its stored mesh".into());
    }
    let mut p = Object::new(hd::PLACEMENT_CLASS);
    p.parent = Some(document);
    for (k, v) in [
        (hd::TYPE_KEY, IMPORTED_TYPE),
        (hd::NAME_KEY, node.name.as_str()),
    ] {
        p.props.insert_raw(k, 0, Value::Text(v.into()));
    }
    let t = [at[0], at[1], at[2], 1.0, 0.0, 0.0, 0.0];
    for (k, v) in hd::TRANSFORM_KEYS.iter().zip(t) {
        p.props.insert_raw(k, 0, Value::Dec(v));
    }
    p.props.insert_raw(CUTTING_KEY, 0, Value::Bool(true));
    let id = p.id;
    let mut out = vec![Change::Insert(p)];
    for (part, hash) in parts.iter().zip(hashes) {
        let mut c = Object::new(IMPORTED_PART_CLASS);
        c.parent = Some(id);
        c.props.insert_raw(MODEL_KEY, 0, Value::Text(hash.clone()));
        c.props
            .insert_raw(PART_NAME_KEY, 0, Value::Text(part.name.clone()));
        if !part.props.is_empty() {
            c.props.insert_raw(
                PART_PROPS_KEY,
                0,
                Value::Text(crate::harness_window_exchange::free_json(&part.props)),
            );
        }
        out.push(Change::Insert(c));
    }
    Ok((id, out))
}

/// The model parts' meshes to store, in the order [`imported_model`] takes their hashes.
pub fn part_models(node: &ModelNode) -> Vec<Model> {
    node.parts()
        .into_iter()
        .map(|p| Model {
            positions: p.positions.clone(),
            triangles: p.triangles.clone(),
            ..Model::default()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exportable_flags_imported_models_and_their_transparency() {
        let mut doc = Document::new();
        let d = Object::new(crate::harness_project::DOCUMENT_CLASS);
        let did = d.id;
        doc.insert(d);
        let (con, c) = hd::new_placement(did, "C-1", "", ItemType::Connector, "X1", [0.0; 3]);
        if let Change::Insert(o) = c {
            doc.insert(o);
        }
        let (clip, c) = hd::new_placement(did, "CL-1", "", ItemType::Clip, "CL1", [50.0, 0.0, 0.0]);
        if let Change::Insert(o) = c {
            doc.insert(o);
        }
        let none: &Loader = &|_| None;
        // T10.22 AC: only 3D-exportable parts are exported; clips are off by default here.
        let off = not_exported("clip, nonsense");
        assert_eq!(off, vec![ItemType::Clip]);
        let s = solids(&doc, did, &off, none);
        assert!(s.iter().all(|x| x.item == Some(con)));
        assert_eq!(s.len(), 1);
        doc.get_mut(clip)
            .unwrap()
            .props
            .insert_raw(EXPORTABLE_KEY, 0, Value::Bool(true));
        assert_eq!(solids(&doc, did, &off, none).len(), 2);
        // An imported model under Parts, drawn with its transparency.
        let cube = Mesh::cuboid(v3(0.0, 0.0, 0.0), v3(1.0, 1.0, 1.0), [1.0; 4]);
        let node = ModelNode {
            name: "frame.step".into(),
            children: vec![ModelNode {
                name: "Rail".into(),
                props: vec![("Supplier".into(), "ACME".into())],
                positions: cube.positions.clone(),
                triangles: cube.triangles.clone(),
                ..ModelNode::default()
            }],
            ..ModelNode::default()
        };
        assert_eq!(part_models(&node).len(), 1);
        let (m, cs) = imported_model(did, &node, &["h1".into()], [100.0, 0.0, 0.0]).unwrap();
        for c in cs {
            if let Change::Insert(o) = c {
                doc.insert(o);
            }
        }
        assert_eq!(hd::category(doc.get(m).unwrap()), hd::Category::Parts);
        let rail = doc.children(m).next().unwrap();
        let props = crate::harness_part_extras::free_list(rail.text(PART_PROPS_KEY));
        assert_eq!(
            (props[0].name.as_str(), props[0].value.as_str()),
            ("Supplier", "ACME")
        );
        doc.get_mut(m)
            .unwrap()
            .props
            .insert_raw(TRANSPARENCY_KEY, 0, Value::Dec(0.75));
        let model = Arc::new(part_models(&node).remove(0));
        let load: &Loader = &|h| (h == "h1").then(|| model.clone());
        let o = doc.get(m).unwrap();
        let ms = placement_meshes(&doc, o, [1.0; 4], load);
        assert_eq!(ms.len(), 1);
        assert!((ms[0].1.color[3] - 0.25).abs() < 1e-6);
        assert!(allow_cutting(o));
        let (lo, _) = bounds(&doc, o, load);
        assert_eq!(lo, v3(100.0, 0.0, 0.0));
        assert!(imported_model(did, &node, &[], [0.0; 3]).is_err());
    }
}
