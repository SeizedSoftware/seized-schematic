//! 3D model exchange of harness 3D documents (T10.22, ADR-0161; spec HPRJ-041, HPRJ-042): what
//! a placement draws (its part's 3D window, with its main handle at the placement, or a box),
//! the "3D exportable" flag with per-type defaults, the document's exportable solids, and
//! imported models as placements under Parts with transparency, Allow cutting and scale.

use std::sync::Arc;

use seized_geom::model3d::{Model, Rigid};
use seized_geom::primitives::Placement;
use seized_geom::view3d::{Mesh, Vec3, v3};

use crate::command::Change;
use crate::export3d::{ModelNode, Solid};
use crate::harness_cable_place as cp;
use crate::harness_doc as hd;
use crate::harness_library::ItemType;
use crate::harness_paths as hpa;
use crate::harness_window3d::Body;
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
/// Set on a coordinate system or plane of the file (HLIB-069): drawn, never exported.
pub const PART_AID_KEY: &str = "harness_imported_part.aid";
/// The file an imported model came from, kept beside the project's models to be saved again
/// (HDOC-067): its name and the hash it is stored under.
pub const ORIGINAL_NAME_KEY: &str = "harness_placement.original_name";
pub const ORIGINAL_KEY: &str = "harness_placement.original";
/// Where that file was read from and the hash of what it held, so that a changed one is
/// found (HWS-040).
pub const SOURCE_PATH_KEY: &str = "harness_placement.model_path";
pub const SOURCE_HASH_KEY: &str = "harness_placement.model_hash";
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
/// handle at the placement; or a box. Each body is picked as the placement, or
/// as its part of an imported model.
pub fn placement_bodies(
    project: &Document,
    o: &Object,
    color: [f32; 4],
    load: &Loader,
) -> Vec<Body> {
    let at = hd::frame(o);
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
                let frame = Placement { scale: s, ..at };
                Some(Body {
                    id: p.id,
                    look: p.id,
                    frame,
                    mesh: frame.mesh(&mesh),
                })
            })
            .collect();
    }
    if let Some(part) =
        crate::part_reference::stored(project, o.text(hd::PART_KEY), o.text(hd::VARIANT_KEY))
    {
        let window = crate::harness_part_logic::window_frame(project, o);
        let bodies = crate::harness_window_exchange::solid_bodies(project, part.id, color);
        if !bodies.is_empty() {
            let bodies = bodies
                .into_iter()
                .map(|b| Body {
                    id: o.id,
                    ..b.placed(&window)
                })
                .collect::<Vec<_>>();
            return enlarged(project, o, bodies);
        }
        if let Some(mesh) = crate::harness_prototypes::body(project, part, color) {
            let one = Body {
                id: o.id,
                look: o.id,
                frame: at,
                mesh: at.mesh(&mesh),
            };
            return enlarged(project, o, vec![one]);
        }
    }
    let h = DEFAULT_SIZE / 2.0;
    let one = Body {
        id: o.id,
        look: o.id,
        frame: at,
        mesh: at.mesh(&Mesh::cuboid(v3(-h, -h, -h), v3(h, h, h), color)),
    };
    enlarged(project, o, vec![one])
}

/// How much thicker than its bundle a special component is drawn at least.
const STANDS_OUT: f64 = 1.25;

/// `bodies` of placement `o`, larger where the path it sits on would hide it (HWS-008).
fn enlarged(project: &Document, o: &Object, mut bodies: Vec<Body>) -> Vec<Body> {
    let Some(path) = crate::harness_path_parts::path_under(project, o) else {
        return bodies;
    };
    let ends = bodies.iter().filter_map(|b| b.mesh.bounds());
    let Some((lo, hi)) = seized_geom::drawn::around(ends.flat_map(|(lo, hi)| [lo, hi])) else {
        return bodies;
    };
    // Its middle extent is what stands out of a path along the longest one.
    let mut size = [hi.x - lo.x, hi.y - lo.y, hi.z - lo.z];
    size.sort_by(f64::total_cmp);
    let by = drawn_diameter(project, path) * STANDS_OUT / size[1].max(1e-6);
    if by <= 1.0 {
        return bodies;
    }
    let [x, y, z] = hd::position(o);
    let about = v3(x, y, z);
    for b in &mut bodies {
        for p in &mut b.mesh.positions {
            *p = about + (*p - about) * by;
        }
    }
    bodies
}

/// The box around what placement `o` draws, for picking and snapping.
pub fn bounds(project: &Document, o: &Object, load: &Loader) -> (Vec3, Vec3) {
    let bodies = placement_bodies(project, o, [1.0; 4], load);
    let ends = bodies.iter().filter_map(|b| b.mesh.bounds());
    seized_geom::drawn::around(ends.flat_map(|(lo, hi)| [lo, hi])).unwrap_or_else(|| {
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
        .filter(|o| !crate::harness_options::filtered_out(project, document, o))
        .flat_map(|o| {
            placement_bodies(project, o, [1.0; 4], load)
                .into_iter()
                .filter(|b| {
                    let aid = project.get(b.id).and_then(|p| p.get(PART_AID_KEY));
                    aid.and_then(Value::as_bool) != Some(true)
                })
                .map(move |b| Solid {
                    item: Some(o.id),
                    name: o.text(hd::NAME_KEY).to_string(),
                    device_tag: String::new(),
                    part: o.text(hd::PART_KEY).to_string(),
                    enclosure: false,
                    positions: b.mesh.positions,
                    triangles: b.mesh.triangles,
                    colors: Vec::new(),
                })
        })
        .collect()
}

/// What path `o` looks like along `polyline`, in no particular colour: a cable tray or duct
/// as a channel, a bundle as a tube of its diameter, a wire or cable of its outside diameter.
pub fn path_mesh(doc: &Document, o: &Object, polyline: &[Vec3]) -> Mesh {
    const PLAIN: [f32; 4] = [1.0; 4];
    let kind = o.text(hd::PATH_KIND_KEY);
    if kind == hpa::PathKind::Tray.key() {
        let t = crate::harness_trays::dimensions(o);
        let up = v3(t.up[0], t.up[1], t.up[2]);
        return Mesh::channel(polyline, t.width, t.height, up, PLAIN);
    }
    if kind == hpa::PathKind::Duct.key() {
        return crate::harness_ducts::mesh(doc, o, polyline, PLAIN);
    }
    if let Some(m) = crate::harness_ribbon::mesh(doc, o, polyline) {
        return m;
    }
    Mesh::tube(polyline, drawn_diameter(doc, o) / 2.0, 10, PLAIN)
}

/// How thick path `o` is drawn: a bundle or twist its diameter, a wire or cable its outside
/// diameter, or something to be seen where its part says none.
pub(crate) fn drawn_diameter(doc: &Document, o: &Object) -> f64 {
    let kind = o.text(hd::PATH_KIND_KEY);
    let organizer = [hpa::PathKind::Bundle, hpa::PathKind::Twist]
        .iter()
        .any(|k| kind == k.key());
    if organizer {
        dec(o, hpa::DIAMETER_KEY).unwrap_or(hpa::DEFAULT_BUNDLE_DIAMETER)
    } else {
        hpa::end_value(doc, o, hpa::EndSide::A, hpa::EndField::OutsideDiameter).unwrap_or(1.5)
    }
}

/// How far before the pins at its two ends the sheath of path `o` ends, so that its wires are
/// seen fanning out: a cable level's own stripping length (HWS-003), else the document's
/// cable end offset (HDOC-074).
pub(crate) fn sheath_cuts(doc: &Document, o: &Object) -> [f64; 2] {
    use crate::harness_doc_prefs as prefs;
    if o.text(hd::PATH_KIND_KEY) != hpa::PathKind::Cable.key() {
        return [0.0; 2];
    }
    let off = o
        .parent
        .and_then(|d| doc.get(d))
        .map_or(0.0, |d| prefs::dec(d, prefs::CABLE_OFFSET_KEY));
    [hpa::EndSide::A, hpa::EndSide::B].map(|s| match hpa::end(o, s) {
        hpa::End::Pin { .. } => cp::stripped(o, s).unwrap_or(off),
        _ => 0.0,
    })
}

/// Where path `o` is drawn along its `polyline`, without what its [`sheath_cuts`] take. A
/// cable too short for that, and any other path, is drawn whole.
pub fn sheath_line(doc: &Document, o: &Object, polyline: Vec<Vec3>) -> Vec<Vec3> {
    let cut = sheath_cuts(doc, o);
    let whole: f64 = polyline.windows(2).map(|w| (w[1] - w[0]).length()).sum();
    if cut == [0.0; 2] || cut[0] + cut[1] >= whole {
        return polyline;
    }
    let mut line = polyline;
    for by in cut {
        line = shortened(&line, by);
        line.reverse();
    }
    line
}

/// `line` without its first `by` mm, whole when it is no longer than that.
pub(crate) fn shortened(line: &[Vec3], mut by: f64) -> Vec<Vec3> {
    for (k, w) in line.windows(2).enumerate() {
        let l = (w[1] - w[0]).length();
        if by < l {
            let at = w[0] + (w[1] - w[0]) * (by / l);
            return std::iter::once(at)
                .chain(line[k + 1..].iter().copied())
                .collect();
        }
        by -= l;
    }
    line.to_vec()
}

/// Document `document`'s visible paths as solids (HDOC-067): each `whole`, or one solid per
/// stretch between its control points.
pub fn path_solids(project: &Document, document: ObjectId, whole: bool) -> Vec<Solid> {
    let mut out = Vec::new();
    let paths = crate::harness_course::drawn(project, document, &|o| {
        !hd::hidden(o) && !crate::harness_options::filtered_out(project, document, o)
    });
    for d in paths {
        let (Some(o), line) = (project.get(d.path), d.line) else {
            continue;
        };
        if line.len() < 2 {
            continue;
        }
        let mut cuts = vec![0, line.len() - 1];
        // A ribbon cable is folded as a whole.
        if !whole && crate::harness_ribbon::ribbon(project, o).is_none() {
            // The bends are rounded, so a control point is cut at what passes nearest.
            let inner = hpa::points(project, o);
            cuts.extend(inner.iter().map(|p| {
                let far = |k: &usize| (line[*k] - p.at).length();
                (0..line.len())
                    .min_by(|a, b| far(a).total_cmp(&far(b)))
                    .unwrap_or(0)
            }));
            cuts.sort_unstable();
            cuts.dedup();
        }
        for (k, c) in cuts.windows(2).enumerate() {
            let m = path_mesh(project, o, &line[c[0]..=c[1]]);
            let name = o.text(hd::NAME_KEY);
            out.push(Solid {
                item: Some(o.id),
                name: if cuts.len() == 2 {
                    name.to_string()
                } else {
                    format!("{name}:{}", k + 1)
                },
                part: o.text(hd::PART_KEY).to_string(),
                positions: m.positions,
                triangles: m.triangles,
                ..Solid::default()
            });
        }
    }
    out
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
    if !node.has_geometry() {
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
        if part.aid.is_some() {
            c.props.insert_raw(PART_AID_KEY, 0, Value::Bool(true));
        }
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
        let ms = placement_bodies(&doc, o, [1.0; 4], load);
        assert_eq!(ms.len(), 1);
        assert!((ms[0].mesh.color[3] - 0.25).abs() < 1e-6);
        assert!(allow_cutting(o));
        let (lo, _) = bounds(&doc, o, load);
        assert_eq!(lo, v3(100.0, 0.0, 0.0));
        assert!(imported_model(did, &node, &[], [0.0; 3]).is_err());
    }
}
