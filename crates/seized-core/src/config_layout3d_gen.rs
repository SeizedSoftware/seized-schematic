//! Generating the 3D layout (T11.40, T11.41, ADR-0186; spec ECM-056 to ECM-066): the 3D
//! structure of a configurator project walked parents first, each component placed into the
//! generated schematic project. Enclosures by size and mate onto a layout space or a placed
//! enclosure; enclosure parts and mounting panels found on their enclosure (a mounting panel
//! without one created free); planes found by their Id; locked areas and cut-outs on their
//! plane; mounting rails, wire ducts and busbar systems on their plane; devices on a plane, a
//! rail (lined up), a busbar (lined up between the holders), a grid cell or another part, as
//! boxes or 3D macros.

use std::collections::HashMap;

use crate::command::{Change, apply_raw};
use crate::config_component::{self as cc, Datum};
use crate::config_discipline::Structure;
use crate::config_layout3d::{self as l3, AngleUnit, Class3d, Mate};
use crate::config_model as cm;
use crate::devices3d::{self as d3, Busbars};
use crate::drilling::{self, Cutout, DrillType, Subtype};
use crate::logic3d::{self as lg, Kind};
use crate::mechanics3d::{self as m3, EnclosureType, LengthHandle, LengthKind, Store};
use crate::object::{Document, Object, ObjectId};
use crate::placement3d as p3;
use seized_geom::model3d::{Model, Quat, Rigid};
use seized_geom::view3d::v3;

/// Loads variant `letter` of the 3D macro file `path`: its objects, parents before children,
/// their models stored in the project already.
pub type Macros<'a> = dyn FnMut(&str, char) -> Result<Vec<Object>, String> + 'a;

/// What a component became in the schematic project.
#[derive(Debug, Clone, PartialEq)]
pub enum Placed {
    /// A layout space.
    Space(ObjectId),
    /// An item with its named handles in world coordinates: an enclosure (with its mounting
    /// panel), an enclosure part, a panel, a device (with its front surface for parts on it).
    Item {
        id: ObjectId,
        handles: Vec<(String, Rigid)>,
        panel: Option<ObjectId>,
        front: Option<ObjectId>,
    },
    /// A mounting surface with its origin V1.
    Surface {
        id: ObjectId,
        handles: Vec<(String, Rigid)>,
    },
    /// A mounting rail or wire duct: its corners V1–V4 and the surface on top for parts.
    Rail {
        id: ObjectId,
        top: ObjectId,
        handles: Vec<(String, Rigid)>,
    },
    /// A busbar system: its poles' surfaces by name and its holders' starts along the bars.
    Busbar {
        id: ObjectId,
        poles: Vec<(String, ObjectId)>,
        holders: Vec<f64>,
    },
    /// An area or a cut-out.
    On(ObjectId),
}

impl Placed {
    fn handles(&self) -> &[(String, Rigid)] {
        match self {
            Placed::Item { handles, .. }
            | Placed::Surface { handles, .. }
            | Placed::Rail { handles, .. } => handles,
            _ => &[],
        }
    }
}

/// What generating gives.
#[derive(Debug, Default)]
pub struct Generated {
    pub changes: Vec<Change>,
    pub placed: HashMap<ObjectId, Placed>,
    /// What could not be placed, and why; the rest is placed regardless.
    pub messages: Vec<String>,
}

/// The base corners of an enclosure `w` wide and `d` deep (ADR-0186): C1–C4 counterclockwise
/// from the front left for the one being placed, CUB1–CUB4 from the rear left for a placed one,
/// so C4 → CUB3 at 90° puts the new enclosure's rear wall against the right side wall of the
/// one before, and C1 → CUB3 at 0° lines them up side by side.
pub fn enclosure_handles(w: f64, d: f64) -> Vec<(String, (f64, f64))> {
    let (fl, fr, rr, rl) = ((0.0, 0.0), (w, 0.0), (w, d), (0.0, d));
    let mut out = Vec::new();
    for (i, p) in [fl, fr, rr, rl].into_iter().enumerate() {
        out.push((format!("C{}", i + 1), p));
    }
    for (i, p) in [rl, rr, fr, fl].into_iter().enumerate() {
        out.push((format!("CUB{}", i + 1), p));
    }
    out
}

/// A device's own handles (ADR-0186, ECM-054, ECM-063) for a box `w` × `h`: C its reference
/// point (bottom left of its back), M4 the middle of its left edge, M2 of its right edge.
pub fn device_handles(w: f64, h: f64) -> Vec<(String, Rigid)> {
    vec![
        ("C".into(), at(0.0, 0.0, 0.0)),
        ("M4".into(), at(0.0, h / 2.0, 0.0)),
        ("M2".into(), at(w, h / 2.0, 0.0)),
    ]
}

/// A rail's or duct's corners on the surface (ECM-061): V1 bottom left, V2 bottom right, V3
/// top right, V4 top left, for length `l` and profile width `w`.
pub fn rail_handles(l: f64, w: f64) -> Vec<(String, Rigid)> {
    vec![
        ("V1".into(), at(0.0, 0.0, 0.0)),
        ("V2".into(), at(l, 0.0, 0.0)),
        ("V3".into(), at(l, w, 0.0)),
        ("V4".into(), at(0.0, w, 0.0)),
    ]
}

fn at(x: f64, y: f64, z: f64) -> Rigid {
    Rigid {
        translation: v3(x, y, z),
        rotation: Quat::IDENTITY,
    }
}

fn about_z(degrees: f64) -> Rigid {
    Rigid {
        translation: v3(0.0, 0.0, 0.0),
        rotation: Quat::axis_angle(v3(0.0, 0.0, 1.0), degrees),
    }
}

fn find<'h>(handles: &'h [(String, Rigid)], name: &str) -> Option<&'h Rigid> {
    handles
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, f)| f)
}

/// Component `id`'s value of the first parameter typed one of `types`.
fn typed(doc: &Document, id: ObjectId, types: &[&str]) -> Result<Datum, String> {
    let Some(c) = doc
        .get(id)
        .and_then(|o| cc::class_named(doc, o.text(cc::OF_KEY)))
    else {
        return Ok(Datum::Null);
    };
    let ps = cc::parameters(doc, c);
    for ty in types {
        if let Some(p) = ps.iter().find(|p| cc::param_type(doc, p) == *ty) {
            return cc::value(doc, id, cm::name(p));
        }
    }
    Ok(Datum::Null)
}

/// Component `id`'s number parameter `name`, if it has one with a value.
fn named_number(doc: &Document, id: ObjectId, name: &str) -> Option<f64> {
    match cc::value(doc, id, name) {
        Ok(Datum::Int(i)) => Some(f64::from(i)),
        Ok(Datum::Real(r)) => Some(r),
        _ => None,
    }
}

fn text_of(d: &Datum) -> Option<String> {
    match d {
        Datum::Str(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        Datum::Int(i) => Some(i.to_string()),
        _ => None,
    }
}

fn number_of(d: &Datum) -> Result<f64, String> {
    match d {
        Datum::Int(i) => Ok(f64::from(*i)),
        Datum::Real(r) => Ok(*r),
        Datum::Str(s) => s.trim().parse().map_err(|_| format!("{s} is no number")),
        other => Err(format!("{other:?} is no number")),
    }
}

/// A map's number entry `k` (any case), if present.
fn map_number(d: &Datum, keys: &[&str]) -> Result<Option<f64>, String> {
    let Datum::Map(_, m) = d else {
        return Ok(None);
    };
    for k in keys {
        if let Some(v) = m.iter().find_map(|(key, v)| match key {
            Datum::Str(s) if s.eq_ignore_ascii_case(k) => Some(v),
            _ => None,
        }) {
            return number_of(v).map(Some).map_err(|e| format!("{k}: {e}"));
        }
    }
    Ok(None)
}

/// A cut-out's shape from its `SupplementaryMap` (ECM-059): `type` 1 drill hole (`diameter`
/// or `width`), 2 threaded hole (`diameter`), 3 rectangle (`width`, `height`, optionally
/// `radius` or `chamfer`), 4 slotted hole (`length`, `height`), 5 hexagon and 6 octagon
/// (`edge`), 7 user-defined (`file`); 8, a drilling pattern, is refused (KNOWN-GAPS).
pub fn cutout_shape(d: &Datum) -> Result<(DrillType, Subtype, [f64; 3], String), String> {
    let Datum::Map(_, m) = d else {
        return Err("A cut-out needs its SupplementaryMap with its type".into());
    };
    let num = |k: &str| -> Result<f64, String> { Ok(map_number(d, &[k])?.unwrap_or(0.0)) };
    let ty = num("type")?;
    let (kind, sub, dims) = match ty as i64 {
        1 => {
            let d = num("diameter")?;
            (
                DrillType::Drill,
                Subtype::Square,
                [if d > 0.0 { d } else { num("width")? }, 0.0, 0.0],
            )
        }
        2 => (
            DrillType::Thread,
            Subtype::Square,
            [num("diameter")?, 0.0, 0.0],
        ),
        3 => {
            let (r, c) = (num("radius")?, num("chamfer")?);
            let (sub, third) = if r > 0.0 {
                (Subtype::Rounded, r)
            } else if c > 0.0 {
                (Subtype::Chamfered, c)
            } else {
                (Subtype::Square, 0.0)
            };
            (
                DrillType::Rectangle,
                sub,
                [num("width")?, num("height")?, third],
            )
        }
        4 => (
            DrillType::Slot,
            Subtype::Square,
            [num("length")?, num("height")?, 0.0],
        ),
        5 => (
            DrillType::Hexagon,
            Subtype::Square,
            [num("edge")?, 0.0, 0.0],
        ),
        6 => (
            DrillType::Octagon,
            Subtype::Square,
            [num("edge")?, 0.0, 0.0],
        ),
        7 => {
            let file = m
                .iter()
                .find_map(|(k, v)| match k {
                    Datum::Str(s) if s.eq_ignore_ascii_case("file") => text_of(v),
                    _ => None,
                })
                .unwrap_or_default();
            return Ok((DrillType::Outline, Subtype::Square, [0.0; 3], file));
        }
        8 => return Err("Drilling-pattern cut-outs (type 8) are not generated yet".into()),
        other => return Err(format!("{other} is no cut-out type: 1 to 8")),
    };
    Ok((kind, sub, dims, String::new()))
}

/// A grid placement (ECM-066).
#[derive(Debug, Clone, PartialEq)]
pub struct GridPlacement {
    /// The source handle; G1 when not given.
    pub handle: Option<String>,
    pub grid: String,
    /// The cell, counted from 1.
    pub cell: (u32, u32),
    /// Counterclockwise (ADR-0186).
    pub angle: f64,
}

/// A grid placement from `[handle?, '<grid>:<x>:<y>', angle?]` (ECM-066).
pub fn grid_placement(d: &Datum) -> Result<Option<GridPlacement>, String> {
    let Datum::List(l) = d else {
        return Ok(None);
    };
    let k = l
        .iter()
        .position(|v| matches!(v, Datum::Str(s) if s.contains(':')))
        .ok_or("A grid placement names its cell: '<grid>:<x>:<y>'")?;
    let Datum::Str(cell) = &l[k] else {
        unreachable!("found above")
    };
    let parts: Vec<&str> = cell.split(':').collect();
    let [grid, x, y] = parts.as_slice() else {
        return Err(format!("{cell} is no grid cell: '<grid>:<x>:<y>'"));
    };
    let index = |s: &str| {
        s.trim()
            .parse::<u32>()
            .ok()
            .filter(|n| *n >= 1)
            .ok_or_else(|| format!("{s} is no cell number: they start at 1"))
    };
    let handle = match k {
        0 => None,
        1 => text_of(&l[0]),
        _ => return Err("A grid placement is [handle, cell, angle]".into()),
    };
    let angle = match l.get(k + 1) {
        None => 0.0,
        Some(v) => number_of(v)?,
    };
    Ok(Some(GridPlacement {
        handle,
        grid: grid.trim().to_string(),
        cell: (index(x)?, index(y)?),
        angle,
    }))
}

/// The world frame of logic element `o` (a mounting surface or grid) in `doc`.
fn logic_world(doc: &Document, o: &Object) -> Rigid {
    lg::world(doc, o)
}

/// The generator's running state.
#[derive(Default)]
struct State {
    placed: HashMap<ObjectId, Placed>,
    /// Components by their `MateMarker`.
    markers: HashMap<String, ObjectId>,
    /// Planes by their `Id`.
    ids: HashMap<String, ObjectId>,
    /// Where the next part on a rail goes (its predecessor's M2, world), and how far along a
    /// busbar's poles the next part starts.
    rail_next: HashMap<ObjectId, Rigid>,
    bus_next: HashMap<ObjectId, f64>,
}

impl State {
    /// The component a mate's target names: a marker, a placed component, a plane by Id.
    fn target(&self, doc: &Document, t: &str) -> Option<ObjectId> {
        self.markers
            .get(t)
            .copied()
            .or_else(|| {
                self.placed
                    .keys()
                    .copied()
                    .find(|k| doc.get(*k).is_some_and(|o| cm::name(o) == t))
            })
            .or_else(|| self.ids.get(t).copied())
    }

    /// The world frame of a mate's destination handle: on the component its target names,
    /// else among `default` (the carrier's handles).
    fn destination(
        &self,
        doc: &Document,
        m: &Mate,
        default: &[(String, Rigid)],
        fallback: &str,
    ) -> Result<Rigid, String> {
        let (handles, owner): (&[(String, Rigid)], String) = match &m.dest.target {
            Some(t) => {
                let o = self
                    .target(doc, t)
                    .ok_or_else(|| format!("No placed component, marker or plane is named {t}"))?;
                match self.placed.get(&o) {
                    Some(Placed::Space(_)) => (&[], t.clone()),
                    Some(p) => (p.handles(), t.clone()),
                    None => return Err(format!("{t} is not placed")),
                }
            }
            None => (default, "its carrier".into()),
        };
        let name = m.dest.handle.as_deref().unwrap_or(fallback);
        if handles.is_empty() && (name.eq_ignore_ascii_case("origin") || name.is_empty()) {
            return Ok(Rigid::IDENTITY);
        }
        find(handles, name)
            .copied()
            .ok_or_else(|| format!("{owner} has no handle {name}"))
    }
}

/// Generates the 3D layout of structure `s` (of configurator model `cdoc`) into schematic
/// project `sdoc`, whose layout spaces for the layout space components are `spaces`; the
/// parameter named `variant_param` selects 3D macros' variants, `macros` loads them.
pub fn generate(
    cdoc: &Document,
    s: &Structure,
    sdoc: &Document,
    spaces: &HashMap<ObjectId, ObjectId>,
    (variant_param, macros): (&str, &mut Macros<'_>),
    store: &mut Store<'_>,
) -> Generated {
    let cx = Inputs {
        cdoc,
        s,
        spaces,
        unit: l3::angle_unit(cdoc),
        variant_param,
    };
    let mut work = sdoc.clone();
    let mut st = State::default();
    let mut out = Generated::default();
    for c in s.all() {
        let Some(k) = l3::class_of(cdoc, c) else {
            continue;
        };
        let label = cm::absolute_name(cdoc, c);
        match place_one(&cx, &work, &mut st, (c, k), macros, store) {
            Ok((p, cs)) => {
                apply_raw(&mut work, cs.clone());
                out.changes.extend(cs);
                if let Ok(Some(marker)) = typed(cdoc, c, &["MateMarker"]).map(|d| text_of(&d)) {
                    st.markers.insert(marker, c);
                }
                if k == Class3d::Plane
                    && let Ok(Some(id)) = typed(cdoc, c, &["Id"]).map(|d| text_of(&d))
                {
                    st.ids.insert(id, c);
                }
                st.placed.insert(c, p);
            }
            Err(e) => out.messages.push(format!("{label}: {e}")),
        }
    }
    out.placed = st.placed;
    out
}

/// The placed thing of the nearest discipline ancestor of `c` that `pick` accepts.
fn ancestor<T>(
    s: &Structure,
    placed: &HashMap<ObjectId, Placed>,
    c: ObjectId,
    pick: impl Fn(ObjectId, &Placed) -> Option<T>,
) -> Option<T> {
    let mut at = s.parent(c);
    while let Some(p) = at {
        if let Some(t) = placed.get(&p).and_then(|x| pick(p, x)) {
            return Some(t);
        }
        at = s.parent(p);
    }
    None
}

/// What generating reads: the configurator model, its 3D structure, the generated layout
/// spaces by component, the model's angle unit, the macro variant parameter's name.
#[derive(Clone, Copy)]
struct Inputs<'a> {
    cdoc: &'a Document,
    s: &'a Structure,
    spaces: &'a HashMap<ObjectId, ObjectId>,
    unit: AngleUnit,
    variant_param: &'a str,
}

/// What a part sits on (ECM-060 to ECM-065).
enum Carrier {
    Surface(ObjectId),
    Rail {
        rail: ObjectId,
        top: ObjectId,
    },
    Busbar {
        bus: ObjectId,
        poles: Vec<(String, ObjectId)>,
        holders: Vec<f64>,
    },
}

/// Places component `c` of 3D class `k` into `work`, after those placed before.
fn place_one(
    cx: &Inputs<'_>,
    work: &Document,
    st: &mut State,
    (c, k): (ObjectId, Class3d),
    macros: &mut Macros<'_>,
    store: &mut Store<'_>,
) -> Result<(Placed, Vec<Change>), String> {
    let Inputs {
        cdoc,
        s,
        spaces,
        unit,
        ..
    } = *cx;
    let name = cdoc.get(c).map(cm::name).unwrap_or_default().to_string();
    let dims = l3::dimension(k, &typed(cdoc, c, &["DimensionMap", "Dimension"])?, unit)?;
    let mate = l3::mate(&typed(cdoc, c, &["MateMap", "Mate"])?, unit)?;
    let coordinate = l3::coordinate(&typed(cdoc, c, &["CoordinateMap", "Coordinate"])?)?;
    let placed = &st.placed;
    let parent_item = || {
        ancestor(s, placed, c, |_, p| match p {
            Placed::Item { id, panel, .. } => Some((*id, *panel)),
            _ => None,
        })
    };
    let space = || {
        ancestor(s, placed, c, |_, p| match p {
            Placed::Space(id) => Some(*id),
            _ => None,
        })
    };
    let plane = || {
        ancestor(s, placed, c, |_, p| match p {
            Placed::Surface { id, .. } => Some(*id),
            _ => None,
        })
        .ok_or("It lies on no plane: give it a plug of a plane's socket")
    };
    Ok(match k {
        Class3d::LayoutSpace => {
            let id = spaces
                .get(&c)
                .copied()
                .ok_or("Its layout space is not generated")?;
            (Placed::Space(id), Vec::new())
        }
        Class3d::Enclosure => {
            let space = space().ok_or("It lies in no layout space")?;
            let (Some(h), Some(w), Some(d)) = (dims.height, dims.width, dims.depth) else {
                return Err("An enclosure needs its Dimension: height, width and depth".into());
            };
            let handles = enclosure_handles(w, d);
            let t = match &mate {
                None => Rigid::IDENTITY,
                Some(m) => {
                    let src = m.src.as_deref().unwrap_or("C1");
                    let (_, (x, y)) = handles
                        .iter()
                        .find(|(n, _)| n.eq_ignore_ascii_case(src) && !n.starts_with("CUB"))
                        .ok_or_else(|| format!("An enclosure is placed by C1 to C4, not {src}"))?;
                    let parent_handles = s
                        .parent(c)
                        .and_then(|p| st.placed.get(&p))
                        .map(|p| p.handles().to_vec())
                        .unwrap_or_default();
                    let dest = st.destination(cdoc, m, &parent_handles, "")?;
                    l3::place(&Rigid::IDENTITY, &dest, &at(*x, *y, 0.0), m)
                }
            };
            let (id, panel, mut cs) =
                m3::enclosure(work, space, &t, (w, d, h), EnclosureType::Component, store)?;
            let world = handles
                .into_iter()
                .map(|(n, (x, y))| (n, t.then_inner(&at(x, y, 0.0))))
                .collect();
            cs.push(Change::set(
                id,
                p3::NAME_KEY,
                crate::value::Value::Text(name),
            ));
            (
                Placed::Item {
                    id,
                    handles: world,
                    panel: Some(panel),
                    front: None,
                },
                cs,
            )
        }
        Class3d::EnclosurePart => {
            let (enclosure, _) = parent_item().ok_or("It belongs to no placed enclosure")?;
            let id_value = text_of(&typed(cdoc, c, &["Id"])?).unwrap_or(name);
            let part = work
                .children(enclosure)
                .filter(|o| p3::is_item(o))
                .find(|o| o.text(p3::NAME_KEY).eq_ignore_ascii_case(&id_value))
                .map(|o| o.id)
                .ok_or_else(|| format!("The enclosure has no part {id_value}"))?;
            (item(part), Vec::new())
        }
        Class3d::MountingPanel | Class3d::FreeMountingPanel => match parent_item() {
            Some((_, Some(panel))) if k == Class3d::MountingPanel => (item(panel), Vec::new()),
            _ => {
                let space = space().ok_or("It lies in no enclosure and no layout space")?;
                let (Some(h), Some(w), Some(d)) = (dims.height, dims.width, dims.depth) else {
                    return Err(
                        "A free mounting panel needs its Dimension: height, width and depth".into(),
                    );
                };
                let t = match (&mate, coordinate) {
                    (Some(m), _) => {
                        let dest = st.destination(cdoc, m, &[], "")?;
                        l3::place(&Rigid::IDENTITY, &dest, &Rigid::IDENTITY, m)
                    }
                    (None, Some((x, y))) => at(x, 0.0, y),
                    (None, None) => Rigid::IDENTITY,
                };
                let (id, cs) = m3::mounting_panel(work, &[], space, &t, (w, h, d), store)?;
                (
                    Placed::Item {
                        id,
                        handles: vec![("C".into(), t)],
                        panel: None,
                        front: None,
                    },
                    cs,
                )
            }
        },
        Class3d::Plane => {
            // On its part; directly in a layout space, on an item already there (a panel
            // from a macro, say) that has a surface of its Id.
            let items: Vec<ObjectId> = match parent_item() {
                Some((i, _)) => vec![i],
                None => {
                    let sp = space().ok_or("It belongs to no placed part or layout space")?;
                    p3::items_in(work, sp).iter().map(|o| o.id).collect()
                }
            };
            let surfaces: Vec<&Object> = items
                .iter()
                .flat_map(|i| lg::of_item(work, *i))
                .filter(|o| lg::kind(o) == Some(Kind::MountingSurface))
                .collect();
            let wanted = text_of(&typed(cdoc, c, &["Id"])?);
            let found = match &wanted {
                Some(w) => surfaces
                    .iter()
                    .find(|o| o.text(lg::NAME_KEY).eq_ignore_ascii_case(w)),
                None => surfaces.first(),
            };
            let o = found.ok_or_else(|| match &wanted {
                Some(w) => format!("Its part has no mounting surface {w}"),
                None => "Its part has no mounting surface".to_string(),
            })?;
            (
                Placed::Surface {
                    id: o.id,
                    handles: vec![("V1".into(), logic_world(work, o))],
                },
                Vec::new(),
            )
        }
        Class3d::Area => {
            let sid = plane()?;
            let sobj = work.get(sid).ok_or("The surface is gone")?;
            let (Some(h), Some(w)) = (dims.height, dims.width) else {
                return Err("An area needs its Dimension: height and width".into());
            };
            let (x, y) = coordinate.unwrap_or((0.0, 0.0));
            let kind = supplementary_type(&typed(cdoc, c, &["SupplementaryMap"])?)?;
            let o = match kind {
                2 => drilling::restricted_area(sobj, x, y, w, h)?,
                _ => crate::collision3d::locked_area(sobj, x, y, w, h)?,
            };
            (Placed::On(o.id), vec![Change::Insert(o)])
        }
        Class3d::Cutout => {
            let sid = plane()?;
            let sobj = work.get(sid).ok_or("The surface is gone")?;
            let (kind, subtype, dimensions, outline) =
                cutout_shape(&typed(cdoc, c, &["SupplementaryMap"])?)?;
            let (at_xy, angle) = match (&mate, coordinate) {
                (Some(m), _) => ((m.offset.0, m.offset.1), m.angles.2),
                (None, Some(p)) => (p, dims.angle.unwrap_or(0.0)),
                (None, None) => ((0.0, 0.0), dims.angle.unwrap_or(0.0)),
            };
            let cut = Cutout {
                kind,
                subtype,
                at: at_xy,
                angle,
                dimensions,
                outline,
                always: false,
            };
            let o = drilling::insert(work, sobj, &cut)?;
            (Placed::On(o.id), vec![Change::Insert(o)])
        }
        Class3d::MountingRail | Class3d::WireDuct => {
            let sid = plane()?;
            let sobj = work.get(sid).ok_or("The surface is gone")?;
            let surface = logic_world(work, sobj);
            let length = dims
                .length
                .ok_or("A rail or duct needs its Dimension: its length")?;
            let (kind, (dw, dh)) = if k == Class3d::MountingRail {
                (LengthKind::MountingRail, (35.0, 7.5))
            } else {
                (LengthKind::WireDuct, (30.0, 40.0))
            };
            let width = named_number(cdoc, c, "Width").unwrap_or(dw);
            let height = named_number(cdoc, c, "Height").unwrap_or(dh);
            let own = rail_handles(length, width);
            let angle = dims.angle.unwrap_or(0.0);
            let world = match (&mate, coordinate) {
                (Some(m), _) => {
                    let src = m.src.as_deref().unwrap_or("V1");
                    let h = *find(&own, src).ok_or_else(|| {
                        format!("A rail or duct is placed by V1 to V4, not {src}")
                    })?;
                    let surface_handles = vec![("V1".to_string(), surface)];
                    let dest = st.destination(cdoc, m, &surface_handles, "V1")?;
                    l3::place(&surface, &dest, &h, m)
                }
                (None, Some((x, y))) => surface
                    .then_inner(&at(x, y, 0.0))
                    .then_inner(&about_z(angle)),
                (None, None) => surface.then_inner(&about_z(angle)),
            };
            // Its start and end on the surface: V1 and V2.
            let local = surface.inverse().then_inner(&world);
            let start = local.apply(v3(0.0, 0.0, 0.0));
            let end = local.apply(v3(length, 0.0, 0.0));
            let (id, cs) = m3::length_item(
                sobj,
                kind,
                (width, height),
                ((start.x, start.y), (end.x, end.y)),
                LengthHandle::Bottom,
                store,
            )?;
            let top = inserted_surface(&cs, id, "Top").ok_or("The rail has no top surface")?;
            let handles = own
                .into_iter()
                .map(|(n, f)| (n, world.then_inner(&f)))
                .collect();
            let mut cs = cs;
            cs.push(Change::set(
                id,
                p3::NAME_KEY,
                crate::value::Value::Text(name),
            ));
            (Placed::Rail { id, top, handles }, cs)
        }
        Class3d::BusBarSystem => {
            let sid = plane()?;
            let sobj = work.get(sid).ok_or("The surface is gone")?;
            let length = dims
                .length
                .ok_or("A busbar system needs its Dimension: its length")?;
            let spec = typed(cdoc, c, &["SupplementaryMap"])?;
            let count = map_number(&spec, &["holders", "holdercount", "count"])?.unwrap_or(2.0);
            if count < 2.0 || count.fract() != 0.0 {
                return Err("A busbar system has at least two holders".into());
            }
            let half = d3::SUPPORT_WIDTH / 2.0;
            let first = map_number(&spec, &["startoffset"])?.unwrap_or(half);
            let last = length + map_number(&spec, &["endoffset"])?.unwrap_or(-half);
            let n = count as u32;
            let holders: Vec<f64> = (0..n)
                .map(|i| first + (last - first) * f64::from(i) / f64::from(n - 1) - half)
                .collect();
            let b = Busbars {
                poles: 3,
                length,
                spacing: 60.0,
                profile: (12.0, 5.0),
                support_height: 30.0,
            };
            let start = coordinate.unwrap_or((0.0, 0.0));
            let (id, mut cs) = d3::busbar_system_with(sobj, start, &b, &holders, store)?;
            let poles: Vec<(String, ObjectId)> = cs
                .iter()
                .filter_map(|ch| match ch {
                    Change::Insert(o) if p3::is_item(o) && o.parent == Some(id) => Some(o),
                    _ => None,
                })
                .filter(|o| o.text(d3::BUSBAR_ROLE_KEY) == "pole")
                .filter_map(|o| {
                    inserted_surface(&cs, o.id, "Top")
                        .map(|s| (o.text(p3::NAME_KEY).to_string(), s))
                })
                .collect();
            cs.push(Change::set(
                id,
                p3::NAME_KEY,
                crate::value::Value::Text(name),
            ));
            (Placed::Busbar { id, poles, holders }, cs)
        }
        Class3d::Device => place_device(cx, work, st, c, (&mate, coordinate), macros, store)?,
    })
}

fn item(id: ObjectId) -> Placed {
    Placed::Item {
        id,
        handles: Vec::new(),
        panel: None,
        front: None,
    }
}

/// The mounting surface named `name` that `cs` inserts on item `item`.
fn inserted_surface(cs: &[Change], item: ObjectId, name: &str) -> Option<ObjectId> {
    cs.iter().find_map(|ch| match ch {
        Change::Insert(o)
            if o.parent == Some(item)
                && lg::kind(o) == Some(Kind::MountingSurface)
                && o.text(lg::NAME_KEY) == name =>
        {
            Some(o.id)
        }
        _ => None,
    })
}

/// Places device `c` (ECM-060 to ECM-066): on a grid cell, by mate, by coordinate, or next in
/// line on its rail or busbar (else at its surface's origin); a box of its `Width`, `Height`
/// and `Depth`, or its `Macro3D`.
fn place_device(
    cx: &Inputs<'_>,
    work: &Document,
    st: &mut State,
    c: ObjectId,
    (mate, coordinate): (&Option<Mate>, Option<(f64, f64)>),
    macros: &mut Macros<'_>,
    store: &mut Store<'_>,
) -> Result<(Placed, Vec<Change>), String> {
    let cdoc = cx.cdoc;
    let name = text_of(&typed(cdoc, c, &["DeviceTag"])?)
        .unwrap_or_else(|| cdoc.get(c).map(cm::name).unwrap_or_default().to_string());
    // What it sits on: the nearest carrier up the structure.
    let carrier = ancestor(cx.s, &st.placed, c, |pc, p| match p {
        Placed::Surface { id, .. } => Some(Carrier::Surface(*id)),
        Placed::Rail { top, .. } => Some(Carrier::Rail {
            rail: pc,
            top: *top,
        }),
        Placed::Busbar { poles, holders, .. } => Some(Carrier::Busbar {
            bus: pc,
            poles: poles.clone(),
            holders: holders.clone(),
        }),
        Placed::Item { front: Some(f), .. } => Some(Carrier::Surface(*f)),
        _ => None,
    })
    .ok_or("It lies on no plane, rail or busbar")?;
    let sid = match &carrier {
        Carrier::Surface(s) => *s,
        Carrier::Rail { top, .. } => *top,
        Carrier::Busbar { poles, .. } => {
            let wanted = text_of(&typed(cdoc, c, &["BusBarId"])?);
            match &wanted {
                Some(w) => poles
                    .iter()
                    .find(|(n, _)| n.eq_ignore_ascii_case(w.trim_start_matches('+')))
                    .map(|(_, s)| *s)
                    .ok_or_else(|| format!("The busbar system has no bar {w}"))?,
                None => poles
                    .first()
                    .map(|(_, s)| *s)
                    .ok_or("The busbar system has no bars")?,
            }
        }
    };
    let sobj = work.get(sid).ok_or("The surface is gone")?;
    let surface = logic_world(work, sobj);
    // Its size: a macro's is its own.
    let macro_path = text_of(&typed(cdoc, c, &["Macro3D"])?);
    let (w, h, d) = (
        named_number(cdoc, c, "Width").unwrap_or(20.0),
        named_number(cdoc, c, "Height").unwrap_or(50.0),
        named_number(cdoc, c, "Depth").unwrap_or(50.0),
    );
    let own = device_handles(w, h);
    let handle = |n: &str| {
        find(&own, n)
            .copied()
            .ok_or_else(|| format!("A device is placed by C, M4 or M2, not {n}"))
    };
    let grid = grid_placement(&typed(cdoc, c, &["Grid"])?)?;
    let world = if let Some(GridPlacement {
        handle: src,
        grid: gname,
        cell: (i, j),
        angle,
    }) = grid
    {
        let g = work
            .children(sid)
            .find(|o| lg::kind(o) == Some(Kind::MountingGrid) && o.text(lg::NAME_KEY) == gname)
            .ok_or_else(|| format!("Its surface has no mounting grid {gname}"))?;
        let dec = |k: &str| match g.get(k) {
            Some(crate::value::Value::Dec(x)) => *x,
            Some(crate::value::Value::Int(i)) => *i as f64,
            _ => 0.0,
        };
        let (dx, dy) = (dec(lg::GRID_DX_KEY), dec(lg::GRID_DY_KEY));
        let cell =
            logic_world(work, g).then_inner(&at(f64::from(i - 1) * dx, f64::from(j - 1) * dy, 0.0));
        let src = src.unwrap_or_else(|| "G1".into());
        // A box has no G1 (no off-centre clip): its M4 stands in.
        let h = handle(&src).or_else(|_| handle("M4"))?;
        let m = Mate {
            angles: (0.0, 0.0, angle),
            ..Mate::default()
        };
        l3::place(&surface, &cell, &h, &m)
    } else if let Some(m) = mate {
        let (defaults, src, dest) = match &carrier {
            Carrier::Rail { rail, .. } => (
                st.rail_next
                    .get(rail)
                    .map(|f| vec![("M2".to_string(), *f)])
                    .unwrap_or_else(|| rail_start(st, *rail).into_iter().collect()),
                "M4",
                "M2",
            ),
            _ => (vec![("V1".to_string(), surface)], "C", "V1"),
        };
        let h = handle(m.src.as_deref().unwrap_or(src))?;
        let target = st.destination(cdoc, m, &defaults, dest)?;
        l3::place(&surface, &target, &h, m)
    } else {
        match (&carrier, coordinate) {
            (Carrier::Rail { rail, .. }, Some((x, _))) => {
                let start = rail_start(st, *rail)
                    .map(|(_, f)| f)
                    .ok_or("Its rail is gone")?;
                start
                    .then_inner(&at(x, 0.0, 0.0))
                    .then_inner(&handle("M4")?.inverse())
            }
            (Carrier::Rail { rail, .. }, None) => {
                let dest = match st.rail_next.get(rail) {
                    Some(f) => *f,
                    None => rail_start(st, *rail)
                        .map(|(_, f)| f)
                        .ok_or("Its rail is gone")?,
                };
                dest.then_inner(&handle("M4")?.inverse())
            }
            (Carrier::Busbar { bus, holders, .. }, given) => {
                let bar_width = 12.0;
                let mut x =
                    match given {
                        Some((x, _)) => x,
                        None => st.bus_next.get(bus).copied().unwrap_or_else(|| {
                            holders.first().map_or(0.0, |h| h + d3::SUPPORT_WIDTH)
                        }),
                    };
                // Past a holder it would overlap, the part goes on flush after it.
                for hx in holders {
                    if x < hx + d3::SUPPORT_WIDTH && x + w > *hx {
                        x = hx + d3::SUPPORT_WIDTH;
                    }
                }
                surface.then_inner(&at(x, bar_width / 2.0 - h / 2.0, 0.0))
            }
            (Carrier::Surface(_), Some((x, y))) => surface.then_inner(&at(x, y, 0.0)),
            (Carrier::Surface(_), None) => surface,
        }
    };
    let local = surface.inverse().then_inner(&world);
    // ECM-058: nothing is placed in a locked area.
    if crate::collision3d::in_locked_area(
        work,
        sid,
        (local.translation.x, local.translation.y),
        (w, h),
    ) {
        return Err("It would lie in a locked area of its surface".into());
    }
    let parent = sobj.parent.ok_or("The surface is on no item")?;
    let (id, mut cs, mut handles) = match macro_path {
        Some(path) => {
            let variant =
                l3::macro_variant(&cc::value(cdoc, c, cx.variant_param).unwrap_or(Datum::Null))?;
            let objects = macros(&path, variant)?;
            let (ids, cs) =
                crate::macro3d::place_at(work, &objects, sobj, &local, (&path, variant))?;
            let id = *ids.first().ok_or("The macro has no items")?;
            // Its named mounting points and handles are handles too (ECM-064).
            let mut tmp = work.clone();
            apply_raw(&mut tmp, cs.clone());
            let named: Vec<(String, Rigid)> = cs
                .iter()
                .filter_map(|ch| match ch {
                    Change::Insert(o)
                        if matches!(
                            lg::kind(o),
                            Some(Kind::MountingPoint | Kind::Handle | Kind::BasePoint)
                        ) && !o.text(lg::NAME_KEY).is_empty() =>
                    {
                        Some((o.text(lg::NAME_KEY).to_string(), lg::world(&tmp, o)))
                    }
                    _ => None,
                })
                .collect();
            (id, cs, named)
        }
        None => {
            let model = Model::cuboid(v3(0.0, 0.0, 0.0), v3(w, h, d));
            let hash = store(&model)?;
            let rel = p3::placement(sobj).then_inner(&local);
            let o = p3::new_item(parent, &name, &hash, &rel, "");
            let id = o.id;
            let mut cs = vec![Change::Insert(o)];
            cs.extend(
                d3::device_logic(id, (w, h, d))
                    .into_iter()
                    .map(Change::Insert),
            );
            (id, cs, Vec::new())
        }
    };
    cs.push(Change::set(
        id,
        p3::NAME_KEY,
        crate::value::Value::Text(name),
    ));
    handles.extend(own.into_iter().map(|(n, f)| (n, world.then_inner(&f))));
    // The next part in line goes after this one.
    match &carrier {
        Carrier::Rail { rail, .. } => {
            if let Some(m2) = find(&handles, "M2") {
                st.rail_next.insert(*rail, *m2);
            }
        }
        Carrier::Busbar { bus, .. } => {
            st.bus_next.insert(*bus, local.translation.x + w);
        }
        Carrier::Surface(_) => {}
    }
    let front = inserted_surface(&cs, id, "Front");
    Ok((
        Placed::Item {
            id,
            handles,
            panel: None,
            front,
        },
        cs,
    ))
}

/// A rail's start for parts: the middle of its left edge on its top surface (ECM-063).
fn rail_start(st: &State, rail: ObjectId) -> Option<(String, Rigid)> {
    match st.placed.get(&rail) {
        Some(Placed::Rail { handles, .. }) => {
            let v1 = find(handles, "V1")?;
            let v4 = find(handles, "V4")?;
            let mid = (v1.translation + v4.translation) * 0.5;
            Some((
                "Start".into(),
                Rigid {
                    translation: mid,
                    rotation: v1.rotation,
                },
            ))
        }
        _ => None,
    }
}

/// An area's kind from its `SupplementaryMap` (ECM-058): 1 locked for placement (the
/// default), 2 locked for cut-outs.
fn supplementary_type(d: &Datum) -> Result<i64, String> {
    let Datum::Map(_, m) = d else {
        return Ok(1);
    };
    match m.iter().find_map(|(k, v)| match k {
        Datum::Str(s) if s.eq_ignore_ascii_case("type") => Some(v),
        _ => None,
    }) {
        None => Ok(1),
        Some(Datum::Int(t @ (1 | 2))) => Ok(i64::from(*t)),
        Some(other) => Err(format!("{other:?} is no area type: 1 or 2")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config_component::MapKind;
    use crate::config_model::AssemblyKind;
    use seized_geom::model3d::Model;

    fn map(kv: &[(&str, Datum)]) -> Datum {
        Datum::Map(
            MapKind::Map,
            kv.iter()
                .map(|(k, v)| (Datum::Str((*k).into()), v.clone()))
                .collect(),
        )
    }

    #[test]
    fn enclosures_panels_planes_areas_and_cutouts() {
        // ECM-056 AC: C4 -> CUB3 at 90 abut wall to wall; ECM-057 AC: a device with the
        // panel-front socket lies on the front surface; ECM-058 AC: a locked-for-cutout area
        // flags a cut-out inside it; ECM-059 AC: 50.2 x 20.5 with radius 1.5 is rounded.
        let mut doc = Document::new();
        doc.insert(cm::new_model());
        let (lib, cs) = cm::add_assembly(
            &doc,
            AssemblyKind::Library,
            "L",
            &["Base".into(), l3::LIBRARY.into()],
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let class = |doc: &mut Document,
                     n: &str,
                     k: Class3d,
                     permitted: &[&str],
                     top: bool,
                     params: &[(&str, &str, &str)]| {
            let (id, c) = cc::add_class(doc, lib, n, &k.system_type(), &[]).unwrap();
            apply_raw(doc, vec![c]);
            let p: Vec<String> = permitted.iter().map(|x| (*x).to_string()).collect();
            apply_raw(doc, cc::set_levels(id, &p, top));
            for (pn, ty, f) in params {
                let (_, c) = cc::add_parameter(doc, id, pn, ty, "", f).unwrap();
                apply_raw(doc, vec![c]);
            }
        };
        let dims_mate = [
            ("P", "Plug", ""),
            ("S", "Socket", ""),
            ("Inside", "Socket", "EnclosureMounted"),
            ("Size", "DimensionMap", ""),
            ("Mate", "MateMap", ""),
        ];
        class(
            &mut doc,
            "Space",
            Class3d::LayoutSpace,
            &["Cab"],
            true,
            &[("S", "Socket", "Enclosure")],
        );
        class(
            &mut doc,
            "Cab",
            Class3d::Enclosure,
            &["Panel", "Cab"],
            false,
            &dims_mate,
        );
        class(
            &mut doc,
            "Panel",
            Class3d::MountingPanel,
            &["Front"],
            false,
            &[
                ("P", "Plug", "EnclosureMounted"),
                ("S", "Socket", "MP_Plane"),
            ],
        );
        class(
            &mut doc,
            "Front",
            Class3d::Plane,
            &["Lock", "Cut", "Dev"],
            false,
            &[
                ("P", "Plug", "MP_Plane"),
                ("S", "Socket", "PlaneMounted"),
                ("Id", "Id", "Front"),
            ],
        );
        let on_plane = [
            ("P", "Plug", "PlaneMounted"),
            ("Size", "DimensionMap", ""),
            ("At", "Coordinate", ""),
            ("Spec", "SupplementaryMap", ""),
        ];
        class(&mut doc, "Lock", Class3d::Area, &[], false, &on_plane);
        class(&mut doc, "Cut", Class3d::Cutout, &[], false, &on_plane);
        class(&mut doc, "Dev", Class3d::Device, &[], false, &on_plane[..1]);
        let (p, cs) = cm::add_assembly(&doc, AssemblyKind::Project, "P", &["L".into()]).unwrap();
        apply_raw(&mut doc, cs);
        let root = cm::mechatronic_root_of(&doc, p).unwrap();
        let put = |doc: &mut Document,
                   of: &str,
                   parent: ObjectId,
                   n: &str,
                   values: Vec<(&str, Datum)>| {
            let (id, cs) = cc::instantiate(doc, parent, of, n, None).unwrap();
            apply_raw(doc, cs);
            for (k, v) in values {
                let c = cc::set_value(doc, id, k, &v).unwrap();
                apply_raw(doc, vec![c]);
            }
            id
        };
        let size = || {
            map(&[
                ("height", Datum::Int(2000)),
                ("width", Datum::Int(800)),
                ("depth", Datum::Int(600)),
            ])
        };
        let s = |t: &str| Datum::Str(t.into());
        let space = put(&mut doc, "L.Space", root, "LS", vec![]);
        let c1 = put(
            &mut doc,
            "L.Cab",
            space,
            "C1",
            vec![("P", s("Enclosure")), ("S", s("S1")), ("Size", size())],
        );
        let c2 = put(
            &mut doc,
            "L.Cab",
            space,
            "C2",
            vec![
                ("P", s("S1")),
                ("Size", size()),
                (
                    "Mate",
                    map(&[
                        ("src", s("C4")),
                        ("dest", s("CUB3")),
                        ("angle", Datum::Int(90)),
                    ]),
                ),
            ],
        );
        let mp = put(&mut doc, "L.Panel", c1, "MP", vec![]);
        let front = put(&mut doc, "L.Front", mp, "Front", vec![]);
        let rect = |x: i32, y: i32| Datum::List(vec![Datum::Int(x), Datum::Int(y)]);
        put(
            &mut doc,
            "L.Lock",
            front,
            "Area",
            vec![
                (
                    "Size",
                    map(&[("height", Datum::Int(50)), ("width", Datum::Int(50))]),
                ),
                ("At", rect(100, 100)),
                ("Spec", map(&[("type", Datum::Int(2))])),
            ],
        );
        let rectangle = |x, y| {
            vec![
                ("At", rect(x, y)),
                (
                    "Spec",
                    map(&[
                        ("type", Datum::Int(3)),
                        ("width", Datum::Real(50.2)),
                        ("height", Datum::Real(20.5)),
                        ("radius", Datum::Real(1.5)),
                    ]),
                ),
            ]
        };
        let blocked = put(&mut doc, "L.Cut", front, "Blocked", rectangle(110, 110));
        let cut = put(&mut doc, "L.Cut", front, "Window", rectangle(300, 300));
        let dev = put(&mut doc, "L.Dev", front, "K1", vec![]);
        // The schematic project with its layout space.
        let mut sdoc = Document::new();
        let sroot = crate::object::Object::new("project");
        let sroot_id = sroot.id;
        sdoc.insert(sroot);
        let (ls, ch) = crate::layout_space::create(&sdoc, sroot_id, "LS", "").unwrap();
        apply_raw(&mut sdoc, vec![ch]);
        let structure = l3::structure(&doc, root);
        let mut n = 0;
        let mut store = |_: &Model| -> Result<String, String> {
            n += 1;
            Ok(format!("m{n}"))
        };
        let mut macros = |_: &str, _: char| -> Result<Vec<Object>, String> { Err("none".into()) };
        let g = generate(
            &doc,
            &structure,
            &sdoc,
            &HashMap::from([(space, ls)]),
            ("MacroVariant", &mut macros),
            &mut store,
        );
        assert_eq!(g.messages.len(), 1, "{:?}", g.messages);
        assert!(g.messages[0].contains("Blocked") && g.messages[0].contains("restricted"));
        apply_raw(&mut sdoc, g.changes.clone());
        let item = |c: ObjectId| match &g.placed[&c] {
            Placed::Item { id, .. } => *id,
            other => panic!("{other:?}"),
        };
        // The second enclosure: its rear wall against the first's right side wall.
        let t2 = p3::world(&sdoc, sdoc.get(item(c2)).unwrap());
        let o = t2.apply(v3(0.0, 0.0, 0.0));
        assert!((o.x - 1400.0).abs() < 1e-6 && o.y.abs() < 1e-6, "{o:?}");
        let x = t2.apply_direction(v3(1.0, 0.0, 0.0));
        assert!((x.y - 1.0).abs() < 1e-9, "{x:?}");
        let rear_left = t2.apply(v3(0.0, 600.0, 0.0));
        assert!((rear_left.x - 800.0).abs() < 1e-6, "{rear_left:?}");
        assert_eq!(
            sdoc.get(item(c1)).unwrap().text(p3::NAME_KEY),
            "C1",
            "named after the component"
        );
        // The device lies on the panel's front surface.
        let Placed::Surface { id: fs, .. } = g.placed[&front] else {
            panic!()
        };
        assert_eq!(sdoc.get(fs).unwrap().text(lg::NAME_KEY), "Front");
        let Placed::Item { id: k1, .. } = g.placed[&dev] else {
            panic!()
        };
        assert_eq!(
            sdoc.get(k1).unwrap().parent,
            sdoc.get(fs).unwrap().parent,
            "on the panel, by its front surface"
        );
        assert!(!g.placed.contains_key(&blocked));
        let Placed::On(w) = g.placed[&cut] else {
            panic!()
        };
        let (c, _) = drilling::cutout_of(sdoc.get(w).unwrap()).unwrap();
        assert_eq!(
            (c.kind, c.subtype),
            (DrillType::Rectangle, Subtype::Rounded)
        );
        assert_eq!(c.dimensions, [50.2, 20.5, 1.5]);
    }

    #[test]
    fn devices_rails_busbars_grids_and_macros() {
        // ECM-060 to ECM-066 ACs.
        let mut doc = Document::new();
        doc.insert(cm::new_model());
        let (lib, cs) = cm::add_assembly(
            &doc,
            AssemblyKind::Library,
            "L",
            &["Base".into(), l3::LIBRARY.into()],
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let class = |doc: &mut Document,
                     n: &str,
                     k: Class3d,
                     permitted: &[&str],
                     top: bool,
                     params: &[(&str, &str)]| {
            let (id, c) = cc::add_class(doc, lib, n, &k.system_type(), &[]).unwrap();
            apply_raw(doc, vec![c]);
            let p: Vec<String> = permitted.iter().map(|x| (*x).to_string()).collect();
            apply_raw(doc, cc::set_levels(id, &p, top));
            for (pn, ty) in params {
                let (_, c) = cc::add_parameter(doc, id, pn, ty, "", "").unwrap();
                apply_raw(doc, vec![c]);
            }
        };
        let on = [
            ("P", "Plug"),
            ("S", "Socket"),
            ("Size", "DimensionMap"),
            ("At", "Coordinate"),
            ("Mate", "MateMap"),
            ("Cell", "Grid"),
            ("Marker", "MateMarker"),
            ("Macro", "Macro3D"),
            ("Spec", "SupplementaryMap"),
            (l3::POSITION, "Integer"),
            ("Width", "Real"),
        ];
        class(
            &mut doc,
            "Space",
            Class3d::LayoutSpace,
            &["Plane"],
            true,
            &[],
        );
        class(
            &mut doc,
            "Plane",
            Class3d::Plane,
            &["Rail", "Bus", "Dev"],
            false,
            &[("S", "Socket"), ("Id", "Id"), ("Marker", "MateMarker")],
        );
        class(
            &mut doc,
            "Rail",
            Class3d::MountingRail,
            &["Dev"],
            false,
            &on,
        );
        class(&mut doc, "Bus", Class3d::BusBarSystem, &["Dev"], false, &on);
        class(&mut doc, "Dev", Class3d::Device, &[], false, &on);
        let (p, cs) = cm::add_assembly(&doc, AssemblyKind::Project, "P", &["L".into()]).unwrap();
        apply_raw(&mut doc, cs);
        let root = cm::mechatronic_root_of(&doc, p).unwrap();
        let put = |doc: &mut Document,
                   of: &str,
                   parent: ObjectId,
                   n: &str,
                   values: Vec<(&str, Datum)>| {
            let (id, cs) = cc::instantiate(doc, parent, of, n, None).unwrap();
            apply_raw(doc, cs);
            for (k, v) in values {
                let c = cc::set_value(doc, id, k, &v).unwrap();
                apply_raw(doc, vec![c]);
            }
            id
        };
        let s = |t: &str| Datum::Str(t.into());
        let int = Datum::Int;
        let xy = |x: i32, y: i32| Datum::List(vec![Datum::Int(x), Datum::Int(y)]);
        let len = |l: i32| map(&[("length", Datum::Int(l))]);
        let space = put(&mut doc, "L.Space", root, "LS", vec![]);
        let plane = put(
            &mut doc,
            "L.Plane",
            space,
            "Plane1",
            vec![("S", s("PM")), ("Id", s("Front")), ("Marker", s("MK"))],
        );
        put(
            &mut doc,
            "L.Plane",
            space,
            "Plane2",
            vec![("S", s("DOOR")), ("Id", s("Door"))],
        );
        // ECM-060: one place by coordinate, marker and surface id.
        let mate = |dest: &str| {
            map(&[
                ("src", s("C")),
                ("dest", s(dest)),
                ("dx", int(100)),
                ("dy", int(150)),
            ])
        };
        let d1 = put(
            &mut doc,
            "L.Dev",
            plane,
            "D1",
            vec![("P", s("PM")), ("At", xy(100, 150))],
        );
        let d2 = put(
            &mut doc,
            "L.Dev",
            plane,
            "D2",
            vec![("P", s("PM")), ("Mate", mate("MK:V1"))],
        );
        let d3 = put(
            &mut doc,
            "L.Dev",
            plane,
            "D3",
            vec![("P", s("PM")), ("Mate", mate("Front:V1"))],
        );
        // ECM-066: M4 at cell (1, 20) of MGR1, turned 90°.
        let d4 = put(
            &mut doc,
            "L.Dev",
            plane,
            "D4",
            vec![
                ("P", s("PM")),
                ("Cell", Datum::List(vec![s("M4"), s("MGR1:1:20"), int(90)])),
            ],
        );
        // ECM-061: a second rail 200 above the first.
        let r1 = put(
            &mut doc,
            "L.Rail",
            plane,
            "R1",
            vec![
                ("P", s("PM")),
                ("S", s("R1")),
                ("Size", len(400)),
                ("At", xy(50, 300)),
            ],
        );
        let r2 = put(
            &mut doc,
            "L.Rail",
            plane,
            "R2",
            vec![
                ("P", s("PM")),
                ("Size", len(400)),
                (
                    "Mate",
                    map(&[("src", s("V1")), ("dest", s("R1:V1")), ("dy", int(200))]),
                ),
            ],
        );
        // ECM-063: an end bracket 20 from the rail start, five terminals after it.
        let bracket = put(
            &mut doc,
            "L.Dev",
            r1,
            "EB",
            vec![
                ("P", s("R1")),
                (l3::POSITION, int(100)),
                ("At", xy(20, 0)),
                ("Width", Datum::Real(10.0)),
            ],
        );
        let terminals: Vec<ObjectId> = (1..=5)
            .map(|i| {
                put(
                    &mut doc,
                    "L.Dev",
                    r1,
                    &format!("X{}", 6 - i),
                    vec![
                        ("P", s("R1")),
                        (l3::POSITION, int(100 + 100 * i)),
                        ("Width", Datum::Real(6.0)),
                    ],
                )
            })
            .collect();
        // ECM-062, ECM-065: three holders 20 from both ends; adapters lined up between them.
        let bus = put(
            &mut doc,
            "L.Bus",
            plane,
            "BB",
            vec![
                ("P", s("PM")),
                ("S", s("B1")),
                ("Size", len(500)),
                ("At", xy(50, 600)),
                (
                    "Spec",
                    map(&[
                        ("holders", int(3)),
                        ("startoffset", int(20)),
                        ("endoffset", int(-20)),
                    ]),
                ),
            ],
        );
        let adapters: Vec<ObjectId> = (1..=5)
            .map(|i| {
                put(
                    &mut doc,
                    "L.Dev",
                    bus,
                    &format!("A{i}"),
                    vec![
                        ("P", s("B1")),
                        (l3::POSITION, int(i)),
                        ("Width", Datum::Real(45.0)),
                    ],
                )
            })
            .collect();
        // ECM-064: a switch from a 3D macro with a marker; a knob on the other plane at its
        // shaft.
        let q1 = put(
            &mut doc,
            "L.Dev",
            plane,
            "Q1",
            vec![
                ("P", s("PM")),
                ("At", xy(400, 50)),
                ("Marker", s("Q1")),
                ("Macro", s("switch.sschlm")),
            ],
        );
        let knob = put(
            &mut doc,
            "L.Dev",
            plane,
            "Knob",
            vec![
                ("P", s("DOOR")),
                ("Mate", map(&[("src", s("C")), ("dest", s("Q1:SHAFT"))])),
            ],
        );
        // The schematic: a layout space holding two panels, one with a mounting grid.
        let mut sdoc = Document::new();
        let sroot = Object::new("project");
        let sroot_id = sroot.id;
        sdoc.insert(sroot);
        let (ls, ch) = crate::layout_space::create(&sdoc, sroot_id, "LS", "").unwrap();
        apply_raw(&mut sdoc, vec![ch]);
        let mut n = 0;
        let mut store = |_: &Model| -> Result<String, String> {
            n += 1;
            Ok(format!("m{n}"))
        };
        let (front_panel, cs) = m3::mounting_panel(
            &sdoc,
            &[],
            ls,
            &Rigid::IDENTITY,
            (800.0, 1000.0, 3.0),
            &mut store,
        )
        .unwrap();
        apply_raw(&mut sdoc, cs);
        let (door_panel, cs) = m3::mounting_panel(
            &sdoc,
            &[],
            ls,
            &at(0.0, -300.0, 0.0),
            (800.0, 1000.0, 3.0),
            &mut store,
        )
        .unwrap();
        apply_raw(&mut sdoc, cs);
        let surface_of = |doc: &Document, item: ObjectId| {
            lg::of_item(doc, item)
                .into_iter()
                .find(|o| lg::kind(o) == Some(Kind::MountingSurface))
                .unwrap()
                .clone()
        };
        let door = surface_of(&sdoc, door_panel);
        apply_raw(
            &mut sdoc,
            vec![Change::set(
                door.id,
                lg::NAME_KEY,
                crate::value::Value::Text("Door".into()),
            )],
        );
        let front = surface_of(&sdoc, front_panel);
        let grid = lg::mounting_grid(&front, "MGR1", (0.0, 0.0), (5.0, 5.0), (10, 40)).unwrap();
        apply_raw(&mut sdoc, vec![Change::Insert(grid)]);
        let mut macros = |path: &str, letter: char| -> Result<Vec<Object>, String> {
            assert_eq!((path, letter), ("switch.sschlm", 'A'));
            let mut body =
                p3::new_item(ObjectId::new(), "Switch", "m-switch", &Rigid::IDENTITY, "");
            body.parent = None;
            let shaft = lg::new(body.id, Kind::MountingPoint, "SHAFT", &at(10.0, 25.0, 40.0));
            Ok(vec![body, shaft])
        };
        let structure = l3::structure(&doc, root);
        let g = generate(
            &doc,
            &structure,
            &sdoc,
            &HashMap::from([(space, ls)]),
            ("MacroVariant", &mut macros),
            &mut store,
        );
        assert!(g.messages.is_empty(), "{:?}", g.messages);
        apply_raw(&mut sdoc, g.changes.clone());
        let id_of = |c: ObjectId| match &g.placed[&c] {
            Placed::Item { id, .. } | Placed::Rail { id, .. } | Placed::Busbar { id, .. } => *id,
            other => panic!("{other:?}"),
        };
        let world = |c: ObjectId| p3::world(&sdoc, sdoc.get(id_of(c)).unwrap());
        let near = |a: seized_geom::view3d::Vec3, b: seized_geom::view3d::Vec3| {
            (a.x - b.x).abs() < 1e-6 && (a.y - b.y).abs() < 1e-6 && (a.z - b.z).abs() < 1e-6
        };
        let origin = v3(0.0, 0.0, 0.0);
        let fw = lg::world(&sdoc, sdoc.get(front.id).unwrap());
        // Coordinate, marker and surface id: one place, 100/150 from the surface origin.
        let p1 = world(d1).apply(origin);
        assert!(near(p1, fw.apply(v3(100.0, 150.0, 0.0))), "{p1:?}");
        assert!(near(world(d2).apply(origin), p1));
        assert!(near(world(d3).apply(origin), p1));
        // The grid: M4 at cell (1, 20), turned 90°.
        let m4 = world(d4).apply(v3(0.0, 25.0, 0.0));
        assert!(near(m4, fw.apply(v3(0.0, 95.0, 0.0))), "{m4:?}");
        let x = world(d4).apply_direction(v3(1.0, 0.0, 0.0));
        assert!(near(x, fw.apply_direction(v3(0.0, 1.0, 0.0))), "{x:?}");
        // The second rail sits 200 above the first.
        let v1 = |c: ObjectId| match &g.placed[&c] {
            Placed::Rail { handles, .. } => find(handles, "V1").unwrap().translation,
            other => panic!("{other:?}"),
        };
        assert!(near(
            v1(r2),
            v1(r1) + fw.apply_direction(v3(0.0, 200.0, 0.0))
        ));
        assert!(near(v1(r1), fw.apply(v3(50.0, 300.0, 0.0))));
        // The end bracket 20 from the rail start, the terminals gapless after it in Position
        // order (their names run the other way).
        let along = |c: ObjectId| {
            let start = match &g.placed[&r1] {
                Placed::Rail { handles, .. } => *find(handles, "V1").unwrap(),
                _ => unreachable!(),
            };
            start.inverse().apply(world(c).apply(origin)).x
        };
        assert!((along(bracket) - 20.0).abs() < 1e-6, "{}", along(bracket));
        for (i, t) in terminals.iter().enumerate() {
            assert!(
                (along(*t) - (30.0 + 6.0 * i as f64)).abs() < 1e-6,
                "terminal {i} at {}",
                along(*t)
            );
        }
        // Holders 20 from both ends and in the middle.
        let mut centres: Vec<f64> = sdoc
            .children(id_of(bus))
            .filter(|o| o.text(d3::BUSBAR_ROLE_KEY) == "support")
            .map(|o| p3::placement(o).translation.x + d3::SUPPORT_WIDTH / 2.0)
            .collect();
        centres.sort_by(f64::total_cmp);
        assert_eq!(centres, [20.0, 250.0, 480.0]);
        // The adapters from the first holder, the fifth flush after the middle holder.
        let pole = match &g.placed[&bus] {
            Placed::Busbar { poles, .. } => poles[0].1,
            _ => unreachable!(),
        };
        let pw = lg::world(&sdoc, sdoc.get(pole).unwrap());
        let xs: Vec<f64> = adapters
            .iter()
            .map(|a| pw.inverse().apply(world(*a).apply(origin)).x)
            .collect();
        assert_eq!(xs, [30.0, 75.0, 120.0, 165.0, 260.0]);
        // The knob follows the switch's shaft across the branches.
        let shaft = match &g.placed[&q1] {
            Placed::Item { handles, .. } => find(handles, "SHAFT").unwrap().translation,
            _ => unreachable!(),
        };
        assert!(near(shaft, fw.apply(v3(410.0, 75.0, 40.0))), "{shaft:?}");
        assert!(near(world(knob).apply(origin), shaft));
        assert_eq!(
            sdoc.get(id_of(knob)).unwrap().parent,
            Some(door_panel),
            "on the door's panel"
        );
    }
}
