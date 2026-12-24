//! Copper busbars (T8.26, T14.13, ADR-0127, ADR-0252; spec MFG-021…MFG-027): bent rails
//! following a form, placing and reshaping them, copper bundles, and the cut-outs a rail takes
//! over from the rails it lies on. Their geometry is [`crate::copper_rail`]'s.

use std::collections::{HashMap, HashSet};

use seized_geom::model3d::{Quat, Rigid};
use seized_geom::view3d::v3;

use crate::command::Change;
use crate::copper_rail::{Rail, Reshaped, Side, Style, of_surface, surface_name};
use crate::drilling::{self as dr, Cutout};
use crate::logic3d::{self as lg, Kind};
use crate::mechanics3d::Store;
use crate::object::{Document, Object, ObjectId};
use crate::placement3d as p3;
use crate::value::Value;

/// Marks a bent busbar.
pub const COPPER_KEY: &str = "copper3d";
pub const BUNDLE_KEY: &str = "copper3d_bundle";
/// The catalogue's per-placement flag (MFG-023).
pub const PREFABRICATED_KEY: &str = "prefabricated";
/// On a rail: it takes over the cut-outs of the rail it lies on (MFG-027).
pub const MULTIPLE_KEY: &str = "copper3d_multiple_cut_out";
/// On a leg's mounting surface: the rails whose cut-outs it was given, `;`-separated.
pub const SOURCES_KEY: &str = "copper3d_cut_outs_from";
/// On a rail: what it takes over stands on it as cut-outs of its own, [`TAKEN_KEY`], and
/// follows the rails below only when told to.
pub const HELD_KEY: &str = "copper3d_cut_outs_held";
/// On a cut-out: taken over from another rail.
pub const TAKEN_KEY: &str = "copper3d_taken_over";
/// Busbars' function definition (FDEF-045).
pub const DEFINITION: &str = "mechanics/current_distribution/busbar/rail/busbar";

/// A copper bundle (MFG-025) under its layout space.
pub const BUNDLE_CLASS: &str = "copper_bundle";
pub const BUNDLE_NAME_KEY: &str = "copper_bundle_name";
pub const BUNDLE_DESCRIPTION_KEY: &str = "copper_bundle_description";
pub const BUNDLE_NUMBER_KEY: &str = "copper_bundle_number";
/// On a layout space: its active bundle.
pub const ACTIVE_KEY: &str = "copper_active_bundle";
/// User setting: a rail placed on another takes over its cut-outs (MFG-027).
pub const INHERIT_SETTING: &str = "user.copper.automatic_multiple_cut_out";
/// User setting: what rails took over follows every change below them (MFG-027).
pub const UPDATE_SETTING: &str = "user.copper.update_multiple_cut_outs";

/// Whether `o` is a bent busbar.
pub fn is(o: &Object) -> bool {
    flag(o, COPPER_KEY)
}

fn flag(o: &Object, key: &str) -> bool {
    matches!(o.get(key), Some(Value::Bool(true)))
}

/// The rail item `o` holds.
pub fn rail(o: &Object) -> Option<Rail> {
    is(o).then(|| Rail::read(o)).flatten()
}

/// Whether rail `o` is prefabricated (MFG-023).
pub fn prefabricated(o: &Object) -> bool {
    flag(o, PREFABRICATED_KEY)
}

/// The rail of a form's path (MFG-022): its points relative to the form's start.
pub fn rail_of_form(
    form: &crate::outline::Outline,
    radius: f64,
    style: Style,
    section: (f64, f64),
    delivery: f64,
) -> Result<Rail, String> {
    let path = crate::outline::form_path(form)?;
    let o = path[0];
    let path: Vec<(f64, f64)> = path.iter().map(|p| (p.x - o.x, p.y - o.y)).collect();
    let r = Rail::in_plane(&path, style, radius, section, delivery);
    r.check()?;
    Ok(r)
}

// --- Bundles (MFG-025) --------------------------------------------------------------------

/// The bundles of layout space `space`, by number.
pub fn bundles(doc: &Document, space: ObjectId) -> Vec<&Object> {
    let mut v: Vec<&Object> = doc
        .children(space)
        .filter(|o| o.class == BUNDLE_CLASS)
        .collect();
    v.sort_by_key(|o| o.get(BUNDLE_NUMBER_KEY).and_then(Value::as_int));
    v
}

/// A new bundle in `space`, numbered after the highest (and any pending).
pub fn new_bundle(doc: &Document, space: ObjectId, pending: &[Change]) -> (ObjectId, Change) {
    let pending_numbers = pending.iter().filter_map(|c| match c {
        Change::Insert(o) if o.class == BUNDLE_CLASS => {
            o.get(BUNDLE_NUMBER_KEY).and_then(Value::as_int)
        }
        _ => None,
    });
    let n = bundles(doc, space)
        .iter()
        .filter_map(|o| o.get(BUNDLE_NUMBER_KEY).and_then(Value::as_int))
        .chain(pending_numbers)
        .max()
        .unwrap_or(0)
        + 1;
    let mut o = Object::new(BUNDLE_CLASS);
    o.parent = Some(space);
    o.props.insert_raw(
        BUNDLE_NAME_KEY,
        0,
        Value::Text(format!("Copper bundle {n}")),
    );
    o.props.insert_raw(BUNDLE_NUMBER_KEY, 0, Value::Int(n));
    (o.id, Change::Insert(o))
}

fn id_of(o: &Object, key: &str) -> Option<ObjectId> {
    ObjectId::parse(o.text(key))
}

/// The bundle rail `o` belongs to.
pub fn bundle_of(o: &Object) -> Option<ObjectId> {
    id_of(o, BUNDLE_KEY)
}

/// The rails of bundle `bundle`.
pub fn rails_of(doc: &Document, bundle: ObjectId) -> Vec<&Object> {
    doc.of_class(crate::function::CLASS)
        .filter(|o| is(o) && bundle_of(o) == Some(bundle))
        .collect()
}

/// What a click on item `id` stands for (MFG-025): every rail of its bundle, else itself.
pub fn with_bundle(doc: &Document, id: ObjectId) -> Vec<ObjectId> {
    match doc.get(id).filter(|o| is(o)).and_then(bundle_of) {
        Some(b) => rails_of(doc, b).iter().map(|o| o.id).collect(),
        None => vec![id],
    }
}

/// Rail `id` goes into bundle `to`, or into a new one that becomes active (MFG-025).
pub fn rebind(doc: &Document, id: ObjectId, to: Option<ObjectId>) -> Vec<Change> {
    let Some(space) = doc.get(id).and_then(|o| p3::layout_space_of(doc, o)) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let to = to.unwrap_or_else(|| joining(doc, space, true, &mut out));
    out.push(Change::set(id, BUNDLE_KEY, Value::Text(to.to_string())));
    out.extend(emptied(doc, &[id], Some(to)));
    out
}

/// The active bundle of `space`, if it still exists.
pub fn active(doc: &Document, space: ObjectId) -> Option<ObjectId> {
    doc.get(space)
        .and_then(|s| id_of(s, ACTIVE_KEY))
        .filter(|b| doc.get(*b).is_some_and(|o| o.class == BUNDLE_CLASS))
}

/// Activate bundle `bundle` in `space`.
pub fn activate(space: ObjectId, bundle: ObjectId) -> Change {
    Change::set(space, ACTIVE_KEY, Value::Text(bundle.to_string()))
}

/// The bundle rails placed now go to (MFG-025): the active one of `space`; without one, or
/// where a `new` one is asked for, a new one that becomes active.
fn joining(doc: &Document, space: ObjectId, new: bool, changes: &mut Vec<Change>) -> ObjectId {
    if let Some(b) = active(doc, space).filter(|_| !new) {
        return b;
    }
    let (b, c) = new_bundle(doc, space, changes);
    changes.push(c);
    changes.push(activate(space, b));
    b
}

/// What else changes when the items `ids` are moved (MFG-025): their rails join the active
/// bundle, unless they are one bundle as a whole.
pub fn moved(doc: &Document, ids: &[ObjectId]) -> Vec<Change> {
    let mut rails: Vec<&Object> = ids
        .iter()
        .filter_map(|id| doc.get(*id))
        .filter(|o| is(o))
        .collect();
    rails.sort_by_key(|o| o.id);
    rails.dedup_by_key(|o| o.id);
    let Some(space) = rails.first().and_then(|o| p3::layout_space_of(doc, o)) else {
        return Vec::new();
    };
    let of: HashSet<Option<ObjectId>> = rails.iter().map(|o| bundle_of(o)).collect();
    if let [Some(one)] = of.iter().collect::<Vec<_>>()[..]
        && rails_of(doc, *one).len() == rails.len()
    {
        return Vec::new();
    }
    let mut out = Vec::new();
    let to = joining(doc, space, false, &mut out);
    let joined = rails.iter().filter(|o| bundle_of(o) != Some(to));
    let joined: Vec<Change> = joined
        .map(|o| Change::set(o.id, BUNDLE_KEY, Value::Text(to.to_string())))
        .collect();
    out.extend(joined);
    let gone: Vec<ObjectId> = rails.iter().map(|o| o.id).collect();
    out.extend(emptied(doc, &gone, Some(to)));
    out
}

/// The bundles that the rails among `gone` leave empty; not `but`, where they go to.
pub fn emptied(doc: &Document, gone: &[ObjectId], but: Option<ObjectId>) -> Vec<Change> {
    let left: HashSet<ObjectId> = gone
        .iter()
        .filter_map(|id| doc.get(*id).filter(|o| is(o)).and_then(bundle_of))
        .collect();
    left.into_iter()
        .filter(|b| Some(*b) != but && doc.get(*b).is_some())
        .filter(|b| {
            let mut rest = rails_of(doc, *b).into_iter();
            rest.all(|r| gone.contains(&r.id))
        })
        .map(Change::Remove)
        .collect()
}

/// The rails among the inserts of `changes`, duplicates of `ids` (MFG-025): of whole bundles
/// they make new ones, others go where new rails go.
pub fn duplicated(doc: &Document, space: ObjectId, ids: &[ObjectId], changes: &mut Vec<Change>) {
    let whole = |b: ObjectId| {
        let mut rails = rails_of(doc, b).into_iter();
        rails.all(|r| ids.contains(&r.id))
    };
    let single = |o: &Object| is(o) && !bundle_of(o).is_some_and(whole);
    let any = changes
        .iter()
        .any(|c| matches!(c, Change::Insert(o) if single(o)));
    let mut made = Vec::new();
    let to = any.then(|| joining(doc, space, false, &mut made));
    let mut settled = Vec::new();
    for c in changes.iter_mut() {
        if let (Change::Insert(o), Some(to)) = (c, to)
            && single(o)
        {
            let to = Value::Text(to.to_string());
            o.props.insert_raw(BUNDLE_KEY, 0, to);
            settled.push(o.id);
        }
    }
    changes.splice(0..0, made);
    bundle_anew(doc, space, changes, &settled);
}

/// The rails among the inserts of `changes`, copies of others, go into new bundles in
/// `space`, one for each they came from; the first becomes active (MFG-025).
pub fn rebundle(doc: &Document, space: ObjectId, changes: &mut Vec<Change>) {
    bundle_anew(doc, space, changes, &[]);
}

/// As [`rebundle`], but for the rails `settled`.
fn bundle_anew(doc: &Document, space: ObjectId, changes: &mut Vec<Change>, settled: &[ObjectId]) {
    let copied = |o: &Object| is(o) && !settled.contains(&o.id);
    let mut map: HashMap<String, ObjectId> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    for c in changes.iter() {
        if let Change::Insert(o) = c
            && copied(o)
        {
            let from = o.text(BUNDLE_KEY).to_string();
            if !order.contains(&from) {
                order.push(from);
            }
        }
    }
    let mut made = Vec::new();
    for from in order {
        // Numbered on from those `changes` makes already.
        let mut pending: Vec<Change> = changes.clone();
        pending.extend(made.iter().cloned());
        let (b, c) = new_bundle(doc, space, &pending);
        made.push(c);
        if map.is_empty() && settled.is_empty() {
            made.push(activate(space, b));
        }
        map.insert(from, b);
    }
    for c in changes.iter_mut() {
        if let Change::Insert(o) = c
            && copied(o)
            && let Some(b) = map.get(o.text(BUNDLE_KEY))
        {
            o.props
                .insert_raw(BUNDLE_KEY, 0, Value::Text(b.to_string()));
        }
    }
    // The bundles stand before the rails that name them.
    changes.splice(0..0, made);
}

/// Unite (MFG-025): rail `id` leaves its bundle and is an ordinary placement.
pub fn unite(id: ObjectId) -> Vec<Change> {
    [BUNDLE_KEY, COPPER_KEY]
        .into_iter()
        .map(|key| Change::SetProp {
            id,
            key: key.into(),
            slot: 0,
            value: None,
        })
        .collect()
}

// --- Placing and reshaping (MFG-024, MFG-026) ---------------------------------------------

/// How a rail goes onto its surface (MFG-024).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Placing {
    /// Turned about the first leg by 180 degrees: behind the surface.
    pub behind: bool,
    /// Into a new bundle.
    pub new_bundle: bool,
    /// Else into this one, which becomes the active one.
    pub bundle: Option<ObjectId>,
    /// Its shape is not to be changed.
    pub prefabricated: bool,
    /// Takes over the cut-outs of the rail below (MFG-027).
    pub multiple: bool,
}

/// Where a rail goes on `surface` with its handle at `at`, in the coordinates of the
/// surface's item.
pub fn placed_at(surface: &Object, at: (f64, f64), behind: bool) -> Rigid {
    let turn = if behind { 180.0 } else { 0.0 };
    p3::placement(surface).then_inner(&Rigid {
        translation: v3(at.0, at.1, 0.0),
        rotation: Quat::axis_angle(v3(1.0, 0.0, 0.0), turn),
    })
}

/// Place busbar (bending) (MFG-024): rail `rail` on mounting surface `surface` with its handle
/// at `at` (surface coordinates), lying parallel to the surface.
pub fn place(
    doc: &Document,
    surface: &Object,
    at: (f64, f64),
    rail: &Rail,
    how: Placing,
    store: &mut Store<'_>,
) -> Result<(ObjectId, Vec<Change>), String> {
    if lg::kind(surface) != Some(Kind::MountingSurface) {
        return Err("Place busbars on a mounting surface".into());
    }
    rail.check()?;
    let parent = surface
        .parent
        .ok_or("The mounting surface is not on an item")?;
    let space = doc
        .get(parent)
        .and_then(|o| p3::layout_space_of(doc, o))
        .ok_or("The mounting surface is in no layout space")?;
    let mut changes = Vec::new();
    let named = how.bundle.filter(|_| !how.new_bundle);
    let bundle = match named {
        Some(b) => {
            if active(doc, space) != Some(b) {
                changes.push(activate(space, b));
            }
            b
        }
        None => joining(doc, space, how.new_bundle, &mut changes),
    };
    let frame = placed_at(surface, at, how.behind);
    let hash = store(&rail.model())?;
    let mut o = p3::new_item(parent, "Busbar", &hash, &frame, DEFINITION);
    for (k, v) in [
        (COPPER_KEY, Value::Bool(true)),
        (MULTIPLE_KEY, Value::Bool(how.multiple)),
        (PREFABRICATED_KEY, Value::Bool(how.prefabricated)),
        (BUNDLE_KEY, Value::Text(bundle.to_string())),
    ]
    .into_iter()
    .chain(rail.stored())
    {
        o.props.insert_raw(k, 0, v);
    }
    let id = o.id;
    changes.push(Change::Insert(o));
    changes.extend(surfaces_of(rail, id).map(Change::Insert));
    Ok((id, changes))
}

/// The mounting surfaces rail `rail` has as item `id`: both wide sides of each leg.
fn surfaces_of(rail: &Rail, id: ObjectId) -> impl Iterator<Item = Object> {
    let sides = |k| [Side::Front, Side::Back].map(|s| rail.surface(id, k, s));
    let all: Vec<Object> = (0..rail.legs().len()).flat_map(sides).flatten().collect();
    all.into_iter()
}

/// Reshape (MFG-026): rail item `id` takes the shape `new`. Its model is made again; its
/// legs' surfaces go with their legs, and the cut-outs on them stay where they are in the
/// copper. Refused for prefabricated rails and by the rail's own checks.
pub fn reshape(
    doc: &Document,
    id: ObjectId,
    new: &Reshaped,
    store: &mut Store<'_>,
) -> Result<Vec<Change>, String> {
    let o = doc
        .get(id)
        .filter(|o| is(o))
        .ok_or("Select a bent busbar")?;
    if prefabricated(o) {
        return Err(
            "The busbar is prefabricated: its length, angles and bends cannot change".into(),
        );
    }
    new.rail.check()?;
    let hash = store(&new.rail.model())?;
    let mut changes: Vec<Change> = new
        .rail
        .stored()
        .into_iter()
        .map(|(k, v)| Change::set(id, k, v))
        .collect();
    changes.push(Change::set(id, p3::MODEL_KEY, Value::Text(hash)));
    let old = leg_surfaces(doc, id);
    let mut now: HashMap<String, ObjectId> = HashMap::new();
    for s in surfaces_of(&new.rail, id) {
        let name = s.text(lg::NAME_KEY).to_string();
        match old.iter().find(|(o, ..)| o.text(lg::NAME_KEY) == name) {
            Some((o, ..)) => {
                now.insert(name, o.id);
                changes.extend(
                    s.props
                        .iter()
                        .filter(|(k, slot, v)| o.props.get(k, *slot) != Some(v))
                        .map(|(k, _, v)| Change::set(o.id, k, v.clone())),
                );
            }
            None => {
                now.insert(name, s.id);
                changes.push(Change::Insert(s));
            }
        }
    }
    let mut gone = Vec::new();
    for (surface, leg, side) in &old {
        let stays = now.get(surface.text(lg::NAME_KEY)) == Some(&surface.id);
        for on in doc.children(surface.id) {
            let placed = dr::cutout_of(on).and_then(|(c, _)| {
                let (leg, x) = new.place(*leg, c.at.0)?;
                Some((now.get(&surface_name(leg, *side))?, x, c))
            });
            match placed {
                Some((to, x, c)) => {
                    if *to != surface.id {
                        changes.push(Change::SetParent {
                            id: on.id,
                            parent: Some(*to),
                        });
                    }
                    changes.extend(dr::shift_cutout(on, x - c.at.0, 0.0));
                }
                None if !stays => gone.extend(crate::command::remove_subtree(doc, on.id)),
                None => {}
            }
        }
        if !stays {
            gone.push(Change::Remove(surface.id));
        }
    }
    changes.extend(gone);
    Ok(changes)
}

/// The mounting surfaces of the legs of rail `id`, with their leg and side.
pub fn leg_surfaces(doc: &Document, id: ObjectId) -> Vec<(&Object, usize, Side)> {
    lg::of_item(doc, id)
        .into_iter()
        .filter(|o| lg::kind(o) == Some(Kind::MountingSurface))
        .filter_map(|o| of_surface(o.text(lg::NAME_KEY)).map(|(leg, side)| (o, leg, side)))
        .collect()
}

// --- Taking over cut-outs (MFG-027) --------------------------------------------------------

/// The cut-outs rail `upper` takes over: of the rail it lies on, where their legs touch, and
/// of the rails its surfaces were given, wherever they are; both only where the legs are
/// parallel and the hole lies on the leg whole. They are derived and end when the rails part.
/// None for a rail that holds them as its own.
pub fn inherited(doc: &Document, upper: &Object) -> Vec<(ObjectId, Cutout)> {
    if flag(upper, HELD_KEY) {
        return Vec::new();
    }
    taken_over(doc, upper, &mut vec![upper.id])
}

fn taken_over(
    doc: &Document,
    upper: &Object,
    through: &mut Vec<ObjectId>,
) -> Vec<(ObjectId, Cutout)> {
    let below = upper
        .parent
        .and_then(|p| doc.get(p))
        .filter(|o| is(o) && flag(upper, MULTIPLE_KEY));
    let mut out: Vec<(ObjectId, Cutout)> = Vec::new();
    for (u, ..) in leg_surfaces(doc, upper.id) {
        let given = u
            .text(SOURCES_KEY)
            .split(';')
            .filter_map(ObjectId::parse)
            .filter_map(|id| doc.get(id).filter(|o| is(o)));
        for (lower, touching) in below
            .map(|o| (o, true))
            .into_iter()
            .chain(given.map(|o| (o, false)))
        {
            if through.contains(&lower.id) {
                continue;
            }
            through.push(lower.id);
            let all = cut_outs(doc, lower, through);
            through.pop();
            let depths = [upper, lower].map(|o| rail(o).map_or(0.0, |r| r.thickness));
            for (s, c) in all {
                let Some(s) = doc.get(s) else { continue };
                let Some((c, z)) = across(doc, s, u, &c) else {
                    continue;
                };
                // Both surfaces face the same way: the rails touch when one's surface lies
                // its own thickness before the other's.
                let touches = (z + depths[0]).abs() < 0.5 || (z - depths[1]).abs() < 0.5;
                let known = |(o, k): &(ObjectId, Cutout)| {
                    *o == u.id && (k.at.0 - c.at.0).hypot(k.at.1 - c.at.1) < 1e-3
                };
                if (touches || !touching) && !out.iter().any(known) {
                    out.push((u.id, c));
                }
            }
        }
    }
    out
}

/// Every cut-out of rail `o`, those it takes over with them.
fn cut_outs(doc: &Document, o: &Object, through: &mut Vec<ObjectId>) -> Vec<(ObjectId, Cutout)> {
    let mut out: Vec<(ObjectId, Cutout)> = leg_surfaces(doc, o.id)
        .into_iter()
        .flat_map(|(s, ..)| doc.children(s.id).map(move |c| (s.id, c)))
        .filter(|(_, c)| !flag(c, TAKEN_KEY))
        .filter_map(|(s, c)| Some((s, dr::cutout_of(c)?.0)))
        .collect();
    out.extend(taken_over(doc, o, through));
    out
}

/// Cut-out `c` of surface `s` seen through surface `u`, and how far before `u` it lies; none
/// unless both face the same way and it lies on `u` whole.
fn across(doc: &Document, s: &Object, u: &Object, c: &Cutout) -> Option<(Cutout, f64)> {
    let to = lg::world(doc, u).inverse().then_inner(&lg::world(doc, s));
    if to.apply_direction(v3(0.0, 0.0, 1.0)).z < 1.0 - 1e-6 {
        return None;
    }
    let at = to.apply(v3(c.at.0, c.at.1, 0.0));
    let x = to.apply_direction(v3(1.0, 0.0, 0.0));
    let c = Cutout {
        at: (at.x, at.y),
        angle: if c.kind.turns() {
            (c.angle + x.y.atan2(x.x).to_degrees()).rem_euclid(360.0)
        } else {
            c.angle
        },
        ..c.clone()
    };
    let edge = lg::outline(u);
    let (from, to) = edge.iter().fold((f64::MAX, f64::MIN), |(a, b), (x, _)| {
        (a.min(*x), b.max(*x))
    });
    let high = edge.iter().fold(0.0_f64, |h, (_, y)| h.max(*y));
    let whole = dr::symbol(&c, None)
        .iter()
        .flatten()
        .all(|p| (from - 1e-6..=to + 1e-6).contains(&p.x) && (-1e-6..=high + 1e-6).contains(&p.y));
    whole.then_some((c, at.z))
}

/// Update multiple cut-outs (MFG-027): surface `target` and the rails of its bundle lying
/// between take over the cut-outs of the rails `sources` from now on.
pub fn give(doc: &Document, sources: &[ObjectId], target: ObjectId) -> Result<Vec<Change>, String> {
    let t = doc
        .get(target)
        .filter(|t| of_surface(t.text(lg::NAME_KEY)).is_some())
        .ok_or("Pick a leg of a bent busbar")?;
    let item = t
        .parent
        .and_then(|p| doc.get(p))
        .filter(|o| is(o))
        .ok_or("Pick a leg of a bent busbar")?;
    let from: Vec<&Object> = sources
        .iter()
        .filter_map(|id| doc.get(*id))
        .filter(|o| is(o) && o.id != item.id)
        .collect();
    if from.is_empty() {
        return Err("Select the busbars whose cut-outs are taken over".into());
    }
    let mut to = vec![t];
    let tw = lg::world(doc, t);
    let facing = |s: &Object| {
        let inner = tw.inverse().then_inner(&lg::world(doc, s));
        (inner.apply_direction(v3(0.0, 0.0, 1.0)).z > 1.0 - 1e-6).then_some(inner.translation.z)
    };
    // How far before the target the sources lie.
    let reach: Vec<f64> = from
        .iter()
        .flat_map(|o| leg_surfaces(doc, o.id))
        .filter_map(|(s, ..)| facing(s))
        .collect();
    if reach.is_empty() {
        return Err("The busbars are not parallel".into());
    }
    if let Some(bundle) = bundle_of(item) {
        for o in rails_of(doc, bundle) {
            if o.id == item.id || from.iter().any(|f| f.id == o.id) {
                continue;
            }
            let between = |z: f64| {
                reach
                    .iter()
                    .any(|r| (0.0_f64.min(*r)..=0.0_f64.max(*r)).contains(&z))
            };
            to.extend(
                leg_surfaces(doc, o.id)
                    .into_iter()
                    .filter(|(s, ..)| facing(s).is_some_and(between))
                    .map(|(s, ..)| s),
            );
        }
    }
    Ok(to
        .into_iter()
        .map(|s| {
            let mut all: Vec<String> = s
                .text(SOURCES_KEY)
                .split(';')
                .filter(|t| !t.is_empty())
                .map(String::from)
                .collect();
            for f in &from {
                let id = f.id.to_string();
                if !all.contains(&id) {
                    all.push(id);
                }
            }
            Change::set(s.id, SOURCES_KEY, Value::Text(all.join(";")))
        })
        .collect())
}

/// What every rail of layout space `space` takes over, worked out again (MFG-027): with
/// `hold` it stands on them as cut-outs that stay until this runs again, else it follows
/// what is below at any time.
pub fn update_taken_over(doc: &Document, space: ObjectId, hold: bool) -> Vec<Change> {
    let mut out = Vec::new();
    for o in p3::items_in(doc, space).into_iter().filter(|o| is(o)) {
        let surfaces = leg_surfaces(doc, o.id);
        let taken = surfaces
            .iter()
            .flat_map(|(s, ..)| doc.children(s.id))
            .filter(|c| flag(c, TAKEN_KEY));
        out.extend(taken.map(|c| Change::Remove(c.id)));
        if hold {
            for (s, c) in taken_over(doc, o, &mut vec![o.id]) {
                let made = doc.get(s).map(|s| dr::insert(doc, s, &c));
                // In a restricted area there is no cut-out, taken over or not.
                if let Some(Ok(mut c)) = made {
                    c.props.insert_raw(TAKEN_KEY, 0, Value::Bool(true));
                    out.push(Change::Insert(c));
                }
            }
        }
        if flag(o, HELD_KEY) != hold {
            out.push(Change::set(o.id, HELD_KEY, Value::Bool(hold)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::copper_rail::End;
    use crate::props::{PropertyRegistry, class};
    use seized_geom::model3d::Model;

    /// A rail lying flat, 30 x 5.
    fn straight(l: f64) -> Rail {
        Rail::in_plane(
            &[(0.0, 0.0), (l, 0.0)],
            Style::Edgewise,
            10.0,
            (30.0, 5.0),
            0.0,
        )
    }

    const HOW: Placing = Placing {
        behind: false,
        new_bundle: false,
        bundle: None,
        prefabricated: false,
        multiple: true,
    };

    struct Fixture {
        s: Session,
        space: ObjectId,
        surface: ObjectId,
    }

    fn store() -> impl FnMut(&Model) -> Result<String, String> {
        let mut n = 0u32;
        move |_m: &Model| {
            n += 1;
            Ok(format!("{n:064x}"))
        }
    }

    fn fixture(turn: Rigid) -> Fixture {
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let (space, c) = crate::layout_space::create(&s.doc, root_id, "1", "").unwrap();
        s.commit("ls", vec![c]).unwrap();
        let mut st = store();
        let (panel, c) = crate::mechanics3d::mounting_panel(
            &s.doc,
            &[],
            space,
            &turn,
            (800.0, 600.0, 3.0),
            &mut st,
        )
        .unwrap();
        s.commit("panel", c).unwrap();
        let surface = lg::of_item(&s.doc, panel)
            .into_iter()
            .find(|o| lg::kind(o) == Some(Kind::MountingSurface))
            .unwrap()
            .id;
        Fixture { s, space, surface }
    }

    #[test]
    fn a_rail_placed_on_a_vertical_surface_lies_parallel_to_it() {
        // MFG-024 AC: near a vertical surface the rail turns parallel to it.
        let upright = Rigid::from_frame(
            v3(0.0, 0.0, 0.0),
            v3(1.0, 0.0, 0.0),
            v3(0.0, 0.0, 1.0),
            v3(0.0, -1.0, 0.0),
        );
        let mut f = fixture(upright);
        let sf = f.s.doc.get(f.surface).unwrap().clone();
        let mut st = store();
        let (id, c) = place(
            &f.s.doc,
            &sf,
            (100.0, 100.0),
            &straight(300.0),
            HOW,
            &mut st,
        )
        .unwrap();
        f.s.commit("place", c).unwrap();
        let o = f.s.doc.get(id).unwrap();
        let rail_z = p3::world(&f.s.doc, o).apply_direction(v3(0.0, 0.0, 1.0));
        let surface_z = lg::world(&f.s.doc, &sf).apply_direction(v3(0.0, 0.0, 1.0));
        assert!((rail_z.dot(surface_z) - 1.0).abs() < 1e-9);
        assert!(surface_z.z.abs() < 1e-9, "the surface is vertical");
        // One bundle, active.
        assert_eq!(bundles(&f.s.doc, f.space).len(), 1);
        assert_eq!(active(&f.s.doc, f.space), bundle_of(o));
    }

    #[test]
    fn prefabricated_rails_refuse_change_length_and_copies_make_new_bundles() {
        // MFG-023 AC: a prefabricated rail refuses Change length. MFG-025 AC: a copied
        // bundle of two rails pastes as a new bundle.
        let mut f = fixture(Rigid::IDENTITY);
        let sf = f.s.doc.get(f.surface).unwrap().clone();
        let mut st = store();
        let (a, c) = place(
            &f.s.doc,
            &sf,
            (100.0, 100.0),
            &straight(300.0),
            HOW,
            &mut st,
        )
        .unwrap();
        f.s.commit("a", c).unwrap();
        let (b, c) = place(
            &f.s.doc,
            &sf,
            (100.0, 200.0),
            &straight(300.0),
            HOW,
            &mut st,
        )
        .unwrap();
        f.s.commit("b", c).unwrap();
        let first = bundle_of(f.s.doc.get(a).unwrap()).unwrap();
        assert_eq!(bundle_of(f.s.doc.get(b).unwrap()), Some(first));
        // Change length works, then not once prefabricated.
        let longer = rail(f.s.doc.get(a).unwrap())
            .unwrap()
            .change_length(End::End, 50.0)
            .unwrap();
        let c = reshape(&f.s.doc, a, &longer, &mut st).unwrap();
        f.s.commit("len", c).unwrap();
        let o = f.s.doc.get(a).unwrap();
        assert!((rail(o).unwrap().legs()[0].length - 350.0).abs() < 1e-9);
        f.s.commit(
            "prefab",
            vec![Change::set(a, PREFABRICATED_KEY, Value::Bool(true))],
        )
        .unwrap();
        let longer = rail(f.s.doc.get(a).unwrap())
            .unwrap()
            .change_length(End::End, 50.0)
            .unwrap();
        assert!(reshape(&f.s.doc, a, &longer, &mut st).is_err());
        // Copies of both go into one new bundle.
        let mut c: Vec<Change> = [a, b]
            .iter()
            .map(|id| {
                let mut o = f.s.doc.get(*id).unwrap().clone();
                o.id = ObjectId::new();
                Change::Insert(o)
            })
            .collect();
        rebundle(&f.s.doc, f.space, &mut c);
        f.s.commit("copy", c).unwrap();
        let all: Vec<ObjectId> = bundles(&f.s.doc, f.space).iter().map(|b| b.id).collect();
        assert_eq!(all, [first, all[1]]);
        assert_eq!(rails_of(&f.s.doc, all[1]).len(), 2);
        assert_eq!(active(&f.s.doc, f.space), Some(all[1]));
        // Moved, a whole bundle stays one; a single rail joins the active bundle, and the
        // last one to go takes the empty bundle along.
        assert!(moved(&f.s.doc, &[a, b]).is_empty());
        let c = moved(&f.s.doc, &[a]);
        f.s.commit("a joins", c).unwrap();
        assert_eq!(bundle_of(f.s.doc.get(a).unwrap()), Some(all[1]));
        f.s.commit("b's is active", vec![activate(f.space, all[1])])
            .unwrap();
        let others = rails_of(&f.s.doc, all[1]);
        let mut both = vec![others[0].id, b];
        both.dedup();
        let c = moved(&f.s.doc, &both);
        f.s.commit("b joins", c).unwrap();
        assert_eq!(rails_of(&f.s.doc, all[1]).len(), 4);
        assert!(f.s.doc.get(first).is_none());
    }

    #[test]
    fn a_hole_in_rail_a_shows_on_rail_b_until_a_goes() {
        // MFG-027 AC: a hole in rail A shows on B placed on it; deleting A removes it.
        let mut f = fixture(Rigid::IDENTITY);
        let sf = f.s.doc.get(f.surface).unwrap().clone();
        let mut st = store();
        let (a, c) = place(
            &f.s.doc,
            &sf,
            (100.0, 100.0),
            &straight(300.0),
            HOW,
            &mut st,
        )
        .unwrap();
        f.s.commit("a", c).unwrap();
        let leg = lg::of_item(&f.s.doc, a)
            .into_iter()
            .find(|o| lg::kind(o) == Some(Kind::MountingSurface))
            .unwrap()
            .clone();
        let hole = Cutout {
            kind: dr::DrillType::Drill,
            subtype: dr::Subtype::Square,
            at: (50.0, 15.0),
            angle: 0.0,
            dimensions: [9.0, 0.0, 0.0],
            outline: String::new(),
            always: false,
        };
        let o = dr::insert(&f.s.doc, &leg, &hole).unwrap();
        f.s.commit("hole", vec![Change::Insert(o)]).unwrap();
        // B's centre line along A's, so their legs coincide.
        let (b, c) = place(&f.s.doc, &leg, (0.0, 15.0), &straight(200.0), HOW, &mut st).unwrap();
        f.s.commit("b", c).unwrap();
        let ob = f.s.doc.get(b).unwrap();
        let got = inherited(&f.s.doc, ob);
        assert_eq!(got.len(), 1, "{got:?}");
        assert!((got[0].1.at.0 - 50.0).abs() < 1e-6 && (got[0].1.at.1 - 15.0).abs() < 1e-6);
        // A deleted: B lies on nothing copper and inherits nothing.
        let mut ob = ob.clone();
        ob.parent = Some(f.space);
        assert!(inherited(&f.s.doc, &ob).is_empty());
        f.s.commit("del", vec![Change::Remove(a)]).unwrap();
        assert!(f.s.doc.get(a).is_none());
    }

    fn hole(x: f64) -> Cutout {
        Cutout {
            kind: dr::DrillType::Drill,
            subtype: dr::Subtype::Square,
            at: (x, 15.0),
            angle: 0.0,
            dimensions: [9.0, 0.0, 0.0],
            outline: String::new(),
            always: false,
        }
    }

    fn leg(doc: &Document, rail: ObjectId, k: usize, side: Side) -> Object {
        let all = leg_surfaces(doc, rail);
        let (s, ..) = all.iter().find(|(_, l, s)| (*l, *s) == (k, side)).unwrap();
        (*s).clone()
    }

    #[test]
    fn holes_stay_in_the_copper_when_the_rail_is_bent() {
        // MFG-026: a bend at 200 mm; the holes at 50 and at 300 mm keep their places, the
        // second one on the new leg, 100 mm from its start. Taken away again they are back.
        let mut f = fixture(Rigid::IDENTITY);
        let sf = f.s.doc.get(f.surface).unwrap().clone();
        let mut st = store();
        let (a, c) = place(
            &f.s.doc,
            &sf,
            (100.0, 100.0),
            &straight(500.0),
            HOW,
            &mut st,
        )
        .unwrap();
        f.s.commit("a", c).unwrap();
        let on = leg(&f.s.doc, a, 0, Side::Front);
        for x in [50.0, 300.0] {
            let o = dr::insert(&f.s.doc, &on, &hole(x)).unwrap();
            f.s.commit("hole", vec![Change::Insert(o)]).unwrap();
        }
        let holes = |doc: &Document| -> Vec<(usize, f64)> {
            let mut v: Vec<(usize, f64)> = leg_surfaces(doc, a)
                .iter()
                .flat_map(|(s, k, _)| doc.children(s.id).map(move |c| (*k, c)))
                .filter_map(|(k, c)| Some((k, dr::cutout_of(c)?.0.at.0)))
                .collect();
            v.sort_by(|a, b| a.partial_cmp(b).unwrap());
            v
        };
        let bent = rail(f.s.doc.get(a).unwrap())
            .unwrap()
            .insert_bend(200.0, 90.0, Side::Front, 10.0, End::Start)
            .unwrap();
        let c = reshape(&f.s.doc, a, &bent, &mut st).unwrap();
        f.s.commit("bend", c).unwrap();
        assert_eq!(holes(&f.s.doc), [(0, 50.0), (1, 100.0)]);
        assert_eq!(leg_surfaces(&f.s.doc, a).len(), 4);
        let longer = bent.rail.change_length(End::Start, 20.0).unwrap();
        let c = reshape(&f.s.doc, a, &longer, &mut st).unwrap();
        f.s.commit("longer", c).unwrap();
        assert_eq!(holes(&f.s.doc), [(0, 70.0), (1, 100.0)]);
        let flat = longer.rail.change_angle(0, 0.0, End::Start).unwrap();
        let c = reshape(&f.s.doc, a, &flat, &mut st).unwrap();
        f.s.commit("flat", c).unwrap();
        assert_eq!(holes(&f.s.doc), [(0, 70.0), (0, 320.0)]);
        assert_eq!(leg_surfaces(&f.s.doc, a).len(), 2);
    }

    #[test]
    fn cut_outs_are_given_through_a_bundle_and_held_when_asked() {
        // MFG-027: B lies on A, C on B: the hole goes through all three. D stands apart and
        // is given it. Held, they stay as they are until updated.
        let mut f = fixture(Rigid::IDENTITY);
        let sf = f.s.doc.get(f.surface).unwrap().clone();
        let mut st = store();
        let (a, c) = place(
            &f.s.doc,
            &sf,
            (100.0, 100.0),
            &straight(300.0),
            HOW,
            &mut st,
        )
        .unwrap();
        f.s.commit("a", c).unwrap();
        let mut on = |f: &mut Fixture, lower: ObjectId, x: f64| {
            let s = leg(&f.s.doc, lower, 0, Side::Front);
            let (id, c) = place(&f.s.doc, &s, (x, 15.0), &straight(200.0), HOW, &mut st).unwrap();
            f.s.commit("on", c).unwrap();
            id
        };
        let b = on(&mut f, a, 20.0);
        let c3 = on(&mut f, b, 0.0);
        let mut st = store();
        let (d, c) = place(
            &f.s.doc,
            &sf,
            (100.0, 100.0),
            &straight(300.0),
            HOW,
            &mut st,
        )
        .unwrap();
        f.s.commit("d", c).unwrap();
        let mut lifted = p3::placement(f.s.doc.get(d).unwrap());
        lifted.translation.z += 100.0;
        let mut o = f.s.doc.get(d).unwrap().clone();
        p3::put(&mut o, &lifted);
        let set: Vec<Change> = o
            .props
            .iter()
            .map(|(k, _, v)| Change::set(d, k, v.clone()))
            .collect();
        f.s.commit("lift", set).unwrap();
        let o = dr::insert(&f.s.doc, &leg(&f.s.doc, a, 0, Side::Front), &hole(100.0)).unwrap();
        f.s.commit("hole", vec![Change::Insert(o)]).unwrap();
        let at = |doc: &Document, id: ObjectId| -> Vec<f64> {
            inherited(doc, doc.get(id).unwrap())
                .iter()
                .map(|(_, c)| c.at.0)
                .collect()
        };
        assert_eq!(
            (at(&f.s.doc, b), at(&f.s.doc, c3)),
            (vec![80.0], vec![80.0])
        );
        assert!(at(&f.s.doc, d).is_empty());
        let target = leg(&f.s.doc, d, 0, Side::Front);
        let c = give(&f.s.doc, &[a], target.id).unwrap();
        f.s.commit("give", c).unwrap();
        assert_eq!(at(&f.s.doc, d), [100.0]);
        // Held: a second hole reaches nobody before the update.
        let c = update_taken_over(&f.s.doc, f.space, true);
        f.s.commit("hold", c).unwrap();
        assert!(at(&f.s.doc, b).is_empty(), "stands on it instead");
        let own = |doc: &Document, id: ObjectId| {
            let s = leg(doc, id, 0, Side::Front).id;
            doc.children(s)
                .filter(|c| dr::cutout_of(c).is_some())
                .count()
        };
        assert_eq!(own(&f.s.doc, b), 1);
        let o = dr::insert(&f.s.doc, &leg(&f.s.doc, a, 0, Side::Front), &hole(60.0)).unwrap();
        f.s.commit("hole", vec![Change::Insert(o)]).unwrap();
        assert_eq!(own(&f.s.doc, c3), 1);
        let c = update_taken_over(&f.s.doc, f.space, true);
        f.s.commit("again", c).unwrap();
        assert_eq!((own(&f.s.doc, c3), own(&f.s.doc, d)), (2, 2));
        let c = update_taken_over(&f.s.doc, f.space, false);
        f.s.commit("follow", c).unwrap();
        assert_eq!((own(&f.s.doc, d), at(&f.s.doc, d).len()), (0, 2));
    }
}
