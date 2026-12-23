//! Design spaces (T8.29, ADR-0143; spec MFG-039, MFG-040): enclosure geometry modelled in
//! another CAD system imported as a protected layout space with mounting surfaces and field
//! sizes generated on its panels, and the designed layout space exported back as one STEP
//! file per placed part with an XML placement list.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use seized_geom::model3d::{Model, Rigid};
use seized_geom::view3d::v3;

use crate::command::Change;
use crate::export3d::{self as ex, Context, Curve, DesignScheme, Solid, content};
use crate::logic3d as lg;
use crate::machining::{self as mc, Named, Output, Subdirectories};
use crate::object::{Document, Object, ObjectId};
use crate::placement3d as p3;
use crate::value::Value;

/// A row of the import scheme's table (MFG-039): what the CAD designation `designation`
/// (wildcards `*` and `?` allowed) becomes.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Assignment {
    pub designation: String,
    pub definition: String,
    /// The item's name; empty keeps the designation.
    pub item: String,
}

/// The design space import scheme (MFG-039), per user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportScheme {
    /// The degree of detailing, 1 (coarse) to 5.
    pub detail: u8,
    pub assignments: Vec<Assignment>,
}

impl Default for ImportScheme {
    fn default() -> Self {
        ImportScheme {
            detail: 3,
            assignments: Vec::new(),
        }
    }
}

impl ImportScheme {
    pub const GROUP: &'static str = "import3d.design_space";

    /// What the first matching row says of `designation`.
    pub fn assignment(&self, designation: &str) -> Option<&Assignment> {
        self.assignments
            .iter()
            .find(|a| crate::plc_import::wildcard(&a.designation, designation))
    }

    /// Keeps `a` for its designation: in place of the row with the same one, else before the
    /// rows with wildcards that would match it first.
    pub fn assign(&mut self, a: Assignment) {
        let same = |r: &Assignment| r.designation.eq_ignore_ascii_case(&a.designation);
        match self.assignments.iter().position(same) {
            Some(k) => self.assignments[k] = a,
            None => self.assignments.insert(0, a),
        }
    }
}

/// An imported object as the define items dialog leaves it (MFG-039).
#[derive(Debug, Clone)]
pub struct Defined<'a> {
    pub imported: p3::Imported,
    pub model: &'a Model,
    pub definition: String,
    /// The enclosure stands on it: its underside is the placement area.
    pub base: bool,
}

/// Design space import (MFG-039): a new layout space named after the file holding an
/// enclosure (function definition *enclosure*) with the imported items directly below it,
/// protected, each with mounting surfaces on its large planar faces and their bounding
/// rectangles as field sizes. The enclosure's placement area lies under the items it stands
/// on, under all of them when none is named.
pub fn import(
    doc: &Document,
    root: ObjectId,
    file_name: &str,
    items: &[Defined<'_>],
) -> Result<(ObjectId, Vec<Change>), String> {
    let plain: Vec<p3::Imported> = items.iter().map(|i| i.imported.clone()).collect();
    let (space, mut changes) = p3::import(doc, root, file_name, &plain, "")?;
    let mut enclosure = p3::new_item(
        space,
        "Enclosure",
        "",
        &Rigid::IDENTITY,
        crate::mechanics3d::ENCLOSURE_DEFINITION,
    );
    if let Change::SetProp {
        key,
        value: Some(v),
        ..
    } = crate::protection::set_source(&enclosure, crate::protection::Source::Import3d, true)
    {
        enclosure.props.insert_raw(&key, 0, v);
    }
    let enclosure_id = enclosure.id;
    let mut logic = Vec::new();
    let imported = changes.iter_mut().filter_map(|c| match c {
        Change::Insert(o) if p3::is_item(o) => Some(o),
        _ => None,
    });
    for (o, item) in imported.zip(items) {
        o.parent = Some(enclosure_id);
        o.props.insert_raw(
            crate::function::DEFINITION_KEY,
            0,
            Value::Text(item.definition.clone()),
        );
        for mut surface in lg::generate_surfaces(o.id, item.model) {
            let pts = lg::outline(&surface);
            let (w, h) = pts
                .iter()
                .fold((0.0f64, 0.0f64), |(w, h), (x, y)| (w.max(*x), h.max(*y)));
            surface
                .props
                .insert_raw(lg::FIELD_KEY, 0, Value::Text(format!("0,0,{w},{h}")));
            logic.push(Change::Insert(surface));
        }
    }
    let named = items.iter().any(|i| i.base);
    let base = items
        .iter()
        .filter(|i| i.base || !named)
        .filter_map(|i| {
            let (a, b) = i.model.bounds()?;
            Some(ex::box_of(&i.imported.placement, a, b))
        })
        .reduce(content::around);
    if let Some((lo, hi)) = base {
        // Seen from below, so that its Z points down onto what it is placed on.
        let frame = Rigid::from_frame(
            v3(lo.x, hi.y, lo.z),
            v3(1.0, 0.0, 0.0),
            v3(0.0, -1.0, 0.0),
            v3(0.0, 0.0, -1.0),
        );
        logic.push(Change::Insert(lg::placement_area(
            enclosure_id,
            &frame,
            hi.x - lo.x,
            hi.y - lo.y,
        )));
    }
    // The enclosure after its layout space, before the items below it.
    changes.insert(1, Change::Insert(enclosure));
    changes.extend(logic);
    Ok((space, changes))
}

/// One placed part of a design space export (MFG-040).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Placed {
    /// The STEP file's name, unique in the export.
    pub file: String,
    pub name: String,
    pub device_tag: String,
    pub part: String,
    pub enclosure: bool,
    /// The part's mesh in the item's own coordinates, so the receiving CAD system places one
    /// file wherever the same part sits.
    pub solids: Vec<Solid>,
    pub curves: Vec<Curve>,
    /// Where the item sits in the layout space.
    pub placement: Rigid,
    /// The machined fields of the item (imported panels and added items alike), in the
    /// machining list's field coordinates (ADR-0126).
    pub fields: Vec<mc::Field>,
}

/// The design space export of layout space `space` (MFG-040): every visible item with a
/// model or stored bounds, terminal strips and macros simplified as the scheme asks, then
/// the routed connections and the auxiliary elements as a part each. Items with no geometry
/// are left out.
pub fn export(
    c: &Context<'_>,
    space: ObjectId,
    scheme: &DesignScheme,
    zero: mc::Zero,
    outline: &mut mc::OutlineResolver<'_>,
) -> Vec<Placed> {
    let doc = c.doc;
    let items = ex::shown(doc, space);
    let blocks = content::blocks(c, space, &items, &scheme.step);
    let replaced: HashSet<ObjectId> = blocks.iter().flat_map(|b| b.members.clone()).collect();
    let part = |solid: Solid, placement: Rigid, ids: &[ObjectId]| Placed {
        name: solid.name.clone(),
        device_tag: solid.device_tag.clone(),
        part: solid.part.clone(),
        enclosure: solid.enclosure,
        solids: vec![solid],
        placement,
        fields: mc::fields(doc, ids, zero).fields,
        ..Placed::default()
    };
    let mut out: Vec<Placed> = Vec::new();
    for o in items.iter().filter(|o| !replaced.contains(&o.id)) {
        let model = (c.models)(o).filter(|_| !content::as_cuboid(o, &scheme.step));
        let mesh = match model {
            Some(m) => (m.positions.clone(), m.triangles.clone()),
            None => {
                let Some((a, b)) = crate::collision3d::stored_bounds(doc, o) else {
                    continue;
                };
                ex::cuboid(a, b)
            }
        };
        out.push(part(ex::named(doc, o, mesh), p3::world(doc, o), &[o.id]));
    }
    for b in &blocks {
        out.push(part(content::block_solid(b), Rigid::IDENTITY, &b.members));
    }
    if scheme.step.connections {
        let solids = content::connections(doc, space);
        if !solids.is_empty() {
            out.push(Placed {
                name: "Routing connections".into(),
                solids,
                ..Placed::default()
            });
        }
    }
    if scheme.step.auxiliary {
        let mut curves = content::auxiliary(doc, space, c.tolerance);
        curves.extend(content::cutouts(doc, space, outline));
        if !curves.is_empty() {
            out.push(Placed {
                name: "Auxiliary elements".into(),
                curves,
                ..Placed::default()
            });
        }
    }
    let naming = Output {
        directory: String::new(),
        naming: scheme.step_naming.clone(),
        subdirectories: Subdirectories::None,
    };
    let around: Vec<&Object> = doc.get(space).into_iter().chain(c.project).collect();
    let named: Vec<Named<'_>> = out
        .iter()
        .map(|p| Named {
            objects: p
                .solids
                .first()
                .and_then(|s| doc.get(s.item?))
                .into_iter()
                .chain(around.iter().copied())
                .collect(),
            label: p.name.clone(),
        })
        .collect();
    let files = naming.paths(&named, "stp", c.format);
    for (p, file) in out.iter_mut().zip(files) {
        p.file = file;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::object::Object;
    use crate::props::{PropertyRegistry, class};
    use seized_geom::model3d::{FaceGroup, FaceKind, Rigid};
    use seized_geom::view3d::v3;

    #[test]
    fn an_imported_enclosure_has_mounting_surfaces_on_its_panels() {
        // MFG-039 AC: the panels get mounting surfaces with field sizes; the items are
        // protected below an enclosure.
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        // A 600 × 400 × 2 plate whose top and bottom faces are planes.
        let mut m = Model::cuboid(v3(0.0, 0.0, 0.0), v3(600.0, 400.0, 2.0));
        m.faces = vec![FaceGroup {
            first: 0,
            count: m.triangles.len() as u32,
            kind: FaceKind::Plane {
                origin: v3(0.0, 0.0, 2.0),
                normal: v3(0.0, 0.0, 1.0),
            },
            color: None,
        }];
        let item = p3::Imported {
            name: "Rear panel".into(),
            hash: "0".repeat(64),
            placement: Rigid::IDENTITY,
        };
        let mut scheme = ImportScheme::default();
        scheme.assign(Assignment {
            designation: "Rear*".into(),
            definition: "mechanics/plate".into(),
            item: String::new(),
        });
        let defined = Defined {
            definition: scheme.assignment(&item.name).unwrap().definition.clone(),
            imported: item,
            model: &m,
            base: false,
        };
        let (space, c) = import(&s.doc, root_id, "Cabinet", &[defined]).unwrap();
        s.commit_system("import", c).unwrap();
        let enc = s.doc.children(space).find(|o| p3::is_item(o)).unwrap();
        assert_eq!(
            enc.text(crate::function::DEFINITION_KEY),
            crate::mechanics3d::ENCLOSURE_DEFINITION
        );
        let panel = s.doc.children(enc.id).find(|o| p3::is_item(o)).unwrap();
        assert!(crate::protection::protected(&s.doc, panel));
        let surfaces: Vec<&Object> = lg::of_item(&s.doc, panel.id)
            .into_iter()
            .filter(|o| lg::kind(o) == Some(lg::Kind::MountingSurface))
            .collect();
        assert!(!surfaces.is_empty());
        assert!(crate::machining::field_rect(&s.doc, surfaces[0]).is_some());
        assert_eq!(
            panel.text(crate::function::DEFINITION_KEY),
            "mechanics/plate"
        );
        // It stands on its underside.
        let area = lg::of_item(&s.doc, enc.id)
            .into_iter()
            .find(|o| lg::kind(o) == Some(lg::Kind::PlacementArea))
            .unwrap();
        let down = p3::placement(area).apply_direction(v3(0.0, 0.0, 1.0));
        assert!((down.z + 1.0).abs() < 1e-9);
        // MFG-040: the panel exported in its own coordinates; the enclosure, which has no
        // geometry of its own, is not a part.
        let models = |o: &Object| (o.id == panel.id).then(|| std::sync::Arc::new(m.clone()));
        let en = || crate::value::Lang::new("en");
        let context = Context {
            doc: &s.doc,
            project: s.doc.get(root_id),
            models: &models,
            completion: &Default::default(),
            format: &crate::value::DisplayFormat::new(en(), en()),
            tolerance: 1.0,
        };
        let scheme = DesignScheme::default();
        let parts = export(&context, space, &scheme, mc::Zero::default(), &mut |_| None);
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].file, "Rear panel.stp");
        assert_eq!(parts[0].solids[0].positions, m.positions);
        assert_eq!(parts[0].solids[0].item, Some(panel.id));
    }
}
