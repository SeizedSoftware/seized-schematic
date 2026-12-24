//! What a STEP file says around its geometry (ADR-0241): units, solids, names, colours and
//! where its representations and assemblies place each solid.

use std::collections::{HashMap, HashSet};

use seized_geom::model3d::Rigid;
use seized_geom::view3d::{Vec3, v3};

use super::curve::Frame;
use super::part21::{Exchange, Param, Record};

/// More placed solids than this and the file is refused: nested assemblies can multiply
/// without bound.
const MAX_PLACED: usize = 100_000;

/// A solid of the file and its shells.
#[derive(Debug, Clone)]
pub struct Solid {
    pub id: u64,
    pub name: String,
    pub shells: Vec<u64>,
    /// A surface model, which need not enclose anything.
    pub surface: bool,
}

/// A named coordinate system or plane of the file (HLIB-069).
#[derive(Debug, Clone, PartialEq)]
pub struct Aid {
    pub name: String,
    pub plane: bool,
    pub at: Rigid,
    pub node: Option<usize>,
}

/// A node of the product structure as the file places it: an assembly or a part, once per
/// occurrence.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Node {
    pub name: String,
    pub parent: Option<usize>,
    /// The product's custom properties, as name and text.
    pub props: Vec<(String, String)>,
}

/// Where the solids of a file are: each solid's places with the node it belongs to there,
/// the nodes, and whether the file is an assembly.
#[derive(Debug, Default)]
pub struct Placements {
    pub of: HashMap<u64, Vec<(Rigid, Option<usize>)>>,
    pub nodes: Vec<Node>,
    pub assembly: bool,
    pub aids: Vec<Aid>,
}

/// The file's entities, its lengths converted to mm and angles to radians.
pub struct File<'a> {
    data: Exchange<'a>,
    pub length: f64,
    pub angle: f64,
}

pub fn as_ref(p: Option<&Param>) -> Option<u64> {
    match p? {
        Param::Ref(id) => Some(*id),
        _ => None,
    }
}

pub fn as_real(p: Option<&Param>) -> Option<f64> {
    match p? {
        Param::Real(x) => Some(*x),
        Param::Integer(i) => Some(*i as f64),
        Param::Typed(_, p) => as_real(p.first()),
        _ => None,
    }
}

pub fn as_text(p: Option<&Param>) -> String {
    match p {
        Some(Param::Text(s)) => s.clone(),
        _ => String::new(),
    }
}

pub fn as_list<'p, 'a>(p: Option<&'p Param<'a>>) -> &'p [Param<'a>] {
    match p {
        Some(Param::List(l)) => l,
        _ => &[],
    }
}

/// `.F.`; anything else counts as true.
pub fn is_false(p: Option<&Param>) -> bool {
    matches!(p, Some(Param::Enumeration("F")))
}

/// Every entity reference in a parameter tree.
pub fn refs(p: &Param, out: &mut Vec<u64>) {
    match p {
        Param::Ref(id) => out.push(*id),
        Param::List(l) | Param::Typed(_, l) => l.iter().for_each(|x| refs(x, out)),
        _ => {}
    }
}

/// Every string in a parameter tree, in order.
pub fn strings(p: &Param) -> Vec<String> {
    match p {
        Param::Text(s) => vec![s.clone()],
        Param::List(l) | Param::Typed(_, l) => l.iter().flat_map(strings).collect(),
        _ => Vec::new(),
    }
}

impl<'a> File<'a> {
    pub fn new(data: Exchange<'a>) -> Result<File<'a>, String> {
        let mut f = File {
            data,
            length: 1.0,
            angle: 1.0,
        };
        f.length = f.length_unit()?;
        f.angle = f.angle_unit();
        Ok(f)
    }

    pub fn header(&self, name: &str) -> Option<&Record<'a>> {
        self.data.header.iter().find(|r| r.name == name)
    }

    /// The records of entity `id`: one for a simple entity, its parts for a complex one.
    pub fn records(&self, id: u64) -> &[Record<'a>] {
        self.data.entities.get(&id).map_or(&[], Vec::as_slice)
    }

    pub fn simple(&self, id: u64) -> Option<&Record<'a>> {
        match self.records(id) {
            [r] => Some(r),
            _ => None,
        }
    }

    /// The part `name` of entity `id`, which may be simple or complex.
    pub fn part(&self, id: u64, name: &str) -> Option<&Record<'a>> {
        self.records(id).iter().find(|r| r.name == name)
    }

    /// How an entity is named in a message: its type and number.
    pub fn describe(&self, id: u64) -> String {
        let names: Vec<&str> = self.records(id).iter().map(|r| r.name).collect();
        if names.is_empty() {
            format!("the missing entity #{id}")
        } else {
            format!("{} (#{id})", names.join(" "))
        }
    }

    fn named<'s>(&'s self, name: &'s str) -> impl Iterator<Item = (u64, &'s Record<'a>)> + 's {
        self.data.order.iter().filter_map(move |id| {
            self.simple(*id)
                .filter(|r| r.name == name)
                .map(|r| (*id, r))
        })
    }

    /// Millimetres per length unit of the file (ADR-0120): SI prefixes and the inch; a file
    /// without a length unit is taken to be in mm.
    fn length_unit(&self) -> Result<f64, String> {
        for id in &self.data.order {
            if self.part(*id, "LENGTH_UNIT").is_none() {
                continue;
            }
            if let Some(si) = self.part(*id, "SI_UNIT") {
                let prefix = match si.params.first() {
                    Some(Param::Enumeration(p)) => p.to_ascii_uppercase(),
                    _ => String::new(),
                };
                return match prefix.as_str() {
                    "" => Ok(1000.0),
                    "MILLI" => Ok(1.0),
                    "CENTI" => Ok(10.0),
                    "DECI" => Ok(100.0),
                    "MICRO" => Ok(0.001),
                    "KILO" => Ok(1_000_000.0),
                    p => Err(format!("The STEP length unit {p}METRE is not supported")),
                };
            }
            if let Some(c) = self.part(*id, "CONVERSION_BASED_UNIT") {
                let name = as_text(c.params.first());
                return match name.to_ascii_uppercase().trim_matches('\'') {
                    "INCH" => Ok(25.4),
                    "FOOT" => Ok(304.8),
                    // Some systems name the unit after the SI one it stands for.
                    "MILLIMETRE" | "MILLIMETER" | "MM" => Ok(1.0),
                    _ => Err(format!("The STEP length unit {name} is not supported")),
                };
            }
        }
        Ok(1.0)
    }

    /// Radians per angle unit of the file: the degree, where a unit is derived from it.
    fn angle_unit(&self) -> f64 {
        self.data
            .order
            .iter()
            .filter(|id| self.part(**id, "PLANE_ANGLE_UNIT").is_some())
            .find_map(|id| {
                // The representation's unit is the one a context assigns.
                let used = self.data.order.iter().any(|c| {
                    self.part(*c, "GLOBAL_UNIT_ASSIGNED_CONTEXT")
                        .is_some_and(|r| as_list(r.params.first()).contains(&Param::Ref(*id)))
                });
                if !used {
                    return None;
                }
                match self.part(*id, "CONVERSION_BASED_UNIT") {
                    Some(c) => {
                        let by = as_ref(c.params.get(1))
                            .and_then(|m| self.records(m).first())
                            .and_then(|m| as_real(m.params.first()));
                        Some(by.unwrap_or(1.0_f64.to_radians()))
                    }
                    None => Some(1.0),
                }
            })
            .unwrap_or(1.0)
    }

    /// The solids of the file with their shells: solid B-reps with or without voids, and
    /// surface models.
    pub fn solids(&self) -> Vec<Solid> {
        let mut out = Vec::new();
        for id in &self.data.order {
            let records = self.records(*id);
            let is = |n: &str| records.iter().any(|r| r.name == n);
            if ![
                "MANIFOLD_SOLID_BREP",
                "FACETED_BREP",
                "BREP_WITH_VOIDS",
                "SHELL_BASED_SURFACE_MODEL",
                "FACE_BASED_SURFACE_MODEL",
            ]
            .into_iter()
            .any(is)
            {
                continue;
            }
            let mut shells = Vec::new();
            for r in records {
                r.params.iter().for_each(|p| refs(p, &mut shells));
            }
            let name = records
                .iter()
                .flat_map(|r| &r.params)
                .find(|p| matches!(p, Param::Text(_)));
            out.push(Solid {
                id: *id,
                name: as_text(name),
                shells,
                surface: is("SHELL_BASED_SURFACE_MODEL") || is("FACE_BASED_SURFACE_MODEL"),
            });
        }
        out
    }

    /// The first product's name, for an item merged from several solids.
    pub fn product_name(&self) -> Option<String> {
        self.named("PRODUCT")
            .map(|(_, r)| as_text(r.params.get(1)))
            .find(|n| !n.is_empty())
    }

    /// The point of `id` (mm) when it is a cartesian point.
    pub fn point(&self, id: u64) -> Option<Vec3> {
        let r = self.simple(id).filter(|r| r.name == "CARTESIAN_POINT")?;
        let c = as_list(r.params.get(1));
        let x = |i: usize| as_real(c.get(i)).unwrap_or(0.0) * self.length;
        Some(v3(x(0), x(1), x(2)))
    }

    pub fn direction(&self, id: Option<u64>) -> Option<Vec3> {
        let r = self.simple(id?).filter(|r| r.name == "DIRECTION")?;
        let c = as_list(r.params.get(1));
        let x = |i: usize| as_real(c.get(i)).unwrap_or(0.0);
        let d = v3(x(0), x(1), x(2));
        (d.length() > 0.0).then(|| d.normalized())
    }

    /// An axis placement: origin (mm) and axes.
    pub fn frame(&self, id: u64) -> Option<Frame> {
        let r = self
            .simple(id)
            .filter(|r| matches!(r.name, "AXIS2_PLACEMENT_3D" | "AXIS1_PLACEMENT"))?;
        let origin = self.point(as_ref(r.params.get(1))?)?;
        let z = self
            .direction(as_ref(r.params.get(2)))
            .unwrap_or(v3(0.0, 0.0, 1.0));
        let x = self
            .direction(as_ref(r.params.get(3)))
            .unwrap_or(v3(1.0, 0.0, 0.0));
        Some(Frame::new(origin, z, x))
    }

    fn rigid(&self, id: u64) -> Option<Rigid> {
        let f = self.frame(id)?;
        Some(Rigid::from_frame(f.o, f.x, f.y, f.z))
    }

    /// The colours the file gives its faces, shells and solids, with their opacity.
    pub fn colors(&self) -> HashMap<u64, [u8; 4]> {
        let mut out = HashMap::new();
        for kind in ["STYLED_ITEM", "OVER_RIDING_STYLED_ITEM"] {
            for (_, r) in self.named(kind) {
                if let Some(item) = as_ref(r.params.get(2))
                    && let Some(c) = self.style_color(r)
                {
                    // An overriding style comes second and replaces the first.
                    out.insert(item, c);
                }
            }
        }
        out
    }

    fn style_color(&self, styled: &Record) -> Option<[u8; 4]> {
        let mut stack = Vec::new();
        refs(styled.params.get(1)?, &mut stack);
        let (mut color, mut opacity) = (None, 1.0);
        let mut seen = HashSet::new();
        while let Some(id) = stack.pop() {
            if !seen.insert(id) {
                continue;
            }
            for r in self.records(id) {
                match r.name {
                    // How edges are drawn, not the surface.
                    "CURVE_STYLE" | "POINT_STYLE" => {}
                    "COLOUR_RGB" => {
                        let c = |i: usize| as_real(r.params.get(i));
                        color = Some([c(1)?, c(2)?, c(3)?]);
                    }
                    "DRAUGHTING_PRE_DEFINED_COLOUR" | "PRE_DEFINED_COLOUR" => {
                        color = named_color(&as_text(r.params.first())).or(color);
                    }
                    "SURFACE_STYLE_TRANSPARENT" => {
                        opacity = 1.0 - as_real(r.params.first()).unwrap_or(0.0);
                    }
                    _ => r.params.iter().for_each(|p| refs(p, &mut stack)),
                }
            }
        }
        let [r, g, b] = color?;
        Some([r, g, b, opacity].map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8))
    }

    /// The representation of each product definition.
    fn product_shapes(&self) -> HashMap<u64, u64> {
        self.named("SHAPE_DEFINITION_REPRESENTATION")
            .filter_map(|(_, r)| {
                let shape = self.simple(as_ref(r.params.first())?)?;
                Some((as_ref(shape.params.get(2))?, as_ref(r.params.get(1))?))
            })
            .collect()
    }

    /// The name of the product each representation shows.
    fn product_names(&self) -> HashMap<u64, String> {
        self.product_shapes()
            .into_iter()
            .filter_map(|(definition, representation)| {
                // Definition, its formation, the product.
                let formation = as_ref(self.simple(definition)?.params.get(2))?;
                let product = as_ref(self.simple(formation)?.params.get(2))?;
                let name = as_text(self.simple(product)?.params.get(1));
                (!name.is_empty()).then_some((representation, name))
            })
            .collect()
    }

    /// The component representation each assembly relationship places, where the product
    /// structure says so.
    fn components(&self) -> HashMap<u64, u64> {
        let shapes = self.product_shapes();
        self.named("CONTEXT_DEPENDENT_SHAPE_REPRESENTATION")
            .filter_map(|(_, r)| {
                let shape = self.simple(as_ref(r.params.get(1))?)?;
                let usage = self
                    .simple(as_ref(shape.params.get(2))?)
                    .filter(|u| u.name == "NEXT_ASSEMBLY_USAGE_OCCURRENCE")?;
                let related = as_ref(usage.params.get(4))?;
                Some((as_ref(r.params.first())?, *shapes.get(&related)?))
            })
            .collect()
    }

    /// The custom properties of the product each representation shows: the descriptive and
    /// measured items its property definitions list. The validation properties a CAD system
    /// adds for checking an exchange (volume, area) say nothing about the part.
    fn product_props(&self) -> HashMap<u64, Vec<(String, String)>> {
        let shapes = self.product_shapes();
        let mut out: HashMap<u64, Vec<(String, String)>> = HashMap::new();
        for (_, r) in self.named("PROPERTY_DEFINITION_REPRESENTATION") {
            let read = || {
                let property = self
                    .simple(as_ref(r.params.first())?)
                    .filter(|p| p.name == "PROPERTY_DEFINITION")?;
                let kind = as_text(property.params.first());
                if kind.to_ascii_lowercase().contains("validation property") {
                    return None;
                }
                let representation = shapes.get(&as_ref(property.params.get(2))?)?;
                let items = self.simple(as_ref(r.params.get(1))?)?;
                Some((*representation, kind, items))
            };
            let Some((representation, kind, items)) = read() else {
                continue;
            };
            for item in as_list(items.params.get(1)) {
                let Param::Ref(id) = item else { continue };
                let Some(item) = self.simple(*id) else {
                    continue;
                };
                let value = match item.name {
                    "DESCRIPTIVE_REPRESENTATION_ITEM" => as_text(item.params.get(1)),
                    "VALUE_REPRESENTATION_ITEM" | "MEASURE_REPRESENTATION_ITEM" => {
                        let Some(v) = as_real(item.params.get(1)) else {
                            continue;
                        };
                        v.to_string()
                    }
                    _ => continue,
                };
                let name = as_text(item.params.first());
                let name = if name.is_empty() { kind.clone() } else { name };
                if !name.is_empty() {
                    out.entry(representation).or_default().push((name, value));
                }
            }
        }
        out
    }

    /// Where the file places each solid (mm), once per occurrence, with the product
    /// structure. Representations are linked by shape representation relationships (same
    /// coordinates), in assemblies by ones with an item-defined transformation mapping the
    /// component's placement onto the assembly's, and by mapped items. A solid without a name
    /// of its own is given its product's.
    pub fn placements(&self, solids: &mut [Solid]) -> Result<Placements, String> {
        let solid_ids: HashSet<u64> = solids.iter().map(|s| s.id).collect();
        // Representation → the solids among its items.
        let mut rep_solids: HashMap<u64, Vec<u64>> = HashMap::new();
        let mut same: HashMap<u64, Vec<u64>> = HashMap::new();
        // Parent representation → (child representation, child-to-parent transform).
        let mut children: HashMap<u64, Vec<(u64, Rigid)>> = HashMap::new();
        let mut is_child: HashSet<u64> = HashSet::new();
        let components = self.components();
        for id in &self.data.order {
            if let Some(r) = self.simple(*id) {
                if r.name.ends_with("REPRESENTATION") {
                    for item in as_list(r.params.get(1)) {
                        let Param::Ref(item) = item else { continue };
                        if solid_ids.contains(item) {
                            rep_solids.entry(*id).or_default().push(*item);
                        } else if let Some((child, t)) = self.mapped(*item)? {
                            children.entry(*id).or_default().push((child, t));
                            is_child.insert(child);
                        }
                    }
                }
                if [
                    "SHAPE_REPRESENTATION_RELATIONSHIP",
                    "CONSTRUCTIVE_GEOMETRY_REPRESENTATION_RELATIONSHIP",
                ]
                .contains(&r.name)
                    && let (Some(a), Some(b)) = (as_ref(r.params.get(2)), as_ref(r.params.get(3)))
                {
                    same.entry(a).or_default().push(b);
                    same.entry(b).or_default().push(a);
                }
                continue;
            }
            let rel = self.part(*id, "REPRESENTATION_RELATIONSHIP");
            let with = self.part(*id, "REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION");
            if let (Some(rel), Some(with)) = (rel, with)
                && let (Some(first), Some(second)) =
                    (as_ref(rel.params.get(2)), as_ref(rel.params.get(3)))
            {
                // The component comes first, but some systems write it second.
                let turned = components.get(id) == Some(&second);
                let (child, parent) = if turned {
                    (second, first)
                } else {
                    (first, second)
                };
                let t = as_ref(with.params.first())
                    .and_then(|t| self.simple(t))
                    .filter(|t| t.name == "ITEM_DEFINED_TRANSFORMATION")
                    .and_then(|t| {
                        let a = self.rigid(as_ref(t.params.get(2))?)?;
                        let b = self.rigid(as_ref(t.params.get(3))?)?;
                        let (from, to) = if turned { (b, a) } else { (a, b) };
                        Some(to.then_inner(&from.inverse()))
                    })
                    .ok_or_else(|| {
                        format!(
                            "The STEP assembly places a part by {}, which cannot be imported",
                            self.describe(as_ref(with.params.first()).unwrap_or(*id))
                        )
                    })?;
                children.entry(parent).or_default().push((child, t));
                is_child.insert(child);
            }
        }
        let assembly = !children.is_empty();
        // Each representation's group of same-coordinate representations.
        let group = |start: u64| -> Vec<u64> {
            let mut seen = vec![start];
            let mut k = 0;
            while k < seen.len() {
                for n in same.get(&seen[k]).into_iter().flatten() {
                    if !seen.contains(n) {
                        seen.push(*n);
                    }
                }
                k += 1;
            }
            seen
        };
        let products = self.product_names();
        let mut product_of: HashMap<u64, &String> = HashMap::new();
        for (rep, ids) in &rep_solids {
            if let Some(name) = group(*rep).iter().find_map(|r| products.get(r)) {
                product_of.extend(ids.iter().map(|s| (*s, name)));
            }
        }
        for s in solids.iter_mut().filter(|s| s.name.is_empty()) {
            s.name = product_of
                .get(&s.id)
                .map_or(String::new(), |n| (*n).clone());
        }
        let props = self.product_props();
        let mut out = Placements {
            assembly,
            ..Placements::default()
        };
        let mut reps: Vec<u64> = rep_solids.keys().chain(children.keys()).copied().collect();
        reps.sort_unstable();
        reps.dedup();
        let roots: Vec<u64> = reps
            .iter()
            .copied()
            .filter(|r| !group(*r).iter().any(|g| is_child.contains(g)))
            .collect();
        let mut visited_roots = HashSet::new();
        let mut steps = 0;
        for root in roots {
            let g = group(root);
            if g.iter().any(|x| visited_roots.contains(x)) {
                continue;
            }
            visited_roots.extend(g.iter().copied());
            // Depth-first through the assembly; the depth bound stops cyclic files.
            let mut stack = vec![(root, Rigid::IDENTITY, 0usize, None)];
            while let Some((rep, t, depth, parent)) = stack.pop() {
                steps += 1;
                if steps > MAX_PLACED {
                    return Err(format!(
                        "The STEP assembly places more than {MAX_PLACED} parts"
                    ));
                }
                if depth > 64 {
                    continue;
                }
                let same = group(rep);
                let node = out.nodes.len();
                out.nodes.push(Node {
                    name: same
                        .iter()
                        .find_map(|r| products.get(r))
                        .cloned()
                        .unwrap_or_default(),
                    parent,
                    props: same
                        .iter()
                        .find_map(|r| props.get(r))
                        .cloned()
                        .unwrap_or_default(),
                });
                for r in same {
                    for s in rep_solids.get(&r).into_iter().flatten() {
                        out.of.entry(*s).or_default().push((t, Some(node)));
                    }
                    out.aids
                        .extend(self.aids(r).into_iter().map(|(name, plane, at)| Aid {
                            name,
                            plane,
                            at: t.then_inner(&at),
                            node: Some(node),
                        }));
                    for (c, ct) in children.get(&r).into_iter().flatten() {
                        stack.push((*c, t.then_inner(ct), depth + 1, Some(node)));
                    }
                }
            }
        }
        // A solid outside every representation stands where it is.
        for s in solids {
            let v = out.of.entry(s.id).or_default();
            if v.is_empty() {
                v.push((Rigid::IDENTITY, None));
            }
            v.dedup_by(|a, b| a.0 == b.0);
        }
        Ok(out)
    }

    /// The coordinate systems and planes among representation `rep`'s items (HLIB-069): name,
    /// whether it is a plane, and where. Every representation has an unnamed placement of its
    /// own origin, and assemblies the ones they place components by, so a coordinate system
    /// counts only when the file names it or lists it as constructive geometry.
    fn aids(&self, rep: u64) -> Vec<(String, bool, Rigid)> {
        let Some(r) = self.simple(rep) else {
            return Vec::new();
        };
        let constructive = r.name == "CONSTRUCTIVE_GEOMETRY_REPRESENTATION";
        let mut out = Vec::new();
        let mut items: Vec<&Param> = as_list(r.params.get(1)).iter().collect();
        while let Some(p) = items.pop() {
            let Param::Ref(id) = p else { continue };
            let Some(i) = self.simple(*id) else { continue };
            let name = as_text(i.params.first());
            match i.name {
                "AXIS2_PLACEMENT_3D" if constructive || !name.trim().is_empty() => {
                    out.extend(self.rigid(*id).map(|at| (name, false, at)));
                }
                "PLANE" => {
                    let at = as_ref(i.params.get(1)).and_then(|a| self.rigid(a));
                    out.extend(at.map(|at| (name, true, at)));
                }
                "GEOMETRIC_SET" | "GEOMETRIC_CURVE_SET" => items.extend(as_list(i.params.get(1))),
                _ => {}
            }
        }
        // Popped from the end: back into the file's order.
        out.reverse();
        out
    }

    /// The representation a mapped item repeats, and where.
    fn mapped(&self, id: u64) -> Result<Option<(u64, Rigid)>, String> {
        let Some(r) = self.simple(id).filter(|r| r.name == "MAPPED_ITEM") else {
            return Ok(None);
        };
        let read = || {
            let map = self.simple(as_ref(r.params.get(1))?)?;
            let from = self.rigid(as_ref(map.params.first())?)?;
            let to = self.rigid(as_ref(r.params.get(2))?)?;
            Some((as_ref(map.params.get(1))?, to.then_inner(&from.inverse())))
        };
        match read() {
            Some(m) => Ok(Some(m)),
            None => Err(format!(
                "The STEP file places a part by {} with a target that cannot be imported",
                self.describe(id)
            )),
        }
    }
}

/// The colours ISO 10303-46 names.
fn named_color(name: &str) -> Option<[f64; 3]> {
    Some(match name.to_ascii_lowercase().as_str() {
        "red" => [1.0, 0.0, 0.0],
        "green" => [0.0, 1.0, 0.0],
        "blue" => [0.0, 0.0, 1.0],
        "yellow" => [1.0, 1.0, 0.0],
        "magenta" => [1.0, 0.0, 1.0],
        "cyan" => [0.0, 1.0, 1.0],
        "black" => [0.0; 3],
        "white" => [1.0; 3],
        _ => return None,
    })
}
