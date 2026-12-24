//! Enclosures built from their part of the parts database (P3D-014, PART-031): with the doors,
//! mounting panels and locked areas its tables name (FDEF-084…086), and the accessories that
//! have a place on it (PART-022, P3D-032); and the mounting rails of busbar adapters (FDEF-087).
//!
//! Positions count from the enclosure's lower front left corner: X to the right, Y to the
//! rear, Z up. A table names the lowest corner of the door or panel; a value left out centres it
//! on its wall.

use crate::collision3d::{apply, locked_area};
use crate::command::Change;
use crate::devices3d::{self as d3, Body};
use crate::format::Choice;
use crate::function;
use crate::logic3d::{self as lg, Kind};
use crate::mechanics3d::{self as m3, EnclosureType, Fittings, Leaf, Store};
use crate::object::{Document, Object, ObjectId};
use crate::part_reference::{self as pr, Row};
use crate::part_structure::{self as ps, MountingLocation, Rows};
use crate::parts::{self, Part};
use crate::placement3d as p3;
use crate::value::Value;
use seized_geom::model3d::{Model, Rigid};
use seized_geom::view3d::{Vec3, v3};

/// Marks the doors, mounting panels and accessories an enclosure's part brought along, as
/// opposed to what the user put into it.
pub const EQUIPMENT_KEY: &str = "equipment3d";

const ACCESSORY_DEFINITION: &str =
    "mechanics/system_accessories/system_accessories/general/enclosure_component";

fn dec(o: &Object, key: &str) -> Option<f64> {
    match o.get(key)? {
        Value::Dec(x) => Some(*x),
        Value::Int(i) => Some(*i as f64),
        _ => None,
    }
}

/// The part a table row names, as a part reference: none when it names nothing.
fn named(row: &Object, number: &str, variant: &str) -> Option<Row> {
    let n = row.text(number);
    (!n.is_empty()).then(|| Row::new(n, row.text(variant)))
}

/// The width, height and depth of part `row` of `db`, each `or` what is known otherwise.
fn sized(db: &Document, row: Option<&Row>, or: (f64, f64, f64)) -> (f64, f64, f64) {
    let part = row.and_then(|r| parts::find(db, &r.number, &r.variant));
    let [w, h, d] = part.map_or([None; 3], d3::dimensions);
    (w.unwrap_or(or.0), h.unwrap_or(or.1), d.unwrap_or(or.2))
}

/// Where a mounting panel of `size` stands at `location` in an enclosure measuring
/// `(w, d, h)`, its front to the inside, turned by `angle` degrees about its middle.
fn panel_frame(
    (w, d, h): (f64, f64, f64),
    (pw, ph, _): (f64, f64, f64),
    location: MountingLocation,
    [x, y, z]: [Option<f64>; 3],
    angle: f64,
) -> Rigid {
    let (right, rear, up) = (v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0));
    let middle = |space: f64, own: f64| (space - own) / 2.0;
    let wall = m3::WALL;
    // The origin is the panel's lower left as seen from the inside.
    let (origin, along, upward) = match location {
        MountingLocation::Rear => (
            v3(
                x.unwrap_or(middle(w, pw)),
                y.unwrap_or(d - wall),
                z.unwrap_or(middle(h, ph)),
            ),
            right,
            up,
        ),
        MountingLocation::Front => (
            v3(
                x.unwrap_or(middle(w, pw)) + pw,
                y.unwrap_or(0.0),
                z.unwrap_or(middle(h, ph)),
            ),
            right * -1.0,
            up,
        ),
        MountingLocation::Left => (
            v3(
                x.unwrap_or(wall),
                y.unwrap_or(middle(d, pw)),
                z.unwrap_or(middle(h, ph)),
            ),
            rear,
            up,
        ),
        MountingLocation::Right => (
            v3(
                x.unwrap_or(w - wall),
                y.unwrap_or(middle(d, pw)) + pw,
                z.unwrap_or(middle(h, ph)),
            ),
            rear * -1.0,
            up,
        ),
        MountingLocation::Top => (
            v3(
                x.unwrap_or(middle(w, pw)),
                y.unwrap_or(middle(d, ph)) + ph,
                z.unwrap_or(h - wall),
            ),
            right,
            rear * -1.0,
        ),
        MountingLocation::Bottom => (
            v3(
                x.unwrap_or(middle(w, pw)),
                y.unwrap_or(middle(d, ph)),
                z.unwrap_or(wall),
            ),
            right,
            rear,
        ),
    };
    Rigid::from_frame(origin, along, upward, along.cross(upward))
        .then_inner(&moved(v3(pw / 2.0, ph / 2.0, 0.0)))
        .then_inner(&lg::about_z(angle))
        .then_inner(&moved(v3(-pw / 2.0, -ph / 2.0, 0.0)))
}

fn moved(by: Vec3) -> Rigid {
    Rigid {
        translation: by,
        rotation: seized_geom::model3d::Quat::IDENTITY,
    }
}

/// The part of each door or mounting panel, for those that have one.
type PartsOf = Vec<Option<Row>>;

/// The doors and mounting panels enclosure part `part` of `db` has in its tables, with the
/// parts they are.
fn fittings(
    db: &Document,
    part: ObjectId,
    size: (f64, f64, f64),
) -> Result<(Fittings, PartsOf, PartsOf), String> {
    let (w, d, h) = size;
    let (mut doors, mut door_parts) = (Vec::new(), Vec::new());
    for row in ps::DOORS.of(db, part) {
        let [x, y, z] = [0, 1, 2].map(|k| dec(row, ps::DOOR_KEYS[k].0));
        let named = named(row, ps::DOOR_KEYS[3].0, ps::DOOR_KEYS[4].0);
        let own = sized(db, named.as_ref(), (w, h, m3::WALL));
        doors.push(Leaf {
            size: own,
            at: moved(v3(
                x.unwrap_or((w - own.0) / 2.0),
                y.unwrap_or(0.0),
                z.unwrap_or((h - own.1) / 2.0),
            )),
        });
        door_parts.push(named);
    }
    let (mut panels, mut panel_parts) = (Vec::new(), Vec::new());
    for row in ps::PANELS.of(db, part) {
        let k = |n: usize| ps::PANEL_KEYS[n].0;
        let location = match row.get(k(3)) {
            Some(Value::Int(i)) => MountingLocation::from_code(*i),
            _ => MountingLocation::Rear,
        };
        let named = named(row, k(5), k(6));
        // Without a size of its own it fills its wall as a generated one does.
        let (wide, high) = match location {
            MountingLocation::Rear | MountingLocation::Front => (w, h),
            MountingLocation::Left | MountingLocation::Right => (d, h),
            MountingLocation::Top | MountingLocation::Bottom => (w, d),
        };
        let own = sized(db, named.as_ref(), m3::panel_on_wall(wide, high));
        if own.0 <= 0.0 || own.1 <= 0.0 {
            return Err("The enclosure is too small for a mounting panel".into());
        }
        let at = [0, 1, 2].map(|n| dec(row, k(n)));
        let angle = dec(row, k(4)).unwrap_or(0.0);
        panels.push(Leaf {
            size: own,
            at: panel_frame(size, own, location, at, angle),
        });
        panel_parts.push(named);
    }
    Ok((Fittings { doors, panels }, door_parts, panel_parts))
}

/// The locked areas part `part` of `db` has (FDEF-084) on `surface`: those of its front with
/// `front`, else the others; all with none. Type 1 keeps cut-outs out only.
pub fn locked_areas(
    db: &Document,
    part: ObjectId,
    surface: &Object,
    front: Option<bool>,
) -> Result<Vec<Object>, String> {
    let mut out = Vec::new();
    for row in ps::KEEP_OUT_AREAS.of(db, part) {
        let k = |n: usize| ps::KEEP_OUT_KEYS[n].0;
        if front.is_some_and(|f| f != matches!(row.get(k(2)), Some(Value::Bool(true)))) {
            continue;
        }
        let [x, y, w, h] = [0, 1, 3, 4].map(|n| dec(row, k(n)).unwrap_or(0.0));
        let mut area = if dec(row, k(5)) == Some(1.0) {
            crate::drilling::restricted_area(surface, x, y, w, h)?
        } else {
            locked_area(surface, x, y, w, h)?
        };
        area.props.insert_raw(EQUIPMENT_KEY, 0, Value::Bool(true));
        out.push(area);
    }
    Ok(out)
}

/// Where automatic base point `number`, counted from 1 in the order of
/// [`lg::automatic_base_point_names`], lies in an enclosure measuring `(w, d, h)` (P3D-032).
pub fn base_point((w, d, h): (f64, f64, f64), number: i64) -> Option<Vec3> {
    let n = usize::try_from(number).ok()?.checked_sub(1)?;
    let hi = v3(w, d, h);
    // The floor profile's corners, the cover profile's, then those of the housing.
    let corners = [(0.0, 0.0), (0.0, d), (w, 0.0), (w, d)];
    match n {
        0..4 => Some(v3(corners[n].0, corners[n].1, 0.0)),
        4..8 => Some(v3(corners[n - 4].0, corners[n - 4].1, h)),
        _ => lg::housing_base_points(ObjectId::new(), Vec3::default(), hi, m3::WALL)
            .get(n - 8)
            .map(|o| p3::placement(o).translation),
    }
}

/// An accessory with its place on an enclosure.
struct Accessory {
    row: Row,
    at: Rigid,
    movable: bool,
}

/// The base points a macro has defined, by name, where they are on its first item `root`.
fn base_points_of(changes: &[Change], root: ObjectId) -> Vec<(String, Rigid)> {
    let mut at = std::collections::HashMap::from([(root, Rigid::IDENTITY)]);
    let mut out = Vec::new();
    for c in changes {
        // Parents come first.
        if let Change::Insert(o) = c
            && let Some(above) = o.parent.and_then(|p| at.get(&p))
        {
            let t = above.then_inner(&p3::placement(o));
            if lg::kind(o) == Some(Kind::BasePoint) {
                out.push((o.text(lg::NAME_KEY).to_string(), t));
            }
            at.insert(o.id, t);
        }
    }
    out
}

/// The accessories that come with part `part` of `db` without being chosen (PART-022), those
/// with a place on an enclosure of `size` and the others. The base point is the one of that
/// name among `own`, the enclosure's macro's, else the automatic one, counted from `corner`.
fn accessories(
    db: &Document,
    part: &Object,
    (size, corner): ((f64, f64, f64), &Rigid),
    own: &[(String, Rigid)],
) -> (Vec<Accessory>, Vec<Row>) {
    let names = lg::automatic_base_point_names();
    let rows = |rows: Rows, id: ObjectId| rows.of(db, id);
    let (mut placed, mut others) = (Vec::new(), Vec::new());
    let mut take = |number: &str, variant: &str, placement: &str| {
        let row = Row::new(number, variant);
        let spot = ps::placement(db, placement)
            .and_then(|p| rows(ps::PLACEMENT_ROWS, p.id).into_iter().next())
            .and_then(|r| {
                let number = match r.get("acc_item.base_point") {
                    Some(Value::Int(n)) => *n,
                    _ => return None,
                };
                let offset = ["x", "y", "z"]
                    .map(|a| dec(r, &format!("acc_item.offset_in_{a}_direction")).unwrap_or(0.0));
                let name = names.get(usize::try_from(number).ok()?.checked_sub(1)?)?;
                let point = match own.iter().find(|(n, _)| n == name) {
                    Some((_, t)) => *t,
                    None => corner.then_inner(&moved(base_point(size, number)?)),
                };
                let offset = moved(v3(offset[0], offset[1], offset[2]));
                let turn = lg::about_z(dec(r, "acc_item.rotation").unwrap_or(0.0));
                let movable = matches!(r.get(ps::PLACEMENT_MOVABLE_KEY), Some(Value::Bool(true)));
                Some((point.then_inner(&offset).then_inner(&turn), movable))
            });
        match spot {
            Some((at, movable)) => placed.push(Accessory { row, at, movable }),
            None => others.push(row),
        }
    };
    for offer in ps::offers(db, part) {
        match offer {
            ps::Offer::Part {
                row,
                required: true,
                number,
                variant,
            } => {
                let place = db.get(row).map_or("", |r| r.text(ps::ACC_PLACEMENT_KEY));
                take(&number, &variant, place);
            }
            ps::Offer::List {
                name,
                complete: true,
                ..
            } => {
                let list = ps::list(db, &name).map(|l| l.id);
                for e in list.into_iter().flat_map(|l| rows(ps::ENTRIES, l)) {
                    take(
                        e.text(ps::ENTRY_PART_KEY),
                        e.text(ps::ENTRY_VARIANT_KEY),
                        e.text(ps::ENTRY_PLACEMENT_KEY),
                    );
                }
            }
            _ => {}
        }
    }
    (placed, others)
}

/// How the enclosures of part `part` are built (P3D-014): as one item for subgroup body.
pub fn enclosure_type(part: &Object) -> EnclosureType {
    if part.text(parts::SUBGROUP_KEY) == "body" {
        EnclosureType::Body
    } else {
        EnclosureType::Component
    }
}

/// What a part's 3D macro draws, and the width, depth and height of the box around it.
#[derive(Clone, Copy)]
pub struct Drawing<'a> {
    pub body: &'a Body,
    pub size: (f64, f64, f64),
}

/// The width, depth and height of enclosures of part `part`: its own, else those of what its
/// 3D macro draws.
pub fn enclosure_size(
    part: &Object,
    drawing: Option<Drawing<'_>>,
) -> Result<(f64, f64, f64), String> {
    let [w, h, d] = d3::dimensions(part);
    let drawn = drawing.map(|d| d.size);
    let size = (
        w.or(drawn.map(|s| s.0)),
        d.or(drawn.map(|s| s.1)),
        h.or(drawn.map(|s| s.2)),
    );
    let (Some(w), Some(d), Some(h)) = size else {
        return Err("The part has neither a 3D macro nor width, height and depth".into());
    };
    Ok((w, d, h))
}

/// The part an enclosure is placed from.
#[derive(Clone, Copy)]
pub struct Source<'a> {
    /// The parts database with part `part`.
    pub db: &'a Document,
    pub part: ObjectId,
    /// What the part's 3D macro draws; without one it is built from its sizes and tables.
    pub drawing: Option<Drawing<'a>>,
    /// Whether the accessories come with it that need no choice (PART-022).
    pub accessories: bool,
}

/// An enclosure of a part as it is put into a layout space.
pub struct Placed {
    pub enclosure: ObjectId,
    pub size: (f64, f64, f64),
    /// Brings the parts into the project.
    pub stored: Vec<Change>,
    /// Inserts the items, the enclosure first.
    pub items: Vec<Change>,
    /// The parts of each item that has any.
    pub rows: Vec<(ObjectId, Vec<Row>)>,
}

impl Placed {
    /// Everything that places it.
    pub fn changes(self) -> Result<Vec<Change>, String> {
        let mut out = self.stored;
        out.extend(self.items);
        for (id, rows) in &self.rows {
            out.extend(pr::new_references(*id, rows)?);
        }
        Ok(out)
    }
}

/// An enclosure of part `from` below `parent` at `t`.
pub fn enclosure(
    doc: &Document,
    (parent, t): (ObjectId, &Rigid),
    from: Source<'_>,
    store: &mut Store<'_>,
) -> Result<Placed, String> {
    let Source {
        db, part, drawing, ..
    } = from;
    let record = db.get(part).ok_or("the part no longer exists")?;
    let size = enclosure_size(record, drawing)?;
    let mut given: Vec<(ObjectId, Vec<Row>)> = Vec::new();
    let (id, mut changes) = match drawing {
        Some(d) => {
            let changes = d3::stand_body(doc, parent, d.body, t)?;
            let id = changes.iter().find_map(|c| match c {
                Change::Insert(o) => Some(o.id),
                _ => None,
            });
            (id.ok_or("The 3D macro is empty")?, changes)
        }
        None => {
            let (fit, door_parts, panel_parts) = fittings(db, part, size)?;
            let kind = enclosure_type(record);
            let b = m3::enclosure_with(doc, parent, t, size, kind, &fit, store)?;
            let mut changes = b.changes;
            // The front carries its areas outside on the first door, the others lie on the
            // first mounting panel.
            let mut copy = doc.clone();
            apply(&mut copy, &changes);
            let mut areas = Vec::new();
            if let Some(p) = b.panels.first() {
                let s = surface_named(&copy, *p, "Front");
                areas.extend(match s {
                    Some(s) => locked_areas(db, part, s, Some(false))?,
                    None => Vec::new(),
                });
            }
            if let Some(door) = b.doors.first().and_then(|d| copy.get(*d)) {
                let outside = m3::door_surfaces(&copy, door);
                let first = outside.iter().find_map(|c| match c {
                    Change::Insert(o) => Some(o),
                    _ => None,
                });
                let on_door = match first {
                    Some(s) => locked_areas(db, part, s, Some(true))?,
                    None => Vec::new(),
                };
                if !on_door.is_empty() {
                    changes.extend(outside);
                    areas.extend(on_door);
                }
            }
            changes.extend(areas.into_iter().map(Change::Insert));
            let of = |ids: Vec<ObjectId>, parts: Vec<Option<Row>>| {
                ids.into_iter()
                    .zip(parts)
                    .filter_map(|(id, r)| Some((id, vec![r?])))
            };
            let equipment: Vec<ObjectId> = b.doors.iter().chain(&b.panels).copied().collect();
            mark(&mut changes, &equipment);
            given.extend(of(b.doors, door_parts));
            given.extend(of(b.panels, panel_parts));
            (b.enclosure, changes)
        }
    };
    // A macro's first item may stand off the corner of the enclosure.
    let corner = changes
        .iter()
        .find_map(|c| match c {
            Change::Insert(o) if o.id == id => Some(p3::placement(o).inverse().then_inner(t)),
            _ => None,
        })
        .unwrap_or(Rigid::IDENTITY);
    let (placed, others) = if from.accessories {
        let own = base_points_of(&changes, id);
        accessories(db, record, (size, &corner), &own)
    } else {
        Default::default()
    };
    let own = Row::new(Part(record).number(), Part(record).variant());
    given.push((id, std::iter::once(own).chain(others).collect()));
    for a in placed {
        let (item, c) = accessory(db, id, &a, store)?;
        changes.extend(c);
        given.push((item, vec![a.row]));
    }
    // GED-080: they carry parts, so each is its device's main function.
    for c in &mut changes {
        if let Change::Insert(o) = c
            && given.iter().any(|(id, _)| *id == o.id)
        {
            let main = Value::Bool(true);
            o.props.insert_raw(function::MAIN_KEY, 0, main);
        }
    }
    let mut wanted: Vec<(String, String)> = Vec::new();
    for r in given.iter().flat_map(|(_, rows)| rows) {
        let key = (r.number.clone(), r.variant.clone());
        if !wanted.contains(&key) {
            wanted.push(key);
        }
    }
    Ok(Placed {
        enclosure: id,
        size,
        stored: pr::store_parts(doc, db, &wanted)?,
        items: changes,
        rows: given,
    })
}

/// The profile of a rail whose part says none: DIN 35 × 7.5.
const RAIL_PROFILE: (f64, f64) = (35.0, 7.5);

/// What device part `part`, as the project stores it, adds to the cuboid `placed` of `size`
/// (width, height, depth), the device first: the rails of a busbar adapter (FDEF-087), and the
/// locked areas of a housing on its front (FDEF-084). A rail belongs to its device, so it
/// carries no part of its own, which the parts lists would count as well.
pub(crate) fn fit(
    doc: &Document,
    part: &Object,
    placed: &[Change],
    (w, h, d): (f64, f64, f64),
    store: &mut Store<'_>,
) -> Result<Vec<Change>, String> {
    let inserted = || {
        placed.iter().filter_map(|c| match c {
            Change::Insert(o) => Some(o),
            _ => None,
        })
    };
    let device = inserted().next().ok_or("the device is not placed")?.id;
    let mut out = Vec::new();
    for row in ps::RAILS.of(doc, part.id) {
        let k = |n: usize| ps::RAIL_KEYS[n].0;
        let rail = pr::stored(doc, row.text(k(3)), row.text(k(4)));
        let [_, height, depth] = rail.map_or([None; 3], d3::dimensions);
        let profile = height.zip(depth).unwrap_or(RAIL_PROFILE);
        let length = dec(row, k(5)).filter(|l| *l > 0.0).unwrap_or(w);
        let at = v3(
            dec(row, k(0)).unwrap_or((w - length) / 2.0),
            dec(row, k(1)).unwrap_or((h - profile.0) / 2.0),
            dec(row, k(2)).unwrap_or(d),
        );
        out.extend(m3::fitted_rail(device, profile, length, &moved(at), store)?);
    }
    let front = inserted().find(|o| lg::kind(o) == Some(Kind::MountingSurface));
    if let Some(front) = front {
        let areas = locked_areas(doc, part.id, front, None)?;
        out.extend(areas.into_iter().map(Change::Insert));
    }
    Ok(out)
}

/// Gives the item `id` that `changes` insert the part `row` of parts database `db`: a mounting
/// panel, rail or duct built from its part (P3D-015, P3D-016).
pub fn give_part(
    doc: &Document,
    db: &Document,
    (id, row): (ObjectId, &Row),
    changes: &mut Vec<Change>,
) -> Result<(), String> {
    for c in changes.iter_mut() {
        if let Change::Insert(o) = c
            && o.id == id
        {
            let main = Value::Bool(true);
            o.props.insert_raw(function::MAIN_KEY, 0, main);
        }
    }
    let part = [(row.number.clone(), row.variant.clone())];
    changes.extend(pr::store_parts(doc, db, &part)?);
    changes.extend(pr::new_references(id, std::slice::from_ref(row))?);
    Ok(())
}

fn surface_named<'a>(doc: &'a Document, item: ObjectId, name: &str) -> Option<&'a Object> {
    lg::of_item(doc, item)
        .into_iter()
        .find(|o| lg::kind(o) == Some(Kind::MountingSurface) && o.text(lg::NAME_KEY) == name)
}

fn mark(changes: &mut [Change], ids: &[ObjectId]) {
    for c in changes {
        if let Change::Insert(o) = c
            && ids.contains(&o.id)
        {
            o.props.insert_raw(EQUIPMENT_KEY, 0, Value::Bool(true));
        }
    }
}

/// Accessory `a` below enclosure `parent`, as a cuboid of its part's size with its lower front
/// left on its base point. One that cannot be moved is attached to the enclosure.
fn accessory(
    db: &Document,
    parent: ObjectId,
    a: &Accessory,
    store: &mut Store<'_>,
) -> Result<(ObjectId, Vec<Change>), String> {
    let part = parts::find(db, &a.row.number, &a.row.variant);
    let size = part.and_then(d3::all_dimensions);
    let (w, h, d) =
        size.ok_or_else(|| format!("Accessory {} has no width, height and depth", a.row.number))?;
    let hash = store(&Model::cuboid(Vec3::default(), v3(w, d, h)))?;
    let definition = part
        .and_then(|p| pr::main_template(db, p))
        .map_or(ACCESSORY_DEFINITION, |t| {
            t.text(crate::function_template::DEFINITION_KEY)
        });
    let mut o = p3::new_item(parent, "Accessory", &hash, &a.at, definition);
    o.props
        .insert_raw(p3::ATTACHED_KEY, 0, Value::Bool(!a.movable));
    o.props.insert_raw(EQUIPMENT_KEY, 0, Value::Bool(true));
    let id = o.id;
    let below = Rigid::from_frame(
        v3(0.0, d, 0.0),
        v3(1.0, 0.0, 0.0),
        v3(0.0, -1.0, 0.0),
        v3(0.0, 0.0, -1.0),
    );
    let area = lg::placement_area(id, &below, w, d);
    Ok((id, vec![Change::Insert(o), Change::Insert(area)]))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::command::Session;
    use crate::part_data;
    use crate::props::{PropertyRegistry, class};

    pub(crate) fn store() -> impl FnMut(&Model) -> Result<String, String> {
        |_m| Ok("0".repeat(64))
    }

    /// A parts database.
    pub(crate) struct Db(pub Session, ObjectId);

    impl Db {
        pub(crate) fn new() -> Db {
            let registry = PropertyRegistry::standard();
            let mut s = Session::new(Document::new(), registry);
            let root = parts::new_database("T");
            let id = root.id;
            s.commit_system("db", vec![Change::Insert(root)]).unwrap();
            Db(s, id)
        }

        /// Part `number`, with its width, height and depth.
        pub(crate) fn part(&mut self, number: &str, size: Option<[f64; 3]>) -> ObjectId {
            let (id, c) = parts::new_part(&self.0.doc, self.1, number, "").unwrap();
            let mut changes = vec![c];
            let keys = [
                part_data::WIDTH_KEY,
                part_data::HEIGHT_KEY,
                d3::PART_DEPTH_KEY,
            ];
            let values = keys.into_iter().zip(size.into_iter().flatten());
            changes.extend(values.map(|(k, v)| Change::set(id, k, Value::Dec(v))));
            self.0.commit_system("p", changes).unwrap();
            id
        }

        pub(crate) fn row(&mut self, rows: Rows, part: ObjectId, values: &[(&str, Value)]) {
            let (_, c) = rows.add(&self.0.doc, part, values);
            self.0.commit_system("r", vec![c]).unwrap();
        }

        /// Enclosures of `part` with all that comes with it.
        pub(crate) fn source(&self, part: ObjectId) -> Source<'_> {
            Source {
                db: &self.0.doc,
                part,
                drawing: None,
                accessories: true,
            }
        }

        pub(crate) fn set(&mut self, part: ObjectId, key: &str, v: Value) {
            self.0
                .commit_system("s", vec![Change::set(part, key, v)])
                .unwrap();
        }
    }

    /// A project with an empty layout space.
    fn project() -> (Session, ObjectId) {
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let (space, c) = crate::layout_space::create(&s.doc, root_id, "1", "").unwrap();
        let id = space;
        s.commit("ls", vec![c]).unwrap();
        (s, id)
    }

    fn text(s: &str) -> Value {
        Value::Text(s.into())
    }

    /// A cabinet with two doors, a rear and a left mounting panel, a locked area on each
    /// front and a plinth below it.
    pub(crate) fn cabinet(db: &mut Db) -> ObjectId {
        let part = db.part("CAB", Some([800.0, 1000.0, 300.0]));
        for (number, size) in [
            ("DOOR", [400.0, 1000.0, 20.0]),
            ("REAR", [700.0, 900.0, 3.0]),
            ("SIDE", [200.0, 800.0, 2.0]),
            ("PLINTH", [800.0, 100.0, 300.0]),
            ("KEY", [10.0, 10.0, 10.0]),
        ] {
            db.part(number, Some(size));
        }
        for number in ["PLINTH", "KEY"] {
            let id = parts::find(&db.0.doc, number, "").unwrap().id;
            db.set(id, ps::IS_ACCESSORY_KEY, Value::Bool(true));
        }
        for x in [0.0, 400.0] {
            let row = [
                (ps::DOOR_KEYS[0].0, Value::Dec(x)),
                (ps::DOOR_KEYS[3].0, text("DOOR")),
            ];
            db.row(ps::DOORS, part, &row);
        }
        let k = |n: usize| ps::PANEL_KEYS[n].0;
        db.row(ps::PANELS, part, &[(k(5), text("REAR"))]);
        let left = Value::Int(MountingLocation::Left.code());
        let row = [(k(3), left), (k(5), text("SIDE"))];
        db.row(ps::PANELS, part, &row);
        for front in [false, true] {
            let k = |n: usize| ps::KEEP_OUT_KEYS[n].0;
            let row = [
                (k(0), Value::Dec(10.0)),
                (k(1), Value::Dec(20.0)),
                (k(2), Value::Bool(front)),
                (k(3), Value::Dec(50.0)),
                (k(4), Value::Dec(60.0)),
                (k(5), Value::Int(i64::from(front))),
            ];
            db.row(ps::KEEP_OUT_AREAS, part, &row);
        }
        part
    }

    #[test]
    fn an_enclosure_is_built_from_the_tables_of_its_part() {
        // P3D-014, FDEF-084…086, PART-031.
        let mut db = Db::new();
        let part = cabinet(&mut db);
        let (mut s, space) = project();
        let at = moved(v3(500.0, 0.0, 0.0));
        let store = &mut store();
        let placed = enclosure(&s.doc, (space, &at), db.source(part), store).unwrap();
        let id = placed.enclosure;
        s.commit_system("e", placed.changes().unwrap()).unwrap();
        let doc = &s.doc;
        let of = |d: &str| -> Vec<&Object> {
            doc.children(id)
                .filter(|o| o.text(function::DEFINITION_KEY) == d)
                .collect()
        };
        let number = |o: &Object| pr::rows(doc, o.id)[0].number.clone();
        let doors = of(m3::DOOR_DEFINITION);
        assert_eq!(doors.len(), 2);
        let mut at: Vec<f64> = doors
            .iter()
            .map(|o| p3::placement(o).translation.x)
            .collect();
        at.sort_by(f64::total_cmp);
        assert_eq!(at, [0.0, 400.0]);
        assert!(doors.iter().all(|o| number(o) == "DOOR"));
        let panels = of(m3::MOUNTING_PANEL_DEFINITION);
        let rear = panels.iter().find(|o| number(o) == "REAR").unwrap();
        assert_eq!(m3::panel_size(rear), Some((700.0, 900.0, 3.0)));
        assert_eq!(p3::placement(rear).translation, v3(50.0, 298.0, 50.0));
        // The left one looks to the right, into the enclosure.
        let side = panels.iter().find(|o| number(o) == "SIDE").unwrap();
        let t = p3::placement(side);
        assert_eq!(t.translation, v3(2.0, 50.0, 100.0));
        let front = t.apply_direction(v3(0.0, 0.0, 1.0));
        assert!((front - v3(1.0, 0.0, 0.0)).length() < 1e-9);
        let inside = t.apply(v3(200.0, 800.0, 2.0));
        assert!((inside - v3(4.0, 250.0, 900.0)).length() < 1e-9);

        let areas: Vec<(&str, bool)> = doc
            .of_class(crate::collision3d::LOCKED_CLASS)
            .map(|a| {
                let surface = doc.get(a.parent.unwrap()).unwrap();
                (
                    surface.text(lg::NAME_KEY),
                    crate::drilling::restricts_cutouts(a),
                )
            })
            .collect();
        assert_eq!(areas.len(), 2);
        assert!(areas.contains(&("Front", false)) && areas.contains(&("Outside", true)));
        assert_eq!(number(doc.get(id).unwrap()), "CAB");
        // The parts came along.
        assert!(pr::stored(doc, "DOOR", "").is_some());
    }

    #[test]
    fn accessories_stand_on_their_base_points() {
        // PART-022, P3D-032: a required one with a placement; one without goes on the list.
        let mut db = Db::new();
        let part = cabinet(&mut db);
        let root = db.1;
        let (place, c) = ps::new_placement(&db.0.doc, root);
        db.0.commit_system("pl", vec![c]).unwrap();
        db.set(place, ps::PLACEMENT_NAME_KEY, text("Below"));
        let row = [
            // The floor's rear left corner.
            ("acc_item.base_point", Value::Int(2)),
            ("acc_item.offset_in_z_direction", Value::Dec(-100.0)),
        ];
        db.row(ps::PLACEMENT_ROWS, place, &row);
        for (number, place) in [("PLINTH", "Below"), ("KEY", "")] {
            let row = [
                (ps::ACC_PART_KEY, text(number)),
                (ps::ACC_REQUIRED_KEY, Value::Bool(true)),
                (ps::ACC_PLACEMENT_KEY, text(place)),
            ];
            db.row(ps::ACCESSORIES, part, &row);
        }
        let (s, space) = project();
        let stand = (space, &Rigid::IDENTITY);
        let p = enclosure(&s.doc, stand, db.source(part), &mut store()).unwrap();
        let rows = &p.rows.iter().find(|(id, _)| *id == p.enclosure).unwrap().1;
        let numbers: Vec<&str> = rows.iter().map(|r| r.number.as_str()).collect();
        assert_eq!(numbers, ["CAB", "KEY"]);
        let (plinth, _) = p
            .rows
            .iter()
            .find(|(_, r)| r[0].number == "PLINTH")
            .unwrap();
        let o = p
            .items
            .iter()
            .find_map(|c| match c {
                Change::Insert(o) if o.id == *plinth => Some(o),
                _ => None,
            })
            .unwrap();
        assert_eq!(p3::placement(o).translation, v3(0.0, 300.0, -100.0));
        assert!(p3::attached(o), "not movable");
    }

    #[test]
    fn a_busbar_adapter_brings_its_rails() {
        // FDEF-087: 54 wide by default, its height and depth from the rail's part.
        let mut db = Db::new();
        db.part("RAIL", Some([2000.0, 35.0, 15.0]));
        let part = db.part("ADAPTER", Some([54.0, 200.0, 40.0]));
        let k = |n: usize| ps::RAIL_KEYS[n].0;
        let row = [(k(1), Value::Dec(120.0)), (k(3), text("RAIL"))];
        db.row(ps::RAILS, part, &row);
        let row = [(k(1), Value::Dec(20.0)), (k(5), Value::Dec(40.0))];
        db.row(ps::RAILS, part, &row);
        let (mut s, space) = project();
        let size = (600.0, 800.0, 3.0);
        let at = &Rigid::IDENTITY;
        let (panel, c) = m3::mounting_panel(&s.doc, &[], space, at, size, &mut store()).unwrap();
        s.commit_system("panel", c).unwrap();
        let project = s.doc.of_class(class::PROJECT).next().unwrap().id;
        let mut f = Object::new(function::CLASS);
        f.parent = Some(project);
        f.props.insert_raw(function::MAIN_KEY, 0, Value::Bool(true));
        let id = f.id;
        s.commit_system("f", vec![Change::Insert(f)]).unwrap();
        let wanted = [("ADAPTER".to_string(), String::new())];
        let mut c = pr::store_parts(&s.doc, &db.0.doc, &wanted).unwrap();
        c.extend(pr::new_references(id, &[Row::new("ADAPTER", "")]).unwrap());
        s.commit_system("part", c).unwrap();
        let surface = surface_named(&s.doc, panel, "Front").unwrap();
        let device = d3::ToPlace {
            unit: id.into(),
            size: (54.0, 200.0, 40.0),
            body: None,
            pattern: None,
        };
        let (ids, c) = d3::place_devices_at(
            &s.doc,
            surface,
            std::slice::from_ref(&device),
            &[moved(v3(100.0, 100.0, 0.0))],
            &mut store(),
        )
        .unwrap();
        s.commit_system("place", c).unwrap();
        let rails = |doc: &Document| -> Vec<(f64, (f64, f64), Vec3)> {
            doc.children(ids[0])
                .filter(|o| m3::length_kind(o).is_some())
                .map(|o| {
                    (
                        m3::length_of(o),
                        m3::profile_of(o),
                        p3::placement(o).translation,
                    )
                })
                .collect()
        };
        let mut found = rails(&s.doc);
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert_eq!(
            found,
            [
                (40.0, (35.0, 7.5), v3(7.0, 20.0, 40.0)),
                (54.0, (35.0, 15.0), v3(0.0, 120.0, 40.0)),
            ]
        );
        // Drawn anew they are not doubled.
        let c = d3::update_placement(&s.doc, ids[0], &device, &mut store()).unwrap();
        s.commit_system("update", c).unwrap();
        assert_eq!(rails(&s.doc).len(), 2);
    }

    #[test]
    fn a_part_without_tables_or_size() {
        let mut db = Db::new();
        let plain = db.part("PLAIN", Some([800.0, 1000.0, 300.0]));
        db.set(plain, parts::SUBGROUP_KEY, text("body"));
        let bare = db.part("BARE", None);
        let (s, space) = project();
        let stand = (space, &Rigid::IDENTITY);
        assert!(enclosure(&s.doc, stand, db.source(bare), &mut store()).is_err());
        let p = enclosure(&s.doc, stand, db.source(plain), &mut store()).unwrap();
        // One item and the panel on its rear wall.
        let items = p.items.iter().filter(|c| match c {
            Change::Insert(o) => p3::is_item(o),
            _ => false,
        });
        assert_eq!(items.count(), 2);
    }
}
