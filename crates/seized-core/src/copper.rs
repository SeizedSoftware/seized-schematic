//! Copper busbars (T8.26, ADR-0127; spec MFG-021…MFG-027): bent rails following a form, their
//! model and leg surfaces, placing them on a mounting surface, reshaping them, copper
//! bundles, and the cut-outs a rail inherits from the rail it is mounted on.

use seized_geom::model3d::{Model, Quat, Rigid};
use seized_geom::view3d::v3;

use crate::command::Change;
use crate::drilling::{self as dr, Cutout};
use crate::logic3d::{self as lg, Kind};
use crate::mechanics3d::Store;
use crate::object::{Document, Object, ObjectId};
use crate::placement3d as p3;
use crate::value::Value;

/// Marks a bent busbar.
pub const COPPER_KEY: &str = "copper3d";
/// Its path in its XY plane, `x,y;x,y;…`.
pub const PATH_KEY: &str = "copper3d_path";
pub const RADIUS_KEY: &str = "copper3d_radius";
/// Each bend's own radius, `;`-separated; empty entries take the rail's radius (MFG-029).
pub const BEND_RADII_KEY: &str = "copper3d_bend_radii";
/// `flat` or `edgewise`.
pub const STYLE_KEY: &str = "copper3d_style";
pub const WIDTH_KEY: &str = "copper3d_width";
pub const THICKNESS_KEY: &str = "copper3d_thickness";
/// The part's delivery length; 0: none.
pub const DELIVERY_KEY: &str = "copper3d_delivery_length";
pub const BUNDLE_KEY: &str = "copper3d_bundle";
/// The catalogue's per-placement flag (MFG-023).
pub const PREFABRICATED_KEY: &str = "prefabricated";
/// Busbars' function definition (FDEF-045).
pub const DEFINITION: &str = "mechanics/current_distribution/busbar/rail/busbar";

/// A copper bundle (MFG-025) under its layout space.
pub const BUNDLE_CLASS: &str = "copper_bundle";
pub const BUNDLE_NAME_KEY: &str = "copper_bundle_name";
pub const BUNDLE_NUMBER_KEY: &str = "copper_bundle_number";
/// On a layout space: its active bundle.
pub const ACTIVE_KEY: &str = "copper_active_bundle";
/// User setting: rails inherit the cut-outs of the rails they lie on (MFG-027).
pub const INHERIT_SETTING: &str = "user.copper.automatic_multiple_cut_out";

/// How a rail is bent (MFG-024).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    /// Around the width edge: the width stands out of the path's plane.
    Flat,
    /// Around the thickness edge: the thickness stands out of the plane.
    Edgewise,
}

impl Style {
    pub fn key(self) -> &'static str {
        match self {
            Style::Flat => "flat",
            Style::Edgewise => "edgewise",
        }
    }
}

/// A bent rail's geometry (ADR-0127).
#[derive(Debug, Clone, PartialEq)]
pub struct Rail {
    pub path: Vec<(f64, f64)>,
    pub radius: f64,
    /// Bend k's own radius where set and positive; else `radius` (MFG-029).
    pub radii: Vec<f64>,
    pub style: Style,
    pub width: f64,
    pub thickness: f64,
    /// 0: no limit.
    pub delivery: f64,
}

/// Which end of a rail (MFG-026).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Start,
    End,
}

fn sub(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    (a.0 - b.0, a.1 - b.1)
}

fn len(a: (f64, f64)) -> f64 {
    a.0.hypot(a.1)
}

fn rotate_about(p: (f64, f64), c: (f64, f64), deg: f64) -> (f64, f64) {
    let (s, co) = deg.to_radians().sin_cos();
    let (x, y) = sub(p, c);
    (c.0 + x * co - y * s, c.1 + x * s + y * co)
}

impl Rail {
    /// The extent in the path's plane (across a leg) and out of it.
    pub fn extents(&self) -> (f64, f64) {
        match self.style {
            Style::Flat => (self.thickness, self.width),
            Style::Edgewise => (self.width, self.thickness),
        }
    }

    /// The legs' lengths.
    pub fn legs(&self) -> Vec<f64> {
        self.path.windows(2).map(|w| len(sub(w[1], w[0]))).collect()
    }

    /// The signed turning angle at each bend, degrees (counter-clockwise positive).
    pub fn bends(&self) -> Vec<f64> {
        self.path
            .windows(3)
            .map(|w| {
                let (a, b) = (sub(w[1], w[0]), sub(w[2], w[1]));
                (a.0 * b.1 - a.1 * b.0)
                    .atan2(a.0 * b.0 + a.1 * b.1)
                    .to_degrees()
            })
            .collect()
    }

    /// Bend `k`'s radius: its own, else the rail's (MFG-029).
    pub fn bend_radius(&self, k: usize) -> f64 {
        self.radii
            .get(k)
            .copied()
            .filter(|r| *r > 0.0)
            .unwrap_or(self.radius)
    }

    /// The neutral-axis radius of bend `k`.
    fn neutral(&self, k: usize) -> f64 {
        self.bend_radius(k) + self.extents().0 / 2.0
    }

    /// Bend `k`'s tangent length: how far its arc starts before the bend point.
    pub fn tangent(&self, k: usize) -> f64 {
        self.bends().get(k).map_or(0.0, |d| {
            self.neutral(k) * (d.abs().to_radians() / 2.0).tan()
        })
    }

    /// Bend `k`'s arc on the neutral axis.
    pub fn arc(&self, k: usize) -> f64 {
        self.bends()
            .get(k)
            .map_or(0.0, |d| self.neutral(k) * d.abs().to_radians())
    }

    /// The unfolded length (ADR-0127): the legs, less each bend's two tangents, plus its arc
    /// on the neutral axis.
    pub fn unfolded_length(&self) -> f64 {
        self.legs().iter().sum::<f64>()
            + (0..self.bends().len())
                .map(|k| self.arc(k) - 2.0 * self.tangent(k))
                .sum::<f64>()
    }

    /// The checks every rail passes (MFG-023): a path of at least one leg, a cross-section,
    /// legs long enough for their bends, within the delivery length.
    pub fn check(&self) -> Result<(), String> {
        if self.width <= 0.0 || self.thickness <= 0.0 {
            return Err(
                "The part has no width and depth: it cannot be bent (a user-defined outline is not bendable)"
                    .into(),
            );
        }
        let legs = self.legs();
        if legs.is_empty() || legs.iter().any(|l| *l <= 1e-9) {
            return Err("The rail needs legs of a length".into());
        }
        for (k, l) in legs.iter().enumerate() {
            let need = if k == 0 { 0.0 } else { self.tangent(k - 1) } + self.tangent(k);
            if *l + 1e-9 < need {
                return Err(format!("Leg {} is too short for its bends", k + 1));
            }
        }
        if self.delivery > 0.0 && self.unfolded_length() > self.delivery + 1e-9 {
            return Err(format!(
                "The rail would be longer than its delivery length of {} mm: connect another rail",
                self.delivery
            ));
        }
        Ok(())
    }

    /// Change length (MFG-026): the first or last leg longer by `delta` (negative: shorter).
    pub fn change_length(&self, end: End, delta: f64) -> Rail {
        let mut r = self.clone();
        let n = r.path.len();
        let (k, from) = match end {
            End::Start => (0, 1),
            End::End => (n - 1, n - 2),
        };
        let d = sub(r.path[k], r.path[from]);
        let l = len(d).max(1e-12);
        r.path[k] = (r.path[k].0 + d.0 / l * delta, r.path[k].1 + d.1 / l * delta);
        r
    }

    /// Change angle (MFG-026): bend `bend` (0 is the first) turned to `degrees`, the legs after
    /// it turning about its point.
    pub fn change_angle(&self, bend: usize, degrees: f64) -> Result<Rail, String> {
        let current = *self.bends().get(bend).ok_or("No such bend")?;
        let mut r = self.clone();
        let c = r.path[bend + 1];
        let turn = degrees - current;
        for p in r.path.iter_mut().skip(bend + 2) {
            *p = rotate_about(*p, c, turn);
        }
        Ok(r)
    }

    /// Change bending position (MFG-026): bend `bend`'s point moved `distance` along the leg
    /// before it (`forward` false, toward the start) or after it; the other points stay.
    pub fn move_bend(&self, bend: usize, forward: bool, distance: f64) -> Result<Rail, String> {
        let k = bend + 1;
        if k + 1 >= self.path.len() {
            return Err("No such bend".into());
        }
        let toward = if forward {
            self.path[k + 1]
        } else {
            self.path[k - 1]
        };
        let d = sub(toward, self.path[k]);
        let l = len(d).max(1e-12);
        let mut r = self.clone();
        r.path[k] = (
            r.path[k].0 + d.0 / l * distance,
            r.path[k].1 + d.1 / l * distance,
        );
        Ok(r)
    }

    /// New bending position (MFG-026): a bend of `degrees` at `distance` from the start, the
    /// rest of the path turning about it.
    pub fn insert_bend(&self, distance: f64, degrees: f64) -> Result<Rail, String> {
        let mut walked = 0.0;
        for k in 0..self.path.len() - 1 {
            let (a, b) = (self.path[k], self.path[k + 1]);
            let l = len(sub(b, a));
            if distance > walked + 1e-9 && distance < walked + l - 1e-9 {
                let t = (distance - walked) / l;
                let at = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
                let mut r = self.clone();
                r.path.insert(k + 1, at);
                // The new bend is bend k: it takes the rail's radius.
                if k <= r.radii.len() {
                    r.radii.insert(k, 0.0);
                }
                for p in r.path.iter_mut().skip(k + 2) {
                    *p = rotate_about(*p, at, degrees);
                }
                return Ok(r);
            }
            walked += l;
        }
        Err("The bend lies on no leg (not at a bend or beyond an end)".into())
    }

    /// Each leg's frame in the item: origin at its start, X along it, Z out of the plane.
    fn leg_frames(&self) -> Vec<(Rigid, f64)> {
        self.path
            .windows(2)
            .map(|w| {
                let d = sub(w[1], w[0]);
                let l = len(d).max(1e-12);
                let x = v3(d.0 / l, d.1 / l, 0.0);
                let y = v3(-x.y, x.x, 0.0);
                (
                    Rigid::from_frame(v3(w[0].0, w[0].1, 0.0), x, y, v3(0.0, 0.0, 1.0)),
                    l,
                )
            })
            .collect()
    }

    /// The rail's model (ADR-0127): one cuboid per leg.
    pub fn model(&self) -> Model {
        let (inp, out) = self.extents();
        let mut m = Model::default();
        for (f, l) in self.leg_frames() {
            m.append(
                &Model::cuboid(v3(0.0, -inp / 2.0, 0.0), v3(l, inp / 2.0, out)).transformed(&f),
            );
        }
        m
    }

    /// The rail's device logic: each leg's top face a mounting surface, `Leg n`.
    pub fn logic(&self, item: ObjectId) -> Vec<Object> {
        let (inp, out) = self.extents();
        self.leg_frames()
            .into_iter()
            .enumerate()
            .map(|(k, (f, l))| {
                let top = f.then_inner(&Rigid {
                    translation: v3(0.0, -inp / 2.0, out),
                    rotation: Quat::IDENTITY,
                });
                lg::mounting_surface(
                    item,
                    &format!("Leg {}", k + 1),
                    &top,
                    &[(0.0, 0.0), (l, 0.0), (l, inp), (0.0, inp)],
                )
            })
            .collect()
    }

    fn write(&self, o: &mut Object) {
        let path: Vec<String> = self.path.iter().map(|(x, y)| format!("{x},{y}")).collect();
        for (k, v) in [
            (COPPER_KEY, Value::Bool(true)),
            (PATH_KEY, Value::Text(path.join(";"))),
            (RADIUS_KEY, Value::Dec(self.radius)),
            (
                BEND_RADII_KEY,
                Value::Text(
                    self.radii
                        .iter()
                        .map(|r| {
                            if *r > 0.0 {
                                r.to_string()
                            } else {
                                String::new()
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(";"),
                ),
            ),
            (STYLE_KEY, Value::Text(self.style.key().into())),
            (WIDTH_KEY, Value::Dec(self.width)),
            (THICKNESS_KEY, Value::Dec(self.thickness)),
            (DELIVERY_KEY, Value::Dec(self.delivery)),
        ] {
            o.props.insert_raw(k, 0, v);
        }
    }

    fn changes(&self, id: ObjectId) -> Vec<Change> {
        let mut o = Object::new(crate::function::CLASS);
        self.write(&mut o);
        o.props
            .iter()
            .map(|(k, _, v)| Change::set(id, k, v.clone()))
            .collect()
    }

    /// The rail item `o` holds.
    pub fn of(o: &Object) -> Option<Rail> {
        if !is(o) {
            return None;
        }
        let dec = |k: &str| match o.get(k) {
            Some(Value::Dec(d)) => *d,
            _ => 0.0,
        };
        Some(Rail {
            path: o
                .text(PATH_KEY)
                .split(';')
                .filter_map(|p| {
                    let (x, y) = p.split_once(',')?;
                    Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
                })
                .collect(),
            radius: dec(RADIUS_KEY),
            radii: o
                .text(BEND_RADII_KEY)
                .split(';')
                .map(|t| t.trim().parse().unwrap_or(0.0))
                .collect(),
            style: if o.text(STYLE_KEY) == "edgewise" {
                Style::Edgewise
            } else {
                Style::Flat
            },
            width: dec(WIDTH_KEY),
            thickness: dec(THICKNESS_KEY),
            delivery: dec(DELIVERY_KEY),
        })
    }
}

/// Whether `o` is a bent busbar.
pub fn is(o: &Object) -> bool {
    matches!(o.get(COPPER_KEY), Some(Value::Bool(true)))
}

/// Whether rail `o` is prefabricated (MFG-023).
pub fn prefabricated(o: &Object) -> bool {
    matches!(o.get(PREFABRICATED_KEY), Some(Value::Bool(true)))
}

/// The rail of a form's path (MFG-022): its points relative to the form's start.
pub fn rail_of_form(
    form: &crate::outline::Outline,
    radius: f64,
    style: Style,
    (width, thickness): (f64, f64),
    delivery: f64,
) -> Result<Rail, String> {
    let path = crate::outline::form_path(form)?;
    let o = path[0];
    let r = Rail {
        path: path.iter().map(|p| (p.x - o.x, p.y - o.y)).collect(),
        radius,
        radii: Vec::new(),
        style,
        width,
        thickness,
        delivery,
    };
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

/// Delete bundle `bundle` with its rails.
pub fn delete_bundle(doc: &Document, bundle: ObjectId) -> Vec<Change> {
    let mut out: Vec<Change> = rails_of(doc, bundle)
        .iter()
        .map(|o| Change::Remove(o.id))
        .collect();
    out.push(Change::Remove(bundle));
    out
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

fn build(
    parent: ObjectId,
    rail: &Rail,
    frame: &Rigid,
    hash: &str,
    name: &str,
    bundle: ObjectId,
) -> Vec<Change> {
    let mut o = p3::new_item(parent, name, hash, frame, DEFINITION);
    rail.write(&mut o);
    o.props
        .insert_raw(BUNDLE_KEY, 0, Value::Text(bundle.to_string()));
    let id = o.id;
    let mut out = vec![Change::Insert(o)];
    out.extend(rail.logic(id).into_iter().map(Change::Insert));
    out
}

/// Place busbar (bending) (MFG-024): rail `rail` on mounting surface `surface` with its handle
/// at `at` (surface coordinates), lying parallel to the surface, in the active bundle of the
/// layout space (a new one, then active, when there is none).
pub fn place(
    doc: &Document,
    surface: &Object,
    at: (f64, f64),
    rail: &Rail,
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
    let frame = p3::placement(surface).then_inner(&Rigid {
        translation: v3(at.0, at.1, 0.0),
        rotation: Quat::IDENTITY,
    });
    let mut changes = Vec::new();
    let bundle = match active(doc, space) {
        Some(b) => b,
        None => {
            let (b, c) = new_bundle(doc, space, &[]);
            changes.push(c);
            changes.push(activate(space, b));
            b
        }
    };
    let hash = store(&rail.model())?;
    let built = build(parent, rail, &frame, &hash, "Busbar", bundle);
    let id = match &built[0] {
        Change::Insert(o) => o.id,
        _ => unreachable!("build inserts the item first"),
    };
    changes.extend(built);
    Ok((id, changes))
}

/// Reshape (MFG-026): rail item `id` takes `rail`, its model and leg surfaces regenerated.
/// Refused for prefabricated rails and by the rail's own checks.
pub fn reshape(
    doc: &Document,
    id: ObjectId,
    rail: &Rail,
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
    rail.check()?;
    let hash = store(&rail.model())?;
    let mut changes: Vec<Change> = lg::of_item(doc, id)
        .iter()
        .filter(|l| lg::kind(l) == Some(Kind::MountingSurface))
        .map(|l| Change::Remove(l.id))
        .collect();
    changes.extend(rail.changes(id));
    changes.push(Change::set(id, p3::MODEL_KEY, Value::Text(hash)));
    changes.extend(rail.logic(id).into_iter().map(Change::Insert));
    Ok(changes)
}

/// Copy (MFG-025): rails `ids` again, moved by `offset` (world), in new bundles: one per
/// bundle they came from, the first made active.
pub fn copy(
    doc: &Document,
    ids: &[ObjectId],
    offset: seized_geom::view3d::Vec3,
) -> Result<Vec<Change>, String> {
    let mut changes = Vec::new();
    let mut map: Vec<(Option<ObjectId>, ObjectId)> = Vec::new();
    for id in ids {
        let o = doc
            .get(*id)
            .filter(|o| is(o))
            .ok_or("Copy bent busbars only")?;
        let rail = Rail::of(o).ok_or("Copy bent busbars only")?;
        let parent = o.parent.ok_or("The busbar lies on nothing")?;
        let space = p3::layout_space_of(doc, o).ok_or("The busbar is in no layout space")?;
        let from = bundle_of(o);
        let bundle = match map.iter().find(|(f, _)| *f == from) {
            Some((_, b)) => *b,
            None => {
                let (b, c) = new_bundle(doc, space, &changes);
                if map.is_empty() {
                    changes.push(activate(space, b));
                }
                changes.push(c);
                map.push((from, b));
                b
            }
        };
        // The offset in the parent's coordinates.
        let parent_world = doc
            .get(parent)
            .map_or(Rigid::IDENTITY, |p| p3::world(doc, p));
        let local = parent_world.inverse().apply_direction(offset);
        let mut frame = p3::placement(o);
        frame.translation = frame.translation + local;
        let mut built = build(
            parent,
            &rail,
            &frame,
            o.text(p3::MODEL_KEY),
            o.text(p3::NAME_KEY),
            bundle,
        );
        if let Some(Change::Insert(item)) = built.first_mut()
            && prefabricated(o)
        {
            item.props
                .insert_raw(PREFABRICATED_KEY, 0, Value::Bool(true));
        }
        changes.extend(built);
    }
    Ok(changes)
}

// --- Inheritance (MFG-027) ----------------------------------------------------------------

/// The cut-outs rail `upper` inherits from the copper rail it is mounted on (MFG-027): the
/// lower leg's cut-outs within the upper legs' footprints where the legs are parallel, in the
/// upper leg surfaces' coordinates. Derived, never stored.
pub fn inherited(doc: &Document, upper: &Object) -> Vec<(ObjectId, Cutout)> {
    let Some(lower) = upper.parent.and_then(|p| doc.get(p)).filter(|o| is(o)) else {
        return Vec::new();
    };
    let Some(rail) = Rail::of(upper) else {
        return Vec::new();
    };
    let (inp, out_of) = rail.extents();
    let surfaces = |item: ObjectId| -> Vec<&Object> {
        lg::of_item(doc, item)
            .into_iter()
            .filter(|o| lg::kind(o) == Some(Kind::MountingSurface))
            .collect()
    };
    let mut out = Vec::new();
    for s in surfaces(lower.id) {
        if !crate::collision3d::items_on(doc, s).contains(&upper.id) {
            continue;
        }
        let sw = lg::world(doc, s);
        let normal = sw.apply_direction(v3(0.0, 0.0, 1.0));
        for c in doc
            .children(s.id)
            .filter(|o| o.class == dr::CUTOUT_CLASS)
            .filter_map(dr::cutout_of)
            .map(|(c, _)| c)
        {
            let w = sw.apply(v3(c.at.0, c.at.1, 0.0));
            for u in surfaces(upper.id) {
                let uw = lg::world(doc, u);
                let un = uw.apply_direction(v3(0.0, 0.0, 1.0));
                if (normal.dot(un) - 1.0).abs() > 1e-6 {
                    continue;
                }
                let p = uw.inverse().apply(w);
                let length = match u.get(lg::WIDTH_KEY) {
                    Some(Value::Dec(d)) => *d,
                    _ => 0.0,
                };
                let inside = (0.0..=length).contains(&p.x)
                    && (0.0..=inp).contains(&p.y)
                    && (p.z + out_of).abs() < 0.5;
                if inside {
                    out.push((
                        u.id,
                        Cutout {
                            at: (p.x, p.y),
                            ..c.clone()
                        },
                    ));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::{PropertyRegistry, class};

    fn straight(l: f64) -> Rail {
        Rail {
            path: vec![(0.0, 0.0), (l, 0.0)],
            radius: 10.0,
            radii: Vec::new(),
            style: Style::Edgewise,
            width: 30.0,
            thickness: 5.0,
            delivery: 0.0,
        }
    }

    #[test]
    fn a_bend_inserted_at_200_mm_updates_the_unfolded_length() {
        // MFG-026 AC: a 90 degree bend at 200 mm.
        let r = straight(500.0);
        assert!((r.unfolded_length() - 500.0).abs() < 1e-9);
        let b = r.insert_bend(200.0, 90.0).unwrap();
        assert_eq!(b.path.len(), 3);
        assert!((b.path[1].0 - 200.0).abs() < 1e-9);
        assert!((b.path[2].0 - 200.0).abs() < 1e-9 && (b.path[2].1 - 300.0).abs() < 1e-9);
        // Neutral radius 10 + 30 / 2 = 25 (edgewise: the width lies in the plane).
        let rn: f64 = 25.0;
        let want = 500.0 - 2.0 * rn + rn * std::f64::consts::FRAC_PI_2;
        assert!(
            (b.unfolded_length() - want).abs() < 1e-9,
            "{}",
            b.unfolded_length()
        );
        assert!((b.bends()[0] - 90.0).abs() < 1e-9);
        // Angle and length changes.
        let c = b.change_angle(0, 45.0).unwrap();
        assert!((c.bends()[0] - 45.0).abs() < 1e-9);
        let d = c.change_length(End::End, 50.0);
        assert!((d.legs()[1] - 350.0).abs() < 1e-9);
        // Beyond the delivery length: refused.
        let mut e = d.clone();
        e.delivery = 400.0;
        assert!(e.check().is_err());
        assert!(r.insert_bend(600.0, 90.0).is_err());
    }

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
        let (id, c) = place(&f.s.doc, &sf, (100.0, 100.0), &straight(300.0), &mut st).unwrap();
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
        let (a, c) = place(&f.s.doc, &sf, (100.0, 100.0), &straight(300.0), &mut st).unwrap();
        f.s.commit("a", c).unwrap();
        let (b, c) = place(&f.s.doc, &sf, (100.0, 200.0), &straight(300.0), &mut st).unwrap();
        f.s.commit("b", c).unwrap();
        let first = bundle_of(f.s.doc.get(a).unwrap()).unwrap();
        assert_eq!(bundle_of(f.s.doc.get(b).unwrap()), Some(first));
        // Change length works, then not once prefabricated.
        let rail = Rail::of(f.s.doc.get(a).unwrap())
            .unwrap()
            .change_length(End::End, 50.0);
        let c = reshape(&f.s.doc, a, &rail, &mut st).unwrap();
        f.s.commit("len", c).unwrap();
        let o = f.s.doc.get(a).unwrap();
        assert!((Rail::of(o).unwrap().legs()[0] - 350.0).abs() < 1e-9);
        f.s.commit(
            "prefab",
            vec![Change::set(a, PREFABRICATED_KEY, Value::Bool(true))],
        )
        .unwrap();
        let rail = Rail::of(f.s.doc.get(a).unwrap())
            .unwrap()
            .change_length(End::End, 50.0);
        assert!(reshape(&f.s.doc, a, &rail, &mut st).is_err());
        // Copy both: one new bundle holding the two copies.
        let c = copy(&f.s.doc, &[a, b], v3(0.0, 0.0, 300.0)).unwrap();
        f.s.commit("copy", c).unwrap();
        let all = bundles(&f.s.doc, f.space);
        assert_eq!(all.len(), 2);
        assert_eq!(rails_of(&f.s.doc, all[1].id).len(), 2);
        assert_eq!(active(&f.s.doc, f.space), Some(all[1].id));
    }

    #[test]
    fn a_hole_in_rail_a_shows_on_rail_b_until_a_goes() {
        // MFG-027 AC: a hole in rail A shows on B placed on it; deleting A removes it.
        let mut f = fixture(Rigid::IDENTITY);
        let sf = f.s.doc.get(f.surface).unwrap().clone();
        let mut st = store();
        let (a, c) = place(&f.s.doc, &sf, (100.0, 100.0), &straight(300.0), &mut st).unwrap();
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
        let (b, c) = place(&f.s.doc, &leg, (0.0, 15.0), &straight(200.0), &mut st).unwrap();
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
}
