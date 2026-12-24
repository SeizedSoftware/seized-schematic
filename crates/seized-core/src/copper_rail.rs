//! The geometry of a bent busbar (T14.13, ADR-0252; spec MFG-022…MFG-026): a rectangular
//! section along a path of straight legs, bent flat or edgewise at each corner, its model, its
//! legs' mounting surfaces, and how it is reshaped.

use seized_geom::model3d::{FaceGroup, FaceKind, Model, Quat, Rigid};
use seized_geom::view3d::{Vec3, v3};

use crate::logic3d as lg;
use crate::object::{Object, ObjectId};
use crate::value::Value;

/// The corners of its centre line in the item's coordinates, `x,y,z;…`. Before ADR-0252
/// `x,y`: the line in the plane the rail lay on.
pub const PATH_KEY: &str = "copper3d_path";
/// The direction the first leg's front, one of its two wide sides, faces: `x,y,z`.
pub const FRONT_KEY: &str = "copper3d_front";
/// `flat` or `edgewise`, the way all bends went before ADR-0252. Read, never written.
pub const STYLE_KEY: &str = "copper3d_style";
pub const RADIUS_KEY: &str = "copper3d_radius";
/// Each bend's own radius, `;`-separated; empty entries take the rail's radius (MFG-029).
pub const BEND_RADII_KEY: &str = "copper3d_bend_radii";
pub const WIDTH_KEY: &str = "copper3d_width";
pub const THICKNESS_KEY: &str = "copper3d_thickness";
/// The part's delivery length; 0: none.
pub const DELIVERY_KEY: &str = "copper3d_delivery_length";

/// Below this an angle in degrees is none.
const NO_ANGLE: f64 = 1e-6;
/// How far a bend's axis may lie off the section's, as the sine of the angle.
const SKEWED: f64 = 1e-4;
/// Facets of a drawn bend turn by no more than this, degrees.
const FACET: f64 = 10.0;

/// How a bend goes (MFG-024).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Style {
    /// Over a wide side: about an axis along the width.
    #[default]
    Flat,
    /// Over a narrow side: about an axis along the thickness.
    Edgewise,
}

/// Which end of a rail (MFG-026).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Start,
    End,
}

/// One of the four long sides of a leg.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// The wide side the front direction points to, and the one behind it.
    Front,
    Back,
    /// The narrow sides, left and right looking along the rail with the front up.
    Left,
    Right,
}

/// A bent rail (ADR-0252).
#[derive(Debug, Clone, PartialEq)]
pub struct Rail {
    /// The corners of the centre line.
    pub path: Vec<Vec3>,
    /// Where the first leg's front faces; the bends carry it along.
    pub front: Vec3,
    pub radius: f64,
    /// Bend k's own radius where set and positive; else `radius` (MFG-029).
    pub radii: Vec<f64>,
    pub width: f64,
    pub thickness: f64,
    /// 0: no limit.
    pub delivery: f64,
}

/// A bend between two legs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bend {
    /// Degrees: flat bends count positive toward the front, edgewise ones toward the left.
    pub angle: f64,
    pub style: Style,
    /// The axis it turns about, by the right-hand rule and the angle's size.
    axis: Vec3,
}

/// A straight leg.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Leg {
    pub from: Vec3,
    pub length: f64,
    pub dir: Vec3,
    pub front: Vec3,
}

impl Leg {
    /// The direction of the left narrow side.
    pub fn left(&self) -> Vec3 {
        self.front.cross(self.dir)
    }

    pub fn to(&self) -> Vec3 {
        self.from + self.dir * self.length
    }

    /// Where `side` faces.
    pub fn facing(&self, side: Side) -> Vec3 {
        match side {
            Side::Front => self.front,
            Side::Back => self.front * -1.0,
            Side::Left => self.left(),
            Side::Right => self.left() * -1.0,
        }
    }
}

/// Cut-outs and whatever else stands on a leg between `from` and `to` (mm from its start)
/// before a rail is reshaped, and where it goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Moved {
    pub leg: usize,
    pub from: f64,
    pub to: f64,
    pub new_leg: usize,
    pub shift: f64,
}

/// A reshaped rail, with where the stretches of its legs went.
#[derive(Debug, Clone, PartialEq)]
pub struct Reshaped {
    pub rail: Rail,
    moved: Vec<Moved>,
}

impl Reshaped {
    /// `rail` with every leg where it was.
    fn same(rail: Rail) -> Reshaped {
        let moved = (0..rail.path.len().saturating_sub(1))
            .map(|leg| Moved {
                leg,
                from: f64::MIN,
                to: f64::MAX,
                new_leg: leg,
                shift: 0.0,
            })
            .collect();
        Reshaped { rail, moved }
    }

    /// `x` mm along the old leg `leg`: which leg it is on now, and how far along.
    pub fn place(&self, leg: usize, x: f64) -> Option<(usize, f64)> {
        let m = self
            .moved
            .iter()
            .find(|m| m.leg == leg && (m.from..m.to).contains(&x))?;
        Some((m.new_leg, x + m.shift))
    }
}

/// `p` without the dust of turning.
fn tidy(p: Vec3) -> Vec3 {
    let near = |v: f64| (v * 1e9).round() / 1e9 + 0.0;
    v3(near(p.x), near(p.y), near(p.z))
}

fn turned(p: Vec3, about: Vec3, by: Quat) -> Vec3 {
    about + by.rotate(p - about)
}

impl Rail {
    /// A rail whose centre line runs in the plane z = `z` with all bends in `style`, lying on
    /// its back when they go edgewise and on a narrow side when they go flat.
    pub fn in_plane(
        path: &[(f64, f64)],
        style: Style,
        radius: f64,
        (width, thickness): (f64, f64),
        delivery: f64,
    ) -> Rail {
        let high = match style {
            Style::Flat => width,
            Style::Edgewise => thickness,
        };
        let path: Vec<Vec3> = path.iter().map(|(x, y)| v3(*x, *y, high / 2.0)).collect();
        let front = match (style, path.as_slice()) {
            (Style::Flat, [a, b, ..]) => {
                let d = (*b - *a).normalized();
                v3(-d.y, d.x, 0.0)
            }
            _ => v3(0.0, 0.0, 1.0),
        };
        Rail {
            path,
            front,
            radius,
            radii: Vec::new(),
            width,
            thickness,
            delivery,
        }
    }

    /// The legs and the bends between them; an error for a bend no section can take.
    fn run(&self) -> Result<(Vec<Leg>, Vec<Bend>), String> {
        let mut legs: Vec<Leg> = Vec::new();
        let mut bends = Vec::new();
        for w in self.path.windows(2) {
            let d = w[1] - w[0];
            let length = d.length();
            if length <= 1e-9 {
                return Err("The rail needs legs of a length".into());
            }
            let dir = d * (1.0 / length);
            let front = match legs.last() {
                // The first leg's front, square to the leg.
                None => (self.front - dir * self.front.dot(dir)).normalized(),
                Some(last) => {
                    let axis = last.dir.cross(dir);
                    let angle = axis.length().atan2(last.dir.dot(dir)).to_degrees();
                    if angle < NO_ANGLE {
                        return Err("Two legs without a bend between them".into());
                    }
                    if angle > 179.0 {
                        return Err("A rail does not bend back onto itself".into());
                    }
                    let axis = axis.normalized();
                    let (flat, edgewise) = (axis.dot(last.left()), axis.dot(last.front));
                    let (style, sign) = if edgewise.abs() < SKEWED {
                        // About the right side's direction the leg rises toward the front.
                        (Style::Flat, -flat.signum())
                    } else if flat.abs() < SKEWED {
                        (Style::Edgewise, edgewise.signum())
                    } else {
                        return Err(
                            "A bend goes over a wide or a narrow side, not over a corner of the \
                             section"
                                .into(),
                        );
                    };
                    bends.push(Bend {
                        angle: sign * angle,
                        style,
                        axis,
                    });
                    Quat::axis_angle(axis, angle)
                        .rotate(last.front)
                        .normalized()
                }
            };
            legs.push(Leg {
                from: w[0],
                length,
                dir,
                front,
            });
        }
        if legs.is_empty() {
            return Err("The rail needs legs of a length".into());
        }
        Ok((legs, bends))
    }

    /// The legs; none for a path [`Rail::check`] refuses.
    pub fn legs(&self) -> Vec<Leg> {
        self.run().map(|r| r.0).unwrap_or_default()
    }

    pub fn bends(&self) -> Vec<Bend> {
        self.run().map(|r| r.1).unwrap_or_default()
    }

    /// Bend `k`'s radius: its own, else the rail's (MFG-029).
    pub fn bend_radius(&self, k: usize) -> f64 {
        self.radii
            .get(k)
            .copied()
            .filter(|r| *r > 0.0)
            .unwrap_or(self.radius)
    }

    /// The rail with bend `k`'s radius `radius` (MFG-029); its legs stay where they are.
    pub fn with_radius(&self, k: usize, radius: f64) -> Result<Reshaped, String> {
        let n = self.bends().len();
        if k >= n {
            return Err("The busbar has no such bend".into());
        }
        let mut rail = self.clone();
        rail.radii.resize(n, 0.0);
        rail.radii[k] = radius;
        Ok(Reshaped::same(rail))
    }

    /// Half the section across bend style `style`.
    fn half(&self, style: Style) -> f64 {
        match style {
            Style::Flat => self.thickness / 2.0,
            Style::Edgewise => self.width / 2.0,
        }
    }

    /// Each bend's tangent length, how far its arc starts before the corner, and the arc's
    /// length on the neutral axis.
    fn arcs(&self, bends: &[Bend]) -> Vec<(f64, f64)> {
        bends
            .iter()
            .enumerate()
            .map(|(k, b)| {
                let r = self.bend_radius(k) + self.half(b.style);
                let angle = b.angle.abs().to_radians();
                (r * (angle / 2.0).tan(), r * angle)
            })
            .collect()
    }

    /// Bend `k`'s tangent length: how far its arc starts before the bend's corner.
    pub fn tangent(&self, k: usize) -> f64 {
        self.arcs(&self.bends()).get(k).map_or(0.0, |a| a.0)
    }

    /// Bend `k`'s arc on the neutral axis.
    pub fn arc(&self, k: usize) -> f64 {
        self.arcs(&self.bends()).get(k).map_or(0.0, |a| a.1)
    }

    /// The stretch of each leg between its bends, mm from the leg's start.
    pub fn straights(&self) -> Vec<(f64, f64)> {
        let arcs = self.arcs(&self.bends());
        let tangent = |k: Option<usize>| k.and_then(|k| arcs.get(k)).map_or(0.0, |a| a.0);
        self.legs()
            .iter()
            .enumerate()
            .map(|(k, l)| (tangent(k.checked_sub(1)), l.length - tangent(Some(k))))
            .collect()
    }

    /// The unfolded length (ADR-0127): the legs, less each bend's two tangents, plus its arc
    /// on the neutral axis.
    pub fn unfolded_length(&self) -> f64 {
        let legs: f64 = self.path.windows(2).map(|w| (w[1] - w[0]).length()).sum();
        let bends = self.arcs(&self.bends());
        legs + bends.iter().map(|(t, arc)| arc - 2.0 * t).sum::<f64>()
    }

    /// The checks every rail passes (MFG-023): a path of at least one leg, a cross-section,
    /// bends over its sides, legs long enough for their bends, within the delivery length.
    pub fn check(&self) -> Result<(), String> {
        if self.width <= 0.0 || self.thickness <= 0.0 {
            return Err(
                "The part has no width and depth: it cannot be bent (a user-defined outline is not bendable)"
                    .into(),
            );
        }
        self.run()?;
        for (k, (from, to)) in self.straights().iter().enumerate() {
            if to + 1e-6 < *from {
                return Err(format!("Leg {} is too short for its bends", k + 1));
            }
        }
        if self.delivery > 0.0 && self.unfolded_length() > self.delivery + 1e-6 {
            return Err(format!(
                "The rail would be longer than its delivery length of {} mm: connect another rail",
                self.delivery
            ));
        }
        Ok(())
    }

    // --- Reshaping (MFG-026) --------------------------------------------------------------

    /// Change length: the first or last leg longer by `delta` (negative: shorter).
    pub fn change_length(&self, end: End, delta: f64) -> Result<Reshaped, String> {
        let (legs, _) = self.run()?;
        let mut r = self.clone();
        let leg = match end {
            End::Start => &legs[0],
            End::End => &legs[legs.len() - 1],
        };
        if leg.length + delta <= 1e-9 {
            return Err("The rail needs legs of a length".into());
        }
        match end {
            End::Start => r.path[0] = tidy(leg.from + leg.dir * -delta),
            End::End => r.path[legs.len()] = tidy(leg.to() + leg.dir * delta),
        }
        let mut out = Reshaped::same(r);
        if end == End::Start {
            out.moved[0].shift = delta;
        }
        Ok(out)
    }

    /// Everything beyond the corner `corner` (path index) turned by `by`; what stays is on
    /// the side of `fixed`.
    fn turn_rest(&mut self, corner: usize, fixed: End, by: Quat) {
        let about = self.path[corner];
        match fixed {
            End::Start => {
                for p in self.path.iter_mut().skip(corner + 1) {
                    *p = tidy(turned(*p, about, by));
                }
            }
            End::End => {
                for p in self.path.iter_mut().take(corner) {
                    *p = tidy(turned(*p, about, by.conjugate()));
                }
                self.front = tidy(by.conjugate().rotate(self.front));
            }
        }
    }

    /// Change angle: bend `bend` (0 is the first) to `degrees`, the legs beyond it turning
    /// about its corner. At zero the bend is gone.
    pub fn change_angle(&self, bend: usize, degrees: f64, fixed: End) -> Result<Reshaped, String> {
        let (legs, bends) = self.run()?;
        let b = *bends.get(bend).ok_or("No such bend")?;
        let mut r = self.clone();
        // The first leg's front must be exact before it is turned.
        r.front = legs[0].front;
        let more = (degrees - b.angle) * b.angle.signum();
        r.turn_rest(bend + 1, fixed, Quat::axis_angle(b.axis, more));
        if degrees.abs() >= NO_ANGLE {
            return Ok(Reshaped::same(r));
        }
        r.path.remove(bend + 1);
        if bend < r.radii.len() {
            r.radii.remove(bend);
        }
        let mut out = Reshaped::same(r);
        out.moved.push(Moved {
            leg: bend + 1,
            from: f64::MIN,
            to: f64::MAX,
            new_leg: bend,
            shift: legs[bend].length,
        });
        // The legs that followed have moved up by one.
        for m in out.moved.iter_mut().filter(|m| m.new_leg > bend) {
            m.leg += 1;
        }
        Ok(out)
    }

    /// Change bending position: the corner of bend `bend` moved `distance` along the leg
    /// after it (`forward`) or before it; the other corners and both ends stay.
    pub fn move_bend(&self, bend: usize, forward: bool, distance: f64) -> Result<Reshaped, String> {
        let (legs, bends) = self.run()?;
        if bend >= bends.len() {
            return Err("No such bend".into());
        }
        let along = if forward {
            legs[bend + 1].dir
        } else {
            legs[bend].dir * -1.0
        };
        let mut r = self.clone();
        r.path[bend + 1] = tidy(legs[bend + 1].from + along * distance);
        r.front = legs[0].front;
        if bend == 0 {
            // The first leg has turned, in the bend's own plane.
            let d = (r.path[1] - r.path[0]).normalized();
            r.front = tidy(Quat::between(legs[0].dir, d).rotate(r.front));
        }
        let now = r.run()?.0;
        let mut out = Reshaped::same(r);
        // What stands on a leg keeps its distance from the end that stayed.
        if let (Some(m), Some(l)) = (out.moved.get_mut(bend + 1), now.get(bend + 1)) {
            m.shift = l.length - legs[bend + 1].length;
        }
        Ok(out)
    }

    /// The direction leg `leg` can be moved in square to itself with its neighbours only
    /// growing or shrinking: both of them bend from it in one plane. The first and the last
    /// leg end where the rail does, and stay.
    pub fn leg_moves(&self, leg: usize) -> Option<Vec3> {
        let (legs, _) = self.run().ok()?;
        let (before, this, after) = (
            legs.get(leg.checked_sub(1)?)?,
            legs.get(leg)?,
            legs.get(leg + 1)?,
        );
        let square = |d: Vec3| d - this.dir * d.dot(this.dir);
        let (a, b) = (square(before.dir), square(after.dir));
        (a.normalized().cross(b.normalized()).length() < SKEWED).then(|| a.normalized())
    }

    /// Change bending positions, two at once: leg `leg` moved `distance` in the direction of
    /// [`Rail::leg_moves`].
    pub fn move_leg(&self, leg: usize, distance: f64) -> Result<Reshaped, String> {
        let t = self
            .leg_moves(leg)
            .ok_or("The leg cannot move: its neighbours bend in different planes")?;
        let legs = self.legs();
        let slide = |d: Vec3| d * (distance / d.dot(t));
        let mut r = self.clone();
        r.path[leg] = tidy(r.path[leg] + slide(legs[leg - 1].dir));
        r.path[leg + 1] = tidy(r.path[leg + 1] + slide(legs[leg + 1].dir));
        let now = r.run()?.0;
        // Shortened past nothing, a neighbour would point the other way.
        if now.iter().zip(&legs).any(|(a, b)| a.dir.dot(b.dir) < 0.999) {
            return Err("The rail needs legs of a length".into());
        }
        let mut out = Reshaped::same(r);
        out.moved[leg].shift = (self.path[leg] - out.rail.path[leg]).dot(legs[leg].dir);
        out.moved[leg + 1].shift = now[leg + 1].length - legs[leg + 1].length;
        Ok(out)
    }

    /// New bending position: a bend at `distance` mm along the centre line's legs from the
    /// start, the rest beyond it turned by `degrees` toward `side`.
    pub fn insert_bend(
        &self,
        distance: f64,
        degrees: f64,
        side: Side,
        radius: f64,
        fixed: End,
    ) -> Result<Reshaped, String> {
        let (legs, _) = self.run()?;
        if degrees.abs() < NO_ANGLE {
            return Err("Enter the bending angle".into());
        }
        let mut walked = 0.0;
        for (k, leg) in legs.iter().enumerate() {
            let x = distance - walked;
            walked += leg.length;
            if x <= 1e-9 || x >= leg.length - 1e-9 {
                continue;
            }
            let mut r = self.clone();
            r.front = legs[0].front;
            r.path.insert(k + 1, tidy(leg.from + leg.dir * x));
            r.radii.resize(legs.len() - 1, 0.0);
            r.radii
                .insert(k, if radius == self.radius { 0.0 } else { radius });
            let axis = leg.dir.cross(leg.facing(side));
            r.turn_rest(k + 1, fixed, Quat::axis_angle(axis, degrees));
            let mut out = Reshaped::same(r);
            out.moved.truncate(legs.len());
            for m in out.moved.iter_mut().skip(k + 1) {
                m.new_leg += 1;
            }
            out.moved[k].to = x;
            out.moved.push(Moved {
                leg: k,
                from: x,
                to: f64::MAX,
                new_leg: k + 1,
                shift: -x,
            });
            return Ok(out);
        }
        Err("The bend lies on no leg (not at a bend or beyond an end)".into())
    }

    // --- Model and surfaces ---------------------------------------------------------------

    /// The section's four corners at `at`, counter-clockwise looking against the rail's
    /// direction: back right, back left, front left, front right.
    fn section(&self, at: Vec3, leg: &Leg) -> [Vec3; 4] {
        let (n, w) = (
            leg.front * (self.thickness / 2.0),
            leg.left() * (self.width / 2.0),
        );
        [at - n - w, at + w - n, at + n + w, at + n - w]
    }

    /// The rail's model (ADR-0252): the section along the legs and round the bends.
    pub fn model(&self) -> Model {
        let Ok((legs, bends)) = self.run() else {
            return Model::default();
        };
        let mut m = Model::default();
        for (k, (leg, (from, to))) in legs.iter().zip(self.straights()).enumerate() {
            let ends = [from, to].map(|x| self.section(leg.from + leg.dir * x, leg));
            if k == 0 {
                cap(&mut m, ends[0], leg.dir * -1.0, true);
            }
            if to - from > 1e-9 {
                loft(&mut m, &ends, None);
            }
            match bends.get(k) {
                Some(b) => {
                    // The bend's middle: from the arc's first point toward the inside.
                    let start = leg.from + leg.dir * to;
                    let inside = b.axis.cross(leg.dir);
                    let r = self.bend_radius(k) + self.half(b.style);
                    let middle = start + inside * r;
                    let steps = (b.angle.abs() / FACET).ceil().max(1.0) as usize;
                    let stations: Vec<[Vec3; 4]> = (0..=steps)
                        .map(|i| {
                            let part = b.angle.abs() * i as f64 / steps as f64;
                            let q = Quat::axis_angle(b.axis, part);
                            ends[1].map(|p| turned(p, middle, q))
                        })
                        .collect();
                    loft(&mut m, &stations, Some((middle, b.axis)));
                }
                None => cap(&mut m, ends[1], leg.dir, false),
            }
        }
        m
    }

    /// The mounting surface of leg `k`'s side `side` (front or back): X along the leg from its
    /// start, Y across it, the outline round its straight stretch.
    pub fn surface(&self, item: ObjectId, k: usize, side: Side) -> Option<Object> {
        let leg = *self.legs().get(k)?;
        let (from, to) = *self.straights().get(k)?;
        let z = leg.facing(side);
        let y = z.cross(leg.dir);
        let origin = leg.from + z * (self.thickness / 2.0) - y * (self.width / 2.0);
        let w = self.width;
        Some(lg::mounting_surface(
            item,
            &surface_name(k, side),
            &Rigid::from_frame(origin, leg.dir, y, z),
            &[(from, 0.0), (to, 0.0), (to, w), (from, w)],
        ))
    }

    // --- Stored form ----------------------------------------------------------------------

    /// The rail's data as an item holds them.
    pub fn stored(&self) -> Vec<(&'static str, Value)> {
        let point = |p: &Vec3| format!("{},{},{}", p.x, p.y, p.z);
        let path: Vec<String> = self.path.iter().map(point).collect();
        let radii: Vec<String> = self
            .radii
            .iter()
            .map(|r| {
                if *r > 0.0 {
                    r.to_string()
                } else {
                    String::new()
                }
            })
            .collect();
        vec![
            (PATH_KEY, Value::Text(path.join(";"))),
            (FRONT_KEY, Value::Text(point(&self.front))),
            (RADIUS_KEY, Value::Dec(self.radius)),
            (BEND_RADII_KEY, Value::Text(radii.join(";"))),
            (WIDTH_KEY, Value::Dec(self.width)),
            (THICKNESS_KEY, Value::Dec(self.thickness)),
            (DELIVERY_KEY, Value::Dec(self.delivery)),
        ]
    }

    /// The rail in the data of `o`.
    pub fn read(o: &Object) -> Option<Rail> {
        let dec = |k: &str| match o.get(k) {
            Some(Value::Dec(d)) => *d,
            _ => 0.0,
        };
        let numbers =
            |t: &str| -> Option<Vec<f64>> { t.split(',').map(|n| n.trim().parse().ok()).collect() };
        let path: Vec<Vec<f64>> = o
            .text(PATH_KEY)
            .split(';')
            .map(numbers)
            .collect::<Option<_>>()?;
        let mut rail = if let Some([x, y, z]) = numbers(o.text(FRONT_KEY)).as_deref() {
            let point = |p: &Vec<f64>| Some(v3(*p.first()?, *p.get(1)?, *p.get(2)?));
            Rail {
                path: path.iter().map(point).collect::<Option<_>>()?,
                front: v3(*x, *y, *z),
                radius: dec(RADIUS_KEY),
                radii: Vec::new(),
                width: dec(WIDTH_KEY),
                thickness: dec(THICKNESS_KEY),
                delivery: dec(DELIVERY_KEY),
            }
        } else {
            let path: Option<Vec<(f64, f64)>> = path
                .iter()
                .map(|p| Some((*p.first()?, *p.get(1)?)))
                .collect();
            let style = match o.text(STYLE_KEY) {
                "edgewise" => Style::Edgewise,
                _ => Style::Flat,
            };
            let section = (dec(WIDTH_KEY), dec(THICKNESS_KEY));
            Rail::in_plane(&path?, style, dec(RADIUS_KEY), section, dec(DELIVERY_KEY))
        };
        rail.radii = o
            .text(BEND_RADII_KEY)
            .split(';')
            .map(|t| t.trim().parse().unwrap_or(0.0))
            .collect();
        Some(rail)
    }
}

/// What the mounting surface of a leg's wide side is called.
pub fn surface_name(leg: usize, side: Side) -> String {
    match side {
        Side::Back => format!("Leg {} back", leg + 1),
        _ => format!("Leg {}", leg + 1),
    }
}

/// The leg and the wide side a mounting surface called `name` lies on.
pub fn of_surface(name: &str) -> Option<(usize, Side)> {
    let rest = name.strip_prefix("Leg ")?;
    let (n, side) = match rest.strip_suffix(" back") {
        Some(n) => (n, Side::Back),
        None => (rest, Side::Front),
    };
    Some((n.parse::<usize>().ok()?.checked_sub(1)?, side))
}

fn quad(m: &mut Model, [a, b, c, d]: [Vec3; 4]) {
    let base = m.positions.len() as u32;
    m.positions.extend([a, b, c, d]);
    m.triangles.push([base, base + 1, base + 2]);
    m.triangles.push([base, base + 2, base + 3]);
}

fn face(m: &mut Model, first: usize, kind: FaceKind) {
    m.faces.push(FaceGroup {
        first: first as u32,
        count: (m.triangles.len() - first) as u32,
        kind,
        color: None,
    });
}

/// An end of the rail with its four edges.
fn cap(m: &mut Model, s: [Vec3; 4], normal: Vec3, start: bool) {
    let first = m.triangles.len();
    let [a, b, c, d] = s;
    quad(m, if start { [a, d, c, b] } else { [a, b, c, d] });
    face(m, first, FaceKind::Plane { origin: a, normal });
    m.edges.push(vec![a, b, c, d, a]);
}

/// The four long sides through `stations`, plane ones or round `bend` (its middle and axis).
fn loft(m: &mut Model, stations: &[[Vec3; 4]], bend: Option<(Vec3, Vec3)>) {
    for side in 0..4 {
        let next = (side + 1) % 4;
        let first = m.triangles.len();
        for s in stations.windows(2) {
            quad(m, [s[0][side], s[0][next], s[1][next], s[1][side]]);
        }
        let (a, b, along) = (
            stations[0][side],
            stations[0][next],
            stations[1][side] - stations[0][side],
        );
        let across = (b - a).normalized();
        let kind = match bend {
            // The two sides that wrap round the axis run along it.
            Some((origin, axis)) if across.dot(axis).abs() > 0.5 => FaceKind::Cylinder {
                origin,
                axis,
                radius: {
                    let out = a - origin;
                    (out - axis * out.dot(axis)).length()
                },
            },
            Some((_, axis)) => FaceKind::Plane {
                origin: a,
                normal: axis * axis.dot(across.cross(along)).signum(),
            },
            None => FaceKind::Plane {
                origin: a,
                normal: across.cross(along).normalized(),
            },
        };
        face(m, first, kind);
        m.edges.push(stations.iter().map(|s| s[side]).collect());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn straight(l: f64) -> Rail {
        Rail::in_plane(
            &[(0.0, 0.0), (l, 0.0)],
            Style::Edgewise,
            10.0,
            (30.0, 5.0),
            0.0,
        )
    }

    fn near(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-6
    }

    #[test]
    fn a_bend_inserted_at_200_mm_updates_the_unfolded_length() {
        // MFG-026 AC: a 90 degree bend at 200 mm, edgewise to the left.
        let r = straight(500.0);
        assert!((r.unfolded_length() - 500.0).abs() < 1e-9);
        let b = r
            .insert_bend(200.0, 90.0, Side::Left, 10.0, End::Start)
            .unwrap()
            .rail;
        assert!(near(b.path[1], v3(200.0, 0.0, 2.5)) && near(b.path[2], v3(200.0, 300.0, 2.5)));
        // Neutral radius 10 + 30 / 2.
        let want = 500.0 - 2.0 * 25.0 + 25.0 * std::f64::consts::FRAC_PI_2;
        assert!((b.unfolded_length() - want).abs() < 1e-6);
        let bend = b.bends()[0];
        assert!((bend.angle - 90.0).abs() < 1e-6 && bend.style == Style::Edgewise);
        let c = b.change_angle(0, 45.0, End::Start).unwrap().rail;
        assert!((c.bends()[0].angle - 45.0).abs() < 1e-6);
        let mut d = c.change_length(End::End, 50.0).unwrap().rail;
        assert!((d.legs()[1].length - 350.0).abs() < 1e-6);
        // Beyond the delivery length: refused.
        d.delivery = 400.0;
        assert!(d.check().is_err());
        let beyond = r.insert_bend(600.0, 90.0, Side::Left, 10.0, End::Start);
        assert!(beyond.is_err());
    }

    #[test]
    fn a_rail_takes_flat_and_edgewise_bends_and_no_skewed_ones() {
        // MFG-026: both kinds on one rail, the section turning with it.
        let r = straight(600.0)
            .insert_bend(200.0, 90.0, Side::Front, 10.0, End::Start)
            .unwrap()
            .rail
            .insert_bend(400.0, 90.0, Side::Left, 20.0, End::Start)
            .unwrap()
            .rail;
        r.check().unwrap();
        let kinds: Vec<(Style, i64)> = r
            .bends()
            .iter()
            .map(|b| (b.style, b.angle.round() as i64))
            .collect();
        assert_eq!(kinds, [(Style::Flat, 90), (Style::Edgewise, 90)]);
        assert_eq!((r.bend_radius(0), r.bend_radius(1)), (10.0, 20.0));
        let legs = r.legs();
        assert!(near(legs[1].dir, v3(0.0, 0.0, 1.0)) && near(legs[1].front, v3(-1.0, 0.0, 0.0)));
        assert!(near(legs[2].dir, v3(0.0, 1.0, 0.0)) && near(legs[2].front, legs[1].front));
        // Between the two directions the section would twist.
        let mut skewed = straight(200.0);
        skewed.path.push(v3(300.0, 50.0, 52.5));
        assert!(skewed.check().is_err());
        // The other end fixed: that leg stays where it is.
        let e = straight(500.0)
            .insert_bend(200.0, 90.0, Side::Front, 10.0, End::End)
            .unwrap()
            .rail;
        assert!(near(e.path[2], v3(500.0, 0.0, 2.5)) && near(e.path[0], v3(200.0, 0.0, 202.5)));
        assert!((e.bends()[0].angle - 90.0).abs() < 1e-6);
        assert!(near(e.legs()[1].front, v3(0.0, 0.0, 1.0)));
    }

    #[test]
    fn corners_and_legs_move_with_both_ends_fixed() {
        // MFG-026: a Z of 100, 80 and 100 mm.
        let path = [(0.0, 0.0), (100.0, 0.0), (100.0, 80.0), (200.0, 80.0)];
        let z = Rail::in_plane(&path, Style::Edgewise, 5.0, (10.0, 5.0), 0.0);
        let t = z.leg_moves(1).unwrap();
        assert!(near(t, v3(1.0, 0.0, 0.0)));
        assert!(z.leg_moves(0).is_none() && z.leg_moves(2).is_none());
        let m = z.move_leg(1, 20.0).unwrap();
        let lengths: Vec<f64> = m.rail.legs().iter().map(|l| l.length).collect();
        assert_eq!(lengths, [120.0, 80.0, 80.0]);
        // What stood 90 mm along the last leg still does, seen from the end.
        assert_eq!(m.place(2, 90.0), Some((2, 70.0)));
        assert!(z.move_leg(1, 150.0).is_err());
        let c = z.move_bend(0, true, 40.0).unwrap().rail;
        assert!(near(c.path[1], v3(100.0, 40.0, 2.5)) && near(c.path[3], z.path[3]));
        c.check().unwrap();
    }

    #[test]
    fn the_model_is_closed_and_rounds_its_bends() {
        for side in [Side::Front, Side::Back, Side::Left, Side::Right] {
            let r = straight(300.0)
                .insert_bend(150.0, 90.0, side, 10.0, End::Start)
                .unwrap()
                .rail;
            let m = r.model();
            // The copper of the unfolded rail (no correction), less what facets cut off.
            let want = r.unfolded_length() * 30.0 * 5.0;
            let v = m.signed_volume();
            assert!((v - want).abs() / want < 0.01, "{side:?}: {v} of {want}");
            // Every edge of a triangle belongs to two of them.
            let key = |p: Vec3| [p.x, p.y, p.z].map(|v| (v * 1e6).round() as i64);
            let mut open = std::collections::HashMap::new();
            for t in &m.triangles {
                for k in 0..3 {
                    let [a, b] = [t[k], t[(k + 1) % 3]].map(|i| key(m.positions[i as usize]));
                    *open.entry((a, b)).or_insert(0) += 1;
                    *open.entry((b, a)).or_insert(0) -= 1;
                }
            }
            assert!(open.values().all(|n| *n == 0), "{side:?} is open");
            for f in &m.faces {
                let t = m.triangles[f.first as usize].map(|i| m.positions[i as usize]);
                let n = (t[1] - t[0]).cross(t[2] - t[0]).normalized();
                if let FaceKind::Plane { normal, .. } = f.kind {
                    assert!(near(n, normal), "{side:?}: {n:?} {normal:?}");
                }
            }
        }
    }

    #[test]
    fn a_rail_is_read_as_it_was_stored_before_and_after_bends_in_two_directions() {
        let r = straight(300.0)
            .insert_bend(150.0, 60.0, Side::Back, 12.0, End::Start)
            .unwrap()
            .rail;
        let mut o = Object::new(crate::function::CLASS);
        for (k, v) in r.stored() {
            o.props.insert_raw(k, 0, v);
        }
        assert_eq!(Rail::read(&o), Some(r));
        // ADR-0127's form: a flat rail stands on its narrow side on the plane z = 0.
        let mut o = Object::new(crate::function::CLASS);
        for (k, v) in [
            (PATH_KEY, Value::Text("0,0;200,0;200,150".into())),
            (STYLE_KEY, Value::Text("flat".into())),
            (RADIUS_KEY, Value::Dec(10.0)),
            (WIDTH_KEY, Value::Dec(30.0)),
            (THICKNESS_KEY, Value::Dec(5.0)),
        ] {
            o.props.insert_raw(k, 0, v);
        }
        let r = Rail::read(&o).unwrap();
        r.check().unwrap();
        assert_eq!(r.bends()[0].style, Style::Flat);
        assert!((r.bends()[0].angle - 90.0).abs() < 1e-6);
        let (lo, hi) = r.model().bounds().unwrap();
        assert!(near(lo, v3(0.0, -2.5, 0.0)) && near(hi, v3(202.5, 150.0, 30.0)));
    }
}
