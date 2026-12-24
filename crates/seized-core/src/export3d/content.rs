//! What a STEP export of a layout space writes (P3D-047, MFG-040, ADR-0246): the items split
//! by enclosure, only those seen from outside, terminal strips and macros simplified, and
//! the auxiliary lines and routed connections that are asked for.

use std::collections::HashSet;

use super::{Context, Curve, ExportFile, Solid, StepOptions, is_enclosure, solid_of, world_box};
use crate::collision3d as c3;
use crate::drilling as dr;
use crate::logic3d::{self as lg, Kind};
use crate::machining as mc;
use crate::mechanics3d as m3;
use crate::model_view::Models;
use crate::object::{Document, Object, ObjectId};
use crate::placement3d as p3;
use crate::routing_aids3d as aids;
use crate::simplified3d::Block;
use seized_geom::view3d::{Mesh, Vec3, v3};

/// How far an item must stand out of its enclosure to count as seen from outside (mm):
/// more than the rounding of a STEP file or a gasket's play.
const PROTRUSION: f64 = 0.5;
/// The diameter of a routed connection whose wire part has none (mm).
const WIRE: f64 = 2.0;
/// The faces round a connection's tube.
const WIRE_SIDES: usize = 8;

fn is_panel(o: &Object) -> bool {
    o.text(crate::function::DEFINITION_KEY) == m3::MOUNTING_PANEL_DEFINITION
}

/// `o` and the items it is mounted on, nearest first.
pub(super) fn mounted_on<'a>(doc: &'a Document, o: &'a Object) -> Vec<&'a Object> {
    let mut out = vec![o];
    // The bound keeps a damaged project's parent cycle from hanging the export.
    while let Some(p) = out
        .last()
        .and_then(|o| doc.get(o.parent?))
        .filter(|p| p3::is_item(p) && out.len() < 256)
    {
        out.push(p);
    }
    out
}

/// The enclosure `o` belongs to, the outermost one, else the free mounting panel it stands
/// on: a file of its own with *separate export per enclosure*.
fn housing<'a>(doc: &'a Document, o: &'a Object) -> Option<&'a Object> {
    let up = mounted_on(doc, o);
    up.iter()
        .rfind(|o| is_enclosure(o))
        .or_else(|| up.last().filter(|o| is_panel(o)))
        .copied()
}

fn outside((lo, hi): (Vec3, Vec3), (a, b): (Vec3, Vec3)) -> bool {
    a.x < lo.x - PROTRUSION
        || a.y < lo.y - PROTRUSION
        || a.z < lo.z - PROTRUSION
        || b.x > hi.x + PROTRUSION
        || b.y > hi.y + PROTRUSION
        || b.z > hi.z + PROTRUSION
}

/// The box around two boxes.
pub(crate) fn around((lo, hi): (Vec3, Vec3), (a, b): (Vec3, Vec3)) -> (Vec3, Vec3) {
    (
        v3(lo.x.min(a.x), lo.y.min(a.y), lo.z.min(a.z)),
        v3(hi.x.max(b.x), hi.y.max(b.y), hi.z.max(b.z)),
    )
}

/// The world box of an enclosure or panel with its direct components: what hides the rest.
fn shell(
    doc: &Document,
    housing: &Object,
    items: &[&Object],
    models: &Models<'_>,
) -> Option<(Vec3, Vec3)> {
    items
        .iter()
        .filter(|o| o.id == housing.id || o.parent == Some(housing.id))
        .filter_map(|o| world_box(doc, o, models))
        .reduce(around)
}

/// The items of `items` seen while their enclosures are closed (P3D-047): the enclosure or
/// free panel, what is directly on it, and what stands out of it (a pilot light in the
/// door); everything that has no enclosure.
fn external<'a>(doc: &'a Document, items: &[&'a Object], models: &Models<'_>) -> Vec<&'a Object> {
    let mut shells: std::collections::HashMap<ObjectId, Option<(Vec3, Vec3)>> = Default::default();
    items
        .iter()
        .copied()
        .filter(|o| {
            let Some(h) = housing(doc, o) else {
                return true;
            };
            if o.id == h.id || o.parent == Some(h.id) {
                return true;
            }
            let shell = *shells
                .entry(h.id)
                .or_insert_with(|| shell(doc, h, items, models));
            match (shell, world_box(doc, o, models)) {
                (Some(s), Some(b)) => outside(s, b),
                _ => true,
            }
        })
        .collect()
}

/// The mesh of a connection of `diameter` along `points`, closed at both ends.
fn wire(points: &[Vec3], diameter: f64) -> Mesh {
    let mut m = Mesh::tube(points, diameter / 2.0, WIRE_SIDES, [0.0; 4]);
    let (sides, last) = (WIRE_SIDES as u32, m.positions.len() as u32);
    if last > 0 {
        let end = last - sides;
        for s in 1..sides - 1 {
            m.triangles.push([0, s + 1, s]);
            m.triangles.push([end, end + s, end + s + 1]);
        }
    }
    m
}

/// The routed connections of layout space `space` as solids (P3D-047).
pub(crate) fn connections(doc: &Document, space: ObjectId) -> Vec<Solid> {
    let space = space.to_string();
    doc.of_class(crate::routing::CLASS)
        .filter(|r| r.text(crate::route3d::SPACE_KEY) == space)
        .filter_map(|r| {
            let k = doc.get(ObjectId::parse(r.text(crate::routing::ROUTED_KEY))?)?;
            let mut points = crate::route3d::route_points(r);
            points.dedup_by(|a, b| (*a - *b).length() < 1e-6);
            let m = wire(
                &points,
                crate::route3d::wire_diameter(doc, k).unwrap_or(WIRE),
            );
            (!m.triangles.is_empty()).then(|| Solid {
                item: Some(k.id),
                name: k.text(crate::connection_data::DESIGNATION_KEY).to_string(),
                positions: m.positions,
                triangles: m.triangles,
                ..Solid::default()
            })
        })
        .collect()
}

fn closed(name: &str, mut points: Vec<Vec3>) -> Curve {
    points.extend(points.first().copied());
    Curve {
        name: name.into(),
        points,
    }
}

/// The edges of a cuboid aid.
fn frame_curves(name: &str, c: &aids::Cuboid) -> Vec<Curve> {
    let s = c.size;
    let at = |x: f64, y: f64, z: f64| c.frame.apply(v3(x * s.x, y * s.y, z * s.z));
    let square = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
    let mut out: Vec<Curve> = [0.0, 1.0]
        .iter()
        .map(|z| closed(name, square.iter().map(|(x, y)| at(*x, *y, *z)).collect()))
        .collect();
    out.extend(square.iter().map(|(x, y)| Curve {
        name: name.into(),
        points: vec![at(*x, *y, 0.0), at(*x, *y, 1.0)],
    }));
    out
}

/// The auxiliary elements of layout space `space` as lines (P3D-047): routing paths, routing
/// ranges, wiring cut-outs, and the restricted placing and cut-out areas.
pub(crate) fn auxiliary(doc: &Document, space: ObjectId, tolerance: f64) -> Vec<Curve> {
    let mut out: Vec<Curve> = crate::routing3d::all_paths(doc, space, tolerance)
        .into_iter()
        .map(|p| Curve {
            name: "Routing path".into(),
            points: vec![p.a, p.b],
        })
        .collect();
    for (_, c) in aids::ranges(doc, space) {
        out.extend(frame_curves("Routing range", &c));
    }
    for o in doc
        .of_class(aids::CUTOUT_CLASS)
        .filter(|o| p3::layout_space_of(doc, o) == Some(space))
    {
        if let Some(c) = aids::cuboid_of(doc, o) {
            out.extend(frame_curves("Wiring cut-out", &c));
        }
    }
    for surface in surfaces(doc, space) {
        let w = lg::world(doc, surface);
        for a in doc
            .children(surface.id)
            .filter(|o| o.class == c3::LOCKED_CLASS)
        {
            let Some([x, y, dx, dy]) = c3::rect(a) else {
                continue;
            };
            let name = if a.get(dr::RESTRICTED_KEY).is_some() {
                "Restricted cut-out area"
            } else {
                "Restricted placing area"
            };
            let corners = [(x, y), (x + dx, y), (x + dx, y + dy), (x, y + dy)];
            out.push(closed(
                name,
                corners.map(|(x, y)| w.apply(v3(x, y, 0.0))).to_vec(),
            ));
        }
    }
    out
}

fn surfaces(doc: &Document, space: ObjectId) -> Vec<&Object> {
    p3::items_in(doc, space)
        .into_iter()
        .flat_map(|i| lg::of_item(doc, i.id))
        .filter(|o| lg::kind(o) == Some(Kind::MountingSurface))
        .collect()
}

/// The outlines of the cut-outs of layout space `space` as lines on their mounting surfaces
/// (MFG-040): those of the drilling patterns and those placed by hand.
pub(crate) fn cutouts(
    doc: &Document,
    space: ObjectId,
    outline: &mut mc::OutlineResolver<'_>,
) -> Vec<Curve> {
    let mut out = Vec::new();
    for surface in surfaces(doc, space) {
        let w = lg::world(doc, surface);
        let placed = doc
            .children(surface.id)
            .filter_map(|o| Some(dr::cutout_of(o)?.0));
        for c in dr::surface_holes(doc, surface)
            .into_iter()
            .map(|h| h.cutout)
            .chain(placed)
        {
            let user = outline(&c.outline);
            let Some(contour) = mc::contour(&c, false, user.as_deref()) else {
                continue;
            };
            let points = flat(&contour)
                .into_iter()
                .map(|(x, y)| w.apply(v3(x, y, 0.0)))
                .collect();
            out.push(closed("Cut-out", points));
        }
    }
    out
}

/// A closed contour with its arcs as chords of at most 15°.
fn flat(contour: &[mc::Vertex]) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for (k, (x, y, bulge)) in contour.iter().enumerate() {
        out.push((*x, *y));
        let (x2, y2, _) = contour[(k + 1) % contour.len()];
        let (dx, dy) = (x2 - x, y2 - y);
        if bulge.abs() < 1e-9 || dx.hypot(dy) < 1e-9 {
            continue;
        }
        // The arc's centre lies on the chord's bisector; the bulge is tan(angle / 4).
        let angle = 4.0 * bulge.atan();
        let h = (1.0 - bulge * bulge) / (4.0 * bulge);
        let (cx, cy) = (x + dx / 2.0 - dy * h, y + dy / 2.0 + dx * h);
        let steps = (angle.abs() / 15f64.to_radians()).ceil() as u32;
        for s in 1..steps {
            let (sin, cos) = (angle * f64::from(s) / f64::from(steps)).sin_cos();
            let (rx, ry) = (x - cx, y - cy);
            out.push((cx + rx * cos - ry * sin, cy + rx * sin + ry * cos));
        }
    }
    out
}

/// The blocks that stand for some of `items` as `options` ask (P3D-047): a terminal strip as
/// one, and a cuboid per macro.
pub(crate) fn blocks(
    c: &Context<'_>,
    space: ObjectId,
    items: &[&Object],
    options: &StepOptions,
) -> Vec<Block> {
    let kept: HashSet<ObjectId> = items.iter().map(|o| o.id).collect();
    let mut replaced: HashSet<ObjectId> = HashSet::new();
    let mut out = crate::simplified3d::blocks(
        c.doc,
        space,
        options.strips_as_blocks,
        options.macros_as_cuboids,
        c.completion,
    );
    out.retain(|b| {
        let first = b.members[0];
        // An enclosure placed from a macro is no block: the export would be one cuboid.
        let holds_a_housing = b
            .members
            .iter()
            .filter_map(|id| c.doc.get(*id))
            .any(|o| is_enclosure(o) || is_panel(o));
        if holds_a_housing || !kept.contains(&first) || replaced.contains(&first) {
            return false;
        }
        replaced.extend(&b.members);
        true
    });
    out
}

/// Whether `o` is drawn as its cuboid: rails and wire ducts go with the macros.
pub(crate) fn as_cuboid(o: &Object, options: &StepOptions) -> bool {
    options.macros_as_cuboids && m3::length_kind(o).is_some()
}

/// `items` as solids, simplified as `options` ask.
fn simplified(
    c: &Context<'_>,
    space: ObjectId,
    items: &[&Object],
    detail: u8,
    options: &StepOptions,
) -> Vec<(ObjectId, Solid)> {
    let blocks = blocks(c, space, items, options);
    let replaced: HashSet<ObjectId> = blocks.iter().flat_map(|b| b.members.clone()).collect();
    let mut out: Vec<(ObjectId, Solid)> = blocks
        .into_iter()
        .map(|b| (b.members[0], block_solid(&b)))
        .collect();
    for o in items.iter().filter(|o| !replaced.contains(&o.id)) {
        let detail = if as_cuboid(o, options) { 2 } else { detail };
        out.extend(solid_of(c.doc, o, c.models, detail).map(|s| (o.id, s)));
    }
    out
}

pub(crate) fn block_solid(b: &Block) -> Solid {
    let (positions, triangles) = super::cuboid(b.min, b.max);
    Solid {
        item: Some(b.members[0]),
        name: b.label.clone(),
        positions: positions.into_iter().map(|p| b.at.apply(p)).collect(),
        triangles,
        ..Solid::default()
    }
}

/// The STEP files of layout space `space` under `scheme` (P3D-047): one per enclosure and
/// free mounting panel and one for what belongs to neither, or a single one.
pub fn step_files(c: &Context<'_>, space: ObjectId, scheme: &super::Scheme) -> Vec<ExportFile> {
    let (doc, models) = (c.doc, c.models);
    let mut items = super::shown(doc, space);
    let shells: Vec<(ObjectId, (Vec3, Vec3))> = if scheme.per_enclosure {
        let mut out: Vec<(ObjectId, (Vec3, Vec3))> = Vec::new();
        for h in items.iter().filter_map(|o| housing(doc, o)) {
            if out.iter().all(|(id, _)| *id != h.id)
                && let Some(b) = shell(doc, h, &items, models)
            {
                out.push((h.id, b));
            }
        }
        out
    } else {
        Vec::new()
    };
    if scheme.external_only {
        items = external(doc, &items, models);
    }
    let mut files: Vec<ExportFile> = shells
        .iter()
        .filter_map(|(id, _)| doc.get(*id))
        .map(|h| ExportFile {
            housing: Some(h.id),
            label: crate::devices3d::label(doc, h),
            ..ExportFile::default()
        })
        .collect();
    files.push(ExportFile::default());
    let rest = files.len() - 1;
    let of_item = |id: ObjectId| {
        doc.get(id)
            .and_then(|o| housing(doc, o))
            .and_then(|h| shells.iter().position(|(s, _)| *s == h.id))
            .unwrap_or(rest)
    };
    // Lines and wires belong to the enclosure they start in.
    let at_point = |p: Option<&Vec3>| {
        p.and_then(|p| shells.iter().position(|(_, s)| !outside(*s, (*p, *p))))
            .unwrap_or(rest)
    };
    let detail = scheme.detail.clamp(1, 3);
    for (id, solid) in simplified(c, space, &items, detail.max(2), &scheme.step) {
        files[of_item(id)].solids.push(solid);
    }
    if detail == 1 {
        for f in &mut files {
            f.solids = super::one_cuboid(&f.solids).into_iter().collect();
        }
    }
    if scheme.step.connections {
        for s in connections(doc, space) {
            files[at_point(s.positions.first())].solids.push(s);
        }
    }
    if scheme.step.auxiliary {
        for line in auxiliary(doc, space, c.tolerance) {
            files[at_point(line.points.first())].curves.push(line);
        }
    }
    files.retain(|f| !f.solids.is_empty() || !f.curves.is_empty());
    files
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Change, Session};
    use crate::export3d::ifc::{self, IfcObject, IfcValue, ObjectRule, Source, ValueType};
    use crate::export3d::{Format, Scheme};
    use crate::props::{PropertyRegistry, class};
    use crate::value::{DisplayFormat, Lang, Value};
    use seized_geom::model3d::{Model, Rigid};
    use std::collections::HashMap;
    use std::sync::Arc;

    const SIZE: (f64, f64, f64) = (800.0, 300.0, 1000.0);

    struct Fixture {
        s: Session,
        space: ObjectId,
        root: ObjectId,
        models: HashMap<String, Arc<Model>>,
    }

    impl Fixture {
        fn new() -> Fixture {
            let root = Object::new(class::PROJECT);
            let root_id = root.id;
            let mut s = Session::new(Document::new(), PropertyRegistry::standard());
            s.commit_system("p", vec![Change::Insert(root)]).unwrap();
            let (space, c) = crate::layout_space::create(&s.doc, root_id, "BR1", "").unwrap();
            s.commit("ls", vec![c]).unwrap();
            Fixture {
                s,
                space,
                root: root_id,
                models: HashMap::new(),
            }
        }

        /// An enclosure of [`SIZE`] at `x` and its mounting panel.
        fn enclosure(&mut self, x: f64, kind: m3::EnclosureType) -> (ObjectId, ObjectId) {
            let models = &mut self.models;
            let mut store = |m: &Model| {
                let hash = format!("{:064x}", models.len());
                models.insert(hash.clone(), Arc::new(m.clone()));
                Ok(hash)
            };
            let at = Rigid {
                translation: v3(x, 0.0, 0.0),
                ..Rigid::IDENTITY
            };
            let (e, panel, c) =
                m3::enclosure(&self.s.doc, self.space, &at, SIZE, kind, &mut store).unwrap();
            self.s.commit("enclosure", c).unwrap();
            (e, panel)
        }

        /// An item named `name` on `parent`, a cuboid `lo`…`hi` in the parent's coordinates.
        fn item(&mut self, parent: ObjectId, name: &str, lo: Vec3, hi: Vec3) -> ObjectId {
            let hash = format!("{:064x}", self.models.len());
            self.models
                .insert(hash.clone(), Arc::new(Model::cuboid(lo, hi)));
            let o = p3::new_item(parent, name, &hash, &Rigid::IDENTITY, "mechanics/plate");
            let id = o.id;
            self.s.commit(name, vec![Change::Insert(o)]).unwrap();
            id
        }

        fn child(&self, of: ObjectId, definition: &str) -> ObjectId {
            self.s
                .doc
                .children(of)
                .find(|o| o.text(crate::function::DEFINITION_KEY) == definition)
                .unwrap()
                .id
        }

        fn with<R>(&self, f: impl FnOnce(&Context<'_>) -> R) -> R {
            let models = |o: &Object| self.models.get(o.text(p3::MODEL_KEY)).cloned();
            f(&Context {
                doc: &self.s.doc,
                project: self.s.doc.get(self.root),
                models: &models,
                completion: &Default::default(),
                format: &DisplayFormat::new(Lang::new("en"), Lang::new("en")),
                tolerance: 1.0,
            })
        }

        fn files(&self, scheme: &Scheme) -> Vec<ExportFile> {
            self.with(|c| step_files(c, self.space, scheme))
        }

        fn elements(&self, scheme: &Scheme) -> Vec<ifc::Element> {
            self.with(|c| ifc::elements(c, self.space, scheme)).unwrap()
        }
    }

    /// The names after the grouping sign.
    fn names(f: &ExportFile) -> Vec<&str> {
        f.solids
            .iter()
            .map(|s| s.name.rsplit(' ').next().unwrap_or_default())
            .collect()
    }

    #[test]
    fn a_file_per_enclosure_shows_what_is_seen_from_outside() {
        // P3D-047: separate export per enclosure and free panel; the external representation
        // is the enclosure, what is directly on it, and what stands out of it.
        let mut f = Fixture::new();
        let (first, panel) = f.enclosure(0.0, m3::EnclosureType::Component);
        f.enclosure(2000.0, m3::EnclosureType::Body);
        let door = f.child(first, m3::DOOR_DEFINITION);
        f.item(panel, "inside", v3(0.0, 0.0, 3.0), v3(50.0, 50.0, 90.0));
        f.item(door, "lamp", v3(90.0, -20.0, 500.0), v3(110.0, 10.0, 520.0));
        f.item(
            f.space,
            "crate",
            v3(0.0, -900.0, 0.0),
            v3(10.0, -800.0, 10.0),
        );
        let mut scheme = Scheme::shipped(Format::Step);
        let files = f.files(&scheme);
        assert_eq!(files.len(), 3);
        assert!(names(&files[0]).contains(&"lamp") && names(&files[0]).contains(&"Door"));
        assert!(!names(&files[0]).contains(&"inside"));
        assert_eq!(names(&files[2]), ["crate"], "what belongs to neither");
        assert_eq!(files[2].housing, None);
        scheme.external_only = false;
        assert!(names(&f.files(&scheme)[0]).contains(&"inside"));
        scheme.per_enclosure = false;
        assert_eq!(f.files(&scheme).len(), 1);
        scheme.detail = 1;
        assert_eq!(f.files(&scheme)[0].solids.len(), 1);
    }

    #[test]
    fn auxiliary_elements_and_connections_on_request() {
        let mut f = Fixture::new();
        let (_, panel) = f.enclosure(0.0, m3::EnclosureType::Body);
        let path = crate::routing3d::manual_path(
            f.space,
            v3(100.0, 100.0, 100.0),
            v3(400.0, 100.0, 100.0),
        )
        .unwrap();
        let surface = lg::of_item(&f.s.doc, panel)
            .into_iter()
            .find(|o| lg::kind(o) == Some(Kind::MountingSurface))
            .unwrap()
            .clone();
        let area = dr::restricted_area(&surface, 10.0, 10.0, 30.0, 20.0).unwrap();
        // A routed connection, from a connection object and its routing object.
        let mut k = Object::new(crate::connection::CLASS);
        k.parent = Some(f.root);
        k.props.insert_raw(
            crate::connection_data::DESIGNATION_KEY,
            0,
            Value::Text("W1".into()),
        );
        let mut r = Object::new(crate::routing::CLASS);
        r.parent = Some(f.root);
        for (key, text) in [
            (crate::route3d::SPACE_KEY, f.space.to_string()),
            (crate::routing::ROUTED_KEY, k.id.to_string()),
            (
                crate::route3d::POINTS_KEY,
                "100,100,100;400,100,100;400,100,500".to_string(),
            ),
        ] {
            r.props.insert_raw(key, 0, Value::Text(text));
        }
        f.s.commit_system("aids", [path, area, k, r].map(Change::Insert).to_vec())
            .unwrap();
        let mut scheme = Scheme::shipped(Format::Step);
        let plain = f.files(&scheme);
        assert!(plain[0].curves.is_empty() && !names(&plain[0]).contains(&"W1"));
        scheme.step.auxiliary = true;
        scheme.step.connections = true;
        let files = f.files(&scheme);
        assert_eq!(files.len(), 1, "they lie in the enclosure");
        let lines: Vec<&str> = files[0].curves.iter().map(|c| c.name.as_str()).collect();
        assert!(lines.contains(&"Routing path"));
        let area = files[0]
            .curves
            .iter()
            .find(|c| c.name == "Restricted cut-out area")
            .unwrap();
        assert_eq!(area.points.len(), 5);
        // The wire is a closed solid: every edge is used once in each direction.
        let wire = files[0].solids.iter().find(|s| s.name == "W1").unwrap();
        let mut edges: HashMap<(u32, u32), i32> = HashMap::new();
        for t in &wire.triangles {
            for k in 0..3 {
                *edges.entry((t[k], t[(k + 1) % 3])).or_default() += 1;
            }
        }
        assert!(
            edges
                .iter()
                .all(|((a, b), n)| *n == 1 && edges.get(&(*b, *a)) == Some(&1))
        );
        let m = Model {
            positions: wire.positions.clone(),
            triangles: wire.triangles.clone(),
            ..Model::default()
        };
        assert!(m.signed_volume() > 0.0, "its faces point outwards");
    }

    #[test]
    fn arcs_of_a_cut_out_become_chords() {
        let c = dr::Cutout {
            kind: dr::DrillType::Drill,
            subtype: dr::Subtype::Square,
            at: (10.0, 5.0),
            angle: 0.0,
            dimensions: [8.0, 0.0, 0.0],
            outline: String::new(),
            always: false,
        };
        let points = flat(&mc::contour(&c, false, None).unwrap());
        assert_eq!(points.len(), 24);
        assert!(
            points
                .iter()
                .all(|(x, y)| ((x - 10.0).hypot(y - 5.0) - 4.0).abs() < 1e-9)
        );
    }

    #[test]
    fn ifc_enclosures_have_their_door_open_and_the_mapped_properties() {
        // P3D-047: the largest extension with an open door; the default scheme gives the
        // enclosures' graphics and dimensions and only the properties of the rest.
        let mut f = Fixture::new();
        let (first, panel) = f.enclosure(0.0, m3::EnclosureType::Component);
        let door = f.child(first, m3::DOOR_DEFINITION);
        f.item(door, "lamp", v3(90.0, -20.0, 500.0), v3(110.0, 0.0, 520.0));
        f.item(panel, "breaker", v3(0.0, 0.0, 3.0), v3(50.0, 50.0, 90.0));
        let mut scheme = Scheme::shipped(Format::Ifc);
        let e = f.elements(&scheme);
        assert_eq!(e[0].object, IfcObject::ElectricDistributionBoard);
        assert_eq!(e[0].solids.len(), 2, "body and door");
        let (lo, hi) = e[0]
            .solids
            .iter()
            .filter_map(Solid::bounds)
            .reduce(around)
            .unwrap();
        // The door is as deep in front of the enclosure as it is wide.
        assert!(
            (lo.y + SIZE.0).abs() < 5.0 && (hi.y - SIZE.1).abs() < 1e-6,
            "{lo:?} {hi:?}"
        );
        // Its dimensions are those of the closed enclosure with the lamp.
        let own = &e[0].sets[0].1;
        let depth = &own.iter().find(|(n, _)| n == "Depth").unwrap().1;
        assert_eq!(*depth, IfcValue::Number(ValueType::Length, SIZE.1 + 20.0));
        assert!(
            e[1..]
                .iter()
                .all(|e| e.solids.is_empty() && e.inside == Some(0))
        );
        // The same door hinged in a turned enclosure still opens away from it.
        scheme.ifc.objects.push(ObjectRule {
            source: Source::Function,
            key: p3::NAME_KEY.into(),
            value: "l*".into(),
            object: IfcObject::ElectricAppliance,
            graphics: true,
        });
        let e = f.elements(&scheme);
        let lamp = e.iter().find(|e| e.name.ends_with("lamp")).unwrap();
        assert_eq!(lamp.object, IfcObject::ElectricAppliance);
        let (a, b) = lamp.solids[0].bounds().unwrap();
        assert!(
            b.y < -80.0 && a.x < 0.0,
            "it moved with the door: {a:?} {b:?}"
        );
        assert!(f.with(|c| ifc::elements(c, f.root, &scheme)).is_err());
    }

    #[test]
    fn property_sets_from_a_table() {
        let rows = |t: &[[&str; 3]]| -> Vec<Vec<String>> {
            t.iter().map(|r| r.map(String::from).to_vec()).collect()
        };
        let sets = ifc::read_sets(&rows(&[
            ["Property set", "Property", "Unit"],
            ["Cabinet", "Width", "mm"],
            ["Cabinet", "Room", "IfcLabel"],
            ["Cabinet", "Fuse", "real"],
            ["", "", ""],
        ]))
        .unwrap();
        let types: Vec<ValueType> = sets.iter().map(|s| s.value_type).collect();
        assert_eq!(
            types,
            [ValueType::Length, ValueType::Label, ValueType::Real]
        );
        let e = ifc::read_sets(&rows(&[["A", "B", "mm"], ["A", "C", "furlong"]])).unwrap_err();
        assert!(e.contains("Row 2") && e.contains("furlong"));
    }

    #[test]
    fn a_global_id_is_the_compressed_uuid() {
        // Compared with ifcopenshell.guid.compress.
        let id = ObjectId::parse("ffffffff-ffff-ffff-ffff-ffffffffffff").unwrap();
        assert_eq!(ifc::global_id(id, ""), "3$$$$$$$$$$$$$$$$$$$$$");
        let id = ObjectId::parse("0192a3b4-c5d6-7e8f-9012-3456789abcde").unwrap();
        assert_eq!(ifc::global_id(id, ""), "01agEqnTP_Zv0ID5PuchpU");
        assert_ne!(ifc::global_id(id, "a"), ifc::global_id(id, "b"));
    }
}
