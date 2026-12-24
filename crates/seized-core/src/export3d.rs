//! 3D export (T8.29, ADR-0143; spec P3D-047, AUTO-029, API-039): a layout space's items as
//! world-space triangle meshes at three degrees of detailing, the one source of the STEP,
//! VRML, IFC and glTF writers; what of them a STEP export takes, how they map to IFC objects
//! and the export schemes are in the submodules (ADR-0246).

pub(crate) mod content;
pub mod ifc;
pub mod scheme;

use serde::{Deserialize, Serialize};

pub(crate) use content::is_housing;
pub use content::step_files;
pub use scheme::{DesignScheme, Scheme, StepOptions, StepVersion};

use crate::model_view::Models;
use crate::object::{Document, Object, ObjectId};
use crate::placement3d as p3;
use seized_geom::model3d::{Model, Rigid};
use seized_geom::view3d::{Vec3, v3};

/// A node of an imported model (ADR-0161): the file at the top, then assemblies, then parts
/// with their meshes in the file's coordinates, mm.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ModelNode {
    pub name: String,
    /// Custom properties, as name and text.
    pub props: Vec<(String, String)>,
    pub positions: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
    pub children: Vec<ModelNode>,
    /// Set for a coordinate system or a plane of the file (HLIB-069); its mesh shows it, but
    /// it is no geometry of the model.
    pub aid: Option<Aid>,
}

/// A reference object of an imported model, in the file's coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aid {
    pub kind: AidKind,
    pub at: seized_geom::model3d::Rigid,
    /// The length of a coordinate system's axes, a plane's side, mm.
    pub size: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AidKind {
    CoordinateSystem,
    Plane,
}

impl Aid {
    /// What is drawn for it: a plane's sheet, a coordinate system's axes.
    pub fn mesh(&self) -> seized_geom::view3d::Mesh {
        use seized_geom::view3d::{Mesh, v3};
        let color = [1.0; 4];
        let (s, at) = (self.size, |x, y, z| self.at.apply(v3(x, y, z)));
        match self.kind {
            AidKind::Plane => {
                let h = s / 2.0;
                Mesh {
                    positions: vec![
                        at(-h, -h, 0.0),
                        at(h, -h, 0.0),
                        at(h, h, 0.0),
                        at(-h, h, 0.0),
                    ],
                    triangles: vec![[0, 1, 2], [0, 2, 3]],
                    color,
                    ..Mesh::default()
                }
            }
            AidKind::CoordinateSystem => {
                let mut m = Mesh {
                    color,
                    ..Mesh::default()
                };
                for end in [at(s, 0.0, 0.0), at(0.0, s, 0.0), at(0.0, 0.0, s)] {
                    let t = Mesh::tube(&[at(0.0, 0.0, 0.0), end], s / 40.0, 6, color);
                    let first = m.positions.len() as u32;
                    m.positions.extend(t.positions);
                    m.triangles
                        .extend(t.triangles.iter().map(|t| t.map(|k| k + first)));
                }
                m
            }
        }
    }
}

impl ModelNode {
    /// Whether the node is a part (it has a mesh) rather than an assembly.
    pub fn is_part(&self) -> bool {
        !self.triangles.is_empty()
    }

    /// Whether the model has geometry: parts that are no reference objects.
    pub fn has_geometry(&self) -> bool {
        self.parts().iter().any(|p| p.aid.is_none())
    }

    /// The parts beneath, depth first.
    pub fn parts(&self) -> Vec<&ModelNode> {
        let mut out = Vec::new();
        if self.is_part() {
            out.push(self);
        }
        for c in &self.children {
            out.extend(c.parts());
        }
        out
    }
}

/// One exported item: its world-space mesh and what names it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Solid {
    pub item: Option<ObjectId>,
    pub name: String,
    pub device_tag: String,
    pub part: String,
    pub enclosure: bool,
    pub positions: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
    /// The faces with a colour of their own.
    pub colors: Vec<FaceColor>,
}

/// Triangles `first..first + count` of a solid in a colour (RGBA) their part's file gives them
/// (ADR-0241).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FaceColor {
    pub first: u32,
    pub count: u32,
    pub rgba: [u8; 4],
}

impl Solid {
    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        let first = *self.positions.first()?;
        Some(self.positions.iter().fold((first, first), |(lo, hi), p| {
            (
                v3(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z)),
                v3(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z)),
            )
        }))
    }
}

/// What the exports of a layout space read besides it.
#[derive(Clone, Copy)]
pub struct Context<'a> {
    pub doc: &'a Document,
    pub project: Option<&'a Object>,
    pub models: &'a Models<'a>,
    pub completion: &'a crate::device_tag::Completion,
    pub format: &'a crate::value::DisplayFormat,
    /// The project's wire duct tolerance (RTE-019).
    pub tolerance: f64,
}

/// An exported line (an auxiliary element): its points, the first one again at the end of a
/// closed one.
#[derive(Debug, Clone, PartialEq)]
pub struct Curve {
    pub name: String,
    pub points: Vec<Vec3>,
}

/// What one STEP file of a layout space holds.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ExportFile {
    /// The enclosure or free panel it is the file of; none for the whole layout space, or
    /// for what belongs to neither.
    pub housing: Option<ObjectId>,
    pub label: String,
    pub solids: Vec<Solid>,
    pub curves: Vec<Curve>,
}

pub(crate) fn cuboid(lo: Vec3, hi: Vec3) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let m = Model::cuboid(lo, hi);
    (m.positions, m.triangles)
}

/// The export formats (P3D-047).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Format {
    Step,
    Vrml,
    Ifc,
    Gltf,
}

impl Format {
    pub const ALL: [Format; 4] = [Format::Step, Format::Vrml, Format::Ifc, Format::Gltf];

    pub fn key(self) -> &'static str {
        match self {
            Format::Step => "step",
            Format::Vrml => "vrml",
            Format::Ifc => "ifc",
            Format::Gltf => "gltf",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Format::Step => "STEP",
            Format::Vrml => "VRML",
            Format::Ifc => "IFC",
            Format::Gltf => "glTF",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Format::Step => "stp",
            Format::Vrml => "wrl",
            Format::Ifc => "ifc",
            Format::Gltf => "gltf",
        }
    }

    pub fn from_key(k: &str) -> Option<Format> {
        Format::ALL
            .into_iter()
            .find(|f| f.key().eq_ignore_ascii_case(k) || f.label().eq_ignore_ascii_case(k))
    }
}

/// The part number of item `o`'s first part reference, its own or its device's.
pub fn part_number(doc: &Document, o: &Object) -> String {
    crate::part_reference::references(doc, crate::placement3d::part_holder(doc, o).id)
        .first()
        .map(|r| r.text(crate::part_reference::NUMBER_KEY).to_string())
        .unwrap_or_default()
}

/// Whether item `o` is an enclosure.
pub fn is_enclosure(o: &Object) -> bool {
    o.text(crate::function::DEFINITION_KEY) == crate::mechanics3d::ENCLOSURE_DEFINITION
}

/// The items of layout space `space` an export takes: those not hidden (ADR-0143).
pub(crate) fn shown(doc: &Document, space: ObjectId) -> Vec<&Object> {
    p3::items_in(doc, space)
        .into_iter()
        .filter(|o| !crate::devices3d::hidden(doc, o))
        .collect()
}

/// The box of item `o` along the axes of its layout space: its model's, else its stored one.
pub(crate) fn world_box(doc: &Document, o: &Object, models: &Models<'_>) -> Option<(Vec3, Vec3)> {
    let (a, b) = models(o)
        .and_then(|m| m.bounds())
        .or_else(|| crate::collision3d::stored_bounds(doc, o))?;
    Some(box_of(&p3::world(doc, o), a, b))
}

/// The box around cuboid `a`…`b` moved by `t`.
pub(crate) fn box_of(t: &Rigid, a: Vec3, b: Vec3) -> (Vec3, Vec3) {
    let mut lo = t.apply(a);
    let mut hi = lo;
    for x in [a.x, b.x] {
        for y in [a.y, b.y] {
            for z in [a.z, b.z] {
                let p = t.apply(v3(x, y, z));
                lo = v3(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z));
                hi = v3(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z));
            }
        }
    }
    (lo, hi)
}

/// Item `o` with mesh `positions`, `triangles`.
pub(crate) fn named(
    doc: &Document,
    o: &Object,
    (positions, triangles): (Vec<Vec3>, Vec<[u32; 3]>),
) -> Solid {
    Solid {
        item: Some(o.id),
        name: crate::devices3d::label(doc, o),
        device_tag: crate::function::Function(o)
            .block(crate::identifier::Block::Device)
            .to_string(),
        part: part_number(doc, o),
        enclosure: is_enclosure(o),
        positions,
        triangles,
        colors: Vec::new(),
    }
}

/// Item `o` as a solid: its mesh at detail 3, its cuboid at 2; none without either.
pub(crate) fn solid_of(
    doc: &Document,
    o: &Object,
    models: &Models<'_>,
    detail: u8,
) -> Option<Solid> {
    if detail < 3 {
        let (lo, hi) = world_box(doc, o, models)?;
        return Some(named(doc, o, cuboid(lo, hi)));
    }
    let m = models(o)?.transformed(&p3::world(doc, o));
    let colors = m.faces.iter().filter_map(|f| {
        Some(FaceColor {
            first: f.first,
            count: f.count,
            rgba: f.color?,
        })
    });
    Some(Solid {
        colors: colors.collect(),
        ..named(doc, o, (m.positions, m.triangles))
    })
}

/// One cuboid around all of `solids` (P3D-047, degree 1).
pub(crate) fn one_cuboid(solids: &[Solid]) -> Option<Solid> {
    let (lo, hi) = solids
        .iter()
        .filter_map(Solid::bounds)
        .reduce(content::around)?;
    let (positions, triangles) = cuboid(lo, hi);
    Some(Solid {
        enclosure: solids.iter().any(|s| s.enclosure),
        positions,
        triangles,
        ..Solid::default()
    })
}

/// The solids of layout space `space` at degree of detailing `detail` (ADR-0143): hidden
/// items left out; items without a model are skipped at detail 3 and taken by their bounds at
/// 2.
pub fn solids(doc: &Document, space: ObjectId, models: &Models<'_>, detail: u8) -> Vec<Solid> {
    let out: Vec<Solid> = shown(doc, space)
        .into_iter()
        .filter_map(|o| solid_of(doc, o, models, detail))
        .collect();
    if detail > 1 {
        return out;
    }
    let name = doc
        .get(space)
        .map(|s| s.text(crate::layout_space::NAME_KEY).to_string())
        .unwrap_or_default();
    one_cuboid(&out)
        .map(|s| Solid { name, ..s })
        .into_iter()
        .collect()
}

/// The layout spaces an export takes (AUTO-029): those named (with a structure identifier
/// where several share the name), every one when none is named.
pub fn spaces(doc: &Document, names: &[(String, String)]) -> Result<Vec<ObjectId>, String> {
    let all = crate::layout_space::layout_spaces(doc);
    if names.is_empty() {
        return Ok(all.iter().map(|s| s.id).collect());
    }
    let mut out = Vec::new();
    for (name, structure) in names {
        let found: Vec<&&Object> = all
            .iter()
            .filter(|s| {
                s.text(crate::layout_space::NAME_KEY)
                    .eq_ignore_ascii_case(name.trim())
            })
            .filter(|s| {
                structure.trim().is_empty()
                    || crate::layout_space::structure_blocks()
                        .any(|b| s.text(b.key()).eq_ignore_ascii_case(structure.trim()))
            })
            .collect();
        if found.is_empty() {
            return Err(format!("The project has no layout space {name}"));
        }
        out.extend(found.iter().map(|s| s.id));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Change, Session};
    use crate::props::{PropertyRegistry, class};
    use std::sync::Arc;

    #[test]
    fn degrees_of_detailing() {
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let (space, c) = crate::layout_space::create(&s.doc, root_id, "BR1", "").unwrap();
        s.commit("ls", vec![c]).unwrap();
        let mut st = |_m: &Model| Ok("0".repeat(64));
        let (_, _, c) = crate::mechanics3d::enclosure(
            &s.doc,
            space,
            &Rigid::IDENTITY,
            (800.0, 300.0, 1000.0),
            crate::mechanics3d::EnclosureType::Body,
            &mut st,
        )
        .unwrap();
        s.commit("enc", c).unwrap();
        let models = |_: &Object| {
            Some(Arc::new(Model::cuboid(
                v3(0.0, 0.0, 0.0),
                v3(10.0, 10.0, 10.0),
            )))
        };
        let three = solids(&s.doc, space, &models, 3);
        let two = solids(&s.doc, space, &models, 2);
        let one = solids(&s.doc, space, &models, 1);
        assert!(!three.is_empty());
        assert_eq!(two.len(), three.len());
        assert_eq!(one.len(), 1);
        assert!(one[0].enclosure);
        assert_eq!(
            spaces(&s.doc, &[("br1".into(), String::new())]).unwrap(),
            [space]
        );
        assert!(spaces(&s.doc, &[("BR9".into(), String::new())]).is_err());
    }
}
