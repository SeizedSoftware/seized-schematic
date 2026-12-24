//! Machining exports (T8.24, ADR-0126; spec MFG-001, MFG-002, MFG-003, MFG-014, MFG-015,
//! MFG-016): what is machined, as a machine-independent list of fields with their features in
//! field coordinates, the checks run before every export, the export schemes and their file
//! naming, and the run's summary.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::drilling::{self as dr, Cutout, DrillType, Subtype};
use crate::format::Choice;
use crate::logic3d::{self as lg, Kind};
use crate::mechanics3d as m3;
use crate::object::{Document, Object, ObjectId};
use crate::outline::Outline;
use crate::placement3d as p3;
use crate::settings::Settings;
use crate::value::{DisplayFormat, Value};
use seized_geom::view3d::v3;

/// The per-placement Machining flag (MFG-002).
pub const MACHINING_KEY: &str = "machining";
/// "Item requires holes in mounting surface": explicitly off exempts a placement from the
/// mounting check.
pub const REQUIRES_HOLES_KEY: &str = "item_requires_holes_in_mounting_surface";
/// The zero position (MFG-003).
pub const ZERO_HORIZONTAL_SETTING: &str = "project.machining.zero_horizontal";
pub const ZERO_VERTICAL_SETTING: &str = "project.machining.zero_vertical";

/// Whether item `o` is machined (MFG-002): its Machining flag, else on for items whose
/// definition generates mounting surfaces and for length-variable items (ADR-0126).
pub fn nc_relevant(o: &Object) -> bool {
    match o.get(MACHINING_KEY) {
        Some(Value::Bool(b)) => *b,
        _ => {
            lg::generates_surfaces(o.text(crate::function::DEFINITION_KEY))
                || m3::length_kind(o).is_some()
        }
    }
}

/// The NC-relevant items of a selection (MFG-002): every selected item with everything below
/// it, a selected mounting surface standing for its item; `whole_project` takes every item of
/// every layout space.
pub fn selection(doc: &Document, selected: &[ObjectId], whole_project: bool) -> Vec<ObjectId> {
    let mut out: BTreeSet<ObjectId> = BTreeSet::new();
    let mut stack: Vec<ObjectId> = if whole_project {
        crate::layout_space::layout_spaces(doc)
            .iter()
            .map(|s| s.id)
            .collect()
    } else {
        selected
            .iter()
            .filter_map(|id| doc.get(*id))
            .map(|o| match lg::kind(o) {
                Some(Kind::MountingSurface) => o.parent.unwrap_or(o.id),
                _ => o.id,
            })
            .collect()
    };
    let mut seen = BTreeSet::new();
    while let Some(id) = stack.pop() {
        if !seen.insert(id) {
            continue;
        }
        let Some(o) = doc.get(id) else { continue };
        if p3::is_item(o) && nc_relevant(o) {
            out.insert(id);
        }
        stack.extend(doc.children(id).filter(|c| p3::is_item(c)).map(|c| c.id));
    }
    // In tree order, so consecutive numbers follow the navigator.
    let order: BTreeMap<ObjectId, usize> = crate::layout_space::layout_spaces(doc)
        .iter()
        .flat_map(|s| p3::items_in(doc, s.id))
        .enumerate()
        .map(|(k, o)| (o.id, k))
        .collect();
    let mut v: Vec<ObjectId> = out.into_iter().collect();
    v.sort_by_key(|id| (order.get(id).copied().unwrap_or(usize::MAX), *id));
    v
}

crate::format::choice_enum!(
    /// Where a horizontal length-variable item's holes are measured from (MFG-003).
    ZeroHorizontal {
        Left = 0 => "Left",
        Right = 1 => "Right",
    }
);

crate::format::choice_enum!(
    /// Where a vertical length-variable item's holes are measured from (MFG-003).
    ZeroVertical {
        Top = 0 => "Top",
        Bottom = 1 => "Bottom",
    }
);

/// The project's zero position (MFG-003).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Zero {
    pub horizontal: ZeroHorizontal,
    pub vertical: ZeroVertical,
}

impl Default for Zero {
    fn default() -> Self {
        Zero {
            horizontal: ZeroHorizontal::Left,
            vertical: ZeroVertical::Top,
        }
    }
}

impl Zero {
    pub fn of(s: &Settings) -> Zero {
        Zero {
            horizontal: if s.text(ZERO_HORIZONTAL_SETTING) == "right" {
                ZeroHorizontal::Right
            } else {
                ZeroHorizontal::Left
            },
            vertical: if s.text(ZERO_VERTICAL_SETTING) == "bottom" {
                ZeroVertical::Bottom
            } else {
                ZeroVertical::Top
            },
        }
    }

    /// Whether an item running along world direction `d` from its start is measured from its
    /// end (MFG-003): only exactly horizontal (world X) or vertical (world Z) items.
    pub fn mirrors(&self, d: seized_geom::view3d::Vec3) -> bool {
        const EPS: f64 = 1e-6;
        if d.y.abs() < EPS && d.z.abs() < EPS && d.x.abs() > EPS {
            // Its start is the left end when it runs to +X.
            (d.x > 0.0) == (self.horizontal == ZeroHorizontal::Right)
        } else if d.x.abs() < EPS && d.y.abs() < EPS && d.z.abs() > EPS {
            // Its start is the bottom end when it runs up.
            (d.z > 0.0) == (self.vertical == ZeroVertical::Top)
        } else {
            false
        }
    }
}

/// One machined feature of a field: the cut-out in field coordinates, the item it comes from
/// (none for a placed cut-out) and whether it was mirrored by the zero position.
#[derive(Debug, Clone, PartialEq)]
pub struct Feature {
    pub cutout: Cutout,
    pub item: Option<ObjectId>,
    pub mirrored: bool,
}

/// One machined field (MFG-002): an NC-relevant item's surface, or a length-variable item.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Field {
    pub item: ObjectId,
    pub surface: Option<ObjectId>,
    /// The item designation, with the surface's name when the item has several fields.
    pub label: String,
    pub size: (f64, f64),
    /// Its corner on the surface.
    pub origin: (f64, f64),
    pub features: Vec<Feature>,
    /// The restricted cut-out areas on it (P3D-021): x, y, width and height.
    pub restricted: Vec<[f64; 4]>,
}

/// The machining list (ADR-0126): the fields to export and what was not exported, why.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct List {
    pub fields: Vec<Field>,
    pub not_exported: Vec<(String, String)>,
}

/// Whether item `o` goes to production planning (MFG-019): a part whose generic product group
/// is *Undefined* (or empty, which counts as undefined) or *Process engineering* never does;
/// an item without a part (a placed cut-out's panel, a generated rail) does.
pub fn production_relevant(doc: &Document, o: &Object) -> bool {
    let Some(part) = crate::placement3d::part_of(doc, o) else {
        return true;
    };
    !matches!(
        part.text(crate::parts::GENERIC_GROUP_KEY),
        "" | crate::product_groups::UNDEFINED | "process_engineering"
    )
}

impl List {
    /// The list without what production planning never gets (MFG-019): fields of excluded
    /// items, and features cut for excluded items, dropping fields left empty.
    pub fn for_production(mut self, doc: &Document) -> List {
        let keep = |id: Option<ObjectId>| {
            id.and_then(|i| doc.get(i))
                .is_none_or(|o| production_relevant(doc, o))
        };
        self.fields.retain_mut(|f| {
            f.features.retain(|x| keep(x.item));
            keep(Some(f.item)) && !f.features.is_empty()
        });
        self
    }
}

/// The field rectangle of mounting surface `s` (P3D-027): its stored field size, else for an
/// item whose definition generates surfaces the surface's extent (ADR-0126).
pub fn field_rect(doc: &Document, s: &Object) -> Option<(f64, f64, f64, f64)> {
    let v: Vec<f64> = s
        .text(lg::FIELD_KEY)
        .split(',')
        .filter_map(|x| x.trim().parse().ok())
        .collect();
    if let [x, y, w, h] = v[..]
        && w > 0.0
        && h > 0.0
    {
        return Some((x, y, w, h));
    }
    let item = doc.get(s.parent?)?;
    if !lg::generates_surfaces(item.text(crate::function::DEFINITION_KEY)) {
        return None;
    }
    let pts = lg::outline(s);
    let (mut lo, mut hi) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN));
    for (x, y) in &pts {
        lo = (lo.0.min(*x), lo.1.min(*y));
        hi = (hi.0.max(*x), hi.1.max(*y));
    }
    (pts.len() >= 3 && hi.0 > lo.0 && hi.1 > lo.1).then_some((lo.0, lo.1, hi.0 - lo.0, hi.1 - lo.1))
}

fn dec(o: &Object, k: &str) -> f64 {
    match o.get(k) {
        Some(Value::Dec(x) | Value::Coord(x)) => *x,
        Some(Value::Int(i)) => *i as f64,
        _ => 0.0,
    }
}

/// The machining list of `items` (MFG-002, MFG-003).
pub fn fields(doc: &Document, items: &[ObjectId], zero: Zero) -> List {
    let mut list = List::default();
    for id in items {
        let Some(item) = doc.get(*id) else { continue };
        let name = crate::devices3d::label(doc, item);
        if m3::length_kind(item).is_some() {
            length_field(doc, item, &name, zero, &mut list);
            continue;
        }
        let surfaces: Vec<&Object> = lg::of_item(doc, item.id)
            .into_iter()
            .filter(|o| lg::kind(o) == Some(Kind::MountingSurface))
            .collect();
        let mut out = Vec::new();
        for s in &surfaces {
            let mut features: Vec<Feature> = dr::surface_holes(doc, s)
                .into_iter()
                .map(|h| Feature {
                    cutout: h.cutout,
                    item: Some(h.item),
                    mirrored: false,
                })
                .collect();
            features.extend(
                doc.children(s.id)
                    .filter(|o| o.class == dr::CUTOUT_CLASS)
                    .filter_map(dr::cutout_of)
                    .map(|(c, _)| Feature {
                        cutout: c,
                        item: None,
                        mirrored: false,
                    }),
            );
            let surface_name = s.text(lg::NAME_KEY);
            let label = if surfaces.len() > 1 && !surface_name.is_empty() {
                format!("{name} {surface_name}")
            } else {
                name.clone()
            };
            if features.is_empty() {
                continue;
            }
            let Some((fx, fy, w, h)) = field_rect(doc, s) else {
                list.not_exported
                    .push((label, "The mounting surface has no field size".into()));
                continue;
            };
            let mut inside = Vec::new();
            for mut f in features {
                f.cutout.at = (f.cutout.at.0 - fx, f.cutout.at.1 - fy);
                let (x, y) = f.cutout.at;
                if (0.0..=w).contains(&x) && (0.0..=h).contains(&y) {
                    inside.push(f);
                } else {
                    let from = f
                        .item
                        .and_then(|i| doc.get(i))
                        .map_or_else(String::new, |o| crate::devices3d::label(doc, o));
                    list.not_exported.push((
                        label.clone(),
                        format!(
                            "{} {from} at {x:.1}, {y:.1} lies outside the field",
                            f.cutout.kind.name()
                        )
                        .replace("  ", " "),
                    ));
                }
            }
            if !inside.is_empty() {
                out.push(Field {
                    item: item.id,
                    surface: Some(s.id),
                    label,
                    size: (w, h),
                    origin: (fx, fy),
                    features: inside,
                    restricted: dr::restricted_rects(doc, s.id)
                        .into_iter()
                        .filter_map(|r| within(r, (fx, fy, w, h)))
                        .collect(),
                });
            }
        }
        list.fields.extend(out);
    }
    list
}

/// The items mounted on a field, looked at from above it.
struct Mounted<'a> {
    items: Vec<&'a Object>,
    models: Vec<(
        std::sync::Arc<seized_geom::model3d::Model>,
        seized_geom::model3d::Rigid,
    )>,
    basis: seized_geom::projection::Basis,
    /// The field's corner on the view plane.
    zero: (f64, f64),
}

impl<'a> Mounted<'a> {
    fn on(
        doc: &'a Document,
        field: &Field,
        models: &crate::model_view::Models<'_>,
    ) -> Option<Mounted<'a>> {
        let surface = field.surface.and_then(|id| doc.get(id))?;
        let w = lg::world(doc, surface);
        let basis = seized_geom::projection::Basis::facing(
            w.apply_direction(v3(0.0, 0.0, 1.0)),
            w.apply_direction(v3(1.0, 0.0, 0.0)),
        );
        let (x, y, _) = basis.project(w.apply(v3(field.origin.0, field.origin.1, 0.0)));
        let (items, models) = crate::collision3d::items_on(doc, surface)
            .into_iter()
            .flat_map(|id| doc.subtree(id))
            .filter_map(|id| doc.get(id))
            .filter(|o| p3::is_item(o) && !crate::devices3d::hidden(doc, o))
            .filter_map(|o| {
                let model = crate::model_view::model_of(doc, o, models)?;
                Some((o, (model, p3::world(doc, o))))
            })
            .unzip();
        Some(Mounted {
            items,
            models,
            basis,
            zero: (x, y),
        })
    }

    fn instances(&self) -> Vec<seized_geom::projection::Instance<'_>> {
        self.models
            .iter()
            .enumerate()
            .map(
                |(tag, (model, transform))| seized_geom::projection::Instance {
                    model,
                    transform: *transform,
                    tag,
                },
            )
            .collect()
    }

    /// A point of the view plane in field coordinates.
    fn place(&self, (x, y): (f64, f64)) -> (f64, f64) {
        (x - self.zero.0, y - self.zero.1)
    }
}

/// The items mounted on `field` with the rectangle round each in field coordinates.
pub fn mounted<'a>(
    doc: &'a Document,
    field: &Field,
    models: &crate::model_view::Models<'_>,
) -> Vec<(&'a Object, seized_geom::Rect)> {
    let Some(m) = Mounted::on(doc, field, models) else {
        return Vec::new();
    };
    m.instances()
        .iter()
        .filter_map(|i| {
            let (lo, hi) = seized_geom::projection::bounds(std::slice::from_ref(i), &m.basis)?;
            let corner = |p| {
                let (x, y) = m.place(p);
                seized_geom::pt(x, y)
            };
            let r = seized_geom::Rect::from_corners(corner(lo), corner(hi));
            Some((m.items[i.tag], r))
        })
        .collect()
}

/// How the items mounted on `field` look from above it (MFG-014, MFG-017): their visible
/// edges as lines in field coordinates, `cell` the finest detail in mm; or with `edges` off
/// a rectangle round each.
pub fn silhouettes(
    doc: &Document,
    field: &Field,
    models: &crate::model_view::Models<'_>,
    cell: f64,
    edges: bool,
) -> Vec<((f64, f64), (f64, f64))> {
    if !edges {
        return mounted(doc, field, models)
            .into_iter()
            .flat_map(|(_, r)| {
                let (lo, hi) = (r.min, r.max);
                let c = [(lo.x, lo.y), (hi.x, lo.y), (hi.x, hi.y), (lo.x, hi.y)];
                [0, 1, 2, 3].map(|k| (c[k], c[(k + 1) % 4]))
            })
            .collect();
    }
    let Some(m) = Mounted::on(doc, field, models) else {
        return Vec::new();
    };
    seized_geom::projection::project(&m.instances(), &m.basis, cell)
        .runs
        .into_iter()
        .filter(|r| r.visible && (r.a.0 - r.b.0).hypot(r.a.1 - r.b.1) > 1e-6)
        .map(|r| (m.place(r.a), m.place(r.b)))
        .collect()
}

/// The part of rectangle `r` inside field `f`, from the field's corner.
fn within([x, y, w, h]: [f64; 4], f: (f64, f64, f64, f64)) -> Option<[f64; 4]> {
    let (x0, y0) = ((x - f.0).max(0.0), (y - f.1).max(0.0));
    let (x1, y1) = ((x + w - f.0).min(f.2), (y + h - f.1).min(f.3));
    (x1 > x0 && y1 > y0).then_some([x0, y0, x1 - x0, y1 - y0])
}

/// A length-variable item's own holes as a field of its own (MFG-003).
fn length_field(doc: &Document, item: &Object, name: &str, zero: Zero, list: &mut List) {
    let length = dec(item, m3::LENGTH_KEY);
    let width = dec(item, m3::PROFILE_WIDTH_KEY);
    // Where the panel below is drilled for it.
    let holes = dr::length_holes(doc, item);
    if holes.is_empty() {
        return;
    }
    let d = p3::world(doc, item).apply_direction(v3(1.0, 0.0, 0.0));
    let mirrored = zero.mirrors(d);
    let features = holes
        .into_iter()
        .map(|mut c| {
            if mirrored {
                c.at.0 = length - c.at.0;
                c.angle = -c.angle;
            }
            Feature {
                cutout: c,
                item: Some(item.id),
                mirrored,
            }
        })
        .collect();
    list.fields.push(Field {
        item: item.id,
        surface: None,
        label: name.to_string(),
        size: (length, width),
        origin: (0.0, 0.0),
        features,
        restricted: Vec::new(),
    });
}

// --- Checks (MFG-002) ---------------------------------------------------------------------

/// The field-size check (MFG-002): NC-relevant mounting surfaces with something mounted on
/// them but no field size.
pub fn field_size_check(doc: &Document, items: &[ObjectId]) -> Vec<(ObjectId, String)> {
    let mut out = Vec::new();
    for item in items.iter().filter_map(|id| doc.get(*id)) {
        for s in lg::of_item(doc, item.id)
            .into_iter()
            .filter(|o| lg::kind(o) == Some(Kind::MountingSurface))
        {
            let used = !crate::collision3d::items_on(doc, s).is_empty()
                || doc.children(s.id).any(|o| o.class == dr::CUTOUT_CLASS);
            if used && field_rect(doc, s).is_none() {
                out.push((
                    s.id,
                    format!(
                        "The mounting surface {} of {} has no field size",
                        s.text(lg::NAME_KEY),
                        crate::devices3d::label(doc, item)
                    ),
                ));
            }
        }
    }
    out
}

/// The mounting check (MFG-002): every placement on an NC-relevant surface of `items` whose
/// part has no drilling pattern or names one the project does not have.
pub fn mounting_check(doc: &Document, items: &[ObjectId]) -> Vec<(ObjectId, String)> {
    let mut out = Vec::new();
    for item in items.iter().filter_map(|id| doc.get(*id)) {
        if m3::length_kind(item).is_some() {
            continue;
        }
        for s in lg::of_item(doc, item.id)
            .into_iter()
            .filter(|o| lg::kind(o) == Some(Kind::MountingSurface))
        {
            for placed in crate::collision3d::items_on(doc, s)
                .into_iter()
                .filter_map(|id| doc.get(id))
            {
                if matches!(placed.get(REQUIRES_HOLES_KEY), Some(Value::Bool(false))) {
                    continue;
                }
                let label = crate::devices3d::label(doc, placed);
                let patterns = dr::patterns_of(doc, placed);
                let why = if patterns.is_empty() {
                    Some(format!("{label} has no drilling pattern"))
                } else {
                    patterns
                        .iter()
                        .find(|(n, _)| dr::pattern(doc, n).is_none())
                        .map(|(n, _)| n)
                        .map(|n| format!("{label}: the drilling pattern {n} does not exist"))
                };
                if let Some(why) = why {
                    out.push((placed.id, why));
                }
            }
        }
    }
    out
}

// --- Contours (MFG-014, MFG-015) ----------------------------------------------------------

/// Reads a user outline by name (the outline files live outside the project).
pub type OutlineResolver<'a> = dyn FnMut(&str) -> Option<Outline> + 'a;

/// A contour vertex: position and the bulge of the segment to the next vertex (DXF: tan of a
/// quarter of the arc's angle, positive counter-clockwise).
pub type Vertex = (f64, f64, f64);

/// The closed contour of a cut-out milled as an outline, in field coordinates: rectangles,
/// slots, hexagons, octagons, and drill or thread holes as two half circles; a user outline
/// from `outline`, its file. None for a user outline that cannot be resolved.
pub fn contour(c: &Cutout, mirrored: bool, outline: Option<&Outline>) -> Option<Vec<Vertex>> {
    let [d1, d2, d3] = c.dimensions;
    let local: Vec<Vertex> = match c.kind {
        DrillType::Drill | DrillType::Thread => {
            let r = d1 / 2.0;
            vec![(-r, 0.0, 1.0), (r, 0.0, 1.0)]
        }
        DrillType::Rectangle => {
            let (a, b) = (d1 / 2.0, d2 / 2.0);
            let k = d3.clamp(0.0, a.min(b));
            match c.subtype {
                Subtype::Square => vec![(-a, -b, 0.0), (a, -b, 0.0), (a, b, 0.0), (-a, b, 0.0)],
                _ if k <= 0.0 => {
                    vec![(-a, -b, 0.0), (a, -b, 0.0), (a, b, 0.0), (-a, b, 0.0)]
                }
                Subtype::Chamfered | Subtype::Rounded => {
                    // A quarter circle's bulge is tan(22.5°).
                    let bulge = if c.subtype == Subtype::Rounded {
                        (std::f64::consts::PI / 8.0).tan()
                    } else {
                        0.0
                    };
                    vec![
                        (-a + k, -b, 0.0),
                        (a - k, -b, bulge),
                        (a, -b + k, 0.0),
                        (a, b - k, bulge),
                        (a - k, b, 0.0),
                        (-a + k, b, bulge),
                        (-a, b - k, 0.0),
                        (-a, -b + k, bulge),
                    ]
                }
            }
        }
        DrillType::Slot => {
            let r = d2 / 2.0;
            let e = (d1 / 2.0 - r).max(0.0);
            vec![(-e, -r, 0.0), (e, -r, 1.0), (e, r, 0.0), (-e, r, 1.0)]
        }
        DrillType::Hexagon | DrillType::Octagon => {
            let n = if c.kind == DrillType::Hexagon { 6 } else { 8 };
            let step = std::f64::consts::TAU / f64::from(n);
            // Circumradius of a regular n-gon of edge d1; an edge lies at the bottom.
            let r = d1 / (2.0 * (step / 2.0).sin());
            (0..n)
                .map(|k| {
                    let t = -std::f64::consts::FRAC_PI_2 - step / 2.0 + step * f64::from(k);
                    (r * t.cos(), r * t.sin(), 0.0)
                })
                .collect()
        }
        DrillType::Outline => outline?.vertices()?,
    };
    let flipped = mirrored && c.kind == DrillType::Outline;
    let vertices = local.into_iter().map(|(x, y, b)| {
        let (x, y) = in_field(c, mirrored, (x, y));
        (x, y, if flipped { -b } else { b })
    });
    Some(vertices.collect())
}

/// Where the point `at` of cut-out `c`, from its own zero point, lies in the field. A
/// mirrored user outline is mirrored itself; the standard shapes are symmetric, their
/// negated angle suffices.
pub fn in_field(c: &Cutout, mirrored: bool, at: (f64, f64)) -> (f64, f64) {
    let flipped = mirrored && c.kind == DrillType::Outline;
    let (x, y) = (if flipped { -at.0 } else { at.0 }, at.1);
    let (sin, cos) = c.angle.to_radians().sin_cos();
    (c.at.0 + x * cos - y * sin, c.at.1 + x * sin + y * cos)
}

/// The core hole diameter of a metric thread of nominal diameter `d` (DIN 13-1, coarse
/// pitch); off the table, nominal minus its coarse pitch estimated as d / 8.
pub fn core_hole(d: f64) -> f64 {
    const TABLE: [(f64, f64); 14] = [
        (2.0, 1.6),
        (2.5, 2.05),
        (3.0, 2.5),
        (4.0, 3.3),
        (5.0, 4.2),
        (6.0, 5.0),
        (8.0, 6.8),
        (10.0, 8.5),
        (12.0, 10.2),
        (14.0, 12.0),
        (16.0, 14.0),
        (20.0, 17.5),
        (24.0, 21.0),
        (30.0, 26.5),
    ];
    TABLE
        .iter()
        .find(|(n, _)| (n - d).abs() < 1e-6)
        .map_or(d - d / 8.0, |(_, c)| *c)
}

// --- Schemes (MFG-001, MFG-014, MFG-015) --------------------------------------------------

/// The export kinds of this framework; T8.25 adds the NC machine families.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExportKind {
    NcDxf,
    DrillingTemplate,
    /// Perforex BC / Secarex (MFG-007).
    PerforexBc,
    /// Perforex LC / Secarex, laser (MFG-012).
    PerforexLc,
    /// Steinhauer ModCenter (MFG-013).
    Steinhauer,
    /// Copper bending and punching machines, XML (MFG-032).
    CopperNc,
    /// The copper unfold as DXF (MFG-033).
    CopperDxf,
    /// Pipe-bending software, XML (MFG-047).
    PipeBending,
}

impl ExportKind {
    pub const ALL: [ExportKind; 8] = [
        ExportKind::NcDxf,
        ExportKind::DrillingTemplate,
        ExportKind::PerforexBc,
        ExportKind::PerforexLc,
        ExportKind::Steinhauer,
        ExportKind::CopperNc,
        ExportKind::CopperDxf,
        ExportKind::PipeBending,
    ];

    pub fn key(self) -> &'static str {
        match self {
            ExportKind::NcDxf => "nc_dxf",
            ExportKind::DrillingTemplate => "drilling_template",
            ExportKind::PerforexBc => "perforex_bc",
            ExportKind::PerforexLc => "perforex_lc",
            ExportKind::Steinhauer => "steinhauer",
            ExportKind::CopperNc => "copper_nc",
            ExportKind::CopperDxf => "copper_dxf",
            ExportKind::PipeBending => "pipe_bending",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ExportKind::NcDxf => "NC-DXF",
            ExportKind::DrillingTemplate => "Drilling template",
            ExportKind::PerforexBc => "Perforex BC / Secarex",
            ExportKind::PerforexLc => "Perforex LC / Secarex",
            ExportKind::Steinhauer => "Steinhauer",
            ExportKind::CopperNc => "Copper NC",
            ExportKind::CopperDxf => "Copper DXF",
            ExportKind::PipeBending => "Pipe bending",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            ExportKind::NcDxf => "dxf",
            ExportKind::DrillingTemplate => "pdf",
            ExportKind::PerforexBc | ExportKind::PerforexLc => "nc",
            ExportKind::Steinhauer => "CNC",
            ExportKind::CopperNc | ExportKind::PipeBending => "xml",
            ExportKind::CopperDxf => "dxf",
        }
    }

    /// The scheme group (company-level schemes, ADR-0126).
    pub fn group(self) -> String {
        format!("machining.{}", self.key())
    }

    pub fn from_key(k: &str) -> Option<ExportKind> {
        ExportKind::ALL.into_iter().find(|e| {
            e.key().eq_ignore_ascii_case(k)
                || e.label().eq_ignore_ascii_case(k)
                || e.label().replace('-', "").eq_ignore_ascii_case(k)
        })
    }
}

/// How file names are made (MFG-014, MFG-015).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Naming {
    Consecutive,
    ItemDesignation,
    /// Property keys of the item, else the project, joined with `_`, and separators in
    /// single quotes.
    Properties(Vec<String>),
}

/// Which subdirectories files go into.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Subdirectories {
    None,
    /// The item's structure designations, one folder each.
    ProjectStructure,
    /// Property keys of the item, else the project, one folder each.
    Properties(Vec<String>),
}

/// What every machining scheme has (MFG-001).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Output {
    pub directory: String,
    pub naming: Naming,
    pub subdirectories: Subdirectories,
}

impl Default for Output {
    fn default() -> Self {
        Output {
            directory: "$(PROJECT)/NC".into(),
            naming: Naming::Consecutive,
            subdirectories: Subdirectories::None,
        }
    }
}

/// A layer and its colour (AutoCAD colour index).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DxfLayer {
    pub on: bool,
    pub layer: String,
    pub color: u8,
}

impl DxfLayer {
    fn new(layer: &str, color: u8) -> DxfLayer {
        DxfLayer {
            on: true,
            layer: layer.into(),
            color,
        }
    }
}

/// How drill holes are written (MFG-014).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum HoleMode {
    Hole,
    Outline,
    /// Holes up to the limit diameter as holes, larger as outlines.
    SmallAsHole(f64),
}

/// Which diameter a thread is written with (MFG-014).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThreadDiameter {
    CoreHole,
    Nominal,
}

/// The NC-DXF scheme (MFG-014).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DxfScheme {
    pub output: Output,
    /// "R12", "2000", "2004", "2007", "2010", "2013", "2018".
    pub version: String,
    /// The code page texts are written in, as `$DWGCODEPAGE` names it (MFG-014).
    #[serde(default = "code_page")]
    pub code_page: String,
    pub field: DxfLayer,
    /// The edges of the items mounted on the field.
    #[serde(default = "silhouette_layer")]
    pub silhouettes: DxfLayer,
    pub hole_circle: DxfLayer,
    pub hole_text: DxfLayer,
    pub hole_prefix: String,
    pub hole_mode: HoleMode,
    pub thread_circle: DxfLayer,
    pub thread_text: DxfLayer,
    pub thread_prefix: String,
    pub thread_diameter: ThreadDiameter,
    pub outlines: DxfLayer,
    /// Drill exceptions (MFG-004).
    #[serde(default)]
    pub exceptions: Vec<crate::nc_machines::Exception>,
}

fn code_page() -> String {
    "ANSI_1252".into()
}

/// Off as shipped: the edges of a whole panel's devices are most of the file.
fn silhouette_layer() -> DxfLayer {
    DxfLayer {
        on: false,
        ..DxfLayer::new("NC_SILHOUETTE", 8)
    }
}

impl Default for DxfScheme {
    fn default() -> Self {
        DxfScheme {
            output: Output::default(),
            version: "2013".into(),
            code_page: code_page(),
            field: DxfLayer::new("NC_ITEMS", 7),
            silhouettes: silhouette_layer(),
            hole_circle: DxfLayer::new("NC_DRILL", 1),
            hole_text: DxfLayer::new("NC_DRILL_TEXT", 1),
            hole_prefix: "D".into(),
            hole_mode: HoleMode::Hole,
            thread_circle: DxfLayer::new("NC_THREAD", 3),
            thread_text: DxfLayer::new("NC_THREAD_TEXT", 3),
            thread_prefix: "M".into(),
            thread_diameter: ThreadDiameter::Nominal,
            outlines: DxfLayer::new("NC_OUTLINE", 5),
            exceptions: Vec::new(),
        }
    }
}

impl DxfScheme {
    /// Whether hole `c` is written as an outline (MFG-014: the export mode).
    pub fn as_outline(&self, c: &Cutout) -> bool {
        c.kind == DrillType::Drill
            && match self.hole_mode {
                HoleMode::Hole => false,
                HoleMode::Outline => true,
                HoleMode::SmallAsHole(limit) => c.dimensions[0] > limit + 1e-9,
            }
    }

    /// The diameter thread `c` is written with.
    pub fn thread_size(&self, c: &Cutout) -> f64 {
        match self.thread_diameter {
            ThreadDiameter::Nominal => c.dimensions[0],
            ThreadDiameter::CoreHole => core_hole(c.dimensions[0]),
        }
    }
}

/// The dimension text prefixes of a drilling template (MFG-015).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Prefixes {
    pub drill: String,
    pub thread: String,
    pub width: String,
    pub height: String,
    pub chamfer: String,
    pub radius: String,
    pub hexagon: String,
    pub octagon: String,
}

impl Default for Prefixes {
    fn default() -> Self {
        Prefixes {
            drill: "D".into(),
            thread: "M".into(),
            width: "W".into(),
            height: "H".into(),
            chamfer: "X".into(),
            radius: "R".into(),
            hexagon: "a".into(),
            octagon: "a".into(),
        }
    }
}

/// The drilling template scheme (MFG-015).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TemplateScheme {
    pub output: Output,
    /// Distance of the field from the sheet's edge: top, left, right, bottom (mm).
    pub edges: [f64; 4],
    pub prefixes: Prefixes,
    /// Drill exceptions (MFG-004).
    #[serde(default)]
    pub exceptions: Vec<crate::nc_machines::Exception>,
}

impl Default for TemplateScheme {
    fn default() -> Self {
        TemplateScheme {
            output: Output::default(),
            edges: [20.0; 4],
            prefixes: Prefixes::default(),
            exceptions: Vec::new(),
        }
    }
}

impl TemplateScheme {
    /// The label of cut-out `c` on the template (MFG-015).
    pub fn label(&self, c: &Cutout) -> String {
        let p = &self.prefixes;
        let n = |x: f64| {
            let s = format!("{x:.2}");
            s.trim_end_matches('0').trim_end_matches('.').to_string()
        };
        let [d1, d2, d3] = c.dimensions;
        match c.kind {
            DrillType::Drill => format!("{}{}", p.drill, n(d1)),
            DrillType::Thread => format!("{}{}", p.thread, n(d1)),
            DrillType::Rectangle => {
                let mut s = format!("{}{} {}{}", p.width, n(d1), p.height, n(d2));
                match c.subtype {
                    Subtype::Chamfered if d3 > 0.0 => {
                        s.push_str(&format!(" {}{}", p.chamfer, n(d3)))
                    }
                    Subtype::Rounded if d3 > 0.0 => s.push_str(&format!(" {}{}", p.radius, n(d3))),
                    _ => {}
                }
                s
            }
            DrillType::Slot => format!("{}{} {}{}", p.width, n(d1), p.height, n(d2)),
            DrillType::Hexagon => format!("{}{}", p.hexagon, n(d1)),
            DrillType::Octagon => format!("{}{}", p.octagon, n(d1)),
            DrillType::Outline => c.outline.clone(),
        }
    }
}

/// A scheme of either kind, as stored (ADR-0126: one serialized struct, as ADR-0122).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Scheme {
    NcDxf(DxfScheme),
    DrillingTemplate(TemplateScheme),
    PerforexBc(crate::nc_machines::PerforexScheme),
    PerforexLc(crate::nc_machines::PerforexScheme),
    Steinhauer(crate::nc_machines::SteinhauerScheme),
    CopperNc(crate::bending_export::CopperNcScheme),
    CopperDxf(crate::bending_export::CopperDxfScheme),
    PipeBending(crate::bending_export::PipeScheme),
}

impl Scheme {
    pub fn shipped(kind: ExportKind) -> Scheme {
        match kind {
            ExportKind::NcDxf => Scheme::NcDxf(DxfScheme::default()),
            ExportKind::DrillingTemplate => Scheme::DrillingTemplate(TemplateScheme::default()),
            ExportKind::PerforexBc => Scheme::PerforexBc(crate::nc_machines::PerforexScheme::bc()),
            ExportKind::PerforexLc => Scheme::PerforexLc(crate::nc_machines::PerforexScheme::lc()),
            ExportKind::Steinhauer => Scheme::Steinhauer(Default::default()),
            ExportKind::CopperNc => Scheme::CopperNc(Default::default()),
            ExportKind::CopperDxf => Scheme::CopperDxf(Default::default()),
            ExportKind::PipeBending => Scheme::PipeBending(Default::default()),
        }
    }

    pub fn kind(&self) -> ExportKind {
        match self {
            Scheme::NcDxf(_) => ExportKind::NcDxf,
            Scheme::DrillingTemplate(_) => ExportKind::DrillingTemplate,
            Scheme::PerforexBc(_) => ExportKind::PerforexBc,
            Scheme::PerforexLc(_) => ExportKind::PerforexLc,
            Scheme::Steinhauer(_) => ExportKind::Steinhauer,
            Scheme::CopperNc(_) => ExportKind::CopperNc,
            Scheme::CopperDxf(_) => ExportKind::CopperDxf,
            Scheme::PipeBending(_) => ExportKind::PipeBending,
        }
    }

    pub fn output(&self) -> &Output {
        match self {
            Scheme::NcDxf(s) => &s.output,
            Scheme::DrillingTemplate(s) => &s.output,
            Scheme::PerforexBc(s) | Scheme::PerforexLc(s) => &s.output,
            Scheme::Steinhauer(s) => &s.output,
            Scheme::CopperNc(s) => &s.output,
            Scheme::CopperDxf(s) => &s.dxf.output,
            Scheme::PipeBending(s) => &s.output,
        }
    }

    pub fn output_mut(&mut self) -> &mut Output {
        match self {
            Scheme::NcDxf(s) => &mut s.output,
            Scheme::DrillingTemplate(s) => &mut s.output,
            Scheme::PerforexBc(s) | Scheme::PerforexLc(s) => &mut s.output,
            Scheme::Steinhauer(s) => &mut s.output,
            Scheme::CopperNc(s) => &mut s.output,
            Scheme::CopperDxf(s) => &mut s.dxf.output,
            Scheme::PipeBending(s) => &mut s.output,
        }
    }

    /// The drill exceptions of the scheme (MFG-004).
    pub fn exceptions(&self) -> &[crate::nc_machines::Exception] {
        match self {
            Scheme::NcDxf(s) => &s.exceptions,
            Scheme::DrillingTemplate(s) => &s.exceptions,
            Scheme::PerforexBc(s) | Scheme::PerforexLc(s) => &s.exceptions,
            Scheme::Steinhauer(s) => &s.exceptions,
            // MFG-033: copper exports have no drill exceptions.
            Scheme::CopperNc(_) | Scheme::CopperDxf(_) | Scheme::PipeBending(_) => &[],
        }
    }

    /// The scheme's own checks (MFG-007, MFG-008).
    pub fn check(&self) -> Result<(), String> {
        match self {
            Scheme::PerforexBc(s) | Scheme::PerforexLc(s) => s.check(),
            Scheme::Steinhauer(s) => s.check(),
            _ => Ok(()),
        }
    }

    pub fn to_values(&self) -> BTreeMap<String, Value> {
        BTreeMap::from([(
            "scheme".to_string(),
            Value::Text(serde_json::to_string(self).unwrap_or_default()),
        )])
    }

    pub fn from_values(v: &BTreeMap<String, Value>) -> Option<Scheme> {
        match v.get("scheme")? {
            Value::Text(t) => serde_json::from_str(t).ok(),
            _ => None,
        }
    }
}

// --- File names (MFG-014, MFG-015) --------------------------------------------------------

fn clean(s: &str) -> String {
    s.trim()
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect::<String>()
        .trim_matches('.')
        .to_string()
}

/// What a written file stands for when it is named: the objects its naming properties are
/// looked up in, the nearest first, and its designation.
#[derive(Debug, Clone, Default)]
pub struct Named<'a> {
    pub objects: Vec<&'a Object>,
    pub label: String,
}

impl Named<'_> {
    fn property(&self, key: &str, f: &DisplayFormat) -> String {
        let text = self
            .objects
            .iter()
            .filter_map(|o| o.get(key))
            .map(|v| v.display(f))
            .find(|t| !t.trim().is_empty())
            .unwrap_or_default();
        clean(&text)
    }

    /// The naming rule `parts`: the values of properties, joined with `_` except where a
    /// text in single quotes stands between them.
    fn joined(&self, parts: &[String], f: &DisplayFormat) -> String {
        let mut out = String::new();
        let mut separated = true;
        for part in parts.iter().map(|p| p.trim()) {
            if let Some(text) = part.strip_prefix('\'').and_then(|p| p.strip_suffix('\'')) {
                out.push_str(&clean(text));
                separated = true;
                continue;
            }
            let value = self.property(part, f);
            if value.is_empty() {
                continue;
            }
            if !separated {
                out.push('_');
            }
            out.push_str(&value);
            separated = false;
        }
        out
    }
}

impl Naming {
    /// The name of `file`, the one numbered `k` from 0: its number where the rule gives none.
    fn name(&self, k: usize, file: &Named<'_>, format: &DisplayFormat) -> String {
        let name = match self {
            Naming::Consecutive => String::new(),
            Naming::ItemDesignation => clean(&file.label),
            Naming::Properties(parts) => file.joined(parts, format),
        };
        if name.is_empty() {
            (k + 1).to_string()
        } else {
            name
        }
    }

    /// The names of `items` in a machine (MFG-032), a repeated one numbered on.
    pub fn names(&self, items: &[Named<'_>], format: &DisplayFormat) -> Vec<String> {
        let mut used: BTreeMap<String, usize> = BTreeMap::new();
        let names = items.iter().enumerate();
        names
            .map(|(k, item)| {
                let name = self.name(k, item, format);
                let n = used.entry(name.to_lowercase()).or_insert(0);
                *n += 1;
                match *n {
                    1 => name,
                    n => format!("{name}_{n}"),
                }
            })
            .collect()
    }
}

impl Output {
    /// The relative paths of `files` (MFG-014, MFG-015, P3D-047): their subdirectories and
    /// names with `extension`, a repeated name numbered on.
    pub fn paths(
        &self,
        files: &[Named<'_>],
        extension: &str,
        format: &DisplayFormat,
    ) -> Vec<String> {
        let mut used: BTreeMap<String, usize> = BTreeMap::new();
        files
            .iter()
            .enumerate()
            .map(|(k, file)| {
                let name = self.naming.name(k, file, format);
                let dirs: Vec<String> = match &self.subdirectories {
                    Subdirectories::None => Vec::new(),
                    Subdirectories::ProjectStructure => [
                        crate::identifier::Block::FunctionalAssignment,
                        crate::identifier::Block::FunctionDesignation,
                        crate::identifier::Block::InstallationSite,
                        crate::identifier::Block::LocationDesignation,
                    ]
                    .iter()
                    .filter_map(|b| Some(clean(file.objects.first()?.text(b.key()))))
                    .collect(),
                    Subdirectories::Properties(keys) => keys
                        .iter()
                        .map(|key| file.property(key.trim(), format))
                        .collect(),
                };
                let base = dirs
                    .into_iter()
                    .filter(|d| !d.is_empty())
                    .chain([name])
                    .collect::<Vec<_>>()
                    .join("/");
                let n = used.entry(base.to_lowercase()).or_insert(0);
                *n += 1;
                if *n == 1 {
                    format!("{base}.{extension}")
                } else {
                    format!("{base}_{n}.{extension}")
                }
            })
            .collect()
    }
}

/// The relative paths of the files of `fields` under `output` (MFG-014, MFG-015): named
/// after their item, else the project, with the extension of `kind`.
pub fn file_names(
    doc: &Document,
    project: Option<&Object>,
    fields: &[Field],
    output: &Output,
    kind: ExportKind,
    format: &DisplayFormat,
) -> Vec<String> {
    let files: Vec<Named<'_>> = fields
        .iter()
        .map(|f| Named {
            objects: doc.get(f.item).into_iter().chain(project).collect(),
            label: f.label.clone(),
        })
        .collect();
    output.paths(&files, kind.extension(), format)
}

/// What one export run did (MFG-001: the summary dialog's content).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Summary {
    pub kind: String,
    pub scheme: String,
    pub files: Vec<String>,
    pub fields: usize,
    pub features: usize,
    pub not_exported: Vec<(String, String)>,
    /// What was exported otherwise than drawn (drill exceptions, tool fallbacks, MFG-004,
    /// MFG-009), per field.
    pub alternatives: Vec<(String, String)>,
    /// The field-size and mounting checks' messages.
    pub checks: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Change, Session};
    use crate::drilling::{
        DIMENSION_KEYS, DRILL_TYPE_KEY, ITEMS, NAME_KEY, PATTERN_CLASS, REF_NAME_KEY, REFS,
        SPACING_KEY, X_KEY, Y_KEY,
    };
    use crate::props::{PropertyRegistry, class};
    use seized_geom::model3d::{Model, Rigid};

    struct Fixture {
        s: Session,
        space: ObjectId,
        panel: ObjectId,
        surface: ObjectId,
        n: u32,
    }

    impl Fixture {
        fn new() -> Fixture {
            let root = Object::new(class::PROJECT);
            let root_id = root.id;
            let mut s = Session::new(Document::new(), PropertyRegistry::standard());
            s.commit_system("p", vec![Change::Insert(root)]).unwrap();
            let (space, c) = crate::layout_space::create(&s.doc, root_id, "1", "").unwrap();
            s.commit("ls", vec![c]).unwrap();
            let mut f = Fixture {
                s,
                space,
                panel: space,
                surface: space,
                n: 0,
            };
            let (panel, c) = {
                let mut n = f.n;
                let mut st = |_m: &Model| {
                    n += 1;
                    Ok(format!("{n:064x}"))
                };
                let r = m3::mounting_panel(
                    &f.s.doc,
                    &[],
                    space,
                    &Rigid::IDENTITY,
                    (600.0, 400.0, 3.0),
                    &mut st,
                )
                .unwrap();
                f.n = n;
                r
            };
            f.s.commit("panel", c).unwrap();
            f.panel = panel;
            f.surface = f.surface_of(panel);
            f
        }

        fn surface_of(&self, item: ObjectId) -> ObjectId {
            lg::of_item(&self.s.doc, item)
                .into_iter()
                .find(|o| lg::kind(o) == Some(Kind::MountingSurface))
                .unwrap()
                .id
        }

        fn store(&mut self) -> impl FnMut(&Model) -> Result<String, String> + use<> {
            self.n += 1000;
            let mut n = self.n;
            move |_m: &Model| {
                n += 1;
                Ok(format!("{n:064x}"))
            }
        }

        /// A pattern of one 5 mm hole at `(x, y)` repeated every `spacing`, and a part
        /// `number` in the project's parts store referring to it.
        fn part(&mut self, number: &str, pattern: &str, at: (f64, f64), spacing: f64) {
            let mut changes = Vec::new();
            let store = match crate::part_reference::store(&self.s.doc) {
                Some(st) => st.id,
                None => {
                    let mut st = Object::new(crate::parts::DATABASE_CLASS);
                    st.parent = self.s.doc.of_class(class::PROJECT).next().map(|o| o.id);
                    let id = st.id;
                    changes.push(Change::Insert(st));
                    id
                }
            };
            let mut part = Object::new(crate::parts::CLASS);
            part.parent = Some(store);
            part.props
                .insert_raw(crate::parts::NUMBER_KEY, 0, Value::Text(number.into()));
            let part_id = part.id;
            changes.push(Change::Insert(part));
            let mut p = Object::new(PATTERN_CLASS);
            p.parent = Some(store);
            p.props.insert_raw(NAME_KEY, 0, Value::Text(pattern.into()));
            let pid = p.id;
            changes.push(Change::Insert(p));
            self.s.commit_system("store", changes).unwrap();
            let (_, c) = ITEMS.add(
                &self.s.doc,
                pid,
                &[
                    (DRILL_TYPE_KEY, Value::Int(DrillType::Drill.code())),
                    (X_KEY, Value::Dec(at.0)),
                    (Y_KEY, Value::Dec(at.1)),
                    (DIMENSION_KEYS[0], Value::Dec(5.0)),
                    (SPACING_KEY, Value::Dec(spacing)),
                ],
            );
            self.s.commit_system("row", vec![c]).unwrap();
            let (_, c) = REFS.add(
                &self.s.doc,
                part_id,
                &[(REF_NAME_KEY, Value::Text(pattern.into()))],
            );
            self.s.commit_system("ref", vec![c]).unwrap();
        }

        fn assign(&mut self, item: ObjectId, number: &str) {
            let refs = crate::part_reference::new_references(
                item,
                &[crate::part_reference::Row::new(number, "")],
            )
            .unwrap();
            self.s.commit_system("assign", refs).unwrap();
        }

        fn duct(&mut self, surface: ObjectId, from: (f64, f64), to: (f64, f64)) -> ObjectId {
            let s = self.s.doc.get(surface).unwrap().clone();
            let mut st = self.store();
            let (id, c) = m3::length_item(
                &s,
                m3::LengthKind::WireDuct,
                (40.0, 60.0),
                (from, to),
                m3::LengthHandle::Bottom,
                &mut st,
            )
            .unwrap();
            self.s.commit("duct", c).unwrap();
            id
        }
    }

    #[test]
    fn holes_only_on_nc_relevant_surfaces_and_the_mounting_check() {
        // MFG-002 AC: a duct with a pattern on a panel and on a chassis; only the panel gets
        // holes. A placed device without a pattern is flagged.
        let mut f = Fixture::new();
        f.part("DUCT", "DUCT", (10.0, 20.0), 0.0);
        let on_panel = f.duct(f.surface, (100.0, 100.0), (300.0, 100.0));
        f.assign(on_panel, "DUCT");
        // A chassis: a panel-like item that is not machined.
        let chassis = {
            let mut st = f.store();
            let (id, c) = m3::mounting_panel(
                &f.s.doc,
                &[],
                f.space,
                &Rigid::IDENTITY,
                (300.0, 300.0, 2.0),
                &mut st,
            )
            .unwrap();
            f.s.commit("chassis", c).unwrap();
            f.s.commit_system(
                "def",
                vec![Change::set(id, MACHINING_KEY, Value::Bool(false))],
            )
            .unwrap();
            id
        };
        let chassis_surface = f.surface_of(chassis);
        let on_chassis = f.duct(chassis_surface, (10.0, 10.0), (200.0, 10.0));
        f.assign(on_chassis, "DUCT");
        let items = selection(&f.s.doc, &[], true);
        assert!(items.contains(&f.panel));
        assert!(!items.contains(&chassis));
        let list = fields(&f.s.doc, &items, Zero::default());
        let panel_fields: Vec<&Field> = list.fields.iter().filter(|x| x.item == f.panel).collect();
        assert_eq!(panel_fields.len(), 1, "{list:?}");
        assert_eq!(panel_fields[0].features.len(), 1);
        assert!(list.fields.iter().all(|x| x.item != chassis));
        assert!(mounting_check(&f.s.doc, &items).is_empty());
        // A device without a pattern on the panel is flagged.
        let device = {
            let o = p3::new_item(
                f.panel,
                "K1",
                "",
                &Rigid {
                    translation: v3(400.0, 300.0, 3.0),
                    rotation: seized_geom::model3d::Quat::IDENTITY,
                },
                "electrical/relay",
            );
            let id = o.id;
            f.s.commit("dev", vec![Change::Insert(o)]).unwrap();
            id
        };
        let flagged = mounting_check(&f.s.doc, &items);
        assert_eq!(flagged.len(), 1, "{flagged:?}");
        assert_eq!(flagged[0].0, device);
        // Explicitly not requiring holes exempts it.
        f.s.commit(
            "req",
            vec![Change::set(device, REQUIRES_HOLES_KEY, Value::Bool(false))],
        )
        .unwrap();
        assert!(mounting_check(&f.s.doc, &items).is_empty());
    }

    #[test]
    fn production_planning_leaves_out_process_engineering_parts() {
        // MFG-019 AC: a process-engineering part is omitted; undefined (empty) too.
        let mut f = Fixture::new();
        f.part("DUCT", "DUCT", (10.0, 20.0), 0.0);
        let duct = f.duct(f.surface, (100.0, 100.0), (300.0, 100.0));
        f.assign(duct, "DUCT");
        let part = crate::part_reference::stored(&f.s.doc, "DUCT", "")
            .unwrap()
            .id;
        let features = |f: &Fixture, group: &str| {
            let mut s = f.s.doc.clone();
            s.get_mut(part).unwrap().props.insert_raw(
                crate::parts::GENERIC_GROUP_KEY,
                0,
                Value::Text(group.into()),
            );
            let items = selection(&s, &[], true);
            fields(&s, &items, Zero::default())
                .for_production(&s)
                .fields
                .iter()
                .map(|x| x.features.len())
                .sum::<usize>()
        };
        assert!(features(&f, "electrical_engineering") > 0);
        assert_eq!(features(&f, "process_engineering"), 0);
        assert_eq!(features(&f, ""), 0);
        assert_eq!(features(&f, crate::product_groups::UNDEFINED), 0);
    }

    #[test]
    fn zero_position_mirrors_a_rails_holes() {
        // MFG-003 AC: a 300 mm rail with holes every 10 mm, Left then Right.
        let mut f = Fixture::new();
        f.part("RAIL", "RAIL", (5.0, 20.0), 10.0);
        // The panel's surface lies in world XY here, so a rail along X is horizontal.
        let rail = f.duct(f.surface, (100.0, 50.0), (400.0, 50.0));
        f.assign(rail, "RAIL");
        let xs = |z: Zero| -> Vec<f64> {
            let list = fields(&f.s.doc, &[rail], z);
            assert_eq!(list.fields.len(), 1, "{list:?}");
            assert_eq!(list.fields[0].size.0, 300.0);
            list.fields[0]
                .features
                .iter()
                .map(|x| x.cutout.at.0)
                .collect()
        };
        let left = xs(Zero::default());
        let right = xs(Zero {
            horizontal: ZeroHorizontal::Right,
            ..Zero::default()
        });
        assert_eq!(left.len(), 30);
        assert_eq!(left[0], 5.0);
        assert_eq!(right[0], 295.0);
        for (a, b) in left.iter().zip(&right) {
            assert!((a + b - 300.0).abs() < 1e-9);
        }
        // The direction decides: a rail running to -X is mirrored the other way round.
        let z = Zero::default();
        assert!(!z.mirrors(v3(1.0, 0.0, 0.0)));
        assert!(z.mirrors(v3(-1.0, 0.0, 0.0)));
        assert!(
            z.mirrors(v3(0.0, 0.0, 1.0)),
            "vertical, measured from the top"
        );
        assert!(!z.mirrors(v3(0.7, 0.0, 0.7)), "other angles keep the start");
    }

    #[test]
    fn fields_need_a_size_and_features_inside() {
        let mut f = Fixture::new();
        // A placed cut-out on the panel: one field, the panel's whole front.
        let s = f.s.doc.get(f.surface).unwrap().clone();
        let c = Cutout {
            kind: DrillType::Drill,
            subtype: Subtype::Square,
            at: (50.0, 60.0),
            angle: 0.0,
            dimensions: [8.0, 0.0, 0.0],
            outline: String::new(),
            always: false,
        };
        let o = dr::insert(&f.s.doc, &s, &c).unwrap();
        f.s.commit("cut", vec![Change::Insert(o)]).unwrap();
        let items = selection(&f.s.doc, &[f.surface], false);
        assert_eq!(items, [f.panel]);
        let list = fields(&f.s.doc, &items, Zero::default());
        assert_eq!(list.fields.len(), 1);
        assert_eq!(list.fields[0].size, (600.0, 400.0));
        // A field size moves the origin and leaves out what lies outside.
        f.s.commit_system(
            "field",
            vec![lg::set_field(f.surface, 40.0, 40.0, 100.0, 100.0)],
        )
        .unwrap();
        let list = fields(&f.s.doc, &items, Zero::default());
        assert_eq!(list.fields[0].features[0].cutout.at, (10.0, 20.0));
        f.s.commit_system(
            "field",
            vec![lg::set_field(f.surface, 200.0, 200.0, 50.0, 50.0)],
        )
        .unwrap();
        let list = fields(&f.s.doc, &items, Zero::default());
        assert!(list.fields.is_empty());
        assert!(
            list.not_exported[0].1.contains("outside the field"),
            "{list:?}"
        );
        assert!(field_size_check(&f.s.doc, &items).is_empty());
    }

    #[test]
    fn contours_and_core_holes() {
        let c = |kind, dims: [f64; 3], subtype| Cutout {
            kind,
            subtype,
            at: (100.0, 50.0),
            angle: 0.0,
            dimensions: dims,
            outline: String::new(),
            always: false,
        };
        let hole = contour(
            &c(DrillType::Drill, [10.0, 0.0, 0.0], Subtype::Square),
            false,
            None,
        )
        .unwrap();
        assert_eq!(hole, [(95.0, 50.0, 1.0), (105.0, 50.0, 1.0)]);
        let rounded = contour(
            &c(DrillType::Rectangle, [40.0, 20.0, 3.0], Subtype::Rounded),
            false,
            None,
        )
        .unwrap();
        assert_eq!(rounded.len(), 8);
        let hex = contour(
            &c(DrillType::Hexagon, [10.0, 0.0, 0.0], Subtype::Square),
            false,
            None,
        )
        .unwrap();
        // Edge length 10: neighbouring vertices 10 apart.
        let d = ((hex[1].0 - hex[0].0).powi(2) + (hex[1].1 - hex[0].1).powi(2)).sqrt();
        assert!((d - 10.0).abs() < 1e-9);
        assert!(
            contour(
                &c(DrillType::Outline, [0.0; 3], Subtype::Square),
                false,
                None
            )
            .is_none()
        );
        assert_eq!(core_hole(6.0), 5.0);
        let mut s = DxfScheme {
            hole_mode: HoleMode::SmallAsHole(20.0),
            ..DxfScheme::default()
        };
        assert!(s.as_outline(&c(DrillType::Drill, [25.0, 0.0, 0.0], Subtype::Square)));
        assert!(!s.as_outline(&c(DrillType::Drill, [10.0, 0.0, 0.0], Subtype::Square)));
        s.thread_diameter = ThreadDiameter::CoreHole;
        assert_eq!(
            s.thread_size(&c(DrillType::Thread, [8.0, 0.0, 0.0], Subtype::Square)),
            6.8
        );
        let t = TemplateScheme::default();
        assert_eq!(
            t.label(&c(
                DrillType::Rectangle,
                [40.0, 20.0, 3.0],
                Subtype::Rounded
            )),
            "W40 H20 R3"
        );
    }

    #[test]
    fn file_names_follow_the_naming_rule() {
        // MFG-001 AC: a copied scheme with another naming rule gives other names.
        let f = Fixture::new();
        let field = |item, label: &str| Field {
            item,
            surface: None,
            label: label.into(),
            size: (1.0, 1.0),
            ..Field::default()
        };
        let fs = [field(f.panel, "MP1"), field(f.panel, "MP1")];
        let mut out = Output::default();
        let fmt = DisplayFormat::new(crate::value::Lang::new("en"), crate::value::Lang::new("en"));
        let a = file_names(&f.s.doc, None, &fs, &out, ExportKind::NcDxf, &fmt);
        assert_eq!(a, ["1.dxf", "2.dxf"]);
        out.naming = Naming::ItemDesignation;
        let b = file_names(
            &f.s.doc,
            None,
            &fs,
            &out,
            ExportKind::DrillingTemplate,
            &fmt,
        );
        assert_eq!(b, ["MP1.pdf", "MP1_2.pdf"]);
        let scheme = Scheme::shipped(ExportKind::NcDxf);
        assert_eq!(Scheme::from_values(&scheme.to_values()), Some(scheme));
    }
}
