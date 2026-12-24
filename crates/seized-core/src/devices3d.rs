//! Placing devices in layout spaces (T8.6; spec P3D-003, P3D-004, P3D-006, P3D-017,
//! P3D-018, FUN-015): devices as cuboids from their part's dimensions or typed ones, placed
//! one after another, the navigator's labels, hiding and showing, deleting with everything
//! beneath, busbar systems and mechanical devices as device groups.

use crate::command::Change;
use crate::function::{self, Function};
use crate::identifier::DEVICE_BLOCKS;
use crate::logic3d::{self as lg, Kind};
use crate::mechanics3d::{self as m3, Store};
use crate::object::{Document, Object, ObjectId};
use crate::placement3d::{self as p3};
use crate::value::Value;
use seized_geom::model3d::{Model, Quat, Rigid};
use seized_geom::view3d::v3;

/// An item hidden in the layout space (P3D-004: Hide; Show > Selection reverts it).
pub const HIDDEN_KEY: &str = "hidden3d";
/// A busbar system's part: "pole" or "support" (P3D-017).
pub const BUSBAR_ROLE_KEY: &str = "busbar3d_role";
/// The busbar systems' function definition (FDEF-045).
pub const BUSBAR_SYSTEM_DEFINITION: &str =
    "mechanics/current_distribution/busbar_system/busbar_system/busbar_system";
const BUSBAR_DEFINITION: &str = "mechanics/current_distribution/busbar/rail/busbar";
const SUPPORT_DEFINITION: &str = "mechanics/current_distribution/busbar/support/support";

const FRAME_PROFILE_DEFINITION: &str =
    "mechanics/enclosure_system/enclosure/frame_profile/frame_profile";

pub const PART_DEPTH_KEY: &str = "part.depth";
/// A busbar system's geometry, kept on it so its supports can be changed later (P3D-017):
/// poles, length, spacing, profile width and thickness, support height.
pub const BUSBAR_KEYS: [&str; 6] = [
    "busbar3d_poles",
    "busbar3d_length",
    "busbar3d_spacing",
    "busbar3d_profile_width",
    "busbar3d_profile_thickness",
    "busbar3d_support_height",
];

fn number(o: &Object, key: &str) -> Option<f64> {
    match o.get(key)? {
        Value::Dec(x) => Some(*x),
        Value::Int(i) => Some(*i as f64),
        Value::Text(t) => t.replace(',', ".").trim().parse().ok(),
        _ => None,
    }
}

/// What one placement stands for: a device by its function, or one of the parts of its
/// assembly (PART-023).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Unit {
    pub function: ObjectId,
    /// The part, of the project's stored ones; without, the function's own.
    pub part: Option<ObjectId>,
}

impl From<ObjectId> for Unit {
    fn from(function: ObjectId) -> Self {
        Unit {
            function,
            part: None,
        }
    }
}

impl Unit {
    /// The part whose size, 3D macro and drilling patterns it is placed with.
    pub fn part(self, doc: &Document) -> Option<&Object> {
        match self.part {
            Some(p) => doc.get(p),
            None => p3::part_of(doc, doc.get(self.function)?),
        }
    }
}

/// The width, height and depth of the part of function or unit `f`, from the project's
/// stored copy (P3D-018); none when the part has no complete dimensions, so the Dimensions
/// dialog asks for them.
pub fn part_dimensions(doc: &Document, f: impl Into<Unit>) -> Option<(f64, f64, f64)> {
    all_dimensions(f.into().part(doc)?)
}

/// The width, height and depth of part `part`; none when one is missing.
pub fn all_dimensions(part: &Object) -> Option<(f64, f64, f64)> {
    let [w, h, d] = dimensions(part);
    Some((w?, h?, d?))
}

/// Which of width, height and depth the part of `unit` has: what the Dimensions dialog is
/// filled with (P3D-018).
pub fn known_dimensions(doc: &Document, unit: Unit) -> [Option<f64>; 3] {
    unit.part(doc).map_or([None; 3], dimensions)
}

/// The width, height and depth of part `part`, as far as it has them.
pub fn dimensions(part: &Object) -> [Option<f64>; 3] {
    [
        crate::part_data::WIDTH_KEY,
        crate::part_data::HEIGHT_KEY,
        PART_DEPTH_KEY,
    ]
    .map(|k| number(part, k).filter(|v| *v > 0.0))
}

/// The mechanical devices whose missing dimensions are asked for.
const ASKED_MECHANICS: [&str; 5] = [
    "mechanics/current_distribution/busbar/adapter/adapter",
    "mechanics/current_distribution/busbar/adapter/connection_adapter",
    "mechanics/current_distribution/busbar/adapter/device_adapter",
    "mechanics/system_accessories/system_accessories/general/cable_gland",
    "mechanics/system_accessories/system_accessories/general/enclosure_component",
];

/// Whether the Dimensions dialog asks for the size of a device with function definition
/// `definition` whose part has none (P3D-018): not for other mechanics, nor for process
/// engineering.
pub fn asks_dimensions(definition: &str) -> bool {
    !(definition.starts_with("mechanics/") || definition.starts_with("process_engineering/"))
        || ASKED_MECHANICS.contains(&definition)
}

/// The cuboid of a device `w` × `h` × `d` (X width, Y height, Z depth off its surface) with
/// its placement area on its back and a mounting surface on its front.
pub(crate) fn device_logic(id: ObjectId, (w, h, d): (f64, f64, f64)) -> Vec<Object> {
    let back = Rigid::from_frame(
        v3(0.0, h, 0.0),
        v3(1.0, 0.0, 0.0),
        v3(0.0, -1.0, 0.0),
        v3(0.0, 0.0, -1.0),
    );
    vec![
        lg::placement_area(id, &back, w, h),
        lg::mounting_surface(
            id,
            "Front",
            &Rigid {
                translation: v3(0.0, 0.0, d),
                rotation: Quat::IDENTITY,
            },
            &[(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)],
        ),
    ]
}

/// One device to place: the function it is a placement of (its device tag and definition
/// are copied, so it is the same device, ADR-0119), its size, and what it looks like when that
/// is no cuboid.
#[derive(Debug, Clone, PartialEq)]
pub struct ToPlace {
    pub unit: Unit,
    pub size: (f64, f64, f64),
    pub body: Option<std::sync::Arc<Body>>,
    /// The one of its part's drilling patterns it uses; without, all of them.
    pub pattern: Option<String>,
}

impl ToPlace {
    pub fn footprint(&self, doc: &Document) -> crate::arrange3d::Footprint {
        let [left, right, above, below, _] = self
            .unit
            .part(doc)
            .and_then(crate::collision3d::part_clearances)
            .unwrap_or_default();
        crate::arrange3d::Footprint {
            size: (self.size.0, self.size.1),
            graphical: self.handle().map(|h| h.at),
            clearances: [left, right, above, below],
        }
    }

    /// The handle its 3D macro defines.
    pub fn handle(&self) -> Option<&BodyHandle> {
        self.body.as_ref()?.handle.as_ref()
    }
}

/// The user-defined handle of a 3D macro (P3D-028).
#[derive(Debug, Clone, PartialEq)]
pub struct BodyHandle {
    /// On the surface it stands on, from its lower left corner.
    pub at: (f64, f64),
    /// The names of the mounting points it may go to; none when all are permitted.
    pub permitted: Option<Vec<String>>,
}

/// What a part's 3D macro draws (P3D-018): the elements of its variant (see
/// [`crate::macro3d::elements`]), and the lower left corner of the box around them.
#[derive(Debug, Clone, PartialEq)]
pub struct Body {
    pub elements: Vec<Object>,
    pub corner: (f64, f64),
    /// The handle defined in the macro (P3D-028).
    pub handle: Option<BodyHandle>,
    /// The macro's name and variant.
    pub source: (String, char),
}

/// The changes placing `body` below `parent` with its lower left corner at `at` there, and the
/// item that is the device: the macro's first one, which carries any others.
pub(crate) fn place_body(
    doc: &Document,
    parent: ObjectId,
    body: &Body,
    at: &Rigid,
) -> Result<(ObjectId, Vec<Change>), String> {
    let handle = at.then_inner(&Rigid {
        translation: v3(-body.corner.0, -body.corner.1, 0.0),
        rotation: Quat::IDENTITY,
    });
    let source = (body.source.0.as_str(), body.source.1);
    let (tops, mut changes) =
        crate::macro3d::place_in(doc, &body.elements, parent, &handle, source);
    let id = *tops.first().ok_or("The 3D macro is empty")?;
    let frames: Vec<(ObjectId, Rigid)> = changes
        .iter()
        .filter_map(|c| match c {
            Change::Insert(o) if tops.contains(&o.id) => Some((o.id, p3::placement(o))),
            _ => None,
        })
        .collect();
    let device = frames
        .iter()
        .find(|(i, _)| *i == id)
        .map_or(Rigid::IDENTITY, |(_, t)| *t);
    for c in &mut changes {
        let Change::Insert(o) = c else { continue };
        if let Some((_, t)) = frames.iter().find(|(i, _)| *i == o.id && o.id != id) {
            o.parent = Some(id);
            p3::put(o, &device.inverse().then_inner(t));
        }
    }
    Ok((id, changes))
}

/// The changes standing enclosure `body` free below `parent`, the front left corner of its
/// base at `at` there (P3D-042); its first item is the enclosure.
pub(crate) fn stand_body(
    doc: &Document,
    parent: ObjectId,
    body: &Body,
    at: &Rigid,
) -> Result<Vec<Change>, String> {
    let (_, mut placed) = place_body(doc, parent, body, at)?;
    mark_corner(&mut placed, at);
    Ok(placed)
}

/// Notes on each item of a drawing where its corner is, `corner` seen from what it is placed
/// below; parents come first.
fn mark_corner(placed: &mut [Change], corner: &Rigid) {
    let mut above: std::collections::HashMap<ObjectId, Rigid> = Default::default();
    for c in placed {
        let Change::Insert(o) = c else { continue };
        if !p3::is_item(o) {
            continue;
        }
        let from = o.parent.and_then(|p| above.get(&p)).copied();
        let t = from
            .unwrap_or(Rigid::IDENTITY)
            .then_inner(&p3::placement(o));
        above.insert(o.id, t);
        p3::put_corner(o, &t.inverse().then_inner(corner));
    }
}

/// Places devices `devices` on mounting surface `surface` one after another from `start`
/// (surface coordinates, the first device's bottom left) to the right, `gap` apart
/// (P3D-006, P3D-013), each a cuboid of its size (P3D-018).
#[cfg(test)]
pub fn place_devices(
    doc: &Document,
    surface: &Object,
    start: (f64, f64),
    devices: &[ToPlace],
    (gap, reference): (f64, m3::DistanceReference),
    store: &mut Store<'_>,
) -> Result<(Vec<ObjectId>, Vec<Change>), String> {
    let sizes: Vec<_> = devices.iter().map(|d| d.footprint(doc)).collect();
    let frames = crate::arrange3d::row(
        &sizes,
        start,
        &crate::arrange3d::Arrangement {
            distance: gap,
            reference,
            ..Default::default()
        },
    );
    place_devices_at(doc, surface, devices, &frames, store)
}

/// Places each of `devices` on mounting surface `surface` with its lower left at the frame of
/// the same number, in the surface's coordinates (P3D-013: turned and in any placing mode).
pub fn place_devices_at(
    doc: &Document,
    surface: &Object,
    devices: &[ToPlace],
    frames: &[Rigid],
    store: &mut Store<'_>,
) -> Result<(Vec<ObjectId>, Vec<Change>), String> {
    if lg::kind(surface) != Some(Kind::MountingSurface) {
        return Err("Select a mounting surface to place on".into());
    }
    if devices.is_empty() {
        return Err("Select the devices to place".into());
    }
    let parent = surface
        .parent
        .ok_or("The mounting surface is not on an item")?;
    let mut ids = Vec::new();
    let mut changes = Vec::new();
    for (d, at) in devices.iter().zip(frames) {
        let (w, h, depth) = d.size;
        if w <= 0.0 || h <= 0.0 || depth <= 0.0 {
            return Err("Enter a width, height and depth for the device".into());
        }
        // P3D-020: nothing is placed in a locked area.
        let (lo, hi) = crate::arrange3d::rect_of(at, (w, h));
        if crate::collision3d::in_locked_area(doc, surface.id, lo, (hi.0 - lo.0, hi.1 - lo.1)) {
            return Err("The device would lie in a locked area of the mounting surface".into());
        }
        let f = doc
            .get(d.unit.function)
            .ok_or("the device no longer exists")?;
        let name = f.text(crate::identifier::Block::Device.key());
        let definition = f.text(function::DEFINITION_KEY);
        let (id, mut placed) = if let Some(body) = &d.body {
            place_body(doc, parent, body, &p3::placement(surface).then_inner(at))?
        } else {
            let frame = p3::placement(surface).then_inner(at);
            let hash = store(&Model::cuboid(v3(0.0, 0.0, 0.0), v3(w, h, depth)))?;
            let o = p3::new_item(parent, name, &hash, &frame, definition);
            let id = o.id;
            let logic = device_logic(id, d.size);
            let mut placed: Vec<Change> = std::iter::once(o)
                .chain(logic)
                .map(Change::Insert)
                .collect();
            if let Some(part) = d.unit.part(doc) {
                let equipment = crate::catalogue3d::fit(doc, part, &placed, d.size, store)?;
                placed.extend(equipment);
            }
            (id, placed)
        };
        for c in &mut placed {
            let Change::Insert(o) = c else { continue };
            if o.id != id {
                continue;
            }
            for (key, text) in [(p3::NAME_KEY, name), (function::DEFINITION_KEY, definition)] {
                o.props.insert_raw(key, 0, Value::Text(text.into()));
            }
            if let Some(part) = d.unit.part.and_then(|p| doc.get(p)) {
                use crate::parts::{NUMBER_KEY, VARIANT_KEY};
                for (key, of) in p3::OWN_PART_KEYS.iter().zip([NUMBER_KEY, VARIANT_KEY]) {
                    let text = Value::Text(part.text(of).into());
                    o.props.insert_raw(key, 0, text);
                }
            }
            if let Some(p) = &d.pattern {
                let key = crate::drilling::USED_PATTERN_KEY;
                o.props.insert_raw(key, 0, Value::Text(p.clone()));
            }
            // Its device tag is the device's, not one the macro was saved with.
            for b in DEVICE_BLOCKS {
                o.props.remove(b.key(), 0);
                if let Some(v) = f.get(b.key()) {
                    o.props.insert_raw(b.key(), 0, v.clone());
                }
            }
        }
        mark_corner(&mut placed, &p3::placement(surface).then_inner(at));
        changes.append(&mut placed);
        ids.push(id);
    }
    Ok((ids, changes))
}

/// The items below device `o` that draw it, with their transforms relative to it: those
/// that share its corner, not what was mounted on them later.
pub(crate) fn drawing_of(doc: &Document, o: &Object) -> Vec<(ObjectId, Rigid)> {
    let mut out = vec![(o.id, Rigid::IDENTITY)];
    let Some(corner) = p3::corner(o) else {
        return out;
    };
    let near = |a: &Rigid, b: &Rigid| {
        [v3(0.0, 0.0, 0.0), v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0)]
            .iter()
            .all(|p| (a.apply(*p) - b.apply(*p)).length() < 1e-6)
    };
    let mut k = 0;
    while let Some((id, t)) = out.get(k).copied() {
        k += 1;
        for c in doc.children(id).filter(|c| p3::is_item(c)) {
            let at = t.then_inner(&p3::placement(c));
            if p3::corner(c).is_some_and(|own| near(&at.then_inner(&own), &corner)) {
                out.push((c.id, at));
            }
        }
    }
    out
}

/// Update part placement (P3D-041): device `id` drawn anew as `to` says, on the corner it
/// stands on. What is mounted on it keeps its place, and it keeps its own properties.
/// Read-only sizes: commit as a system change.
pub fn update_placement(
    doc: &Document,
    id: ObjectId,
    to: &ToPlace,
    store: &mut Store<'_>,
) -> Result<Vec<Change>, String> {
    let o = doc
        .get(id)
        .filter(|o| p3::is_item(o))
        .ok_or("Select a 3D placement")?;
    let from_macro = !o.text(crate::macros::INSTANCE_KEY).is_empty();
    let corner = match p3::corner(o) {
        Some(c) => c,
        // A cuboid starts at its corner.
        None if !from_macro => Rigid::IDENTITY,
        None => return Err("The device was placed without its corner: place it again".into()),
    };
    let was = p3::placement(o);
    let corner = was.then_inner(&corner);
    let surface = o
        .parent
        .and_then(|p| crate::arrange3d::carrier_at(doc, p, corner.translation))
        .ok_or("The device does not stand on a mounting surface")?;
    let at = p3::placement(surface).inverse().then_inner(&corner);
    let (ids, placed) = place_devices_at(doc, surface, std::slice::from_ref(to), &[at], store)?;
    let new = ids[0];
    let device = placed
        .iter()
        .find_map(|c| match c {
            Change::Insert(n) if n.id == new => Some(n),
            _ => None,
        })
        .ok_or("the device is not placed")?;
    let now = p3::placement(device);

    let mut out = Vec::new();
    let drawing = drawing_of(doc, o);
    let old: Vec<ObjectId> = drawing.iter().map(|(id, _)| *id).collect();
    for (item, t) in &drawing {
        for c in doc.children(*item) {
            if old.contains(&c.id) {
                continue;
            }
            // The logic of a macro is the macro's; on a cuboid all but its two is the user's.
            let drawn = match lg::kind(c) {
                Some(Kind::PlacementArea | Kind::MountingSurface) => true,
                Some(_) => from_macro,
                None => false,
            };
            if drawn {
                out.extend(crate::command::remove_subtree(doc, c.id));
            } else if p3::is_item(c) || lg::kind(c).is_some() {
                out.push(Change::SetParent {
                    id: c.id,
                    parent: Some(id),
                });
                let kept = was.then_inner(t).then_inner(&p3::placement(c));
                out.extend(p3::set_placement(c.id, &now.inverse().then_inner(&kept)));
            }
        }
    }
    out.extend(old.iter().skip(1).rev().map(|id| Change::Remove(*id)));
    out.extend(p3::set_placement(id, &now));
    for key in [
        p3::MODEL_KEY,
        p3::CORNER_KEY,
        crate::macros::INSTANCE_KEY,
        crate::macros::SOURCE_FILE_KEY,
    ] {
        out.push(Change::SetProp {
            id,
            key: key.into(),
            slot: 0,
            value: device.get(key).cloned(),
        });
    }
    out.extend(placed.into_iter().filter_map(|c| match c {
        Change::Insert(n) if n.id == new => None,
        Change::Insert(mut n) => {
            if n.parent == Some(new) {
                n.parent = Some(id);
            }
            Some(Change::Insert(n))
        }
        c => Some(c),
    }));
    Ok(out)
}

/// Update main elements (P3D-041): the parts given to the 3D placements of layout spaces
/// `spaces` go to the main functions on the pages that have the same full device tag, in
/// place of theirs. The placements give theirs up, since they show their device's from then
/// on ([`p3::part_holder`]) and the lists would count both. Refused for a protected device.
pub fn update_main_elements(doc: &Document, spaces: &[ObjectId]) -> Result<Vec<Change>, String> {
    use crate::part_reference as pr;
    let mut rows: Vec<(ObjectId, Vec<pr::Row>)> = Vec::new();
    let mut out = Vec::new();
    let items = spaces.iter().flat_map(|s| p3::items_in(doc, *s));
    for o in items.filter(|o| is_mounted(doc, o)) {
        let own = pr::rows(doc, o.id);
        let Some(main) = main_on_page(doc, o).filter(|_| !own.is_empty()) else {
            continue;
        };
        out.extend(
            pr::references(doc, o.id)
                .iter()
                .map(|r| Change::Remove(r.id)),
        );
        match rows.iter_mut().find(|(id, _)| *id == main) {
            None => rows.push((main, own)),
            Some((_, all)) => {
                for r in own {
                    let same = |x: &&mut pr::Row| x.number == r.number && x.variant == r.variant;
                    match all.iter_mut().find(same) {
                        Some(x) => x.count += r.count,
                        None => all.push(r),
                    }
                }
            }
        }
    }
    for (main, rows) in rows {
        out.extend(pr::set_rows(doc, main, &rows)?);
    }
    Ok(out)
}

/// Whether item `o` stands on another one, not free in the layout space.
fn is_mounted(doc: &Document, o: &Object) -> bool {
    o.parent.and_then(|p| doc.get(p)).is_some_and(p3::is_item)
}

/// The main function on a page with the full device tag of 3D item `o`.
fn main_on_page(doc: &Document, o: &Object) -> Option<ObjectId> {
    let tag = o.text(crate::identifier::Block::Device.key());
    if tag.is_empty() {
        return None;
    }
    function::with_identifier(doc, tag)
        .into_iter()
        .filter(|f| function::Function(f).is_main() && crate::find::page_of(doc, f).is_some())
        .find(|f| {
            DEVICE_BLOCKS
                .iter()
                .all(|b| f.text(b.key()) == o.text(b.key()))
        })
        .map(|f| f.id)
}

/// The navigator's label of item `o` (P3D-003): its designation after the nearest grouping
/// sign, so a mounting panel's "MP<n>" prefixes everything beneath it.
pub fn label(doc: &Document, o: &Object) -> String {
    let name = o.text(p3::NAME_KEY);
    match m3::groupings(doc, o).into_iter().next() {
        Some(sign) if name.is_empty() => sign,
        Some(sign) => format!("{sign} {name}"),
        None => name.to_string(),
    }
}

/// What the names of items in the navigators and dialogs hold besides the designation
/// (P3D-003, Configure representation), as (key, label).
pub const REPRESENTATION: [(&str, &str); 5] = [
    ("sign", "Grouping sign"),
    ("description", "Item description"),
    ("device_tag", "Device tag"),
    ("part_number", "Part number"),
    ("item_number", "Item number"),
];

/// The name of item `o` with what is ticked in `shown`, the keys of [`REPRESENTATION`]
/// (P3D-003): the grouping sign before its designation, the others after it.
pub fn shown_label(
    doc: &Document,
    o: &Object,
    shown: &[&str],
    c: &crate::device_tag::Completion,
) -> String {
    let on = |key: &str| shown.contains(&key);
    let mut parts = vec![if on("sign") {
        label(doc, o)
    } else {
        o.text(p3::NAME_KEY).to_string()
    }];
    if on("description") {
        parts.push(o.text(crate::function::FUNCTION_TEXT_KEY).to_string());
    }
    if on("device_tag") {
        parts.push(crate::function::Function(o).device_key(c));
    }
    if on("part_number") {
        parts.extend(
            crate::part_reference::references(doc, p3::part_holder(doc, o).id)
                .iter()
                .map(|r| r.text(crate::part_reference::NUMBER_KEY).to_string()),
        );
    }
    if on("item_number") {
        parts.push(o.text(crate::collision3d::LEGEND_KEY).to_string());
    }
    parts.retain(|p| !p.is_empty());
    parts.join(", ")
}

/// The items of layout space `space` with function definition `definition` and all that is
/// mounted on them (P3D-004: Show > Only mounting panels, Only doors).
pub fn with_definition(
    doc: &Document,
    space: ObjectId,
    definition: &str,
) -> std::collections::HashSet<ObjectId> {
    p3::items_in(doc, space)
        .into_iter()
        .filter(|o| o.text(crate::function::DEFINITION_KEY) == definition)
        .flat_map(|o| doc.subtree(o.id))
        .collect()
}

/// Whether item `o` is hidden, itself or through an item it is mounted on (P3D-004).
pub fn hidden(doc: &Document, o: &Object) -> bool {
    let mut at = Some(o);
    let mut depth = 0;
    while let Some(x) = at.filter(|_| depth < 256) {
        if matches!(x.get(HIDDEN_KEY), Some(Value::Bool(true))) {
            return true;
        }
        at = x.parent.and_then(|p| doc.get(p)).filter(|p| p3::is_item(p));
        depth += 1;
    }
    false
}

/// Hide (P3D-004): items `ids`, or with a layout space every item in it.
pub fn hide(doc: &Document, ids: &[ObjectId]) -> Vec<Change> {
    let mut targets = Vec::new();
    for id in ids {
        match doc.get(*id) {
            Some(o) if o.class == crate::layout_space::CLASS => {
                targets.extend(p3::items_in(doc, *id).iter().map(|i| i.id));
            }
            Some(o) if p3::is_item(o) => targets.push(*id),
            _ => {}
        }
    }
    targets
        .into_iter()
        .map(|id| Change::set(id, HIDDEN_KEY, Value::Bool(true)))
        .collect()
}

/// Show > Selection (P3D-004): node `id` and everything below it shown again.
pub fn show_selection(doc: &Document, id: ObjectId) -> Vec<Change> {
    let mut ids = vec![id];
    let mut k = 0;
    while k < ids.len() {
        ids.extend(
            doc.children(ids[k])
                .filter(|c| p3::is_item(c))
                .map(|c| c.id),
        );
        k += 1;
    }
    ids.into_iter()
        .filter(|i| doc.get(*i).is_some_and(|o| o.get(HIDDEN_KEY).is_some()))
        .map(|i| Change::SetProp {
            id: i,
            key: HIDDEN_KEY.into(),
            slot: 0,
            value: None,
        })
        .collect()
}

/// Delete (P3D-004): item `id` with everything beneath it, children first.
pub fn delete_with_subordinates(doc: &Document, id: ObjectId) -> Vec<Change> {
    crate::command::remove_subtree(doc, id)
}

// --- Busbar systems (P3D-017) ---------------------------------------------------------

/// A busbar system's geometry: poles, their spacing and profile, the supports' depth.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Busbars {
    pub poles: u32,
    pub length: f64,
    /// From pole centre to pole centre (mm).
    pub spacing: f64,
    /// A pole's width and thickness (mm).
    pub profile: (f64, f64),
    /// How far the supports hold the poles off the surface (mm).
    pub support_height: f64,
}

/// A busbar support's (holder's) width along the bars (mm).
pub const SUPPORT_WIDTH: f64 = 20.0;

fn support_model(b: &Busbars) -> Model {
    let across = b.spacing * f64::from(b.poles.saturating_sub(1)) + b.profile.0 + 20.0;
    Model::cuboid(
        v3(0.0, 0.0, 0.0),
        v3(SUPPORT_WIDTH, across, b.support_height),
    )
}

/// `count` supports evenly along the length, the first and last at the ends: their starts.
pub fn even_supports(b: &Busbars, count: u32) -> Vec<f64> {
    (0..count)
        .map(|k| {
            if count <= 1 {
                (b.length - SUPPORT_WIDTH) / 2.0
            } else {
                (b.length - SUPPORT_WIDTH) * f64::from(k) / f64::from(count - 1)
            }
        })
        .collect()
}

fn support_frames(b: &Busbars, starts: &[f64]) -> Vec<Rigid> {
    starts
        .iter()
        .map(|x| Rigid {
            translation: v3(*x, -10.0 - b.profile.0 / 2.0, 0.0),
            rotation: Quat::IDENTITY,
        })
        .collect()
}

fn support(system: ObjectId, frame: &Rigid, hash: &str) -> Object {
    let mut o = p3::new_item(system, "Support", hash, frame, SUPPORT_DEFINITION);
    o.props
        .insert_raw(BUSBAR_ROLE_KEY, 0, Value::Text("support".into()));
    o
}

/// A busbar system (P3D-017) on mounting surface `surface` at `start` (surface coordinates,
/// the first pole's start): its poles and `supports` supports in one step, each pole a
/// mounting surface of its own for devices.
pub fn busbar_system(
    surface: &Object,
    start: (f64, f64),
    b: &Busbars,
    supports: u32,
    store: &mut Store<'_>,
) -> Result<(ObjectId, Vec<Change>), String> {
    busbar_system_with(surface, (start, 0.0), b, &even_supports(b, supports), store)
}

/// [`busbar_system`] with its supports starting at `supports` along the bars (ECM-062: holders
/// at offsets from the ends, the rest evenly between), turned by `angle` about its start.
pub fn busbar_system_with(
    surface: &Object,
    (start, angle): ((f64, f64), f64),
    b: &Busbars,
    supports: &[f64],
    store: &mut Store<'_>,
) -> Result<(ObjectId, Vec<Change>), String> {
    if lg::kind(surface) != Some(Kind::MountingSurface) {
        return Err("Place busbar systems on a mounting surface".into());
    }
    if b.poles == 0 || b.length <= 0.0 || b.profile.0 <= 0.0 || b.profile.1 <= 0.0 {
        return Err(
            "The busbar system cannot be computed: poles, length and profile are missing".into(),
        );
    }
    let parent = surface
        .parent
        .ok_or("The mounting surface is not on an item")?;
    let frame = p3::placement(surface).then_inner(&Rigid {
        translation: v3(start.0, start.1, 0.0),
        rotation: Quat::axis_angle(v3(0.0, 0.0, 1.0), angle),
    });
    let mut system = p3::new_item(
        parent,
        "Busbar system",
        "",
        &frame,
        BUSBAR_SYSTEM_DEFINITION,
    );
    for (k, v) in BUSBAR_KEYS.iter().zip([
        f64::from(b.poles),
        b.length,
        b.spacing,
        b.profile.0,
        b.profile.1,
        b.support_height,
    ]) {
        system.props.insert_raw(k, 0, Value::Dec(v));
    }
    let sid = system.id;
    let mut changes = vec![Change::Insert(system)];
    let pole_model = Model::cuboid(v3(0.0, 0.0, 0.0), v3(b.length, b.profile.0, b.profile.1));
    let pole_hash = store(&pole_model)?;
    for k in 0..b.poles {
        let y = b.spacing * f64::from(k) - b.profile.0 / 2.0;
        let t = Rigid {
            translation: v3(0.0, y, b.support_height),
            rotation: Quat::IDENTITY,
        };
        let mut pole = p3::new_item(
            sid,
            &format!("L{}", k + 1),
            &pole_hash,
            &t,
            BUSBAR_DEFINITION,
        );
        pole.props
            .insert_raw(BUSBAR_ROLE_KEY, 0, Value::Text("pole".into()));
        pole.props
            .insert_raw(m3::LENGTH_KEY, 0, Value::Dec(b.length));
        let pid = pole.id;
        changes.push(Change::Insert(pole));
        // Devices go onto the poles (P3D-017).
        changes.push(Change::Insert(lg::mounting_surface(
            pid,
            "Top",
            &Rigid {
                translation: v3(0.0, 0.0, b.profile.1),
                rotation: Quat::IDENTITY,
            },
            &[
                (0.0, 0.0),
                (b.length, 0.0),
                (b.length, b.profile.0),
                (0.0, b.profile.0),
            ],
        )));
    }
    let support_hash = store(&support_model(b))?;
    for f in support_frames(b, supports) {
        changes.push(Change::Insert(support(sid, &f, &support_hash)));
    }
    Ok((sid, changes))
}

/// The geometry busbar system `o` was placed with.
pub fn busbars_of(o: &Object) -> Option<Busbars> {
    let [poles, length, spacing, w, t, h] = BUSBAR_KEYS.map(|k| number(o, k));
    Some(Busbars {
        poles: poles? as u32,
        length: length?,
        spacing: spacing?,
        profile: (w?, t?),
        support_height: h?,
    })
}

/// The supports of busbar system `system`.
pub fn supports(doc: &Document, system: ObjectId) -> Vec<&Object> {
    doc.children(system)
        .filter(|o| o.text(BUSBAR_ROLE_KEY) == "support")
        .collect()
}

/// Changes busbar system `system` to `count` supports (P3D-017: also none), the poles and
/// everything on them kept.
pub fn set_supports(
    doc: &Document,
    system: ObjectId,
    count: u32,
    store: &mut Store<'_>,
) -> Result<Vec<Change>, String> {
    let b = &doc
        .get(system)
        .filter(|o| o.text(function::DEFINITION_KEY) == BUSBAR_SYSTEM_DEFINITION)
        .and_then(busbars_of)
        .ok_or("Select a busbar system")?;
    let mut changes: Vec<Change> = supports(doc, system)
        .iter()
        .flat_map(|o| delete_with_subordinates(doc, o.id))
        .collect();
    let hash = store(&support_model(b))?;
    for f in support_frames(b, &even_supports(b, count)) {
        changes.push(Change::Insert(support(system, &f, &hash)));
    }
    Ok(changes)
}

// --- Mechanical devices (FUN-015) -----------------------------------------------------

/// Whether function `o` is of the mechanics discipline.
pub fn is_mechanical(o: &Object) -> bool {
    o.class == function::CLASS && o.text(function::DEFINITION_KEY).starts_with("mechanics/")
}

/// Deleting function `id` (FUN-015): an unplaced mechanical function takes its whole device
/// with it, the device acting as a group; any other function goes alone.
pub fn delete_function(
    doc: &Document,
    id: ObjectId,
    c: &crate::device_tag::Completion,
) -> Vec<Change> {
    let Some(o) = doc.get(id) else {
        return Vec::new();
    };
    if !is_mechanical(o) || Function(o).is_placed(doc) {
        return vec![Change::Remove(id)];
    }
    let key = Function(o).device_key(c);
    let mut ids: Vec<ObjectId> = if key.is_empty() {
        vec![id]
    } else {
        doc.of_class(function::CLASS)
            .filter(|f| is_mechanical(f) && Function(f).device_key(c) == key)
            .map(|f| f.id)
            .collect()
    };
    ids.sort();
    ids.dedup();
    ids.into_iter()
        .flat_map(|i| delete_with_subordinates(doc, i))
        .collect()
}

// --- The layout space navigator's entries (P3D-003) --------------------------------------

/// What an entry of the layout space navigator is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entry {
    /// An enclosure or its body.
    Enclosure,
    FrameProfile,
    WallPanel,
    Door,
    MountingPanel,
    /// Mounting, C and user-defined rails and wiring combs.
    Rail,
    WireDuct,
    PartPlacement,
    /// Where nothing may be placed, and where no holes may be made (P3D-020, P3D-021).
    LockedArea,
    LockedForCutouts,
    Cutout,
    WiringCutout,
    Logic(Kind),
}

impl Entry {
    pub fn of(o: &Object) -> Entry {
        use m3::LengthKind;
        if let Some(k) = lg::kind(o) {
            return Entry::Logic(k);
        }
        if o.class == crate::drilling::CUTOUT_CLASS {
            return Entry::Cutout;
        }
        if o.class == crate::routing_aids3d::CUTOUT_CLASS {
            return Entry::WiringCutout;
        }
        if o.class == crate::collision3d::LOCKED_CLASS {
            return if crate::drilling::restricts_cutouts(o) {
                Entry::LockedForCutouts
            } else {
                Entry::LockedArea
            };
        }
        let length = o.text(m3::LENGTH_KIND_KEY);
        if let Some(k) = LengthKind::ALL.into_iter().find(|k| k.key() == length) {
            return match k {
                LengthKind::WireDuct => Entry::WireDuct,
                LengthKind::MountingRail
                | LengthKind::CRail
                | LengthKind::UserRail
                | LengthKind::WiringComb => Entry::Rail,
            };
        }
        match o.text(function::DEFINITION_KEY) {
            m3::ENCLOSURE_DEFINITION | m3::BODY_DEFINITION => Entry::Enclosure,
            FRAME_PROFILE_DEFINITION => Entry::FrameProfile,
            m3::WALL_PANEL_DEFINITION => Entry::WallPanel,
            m3::DOOR_DEFINITION => Entry::Door,
            m3::MOUNTING_PANEL_DEFINITION => Entry::MountingPanel,
            _ => Entry::PartPlacement,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Entry::Enclosure => "Enclosure",
            Entry::FrameProfile => "Frame profile",
            Entry::WallPanel => "Wall panel",
            Entry::Door => "Door",
            Entry::MountingPanel => "Mounting panel",
            Entry::Rail => "Rail",
            Entry::WireDuct => "Wire duct",
            Entry::PartPlacement => "Part placement",
            Entry::LockedArea => "Locked area",
            Entry::LockedForCutouts => "Locked area for cut-outs",
            Entry::Cutout => "Cut-out",
            Entry::WiringCutout => "Wiring cut-out",
            Entry::Logic(k) => k.label(),
        }
    }
}

/// The locked areas and cut-outs of mounting surface `surface`, as the navigator lists them:
/// what they are with their size and place on the surface, a comb's wiring cut-out with its
/// device tag.
pub fn on_surface(doc: &Document, surface: ObjectId) -> Vec<(&Object, Entry, String)> {
    let mut out: Vec<(&Object, Entry, String)> = doc
        .children(surface)
        .filter_map(|o| {
            if o.class == crate::routing_aids3d::CUTOUT_CLASS {
                let size = crate::routing_aids3d::Cuboid::of(o)?.size;
                let tag = crate::routing_aids3d::tag_of(doc, o).unwrap_or_default();
                let text = format!("{tag} {} × {} mm", size.x, size.y);
                return Some((o, Entry::of(o), text.trim_start().to_string()));
            }
            let (size, x, y) = if let Some([x, y, w, h]) = crate::collision3d::rect(o) {
                (format!("{w} × {h}"), x, y)
            } else {
                let (c, _) = crate::drilling::cutout_of(o)?;
                // Two at most: a rectangle's third one is the radius of its corners.
                let sizes: Vec<String> = c
                    .dimensions
                    .iter()
                    .take(c.kind.dimensions().len().min(2))
                    .map(f64::to_string)
                    .collect();
                let size = sizes.join(" × ");
                (size, c.at.0, c.at.1)
            };
            // Placed with the mouse, a coordinate has more digits than anyone reads.
            let [x, y] = [x, y].map(|c| (c * 100.0).round() / 100.0);
            Some((o, Entry::of(o), format!("{size} mm (X {x}, Y {y})")))
        })
        .collect();
    out.sort_by_key(|(o, _, _)| o.id);
    out
}

// --- The 3D mounting layout navigator (P3D-006) ------------------------------------------

/// A device of the 3D mounting layout navigator.
#[derive(Debug, Clone, PartialEq)]
pub struct Mounted {
    /// The function that stands for it: its main function, else another one of the project;
    /// its first 3D item when it has nothing else.
    pub id: ObjectId,
    /// The full device tag; empty for a part without one.
    pub tag: String,
    /// What it is called below its structure: `-K1`, for a part without a tag its item and
    /// part number.
    pub name: String,
    /// All its functions, 3D items included.
    pub functions: Vec<ObjectId>,
    /// Its 3D items.
    pub items: Vec<ObjectId>,
    /// What is placed for it, and whether that stands in a layout space: the device alone,
    /// the parts of an assembly placed separately (PART-023), and each other unplaced
    /// mechanical function with a part (FUN-015).
    pub units: Vec<(Unit, bool)>,
    /// Whether one of its functions stands on a page of the schematic.
    pub in_schematic: bool,
}

impl Mounted {
    /// Whether Place puts something of it into a layout space: not all of it is in one yet.
    pub fn to_place(&self) -> bool {
        self.units.iter().any(|(_, placed)| !placed)
    }

    /// Whether something of it stands in a layout space.
    pub fn is_placed(&self) -> bool {
        !self.items.is_empty()
    }
}

/// The devices of one structure, `=A1+K1`; an empty name for devices without structure
/// identifiers, `None` for parts without a device tag.
#[derive(Debug, Clone, PartialEq)]
pub struct MountedGroup {
    pub name: Option<String>,
    pub devices: Vec<Mounted>,
}

/// What is placed for a device whose functions outside the layout spaces are `others` and
/// whose items are `items`, `first` standing for it.
fn units(
    doc: &Document,
    first: &Object,
    others: &[&Object],
    items: &[&Object],
) -> Vec<(Unit, bool)> {
    // FUN-015: mechanical functions not placed yet act as a group.
    let grouped = others.iter().filter(|o| {
        o.id != first.id
            && is_mechanical(o)
            && !Function(o).is_placed(doc)
            && !crate::part_reference::references(doc, o.id).is_empty()
    });
    let functions: Vec<&Object> = std::iter::once(&first).chain(grouped).copied().collect();
    let mut units: Vec<Unit> = Vec::new();
    for f in &functions {
        let part = p3::part_of(doc, f);
        let parts = part.map_or(Vec::new(), |p| {
            crate::part_structure::placed_separately(doc, p)
        });
        if parts.is_empty() {
            units.push(Unit {
                function: f.id,
                part: part.map(|p| p.id).filter(|_| functions.len() > 1),
            });
        }
        units.extend(parts.iter().map(|p| Unit {
            function: f.id,
            part: Some(p.id),
        }));
    }
    // An item that stands for no part of its own is the whole device.
    let own = |o: &Object| !o.text(p3::OWN_PART_KEYS[0]).is_empty();
    let whole = items.iter().any(|o| !own(o));
    let mut placed: Vec<ObjectId> = items
        .iter()
        .filter(|o| own(o))
        .filter_map(|o| Some(p3::part_of(doc, o)?.id))
        .collect();
    units
        .into_iter()
        .map(|u| {
            let at = placed.iter().position(|p| Some(*p) == u.part);
            if let Some(at) = at {
                placed.swap_remove(at);
            }
            (u, whole || at.is_some())
        })
        .collect()
}

/// The device tree `tree` as the 3D mounting layout navigator lists it: every device with a
/// tag, and what has a part but no tag.
pub fn mounted(doc: &Document, tree: &[crate::device_tree::StructureRow]) -> Vec<MountedGroup> {
    let device = |d: &crate::device_tree::DeviceRow| {
        let part = d.functions.iter().find_map(|f| {
            crate::part_reference::references(doc, f.id)
                .into_iter()
                .next()
        });
        if d.tag.is_empty() && part.is_none() {
            return None;
        }
        let objects: Vec<&Object> = d.functions.iter().filter_map(|f| doc.get(f.id)).collect();
        let (items, others): (Vec<&Object>, Vec<&Object>) =
            objects.iter().partition(|o| p3::is_item(o));
        // An item mounted on another one of the device goes with that one.
        let own: std::collections::HashSet<ObjectId> = items.iter().map(|o| o.id).collect();
        let first = others.first().or(items.first())?;
        let name = if d.tag.is_empty() {
            let number = part.map_or("", |r| r.text(crate::part_reference::NUMBER_KEY));
            if p3::is_item(first) {
                format!("{} {number}", label(doc, first))
            } else {
                format!("{} {number}", d.functions[0].label)
            }
        } else {
            d.name.clone()
        };
        let items: Vec<&Object> = items
            .iter()
            .copied()
            .filter(|o| o.parent.is_none_or(|p| !own.contains(&p)))
            .collect();
        Some(Mounted {
            id: first.id,
            tag: d.tag.clone(),
            name,
            functions: objects.iter().map(|o| o.id).collect(),
            items: items.iter().map(|o| o.id).collect(),
            units: units(doc, first, &others, &items),
            in_schematic: others
                .iter()
                .any(|o| Function(o).is_placed(doc) && !crate::panel_layout::is_placement(o)),
        })
    };
    tree.iter()
        .map(|s| MountedGroup {
            name: s.name.clone(),
            devices: s.devices.iter().filter_map(device).collect(),
        })
        .filter(|g| !g.devices.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::identifier::Block;
    use crate::layout_space;
    use crate::props::{PropertyRegistry, class};

    fn project() -> (Session, ObjectId, ObjectId) {
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let (space, c) = layout_space::create(&s.doc, root_id, "1", "").unwrap();
        s.commit("ls", vec![c]).unwrap();
        (s, root_id, space)
    }

    fn store() -> impl FnMut(&Model) -> Result<String, String> {
        let mut n = 0;
        move |_m: &Model| {
            n += 1;
            Ok(format!("{n:064x}"))
        }
    }

    fn panel(s: &mut Session, space: ObjectId, st: &mut Store<'_>) -> (ObjectId, ObjectId) {
        let (p, c) = m3::mounting_panel(
            &s.doc,
            &[],
            space,
            &Rigid::IDENTITY,
            (600.0, 800.0, 3.0),
            st,
        )
        .unwrap();
        s.commit("panel", c).unwrap();
        let surface = lg::of_item(&s.doc, p)
            .into_iter()
            .find(|o| lg::kind(o) == Some(Kind::MountingSurface))
            .unwrap()
            .id;
        (p, surface)
    }

    /// An unplaced function with device tag `dt` and definition `def` under the project.
    fn function(s: &mut Session, root: ObjectId, dt: &str, def: &str) -> ObjectId {
        let mut f = Object::new(function::CLASS);
        f.parent = Some(root);
        f.props
            .insert_raw(Block::Device.key(), 0, Value::Text(dt.into()));
        f.props
            .insert_raw(function::DEFINITION_KEY, 0, Value::Text(def.into()));
        let id = f.id;
        s.commit_system("f", vec![Change::Insert(f)]).unwrap();
        id
    }

    #[test]
    fn main_functions_take_the_parts_given_to_their_3d_placements() {
        // P3D-041.
        use crate::part_reference as pr;
        let (mut s, root, space) = project();
        let mut st = store();
        let (_, surface) = panel(&mut s, space, &mut st);
        let mut page = Object::new(class::PAGE);
        page.parent = Some(root);
        let on_page = page.id;
        s.commit_system("page", vec![Change::Insert(page)]).unwrap();
        let definition = crate::panel_layout::PLACEMENT;
        let drawn = function(&mut s, on_page, "K1", definition);
        let undrawn = function(&mut s, root, "K2", definition);
        for id in [drawn, undrawn] {
            let main = Change::set(id, function::MAIN_KEY, Value::Bool(true));
            s.commit_system("main", vec![main]).unwrap();
        }
        let old = pr::set_rows(&s.doc, drawn, &[pr::Row::new("OLD", "")]).unwrap();
        s.commit("old", old).unwrap();
        let devices = [drawn, undrawn].map(|function| ToPlace {
            unit: function.into(),
            size: (40.0, 60.0, 50.0),
            body: None,
            pattern: None,
        });
        let on = s.doc.get(surface).unwrap();
        let gap = (10.0, m3::DistanceReference::Edges);
        let (ids, c) = place_devices(&s.doc, on, (50.0, 50.0), &devices, gap, &mut st).unwrap();
        s.commit("place", c).unwrap();
        assert!(update_main_elements(&s.doc, &[space]).unwrap().is_empty());
        for id in &ids {
            let c = pr::new_references(*id, &[pr::Row::new("NEW", "")]).unwrap();
            s.commit("part", c).unwrap();
        }
        let c = update_main_elements(&s.doc, &[space]).unwrap();
        s.commit("update", c).unwrap();
        let parts = |id: ObjectId| -> Vec<(String, i64)> {
            let rows = pr::rows(&s.doc, id).into_iter();
            rows.map(|r| (r.number, r.count)).collect()
        };
        assert_eq!(parts(drawn), [("NEW".to_string(), 1)]);
        assert!(parts(ids[0]).is_empty(), "shown from its device");
        assert_eq!(
            p3::part_holder(&s.doc, s.doc.get(ids[0]).unwrap()).id,
            drawn
        );
        // Not drawn on a page: left as it is.
        assert!(parts(undrawn).is_empty());
        assert_eq!(parts(ids[1]).len(), 1);
    }

    #[test]
    fn three_devices_are_placed_one_after_another() {
        // P3D-006 AC; P3D-018 AC: a device without dimensions is a cuboid of typed values.
        let (mut s, root, space) = project();
        let mut st = store();
        let (_, surface) = panel(&mut s, space, &mut st);
        let fs: Vec<ObjectId> = ["-K1", "-K2", "-K3"]
            .iter()
            .map(|dt| function(&mut s, root, dt, crate::panel_layout::PLACEMENT))
            .collect();
        assert_eq!(
            part_dimensions(&s.doc, fs[0]),
            None,
            "the Dimensions dialog asks"
        );
        // Not for every part: each definition named is one there is.
        let known = crate::function_definitions::library();
        assert!(ASKED_MECHANICS.iter().all(|k| known.get(k).is_some()));
        let panel = "mechanics/system_accessories/housings/mounting_panel/mounting_panel";
        assert!(asks_dimensions(crate::panel_layout::PLACEMENT) && !asks_dimensions(panel));
        let devices: Vec<ToPlace> = fs
            .iter()
            .map(|f| ToPlace {
                unit: (*f).into(),
                size: (45.0, 90.0, 70.0),
                body: None,
                pattern: None,
            })
            .collect();
        let (ids, c) = place_devices(
            &s.doc,
            s.doc.get(surface).unwrap(),
            (100.0, 400.0),
            &devices,
            (10.0, m3::DistanceReference::Edges),
            &mut st,
        )
        .unwrap();
        s.commit("place", c).unwrap();
        let xs: Vec<f64> = ids
            .iter()
            .map(|i| p3::world(&s.doc, s.doc.get(*i).unwrap()).translation.x)
            .collect();
        assert_eq!(xs, [100.0, 155.0, 210.0]);
        let o = s.doc.get(ids[1]).unwrap();
        assert_eq!(o.text(Block::Device.key()), "-K2", "the same device");
        // Back on the panel's front (z = 3).
        assert!((p3::world(&s.doc, o).translation.z - 3.0).abs() < 1e-9);
        assert_eq!(label(&s.doc, o), "MP1 -K2");
    }

    #[test]
    fn a_panel_with_two_rails_hides_shows_and_deletes_with_its_devices() {
        // P3D-003 AC: layout space > panel > rails with "MP1". P3D-004 AC: deleting the
        // panel removes everything beneath; Show > Selection restores hidden items.
        let (mut s, _, space) = project();
        let mut st = store();
        let (p, surface) = panel(&mut s, space, &mut st);
        let mut rails = Vec::new();
        for y in [200.0, 500.0] {
            let (r, c) = m3::length_item(
                s.doc.get(surface).unwrap(),
                m3::LengthKind::MountingRail,
                (35.0, 7.5),
                ((0.0, y), (500.0, y)),
                m3::LengthHandle::Center,
                &mut st,
            )
            .unwrap();
            s.commit("rail", c).unwrap();
            rails.push(r);
        }
        let labels: Vec<String> = p3::items_in(&s.doc, space)
            .iter()
            .map(|o| label(&s.doc, o))
            .collect();
        assert_eq!(
            labels,
            [
                "MP1 Mounting panel",
                "MP1 Mounting rail",
                "MP1 Mounting rail"
            ]
        );
        assert!(
            rails
                .iter()
                .all(|r| s.doc.get(*r).unwrap().parent == Some(p))
        );
        s.commit("hide", hide(&s.doc, &[space])).unwrap();
        assert!(hidden(&s.doc, s.doc.get(rails[0]).unwrap()));
        s.commit("show", show_selection(&s.doc, p)).unwrap();
        assert!(!hidden(&s.doc, s.doc.get(rails[0]).unwrap()));
        s.commit("delete", delete_with_subordinates(&s.doc, p))
            .unwrap();
        assert!(p3::items_in(&s.doc, space).is_empty());
        assert!(lg::of_item(&s.doc, rails[0]).is_empty());
    }

    #[test]
    fn a_fourth_support_keeps_the_devices_on_the_poles() {
        // P3D-017 AC: a four-pole system with three supports takes a fourth.
        let (mut s, root, space) = project();
        let mut st = store();
        let (_, surface) = panel(&mut s, space, &mut st);
        let b = Busbars {
            poles: 4,
            length: 500.0,
            spacing: 60.0,
            profile: (30.0, 10.0),
            support_height: 40.0,
        };
        let (system, c) =
            busbar_system(s.doc.get(surface).unwrap(), (50.0, 300.0), &b, 3, &mut st).unwrap();
        s.commit("busbars", c).unwrap();
        assert_eq!(supports(&s.doc, system).len(), 3);
        let poles: Vec<ObjectId> = s
            .doc
            .children(system)
            .filter(|o| o.text(BUSBAR_ROLE_KEY) == "pole")
            .map(|o| o.id)
            .collect();
        assert_eq!(poles.len(), 4);
        // A device on the first pole.
        let pole_top = lg::of_item(&s.doc, poles[0])[0].id;
        let f = function(&mut s, root, "-F1", crate::panel_layout::PLACEMENT);
        let (dev, c) = place_devices(
            &s.doc,
            s.doc.get(pole_top).unwrap(),
            (100.0, 0.0),
            &[ToPlace {
                unit: f.into(),
                size: (18.0, 30.0, 60.0),
                body: None,
                pattern: None,
            }],
            (0.0, m3::DistanceReference::Edges),
            &mut st,
        )
        .unwrap();
        s.commit("device", c).unwrap();
        s.commit(
            "supports",
            set_supports(&s.doc, system, 4, &mut st).unwrap(),
        )
        .unwrap();
        assert_eq!(supports(&s.doc, system).len(), 4);
        assert!(s.doc.get(dev[0]).is_some(), "the device stays");
        assert!(s.doc.get(poles[3]).is_some());
        // The poles sit on the supports.
        let z = p3::world(&s.doc, s.doc.get(poles[0]).unwrap())
            .translation
            .z;
        assert!((z - 43.0).abs() < 1e-9, "{z}");
        assert!(
            busbar_system(
                s.doc.get(surface).unwrap(),
                (0.0, 0.0),
                &Busbars { poles: 0, ..b },
                2,
                &mut st
            )
            .is_err()
        );
    }

    #[test]
    fn entries_are_told_apart_and_locked_areas_and_cutouts_listed_on_their_surface() {
        // P3D-003: the kinds the navigator's icons show.
        use crate::drilling as dr;
        for key in [FRAME_PROFILE_DEFINITION, m3::WALL_PANEL_DEFINITION] {
            assert!(crate::function_definitions::library().get(key).is_some());
        }
        let (mut s, _, space) = project();
        let mut hashes = store();
        let (item, front) = panel(&mut s, space, &mut hashes);
        assert_eq!(Entry::of(s.doc.get(item).unwrap()), Entry::MountingPanel);
        let surface = s.doc.get(front).unwrap();
        assert_eq!(Entry::of(surface), Entry::Logic(Kind::MountingSurface));
        let area = crate::collision3d::locked_area(surface, 10.0, 20.0, 100.0, 50.0).unwrap();
        let mut holes = crate::collision3d::locked_area(surface, 0.0, 0.0, 5.0, 5.0).unwrap();
        holes
            .props
            .insert_raw(dr::RESTRICTED_KEY, 0, Value::Bool(true));
        let hole = dr::insert(
            &s.doc,
            surface,
            &dr::Cutout {
                at: (30.0, 200.0),
                dimensions: [22.5, 0.0, 0.0],
                kind: dr::DrillType::Drill,
                subtype: crate::format::Choice::ALL[0],
                angle: 0.0,
                outline: String::new(),
                always: false,
            },
        )
        .unwrap();
        s.commit(
            "areas",
            [area, holes, hole]
                .map(Change::Insert)
                .into_iter()
                .collect(),
        )
        .unwrap();
        let mut listed: Vec<(Entry, String)> = on_surface(&s.doc, front)
            .into_iter()
            .map(|(_, e, text)| (e, text))
            .collect();
        listed.sort_by(|a, b| a.1.cmp(&b.1));
        assert_eq!(
            listed,
            [
                (Entry::LockedArea, "100 × 50 mm (X 10, Y 20)".to_string()),
                (Entry::Cutout, "22.5 mm (X 30, Y 200)".to_string()),
                (Entry::LockedForCutouts, "5 × 5 mm (X 0, Y 0)".to_string()),
            ]
        );
    }

    #[test]
    fn devices_are_listed_with_their_placements_and_parts_without_a_tag() {
        // P3D-006: placed or not, only in the layout space, a part without a device tag.
        let (mut s, root, space) = project();
        let mut hashes = store();
        let (_, front) = panel(&mut s, space, &mut hashes);
        let def = crate::panel_layout::PLACEMENT;
        let k1 = function(&mut s, root, "K1", def);
        let k2 = function(&mut s, root, "K2", def);
        let part = function(&mut s, root, "", def);
        let bare = function(&mut s, root, "", def);
        let c = crate::part_reference::set_rows(
            &s.doc,
            part,
            &[crate::part_reference::Row::new("ABC", "")],
        )
        .unwrap();
        s.commit("part", c).unwrap();
        let to = ToPlace {
            unit: k1.into(),
            size: (45.0, 90.0, 70.0),
            body: None,
            pattern: None,
        };
        let at = [Rigid::default()];
        let surface = s.doc.get(front).unwrap();
        let (items, c) = place_devices_at(&s.doc, surface, &[to], &at, &mut hashes).unwrap();
        s.commit("place", c).unwrap();
        let listed = |s: &Session| {
            let ctx = crate::derived::Context::new(
                &s.doc,
                &crate::settings::Settings::default(),
                crate::value::DisplayFormat::new(
                    crate::value::Lang::new("en"),
                    crate::value::Lang::new("en"),
                ),
            );
            mounted(&s.doc, &crate::device_tree::tree(&ctx, None))
        };
        let groups = listed(&s);
        let all: Vec<&Mounted> = groups.iter().flat_map(|g| &g.devices).collect();
        let of = |id: ObjectId| all.iter().find(|d| d.functions.contains(&id));
        assert_eq!(of(k1).unwrap().items, items);
        assert_eq!(of(k1).unwrap().id, k1);
        assert!(!of(k1).unwrap().in_schematic);
        assert!(of(k2).unwrap().to_place());
        assert!(of(part).unwrap().name.ends_with(" ABC"));
        assert!(of(bare).is_none(), "neither a tag nor a part");
        assert_eq!(groups.last().unwrap().name, None);
        // Without its function of the project the placement stands for the device.
        s.commit("gone", vec![Change::Remove(k1)]).unwrap();
        let groups = listed(&s);
        let left = groups.iter().flat_map(|g| &g.devices);
        assert!(left.into_iter().any(|d| d.id == items[0]));
    }

    #[test]
    fn deleting_one_unplaced_mechanical_function_removes_the_device() {
        // FUN-015 AC.
        let (mut s, root, _) = project();
        let a = function(&mut s, root, "=A1-W1", m3::WIRE_DUCT_DEFINITION);
        let b = function(&mut s, root, "=A1-W1", m3::WIRE_DUCT_DEFINITION);
        let other = function(&mut s, root, "=A1-K1", crate::panel_layout::PLACEMENT);
        let c = crate::device_tag::Completion::default();
        s.commit("delete", delete_function(&s.doc, a, &c)).unwrap();
        assert!(s.doc.get(a).is_none() && s.doc.get(b).is_none());
        assert!(s.doc.get(other).is_some());
        let k2 = function(&mut s, root, "=A1-K1", crate::panel_layout::PLACEMENT);
        s.commit("delete", delete_function(&s.doc, other, &c))
            .unwrap();
        assert!(
            s.doc.get(k2).is_some(),
            "a non-mechanical function goes alone"
        );
    }
}
