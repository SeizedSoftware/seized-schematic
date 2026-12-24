//! Busbar systems (P3D-017): poles and the supports that hold them, placed in one step from
//! typed values or from the part of a system; each pole is an item of its own that devices are
//! placed on, that has a part and a length of its own and is drilled on its own.

use seized_geom::model3d::{Model, Quat, Rigid};
use seized_geom::view3d::v3;

use crate::command::Change;
use crate::devices3d::{Body, delete_with_subordinates, dimensions, number, place_body};
use crate::function;
use crate::logic3d::{self as lg, Kind};
use crate::mechanics3d::{self as m3, LengthHandle, Store};
use crate::object::{Document, Object, ObjectId};
use crate::part_reference::{self as pr, Row};
use crate::parts;
use crate::placement3d as p3;
use crate::value::Value;

/// A busbar system's part: "pole" or "support" (P3D-017).
pub const BUSBAR_ROLE_KEY: &str = "busbar3d_role";
/// The busbar systems' function definition (FDEF-045).
pub const BUSBAR_SYSTEM_DEFINITION: &str =
    "mechanics/current_distribution/busbar_system/busbar_system/busbar_system";
const BUSBAR_DEFINITION: &str = "mechanics/current_distribution/busbar/rail/busbar";
const SUPPORT_DEFINITION: &str = "mechanics/current_distribution/busbar/support/support";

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
/// Beside [`BUSBAR_KEYS`], what its supports are like: see [`Support`].
pub const SUPPORT_KEYS: [&str; 5] = [
    "busbar3d_support_along",
    "busbar3d_support_across",
    "busbar3d_support_offset",
    "busbar3d_support_handle_x",
    "busbar3d_support_handle_y",
];

/// A busbar support's (holder's) width along the bars (mm), where no part says it.
pub const SUPPORT_WIDTH: f64 = 20.0;

/// The supports of a busbar system.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Support {
    /// Their size along the bars.
    pub along: f64,
    /// Their size across the bars; without, as much as the poles need.
    pub across: Option<f64>,
    /// How far the first pole's lower edge lies above their handle.
    pub offset: f64,
    /// The handle their 3D macro defines, from their lower left corner; without, that corner.
    pub handle: Option<(f64, f64)>,
}

impl Default for Support {
    fn default() -> Self {
        Support {
            along: SUPPORT_WIDTH,
            across: None,
            offset: 10.0,
            handle: None,
        }
    }
}

/// A busbar system's geometry: poles, their spacing and profile, and its supports.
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
    pub support: Support,
    /// The longest piece the poles are delivered in: a longer pole is put together of several.
    pub delivery: Option<f64>,
}

impl Busbars {
    /// The lower edge of the supports, from the first pole's centre line.
    pub fn low(&self) -> f64 {
        let handle = self.support.handle.map_or(0.0, |h| h.1);
        -self.profile.0 / 2.0 - self.support.offset - handle
    }

    /// How far the supports reach across the poles.
    pub fn across(&self) -> f64 {
        let poles = self.spacing * f64::from(self.poles.saturating_sub(1)) + self.profile.0;
        let own = self.support.across;
        own.unwrap_or(poles + 2.0 * self.support.offset)
    }

    /// The system between two points of a surface: where its first pole starts, the angle in
    /// degrees it lies at, and itself with its length. The points are the handles of the first and the
    /// last support: the one of their macro, else the first one's left and the last one's right
    /// side, on the line `handle` says.
    pub fn between(
        &self,
        (from, to): ((f64, f64), (f64, f64)),
        handle: LengthHandle,
    ) -> Result<(Busbars, (f64, f64), f64), String> {
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let distance = dx.hypot(dy);
        if distance < 1e-6 {
            return Err("Enter an end point apart from the start point".into());
        }
        let (x, y) = (dx / distance, dy / distance);
        let (before, line, length) = match self.support.handle {
            Some((hx, hy)) => (hx, self.low() + hy, distance + self.support.along),
            None => {
                let on = match handle {
                    LengthHandle::Center => self.across() / 2.0,
                    LengthHandle::Top => self.across(),
                    LengthHandle::Bottom => 0.0,
                };
                (0.0, self.low() + on, distance)
            }
        };
        let start = (
            from.0 - x * before + y * line,
            from.1 - y * before - x * line,
        );
        let angle = y.atan2(x).to_degrees();
        Ok((Busbars { length, ..*self }, start, angle))
    }

    /// The pieces each pole is put together of: where they start and how long they are.
    pub fn pieces(&self) -> Vec<(f64, f64)> {
        let longest = self.delivery.filter(|d| *d > 0.0).unwrap_or(self.length);
        let count = (self.length / longest - 1e-9).ceil().max(1.0) as u32;
        (0..count)
            .map(|k| {
                let start = f64::from(k) * longest;
                (start, longest.min(self.length - start))
            })
            .collect()
    }

    fn support_model(&self) -> Model {
        let size = v3(self.support.along, self.across(), self.support_height);
        Model::cuboid(v3(0.0, 0.0, 0.0), size)
    }

    /// `count` supports evenly along the length, the first and last at the ends: their starts.
    pub fn even_supports(&self, count: u32) -> Vec<f64> {
        let last = self.length - self.support.along;
        (0..count)
            .map(|k| {
                if count <= 1 {
                    last / 2.0
                } else {
                    last * f64::from(k) / f64::from(count - 1)
                }
            })
            .collect()
    }
}

/// What a busbar system of the parts database consists of (P3D-017).
#[derive(Debug, Clone, PartialEq)]
pub struct Catalogue {
    /// Its geometry, without a length.
    pub bars: Busbars,
    pub system: Row,
    pub rail: Row,
    pub support: Option<Row>,
}

/// Busbar system `part` of parts database `db`. Refused when it does not say what is needed to
/// compute it.
pub fn from_catalogue(db: &Document, part: &Object) -> Result<Catalogue, String> {
    let named = |number: &str, variant: &str| {
        let row = Row::new(part.text(number), part.text(variant));
        (!row.number.is_empty()).then_some(row)
    };
    let positive = |key: &str| number(part, key).filter(|v| *v > 0.0);
    let rail = named("part.busbars_part_number", "part.busbars_part_variant")
        .ok_or("The busbar system cannot be computed: its part names no rails")?;
    let rail_part = parts::find(db, &rail.number, &rail.variant)
        .ok_or("The busbar system cannot be computed: its rails are not in the parts database")?;
    let poles = positive("part.busbars_number_of_rails")
        .ok_or("The busbar system cannot be computed: its part has no number of rails")?;
    let spacing = positive("part.busbars_rail_spacing")
        .or((poles < 2.0).then_some(0.0))
        .ok_or("The busbar system cannot be computed: its part has no rail spacing")?;
    let [_, height, depth] = dimensions(rail_part);
    let profile = profile(part.text("part.busbars_profile_geometry_d_x_h_only_3d_panel_layout"))
        .or(height.zip(depth))
        .ok_or("The busbar system cannot be computed: its rails have no profile")?;
    let support_height = positive("part.busbars_distance_between_rails_and_mounting_panel").ok_or(
        "The busbar system cannot be computed: its part has no distance to the mounting panel",
    )?;
    let support = named(
        "part.busbar_support_part_number",
        "part.busbar_support_part_variant",
    );
    let mut size = Support {
        offset: number(part, "part.busbar_support_vertical_offset").unwrap_or(10.0),
        ..Support::default()
    };
    if let Some(row) = &support {
        let of = parts::find(db, &row.number, &row.variant).ok_or(
            "The busbar system cannot be computed: its supports are not in the parts database",
        )?;
        let [width, height, _] = dimensions(of);
        size.along = width.unwrap_or(SUPPORT_WIDTH);
        size.across = height;
    }
    Ok(Catalogue {
        bars: Busbars {
            poles: poles as u32,
            length: 0.0,
            spacing,
            profile,
            support_height,
            support: size,
            delivery: number(rail_part, crate::routing::DELIVERY_KEY),
        },
        system: Row::new(part.text(parts::NUMBER_KEY), part.text(parts::VARIANT_KEY)),
        rail,
        support,
    })
}

/// The width and thickness of a profile written as depth and height, "10 x 30".
fn profile(text: &str) -> Option<(f64, f64)> {
    let (depth, height) = text.split_once(['x', 'X', '×'])?;
    let read = |t: &str| {
        let v: f64 = t.replace(',', ".").trim().parse().ok()?;
        (v > 0.0).then_some(v)
    };
    Some((read(height)?, read(depth)?))
}

fn support_frame(b: &Busbars, start: f64) -> Rigid {
    Rigid {
        translation: v3(start, b.low(), 0.0),
        rotation: Quat::IDENTITY,
    }
}

/// The supports of a system at `starts` along the bars, as `drawing` draws them, else cuboids.
fn new_supports(
    doc: &Document,
    system: ObjectId,
    b: &Busbars,
    starts: &[f64],
    drawing: Option<&Body>,
    store: &mut Store<'_>,
) -> Result<Vec<(ObjectId, Vec<Change>)>, String> {
    let hash = match drawing {
        Some(_) => String::new(),
        None => store(&b.support_model())?,
    };
    let mut out = Vec::new();
    for start in starts {
        let frame = support_frame(b, *start);
        let (id, mut changes) = match drawing {
            Some(body) => place_body(doc, system, body, &frame)?,
            None => {
                let o = p3::new_item(system, "Support", &hash, &frame, SUPPORT_DEFINITION);
                (o.id, vec![Change::Insert(o)])
            }
        };
        for c in &mut changes {
            if let Change::Insert(o) = c
                && o.id == id
            {
                for (key, text) in [
                    (p3::NAME_KEY, "Support"),
                    (function::DEFINITION_KEY, SUPPORT_DEFINITION),
                    (BUSBAR_ROLE_KEY, "support"),
                ] {
                    o.props.insert_raw(key, 0, Value::Text(text.into()));
                }
            }
        }
        out.push((id, changes));
    }
    Ok(out)
}

/// Where a busbar system goes: its first pole's start on the surface, the angle in degrees it
/// lies at there, and where its supports start along the bars.
pub struct Place<'a> {
    pub start: (f64, f64),
    pub angle: f64,
    pub supports: &'a [f64],
}

/// A busbar system (P3D-017) on mounting surface `surface`: its poles and supports in one step,
/// each pole a mounting surface of its own for devices. With `parts`, a system of that parts
/// database, everything gets its part. The supports look as `drawing` says.
pub fn busbar_system(
    doc: &Document,
    surface: &Object,
    at: &Place<'_>,
    b: &Busbars,
    (parts, drawing): (Option<(&Document, &Catalogue)>, Option<&Body>),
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
        translation: v3(at.start.0, at.start.1, 0.0),
        rotation: Quat::axis_angle(v3(0.0, 0.0, 1.0), at.angle),
    });
    let mut system = p3::new_item(
        parent,
        "Busbar system",
        "",
        &frame,
        BUSBAR_SYSTEM_DEFINITION,
    );
    let numbers = [
        f64::from(b.poles),
        b.length,
        b.spacing,
        b.profile.0,
        b.profile.1,
        b.support_height,
    ];
    let of_support = [
        Some(b.support.along),
        b.support.across,
        Some(b.support.offset),
        b.support.handle.map(|h| h.0),
        b.support.handle.map(|h| h.1),
    ];
    let numbers = BUSBAR_KEYS.iter().zip(numbers.map(Some));
    for (k, v) in numbers.chain(SUPPORT_KEYS.iter().zip(of_support)) {
        if let Some(v) = v {
            system.props.insert_raw(k, 0, Value::Dec(v));
        }
    }
    let sid = system.id;
    let mut poles = Vec::new();
    let mut changes = vec![Change::Insert(system)];
    let pieces = b.pieces();
    for k in 0..b.poles {
        let y = b.spacing * f64::from(k) - b.profile.0 / 2.0;
        for (start, length) in &pieces {
            let hash = store(&pole_model(b.profile, *length))?;
            let t = Rigid {
                translation: v3(*start, y, b.support_height),
                rotation: Quat::IDENTITY,
            };
            let mut pole = p3::new_item(sid, &format!("L{}", k + 1), &hash, &t, BUSBAR_DEFINITION);
            for (key, v) in [
                (BUSBAR_ROLE_KEY, Value::Text("pole".into())),
                (m3::LENGTH_KEY, Value::Dec(*length)),
                (m3::PROFILE_WIDTH_KEY, Value::Dec(b.profile.0)),
                (m3::PROFILE_HEIGHT_KEY, Value::Dec(b.profile.1)),
            ] {
                pole.props.insert_raw(key, 0, v);
            }
            let pid = pole.id;
            poles.push(pid);
            changes.push(Change::Insert(pole));
            // Devices go onto the poles, which are drilled for them.
            let mut top = lg::mounting_surface(
                pid,
                "Top",
                &Rigid {
                    translation: v3(0.0, 0.0, b.profile.1),
                    rotation: Quat::IDENTITY,
                },
                &rectangle(*length, b.profile.0),
            );
            let field = Value::Text(lg::field_text(0.0, 0.0, *length, b.profile.0));
            top.props.insert_raw(lg::FIELD_KEY, 0, field);
            changes.push(Change::Insert(top));
        }
    }
    let mut holders = Vec::new();
    for (id, c) in new_supports(doc, sid, b, at.supports, drawing, store)? {
        holders.push(id);
        changes.extend(c);
    }
    if let Some((db, parts)) = parts {
        let rows = [
            Some(&parts.system),
            Some(&parts.rail),
            parts.support.as_ref(),
        ];
        let named: Vec<(String, String)> = rows
            .iter()
            .flatten()
            .map(|r| (r.number.clone(), r.variant.clone()))
            .collect();
        changes.extend(pr::store_parts(doc, db, &named)?);
        for (ids, row) in [&[sid][..], &poles, &holders].into_iter().zip(rows) {
            let Some(row) = row else { continue };
            for id in ids {
                pr::give(*id, row, &mut changes)?;
            }
        }
    }
    Ok((sid, changes))
}

fn rectangle(w: f64, h: f64) -> [(f64, f64); 4] {
    [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)]
}

fn pole_model((width, thickness): (f64, f64), length: f64) -> Model {
    Model::cuboid(v3(0.0, 0.0, 0.0), v3(length, width, thickness))
}

/// Whether `o` is a pole of a busbar system.
pub fn is_pole(o: &Object) -> bool {
    o.text(BUSBAR_ROLE_KEY) == "pole"
}

/// Whether `o` is a support of a busbar system.
pub fn is_support(o: &Object) -> bool {
    o.text(BUSBAR_ROLE_KEY) == "support"
}

/// Change length (P3D-024) for pole `o` of a busbar system: this one alone becomes `length`
/// long from its start, no longer than it is delivered. What is mounted on it stays.
pub(crate) fn set_pole_length(
    doc: &Document,
    o: &Object,
    length: f64,
    store: &mut Store<'_>,
) -> Result<Vec<Change>, String> {
    let delivery = p3::part_of(doc, o).and_then(|p| number(p, crate::routing::DELIVERY_KEY));
    if delivery.is_some_and(|d| d > 0.0 && length > d + 1e-6) {
        return Err("The busbar cannot be longer than its delivery length".into());
    }
    let profile = m3::profile_of(o);
    let mut changes = vec![
        Change::set(
            o.id,
            p3::MODEL_KEY,
            Value::Text(store(&pole_model(profile, length))?),
        ),
        Change::set(o.id, m3::LENGTH_KEY, Value::Dec(length)),
    ];
    let logic = lg::of_item(doc, o.id);
    let top = logic
        .iter()
        .find(|s| lg::kind(s) == Some(Kind::MountingSurface) && s.text(lg::NAME_KEY) == "Top");
    if let Some(top) = top {
        changes.extend(lg::set_outline(top.id, &rectangle(length, profile.0)));
        changes.push(lg::set_field(top.id, 0.0, 0.0, length, profile.0));
    }
    Ok(changes)
}

/// The geometry busbar system `o` was placed with.
pub fn busbars_of(o: &Object) -> Option<Busbars> {
    let [poles, length, spacing, w, t, h] = BUSBAR_KEYS.map(|k| number(o, k));
    let [along, across, offset, hx, hy] = SUPPORT_KEYS.map(|k| number(o, k));
    let default = Support::default();
    Some(Busbars {
        poles: poles? as u32,
        length: length?,
        spacing: spacing?,
        profile: (w?, t?),
        support_height: h?,
        support: Support {
            along: along.unwrap_or(default.along),
            across,
            offset: offset.unwrap_or(default.offset),
            handle: hx.zip(hy),
        },
        delivery: None,
    })
}

/// The supports of busbar system `system`.
pub fn supports(doc: &Document, system: ObjectId) -> Vec<&Object> {
    doc.children(system).filter(|o| is_support(o)).collect()
}

/// The part the supports of busbar system `system` have, by the system's part.
pub fn support_part<'a>(doc: &'a Document, system: &'a Object) -> Option<&'a Object> {
    let part = p3::part_of(doc, system)?;
    pr::stored(
        doc,
        part.text("part.busbar_support_part_number"),
        part.text("part.busbar_support_part_variant"),
    )
}

/// Changes busbar system `system` to `count` supports (P3D-017: also none), the poles and
/// everything on them kept; the supports look as `drawing` says.
pub fn set_supports(
    doc: &Document,
    system: ObjectId,
    count: u32,
    drawing: Option<&Body>,
    store: &mut Store<'_>,
) -> Result<Vec<Change>, String> {
    let o = doc
        .get(system)
        .filter(|o| o.text(function::DEFINITION_KEY) == BUSBAR_SYSTEM_DEFINITION)
        .ok_or("Select a busbar system")?;
    let b = &busbars_of(o).ok_or("Select a busbar system")?;
    let mut changes: Vec<Change> = supports(doc, system)
        .iter()
        .flat_map(|o| delete_with_subordinates(doc, o.id))
        .collect();
    let row = support_part(doc, o)
        .map(|p| Row::new(p.text(parts::NUMBER_KEY), p.text(parts::VARIANT_KEY)));
    for (id, mut c) in new_supports(doc, system, b, &b.even_supports(count), drawing, store)? {
        if let Some(row) = &row {
            pr::give(id, row, &mut c)?;
        }
        changes.extend(c);
    }
    Ok(changes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::devices3d::tests::{function, panel, project, store};
    use crate::devices3d::{ToPlace, place_devices};
    use crate::props::PropertyRegistry;

    fn four_poles() -> Busbars {
        Busbars {
            poles: 4,
            length: 500.0,
            spacing: 60.0,
            profile: (30.0, 10.0),
            support_height: 40.0,
            support: Support::default(),
            delivery: None,
        }
    }

    #[test]
    fn a_fourth_support_keeps_the_devices_on_the_poles() {
        // P3D-017 AC: a four-pole system with three supports takes a fourth.
        let (mut s, root, space) = project();
        let mut st = store();
        let (_, surface) = panel(&mut s, space, &mut st);
        let b = four_poles();
        let starts = b.even_supports(3);
        let at = Place {
            start: (50.0, 300.0),
            angle: 0.0,
            supports: &starts,
        };
        let on = s.doc.get(surface).unwrap();
        let (system, c) = busbar_system(&s.doc, on, &at, &b, (None, None), &mut st).unwrap();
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
            set_supports(&s.doc, system, 4, None, &mut st).unwrap(),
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
        let on = s.doc.get(surface).unwrap();
        let none = Busbars { poles: 0, ..b };
        assert!(busbar_system(&s.doc, on, &at, &none, (None, None), &mut st).is_err());
    }

    fn part(s: &mut Session, db: ObjectId, number: &str, values: &[(&str, Value)]) -> ObjectId {
        let (id, c) = parts::new_part(&s.doc, db, number, "").unwrap();
        let mut changes = vec![c];
        changes.extend(values.iter().map(|(k, v)| Change::set(id, k, v.clone())));
        s.commit("part", changes).unwrap();
        id
    }

    #[test]
    fn a_catalogue_system_comes_in_delivery_lengths_with_drilled_supports() {
        use crate::drilling as dr;
        let mut db = Session::new(Document::new(), PropertyRegistry::standard());
        let root = parts::new_database("T");
        let db_root = root.id;
        db.commit_system("db", vec![Change::Insert(root)]).unwrap();
        let text = |t: &str| Value::Text(t.into());
        let sizes = |w: f64, h: f64, d: f64| {
            [
                (crate::part_data::WIDTH_KEY, Value::Dec(w)),
                (crate::part_data::HEIGHT_KEY, Value::Dec(h)),
                (crate::devices3d::PART_DEPTH_KEY, Value::Dec(d)),
            ]
        };
        part(
            &mut db,
            db_root,
            "RAIL",
            &[(crate::routing::DELIVERY_KEY, Value::Dec(300.0))],
        );
        let holder = part(&mut db, db_root, "HOLDER", &sizes(24.0, 200.0, 40.0));
        let (pattern, c) = dr::new_pattern(&db.doc, db_root);
        let name = Change::set(pattern, dr::NAME_KEY, text("TWO"));
        db.commit("pattern", vec![c, name]).unwrap();
        let hole = [
            (dr::X_KEY, Value::Dec(12.0)),
            (dr::Y_KEY, Value::Dec(10.0)),
            (dr::DIMENSION_KEYS[0], Value::Dec(5.0)),
        ];
        let (_, hole) = dr::ITEMS.add(&db.doc, pattern, &hole);
        let (_, used) = dr::REFS.add(&db.doc, holder, &[(dr::REF_NAME_KEY, text("TWO"))]);
        db.commit("hole", vec![hole, used]).unwrap();
        let mut values = vec![
            ("part.busbars_part_number", text("RAIL")),
            ("part.busbar_support_part_number", text("HOLDER")),
            ("part.busbar_support_vertical_offset", Value::Dec(15.0)),
            ("part.busbars_rail_spacing", Value::Dec(60.0)),
            (
                "part.busbars_profile_geometry_d_x_h_only_3d_panel_layout",
                text("10 x 30"),
            ),
            (
                "part.busbars_distance_between_rails_and_mounting_panel",
                Value::Dec(40.0),
            ),
        ];
        let short = part(&mut db, db_root, "SHORT", &values);
        // What is missing is said, and nothing is computed.
        let refused = from_catalogue(&db.doc, db.doc.get(short).unwrap()).unwrap_err();
        assert!(refused.contains("no number of rails"), "{refused}");
        values.push(("part.busbars_number_of_rails", Value::Int(3)));
        let whole = part(&mut db, db_root, "SYSTEM", &values);
        let found = from_catalogue(&db.doc, db.doc.get(whole).unwrap()).unwrap();
        assert_eq!((found.bars.poles, found.bars.profile), (3, (30.0, 10.0)));

        let (mut s, _, space) = project();
        let mut st = store();
        let (_, surface) = panel(&mut s, space, &mut st);
        let ends = ((50.0, 100.0), (550.0, 100.0));
        let (b, start, angle) = found.bars.between(ends, LengthHandle::Bottom).unwrap();
        assert_eq!((b.length, start, angle), (500.0, (50.0, 130.0), 0.0));
        let starts = b.even_supports(2);
        let at = Place {
            start,
            angle,
            supports: &starts,
        };
        let on = s.doc.get(surface).unwrap();
        let from = Some((&db.doc, &found));
        let (system, c) = busbar_system(&s.doc, on, &at, &b, (from, None), &mut st).unwrap();
        s.commit("busbars", c).unwrap();
        // Each pole of 500 mm is delivered in 300 mm and cut to 200 mm.
        let poles: Vec<&Object> = s.doc.children(system).filter(|o| is_pole(o)).collect();
        let mut lengths: Vec<f64> = poles.iter().map(|o| m3::length_of(o)).collect();
        lengths.sort_by(f64::total_cmp);
        assert_eq!(lengths, [200.0, 200.0, 200.0, 300.0, 300.0, 300.0]);
        let number = |doc: &Document, o: &Object| {
            p3::part_of(doc, o).map(|p| p.text(parts::NUMBER_KEY).to_string())
        };
        assert!(
            poles
                .iter()
                .all(|o| number(&s.doc, o).as_deref() == Some("RAIL"))
        );
        // The panel is drilled below the supports, and again below a third one.
        let holes = |doc: &Document| {
            let mut at: Vec<(f64, f64)> = dr::surface_holes(doc, doc.get(surface).unwrap())
                .iter()
                .map(|h| h.cutout.at)
                .collect();
            at.sort_by(|a, b| a.0.total_cmp(&b.0));
            at
        };
        assert_eq!(holes(&s.doc), [(62.0, 110.0), (538.0, 110.0)]);
        let c = set_supports(&s.doc, system, 3, None, &mut st).unwrap();
        s.commit("supports", c).unwrap();
        assert_eq!(holes(&s.doc).len(), 3);
        // A pole takes a length of its own, no longer than it is delivered.
        let short = s
            .doc
            .children(system)
            .find(|o| is_pole(o) && m3::length_of(o) < 250.0);
        let short = short.unwrap().id;
        assert!(m3::set_length(&s.doc, short, 301.0, &mut st).is_err());
        let c = m3::set_length(&s.doc, short, 260.0, &mut st).unwrap();
        s.commit_system("length", c).unwrap();
        let top = lg::of_item(&s.doc, short)[0];
        assert_eq!(m3::length_of(s.doc.get(short).unwrap()), 260.0);
        assert_eq!(lg::outline(top)[2], (260.0, 30.0));
    }

    #[test]
    fn the_handle_of_a_supports_macro_goes_to_the_points_clicked() {
        let b = Busbars {
            poles: 3,
            length: 0.0,
            spacing: 60.0,
            profile: (30.0, 10.0),
            support_height: 40.0,
            support: Support {
                along: 20.0,
                across: Some(180.0),
                offset: 5.0,
                handle: Some((10.0, 12.0)),
            },
            delivery: None,
        };
        let ends = ((100.0, 50.0), (400.0, 50.0));
        let (b, start, _) = b.between(ends, LengthHandle::Center).unwrap();
        // The first and last support hang on their handles; the pole begins with the support.
        assert_eq!((b.length, start.0), (320.0, 90.0));
        assert_eq!(start.1 + b.low() + 12.0, 50.0);
        // The first pole's lower edge lies the offset above the handle.
        assert_eq!(start.1 - 15.0, 55.0);
    }

    #[test]
    fn a_busbar_system_lies_in_the_direction_of_its_points() {
        let (mut s, _, space) = project();
        let mut st = store();
        let (_, surface) = panel(&mut s, space, &mut st);
        let from = (300.0, 100.0);
        for to in [(300.0, 400.0), (100.0, 100.0), (450.0, 300.0)] {
            let ends = (from, to);
            let (b, start, angle) = four_poles().between(ends, LengthHandle::Center).unwrap();
            let at = Place {
                start,
                angle,
                supports: &[],
            };
            let on = s.doc.get(surface).unwrap();
            let (system, c) = busbar_system(&s.doc, on, &at, &b, (None, None), &mut st).unwrap();
            s.commit("busbars", c).unwrap();
            let own = p3::placement(s.doc.get(system).unwrap());
            let along = own.rotation.rotate(v3(1.0, 0.0, 0.0));
            let (dx, dy) = (to.0 - from.0, to.1 - from.1);
            let off = (along.x * b.length - dx).hypot(along.y * b.length - dy);
            assert!(off < 1e-6, "{to:?}: {along:?}");
        }
    }
}
