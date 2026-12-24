//! Leading part geometry, inserted items and handles (T10.21, ADR-0160; spec HLIB-052,
//! HLIB-053, HLIB-054): the logic objects of a part's 3D window (main handle with its list
//! of mounting points, handles, mounting points, leading paths with their control points,
//! clip points) and their default names; library items inserted into assemblies and devices,
//! drawn or non-graphical; and the mounting points a placed part offers in a 3D document.

use serde::{Deserialize, Serialize};

use seized_geom::design::Aux;
use seized_geom::primitives::Placement;
use seized_geom::view3d::{Vec3, v3};

use crate::command::Change;
use crate::harness_doc as hd;
use crate::harness_library::{self as hl, ItemType};
use crate::harness_pins as pn;
use crate::harness_window3d as w3;
use crate::object::{Document, Object, ObjectId};
use crate::parts;
use crate::value::Value;

/// An inserted library item (HLIB-053), as JSON on a window object.
pub const INSERT_KEY: &str = "harness_w3d.insert";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Insert {
    pub number: String,
    pub variant: String,
    /// Non-graphical accessories have no 3D representation: they show only in the tree.
    pub graphical: bool,
    /// An uncountable non-graphical accessory's length, mm (HPRT-029: wires and surface
    /// protections).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<f64>,
}

pub fn inserted(o: &Object) -> Option<Insert> {
    let t = o.text(INSERT_KEY);
    (!t.is_empty())
        .then(|| serde_json::from_str(t).ok())
        .flatten()
}

/// The insert commands (HLIB-053) and what each takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InsertKind {
    Connectable,
    Part,
    LeadingPart,
    NonGraphical,
}

impl InsertKind {
    pub const ALL: [InsertKind; 4] = [
        InsertKind::Connectable,
        InsertKind::Part,
        InsertKind::LeadingPart,
        InsertKind::NonGraphical,
    ];

    pub fn label(self) -> &'static str {
        match self {
            InsertKind::Connectable => "Place connectable object",
            InsertKind::Part => "Place part",
            InsertKind::LeadingPart => "Place leading part",
            InsertKind::NonGraphical => "Add non-graphical accessory",
        }
    }

    pub fn allows(self, t: ItemType) -> bool {
        use ItemType::*;
        match self {
            InsertKind::Connectable => matches!(t, Connector | ConnectableObject | Terminal),
            InsertKind::Part => matches!(t, Part | ConnectorHousing | Backshell),
            InsertKind::LeadingPart => matches!(t, LeadingPart | Clip | Grommet),
            // HPRT-029: connectable objects, wires, mechanical and leading parts, labels,
            // user-defined accessories and every protective covering or binding.
            InsertKind::NonGraphical => matches!(
                t,
                Connector
                    | ConnectableObject
                    | Terminal
                    | Wire
                    | Part
                    | Backshell
                    | ConnectorHousing
                    | LeadingPart
                    | Clip
                    | Grommet
                    | Label
                    | UserDefinedAccessory
                    | CableTie
                    | Loom
                    | WrapTape
                    | FlexibleTubing
                    | BraidedSleeve
                    | ShrinkTubing
                    | SurfaceProtection
            ),
        }
    }
}

/// The part a window object belongs to: its first ancestor that is no window object.
pub fn part_of(doc: &Document, id: ObjectId) -> Option<ObjectId> {
    let mut cur = doc.get(id)?;
    while cur.class == w3::CLASS {
        cur = doc.get(cur.parent?)?;
    }
    Some(cur.id)
}

/// Whether part `outer` holds `inner` among its inserted items, at any depth.
fn contains(doc: &Document, outer: ObjectId, inner: ObjectId, depth: usize) -> bool {
    if outer == inner {
        return true;
    }
    if depth == 0 {
        return false;
    }
    w3::objects(doc, outer)
        .into_iter()
        .filter_map(inserted)
        .filter_map(|i| parts::find(doc, &i.number, &i.variant))
        .any(|p| contains(doc, p.id, inner, depth - 1))
}

/// Inserting stops at this depth (and refuses cycles) so drawing always ends.
pub const MAX_DEPTH: usize = 8;

/// Inserts library item `item` into part `part`'s window (HLIB-053): only into assemblies
/// and devices, of the types the command takes; never the part into itself, directly or
/// through what it holds. Non-graphical items get no placement.
pub fn insert(
    doc: &Document,
    part: ObjectId,
    kind: InsertKind,
    item: ObjectId,
    at: &Placement,
) -> Result<(ObjectId, Vec<Change>), String> {
    let host = doc.get(part).ok_or("No such part")?;
    if !matches!(
        hl::item_type(host),
        Some(ItemType::Assembly | ItemType::Device)
    ) {
        return Err("Items are inserted into assemblies and devices".into());
    }
    let it = doc.get(item).ok_or("No such item")?;
    let t = hl::item_type(it).ok_or("The harness library does not support this item")?;
    if !kind.allows(t) {
        return Err(format!(
            "{} items are not placed with this command",
            t.label()
        ));
    }
    if contains(doc, item, part, MAX_DEPTH) {
        return Err("A part cannot contain itself".into());
    }
    let ins = Insert {
        number: parts::Part(it).number().to_string(),
        variant: parts::Part(it).variant().to_string(),
        graphical: kind != InsertKind::NonGraphical,
        length: None,
    };
    let mut o = Object::new(w3::CLASS);
    o.parent = Some(part);
    o.props.insert_raw(
        INSERT_KEY,
        0,
        Value::Text(serde_json::to_string(&ins).expect("an insert serializes")),
    );
    o.props
        .insert_raw(w3::NAME_KEY, 0, Value::Text(ins.number.clone()));
    let id = o.id;
    let mut out = vec![Change::Insert(o)];
    if ins.graphical {
        out.extend(w3::set_placement(id, at));
    }
    Ok((id, out))
}

/// The change giving non-graphical accessory `id` the length `mm` (HPRT-029): only items
/// counted by length (wires, surface protections) have one, and it is more than 0.
pub fn set_length(doc: &Document, id: ObjectId, mm: f64) -> Result<Change, String> {
    let o = doc.get(id).ok_or("No such item")?;
    let mut ins = inserted(o).ok_or("Not an inserted item")?;
    let t = parts::find(doc, &ins.number, &ins.variant)
        .and_then(hl::item_type)
        .ok_or("The inserted item is not in the library")?;
    if ins.graphical || !t.is_uncountable() {
        return Err("Only non-graphical wires and surface protections have a length".into());
    }
    if mm.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
        return Err("The length must be more than 0".into());
    }
    ins.length = Some(mm);
    Ok(Change::set(
        id,
        INSERT_KEY,
        Value::Text(serde_json::to_string(&ins).expect("an insert serializes")),
    ))
}

/// The items inserted into part `part` (HPRT-029: what reports count of an assembly or
/// device), with the window object holding each.
pub fn contents(doc: &Document, part: ObjectId) -> Vec<(ObjectId, Insert)> {
    w3::objects(doc, part)
        .into_iter()
        .filter_map(|o| inserted(o).map(|i| (o.id, i)))
        .collect()
}

/// The pins assembly or device `part` of `doc` has through the connectable objects in it
/// (HWS-011), as pins of the assembly itself: at their places in its 3D window, each with the
/// name of the object it is on. A connection pin that maps pins leaves only those. The
/// project's copy takes them, so a wire goes on them as on any pin, also where an assembly
/// holds one connector twice.
pub fn contained_pins(doc: &Document, part: &Object) -> Vec<Object> {
    let mapped: Vec<ObjectId> = doc
        .children(part.id)
        .filter(|o| o.class == pn::PIN_CLASS && pn::kind(o) == pn::PinKind::Connection)
        .flat_map(pn::mapped)
        .collect();
    let mut out = Vec::new();
    add_contained(doc, part, &Placement::default(), "", MAX_DEPTH, &mut out);
    if !mapped.is_empty() {
        out.retain(|(from, _)| mapped.contains(from));
    }
    out.into_iter().map(|(_, pin)| pin).collect()
}

fn add_contained(
    doc: &Document,
    part: &Object,
    frame: &Placement,
    within: &str,
    depth: usize,
    out: &mut Vec<(ObjectId, Object)>,
) {
    let assembly = matches!(
        hl::item_type(part),
        Some(ItemType::Assembly | ItemType::Device)
    );
    if !assembly || depth == 0 {
        return;
    }
    for o in w3::objects(doc, part.id) {
        let Some(item) = inserted(o)
            .filter(|i| i.graphical)
            .and_then(|i| parts::find(doc, &i.number, &i.variant))
        else {
            continue;
        };
        let Some(t) = hl::item_type(item) else {
            continue;
        };
        let (origin, _) = main_handle(doc, item.id);
        let at = frame.compose(&w3::world(doc, o)).compose(&Placement {
            t: -origin,
            ..Placement::default()
        });
        let name = match within {
            "" => o.text(w3::NAME_KEY).to_string(),
            w => format!("{w}/{}", o.text(w3::NAME_KEY)),
        };
        for p in pn::pins(doc, item.id) {
            // A grouped pin's members lie where it does.
            let shown = p
                .parent
                .and_then(|g| doc.get(g))
                .filter(|g| g.class == pn::PIN_CLASS)
                .unwrap_or(p);
            let c = at.apply(w3::pin_position(shown));
            let mut copy = Object::new(pn::PIN_CLASS);
            for (k, slot, v) in p.props.iter() {
                copy.props.insert_raw(k, slot, v.clone());
            }
            for (k, v) in [(pn::X_KEY, c.x), (pn::Y_KEY, c.y), (pn::Z_KEY, c.z)] {
                copy.props.insert_raw(k, 0, Value::Dec(v));
            }
            // Named as its own type names pins; an assembly shows the designation.
            if t != ItemType::Connector && t != ItemType::ConnectableObject {
                let full = pn::name_in_item(t, p, &Default::default());
                copy.props
                    .insert_raw(pn::DESIGNATION_KEY, 0, Value::Text(full));
                copy.props.remove(pn::CP_KEY, 0);
            }
            copy.props
                .insert_raw(pn::ITEM_KEY, 0, Value::Text(name.clone()));
            out.push((p.id, copy));
        }
        add_contained(doc, item, &at, &name, depth - 1, out);
    }
}

/// Whether auxiliary or logic object `a` may be added to part `part` (HLIB-052, HLIB-054):
/// one main handle per part; leading paths and clip points only on leading parts.
pub fn check_logic(doc: &Document, part: ObjectId, a: &Aux) -> Result<(), String> {
    let p = doc.get(part).ok_or("No such part")?;
    match a {
        Aux::MainHandle { .. }
            if w3::objects(doc, part)
                .iter()
                .any(|o| matches!(w3::aux(o), Some(Aux::MainHandle { .. }))) =>
        {
            Err("A part has one main handle".into())
        }
        Aux::LeadingPath { .. } | Aux::ClipPoint { .. }
            if !matches!(
                hl::item_type(p),
                Some(ItemType::LeadingPart | ItemType::Clip | ItemType::Grommet)
            ) =>
        {
            Err("Leading paths and clip points belong to leading parts".into())
        }
        _ => Ok(()),
    }
}

/// The prefixes new handles and mounting points are named with (HLIB-054).
pub const HANDLE_PREFIX_SETTING: &str = "user.harness.handles.prefix";
pub const MOUNTING_PREFIX_SETTING: &str = "user.harness.handles.mounting_prefix";
/// The colour and the size (mm) new handles and mounting points are drawn in (HLIB-054).
pub const HANDLE_COLOR_SETTING: &str = "user.harness.handles.color";
pub const HANDLE_SIZE_SETTING: &str = "user.harness.handles.size";

/// How new handles and mounting points look (HLIB-054: the defaults of the 3D settings).
/// Objects that exist, imported ones included, keep their own.
#[derive(Debug, Clone, PartialEq)]
pub struct HandleStyle {
    pub handle_prefix: String,
    pub mounting_prefix: String,
    pub color: String,
    pub size: f64,
}

impl Default for HandleStyle {
    fn default() -> Self {
        HandleStyle {
            handle_prefix: "H".into(),
            mounting_prefix: "MP".into(),
            color: "#4d8ce6".into(),
            size: 2.0,
        }
    }
}

impl HandleStyle {
    pub fn of(s: &crate::settings::Settings) -> HandleStyle {
        let default = HandleStyle::default();
        let prefix = |k: &str, default: String| {
            let t = s.text(k).trim().to_string();
            if t.is_empty() { default } else { t }
        };
        HandleStyle {
            handle_prefix: prefix(HANDLE_PREFIX_SETTING, default.handle_prefix),
            mounting_prefix: prefix(MOUNTING_PREFIX_SETTING, default.mounting_prefix),
            color: s.text(HANDLE_COLOR_SETTING),
            size: s.dec(HANDLE_SIZE_SETTING),
        }
    }

    /// The changes giving new object `id` of kind `a` this look; none for other kinds.
    pub fn changes(&self, id: ObjectId, a: &Aux) -> Vec<Change> {
        if !is_marker(a) {
            return Vec::new();
        }
        vec![
            Change::set(id, w3::COLOR_KEY, Value::Text(self.color.clone())),
            Change::set(id, w3::MARKER_SIZE_KEY, Value::Dec(self.size)),
        ]
    }
}

/// Whether `a` is a point drawn as a marker with a size and colour of its own.
pub fn is_marker(a: &Aux) -> bool {
    matches!(a, Aux::MainHandle { .. } | Aux::Handle | Aux::MountingPoint)
}

/// The handles of the naming convention the width of a terminal is read between (HLIB-054):
/// in a generated strip the next terminal's M2 lies on this one's M4, or on W.
const WIDTH_HANDLES: (&str, &str) = ("M2", "M4");
/// Its name unless the user has another ([`crate::harness_prefs::WIDTH_HANDLE_SETTING`]).
pub const WIDTH_HANDLE: &str = "W";

/// The width handle of part `part`, by the user's name for it, or by the usual one: parts
/// come from others.
fn find_width_handle(doc: &Document, part: ObjectId) -> Option<(ObjectId, Vec3)> {
    handle_at(doc, part, &crate::harness_prefs::naming().width_handle)
        .or_else(|| handle_at(doc, part, WIDTH_HANDLE))
}

fn handle_at(doc: &Document, part: ObjectId, name: &str) -> Option<(ObjectId, Vec3)> {
    w3::objects(doc, part)
        .into_iter()
        .filter(|o| matches!(w3::aux(o), Some(Aux::Handle)))
        .find(|o| o.text(w3::NAME_KEY).eq_ignore_ascii_case(name))
        .map(|o| (o.id, w3::world(doc, o).t))
}

/// The width part `part` takes in a generated terminal strip (HLIB-054): from M2 to W, or
/// to M4 without a width handle.
pub fn strip_width(doc: &Document, part: ObjectId) -> Option<f64> {
    let (_, from) = handle_at(doc, part, WIDTH_HANDLES.0)?;
    let (_, to) = find_width_handle(doc, part).or_else(|| handle_at(doc, part, WIDTH_HANDLES.1))?;
    Some((to - from).length()).filter(|w| *w > 1e-9)
}

/// The width handle W of part `part` (HLIB-054), generated when the width of its mounting
/// data is smaller than the distance between M2 and M4: on the line from M2 to M4, that
/// width away from M2. A W that exists moves there; nothing is made otherwise.
pub fn width_handle(doc: &Document, part: ObjectId) -> Vec<Change> {
    let (Some((_, m2)), Some((_, m4)), Some(o)) = (
        handle_at(doc, part, WIDTH_HANDLES.0),
        handle_at(doc, part, WIDTH_HANDLES.1),
        doc.get(part),
    ) else {
        return Vec::new();
    };
    let width = o
        .get(crate::part_data::WIDTH_KEY)
        .and_then(|v| v.as_quantity().map(|q| q.base).or_else(|| v.as_dec()))
        .unwrap_or(0.0);
    let Some(at) = (width > 0.0 && width < (m4 - m2).length() - 1e-6)
        .then(|| seized_geom::design::at_distance(m2, m4, width))
        .flatten()
    else {
        return Vec::new();
    };
    match find_width_handle(doc, part) {
        Some((_, p)) if (p - at).length() < 1e-6 => Vec::new(),
        Some((id, p)) => doc.get(id).map_or_else(Vec::new, |o| {
            let motion = Placement {
                t: at - p,
                ..Placement::default()
            };
            w3::transform(doc, o, &motion)
        }),
        None => {
            let at = Placement {
                t: at,
                ..Placement::default()
            };
            let name = crate::harness_prefs::naming().width_handle;
            w3::add_aux(doc, part, &Aux::Handle, &at, &name)
                .map(|(_, cs)| cs)
                .unwrap_or_default()
        }
    }
}

/// The bundle diameters placed part `o` allows (HLIB-052): the smallest and the largest of
/// its part's clip points and leading paths, 0 for no limit.
pub fn bundle_limits(project: &Document, o: &Object) -> Vec<(f64, f64)> {
    let Some(p) = part_copy(project, o) else {
        return Vec::new();
    };
    w3::objects(project, p.id)
        .into_iter()
        .filter_map(|o| match w3::aux(o)? {
            Aux::ClipPoint {
                max_bundle,
                min_bundle,
                ..
            }
            | Aux::LeadingPath {
                max_bundle,
                min_bundle,
                ..
            } => Some((min_bundle, max_bundle)),
            _ => None,
        })
        .collect()
}

/// The default name of a new object `a` (HLIB-054's naming convention): main handle G1,
/// handles and mounting points with the prefixes of `style`, leading paths LP1 …, clip
/// points CP1 ….
pub fn default_name(
    doc: &Document,
    part: ObjectId,
    a: &Aux,
    style: &HandleStyle,
) -> Option<String> {
    let prefix = match a {
        Aux::MainHandle { .. } => "G",
        Aux::Handle => style.handle_prefix.as_str(),
        Aux::MountingPoint => style.mounting_prefix.as_str(),
        Aux::LeadingPath { .. } => "LP",
        Aux::ClipPoint { .. } => "CP",
        _ => return None,
    };
    let taken: Vec<String> = w3::objects(doc, part)
        .iter()
        .map(|o| o.text(w3::NAME_KEY).to_lowercase())
        .collect();
    (1..)
        .map(|n| format!("{prefix}{n}"))
        .find(|c| !taken.contains(&c.to_lowercase()))
}

/// The part's named logic points of one kind, in window coordinates: its handles or its
/// mounting points (HLIB-054).
pub fn named_points(doc: &Document, part: ObjectId, mounting: bool) -> Vec<(String, Vec3)> {
    points_where(doc, part, &|a| match a {
        Aux::MountingPoint => mounting,
        Aux::Handle | Aux::MainHandle { .. } => !mounting,
        _ => false,
    })
}

/// The part's logic points `pick` takes, named, in window coordinates.
fn points_where(
    doc: &Document,
    part: ObjectId,
    pick: &dyn Fn(&Aux) -> bool,
) -> Vec<(String, Vec3)> {
    w3::objects(doc, part)
        .into_iter()
        .filter(|o| w3::aux(o).is_some_and(|a| pick(&a)))
        .map(|o| (o.text(w3::NAME_KEY).to_string(), w3::world(doc, o).t))
        .collect()
}

/// Where the 3D window of placement `o`'s part lies in the document: turned as the
/// placement is, with the main handle at the placement.
pub fn window_frame(project: &Document, o: &Object) -> Placement {
    let origin = part_copy(project, o).map_or(Vec3::default(), |p| main_handle(project, p.id).0);
    hd::frame(o).compose(&Placement {
        t: -origin,
        ..Placement::default()
    })
}

/// Placement `o`'s logic points `pick` takes, in document coordinates.
fn placed_points(
    project: &Document,
    o: &Object,
    pick: &dyn Fn(&Aux) -> bool,
) -> Vec<(String, [f64; 3])> {
    let Some(p) = part_copy(project, o) else {
        return Vec::new();
    };
    let at = window_frame(project, o);
    points_where(project, p.id, pick)
        .into_iter()
        .map(|(name, q)| {
            let w = at.apply(q);
            (name, [w.x, w.y, w.z])
        })
        .collect()
}

/// What placement `o` can be aligned by (HPRJ-070), in document coordinates: its handles,
/// mounting points and coordinate systems.
pub fn placed_frames(project: &Document, o: &Object) -> Vec<Placement> {
    let Some(p) = part_copy(project, o) else {
        return Vec::new();
    };
    let at = window_frame(project, o);
    w3::objects(project, p.id)
        .into_iter()
        .filter(|x| {
            w3::aux(x).is_some_and(|a| is_marker(&a) || matches!(a, Aux::CoordinateSystem { .. }))
        })
        .map(|x| at.compose(&w3::world(project, x)))
        .collect()
}

/// Placed leading part `o`'s clip points in document coordinates (HWS-010).
pub fn placed_clip_points(project: &Document, o: &Object) -> Vec<(String, [f64; 3])> {
    placed_points(project, o, &|a| matches!(a, Aux::ClipPoint { .. }))
}

/// The part's main handle: where it is (the placement origin; the window origin without
/// one) and its list of mounting points it attaches to.
pub fn main_handle(doc: &Document, part: ObjectId) -> (Vec3, Vec<String>) {
    w3::objects(doc, part)
        .into_iter()
        .find_map(|o| match w3::aux(o) {
            Some(Aux::MainHandle { mounting }) => Some((w3::world(doc, o).t, mounting)),
            _ => None,
        })
        .unwrap_or((v3(0.0, 0.0, 0.0), Vec::new()))
}

/// The points a part being placed is held by (HPRJ-062, G), named, from its main handle: the
/// main handle, its handles, its mounting points, its coordinate systems, its origin.
pub fn bases(doc: &Document, part: ObjectId) -> Vec<(String, Vec3)> {
    let home = main_handle(doc, part).0;
    let others = [
        points_where(doc, part, &|a| matches!(a, Aux::Handle)),
        named_points(doc, part, true),
        points_where(doc, part, &|a| matches!(a, Aux::CoordinateSystem { .. })),
        vec![(String::new(), v3(0.0, 0.0, 0.0))],
    ];
    let mut out = vec![(String::new(), v3(0.0, 0.0, 0.0))];
    for (name, p) in others.into_iter().flatten() {
        let by = p - home;
        if out.iter().all(|(_, q)| (*q - by).length() > 1e-9) {
            out.push((name, by));
        }
    }
    out
}

/// The project's copy of placement `o`'s part (ADR-0155: copied with its window).
fn part_copy<'a>(project: &'a Document, o: &Object) -> Option<&'a Object> {
    crate::part_reference::stored(project, o.text(hd::PART_KEY), o.text(hd::VARIANT_KEY))
}

/// Placement `o`'s mounting points in document coordinates (HPRJ-062, HLIB-054): those of
/// its part's 3D window, relative to the main handle the part was placed by, then those
/// typed on the placement, named MP1 … after the window's.
pub fn placed_mounting_points(project: &Document, o: &Object) -> Vec<(String, [f64; 3])> {
    let mut out = placed_points(project, o, &|a| matches!(a, Aux::MountingPoint));
    let base = out.len();
    let typed = crate::harness_navigator::typed_mounting_points(o);
    for (k, m) in typed.into_iter().enumerate() {
        out.push((format!("MP{}", base + k + 1), m));
    }
    out
}

/// The mounting points a part being placed may go onto (HLIB-054): those named in its
/// main handle's list (ignoring case), all when the list is empty; in single slot
/// placement, only free ones. `occupied` holds the indices already holding a part.
pub fn allowed_points(
    points: &[(String, [f64; 3])],
    list: &[String],
    occupied: &[usize],
    single_slot: bool,
) -> Vec<usize> {
    let names: Vec<String> = list.iter().map(|n| n.to_lowercase()).collect();
    (0..points.len())
        .filter(|k| names.is_empty() || names.contains(&points[*k].0.to_lowercase()))
        .filter(|k| !single_slot || !occupied.contains(k))
        .collect()
}

/// The arrows while placing (HLIB-054, HPRJ-005): the allowed mounting point after `current`,
/// or before it (`back`), wrapping.
pub fn cycle(allowed: &[usize], current: Option<usize>, back: bool) -> Option<usize> {
    let n = allowed.len().max(1);
    let next = match current.and_then(|c| allowed.iter().position(|k| *k == c)) {
        Some(i) if back => (i + n - 1) % n,
        Some(i) => (i + 1) % n,
        None if back => n - 1,
        None => 0,
    };
    allowed.get(next).copied()
}

/// The indices of `target`'s mounting points already holding a part (HPRJ-062's
/// constraints).
pub fn occupied(doc: &Document, document: ObjectId, target: ObjectId) -> Vec<usize> {
    use crate::harness_manipulate as hm;
    use crate::harness_navigator as hn;
    hm::constraints(doc, document)
        .into_iter()
        .filter(|c| hm::ends(c).is_some_and(|(master, _)| master == target))
        .filter_map(|o| o.get(hn::POINT_KEY).and_then(Value::as_int))
        .map(|k| k as usize)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::harness_part as hp;
    use seized_geom::design;
    use seized_geom::view3d::v3;

    fn library() -> (Session, ObjectId) {
        crate::harness_part::test_library::library_named(&[
            ("Connectors", ItemType::Connector),
            ("Devices", ItemType::Device),
            ("Leading", ItemType::LeadingPart),
            ("Labels", ItemType::Part),
        ])
    }

    fn item(s: &mut Session, root: ObjectId, t: ItemType, number: &str, cat: &str) -> ObjectId {
        let data = hp::NewItem {
            number: number.into(),
            category: cat.into(),
            ..hp::NewItem::default()
        };
        let (id, c) = hp::new_item(&s.doc, root, t, &data).unwrap();
        s.commit("item", vec![c]).unwrap();
        id
    }

    fn add(s: &mut Session, part: ObjectId, a: Aux, at: Vec3) -> Result<ObjectId, String> {
        let name = default_name(&s.doc, part, &a, &HandleStyle::default()).unwrap_or_default();
        let p = Placement {
            t: at,
            ..Placement::default()
        };
        let (id, cs) = w3::add_aux(&s.doc, part, &a, &p, &name)?;
        s.commit("add", cs).unwrap();
        Ok(id)
    }

    #[test]
    fn leading_paths_inserted_items_and_mounting_points() {
        let (mut s, root) = library();
        let lead = item(&mut s, root, ItemType::LeadingPart, "L-1", "Leading");
        let dev = item(&mut s, root, ItemType::Device, "D-1", "Devices");
        let label = item(&mut s, root, ItemType::Part, "LBL", "Labels");
        let con = item(&mut s, root, ItemType::Connector, "C-1", "Connectors");
        // T10.21 AC: a leading path with a bend tighter than its minimum radius is
        // highlighted.
        let template = Aux::LeadingPath {
            points: Vec::new(),
            diameter: 4.0,
            min_radius: 50.0,
            max_bundle: 10.0,
            min_bundle: 2.0,
        };
        let (path, at) = design::leading_path(
            &template,
            &[v3(0.0, 0.0, 0.0), v3(10.0, 0.0, 0.0), v3(10.0, 10.0, 0.0)],
        )
        .unwrap();
        let p = add(&mut s, lead, path.clone(), at.t).unwrap();
        assert_eq!(s.doc.get(p).unwrap().text(w3::NAME_KEY), "LP1");
        assert!(
            w3::meshes(&s.doc, lead, [1.0; 4])
                .iter()
                .any(|(_, m)| m.color == w3::TIGHT_COLOR)
        );
        // Leading paths belong to leading parts only.
        assert!(add(&mut s, con, path, v3(0.0, 0.0, 0.0)).is_err());
        // One main handle per part, named G1.
        let g = add(
            &mut s,
            con,
            Aux::MainHandle {
                mounting: vec!["mp2".into()],
            },
            v3(0.0, 0.0, 5.0),
        )
        .unwrap();
        assert_eq!(s.doc.get(g).unwrap().text(w3::NAME_KEY), "G1");
        assert!(
            add(
                &mut s,
                con,
                Aux::MainHandle {
                    mounting: Vec::new()
                },
                v3(0.0, 0.0, 0.0)
            )
            .is_err()
        );
        // T10.21 AC: a non-graphical label added to a device appears only in the tree.
        let (ins, cs) = insert(
            &s.doc,
            dev,
            InsertKind::NonGraphical,
            label,
            &Placement::default(),
        )
        .unwrap();
        s.commit("insert", cs).unwrap();
        assert!(w3::objects(&s.doc, dev).iter().any(|o| o.id == ins));
        assert!(w3::meshes(&s.doc, dev, [1.0; 4]).is_empty());
        // A connector drawn by its window inside the device; the wrong command, a
        // non-assembly host and the device inside itself are refused.
        let (x, cs) = insert(
            &s.doc,
            dev,
            InsertKind::Connectable,
            con,
            &Placement {
                t: v3(100.0, 0.0, 0.0),
                ..Placement::default()
            },
        )
        .unwrap();
        s.commit("insert", cs).unwrap();
        let drawn: Vec<_> = w3::meshes(&s.doc, dev, [1.0; 4])
            .into_iter()
            .filter(|(id, _)| *id == x)
            .collect();
        assert!(!drawn.is_empty());
        // The main handle (at z = 5) lands on the insert's placement.
        let (lo, hi) = drawn[0].1.bounds().unwrap();
        assert!(((lo.z + hi.z) / 2.0).abs() < 1e-9 && (lo.x + hi.x) / 2.0 > 99.0);
        assert!(insert(&s.doc, dev, InsertKind::Part, con, &Placement::default()).is_err());
        assert!(insert(&s.doc, con, InsertKind::Part, label, &Placement::default()).is_err());
        assert!(
            insert(
                &s.doc,
                dev,
                InsertKind::NonGraphical,
                dev,
                &Placement::default()
            )
            .is_err()
        );
        // HLIB-054: the connector's handles align with those of the device's other parts.
        add(&mut s, con, Aux::Handle, v3(3.0, 0.0, 5.0)).unwrap();
        let keys = w3::key_points(&s.doc, dev);
        for p in [v3(100.0, 0.0, 0.0), v3(103.0, 0.0, 0.0)] {
            assert!(keys.iter().any(|k| (*k - p).length() < 1e-9), "{keys:?}");
        }
        // T10.21 AC: with MP1 and MP2, G cycles them; the main handle's list narrows it.
        for x in [10.0, 20.0] {
            add(&mut s, dev, Aux::MountingPoint, v3(x, 0.0, 0.0)).unwrap();
        }
        let names: Vec<String> = named_points(&s.doc, dev, true)
            .into_iter()
            .map(|n| n.0)
            .collect();
        assert_eq!(names, ["MP1", "MP2"]);
        let points: Vec<(String, [f64; 3])> = named_points(&s.doc, dev, true)
            .into_iter()
            .map(|(n, p)| (n, [p.x, p.y, p.z]))
            .collect();
        let all = allowed_points(&points, &[], &[], false);
        assert_eq!(cycle(&all, None, false), Some(0));
        assert_eq!(cycle(&all, Some(0), false), Some(1));
        assert_eq!(cycle(&all, Some(1), false), Some(0));
        assert_eq!(cycle(&all, Some(0), true), Some(1));
        let (_, list) = main_handle(&s.doc, con);
        assert_eq!(allowed_points(&points, &list, &[], false), vec![1]);
        assert!(allowed_points(&points, &[], &[0, 1], true).is_empty());
    }

    #[test]
    fn assemblies_hold_referenced_items_and_non_graphical_accessories_with_lengths() {
        use crate::harness_part::test_library;
        let (mut s, root) = test_library::library(&[
            ItemType::Assembly,
            ItemType::Connector,
            ItemType::Wire,
            ItemType::Device,
            ItemType::Loom,
        ]);
        let asm = test_library::item(&mut s, root, ItemType::Assembly, "A-1");
        let con = test_library::item(&mut s, root, ItemType::Connector, "C-1");
        let wire = test_library::item(&mut s, root, ItemType::Wire, "W-1");
        let loom = test_library::item(&mut s, root, ItemType::Loom, "L-1");
        let dev = test_library::item(&mut s, root, ItemType::Device, "D-1");
        let body = |r: f64| seized_geom::primitives::Primitive::Cuboid {
            dx: r,
            dy: r,
            dz: r,
        };
        let (_, cs) = w3::add_primitive(con, &body(2.0), &Placement::default(), "Body").unwrap();
        s.commit("body", cs).unwrap();
        let (_, cs) = insert(
            &s.doc,
            asm,
            InsertKind::Connectable,
            con,
            &Placement::default(),
        )
        .unwrap();
        s.commit("insert", cs).unwrap();
        // HPRT-029: wires and surface protections are non-graphical accessories with a
        // length; a device is no accessory of an assembly.
        assert!(
            insert(
                &s.doc,
                asm,
                InsertKind::NonGraphical,
                dev,
                &Placement::default()
            )
            .is_err()
        );
        let mut ids = Vec::new();
        for item in [wire, loom, con] {
            let (id, cs) = insert(
                &s.doc,
                asm,
                InsertKind::NonGraphical,
                item,
                &Placement::default(),
            )
            .unwrap();
            s.commit("accessory", cs).unwrap();
            ids.push(id);
        }
        let c = set_length(&s.doc, ids[0], 1500.0).unwrap();
        s.commit("length", vec![c]).unwrap();
        assert!(set_length(&s.doc, ids[1], 0.0).is_err());
        // A connector is counted by piece.
        assert!(set_length(&s.doc, ids[2], 10.0).is_err());
        let held: Vec<Option<f64>> = contents(&s.doc, asm)
            .into_iter()
            .filter(|(_, i)| !i.graphical)
            .map(|(_, i)| i.length)
            .collect();
        assert_eq!(held, [Some(1500.0), None, None]);
        // T10.25 AC: editing the connector leaves the open assembly unchanged until it is
        // opened again.
        let size = |doc: &Document, kept: &w3::Contents| -> f64 {
            let (lo, hi) = w3::meshes_held(doc, asm, [1.0; 4], kept)
                .into_iter()
                .map(|(_, m)| m.bounds().unwrap())
                .reduce(|(a, b), (c, d)| {
                    (
                        v3(a.x.min(c.x), a.y.min(c.y), a.z.min(c.z)),
                        v3(b.x.max(d.x), b.y.max(d.y), b.z.max(d.z)),
                    )
                })
                .unwrap();
            hi.x - lo.x
        };
        let opened = w3::contents(&s.doc, asm, [1.0; 4]);
        let before = size(&s.doc, &opened);
        let (_, cs) = w3::add_primitive(
            con,
            &body(2.0),
            &Placement {
                t: v3(50.0, 0.0, 0.0),
                ..Placement::default()
            },
            "Latch",
        )
        .unwrap();
        s.commit("edit connector", cs).unwrap();
        assert_eq!(size(&s.doc, &opened), before);
        let reopened = w3::contents(&s.doc, asm, [1.0; 4]);
        assert!(size(&s.doc, &reopened) > before + 40.0);
    }

    #[test]
    fn a_narrow_terminal_gets_a_width_handle_and_strips_use_it() {
        let (mut s, root) = library();
        let con = item(&mut s, root, ItemType::Connector, "T-1", "Connectors");
        for (name, x) in [("M2", 0.0), ("M4", 8.0)] {
            let at = Placement {
                t: v3(x, 0.0, 0.0),
                ..Placement::default()
            };
            let (_, cs) = w3::add_aux(&s.doc, con, &Aux::Handle, &at, name).unwrap();
            s.commit("handle", cs).unwrap();
        }
        // HLIB-054: no width, or one that fills M2 to M4, needs no handle.
        assert!(width_handle(&s.doc, con).is_empty());
        assert_eq!(strip_width(&s.doc, con), Some(8.0));
        let width = |s: &mut Session, w: f64| {
            let c = Change::set(con, crate::part_data::WIDTH_KEY, Value::Dec(w));
            s.commit("width", vec![c]).unwrap();
            let cs = width_handle(&s.doc, con);
            if !cs.is_empty() {
                s.commit("W", cs).unwrap();
            }
        };
        width(&mut s, 6.2);
        assert!((strip_width(&s.doc, con).unwrap() - 6.2).abs() < 1e-9);
        // It follows the width, and there is one of it.
        width(&mut s, 5.0);
        assert!((strip_width(&s.doc, con).unwrap() - 5.0).abs() < 1e-9);
        assert!(width_handle(&s.doc, con).is_empty());
        assert_eq!(named_points(&s.doc, con, false).len(), 3);
    }

    #[test]
    fn handles_take_the_prefix_colour_and_size_of_the_settings() {
        let (s, _) = library();
        let style = HandleStyle {
            handle_prefix: "V".into(),
            size: 3.0,
            ..HandleStyle::default()
        };
        let part = ObjectId::new();
        let name = |a: &Aux| default_name(&s.doc, part, a, &style);
        assert_eq!(name(&Aux::Handle).as_deref(), Some("V1"));
        assert_eq!(name(&Aux::MountingPoint).as_deref(), Some("MP1"));
        assert_eq!(style.changes(part, &Aux::Handle).len(), 2);
        assert!(
            style
                .changes(part, &Aux::CoordinateSystem { size: 1.0 })
                .is_empty()
        );
    }
}
