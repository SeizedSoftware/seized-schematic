//! Generating the 3D layout (T11.40, T11.41, ADR-0186; spec ECM-056 to ECM-066): the 3D
//! structure of a configurator project walked parents first, each component placed into the
//! generated schematic project. Enclosures by size and mate onto a layout space or a placed
//! enclosure; enclosure parts and mounting panels found on their enclosure (a mounting panel
//! without one created free); planes found by their Id; locked areas and cut-outs on their
//! plane; mounting rails, wire ducts and busbar systems on their plane; devices on a plane, a
//! rail (lined up), a busbar (lined up between the holders), a grid cell or another part, as
//! boxes or 3D macros.

use std::collections::HashMap;
use std::sync::Arc;

use crate::busbars3d::{self as bb, Busbars};
use crate::command::{Change, apply_raw};
use crate::config_component::{self as cc, Datum};
use crate::config_discipline::Structure;
use crate::config_layout3d::{self as l3, AngleUnit, Class3d, Mate};
use crate::config_model as cm;
use crate::devices3d::{self as d3, Body};
use crate::drilling::{self, Cutout, DrillType, Subtype};
use crate::identifier::{Block, DEVICE_BLOCKS, Syntax};
use crate::logic3d::{self as lg, Kind};
use crate::mechanics3d::{self as m3, EnclosureType, LengthHandle, LengthKind, Store};
use crate::object::{Document, Object, ObjectId};
use crate::part_macro::{self, MacroRef};
use crate::part_reference as pr;
use crate::parts;
use crate::placement3d as p3;
use crate::value::Value;
use seized_geom::model3d::{Model, Quat, Rigid};
use seized_geom::view3d::v3;

/// Where a 3D macro is named: by a component's parameter, or by its part.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MacroFile<'a> {
    Component(&'a str),
    Part(&'a MacroRef),
}

/// A 3D macro's body and the size of the box around it along its axes.
pub type Sized3d = (Arc<Body>, (f64, f64, f64));

/// Loads a variant (the file's first without a letter) of a 3D macro, its models stored in
/// the project already, with the size of the box around it.
pub type Macros<'a> = dyn FnMut(MacroFile<'_>, Option<char>) -> Result<Sized3d, String> + 'a;

/// What the generator takes from outside the two models.
pub struct Sources<'a> {
    /// The parameter choosing a 3D macro's variant.
    pub variant_param: &'a str,
    /// The parts database (ECM-056, ECM-060).
    pub parts: Option<&'a Document>,
    /// How device tags are written.
    pub syntax: &'a Syntax,
    pub macros: &'a mut Macros<'a>,
}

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
        /// A bar's width.
        width: f64,
    },
    /// An area or a cut-out, with its handles: other objects are placed by them.
    On {
        id: ObjectId,
        handles: Vec<(String, Rigid)>,
    },
}

impl Placed {
    fn handles(&self) -> &[(String, Rigid)] {
        match self {
            Placed::Item { handles, .. }
            | Placed::Surface { handles, .. }
            | Placed::Rail { handles, .. }
            | Placed::On { handles, .. } => handles,
            _ => &[],
        }
    }

    /// The object it is in the schematic project.
    pub fn id(&self) -> ObjectId {
        match self {
            Placed::Space(id)
            | Placed::Item { id, .. }
            | Placed::Surface { id, .. }
            | Placed::Rail { id, .. }
            | Placed::Busbar { id, .. }
            | Placed::On { id, .. } => *id,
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
/// point (bottom left of its back), and the middles of its edges clockwise from the top: M1
/// top, M2 right, M3 bottom, M4 left.
pub fn device_handles(w: f64, h: f64) -> Vec<(String, Rigid)> {
    vec![
        ("C".into(), at(0.0, 0.0, 0.0)),
        ("M1".into(), at(w / 2.0, h, 0.0)),
        ("M2".into(), at(w, h / 2.0, 0.0)),
        ("M3".into(), at(w / 2.0, 0.0, 0.0)),
        ("M4".into(), at(0.0, h / 2.0, 0.0)),
    ]
}

/// The handles of 3D macro `body` of `size` on what it stands on (ECM-064): the mounting
/// points, handles and base points it names, then those of the box around it, C being where
/// the macro itself is held.
fn body_handles(body: &Body, size: (f64, f64, f64)) -> Vec<(String, Rigid)> {
    let mut alone = Document::new();
    for o in &body.elements {
        alone.insert(o.clone());
    }
    let mut out: Vec<(String, Rigid)> = body
        .elements
        .iter()
        .filter(|o| {
            matches!(
                lg::kind(o),
                Some(Kind::MountingPoint | Kind::Handle | Kind::BasePoint)
            ) && !o.text(lg::NAME_KEY).is_empty()
        })
        .map(|o| (o.text(lg::NAME_KEY).to_string(), lg::world(&alone, o)))
        .collect();
    let corner = at(body.corner.0, body.corner.1, 0.0);
    out.push(("C".into(), Rigid::IDENTITY));
    out.extend(
        device_handles(size.0, size.1)
            .into_iter()
            .map(|(n, f)| (n, corner.then_inner(&f))),
    );
    out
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
        Datum::Str(s) => s.trim().parse().map_err(|_| format!("{s} is no number")),
        other => other
            .number()
            .ok_or_else(|| format!("{other:?} is no number")),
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

/// A map's text entry `k` (any case), if present.
fn map_text(d: &Datum, k: &str) -> Option<String> {
    let Datum::Map(_, m) = d else {
        return None;
    };
    m.iter().find_map(|(key, v)| match key {
        Datum::Str(s) if s.eq_ignore_ascii_case(k) => text_of(v),
        _ => None,
    })
}

/// The drilling pattern a cut-out's `SupplementaryMap` names (ECM-059), when it is of type 8.
fn pattern_name(d: &Datum) -> Result<Option<String>, String> {
    if map_number(d, &["type"])? != Some(8.0) {
        return Ok(None);
    }
    map_text(d, "pattern")
        .map(Some)
        .ok_or_else(|| "A cut-out of type 8 names its drilling pattern".into())
}

/// A cut-out's shape from its `SupplementaryMap` (ECM-059): `type` 1 drill hole (`diameter`
/// or `width`), 2 threaded hole (`diameter`), 3 rectangle (`width`, `height`, optionally
/// `radius` or `chamfer`), 4 slotted hole (`length`, `height`), 5 hexagon and 6 octagon
/// (`edge`), 7 user-defined (`file`). Type 8, a drilling pattern, is several cut-outs: see
/// [`pattern_name`].
pub fn cutout_shape(d: &Datum) -> Result<(DrillType, Subtype, [f64; 3], String), String> {
    if !matches!(d, Datum::Map(..)) {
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
            let file = map_text(d, "file").unwrap_or_default();
            return Ok((DrillType::Outline, Subtype::Square, [0.0; 3], file));
        }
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
    /// The holders modelled as components on a busbar system: start and width along the bars
    /// (ECM-065).
    bus_holders: HashMap<ObjectId, Vec<(f64, f64)>>,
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
                    .filter(|k| doc.get(*k).is_some_and(|o| cm::name(o) == t))
                    // The same one at every run when several have the name.
                    .min()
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
/// project `sdoc`, whose layout spaces for the layout space components are `spaces`. The parts
/// the components name are copied into the project first.
pub fn generate(
    cdoc: &Document,
    s: &Structure,
    sdoc: &Document,
    spaces: &HashMap<ObjectId, ObjectId>,
    from: Sources<'_>,
    store: &mut Store<'_>,
) -> Generated {
    let Sources {
        variant_param,
        parts,
        syntax,
        macros,
    } = from;
    let cx = Inputs {
        cdoc,
        s,
        spaces,
        unit: l3::angle_unit(cdoc),
        variant_param,
        syntax,
    };
    let mut work = sdoc.clone();
    let mut st = State::default();
    let mut out = Generated::default();
    take_parts(&cx, parts, &mut work, &mut out);
    // In structure order, but one placed relative to a component further on waits for it, and
    // what it carries waits with it. When nothing moves any more the rest is tried as it is:
    // each says then what it misses.
    let mut waiting = s.all();
    let mut last = false;
    while !waiting.is_empty() {
        let mut later: Vec<ObjectId> = Vec::new();
        let before = waiting.len();
        for c in waiting {
            let Some(k) = l3::class_of(cdoc, c) else {
                continue;
            };
            let missing = || {
                s.parent(c).is_some_and(|p| later.contains(&p))
                    || mate_of(&cx, c).ok().flatten().is_some_and(|m| {
                        m.dest
                            .target
                            .as_deref()
                            .is_some_and(|t| st.target(cdoc, t).is_none())
                    })
            };
            if !last && missing() {
                later.push(c);
                continue;
            }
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
        last = later.len() == before;
        waiting = later;
    }
    out.placed = st.placed;
    out
}

/// The mate placing component `c`, if it has one.
fn mate_of(cx: &Inputs<'_>, c: ObjectId) -> Result<Option<Mate>, String> {
    l3::mate(&typed(cx.cdoc, c, &["MateMap", "Mate"])?, cx.unit)
}

/// The part component `c` names (ECM-053): its number and variant.
fn part_named(cdoc: &Document, c: ObjectId) -> Result<Option<(String, String)>, String> {
    let Some(number) = text_of(&typed(cdoc, c, &["PartNumber"])?) else {
        return Ok(None);
    };
    let variant = text_of(&typed(cdoc, c, &["ArticleVariant"])?).unwrap_or_default();
    Ok(Some((number, variant)))
}

/// The parts and drilling patterns the components of the structure name, copied from parts
/// database `central` into the project where it does not have them; a message for each that
/// neither has.
fn take_parts(
    cx: &Inputs<'_>,
    central: Option<&Document>,
    work: &mut Document,
    out: &mut Generated,
) {
    let mut wanted: Vec<(String, String)> = Vec::new();
    let mut patterns: Vec<String> = Vec::new();
    for c in cx.s.all() {
        let label = || cm::absolute_name(cx.cdoc, c);
        // A value that cannot be calculated is reported where the component is placed.
        if let Ok(Some((number, variant))) = part_named(cx.cdoc, c)
            && pr::stored(work, &number, &variant).is_none()
            && !wanted.contains(&(number.clone(), variant.clone()))
        {
            // Without a parts database one message about that is enough: the caller's.
            let Some(central) = central else { continue };
            if parts::find(central, &number, &variant).is_some() {
                wanted.push((number, variant));
            } else {
                out.messages.push(
                    format!("{}: there is no part {number} {variant}", label())
                        .trim()
                        .into(),
                );
            }
        }
        if l3::class_of(cx.cdoc, c) == Some(Class3d::Cutout)
            && let Ok(d) = typed(cx.cdoc, c, &["SupplementaryMap"])
            && let Ok(Some(p)) = pattern_name(&d)
            && drilling::pattern(work, &p).is_none()
            && !patterns.contains(&p)
        {
            patterns.push(p);
        }
    }
    if wanted.is_empty() && patterns.is_empty() {
        return;
    }
    let Some(central) = central else { return };
    match pr::store_parts(work, central, &wanted) {
        Ok(cs) => {
            apply_raw(work, cs.clone());
            out.changes.extend(cs);
        }
        Err(e) => out.messages.push(e),
    }
    let Some(store) = pr::store(work).map(|o| o.id) else {
        return;
    };
    for p in patterns {
        // A copied part may have brought it.
        if drilling::pattern(work, &p).is_some() {
            continue;
        }
        if let Some(o) = drilling::pattern(central, &p) {
            let cs: Vec<Change> = central
                .copy_subtree(o.id, Some(store))
                .into_iter()
                .map(Change::Insert)
                .collect();
            apply_raw(work, cs.clone());
            out.changes.extend(cs);
        }
    }
}

/// What a component looks like: its 3D macro, or its part's, with the box around it, and its
/// part's size.
struct Shape {
    body: Option<Sized3d>,
    /// Width, height and depth.
    part: Option<(f64, f64, f64)>,
}

/// The shape of component `c` (ECM-056, ECM-060): the macro it names itself wins over its
/// part's; a part's 2D macro is none.
fn shape(
    cx: &Inputs<'_>,
    work: &Document,
    c: ObjectId,
    macros: &mut Macros<'_>,
) -> Result<Shape, String> {
    let part = part_named(cx.cdoc, c)?.and_then(|(n, v)| pr::stored(work, &n, &v));
    let chosen = cc::value(cx.cdoc, c, cx.variant_param).unwrap_or(Datum::Null);
    let body = if let Some(path) = text_of(&typed(cx.cdoc, c, &["Macro3D"])?) {
        let letter = l3::macro_variant(&chosen)?;
        Some(macros(MacroFile::Component(&path), Some(letter))?)
    } else if let Some(m) = part.and_then(part_macro::graphical).filter(|m| {
        crate::macros::Kind::of_path(std::path::Path::new(&m.file))
            == Some(crate::macros::Kind::Layout3d)
    }) {
        // The component's own choice of a variant wins over the part's preset.
        let letter = (chosen != Datum::Null)
            .then(|| l3::macro_variant(&chosen))
            .transpose()?;
        Some(macros(MacroFile::Part(&m), letter)?)
    } else {
        None
    };
    Ok(Shape {
        body,
        part: part.and_then(d3::all_dimensions),
    })
}

/// What item `id`, placed by the changes `cs`, is besides its shape: its name, its device tag,
/// its part (unless the device of its tag has parts already) and the drilling pattern used.
fn identity(
    cx: &Inputs<'_>,
    work: &Document,
    c: ObjectId,
    id: ObjectId,
    cs: &mut Vec<Change>,
) -> Result<(), String> {
    let cdoc = cx.cdoc;
    let tag = text_of(&typed(cdoc, c, &["DeviceTag"])?);
    let name = tag
        .clone()
        .unwrap_or_else(|| cdoc.get(c).map(cm::name).unwrap_or_default().to_string());
    let mut own = vec![Change::set(id, p3::NAME_KEY, Value::Text(name))];
    if let Some(tag) = &tag {
        // Written without signs, it is the device's own name.
        let blocks = cx
            .syntax
            .parse_tag(tag, &DEVICE_BLOCKS)
            .map(|n| n.blocks)
            .unwrap_or_else(|_| vec![(Block::Device, tag.clone())]);
        own.extend(
            blocks
                .into_iter()
                .map(|(b, v)| Change::set(id, b.key(), Value::Text(v))),
        );
    }
    let mut after = work.clone();
    apply_raw(&mut after, cs.clone());
    apply_raw(&mut after, own.clone());
    if let Some((number, variant)) = part_named(cdoc, c)?
        && let Some(part) = pr::stored(work, &number, &variant)
    {
        if let Some(t) = pr::main_template(work, part) {
            let definition = t.text(crate::function_template::DEFINITION_KEY);
            own.push(Change::set(
                id,
                crate::function::DEFINITION_KEY,
                Value::Text(definition.into()),
            ));
        }
        let item = after.get(id).ok_or("The placed item is gone")?;
        if pr::references(&after, p3::part_holder(&after, item).id).is_empty() {
            own.push(Change::set(
                id,
                crate::function::MAIN_KEY,
                Value::Bool(true),
            ));
            own.extend(pr::new_references(id, &[pr::Row::new(&number, &variant)])?);
        }
        if let Some(wanted) = text_of(&typed(cdoc, c, &["DrillingPatternVariant"])?) {
            let used = drilling::REFS
                .of(work, part.id)
                .into_iter()
                .map(|r| r.text(drilling::REF_NAME_KEY))
                .find(|n| {
                    *n == wanted
                        || drilling::pattern(work, n)
                            .is_some_and(|p| p.text(drilling::VARIANT_KEY) == wanted)
                })
                .ok_or_else(|| format!("Part {number} has no drilling pattern variant {wanted}"))?;
            own.push(Change::set(
                id,
                drilling::USED_PATTERN_KEY,
                Value::Text(used.into()),
            ));
        }
    }
    cs.extend(own);
    Ok(())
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
    syntax: &'a Syntax,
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
        /// Start and width along the bars, in order.
        holders: Vec<(f64, f64)>,
        width: f64,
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
    let mate = mate_of(cx, c)?;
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
            let shape = shape(cx, work, c, macros)?;
            // The base it stands on, from the macro's handle; its size wins over the part's.
            let (corner, (w, d, h)) = match &shape.body {
                Some((b, size)) => (b.corner, *size),
                None => {
                    let (pw, ph, pd) = shape.part.unzip3();
                    let (Some(w), Some(h), Some(d)) =
                        (dims.width.or(pw), dims.height.or(ph), dims.depth.or(pd))
                    else {
                        return Err(
                            "An enclosure needs its Dimension (height, width and depth), a part with them or a 3D macro".into(),
                        );
                    };
                    ((0.0, 0.0), (w, d, h))
                }
            };
            let handles: Vec<(String, Rigid)> = enclosure_handles(w, d)
                .into_iter()
                .map(|(n, (x, y))| (n, at(corner.0 + x, corner.1 + y, 0.0)))
                .collect();
            let t = match &mate {
                None => at(-corner.0, -corner.1, 0.0),
                Some(m) => {
                    let src = m.src.as_deref().unwrap_or("C1");
                    let handle = handles
                        .iter()
                        .find(|(n, _)| n.eq_ignore_ascii_case(src) && !n.starts_with("CUB"))
                        .map(|(_, f)| *f)
                        .ok_or_else(|| format!("An enclosure is placed by C1 to C4, not {src}"))?;
                    let parent_handles = s
                        .parent(c)
                        .and_then(|p| st.placed.get(&p))
                        .map(|p| p.handles().to_vec())
                        .unwrap_or_default();
                    let dest = st.destination(cdoc, m, &parent_handles, "")?;
                    l3::place(&Rigid::IDENTITY, &dest, &handle, m)
                }
            };
            let (id, panel, mut cs) = match &shape.body {
                Some((body, _)) => {
                    let to = t.then_inner(&at(corner.0, corner.1, 0.0));
                    let (id, cs) = d3::place_body(work, space, body, &to)?;
                    // One stored with its contents may have its mounting panel in it.
                    let panel = cs.iter().find_map(|ch| match ch {
                        Change::Insert(o)
                            if o.text(crate::function::DEFINITION_KEY)
                                == m3::MOUNTING_PANEL_DEFINITION =>
                        {
                            Some(o.id)
                        }
                        _ => None,
                    });
                    (id, panel, cs)
                }
                None => {
                    let kind = EnclosureType::Component;
                    let (id, panel, cs) = m3::enclosure(work, space, &t, (w, d, h), kind, store)?;
                    (id, Some(panel), cs)
                }
            };
            identity(cx, work, c, id, &mut cs)?;
            let world = handles
                .into_iter()
                .map(|(n, f)| (n, t.then_inner(&f)))
                .collect();
            (
                Placed::Item {
                    id,
                    handles: world,
                    panel,
                    front: None,
                },
                cs,
            )
        }
        Class3d::EnclosurePart => {
            let (enclosure, _) = parent_item().ok_or("It belongs to no placed enclosure")?;
            let id_value = text_of(&typed(cdoc, c, &["Id"])?).unwrap_or(name);
            let part = items_below(work, enclosure)
                .into_iter()
                .find(|o| o.text(p3::NAME_KEY).eq_ignore_ascii_case(&id_value))
                .ok_or_else(|| format!("The enclosure has no part {id_value}"))?;
            (item(part.id), m3::door_surfaces(work, part))
        }
        Class3d::MountingPanel | Class3d::FreeMountingPanel => match parent_item() {
            Some((_, Some(panel))) if k == Class3d::MountingPanel => (item(panel), Vec::new()),
            _ => {
                let space = space().ok_or("It lies in no enclosure and no layout space")?;
                let shape = shape(cx, work, c, macros)?;
                let t = match (&mate, coordinate) {
                    (Some(m), _) => {
                        let dest = st.destination(cdoc, m, &[], "")?;
                        l3::place(&Rigid::IDENTITY, &dest, &Rigid::IDENTITY, m)
                    }
                    (None, Some((x, y))) => at(x, 0.0, y),
                    (None, None) => Rigid::IDENTITY,
                };
                let (id, mut cs) = if let Some((body, _)) = &shape.body {
                    let to = t.then_inner(&at(body.corner.0, body.corner.1, 0.0));
                    d3::place_body(work, space, body, &to)?
                } else {
                    let (pw, ph, pd) = shape.part.unzip3();
                    let (Some(w), Some(h), Some(d)) =
                        (dims.width.or(pw), dims.height.or(ph), dims.depth.or(pd))
                    else {
                        return Err(
                            "A free mounting panel needs its Dimension (height, width and depth), a part with them or a 3D macro".into(),
                        );
                    };
                    m3::mounting_panel(work, &[], space, &t, (w, h, d), store)?
                };
                identity(cx, work, c, id, &mut cs)?;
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
            let surface = logic_world(work, sobj);
            let own = device_handles(w, h);
            let to = on_surface(
                (cdoc, st),
                &surface,
                &own,
                (&mate, coordinate, dims.angle.unwrap_or(0.0)),
            )?;
            // A locked area lies along its surface.
            let quarter = to.angle.rem_euclid(90.0);
            if quarter.min(90.0 - quarter) > 1e-6 {
                return Err("An area is turned by quarter turns only".into());
            }
            let ((x, y), (x2, y2)) = crate::arrange3d::rect_of(&to.local, (w, h));
            let kind = supplementary_type(&typed(cdoc, c, &["SupplementaryMap"])?)?;
            let o = match kind {
                2 => drilling::restricted_area(sobj, x, y, x2 - x, y2 - y)?,
                _ => crate::collision3d::locked_area(sobj, x, y, x2 - x, y2 - y)?,
            };
            (
                Placed::On {
                    id: o.id,
                    handles: to.world_of(own),
                },
                vec![Change::Insert(o)],
            )
        }
        Class3d::Cutout => {
            let sid = plane()?;
            let sobj = work.get(sid).ok_or("The surface is gone")?;
            let own = vec![("C".to_string(), Rigid::IDENTITY)];
            let to = on_surface(
                (cdoc, st),
                &logic_world(work, sobj),
                &own,
                (&mate, coordinate, dims.angle.unwrap_or(0.0)),
            )?;
            let spec = typed(cdoc, c, &["SupplementaryMap"])?;
            let shapes: Vec<Cutout> = match pattern_name(&spec)? {
                Some(name) => {
                    let p = drilling::pattern(work, &name)
                        .ok_or_else(|| format!("There is no drilling pattern {name}"))?;
                    let holes = drilling::holes(work, p, (0.0, 0.0), None);
                    if holes.is_empty() {
                        return Err(format!("Drilling pattern {name} has no cut-outs"));
                    }
                    holes
                }
                None => {
                    let (kind, subtype, dimensions, outline) = cutout_shape(&spec)?;
                    vec![Cutout {
                        kind,
                        subtype,
                        at: (0.0, 0.0),
                        angle: 0.0,
                        dimensions,
                        outline,
                        always: false,
                    }]
                }
            };
            let mut cs = Vec::new();
            for cut in shapes {
                let p = to.local.apply(v3(cut.at.0, cut.at.1, 0.0));
                let cut = Cutout {
                    at: (p.x, p.y),
                    // A round hole has no angle.
                    angle: if cut.kind.turns() {
                        cut.angle + to.angle
                    } else {
                        0.0
                    },
                    ..cut
                };
                cs.push(drilling::insert(work, sobj, &cut)?);
            }
            (
                Placed::On {
                    id: cs[0].id,
                    handles: to.world_of(own),
                },
                cs.into_iter().map(Change::Insert).collect(),
            )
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
            // A part by the meter is measured like a device: its height across the rail, its
            // depth off the surface.
            let (_, ph, pd) = shape(cx, work, c, macros)?.part.unzip3();
            let width = named_number(cdoc, c, "Width").or(ph).unwrap_or(dw);
            let height = named_number(cdoc, c, "Height").or(pd).unwrap_or(dh);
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
            identity(cx, work, c, id, &mut cs)?;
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
            // None: the holders are components on it (ECM-065).
            if count != 0.0 && (count < 2.0 || count.fract() != 0.0) {
                return Err("A busbar system has at least two holders".into());
            }
            let bars = map_number(&spec, &["bars"])?.unwrap_or(3.0);
            if !(2.0..=12.0).contains(&bars) || bars.fract() != 0.0 {
                return Err("A busbar system has 2 to 12 bars".into());
            }
            let (_, ph, pd) = shape(cx, work, c, macros)?.part.unzip3();
            let half = bb::SUPPORT_WIDTH / 2.0;
            let first = map_number(&spec, &["startoffset"])?.unwrap_or(half);
            let last = length + map_number(&spec, &["endoffset"])?.unwrap_or(-half);
            let n = count as u32;
            let holders: Vec<f64> = (0..n)
                .map(|i| first + (last - first) * f64::from(i) / f64::from(n - 1) - half)
                .collect();
            let b = Busbars {
                poles: bars as u32,
                length,
                spacing: map_number(&spec, &["spacing"])?.unwrap_or(60.0),
                profile: (ph.unwrap_or(12.0), pd.unwrap_or(5.0)),
                support_height: 30.0,
                support: bb::Support::default(),
                delivery: None,
            };
            let at = bb::Place {
                start: coordinate.unwrap_or((0.0, 0.0)),
                angle: dims.angle.unwrap_or(0.0),
                supports: &holders,
            };
            let (id, mut cs) = bb::busbar_system(work, sobj, &at, &b, (None, None), store)?;
            let poles: Vec<(String, ObjectId)> = cs
                .iter()
                .filter_map(|ch| match ch {
                    Change::Insert(o) if p3::is_item(o) && o.parent == Some(id) => Some(o),
                    _ => None,
                })
                .filter(|o| bb::is_pole(o))
                .filter_map(|o| {
                    inserted_surface(&cs, o.id, "Top")
                        .map(|s| (o.text(p3::NAME_KEY).to_string(), s))
                })
                .collect();
            identity(cx, work, c, id, &mut cs)?;
            (
                Placed::Busbar {
                    id,
                    poles,
                    holders,
                    width: b.profile.0,
                },
                cs,
            )
        }
        Class3d::Device => place_device(cx, work, st, c, (&mate, coordinate), macros, store)?,
    })
}

/// Whether an optional size is known, by width, height and depth.
trait Unzip3 {
    fn unzip3(self) -> (Option<f64>, Option<f64>, Option<f64>);
}

impl Unzip3 for Option<(f64, f64, f64)> {
    fn unzip3(self) -> (Option<f64>, Option<f64>, Option<f64>) {
        (self.map(|s| s.0), self.map(|s| s.1), self.map(|s| s.2))
    }
}

/// The items below item `id`, nearest first.
fn items_below(doc: &Document, id: ObjectId) -> Vec<&Object> {
    let mut out: Vec<&Object> = doc.children(id).filter(|o| p3::is_item(o)).collect();
    let mut k = 0;
    while let Some(o) = out.get(k) {
        out.extend(doc.children(o.id).filter(|o| p3::is_item(o)));
        k += 1;
    }
    out
}

/// Where an area or a cut-out lies on its surface.
struct OnSurface {
    world: Rigid,
    /// In the surface's coordinates.
    local: Rigid,
    /// Its rotation about the surface's normal.
    angle: f64,
}

impl OnSurface {
    fn world_of(&self, own: Vec<(String, Rigid)>) -> Vec<(String, Rigid)> {
        own.into_iter()
            .map(|(n, f)| (n, self.world.then_inner(&f)))
            .collect()
    }
}

/// An object with handles `own` placed flat on `surface` (ECM-058, ECM-059): by its mate, onto
/// the surface's origin or a handle of another placed object, projected onto the surface;
/// else at its coordinate, turned by `angle`.
fn on_surface(
    (cdoc, st): (&Document, &State),
    surface: &Rigid,
    own: &[(String, Rigid)],
    (mate, coordinate, angle): (&Option<Mate>, Option<(f64, f64)>, f64),
) -> Result<OnSurface, String> {
    let world = match mate {
        Some(m) => {
            let src = m.src.as_deref().unwrap_or("C");
            let handle = *find(own, src).ok_or_else(|| format!("It has no handle {src}"))?;
            let dest = st.destination(cdoc, m, &[("V1".to_string(), *surface)], "V1")?;
            l3::place(surface, &dest, &handle, m)
        }
        None => {
            let (x, y) = coordinate.unwrap_or((0.0, 0.0));
            surface
                .then_inner(&at(x, y, 0.0))
                .then_inner(&about_z(angle))
        }
    };
    let local = surface.inverse().then_inner(&world);
    let x = local.apply_direction(v3(1.0, 0.0, 0.0));
    let angle = x.y.atan2(x.x).to_degrees();
    let flat = at(local.translation.x, local.translation.y, 0.0).then_inner(&about_z(angle));
    Ok(OnSurface {
        world: surface.then_inner(&flat),
        local: flat,
        angle,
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
    // What it sits on: the nearest carrier up the structure.
    let carrier = ancestor(cx.s, &st.placed, c, |pc, p| match p {
        Placed::Surface { id, .. } => Some(Carrier::Surface(*id)),
        Placed::Rail { top, .. } => Some(Carrier::Rail {
            rail: pc,
            top: *top,
        }),
        Placed::Busbar {
            poles,
            holders,
            width,
            ..
        } => {
            let mut all: Vec<(f64, f64)> =
                holders.iter().map(|x| (*x, bb::SUPPORT_WIDTH)).collect();
            all.extend(st.bus_holders.get(&pc).into_iter().flatten());
            all.sort_by(|a, b| a.0.total_cmp(&b.0));
            Some(Carrier::Busbar {
                bus: pc,
                poles: poles.clone(),
                holders: all,
                width: *width,
            })
        }
        Placed::Item { front: Some(f), .. } => Some(Carrier::Surface(*f)),
        _ => None,
    })
    .ok_or("It lies on no plane, rail or busbar")?;
    let bar = text_of(&typed(cdoc, c, &["BusBarId"])?);
    // ECM-065: a plus sign makes it a holder of the system.
    let is_holder = bar.as_deref().is_some_and(|b| b.starts_with('+'));
    let sid = match &carrier {
        Carrier::Surface(s) => *s,
        Carrier::Rail { top, .. } => *top,
        Carrier::Busbar { poles, .. } => match bar.as_deref().map(|b| b.trim_start_matches('+')) {
            Some(w) if !w.is_empty() => poles
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(w))
                .map(|(_, s)| *s)
                .ok_or_else(|| format!("The busbar system has no bar {w}"))?,
            _ => poles
                .first()
                .map(|(_, s)| *s)
                .ok_or("The busbar system has no bars")?,
        },
    };
    let sobj = work.get(sid).ok_or("The surface is gone")?;
    let surface = logic_world(work, sobj);
    // Its size: a macro's is its own; else what the component says, else its part.
    let shape = shape(cx, work, c, macros)?;
    let (w, h, d) = match &shape.body {
        Some((_, size)) => *size,
        None => {
            let (pw, ph, pd) = shape.part.unzip3();
            (
                named_number(cdoc, c, "Width").or(pw).unwrap_or(20.0),
                named_number(cdoc, c, "Height").or(ph).unwrap_or(50.0),
                named_number(cdoc, c, "Depth").or(pd).unwrap_or(50.0),
            )
        }
    };
    let (own, corner) = match &shape.body {
        Some((b, size)) => (body_handles(b, *size), at(b.corner.0, b.corner.1, 0.0)),
        None => (device_handles(w, h), Rigid::IDENTITY),
    };
    let handle = |n: &str| {
        find(&own, n)
            .copied()
            .ok_or_else(|| format!("The device has no handle {n}"))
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
            Some(Value::Dec(x)) => *x,
            Some(Value::Int(i)) => *i as f64,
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
    } else if let Some(m) = mate
        .as_ref()
        .filter(|_| !matches!(carrier, Carrier::Busbar { .. }))
    {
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
            (
                Carrier::Busbar {
                    bus,
                    holders,
                    width,
                    ..
                },
                given,
            ) => {
                let next = st
                    .bus_next
                    .get(bus)
                    .copied()
                    .unwrap_or_else(|| holders.first().map_or(0.0, |(x, w)| x + w));
                let mut x = given.map_or(next, |(x, _)| x);
                // Past a holder it would overlap, the part goes on flush after it.
                if !is_holder {
                    for (hx, hw) in holders {
                        if x < hx + hw && x + w > *hx {
                            x = hx + hw;
                        }
                    }
                }
                if is_holder {
                    st.bus_holders.entry(*bus).or_default().push((x, w));
                } else {
                    st.bus_next.insert(*bus, x + w);
                }
                let line = at(x, width / 2.0 - h / 2.0, 0.0);
                // An offset moves this part alone; what it is mated to is the line.
                let moved = match mate {
                    Some(m) => {
                        let zero = Rigid::IDENTITY;
                        line.then_inner(&l3::place(&zero, &zero, &zero, m))
                    }
                    None => line,
                };
                surface.then_inner(&moved).then_inner(&corner.inverse())
            }
            (Carrier::Surface(_), Some((x, y))) => surface.then_inner(&at(x, y, 0.0)),
            (Carrier::Surface(_), None) => surface,
        }
    };
    let local = surface.inverse().then_inner(&world);
    // ECM-058: nothing is placed in a locked area.
    let (lo, hi) = crate::arrange3d::rect_of(&local.then_inner(&corner), (w, h));
    if crate::collision3d::in_locked_area(work, sid, lo, (hi.0 - lo.0, hi.1 - lo.1)) {
        return Err("It would lie in a locked area of its surface".into());
    }
    let parent = sobj.parent.ok_or("The surface is on no item")?;
    let frame = p3::placement(sobj).then_inner(&local);
    let (id, mut cs) = match &shape.body {
        Some((body, _)) => d3::place_body(work, parent, body, &frame.then_inner(&corner))?,
        None => {
            let model = Model::cuboid(v3(0.0, 0.0, 0.0), v3(w, h, d));
            let hash = store(&model)?;
            let o = p3::new_item(parent, "", &hash, &frame, "");
            let id = o.id;
            let mut cs = vec![Change::Insert(o)];
            cs.extend(
                d3::device_logic(id, (w, h, d))
                    .into_iter()
                    .map(Change::Insert),
            );
            (id, cs)
        }
    };
    identity(cx, work, c, id, &mut cs)?;
    let handles: Vec<(String, Rigid)> = own
        .into_iter()
        .map(|(n, f)| (n, world.then_inner(&f)))
        .collect();
    // The next part in line goes after this one.
    if let Carrier::Rail { rail, .. } = &carrier
        && let Some(m2) = find(&handles, "M2")
    {
        st.rail_next.insert(*rail, *m2);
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
        let mut macros = |_: MacroFile<'_>, _: Option<char>| Err("none".to_string());
        let g = generate(
            &doc,
            &structure,
            &sdoc,
            &HashMap::from([(space, ls)]),
            Sources {
                variant_param: "MacroVariant",
                parts: None,
                syntax: &Syntax::default(),
                macros: &mut macros,
            },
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
        let Placed::On { id: w, .. } = g.placed[&cut] else {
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
                Value::Text("Door".into()),
            )],
        );
        let front = surface_of(&sdoc, front_panel);
        let grid = lg::mounting_grid(&front, "MGR1", (0.0, 0.0), (5.0, 5.0), (10, 40)).unwrap();
        apply_raw(&mut sdoc, vec![Change::Insert(grid)]);
        let mut macros = |file: MacroFile<'_>, letter: Option<char>| {
            assert_eq!(
                (file, letter),
                (MacroFile::Component("switch.sschlm"), Some('A'))
            );
            let mut body =
                p3::new_item(ObjectId::new(), "Switch", "m-switch", &Rigid::IDENTITY, "");
            body.parent = None;
            let shaft = lg::new(body.id, Kind::MountingPoint, "SHAFT", &at(10.0, 25.0, 40.0));
            let body = Body {
                elements: vec![body, shaft],
                corner: (0.0, 0.0),
                handle: None,
                source: ("switch".into(), 'A'),
            };
            Ok((Arc::new(body), (20.0, 50.0, 40.0)))
        };
        let structure = l3::structure(&doc, root);
        let g = generate(
            &doc,
            &structure,
            &sdoc,
            &HashMap::from([(space, ls)]),
            Sources {
                variant_param: "MacroVariant",
                parts: None,
                syntax: &Syntax::default(),
                macros: &mut macros,
            },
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
            .filter(|o| bb::is_support(o))
            .map(|o| p3::placement(o).translation.x + bb::SUPPORT_WIDTH / 2.0)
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

    /// A model of 3D classes with every parameter each class of the generator reads.
    struct Bench {
        doc: Document,
        root: ObjectId,
    }

    impl Bench {
        fn new() -> Bench {
            let mut doc = Document::new();
            doc.insert(cm::new_model());
            let references = ["Base".into(), l3::LIBRARY.into()];
            let (lib, cs) =
                cm::add_assembly(&doc, AssemblyKind::Library, "L", &references).unwrap();
            apply_raw(&mut doc, cs);
            for k in Class3d::ALL {
                let (id, c) = cc::add_class(&doc, lib, k.name(), &k.system_type(), &[]).unwrap();
                apply_raw(&mut doc, vec![c]);
                let below: Vec<String> = Class3d::ALL.map(|k| k.name().to_string()).to_vec();
                apply_raw(&mut doc, cc::set_levels(id, &below, true));
                for (n, ty) in [
                    ("S", "Socket"),
                    ("P", "Plug"),
                    ("Size", "DimensionMap"),
                    ("At", "Coordinate"),
                    ("Mate", "MateMap"),
                    ("Marker", "MateMarker"),
                    ("Macro", "Macro3D"),
                    ("Part", "PartNumber"),
                    ("Variant", "ArticleVariant"),
                    ("Holes", "DrillingPatternVariant"),
                    ("Tag", "DeviceTag"),
                    ("Id", "Id"),
                    ("Bar", "BusBarId"),
                    ("Spec", "SupplementaryMap"),
                    ("Width", "Real"),
                    (l3::POSITION, "Integer"),
                ] {
                    let (_, c) = cc::add_parameter(&doc, id, n, ty, "", "").unwrap();
                    apply_raw(&mut doc, vec![c]);
                }
            }
            let (p, cs) =
                cm::add_assembly(&doc, AssemblyKind::Project, "P", &["L".into()]).unwrap();
            apply_raw(&mut doc, cs);
            let root = cm::mechatronic_root_of(&doc, p).unwrap();
            Bench { doc, root }
        }

        fn put(
            &mut self,
            k: Class3d,
            parent: ObjectId,
            name: &str,
            values: &[(&str, Datum)],
        ) -> ObjectId {
            let of = format!("L.{}", k.name());
            let (id, cs) = cc::instantiate(&self.doc, parent, &of, name, None).unwrap();
            apply_raw(&mut self.doc, cs);
            for (k, v) in values {
                let c = cc::set_value(&self.doc, id, k, v).unwrap();
                apply_raw(&mut self.doc, vec![c]);
            }
            id
        }

        /// What the model gives in a new project whose layout space is that of `space`.
        fn generate(
            &self,
            space: ObjectId,
            parts: &Document,
            macros: &mut Macros<'_>,
        ) -> (Document, Generated) {
            let mut sdoc = Document::new();
            let sroot = Object::new("project");
            let id = sroot.id;
            sdoc.insert(sroot);
            let (ls, ch) = crate::layout_space::create(&sdoc, id, "LS", "").unwrap();
            apply_raw(&mut sdoc, vec![ch]);
            let mut store = |_: &Model| -> Result<String, String> { Ok("m".into()) };
            let g = generate(
                &self.doc,
                &l3::structure(&self.doc, self.root),
                &sdoc,
                &HashMap::from([(space, ls)]),
                Sources {
                    variant_param: "MacroVariant",
                    parts: Some(parts),
                    syntax: &Syntax::default(),
                    macros,
                },
                &mut store,
            );
            apply_raw(&mut sdoc, g.changes.clone());
            (sdoc, g)
        }
    }

    /// A parts database: each part's number, width, height and depth, and pattern "P4" of two
    /// holes, 0/0 and 40/0, which part "PLATE" has as its variant "V4".
    fn database(rows: &[(&str, f64, f64, f64)]) -> Document {
        let mut doc = Document::new();
        let root = parts::new_database("C");
        let root_id = root.id;
        doc.insert(root);
        let (p, c) = drilling::new_pattern(&doc, root_id);
        apply_raw(&mut doc, vec![c]);
        let mut named = vec![
            Change::set(p, drilling::NAME_KEY, Value::Text("P4".into())),
            Change::set(p, drilling::VARIANT_KEY, Value::Text("V4".into())),
        ];
        for x in [0.0, 40.0] {
            let (_, c) = drilling::ITEMS.add(
                &doc,
                p,
                &[
                    (drilling::DRILL_TYPE_KEY, Value::Int(0)),
                    (drilling::DIMENSION_KEYS[0], Value::Dec(5.0)),
                    (drilling::X_KEY, Value::Dec(x)),
                ],
            );
            named.push(c);
        }
        apply_raw(&mut doc, named);
        for (n, w, h, d) in rows {
            let (part, c) = parts::new_part(&doc, root_id, n, "").unwrap();
            apply_raw(&mut doc, vec![c]);
            apply_raw(
                &mut doc,
                vec![
                    Change::set(part, crate::part_data::WIDTH_KEY, Value::Dec(*w)),
                    Change::set(part, crate::part_data::HEIGHT_KEY, Value::Dec(*h)),
                    Change::set(part, d3::PART_DEPTH_KEY, Value::Dec(*d)),
                ],
            );
            if *n == "PLATE" {
                let name = Value::Text("P4".into());
                let (_, c) = drilling::REFS.add(&doc, part, &[(drilling::REF_NAME_KEY, name)]);
                apply_raw(&mut doc, vec![c]);
            }
        }
        doc
    }

    fn text(t: &str) -> Datum {
        Datum::Str(t.into())
    }

    fn xy(x: i32, y: i32) -> Datum {
        Datum::List(vec![Datum::Int(x), Datum::Int(y)])
    }

    fn no_macros(_: MacroFile<'_>, _: Option<char>) -> Result<Sized3d, String> {
        Err("none".into())
    }

    #[test]
    fn sizes_references_and_patterns_come_from_the_parts_database() {
        // ECM-053, ECM-056, ECM-057, ECM-059, ECM-060.
        let mut b = Bench::new();
        let space = b.put(Class3d::LayoutSpace, b.root, "LS", &[]);
        let cab = b.put(
            Class3d::Enclosure,
            space,
            "Cab",
            &[("Part", text("CAB")), ("Tag", text("=A+S1-U1"))],
        );
        let part = b.put(
            Class3d::EnclosurePart,
            cab,
            "Front",
            &[("Id", text("Door"))],
        );
        let outside = b.put(Class3d::Plane, part, "Out", &[("Id", text("Outside"))]);
        let inside = b.put(Class3d::Plane, part, "In", &[("Id", text("Inside"))]);
        let k1 = b.put(
            Class3d::Device,
            outside,
            "K1",
            &[
                ("Part", text("PLATE")),
                ("Holes", text("V4")),
                ("At", xy(100, 200)),
                ("Marker", text("K")),
                ("Tag", text("K1")),
            ],
        );
        // Its missing part is named, and it stands where it was put all the same.
        let k2 = b.put(
            Class3d::Device,
            inside,
            "K2",
            &[("Part", text("GONE")), ("At", xy(50, 60))],
        );
        // The pattern's holes from the middle of K1's right edge, 10 further on, turned.
        let cut = b.put(
            Class3d::Cutout,
            outside,
            "Cut",
            &[
                (
                    "Spec",
                    map(&[("type", Datum::Int(8)), ("pattern", text("P4"))]),
                ),
                (
                    "Mate",
                    map(&[
                        ("src", text("C")),
                        ("dest", text("K:M2")),
                        ("dx", Datum::Int(10)),
                        ("angle", Datum::Int(90)),
                    ]),
                ),
            ],
        );
        let db = database(&[("CAB", 800.0, 2000.0, 600.0), ("PLATE", 60.0, 80.0, 90.0)]);
        let (sdoc, g) = b.generate(space, &db, &mut no_macros);
        assert_eq!(g.messages.len(), 1, "{:?}", g.messages);
        assert!(g.messages[0].contains("K2") && g.messages[0].contains("GONE"));
        let object = |c: ObjectId| sdoc.get(g.placed[&c].id()).unwrap();
        // The cabinet has its part's size, its part and its whole tag.
        let u1 = object(cab);
        assert_eq!(pr::references(&sdoc, u1.id).len(), 1);
        assert_eq!(u1.text(Block::Device.key()), "U1");
        assert_eq!(u1.text(Block::LocationDesignation.key()), "S1");
        // K1 on the door's outside, facing the front, with the size of its part.
        let w = p3::world(&sdoc, object(k1));
        let front = w.apply_direction(v3(0.0, 0.0, 1.0));
        assert!((front.y + 1.0).abs() < 1e-9, "{front:?}");
        let across = w
            .inverse()
            .apply(find(g.placed[&k1].handles(), "M2").unwrap().translation);
        assert!((across.x - 60.0).abs() < 1e-9 && (across.y - 40.0).abs() < 1e-9);
        assert_eq!(object(k1).text(drilling::USED_PATTERN_KEY), "P4");
        let back = p3::world(&sdoc, object(k2)).apply_direction(v3(0.0, 0.0, 1.0));
        assert!((back.y - 1.0).abs() < 1e-9, "{back:?}");
        // The two holes, one above the other.
        let surface = object(cut).parent.unwrap();
        let mut at: Vec<(f64, f64)> = sdoc
            .children(surface)
            .chain(sdoc.children(object(outside).id))
            .filter_map(drilling::cutout_of)
            .map(|(c, _)| {
                (
                    (c.at.0 * 10.0).round() / 10.0,
                    (c.at.1 * 10.0).round() / 10.0,
                )
            })
            .collect();
        at.sort_by(|a, b| a.1.total_cmp(&b.1));
        at.dedup();
        assert_eq!(at, [(170.0, 240.0), (170.0, 280.0)]);
    }

    #[test]
    fn busbar_holders_can_be_components() {
        // ECM-062, ECM-065: no holders of its own; those registered with `+` line the others
        // up, and an offset moves one part only.
        let mut b = Bench::new();
        let space = b.put(Class3d::LayoutSpace, b.root, "LS", &[]);
        let size = map(&[
            ("height", Datum::Int(1000)),
            ("width", Datum::Int(800)),
            ("depth", Datum::Int(3)),
        ]);
        let panel = b.put(Class3d::MountingPanel, space, "MP", &[("Size", size)]);
        let plane = b.put(Class3d::Plane, panel, "Front", &[]);
        let bus = b.put(
            Class3d::BusBarSystem,
            plane,
            "BB",
            &[
                ("At", xy(100, 100)),
                (
                    "Size",
                    map(&[("length", Datum::Int(500)), ("angle", Datum::Int(90))]),
                ),
                (
                    "Spec",
                    map(&[("holders", Datum::Int(0)), ("bars", Datum::Int(4))]),
                ),
            ],
        );
        let mut on_bus = |n: &str, pos: i32, width: f64, more: &[(&str, Datum)]| {
            let mut v = vec![
                (l3::POSITION, Datum::Int(pos)),
                ("Width", Datum::Real(width)),
            ];
            v.extend_from_slice(more);
            b.put(Class3d::Device, bus, n, &v)
        };
        let holder = |x: i32| [("Bar", text("+L1")), ("At", xy(x, 0))];
        on_bus("H1", 1, 20.0, &holder(0));
        on_bus("H2", 2, 20.0, &holder(100));
        let a = on_bus("A1", 3, 45.0, &[]);
        let moved = on_bus("A2", 4, 20.0, &[("Mate", map(&[("dy", Datum::Int(7))]))]);
        let after = on_bus("A3", 5, 45.0, &[]);
        let (sdoc, g) = b.generate(space, &database(&[]), &mut no_macros);
        assert!(g.messages.is_empty(), "{:?}", g.messages);
        let Placed::Busbar {
            id, poles, holders, ..
        } = &g.placed[&bus]
        else {
            panic!("{:?}", g.placed[&bus]);
        };
        assert_eq!((poles.len(), holders.len()), (4, 0));
        assert!(!sdoc.children(*id).any(|o| bb::is_support(o)));
        let line = lg::world(&sdoc, sdoc.get(poles[0].1).unwrap());
        let up = line.apply_direction(v3(1.0, 0.0, 0.0));
        assert!((up.y - 1.0).abs() < 1e-9, "turned upright: {up:?}");
        let along = |c: ObjectId| {
            let w = p3::world(&sdoc, sdoc.get(g.placed[&c].id()).unwrap());
            let p = line.inverse().apply(w.apply(v3(0.0, 0.0, 0.0)));
            ((p.x * 10.0).round() / 10.0, (p.y * 10.0).round() / 10.0)
        };
        let (x, y) = along(a);
        assert_eq!(x, 20.0);
        assert_eq!(along(moved), (65.0, y + 7.0));
        // 85 to 130 would run into the second holder.
        assert_eq!(along(after), (120.0, y));
    }

    #[test]
    fn a_stored_cabinet_brings_its_panel_and_a_part_its_macro() {
        // ECM-056: a pre-populated enclosure from a 3D macro; ECM-057: its own panel is used.
        let mut b = Bench::new();
        let space = b.put(Class3d::LayoutSpace, b.root, "LS", &[]);
        let cab = b.put(
            Class3d::Enclosure,
            space,
            "Cab",
            &[("Macro", text("cab.sschlm"))],
        );
        let panel = b.put(Class3d::MountingPanel, cab, "MP", &[]);
        let plane = b.put(Class3d::Plane, panel, "Front", &[]);
        let k1 = b.put(Class3d::Device, plane, "K1", &[("At", xy(10, 20))]);
        let mut stored = Document::new();
        let sroot = Object::new("project");
        let sroot_id = sroot.id;
        stored.insert(sroot);
        let (ls, ch) = crate::layout_space::create(&stored, sroot_id, "LS", "").unwrap();
        apply_raw(&mut stored, vec![ch]);
        let mut store = |_: &Model| -> Result<String, String> { Ok("m".into()) };
        let (top, _, cs) = m3::enclosure(
            &stored,
            ls,
            &at(500.0, 0.0, 0.0),
            (600.0, 300.0, 800.0),
            EnclosureType::Component,
            &mut store,
        )
        .unwrap();
        apply_raw(&mut stored, cs);
        let elements = crate::macro3d::elements(&stored, &[top], &Rigid::IDENTITY).unwrap();
        let body = Arc::new(Body {
            elements,
            corner: (500.0, 0.0),
            handle: None,
            source: ("cab".into(), 'A'),
        });
        let mut macros =
            |_: MacroFile<'_>, _: Option<char>| Ok((body.clone(), (600.0, 300.0, 800.0)));
        let (sdoc, g) = b.generate(space, &database(&[]), &mut macros);
        assert!(g.messages.is_empty(), "{:?}", g.messages);
        // Its corner, not the macro's handle, at the origin.
        let w = p3::world(&sdoc, sdoc.get(g.placed[&cab].id()).unwrap()).apply(v3(0.0, 0.0, 0.0));
        assert!(w.x.abs() < 1e-9, "{w:?}");
        assert_eq!(
            sdoc.get(g.placed[&k1].id()).unwrap().parent,
            Some(g.placed[&panel].id())
        );
    }
}
