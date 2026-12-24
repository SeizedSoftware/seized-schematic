//! Enclosures, mounting panels, rails and ducts in layout spaces (T8.5; spec P3D-013…016):
//! cuboid-based items built from their dimensions with their device logic, the S and MP
//! grouping signs, length-variable items placed by two points or by adopting a length, and
//! multiple placement.
//!
//! Models are handed to a `store` callback that returns their hash (ADR-0120), so this module
//! builds the geometry while the application decides where it is kept.

use crate::command::Change;
use crate::logic3d::{self as lg, Kind};
use crate::object::{Document, Object, ObjectId};
use crate::outline::Outline;
use crate::placement3d::{self as p3};
use crate::profile3d::Profile;
use crate::value::Value;
use seized_geom::model3d::{Model, Quat, Rigid};
use seized_geom::view3d::{Vec3, v3};

/// The grouping sign of an enclosure (S<n>) or mounting panel (MP<n>) (ADR-0119).
pub const GROUPING_KEY: &str = "grouping_sign";
/// A length-variable item's length (mm) and kind.
pub const LENGTH_KEY: &str = "length3d";
pub const LENGTH_KIND_KEY: &str = "length3d_kind";
/// Its profile across the length and its height off the surface (mm).
pub const PROFILE_WIDTH_KEY: &str = "length3d_profile_width";
pub const PROFILE_HEIGHT_KEY: &str = "length3d_profile_height";
/// The extrusion outline it is drawn from (MD-054, ADR-0250), as the outline file's text; a
/// copy, so that the project stays whole without the macros folder.
pub const OUTLINE_KEY: &str = "length3d_outline";

/// An item's transparency in percent (DEV-058): 100 is invisible.
pub const TRANSPARENCY_KEY: &str = "format3d_transparency";
/// A mounting panel's width, height and depth (mm) (DEV-058).
pub const PANEL_SIZE_KEYS: [&str; 3] = ["panel3d_width", "panel3d_height", "panel3d_depth"];

/// The transparency of item `o` in percent (DEV-058).
pub fn transparency(o: &Object) -> u8 {
    match o.get(TRANSPARENCY_KEY) {
        Some(Value::Int(t)) => (*t).clamp(0, 100) as u8,
        _ => 0,
    }
}

/// Whether item `o` is drawn: not at 100 % transparency (DEV-058).
pub fn visible(o: &Object) -> bool {
    transparency(o) < 100
}

/// The size of mounting panel `o`, when it is one.
pub fn panel_size(o: &Object) -> Option<(f64, f64, f64)> {
    let [w, h, d] = PANEL_SIZE_KEYS.map(|k| match o.get(k) {
        Some(Value::Dec(x)) => Some(*x),
        _ => None,
    });
    Some((w?, h?, d?))
}

/// Whether the size of mounting panel `id` may be edited (DEV-058): only a free panel's; a
/// panel with a catalogue part takes its size from the part.
pub fn panel_size_editable(doc: &Document, id: ObjectId) -> bool {
    doc.get(id).and_then(panel_size).is_some()
        && crate::part_reference::references(doc, id).is_empty()
}

/// Resizes free mounting panel `id` (DEV-058): a new model, its placement area and front
/// surface sized with it. The size properties are read-only to editing, so the caller
/// commits these as a system change.
pub fn resize_panel(
    doc: &Document,
    id: ObjectId,
    (w, h, d): (f64, f64, f64),
    store: &mut Store<'_>,
) -> Result<Vec<Change>, String> {
    if !panel_size_editable(doc, id) {
        return Err("The size of a mounting panel with a part comes from the part".into());
    }
    redraw_panel(doc, id, (w, h, d), store)
}

/// Mounting panel `id` drawn anew `w` × `h` × `d`, from its bottom left corner.
fn redraw_panel(
    doc: &Document,
    id: ObjectId,
    (w, h, d): (f64, f64, f64),
    store: &mut Store<'_>,
) -> Result<Vec<Change>, String> {
    if w <= 0.0 || h <= 0.0 || d <= 0.0 {
        return Err("A mounting panel needs a width, height and depth".into());
    }
    let was = doc
        .get(id)
        .and_then(panel_size)
        .ok_or("Select a mounting panel")?;
    let hash = store(&Model::cuboid(v3(0.0, 0.0, 0.0), v3(w, h, d)))?;
    let mut changes = vec![Change::set(id, p3::MODEL_KEY, Value::Text(hash))];
    for (k, v) in PANEL_SIZE_KEYS.iter().zip([w, h, d]) {
        changes.push(Change::set(id, k, Value::Dec(v)));
    }
    let logic = (
        panel_logic(id, was.0, was.1, was.2),
        panel_logic(id, w, h, d),
    );
    changes.extend(redraw_logic(doc, id, logic));
    let by = v3(0.0, 0.0, d - was.2);
    let shifted = shift_mounted(doc, id, was.2, by, &changes);
    changes.extend(shifted);
    Ok(changes)
}

/// Item `id`'s own logic, which was `old`, made `new`. Each element stays the object it is:
/// locked areas, cut-outs and grids hang below the surfaces.
fn redraw_logic(
    doc: &Document,
    id: ObjectId,
    (old, new): (Vec<Object>, Vec<Object>),
) -> Vec<Change> {
    let same = |a: &Object, b: &Object| {
        let (p, q) = (p3::placement(a), p3::placement(b));
        lg::kind(a) == lg::kind(b) && (p.translation - q.translation).length() < 1e-6
    };
    let own = lg::of_item(doc, id);
    let mut out = Vec::new();
    for (was, now) in old.iter().zip(new) {
        let Some(o) = own.iter().find(|o| same(o, was)) else {
            out.push(Change::Insert(now));
            continue;
        };
        for (key, slot, v) in now.props.iter() {
            // The user may have given it a name of its own.
            if key != lg::NAME_KEY {
                out.push(Change::SetProp {
                    id: o.id,
                    key: key.into(),
                    slot,
                    value: Some(v.clone()),
                });
            }
        }
    }
    out
}

/// What is mounted on item `id` in the plane `height` above its back moved by `by`, in the
/// item's coordinates, with the mounting aids there; without what `redrawn` changes already.
fn shift_mounted(
    doc: &Document,
    id: ObjectId,
    height: f64,
    by: Vec3,
    redrawn: &[Change],
) -> Vec<Change> {
    if by.length() < 1e-9 {
        return Vec::new();
    }
    let redrawn = |id: ObjectId| {
        let changed = |c: &Change| matches!(c, Change::SetProp { id: x, .. } if *x == id);
        redrawn.iter().any(changed)
    };
    doc.children(id)
        .filter(|c| p3::is_item(c) || lg::kind(c).is_some())
        .filter(|c| (p3::placement(c).translation.z - height).abs() < 0.5)
        .filter(|c| !redrawn(c.id))
        .flat_map(|c| {
            let mut at = p3::placement(c);
            at.translation = at.translation + by;
            p3::set_placement(c.id, &at)
        })
        .collect()
}

/// Update part placement (P3D-041) of a mounting panel or length-variable item `id` whose
/// part measures `size` now, as far as it says. A rail or duct takes the part's height as its
/// profile's width and its depth as the profile's height (P3D-016); it keeps its length and
/// its middle, and what stands on it stays on its top. Read-only sizes: commit as a system
/// change.
pub fn update_from_part(
    doc: &Document,
    id: ObjectId,
    [w, h, d]: [Option<f64>; 3],
    store: &mut Store<'_>,
) -> Result<Vec<Change>, String> {
    const NO_SIZE: &str = "The part has no dimensions";
    let o = doc.get(id).ok_or("the item no longer exists")?;
    let Some(kind) = length_kind(o) else {
        let size = (w.ok_or(NO_SIZE)?, h.ok_or(NO_SIZE)?, d.ok_or(NO_SIZE)?);
        return redraw_panel(doc, id, size, store);
    };
    if kind == LengthKind::WiringComb {
        return Err("A wiring comb is drawn from its outline: place it again".into());
    }
    if !o.text(OUTLINE_KEY).is_empty() {
        return Err("The item is drawn from its outline: place it again".into());
    }
    let (was, now) = (profile_of(o), (h.ok_or(NO_SIZE)?, d.ok_or(NO_SIZE)?));
    let length = length_of(o);
    let hash = store(&Model::cuboid(v3(0.0, 0.0, 0.0), v3(length, now.0, now.1)))?;
    let mut changes = vec![
        Change::set(id, p3::MODEL_KEY, Value::Text(hash)),
        Change::set(id, PROFILE_WIDTH_KEY, Value::Dec(now.0)),
        Change::set(id, PROFILE_HEIGHT_KEY, Value::Dec(now.1)),
    ];
    let across = (now.0 - was.0) / 2.0;
    let frame = p3::placement(o).then_inner(&at(0.0, -across, 0.0));
    changes.extend(p3::set_placement(id, &frame));
    let logic = [was, now].map(|(w, h)| length_logic(id, kind, &Section::Box(w, h), length));
    changes.extend(redraw_logic(doc, id, logic.into()));
    let by = v3(0.0, across, now.1 - was.1);
    let shifted = shift_mounted(doc, id, was.1, by, &changes);
    changes.extend(shifted);
    Ok(changes)
}

/// The wall thickness of generated enclosures (mm).
pub(crate) const WALL: f64 = 2.0;
/// How far a generated enclosure's mounting panel stays off its walls (mm).
const PANEL_MARGIN: f64 = 25.0;
/// A generated mounting panel's thickness (mm).
const PANEL_THICKNESS: f64 = 3.0;

/// The mechanics function definitions (FDEF-043, FDEF-044) of the items generated here.
pub const ENCLOSURE_DEFINITION: &str = "mechanics/enclosure_system/enclosure/enclosure/enclosure";
/// An enclosure's outer size `w,d,h` in its coordinates (X width, Y depth, Z up): its box for
/// collisions and for what lies inside it (MFG-045).
pub const ENCLOSURE_SIZE_KEY: &str = "enclosure3d_size";
/// The width, thickness and height of a door built into an enclosure.
pub const DOOR_SIZE_KEY: &str = "door3d_size";
pub const BODY_DEFINITION: &str = "mechanics/enclosure_system/enclosure/body/body";
pub const DOOR_DEFINITION: &str = "mechanics/system_accessories/housings/door/door";
pub const WALL_PANEL_DEFINITION: &str = "mechanics/system_accessories/housings/panel/panel";
pub const MOUNTING_PANEL_DEFINITION: &str =
    "mechanics/system_accessories/housings/mounting_panel/mounting_panel";
const RAILS: &str = "mechanics/system_accessories/housing_accessories_for_internal_extension/rail";
pub const WIRE_DUCT_DEFINITION: &str =
    "mechanics/system_accessories/routing_path/wire_duct/wire_duct";

/// Stores a model and returns its hash.
pub type Store<'a> = dyn FnMut(&Model) -> Result<String, String> + 'a;

/// The grouping signs of `o`: its own and those of the items it is mounted on, nearest first
/// (P3D-014: an enclosure's S<n> is inherited by its components and everything placed in it).
pub fn groupings(doc: &Document, o: &Object) -> Vec<String> {
    let mut out = Vec::new();
    let mut at = Some(o);
    let mut depth = 0;
    while let Some(x) = at.filter(|_| depth < 256) {
        let s = x.text(GROUPING_KEY);
        if !s.is_empty() {
            out.push(s.to_string());
        }
        at = x.parent.and_then(|p| doc.get(p)).filter(|p| p3::is_item(p));
        depth += 1;
    }
    out
}

/// The next free grouping sign with `prefix` ("S" or "MP"): the number after the highest in
/// the project and in `pending`, changes not yet committed.
pub fn next_sign(doc: &Document, pending: &[Change], prefix: &str) -> String {
    let sign = |o: &Object| {
        o.text(GROUPING_KEY)
            .strip_prefix(prefix)?
            .parse::<u32>()
            .ok()
    };
    let pending = pending.iter().filter_map(|c| match c {
        Change::Insert(o) => sign(o),
        _ => None,
    });
    let n = doc
        .iter()
        .filter_map(sign)
        .chain(pending)
        .max()
        .unwrap_or(0);
    format!("{prefix}{}", n + 1)
}

fn item(
    parent: ObjectId,
    name: &str,
    model: &Model,
    t: &Rigid,
    definition: &str,
    store: &mut Store<'_>,
) -> Result<Object, String> {
    let hash = store(model)?;
    Ok(p3::new_item(parent, name, &hash, t, definition))
}

fn at(x: f64, y: f64, z: f64) -> Rigid {
    Rigid {
        translation: v3(x, y, z),
        rotation: Quat::IDENTITY,
    }
}

/// The frame of a face of a box whose local Z leaves the face: `origin` with axes `x`, `y`.
fn face(origin: Vec3, x: Vec3, y: Vec3) -> Rigid {
    Rigid::from_frame(origin, x, y, x.cross(y))
}

/// A panel's logic in its coordinates (X width, Y height, Z thickness): the placement area on
/// its back, the mounting surface on its front.
fn panel_logic(id: ObjectId, w: f64, h: f64, d: f64) -> Vec<Object> {
    let back = face(v3(0.0, h, 0.0), v3(1.0, 0.0, 0.0), v3(0.0, -1.0, 0.0));
    let front = at(0.0, 0.0, d);
    vec![
        lg::placement_area(id, &back, w, h),
        lg::mounting_surface(
            id,
            "Front",
            &front,
            &[(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)],
        ),
    ]
}

/// A mounting panel of `w` × `h` × `d` (P3D-015) under `parent` at `t` (its back's bottom
/// left), signed MP<n>. A free panel has no part; a part can be assigned later.
pub fn mounting_panel(
    doc: &Document,
    pending: &[Change],
    parent: ObjectId,
    t: &Rigid,
    (w, h, d): (f64, f64, f64),
    store: &mut Store<'_>,
) -> Result<(ObjectId, Vec<Change>), String> {
    if w <= 0.0 || h <= 0.0 || d <= 0.0 {
        return Err("A mounting panel needs a width, height and depth".into());
    }
    let model = Model::cuboid(v3(0.0, 0.0, 0.0), v3(w, h, d));
    let mut o = item(
        parent,
        "Mounting panel",
        &model,
        t,
        MOUNTING_PANEL_DEFINITION,
        store,
    )?;
    o.props
        .insert_raw(GROUPING_KEY, 0, Value::Text(next_sign(doc, pending, "MP")));
    for (k, v) in PANEL_SIZE_KEYS.iter().zip([w, h, d]) {
        o.props.insert_raw(k, 0, Value::Dec(v));
    }
    // GED-080: a mounting panel is its device's main function, so it carries its part.
    o.props
        .insert_raw(crate::function::MAIN_KEY, 0, Value::Bool(true));
    let id = o.id;
    let mut changes = vec![Change::Insert(o)];
    changes.extend(panel_logic(id, w, h, d).into_iter().map(Change::Insert));
    Ok((id, changes))
}

/// How an enclosure is built (P3D-014, the data model's two types).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnclosureType {
    /// One item: walls and door together.
    Body,
    /// An enclosure item holding its body, door and mounting panel as items of their own.
    Component,
}

/// A door or mounting panel built into an enclosure: its width, height and thickness, and
/// where it is in the enclosure. A door's frame is at its lower left with X to the right and Z
/// up, its thickness lying before it; a mounting panel's is that of its back.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Leaf {
    pub size: (f64, f64, f64),
    pub at: Rigid,
}

/// What an enclosure is built with. Without doors it gets one over its whole front, without
/// mounting panels one on its rear wall.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fittings {
    pub doors: Vec<Leaf>,
    pub panels: Vec<Leaf>,
}

/// An enclosure as it is built: the changes that insert it, and its items. The doors are
/// items of their own in a component-type enclosure only.
pub struct Built {
    pub enclosure: ObjectId,
    pub doors: Vec<ObjectId>,
    pub panels: Vec<ObjectId>,
    pub changes: Vec<Change>,
}

/// The width, height and thickness a generated mounting panel has on a wall `w` × `h`.
pub(crate) fn panel_on_wall(w: f64, h: f64) -> (f64, f64, f64) {
    let margins = 2.0 * PANEL_MARGIN;
    (w - margins, h - margins, PANEL_THICKNESS)
}

/// The mounting panel an enclosure of `size` (width, depth, height) gets on its rear wall, its
/// front facing the door.
pub fn rear_panel((w, d, h): (f64, f64, f64)) -> Result<Leaf, String> {
    if w <= 2.0 * PANEL_MARGIN || h <= 2.0 * PANEL_MARGIN || d <= 2.0 * WALL + PANEL_THICKNESS {
        return Err("The enclosure is too small for a mounting panel".into());
    }
    Ok(Leaf {
        size: panel_on_wall(w, h),
        at: Rigid::from_frame(
            v3(PANEL_MARGIN, d - WALL, PANEL_MARGIN),
            v3(1.0, 0.0, 0.0),
            v3(0.0, 0.0, 1.0),
            v3(0.0, -1.0, 0.0),
        ),
    })
}

/// An enclosure `w` wide, `d` deep and `h` high (P3D-014) in layout space `space` at `t`
/// (its base's front left; X right, Y to the rear, Z up), signed S<n>, with a mounting panel
/// on its rear wall. Returns the enclosure item and the mounting panel.
pub fn enclosure(
    doc: &Document,
    space: ObjectId,
    t: &Rigid,
    size: (f64, f64, f64),
    kind: EnclosureType,
    store: &mut Store<'_>,
) -> Result<(ObjectId, ObjectId, Vec<Change>), String> {
    let b = enclosure_with(doc, space, t, size, kind, &Fittings::default(), store)?;
    Ok((b.enclosure, b.panels[0], b.changes))
}

/// [`enclosure`] with doors and mounting panels of its own.
pub fn enclosure_with(
    doc: &Document,
    space: ObjectId,
    t: &Rigid,
    (w, d, h): (f64, f64, f64),
    kind: EnclosureType,
    fittings: &Fittings,
    store: &mut Store<'_>,
) -> Result<Built, String> {
    let rear;
    let panels = if fittings.panels.is_empty() {
        rear = [rear_panel((w, d, h))?];
        &rear[..]
    } else {
        &fittings.panels
    };
    let whole_front = [Leaf {
        size: (w, h, WALL),
        at: Rigid::IDENTITY,
    }];
    let doors = if fittings.doors.is_empty() {
        &whole_front[..]
    } else {
        &fittings.doors
    };
    // Walls: rear, left, right, bottom, top; the door closes the front.
    let walls = [
        (v3(0.0, d - WALL, 0.0), v3(w, d, h)),
        (v3(0.0, 0.0, 0.0), v3(WALL, d, h)),
        (v3(w - WALL, 0.0, 0.0), v3(w, d, h)),
        (v3(0.0, 0.0, 0.0), v3(w, d, WALL)),
        (v3(0.0, 0.0, h - WALL), v3(w, d, h)),
    ];
    let mut body = Model::default();
    for (lo, hi) in walls {
        body.append(&Model::cuboid(lo, hi));
    }
    let door_model = |l: &Leaf| {
        let (w, h, thickness) = l.size;
        Model::cuboid(v3(0.0, -thickness, 0.0), v3(w, 0.0, h))
    };
    let sign = next_sign(doc, &[], "S");
    let mut changes = Vec::new();
    let mut door_ids = Vec::new();
    let base_area = |id: ObjectId| {
        // The placement area under the base, Z down.
        lg::placement_area(
            id,
            &face(v3(0.0, d, 0.0), v3(1.0, 0.0, 0.0), v3(0.0, -1.0, 0.0)),
            w,
            d,
        )
    };
    let enclosure_id = match kind {
        EnclosureType::Body => {
            let mut whole = body.clone();
            for l in doors {
                whole.append(&door_model(l).transformed(&l.at));
            }
            let mut o = item(space, "Enclosure", &whole, t, ENCLOSURE_DEFINITION, store)?;
            o.props.insert_raw(GROUPING_KEY, 0, Value::Text(sign));
            o.props
                .insert_raw(ENCLOSURE_SIZE_KEY, 0, Value::Text(format!("{w},{d},{h}")));
            let id = o.id;
            changes.push(Change::Insert(o));
            changes.push(Change::Insert(base_area(id)));
            id
        }
        EnclosureType::Component => {
            let mut o = p3::new_item(space, "Enclosure", "", t, ENCLOSURE_DEFINITION);
            o.props.insert_raw(GROUPING_KEY, 0, Value::Text(sign));
            o.props
                .insert_raw(ENCLOSURE_SIZE_KEY, 0, Value::Text(format!("{w},{d},{h}")));
            let id = o.id;
            changes.push(Change::Insert(o));
            changes.push(Change::Insert(base_area(id)));
            let c = item(id, "Body", &body, &Rigid::IDENTITY, BODY_DEFINITION, store)?;
            changes.push(Change::Insert(c));
            for l in doors {
                let mut c = item(id, "Door", &door_model(l), &l.at, DOOR_DEFINITION, store)?;
                let (w, h, thickness) = l.size;
                let size = Value::Text(format!("{w},{thickness},{h}"));
                c.props.insert_raw(DOOR_SIZE_KEY, 0, size);
                door_ids.push(c.id);
                changes.push(Change::Insert(c));
            }
            id
        }
    };
    let mut panel_ids = Vec::new();
    for l in panels {
        let (panel, c) = mounting_panel(doc, &changes, enclosure_id, &l.at, l.size, store)?;
        panel_ids.push(panel);
        changes.extend(c);
    }
    Ok(Built {
        enclosure: enclosure_id,
        doors: door_ids,
        panels: panel_ids,
        changes,
    })
}

/// The mounting surfaces that `door`, the door of an [`enclosure`], still lacks (ECM-055,
/// ECM-057): its outside, seen from the front, and its inside, seen from the rear. Only what is
/// to carry something gets them: the pointer looks through a door without surfaces, to the
/// panel behind it (P3D-012).
pub fn door_surfaces(doc: &Document, door: &Object) -> Vec<Change> {
    let has_surfaces = doc
        .children(door.id)
        .any(|o| lg::kind(o) == Some(lg::Kind::MountingSurface));
    if door.text(crate::function::DEFINITION_KEY) != DOOR_DEFINITION || has_surfaces {
        return Vec::new();
    }
    let numbers = |s: &str| -> Vec<f64> { s.split(',').filter_map(|n| n.parse().ok()).collect() };
    let own = numbers(door.text(DOOR_SIZE_KEY));
    let (w, thickness, h) = match own.as_slice() {
        &[w, thickness, h] => (w, thickness, h),
        // Built before doors had a size of their own: over the whole front.
        _ => {
            let e = door.parent.and_then(|e| doc.get(e));
            let size = numbers(e.map(|e| e.text(ENCLOSURE_SIZE_KEY)).unwrap_or_default());
            let &[w, _, h] = size.as_slice() else {
                return Vec::new();
            };
            (w, WALL, h)
        }
    };
    let outline = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)];
    let up = v3(0.0, 0.0, 1.0);
    let outside = face(v3(0.0, -thickness, 0.0), v3(1.0, 0.0, 0.0), up);
    let inside = face(v3(w, 0.0, 0.0), v3(-1.0, 0.0, 0.0), up);
    [("Outside", outside), ("Inside", inside)]
        .map(|(name, at)| Change::Insert(lg::mounting_surface(door.id, name, &at, &outline)))
        .into()
}

/// The kinds of length-variable items (P3D-016).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LengthKind {
    MountingRail,
    WireDuct,
    CRail,
    UserRail,
    /// A wiring comb (RTE-011): a user-defined rail bringing a wiring cut-out with it.
    WiringComb,
}

impl LengthKind {
    pub const ALL: [LengthKind; 5] = [
        LengthKind::MountingRail,
        LengthKind::WireDuct,
        LengthKind::CRail,
        LengthKind::UserRail,
        LengthKind::WiringComb,
    ];

    pub fn key(self) -> &'static str {
        match self {
            LengthKind::MountingRail => "mounting_rail",
            LengthKind::WireDuct => "wire_duct",
            LengthKind::CRail => "c_rail",
            LengthKind::UserRail => "user_rail",
            LengthKind::WiringComb => "wiring_comb",
        }
    }

    /// Its function definition (FDEF-044).
    pub fn definition(self) -> String {
        match self {
            LengthKind::MountingRail => format!("{RAILS}/mounting_rail"),
            LengthKind::WireDuct => WIRE_DUCT_DEFINITION.into(),
            LengthKind::CRail => format!("{RAILS}/profile_rail"),
            LengthKind::UserRail | LengthKind::WiringComb => format!("{RAILS}/rail"),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            LengthKind::MountingRail => "Mounting rail",
            LengthKind::WireDuct => "Wire duct",
            LengthKind::CRail => "C rail",
            LengthKind::UserRail => "User-defined rail",
            LengthKind::WiringComb => "Wiring comb",
        }
    }
}

/// Where a length-variable item hangs on its start and end points across its profile
/// (P3D-016: [A] cycles centre, top, bottom).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LengthHandle {
    Center,
    Top,
    Bottom,
}

/// A length-variable item of `kind` with profile `width` × `height` from `start` to `end`
/// (P3D-016, method 1), on mounting surface `surface` of the item it is mounted on; points
/// in the surface's coordinates.
pub fn length_item(
    surface: &Object,
    kind: LengthKind,
    (width, height): (f64, f64),
    points: ((f64, f64), (f64, f64)),
    handle: LengthHandle,
    store: &mut Store<'_>,
) -> Result<(ObjectId, Vec<Change>), String> {
    let section = Section::Box(width, height);
    section_item(surface, kind, &section, points, handle, store)
}

/// A length-variable item drawn from extrusion outline `outline` (MD-054…057, P3D-016
/// user-defined rails and combs), as [`length_item`]: the outline's origin lies on the line
/// between the points, on the surface, unless the handle is an edge of the profile.
pub fn outlined_item(
    surface: &Object,
    kind: LengthKind,
    outline: &Outline,
    points: ((f64, f64), (f64, f64)),
    handle: LengthHandle,
    store: &mut Store<'_>,
) -> Result<(ObjectId, Vec<Change>), String> {
    let section = Section::Drawn(Box::new(Profile::new(outline)?));
    section_item(surface, kind, &section, points, handle, store)
}

/// A mounting rail of profile `profile` that lies `length` long at `frame` on item `parent`:
/// one its part brings along (FDEF-087).
pub(crate) fn fitted_rail(
    parent: ObjectId,
    (width, height): (f64, f64),
    length: f64,
    frame: &Rigid,
    store: &mut Store<'_>,
) -> Result<Vec<Change>, String> {
    let section = Section::Box(width, height);
    let kind = LengthKind::MountingRail;
    build_length_item(parent, kind, &section, None, length, frame, store).map(|(_, c)| c)
}

fn section_item(
    surface: &Object,
    kind: LengthKind,
    section: &Section,
    (start, end): ((f64, f64), (f64, f64)),
    handle: LengthHandle,
    store: &mut Store<'_>,
) -> Result<(ObjectId, Vec<Change>), String> {
    if lg::kind(surface) != Some(Kind::MountingSurface) {
        return Err("Place length-variable items on a mounting surface".into());
    }
    let parent = surface
        .parent
        .ok_or("The mounting surface is not on an item")?;
    let (dx, dy) = (end.0 - start.0, end.1 - start.1);
    let length = dx.hypot(dy);
    if length <= 0.0 {
        return Err("Enter an end point apart from the start point".into());
    }
    let across = section.across(handle);
    let frame = length_frame(surface, start, (dx / length, dy / length), across);
    build_length_item(parent, kind, section, None, length, &frame, store)
}

/// The cross-section of a length-variable item.
enum Section {
    /// Width and height.
    Box(f64, f64),
    Drawn(Box<Profile>),
}

impl Section {
    /// The section of placed item `o`.
    fn of(o: &Object) -> Result<Section, String> {
        let text = o.text(OUTLINE_KEY);
        if text.is_empty() {
            let (w, h) = profile_of(o);
            return Ok(Section::Box(w, h));
        }
        let outline = Outline::from_text(text, crate::outline::Kind::Extrusion.extension())?;
        Ok(Section::Drawn(Box::new(Profile::new(&outline)?)))
    }

    fn size(&self) -> (f64, f64) {
        match self {
            Section::Box(w, h) => (*w, *h),
            Section::Drawn(p) => p.size(),
        }
    }

    /// Where its low edge lies across the line it is placed on.
    fn across(&self, handle: LengthHandle) -> f64 {
        let width = self.size().0;
        match (handle, self) {
            (LengthHandle::Center, Section::Drawn(p)) => -p.origin_across(),
            (LengthHandle::Center, _) => -width / 2.0,
            (LengthHandle::Top, _) => -width,
            (LengthHandle::Bottom, _) => 0.0,
        }
    }

    /// A wiring comb's cut-out: as the outline's points say, else the whole section.
    fn comb_cutout(&self) -> crate::routing_aids3d::CombCutout {
        let drawn = match self {
            Section::Box(..) => None,
            Section::Drawn(p) => p.comb_cutout(),
        };
        drawn.unwrap_or_else(|| ((0.0, 0.0), self.size()))
    }

    fn model(&self, length: f64) -> Model {
        match self {
            Section::Box(w, h) => Model::cuboid(v3(0.0, 0.0, 0.0), v3(length, *w, *h)),
            Section::Drawn(p) => Model::extrusion(p.contours(), length),
        }
    }
}

/// The frame of an item running from `start` in direction `dir` on `surface`, its low edge
/// `across` the line.
fn length_frame(surface: &Object, start: (f64, f64), dir: (f64, f64), across: f64) -> Rigid {
    let dir = v3(dir.0, dir.1, 0.0);
    p3::placement(surface)
        .then_inner(&at(start.0, start.1, 0.0))
        .then_inner(&Rigid::from_frame(
            v3(0.0, 0.0, 0.0),
            dir,
            v3(-dir.y, dir.x, 0.0),
            v3(0.0, 0.0, 1.0),
        ))
        .then_inner(&at(0.0, across, 0.0))
}

/// A wiring comb gets its cut-out with it: `cutout`, else the one its section has.
fn build_length_item(
    parent: ObjectId,
    kind: LengthKind,
    section: &Section,
    cutout: Option<crate::routing_aids3d::CombCutout>,
    length: f64,
    frame: &Rigid,
    store: &mut Store<'_>,
) -> Result<(ObjectId, Vec<Change>), String> {
    let (width, height) = section.size();
    let mut o = item(
        parent,
        kind.label(),
        &section.model(length),
        frame,
        &kind.definition(),
        store,
    )?;
    for (k, v) in [
        (LENGTH_KEY, Value::Dec(length)),
        (PROFILE_WIDTH_KEY, Value::Dec(width)),
        (PROFILE_HEIGHT_KEY, Value::Dec(height)),
        (LENGTH_KIND_KEY, Value::Text(kind.key().into())),
    ] {
        o.props.insert_raw(k, 0, v);
    }
    if let Section::Drawn(p) = section {
        o.props
            .insert_raw(OUTLINE_KEY, 0, Value::Text(p.outline().to_text()?));
    }
    let id = o.id;
    let mut changes = vec![Change::Insert(o)];
    let logic = length_logic(id, kind, section, length);
    let front = front_of(&logic);
    changes.extend(logic.into_iter().map(Change::Insert));
    if kind == LengthKind::WiringComb {
        let cutout = cutout.unwrap_or_else(|| section.comb_cutout());
        let cut = crate::routing_aids3d::comb_cutout(front.unwrap_or(id), length, cutout)?;
        changes.push(Change::Insert(cut));
    }
    Ok((id, changes))
}

/// The surface of `logic` that a comb's cut-out stands on: the comb's front, else the first.
fn front_of(logic: &[Object]) -> Option<ObjectId> {
    let surfaces = || {
        logic
            .iter()
            .filter(|o| lg::kind(o) == Some(Kind::MountingSurface))
    };
    let front = crate::outline::PointKind::WiringCombFront.label();
    surfaces()
        .find(|o| o.text(lg::NAME_KEY).to_lowercase().starts_with(front))
        .or_else(|| surfaces().next())
        .map(|o| o.id)
}

/// A length-variable item's logic: its back sits on the surface; its top takes devices
/// (and a C rail's centre line, clamps), unless its outline says what does (MD-055).
fn length_logic(id: ObjectId, kind: LengthKind, section: &Section, length: f64) -> Vec<Object> {
    let (width, height) = section.size();
    let back = face(v3(0.0, width, 0.0), v3(1.0, 0.0, 0.0), v3(0.0, -1.0, 0.0));
    let area = lg::placement_area(id, &back, length, width);
    if let Section::Drawn(p) = section {
        let logic = p.logic(id, length);
        if !logic.is_empty() {
            return std::iter::once(area).chain(logic).collect();
        }
    }
    let mut out = vec![
        area,
        lg::mounting_surface(
            id,
            // RTE-011: wires go into a comb there.
            if kind == LengthKind::WiringComb {
                "Wiring comb front"
            } else {
                "Top"
            },
            &at(0.0, 0.0, height),
            &[(0.0, 0.0), (length, 0.0), (length, width), (0.0, width)],
        ),
    ];
    if kind == LengthKind::CRail {
        out.push(lg::mounting_line(
            id,
            "Centre line",
            v3(0.0, width / 2.0, height),
            v3(length, width / 2.0, height),
            v3(0.0, 0.0, 1.0),
        ));
    }
    out
}

/// The kind of length-variable item `o`, if it is one.
pub fn length_kind(o: &Object) -> Option<LengthKind> {
    LengthKind::ALL
        .into_iter()
        .find(|k| o.text(LENGTH_KIND_KEY) == k.key())
}

/// Whether the length of item `o` can be changed: a rail's or duct's, or a busbar pole's.
pub fn varies_in_length(o: &Object) -> bool {
    length_kind(o).is_some() || crate::busbars3d::is_pole(o)
}

/// The length of length-variable item `o` (mm).
pub fn length_of(o: &Object) -> f64 {
    dec(o, LENGTH_KEY)
}

/// The profile width and height of length-variable item `o` (mm).
pub fn profile_of(o: &Object) -> (f64, f64) {
    (dec(o, PROFILE_WIDTH_KEY), dec(o, PROFILE_HEIGHT_KEY))
}

/// Change length (P3D-024): length-variable item `id` made `length` long from its start, its
/// model, area, surface (and line) with it. Items mounted on it stay where they are. The
/// length is read-only to editing, so the caller commits these as a system change.
pub fn set_length(
    doc: &Document,
    id: ObjectId,
    length: f64,
    store: &mut Store<'_>,
) -> Result<Vec<Change>, String> {
    let o = doc.get(id).ok_or("the item no longer exists")?;
    if length <= 0.0 {
        return Err("A length must be greater than 0".into());
    }
    if crate::busbars3d::is_pole(o) {
        return crate::busbars3d::set_pole_length(doc, o, length, store);
    }
    let kind = length_kind(o).ok_or("Select a length-variable item")?;
    let section = Section::of(o)?;
    let hash = store(&section.model(length))?;
    let mut changes = vec![
        Change::set(id, p3::MODEL_KEY, Value::Text(hash)),
        Change::set(id, LENGTH_KEY, Value::Dec(length)),
    ];
    let logic = length_logic(id, kind, &section, length);
    let front = front_of(&logic);
    changes.extend(logic.into_iter().map(Change::Insert));
    // MD-057: a comb's cut-out keeps its length, and goes to the new front with its tag.
    let mut kept: Vec<ObjectId> = Vec::new();
    for cut in crate::routing_aids3d::cutouts_of(doc, id) {
        kept.extend(doc.subtree(cut));
        changes.push(Change::SetParent {
            id: cut,
            parent: Some(front.unwrap_or(id)),
        });
        let key = crate::routing_aids3d::SIZE_KEYS[0];
        changes.push(Change::set(cut, key, Value::Dec(length)));
    }
    // Each element with everything under it, once: of_item lists a surface's grids too.
    let mut gone: Vec<ObjectId> = Vec::new();
    for l in lg::of_item(doc, id) {
        if !matches!(
            lg::kind(l),
            Some(Kind::MountingPoint | Kind::BasePoint | Kind::Handle)
        ) {
            for x in doc.subtree(l.id) {
                if !gone.contains(&x) && !kept.contains(&x) {
                    gone.push(x);
                }
            }
        }
    }
    changes.extend(gone.into_iter().rev().map(Change::Remove));
    Ok(changes)
}

fn dec(o: &Object, key: &str) -> f64 {
    match o.get(key) {
        Some(Value::Dec(x)) => *x,
        _ => 0.0,
    }
}

/// Adopt length (P3D-016, method 2): a new item like `existing`, as long, moved `offset`
/// across it (parallel only), of the same part.
pub fn adopt_length(
    doc: &Document,
    existing: &Object,
    offset: f64,
    store: &mut Store<'_>,
) -> Result<(ObjectId, Vec<Change>), String> {
    let kind = length_kind(existing).ok_or("Pick a placed length-variable item")?;
    let parent = existing.parent.ok_or("The item is not placed")?;
    let frame = p3::placement(existing).then_inner(&at(0.0, offset, 0.0));
    let (id, mut changes) = build_length_item(
        parent,
        kind,
        &Section::of(existing)?,
        crate::routing_aids3d::comb_cutout_of(doc, existing.id),
        dec(existing, LENGTH_KEY),
        &frame,
        store,
    )?;
    let rows = crate::part_reference::rows(doc, existing.id);
    if !rows.is_empty() {
        if let Some(Change::Insert(o)) = changes.first_mut() {
            let main = Value::Bool(true);
            o.props.insert_raw(crate::function::MAIN_KEY, 0, main);
        }
        changes.extend(crate::part_reference::new_references(id, &rows)?);
    }
    Ok((id, changes))
}

/// How far across length-variable item `a` a copy of it lies in the middle between it and
/// `b` (P3D-016, method 3): their centre lines count.
pub fn half_way(doc: &Document, a: &Object, b: &Object) -> Result<f64, String> {
    let placed = |o: &Object| length_kind(o).map(|_| (p3::world(doc, o), profile_of(o).0 / 2.0));
    let pick = "Pick a placed length-variable item";
    let ((ta, ma), (tb, mb)) = (placed(a).ok_or(pick)?, placed(b).ok_or(pick)?);
    let along = tb.apply_direction(v3(1.0, 0.0, 0.0));
    let on_a = ta.inverse().apply(tb.apply(v3(0.0, mb, 0.0)));
    if ta.apply_direction(v3(1.0, 0.0, 0.0)).cross(along).length() > 1e-6 || on_a.z.abs() > 1e-6 {
        return Err("The two items are not parallel on one surface".into());
    }
    Ok((on_a.y - ma) / 2.0)
}

/// What a multiple placement's distance is measured between (P3D-013).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DistanceReference {
    /// The gap between neighbouring edges (default).
    Edges,
    /// From centre to centre.
    Centers,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::layout_space;
    use crate::props::{PropertyRegistry, class};

    fn close(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-6
    }

    fn project() -> (Session, ObjectId) {
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let (space, c) = layout_space::create(&s.doc, root_id, "1", "").unwrap();
        s.commit("ls", vec![c]).unwrap();
        (s, space)
    }

    /// A store that keeps nothing: hashes count up.
    fn store() -> impl FnMut(&Model) -> Result<String, String> {
        let mut n = 0;
        move |_m: &Model| {
            n += 1;
            Ok(format!("{n:064x}"))
        }
    }

    fn surface_of<'d>(doc: &'d Document, item: ObjectId, name: &str) -> &'d Object {
        lg::of_item(doc, item)
            .into_iter()
            .find(|o| lg::kind(o) == Some(Kind::MountingSurface) && o.text(lg::NAME_KEY) == name)
            .unwrap()
    }

    #[test]
    fn a_rail_on_a_panel_snaps_to_its_surface() {
        // P3D-016 AC (method 1, then method 2), T8.5 AC: the rail sits on the panel.
        let (mut s, space) = project();
        let mut st = store();
        let (panel, c) = mounting_panel(
            &s.doc,
            &[],
            space,
            &at(0.0, 0.0, 0.0),
            (600.0, 800.0, 3.0),
            &mut st,
        )
        .unwrap();
        s.commit("panel", c).unwrap();
        let surface = surface_of(&s.doc, panel, "Front");
        let (rail, c) = length_item(
            surface,
            LengthKind::MountingRail,
            (35.0, 7.5),
            ((50.0, 700.0), (550.0, 700.0)),
            LengthHandle::Center,
            &mut st,
        )
        .unwrap();
        s.commit("rail", c).unwrap();
        let r = s.doc.get(rail).unwrap();
        assert_eq!(r.parent, Some(panel));
        assert!((dec(r, LENGTH_KEY) - 500.0).abs() < 1e-9);
        let w = p3::world(&s.doc, r);
        // Its back on the panel's front (z = 3), centred on the line y = 700.
        assert!(close(
            w.apply(v3(0.0, 0.0, 0.0)),
            v3(50.0, 700.0 - 17.5, 3.0)
        ));
        assert!(close(
            w.apply(v3(500.0, 35.0, 7.5)),
            v3(550.0, 700.0 + 17.5, 10.5)
        ));
        // A second rail adopting its length, 100 mm lower and parallel.
        let (second, c) = adopt_length(&s.doc, r, -100.0, &mut st).unwrap();
        s.commit("adopt", c).unwrap();
        let r2 = s.doc.get(second).unwrap();
        assert!((dec(r2, LENGTH_KEY) - 500.0).abs() < 1e-9);
        let w2 = p3::world(&s.doc, r2);
        assert!(close(
            w2.apply(v3(0.0, 0.0, 0.0)),
            v3(50.0, 600.0 - 17.5, 3.0)
        ));
        assert_eq!(w2.rotation, w.rotation);
        assert!(
            length_item(
                surface_of(&s.doc, panel, "Front"),
                LengthKind::WireDuct,
                (40.0, 60.0),
                ((0.0, 0.0), (0.0, 0.0)),
                LengthHandle::Center,
                &mut st
            )
            .is_err()
        );
    }

    #[test]
    fn a_component_enclosure_groups_its_children_and_carries_a_rail() {
        // P3D-014 AC: S grouping on every child; moving the enclosure moves a pre-placed rail.
        let (mut s, space) = project();
        let mut st = store();
        let (enc, panel, c) = enclosure(
            &s.doc,
            space,
            &at(0.0, 0.0, 0.0),
            (800.0, 300.0, 1000.0),
            EnclosureType::Component,
            &mut st,
        )
        .unwrap();
        s.commit("enc", c).unwrap();
        assert_eq!(s.doc.get(enc).unwrap().text(GROUPING_KEY), "S1");
        let surface = surface_of(&s.doc, panel, "Front");
        let (rail, c) = length_item(
            surface,
            LengthKind::MountingRail,
            (35.0, 7.5),
            ((0.0, 100.0), (400.0, 100.0)),
            LengthHandle::Bottom,
            &mut st,
        )
        .unwrap();
        s.commit("rail", c).unwrap();
        for o in p3::items_in(&s.doc, space) {
            let g = groupings(&s.doc, o);
            assert_eq!(
                g.last().map(String::as_str),
                Some("S1"),
                "{}",
                o.text(p3::NAME_KEY)
            );
        }
        assert_eq!(groupings(&s.doc, s.doc.get(rail).unwrap()), ["MP1", "S1"]);
        let names: Vec<&str> = p3::items_in(&s.doc, space)
            .iter()
            .map(|o| o.text(p3::NAME_KEY))
            .collect();
        assert!(
            names.contains(&"Body") && names.contains(&"Door"),
            "{names:?}"
        );
        // The panel faces the door: its front surface's Z points to -Y.
        let f = lg::world(&s.doc, surface_of(&s.doc, panel, "Front"));
        assert!(close(
            f.apply_direction(v3(0.0, 0.0, 1.0)),
            v3(0.0, -1.0, 0.0)
        ));
        let before = p3::world(&s.doc, s.doc.get(rail).unwrap()).translation;
        s.commit("move", p3::set_placement(enc, &at(1000.0, 0.0, 0.0)))
            .unwrap();
        let after = p3::world(&s.doc, s.doc.get(rail).unwrap()).translation;
        assert!(close(after - before, v3(1000.0, 0.0, 0.0)));
        // A second enclosure takes the next sign; a body-type one is a single item.
        let (enc2, _, c) = enclosure(
            &s.doc,
            space,
            &at(0.0, 2000.0, 0.0),
            (600.0, 250.0, 600.0),
            EnclosureType::Body,
            &mut st,
        )
        .unwrap();
        s.commit("enc2", c).unwrap();
        assert_eq!(s.doc.get(enc2).unwrap().text(GROUPING_KEY), "S2");
        assert_eq!(
            s.doc.children(enc2).filter(|c| p3::is_item(c)).count(),
            1,
            "only its mounting panel"
        );
    }

    #[test]
    fn a_free_panel_later_gets_a_catalogue_part() {
        // P3D-015 AC.
        let (mut s, space) = project();
        let mut st = store();
        assert!(
            mounting_panel(
                &s.doc,
                &[],
                space,
                &at(0.0, 0.0, 0.0),
                (600.0, 0.0, 3.0),
                &mut st
            )
            .is_err()
        );
        let (panel, c) = mounting_panel(
            &s.doc,
            &[],
            space,
            &at(0.0, 0.0, 0.0),
            (600.0, 800.0, 3.0),
            &mut st,
        )
        .unwrap();
        s.commit("panel", c).unwrap();
        let rows = [crate::part_reference::Row::new("RIT.8614.000", "")];
        let c = crate::part_reference::set_rows(&s.doc, panel, &rows).unwrap();
        s.commit("part", c).unwrap();
        assert_eq!(
            crate::part_reference::rows(&s.doc, panel)[0].number,
            "RIT.8614.000"
        );
    }

    #[test]
    fn generated_items_use_the_mechanics_definitions() {
        // FDEF-043, FDEF-044: every definition used here exists; panels and doors take
        // generated mounting surfaces (P3D-027).
        let lib = crate::function_definitions::library();
        let mut keys = vec![
            ENCLOSURE_DEFINITION.to_string(),
            BODY_DEFINITION.into(),
            DOOR_DEFINITION.into(),
            MOUNTING_PANEL_DEFINITION.into(),
        ];
        keys.extend(
            [
                LengthKind::MountingRail,
                LengthKind::WireDuct,
                LengthKind::CRail,
                LengthKind::UserRail,
            ]
            .map(LengthKind::definition),
        );
        for k in &keys {
            assert!(lib.get(k).is_some(), "{k}");
        }
        assert!(lg::generates_surfaces(DOOR_DEFINITION));
        assert!(lg::generates_surfaces(MOUNTING_PANEL_DEFINITION));
        assert!(!lg::generates_surfaces(&LengthKind::WireDuct.definition()));
    }

    #[test]
    fn a_rail_and_its_panel_take_the_new_size_of_their_parts() {
        // P3D-041: the rail keeps its length and middle, its top and what stands there follow.
        let (mut s, space) = project();
        let mut st = store();
        let at0 = at(0.0, 0.0, 0.0);
        let size = (600.0, 800.0, 3.0);
        let (panel, c) = mounting_panel(&s.doc, &[], space, &at0, size, &mut st).unwrap();
        s.commit("panel", c).unwrap();
        let front = surface_of(&s.doc, panel, "Front").clone();
        for kind in [LengthKind::MountingRail, LengthKind::CRail] {
            let ends = ((100.0, 400.0), (500.0, 400.0));
            let handle = LengthHandle::Center;
            let (rail, c) = length_item(&front, kind, (35.0, 7.5), ends, handle, &mut st).unwrap();
            s.commit("rail", c).unwrap();
            let top = surface_of(&s.doc, rail, "Top").clone();
            let ends = ((50.0, 17.5), (90.0, 17.5));
            let (on, c) = length_item(
                &top,
                LengthKind::UserRail,
                (10.0, 5.0),
                ends,
                handle,
                &mut st,
            )
            .unwrap();
            s.commit("on it", c).unwrap();
            let middle = |s: &Session, id| {
                let o = s.doc.get(id).unwrap();
                let (w, _) = profile_of(o);
                p3::world(&s.doc, o).apply(v3(0.0, w / 2.0, 0.0))
            };
            let was = middle(&s, on);
            let part = [Some(2000.0), Some(45.0), Some(15.0)];
            let c = update_from_part(&s.doc, rail, part, &mut st).unwrap();
            s.commit_system("update", c).unwrap();
            let o = s.doc.get(rail).unwrap();
            assert_eq!((profile_of(o), length_of(o)), ((45.0, 15.0), 400.0));
            assert!(close(middle(&s, rail), v3(100.0, 400.0, 3.0)));
            assert_eq!(surface_of(&s.doc, rail, "Top").id, top.id);
            assert!(close(middle(&s, on), was + v3(0.0, 0.0, 7.5)));
            for l in lg::of_item(&s.doc, rail) {
                if lg::kind(l) == Some(Kind::MountingLine) {
                    let start = lg::world(&s.doc, l).translation;
                    assert!(close(start, v3(100.0, 400.0, 18.0)), "{start:?}");
                }
            }
            let part = [None, Some(45.0), None];
            assert!(update_from_part(&s.doc, rail, part, &mut st).is_err());
            // The panel gets thicker: the rail stays on it.
            let part = [Some(700.0), Some(900.0), Some(5.0)];
            let c = update_from_part(&s.doc, panel, part, &mut st).unwrap();
            s.commit_system("update", c).unwrap();
            assert!(close(middle(&s, rail), v3(100.0, 400.0, 5.0)));
            let part = [Some(600.0), Some(800.0), Some(3.0)];
            let c = update_from_part(&s.doc, panel, part, &mut st).unwrap();
            s.commit_system("back", c).unwrap();
            let gone = crate::command::remove_subtree(&s.doc, rail);
            s.commit_system("next", gone).unwrap();
        }
    }

    #[test]
    fn a_standard_panel_keeps_its_size_and_full_transparency_hides() {
        // DEV-058 AC.
        let (mut s, space) = project();
        let mut st = store();
        let (panel, c) = mounting_panel(
            &s.doc,
            &[],
            space,
            &at(0.0, 0.0, 0.0),
            (600.0, 800.0, 3.0),
            &mut st,
        )
        .unwrap();
        s.commit("panel", c).unwrap();
        assert!(panel_size_editable(&s.doc, panel));
        let was = surface_of(&s.doc, panel, "Front").id;
        let c = resize_panel(&s.doc, panel, (400.0, 500.0, 2.0), &mut st).unwrap();
        s.commit_system("resize", c).unwrap();
        let o = s.doc.get(panel).unwrap();
        assert_eq!(panel_size(o), Some((400.0, 500.0, 2.0)));
        let front = surface_of(&s.doc, panel, "Front");
        assert_eq!(front.id, was, "what hangs below it keeps its place");
        assert_eq!(p3::placement(front).translation.z, 2.0);
        assert!((dec(front, lg::WIDTH_KEY) - 400.0).abs() < 1e-9);
        assert_eq!(
            lg::of_item(&s.doc, panel)
                .iter()
                .filter(|o| lg::kind(o) == Some(Kind::PlacementArea))
                .count(),
            1
        );
        let rows = [crate::part_reference::Row::new("RIT.8614.000", "")];
        s.commit(
            "part",
            crate::part_reference::set_rows(&s.doc, panel, &rows).unwrap(),
        )
        .unwrap();
        assert!(!panel_size_editable(&s.doc, panel));
        assert!(resize_panel(&s.doc, panel, (1.0, 1.0, 1.0), &mut st).is_err());
        // Transparency.
        assert!(visible(s.doc.get(panel).unwrap()));
        s.commit(
            "t",
            vec![Change::set(panel, TRANSPARENCY_KEY, Value::Int(100))],
        )
        .unwrap();
        assert!(!visible(s.doc.get(panel).unwrap()));
    }
}
