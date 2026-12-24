//! Drilling patterns and cut-outs (T8.23, ADR-0138; spec FDEF-079, FDEF-093, FDEF-094,
//! PART-027, P3D-011, P3D-019, P3D-021): named patterns of cut-outs in the parts database,
//! the part variants' references to them, the holes a pattern gives an item, cut-outs
//! placed by hand on mounting surfaces, restricted cut-out areas, and the holes of a
//! mounting surface the drilling view shows.

use crate::arrange3d as ar;
use crate::command::Change;
use crate::logic3d::{self as lg, Kind};
use crate::object::{Document, Object, ObjectId};
use crate::outline::Outline;
use crate::part_structure::Rows;
use crate::placement3d as p3;
use crate::value::Value;
use seized_geom::view3d::v3;
use seized_geom::{Point, Shape, pt};

/// A drilling pattern (FDEF-093): its keys under `drill_pat.`.
pub const PATTERN_CLASS: &str = "drilling_pattern";
pub const PATTERN_PREFIX: &str = "drill_pat.";
pub const NAME_KEY: &str = "drill_pat.name";
pub const DESCRIPTION_KEY: &str = "drill_pat.description_drilling_pattern";
pub const VARIANT_KEY: &str = "drill_pat.drilling_pattern_variant";
/// The computed record keys (FDEF-093): text, then dates.
pub const RECORD_TEXT_KEYS: [&str; 4] = [
    "drill_pat.creator_creation_date_drilling_pattern",
    "drill_pat.last_editor_modification_date_drilling_pattern",
    "drill_pat.last_editor",
    "drill_pat.creator",
];
pub const RECORD_DATE_KEYS: [&str; 2] = [
    "drill_pat.creation_date_utc",
    "drill_pat.modification_date_utc",
];

/// A pattern's cut-out (FDEF-094): the catalogue's `cutout.*` keys.
pub const ITEM_CLASS: &str = "drilling_pattern_cut_out";
pub const ITEM_PREFIX: &str = "cutout.";
pub const DRILL_TYPE_KEY: &str = "cutout.drill_type";
pub const SUBTYPE_KEY: &str = "cutout.subtype";
pub const OUTLINE_KEY: &str = "cutout.outline_name";
pub const X_KEY: &str = "cutout.x_position";
pub const Y_KEY: &str = "cutout.y_position";
pub const ANGLE_KEY: &str = "cutout.angle";
pub const DIMENSION_KEYS: [&str; 3] = [
    "cutout.1st_dimension",
    "cutout.2nd_dimension",
    "cutout.3rd_dimension",
];
pub const SPACING_KEY: &str = "cutout.repetitive_spacing";
pub const END_SPACING_KEY: &str = "cutout.end_spacing";
pub const EVERY_KEY: &str = "cutout.drill_every_n_th_hole";
pub const ALWAYS_KEY: &str = "cutout.always_make";
pub const ITEM_POSITION_KEY: &str = "cutout.internal_position_in_drilling_pattern";
pub const ITEMS: Rows = Rows {
    class: ITEM_CLASS,
    position: ITEM_POSITION_KEY,
};

/// A part variant's reference to a pattern (FDEF-079, PART-027 Manufacturing tab).
pub const REF_CLASS: &str = "part_drilling_pattern_ref";
pub const REF_PREFIX: &str = "drill_ref.";
pub const REF_NAME_KEY: &str = "drill_ref.name_drilling_pattern";
pub const REF_X_KEY: &str = "drill_ref.offset_x_direction_drilling_pattern";
pub const REF_Y_KEY: &str = "drill_ref.offset_y_direction_drilling_pattern";
pub const REF_POSITION_KEY: &str = "drill_ref.position";
pub const REFS: Rows = Rows {
    class: REF_CLASS,
    position: REF_POSITION_KEY,
};

crate::format::choice_enum!(
    /// A cut-out's drill type (PART-027, P3D-019).
    DrillType {
        Drill = 0 => "Drill hole",
        Thread = 1 => "Threaded hole",
        Rectangle = 2 => "Rectangle",
        Slot = 3 => "Slotted hole",
        Hexagon = 4 => "Hexagon",
        Octagon = 5 => "Octagon",
        Outline = 6 => "User-defined outline",
    }
);

crate::format::choice_enum!(
    /// A rectangle's subtype (PART-027).
    Subtype {
        Square = 0 => "Square",
        Chamfered = 1 => "Chamfered",
        Rounded = 2 => "Rounded",
    }
);

use crate::format::Choice;

impl DrillType {
    /// What its dimensions mean, in order (ADR-0138).
    pub fn dimensions(self) -> &'static [&'static str] {
        match self {
            DrillType::Drill | DrillType::Thread => &["Diameter"],
            DrillType::Rectangle => &["Width", "Height", "Radius / chamfer"],
            DrillType::Slot => &["Length", "Height"],
            DrillType::Hexagon | DrillType::Octagon => &["Edge length"],
            DrillType::Outline => &[],
        }
    }

    /// Whether it may be turned (P3D-019: not drill and thread holes).
    pub fn turns(self) -> bool {
        !matches!(self, DrillType::Drill | DrillType::Thread)
    }
}

/// One cut-out with its geometry (ADR-0138).
#[derive(Debug, Clone, PartialEq)]
pub struct Cutout {
    pub kind: DrillType,
    pub subtype: Subtype,
    /// Centre (or a user outline's origin), mm.
    pub at: (f64, f64),
    pub angle: f64,
    pub dimensions: [f64; 3],
    pub outline: String,
    pub always: bool,
}

impl Cutout {
    /// The checks P3D-019 asks of a cut-out's dimensions.
    pub fn check(&self) -> Result<(), String> {
        // A rectangle's third dimension, the radius or chamfer, may be zero.
        let needed = self.kind.dimensions();
        let needed = &needed[..needed.len().min(2)];
        if self.dimensions[..needed.len()].iter().any(|d| *d <= 0.0) {
            return Err(format!(
                "Enter the {} of the {}",
                needed.join(" and ").to_lowercase(),
                self.kind.name().to_lowercase()
            ));
        }
        if self.kind == DrillType::Slot && self.dimensions[0] <= self.dimensions[1] {
            return Err("A slotted hole's length must exceed its height".into());
        }
        if self.kind == DrillType::Outline && self.outline.trim().is_empty() {
            return Err("Choose the outline file".into());
        }
        if !self.kind.turns() && self.angle != 0.0 {
            return Err("Drill and threaded holes are not turned".into());
        }
        Ok(())
    }
}

fn dec(o: &Object, k: &str) -> f64 {
    match o.get(k) {
        Some(Value::Dec(x) | Value::Coord(x)) => *x,
        Some(Value::Int(i)) => *i as f64,
        _ => 0.0,
    }
}

fn int(o: &Object, k: &str) -> i64 {
    o.get(k).and_then(Value::as_int).unwrap_or(0)
}

fn flag(o: &Object, k: &str) -> bool {
    matches!(o.get(k), Some(Value::Bool(true)))
}

/// `degrees` in 0…360, without the dust of turning back and forth.
fn upright(degrees: f64) -> f64 {
    let a = (degrees * 1e6).round() / 1e6;
    a.rem_euclid(360.0)
}

/// The lines cut-out `c` is drawn with (P3D-019), in the coordinates it is given in: its
/// contour, for a thread the core hole as well, for a user outline whose file is missing a
/// cross at its origin.
pub fn symbol(c: &Cutout, outline: Option<&Outline>) -> Vec<Vec<Point>> {
    /// How far a drawn arc may be from the true one, mm.
    const FINE: f64 = 0.05;
    let of = |c: &Cutout| {
        let v = crate::machining::contour(c, false, outline)?;
        let shape = Shape::Polyline {
            points: v.iter().map(|(x, y, _)| pt(*x, *y)).collect(),
            closed: true,
            bulges: v.iter().map(|(_, _, b)| *b).collect(),
        };
        shape.flatten(FINE).into_iter().next()
    };
    let Some(contour) = of(c) else {
        let (x, y) = c.at;
        return vec![
            vec![pt(x - 3.0, y), pt(x + 3.0, y)],
            vec![pt(x, y - 3.0), pt(x, y + 3.0)],
        ];
    };
    let mut out = vec![contour];
    if c.kind == DrillType::Thread {
        let mut core = c.clone();
        core.kind = DrillType::Drill;
        core.dimensions[0] = crate::machining::core_hole(c.dimensions[0]);
        out.extend(of(&core));
    }
    out
}

/// Cut-outs placed together (P3D-019): one, or those of a drilling pattern, held by one of
/// the nine handles of the box around them or by their own origin.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    cutouts: Vec<Cutout>,
    lo: Point,
    hi: Point,
}

impl Group {
    /// `cutouts` around the origin (0, 0); `outline` gives a user outline by name.
    pub fn new(
        cutouts: Vec<Cutout>,
        outline: &mut crate::machining::OutlineResolver<'_>,
    ) -> Option<Group> {
        let mut drawn = Vec::new();
        for c in &cutouts {
            let user = (c.kind == DrillType::Outline).then(|| outline(&c.outline));
            drawn.extend(symbol(c, user.flatten().as_ref()).into_iter().flatten());
        }
        let first = *drawn.first()?;
        let (lo, hi) = drawn.iter().fold((first, first), |(lo, hi), p| {
            (
                pt(lo.x.min(p.x), lo.y.min(p.y)),
                pt(hi.x.max(p.x), hi.y.max(p.y)),
            )
        });
        Some(Group { cutouts, lo, hi })
    }

    /// `n` of them in a row, the first one's handle at `at`, as `a` arranges them.
    pub fn row(&self, n: usize, at: (f64, f64), a: &ar::Arrangement) -> Vec<Cutout> {
        let one = ar::Footprint {
            size: (self.hi.x - self.lo.x, self.hi.y - self.lo.y),
            graphical: Some((-self.lo.x, -self.lo.y)),
            clearances: [0.0; 4],
        };
        let mut out = Vec::new();
        for t in ar::row(&vec![one; n], at, a) {
            for c in &self.cutouts {
                let p = t.apply(v3(c.at.0 - self.lo.x, c.at.1 - self.lo.y, 0.0));
                let angle = if c.kind.turns() {
                    upright(c.angle + a.angle)
                } else {
                    0.0
                };
                out.push(Cutout {
                    at: (p.x, p.y),
                    angle,
                    ..c.clone()
                });
            }
        }
        out
    }
}

/// The diameters the project's drill holes and threads have (P3D-019), ascending: those of
/// its cut-outs and of the drilling patterns it stores.
pub fn used_diameters(doc: &Document) -> Vec<f64> {
    let placed = doc
        .of_class(CUTOUT_CLASS)
        .filter_map(cutout_of)
        .map(|c| c.0);
    let stored = doc.of_class(ITEM_CLASS).map(|o| item_of(o).0);
    let mut out: Vec<f64> = placed
        .chain(stored)
        .filter(|c| !c.kind.turns() && c.dimensions[0] > 0.0)
        .map(|c| c.dimensions[0])
        .collect();
    out.sort_by(f64::total_cmp);
    out.dedup();
    out
}

/// The pattern named `name` (as projects find connection point patterns).
pub fn pattern<'a>(doc: &'a Document, name: &str) -> Option<&'a Object> {
    doc.of_class(PATTERN_CLASS)
        .find(|o| !name.is_empty() && o.text(NAME_KEY).eq_ignore_ascii_case(name.trim()))
}

/// A new pattern named New(n) under `root` (PART-027: the parts database's records).
pub fn new_pattern(doc: &Document, root: ObjectId) -> (ObjectId, Change) {
    let name = (1..)
        .map(|n| format!("New({n})"))
        .find(|n| pattern(doc, n).is_none())
        .expect("a free name");
    let mut o = Object::new(PATTERN_CLASS);
    o.parent = Some(root);
    o.props.insert_raw(NAME_KEY, 0, Value::Text(name));
    (o.id, Change::Insert(o))
}

/// A pattern item row's cut-out and repetition: spacing, end spacing and every n-th.
fn item_of(o: &Object) -> (Cutout, f64, f64, i64) {
    (
        Cutout {
            kind: DrillType::from_code(int(o, DRILL_TYPE_KEY)),
            subtype: Subtype::from_code(int(o, SUBTYPE_KEY)),
            at: (dec(o, X_KEY), dec(o, Y_KEY)),
            angle: dec(o, ANGLE_KEY),
            dimensions: DIMENSION_KEYS.map(|k| dec(o, k)),
            outline: o.text(OUTLINE_KEY).to_string(),
            always: flag(o, ALWAYS_KEY),
        },
        dec(o, SPACING_KEY),
        dec(o, END_SPACING_KEY),
        int(o, EVERY_KEY),
    )
}

/// Whether pattern row `o` cuts a user-defined outline.
pub fn is_user_outline(o: &Object) -> bool {
    item_of(o).0.kind == DrillType::Outline
}

/// The cut-outs pattern `pattern` gives an item at `offset` (PART-027): each item's first
/// position and, on a length-variable item `length` long, its repetitions every spacing
/// while at least the end spacing before the end, of which every n-th is kept.
pub fn holes(
    doc: &Document,
    pattern: &Object,
    offset: (f64, f64),
    length: Option<f64>,
) -> Vec<Cutout> {
    let mut out = Vec::new();
    for row in ITEMS.of(doc, pattern.id) {
        let (c, spacing, end, every) = item_of(row);
        let first = Cutout {
            at: (c.at.0 + offset.0, c.at.1 + offset.1),
            ..c
        };
        let Some(length) = length.filter(|_| spacing > 0.0) else {
            out.push(first);
            continue;
        };
        let every = every.max(1) as usize;
        let mut k = 0usize;
        loop {
            let x = first.at.0 + spacing * k as f64;
            if x > length - end + 1e-9 {
                break;
            }
            if k.is_multiple_of(every) {
                out.push(Cutout {
                    at: (x, first.at.1),
                    ..first.clone()
                });
            }
            k += 1;
        }
    }
    out
}

/// On a 3D item: the one drilling pattern used for it (P3D-045); empty takes all of its
/// part's.
pub const USED_PATTERN_KEY: &str = "used_drilling_pattern3d";

/// The drilling patterns of item `o`, by name with their offsets: its part's Manufacturing
/// tab rows (PART-027), or the one chosen for it (P3D-045), at its part's offset when the
/// part has it too.
pub fn patterns_of(doc: &Document, o: &Object) -> Vec<(String, (f64, f64))> {
    let mut rows = p3::part_of(doc, o)
        .map(|p| patterns_of_part(doc, p.id))
        .unwrap_or_default();
    let used = o.text(USED_PATTERN_KEY);
    if !used.is_empty() {
        rows.retain(|(n, _)| n == used);
        if rows.is_empty() {
            rows.push((used.to_string(), (0.0, 0.0)));
        }
    }
    rows
}

/// The drilling patterns of part `part`'s Manufacturing tab, by name with their offsets.
pub fn patterns_of_part(doc: &Document, part: ObjectId) -> Vec<(String, (f64, f64))> {
    let rows = REFS.of(doc, part).into_iter();
    rows.map(|r| {
        let at = (dec(r, REF_X_KEY), dec(r, REF_Y_KEY));
        (r.text(REF_NAME_KEY).to_string(), at)
    })
    .collect()
}

/// The cut-outs item `o` needs, `length` long when its length varies.
pub fn item_holes(doc: &Document, o: &Object, length: Option<f64>) -> Vec<Cutout> {
    patterns_of(doc, o)
        .into_iter()
        .filter_map(|(name, offset)| Some(holes(doc, pattern(doc, &name)?, offset, length)))
        .flatten()
        .collect()
}

// --- Cut-outs in layout spaces (P3D-019) -------------------------------------------------

/// A cut-out placed on a mounting surface (P3D-019).
pub const CUTOUT_CLASS: &str = "cutout3d";
/// Its data, as `type,subtype,x,y,angle,d1,d2,d3,thickness`, and a user outline's name.
pub const CUTOUT_KEY: &str = "cutout3d_data";
pub const CUTOUT_OUTLINE_KEY: &str = "cutout3d_outline";
/// On a locked area: a restricted cut-out area (P3D-021).
pub const RESTRICTED_KEY: &str = "locked_area3d_cutout";

/// The thickness of the item `surface` belongs to, for NC use: its panel size's depth.
fn thickness(doc: &Document, surface: &Object) -> f64 {
    surface
        .parent
        .and_then(|i| doc.get(i))
        .and_then(crate::mechanics3d::panel_size)
        .map_or(0.0, |(_, _, t)| t)
}

/// A cut-out `c` on mounting surface `surface` (P3D-019): refused off a mounting surface,
/// with invalid dimensions, or inside a restricted cut-out area.
pub fn insert(doc: &Document, surface: &Object, c: &Cutout) -> Result<Object, String> {
    if lg::kind(surface) != Some(Kind::MountingSurface) {
        return Err("Insert cut-outs on a mounting surface".into());
    }
    c.check()?;
    if restricted(doc, surface.id, c) {
        return Err("Cut-outs cannot be placed in a restricted cut-out area".into());
    }
    let mut o = Object::new(CUTOUT_CLASS);
    o.parent = Some(surface.id);
    let text = cutout_text(c, thickness(doc, surface));
    o.props.insert_raw(CUTOUT_KEY, 0, Value::Text(text));
    if c.kind == DrillType::Outline {
        o.props
            .insert_raw(CUTOUT_OUTLINE_KEY, 0, Value::Text(c.outline.trim().into()));
    }
    Ok(o)
}

/// Cut-out `c` through `thickness` mm as [`cutout_of`] reads it, its outline apart.
fn cutout_text(c: &Cutout, thickness: f64) -> String {
    let [d1, d2, d3] = c.dimensions;
    format!(
        "{},{},{},{},{},{d1},{d2},{d3},{thickness}",
        c.kind.code(),
        c.subtype.code(),
        c.at.0,
        c.at.1,
        c.angle,
    )
}

/// Cut-out `o` moved on its surface; nothing for other objects.
pub fn shift_cutout(o: &Object, dx: f64, dy: f64) -> Option<Change> {
    let (mut c, thickness) = cutout_of(o)?;
    c.at = (c.at.0 + dx, c.at.1 + dy);
    let text = cutout_text(&c, thickness);
    Some(Change::set(o.id, CUTOUT_KEY, Value::Text(text)))
}

/// The cut-out object `o` holds, with the item thickness.
pub fn cutout_of(o: &Object) -> Option<(Cutout, f64)> {
    let v: Vec<f64> = o
        .text(CUTOUT_KEY)
        .split(',')
        .filter_map(|x| x.trim().parse().ok())
        .collect();
    let [kind, sub, x, y, angle, d1, d2, d3, t] = <[f64; 9]>::try_from(v).ok()?;
    Some((
        Cutout {
            kind: DrillType::from_code(kind as i64),
            subtype: Subtype::from_code(sub as i64),
            at: (x, y),
            angle,
            dimensions: [d1, d2, d3],
            outline: o.text(CUTOUT_OUTLINE_KEY).to_string(),
            always: false,
        },
        t,
    ))
}

/// Placed cut-out `o` with the data of `c` (P3D-019): refused as a new one is, unless it
/// stays where it is.
pub fn change(doc: &Document, o: &Object, c: &Cutout) -> Result<Vec<Change>, String> {
    let (was, thickness) = cutout_of(o).ok_or("Select a cut-out")?;
    c.check()?;
    if was.at != c.at && o.parent.is_some_and(|s| restricted(doc, s, c)) {
        return Err("Cut-outs cannot be placed in a restricted cut-out area".into());
    }
    let mut out = vec![Change::set(
        o.id,
        CUTOUT_KEY,
        Value::Text(cutout_text(c, thickness)),
    )];
    if c.kind == DrillType::Outline {
        out.push(Change::set(
            o.id,
            CUTOUT_OUTLINE_KEY,
            Value::Text(c.outline.trim().into()),
        ));
    }
    Ok(out)
}

/// A restricted cut-out area of `w` × `h` at `(x, y)` on `surface` (P3D-021).
pub fn restricted_area(surface: &Object, x: f64, y: f64, w: f64, h: f64) -> Result<Object, String> {
    let mut o = crate::collision3d::locked_area(surface, x, y, w, h)?;
    o.props.insert_raw(RESTRICTED_KEY, 0, Value::Bool(true));
    Ok(o)
}

/// Whether locked area `o` keeps cut-outs out only; items may stand in it (P3D-021).
pub fn restricts_cutouts(o: &Object) -> bool {
    flag(o, RESTRICTED_KEY)
}

/// The restricted cut-out areas acting on `surface`, in its coordinates: its own and those
/// of the other mounting surfaces of the same item, mirrored through it (P3D-021: they pass
/// through the whole item).
pub(crate) fn restricted_rects(doc: &Document, surface: ObjectId) -> Vec<[f64; 4]> {
    let Some(s) = doc.get(surface) else {
        return Vec::new();
    };
    let to_local = p3::placement(s).inverse();
    let siblings: Vec<&Object> = match s.parent {
        Some(item) => lg::of_item(doc, item)
            .into_iter()
            .filter(|o| lg::kind(o) == Some(Kind::MountingSurface))
            .collect(),
        None => vec![s],
    };
    let mut out = Vec::new();
    for other in siblings {
        let from = p3::placement(other);
        for a in doc
            .children(other.id)
            .filter(|o| o.class == crate::collision3d::LOCKED_CLASS && restricts_cutouts(o))
            .filter_map(crate::collision3d::rect)
        {
            out.push(seen_from(&to_local.then_inner(&from), a));
        }
    }
    out
}

/// Whether cut-out `c` on `surface` lies wholly or partly in a restricted cut-out area
/// (P3D-016, P3D-021).
pub fn restricted(doc: &Document, surface: ObjectId, c: &Cutout) -> bool {
    let areas = restricted_rects(doc, surface);
    !areas.is_empty() && meets(&bounds(c), &areas)
}

/// The box around cut-out `c` as `[x, y, w, h]`. Of a user outline, whose file is not at
/// hand here, its origin with a little around it.
fn bounds(c: &Cutout) -> [f64; 4] {
    let points = symbol(c, None).into_iter().flatten();
    let (lo, hi) = points.fold(
        ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN)),
        |(lo, hi), p| {
            (
                (lo.0.min(p.x), lo.1.min(p.y)),
                (hi.0.max(p.x), hi.1.max(p.y)),
            )
        },
    );
    [lo.0, lo.1, hi.0 - lo.0, hi.1 - lo.1]
}

/// Whether box `b` reaches into one of `others`; touching does not.
fn meets(b: &[f64; 4], others: &[[f64; 4]]) -> bool {
    const TOUCHING: f64 = 1e-6;
    let apart = |a: f64, w: f64, b: f64, v: f64| a + w <= b + TOUCHING || b + v <= a + TOUCHING;
    others
        .iter()
        .any(|o| !apart(b[0], b[2], o[0], o[2]) && !apart(b[1], b[3], o[1], o[3]))
}

/// The cut-outs length-variable `item` gets on the surface it stands on (P3D-016), in its own
/// coordinates: one that would lie wholly or partly in a restricted cut-out area is moved
/// along the item to the nearest free place, and left out when there is none.
pub fn length_holes(doc: &Document, item: &Object) -> Vec<Cutout> {
    let length = crate::mechanics3d::length_of(item);
    let holes = item_holes(doc, item, Some(length));
    let Some(surface) = crate::arrange3d::carrier(doc, item) else {
        return holes;
    };
    let areas = restricted_rects(doc, surface.id);
    if areas.is_empty() {
        return holes;
    }
    // The areas as the item sees them.
    let to_item = p3::world(doc, item)
        .inverse()
        .then_inner(&p3::world(doc, surface));
    let areas: Vec<[f64; 4]> = areas.iter().map(|a| seen_from(&to_item, *a)).collect();
    let (free, blocked): (Vec<Cutout>, Vec<Cutout>) =
        holes.into_iter().partition(|c| !meets(&bounds(c), &areas));
    let mut taken: Vec<[f64; 4]> = free.iter().map(bounds).collect();
    let mut out = free;
    for c in blocked {
        let b = bounds(&c);
        // Right beside an area or a hole there already is as near as it gets.
        let beside = areas
            .iter()
            .chain(&taken)
            .flat_map(|o| [o[0] - (b[0] + b[2]), o[0] + o[2] - b[0]]);
        let fits = |by: &f64| {
            let b = [b[0] + by, b[1], b[2], b[3]];
            b[0] >= 0.0 && b[0] + b[2] <= length && !meets(&b, &areas) && !meets(&b, &taken)
        };
        let Some(by) = beside
            .filter(fits)
            .min_by(|x, y| x.abs().total_cmp(&y.abs()))
        else {
            continue;
        };
        taken.push([b[0] + by, b[1], b[2], b[3]]);
        out.push(Cutout {
            at: (c.at.0 + by, c.at.1),
            ..c
        });
    }
    out.sort_by(|a, b| a.at.0.total_cmp(&b.at.0));
    out
}

/// Rectangle `[x, y, w, h]` carried by `t` into another plane: the box around it there.
fn seen_from(t: &seized_geom::model3d::Rigid, [x, y, w, h]: [f64; 4]) -> [f64; 4] {
    let corners = [(x, y), (x + w, y), (x, y + h), (x + w, y + h)].map(|(u, v)| {
        let p = t.apply(v3(u, v, 0.0));
        (p.x, p.y)
    });
    let min = |f: fn(&(f64, f64)) -> f64| corners.iter().map(f).fold(f64::MAX, f64::min);
    let max = |f: fn(&(f64, f64)) -> f64| corners.iter().map(f).fold(f64::MIN, f64::max);
    let (x0, y0) = (min(|c| c.0), min(|c| c.1));
    [x0, y0, max(|c| c.0) - x0, max(|c| c.1) - y0]
}

// --- Holes of a surface (P3D-011) --------------------------------------------------------

/// One hole of a mounting surface: the cut-out in surface coordinates and the item it
/// comes from.
#[derive(Debug, Clone, PartialEq)]
pub struct SurfaceHole {
    pub item: ObjectId,
    pub cutout: Cutout,
}

/// The pattern holes of mounting surface `surface` (P3D-011, ADR-0138): every hole of the
/// items mounted on it, and the *always make* holes of items mounted on those, in surface
/// coordinates, without those in restricted cut-out areas.
pub fn surface_holes(doc: &Document, surface: &Object) -> Vec<SurfaceHole> {
    let to_local = p3::world(doc, surface).inverse();
    let areas = restricted_rects(doc, surface.id);
    let mut out = Vec::new();
    let mut stack: Vec<(ObjectId, bool)> = crate::collision3d::items_on(doc, surface)
        .into_iter()
        .map(|i| (i, true))
        .collect();
    while let Some((id, direct)) = stack.pop() {
        let Some(item) = doc.get(id) else { continue };
        let holes = match crate::mechanics3d::length_kind(item) {
            Some(_) => length_holes(doc, item),
            None => item_holes(doc, item, None),
        };
        let w = p3::world(doc, item);
        for c in holes {
            if !direct && !c.always {
                continue;
            }
            let p = to_local.apply(w.apply(v3(c.at.0, c.at.1, 0.0)));
            let at = (p.x, p.y);
            // The hole turns with its item; one seen from behind turns the other way.
            let angle = if c.kind.turns() {
                let on = |v| to_local.apply_direction(w.apply_direction(v));
                let (x, y) = (on(v3(1.0, 0.0, 0.0)), on(v3(0.0, 1.0, 0.0)));
                let own = if x.x * y.y - x.y * y.x < 0.0 {
                    -c.angle
                } else {
                    c.angle
                };
                upright(x.y.atan2(x.x).to_degrees() + own)
            } else {
                c.angle
            };
            let cutout = Cutout { at, angle, ..c };
            if meets(&bounds(&cutout), &areas) {
                continue;
            }
            out.push(SurfaceHole { item: id, cutout });
        }
        stack.extend(
            doc.children(id)
                .filter(|c| p3::is_item(c))
                // A busbar system stands on its supports.
                .map(|c| (c.id, direct && crate::busbars3d::is_support(c))),
        );
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::{PropertyRegistry, class};

    fn pattern_doc(rows: &[&[(&str, Value)]]) -> (Document, ObjectId) {
        let mut doc = Document::new();
        let mut p = Object::new(PATTERN_CLASS);
        p.props.insert_raw(NAME_KEY, 0, Value::Text("DUCT".into()));
        let pid = p.id;
        doc.insert(p);
        for values in rows {
            let (_, c) = ITEMS.add(&doc, pid, values);
            if let Change::Insert(o) = c {
                doc.insert(o);
            }
        }
        (doc, pid)
    }

    #[test]
    fn every_fourth_hole_of_a_duct_pattern() {
        // PART-027 AC: n = 4 on a duct gives every fourth hole.
        let (doc, p) = pattern_doc(&[&[
            (DRILL_TYPE_KEY, Value::Int(DrillType::Drill.code())),
            (X_KEY, Value::Dec(25.0)),
            (Y_KEY, Value::Dec(20.0)),
            (DIMENSION_KEYS[0], Value::Dec(5.0)),
            (SPACING_KEY, Value::Dec(50.0)),
            (END_SPACING_KEY, Value::Dec(25.0)),
            (EVERY_KEY, Value::Int(4)),
        ]]);
        let pattern = doc.get(p).unwrap();
        // 1000 mm: holes at 25, 75 … 975 (20 positions); every fourth: 25, 225, 425, 625, 825.
        let xs: Vec<f64> = holes(&doc, pattern, (0.0, 0.0), Some(1000.0))
            .iter()
            .map(|h| h.at.0)
            .collect();
        assert_eq!(xs, [25.0, 225.0, 425.0, 625.0, 825.0]);
        // A fixed item: the first position only, offset.
        let fixed = holes(&doc, pattern, (10.0, 5.0), None);
        assert_eq!(fixed.len(), 1);
        assert_eq!(fixed[0].at, (35.0, 25.0));
    }

    #[test]
    fn cut_outs_are_held_by_their_handles() {
        // P3D-019: nine handles, several in a row, a pattern held by its origin.
        let slot = Cutout {
            kind: DrillType::Slot,
            subtype: Subtype::Square,
            at: (0.0, 0.0),
            angle: 0.0,
            dimensions: [40.0, 10.0, 0.0],
            outline: String::new(),
            always: false,
        };
        let one = Group::new(vec![slot.clone()], &mut |_| None).unwrap();
        let mut a = ar::Arrangement {
            distance: 5.0,
            ..ar::Arrangement::default()
        };
        let near =
            |c: &Cutout, x: f64, y: f64| (c.at.0 - x).abs() < 0.1 && (c.at.1 - y).abs() < 0.1;
        // By its lower left, three beside each other 5 mm apart.
        let row = one.row(3, (100.0, 100.0), &a);
        assert!(
            near(&row[0], 120.0, 105.0) && near(&row[2], 210.0, 105.0),
            "{row:?}"
        );
        // Turned about its centre.
        a.handle = ar::Handle { column: 1, row: 1 };
        a.angle = 90.0;
        let row = one.row(1, (100.0, 100.0), &a);
        assert!(near(&row[0], 100.0, 100.0) && row[0].angle == 90.0);
        // Two holes of a pattern keep to its origin.
        let hole = |x: f64| Cutout {
            kind: DrillType::Drill,
            at: (x, 0.0),
            dimensions: [5.0, 0.0, 0.0],
            ..slot.clone()
        };
        let pattern = Group::new(vec![hole(10.0), hole(30.0)], &mut |_| None).unwrap();
        a.graphical = true;
        let row = pattern.row(1, (0.0, 0.0), &a);
        assert!(
            near(&row[0], 0.0, 10.0) && near(&row[1], 0.0, 30.0),
            "{row:?}"
        );
        // An outline without its file is a cross at its origin.
        let lost = Cutout {
            kind: DrillType::Outline,
            ..slot.clone()
        };
        assert_eq!(symbol(&lost, None).len(), 2);
        assert_eq!(symbol(&hole(0.0), None).len(), 1);
    }

    #[test]
    fn cut_out_dimensions_are_checked() {
        // P3D-019: a slot longer than high; no angle for drill holes; an outline needs a file.
        let c = |kind, dims: [f64; 3]| Cutout {
            kind,
            subtype: Subtype::Square,
            at: (0.0, 0.0),
            angle: 0.0,
            dimensions: dims,
            outline: String::new(),
            always: false,
        };
        assert!(c(DrillType::Rectangle, [40.0, 20.0, 3.0]).check().is_ok());
        assert!(c(DrillType::Slot, [10.0, 20.0, 0.0]).check().is_err());
        assert!(c(DrillType::Drill, [0.0, 0.0, 0.0]).check().is_err());
        assert!(c(DrillType::Outline, [0.0; 3]).check().is_err());
        let mut turned = c(DrillType::Drill, [5.0, 0.0, 0.0]);
        turned.angle = 45.0;
        assert!(turned.check().is_err());
    }

    /// A panel with a 400 × 200 device that has a part with a 4-hole pattern.
    pub(crate) fn panel_with_device() -> (Session, ObjectId, ObjectId, ObjectId) {
        use crate::mechanics3d as m3;
        use seized_geom::model3d::{Model, Rigid};
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let (space, c) = crate::layout_space::create(&s.doc, root_id, "1", "").unwrap();
        s.commit("ls", vec![c]).unwrap();
        let mut n = 0u32;
        let mut st = move |_m: &Model| {
            n += 1;
            Ok(format!("{n:064x}"))
        };
        let (panel, c) = m3::mounting_panel(
            &s.doc,
            &[],
            space,
            &Rigid::IDENTITY,
            (1000.0, 1000.0, 3.0),
            &mut st,
        )
        .unwrap();
        s.commit("panel", c).unwrap();
        let surface = lg::of_item(&s.doc, panel)
            .into_iter()
            .find(|o| lg::kind(o) == Some(Kind::MountingSurface))
            .unwrap()
            .id;
        // The part with its Manufacturing row and the pattern in the project's store.
        let mut part = Object::new(crate::parts::CLASS);
        part.props
            .insert_raw(crate::parts::NUMBER_KEY, 0, Value::Text("DEV-1".into()));
        let mut store_changes = Vec::new();
        let store = match crate::part_reference::store(&s.doc) {
            Some(st) => st.id,
            None => {
                let mut st = Object::new(crate::parts::DATABASE_CLASS);
                st.parent = Some(root_id);
                let id = st.id;
                store_changes.push(Change::Insert(st));
                id
            }
        };
        part.parent = Some(store);
        let part_id = part.id;
        store_changes.push(Change::Insert(part));
        let mut pat = Object::new(PATTERN_CLASS);
        pat.parent = Some(store);
        pat.props
            .insert_raw(NAME_KEY, 0, Value::Text("FOUR".into()));
        let pat_id = pat.id;
        store_changes.push(Change::Insert(pat));
        s.commit_system("store", store_changes).unwrap();
        let mut ch = Vec::new();
        let mut scratch = s.doc.clone();
        for (x, y, always) in [
            (10.0, 10.0, false),
            (390.0, 10.0, false),
            (10.0, 190.0, true),
            (390.0, 190.0, false),
        ] {
            let (_, c) = ITEMS.add(
                &scratch,
                pat_id,
                &[
                    (DRILL_TYPE_KEY, Value::Int(DrillType::Drill.code())),
                    (X_KEY, Value::Dec(x)),
                    (Y_KEY, Value::Dec(y)),
                    (DIMENSION_KEYS[0], Value::Dec(4.5)),
                    (ALWAYS_KEY, Value::Bool(always)),
                ],
            );
            crate::compress::apply_to(&mut scratch, &c);
            ch.push(c);
        }
        let (_, r) = REFS.add(
            &scratch,
            part_id,
            &[(REF_NAME_KEY, Value::Text("four".into()))],
        );
        ch.push(r);
        s.commit_system("pattern", ch).unwrap();
        // The device placed on the panel with the part.
        let mut f = Object::new(crate::function::CLASS);
        f.parent = Some(root_id);
        f.props.insert_raw(
            crate::identifier::Block::Device.key(),
            0,
            Value::Text("K1".into()),
        );
        let fid = f.id;
        s.commit_system("f", vec![Change::Insert(f)]).unwrap();
        let (_, c) = crate::devices3d::place_devices(
            &s.doc,
            s.doc.get(surface).unwrap(),
            (100.0, 100.0),
            &[crate::devices3d::ToPlace {
                unit: fid.into(),
                size: (400.0, 200.0, 60.0),
                body: None,
                pattern: None,
            }],
            (0.0, m3::DistanceReference::Edges),
            &mut st,
        )
        .unwrap();
        s.commit("place", c).unwrap();
        let item = crate::collision3d::items_on(&s.doc, s.doc.get(surface).unwrap())
            .into_iter()
            .find(|i| *i != fid)
            .unwrap();
        // The part stays with the device's function, as in every project.
        let refs = crate::part_reference::new_references(
            fid,
            &[crate::part_reference::Row::new("DEV-1", "")],
        )
        .unwrap();
        s.commit_system("part", refs).unwrap();
        (s, surface, item, pat_id)
    }

    #[test]
    fn a_placement_uses_the_drilling_pattern_chosen_for_it() {
        // P3D-045: another pattern than the part's, for this item alone.
        let (mut s, surface, item, pat) = panel_with_device();
        let holes = |s: &Session| surface_holes(&s.doc, s.doc.get(surface).unwrap()).len();
        assert_eq!(holes(&s), 4);
        let mut one = Object::new(PATTERN_CLASS);
        one.parent = s.doc.get(pat).unwrap().parent;
        one.props.insert_raw(NAME_KEY, 0, Value::Text("ONE".into()));
        let (_, hole) = ITEMS.add(
            &s.doc,
            one.id,
            &[
                (DRILL_TYPE_KEY, Value::Int(DrillType::Drill.code())),
                (DIMENSION_KEYS[0], Value::Dec(4.5)),
            ],
        );
        s.commit_system("one", vec![Change::Insert(one), hole])
            .unwrap();
        for (name, n) in [("ONE", 1), ("GONE", 0), ("FOUR", 4)] {
            let c = Change::set(item, USED_PATTERN_KEY, Value::Text(name.into()));
            s.commit("used", vec![c]).unwrap();
            assert_eq!(holes(&s), n, "{name}");
        }
    }

    #[test]
    fn a_restricted_area_removes_a_device_s_holes_from_the_drilling_view() {
        // P3D-011: the surface's holes; P3D-021 AC: a restricted cut-out area over the device
        // hides its holes inside, and refuses cut-outs.
        let (mut s, surface, _, pat) = panel_with_device();
        let sf = |s: &Session| s.doc.get(surface).unwrap().clone();
        let holes = surface_holes(&s.doc, &sf(&s));
        assert_eq!(holes.len(), 4, "{holes:?}");
        let xs: Vec<(f64, f64)> = holes
            .iter()
            .map(|h| ((h.cutout.at.0).round(), (h.cutout.at.1).round()))
            .collect();
        assert!(xs.contains(&(110.0, 110.0)), "{xs:?}");
        // The left half of the device restricted.
        let area = restricted_area(&sf(&s), 100.0, 100.0, 150.0, 200.0).unwrap();
        s.commit("area", vec![Change::Insert(area)]).unwrap();
        // Items may still stand there.
        let on_it = ((110.0, 110.0), (20.0, 20.0));
        assert!(!crate::collision3d::in_locked_area(
            &s.doc, surface, on_it.0, on_it.1
        ));
        let holes = surface_holes(&s.doc, &sf(&s));
        assert_eq!(holes.len(), 2, "{holes:?}");
        // Cut-outs: not into the area; elsewhere a rounded rectangle 40 × 20, radius 3, under
        // its surface.
        let rounded = Cutout {
            kind: DrillType::Rectangle,
            subtype: Subtype::Rounded,
            at: (600.0, 600.0),
            angle: 0.0,
            dimensions: [40.0, 20.0, 3.0],
            outline: String::new(),
            always: false,
        };
        let refused = insert(
            &s.doc,
            &sf(&s),
            &Cutout {
                at: (120.0, 120.0),
                ..rounded.clone()
            },
        );
        assert!(refused.unwrap_err().contains("restricted"));
        let o = insert(&s.doc, &sf(&s), &rounded).unwrap();
        let id = o.id;
        s.commit("cutout", vec![Change::Insert(o)]).unwrap();
        let placed = s.doc.get(id).unwrap();
        assert_eq!(placed.parent, Some(surface));
        let (c, t) = cutout_of(placed).unwrap();
        assert_eq!(
            (c.kind, c.subtype, c.dimensions),
            (DrillType::Rectangle, Subtype::Rounded, [40.0, 20.0, 3.0])
        );
        assert_eq!(t, 3.0);
        // P3D-020: the area smaller, all four holes again.
        let area = s
            .doc
            .children(surface)
            .find(|o| restricts_cutouts(o))
            .unwrap();
        let small = lg::Limits {
            min: (0.0, 0.0),
            max: (20.0, 20.0),
        };
        let c = crate::collision3d::resize_area(area, small).unwrap();
        s.commit("size", vec![c]).unwrap();
        assert_eq!(surface_holes(&s.doc, &sf(&s)).len(), 4);
        // From drilling pattern: four separate cut-outs. Placed ones keep out as new ones do.
        assert_eq!(holes_of(&s, pat).len(), 4);
        let o = s.doc.get(id).unwrap();
        let into = Cutout {
            at: (10.0, 10.0),
            ..rounded
        };
        assert!(change(&s.doc, o, &into).is_err());
    }

    fn holes_of(s: &Session, pattern: ObjectId) -> Vec<Cutout> {
        let group = holes(&s.doc, s.doc.get(pattern).unwrap(), (0.0, 0.0), None);
        let one = Group::new(group, &mut |_| None).unwrap();
        one.row(1, (500.0, 300.0), &ar::Arrangement::default())
    }

    #[test]
    fn a_rail_s_hole_in_a_restricted_area_moves_beside_it() {
        // P3D-016: a rail 500 long with a hole of 5 every 100 mm, 6 in all.
        let (mut s, surface, _, pat) = panel_with_device();
        let sf = |s: &Session| s.doc.get(surface).unwrap().clone();
        let (id, rail) = crate::mechanics3d::length_item(
            &sf(&s),
            crate::mechanics3d::LengthKind::MountingRail,
            (35.0, 7.5),
            ((100.0, 500.0), (600.0, 500.0)),
            crate::mechanics3d::LengthHandle::Center,
            &mut |_: &seized_geom::model3d::Model| Ok("0".repeat(64)),
        )
        .unwrap();
        s.commit("rail", rail).unwrap();
        let mut row = Object::new(PATTERN_CLASS);
        row.parent = s.doc.get(pat).unwrap().parent;
        row.props.insert_raw(NAME_KEY, 0, Value::Text("ROW".into()));
        let (_, hole) = ITEMS.add(
            &s.doc,
            row.id,
            &[
                (DRILL_TYPE_KEY, Value::Int(DrillType::Drill.code())),
                (X_KEY, Value::Dec(25.0)),
                (Y_KEY, Value::Dec(17.5)),
                (DIMENSION_KEYS[0], Value::Dec(5.0)),
                (SPACING_KEY, Value::Dec(100.0)),
                (END_SPACING_KEY, Value::Dec(25.0)),
            ],
        );
        let used = Change::set(id, USED_PATTERN_KEY, Value::Text("ROW".into()));
        s.commit_system("row", vec![Change::Insert(row), hole, used])
            .unwrap();
        let along = |s: &Session| -> Vec<f64> {
            surface_holes(&s.doc, &sf(s))
                .iter()
                .filter(|h| h.item == id)
                .map(|h| (h.cutout.at.0 * 10.0).round() / 10.0)
                .collect()
        };
        assert_eq!(along(&s), [125.0, 225.0, 325.0, 425.0, 525.0]);
        let restrict = |s: &mut Session, x: f64, w: f64| {
            let area = restricted_area(&sf(s), x, 450.0, w, 100.0).unwrap();
            s.commit("area", vec![Change::Insert(area)]).unwrap();
        };
        // One hole wholly, the next one only by its edge.
        restrict(&mut s, 220.0, 103.0);
        assert_eq!(along(&s), [125.0, 217.5, 325.5, 425.0, 525.0]);
        // No room left on the whole rail: the holes are left out.
        restrict(&mut s, 90.0, 520.0);
        assert!(along(&s).is_empty());
    }

    #[test]
    fn cut_outs_turn_with_their_item() {
        // MFG-002: a slot across a device turned by a right angle runs the other way.
        let (mut s, surface, item, pat) = panel_with_device();
        let row = ITEMS.of(&s.doc, pat)[0].id;
        let set = |k: &str, v: Value| Change::set(row, k, v);
        let slot = vec![
            set(DRILL_TYPE_KEY, Value::Int(DrillType::Slot.code())),
            set(DIMENSION_KEYS[0], Value::Dec(30.0)),
            set(DIMENSION_KEYS[1], Value::Dec(5.0)),
            set(ANGLE_KEY, Value::Dec(10.0)),
        ];
        s.commit_system("slot", slot).unwrap();
        let angle = |s: &Session| {
            surface_holes(&s.doc, s.doc.get(surface).unwrap())
                .iter()
                .find(|h| h.cutout.kind == DrillType::Slot)
                .unwrap()
                .cutout
                .angle
        };
        assert_eq!(angle(&s), 10.0);
        let t = p3::placement(s.doc.get(item).unwrap()).then_inner(&lg::about_z(90.0));
        s.commit("turn", p3::set_placement(item, &t)).unwrap();
        assert_eq!(angle(&s), 100.0);
    }
}
