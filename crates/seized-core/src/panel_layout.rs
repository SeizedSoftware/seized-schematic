//! The 2D panel layout (T7.1, ADR-0106; spec GED-072, GED-074, GED-075, GED-079, PDAT-025).
//!
//! On a panel layout page, mounting panels and part placements are functions with a
//! rectangle for geometry, as device boxes are: a panel of the "Mounting panel" definition,
//! a placement of a "Part placement" definition with the panel layout (or detailed panel
//! layout) representation type. Locked areas are rectangles of a class of their own. The
//! placement rule here decides where a part may go: inside one panel, outside every locked
//! area, clear of every other placement, each with its mounting clearances.

use std::collections::HashMap;

use seized_geom::{Point, Rect, Shape};

use crate::command::Change;
use crate::device_tag::Completion;
use crate::format::Choice;
use crate::function::{self, Function, Representation};
use crate::identifier::Block;
use crate::object::{Document, Object, ObjectId};
use crate::page::PageType;
use crate::part_reference as pr;
use crate::value::Value;

/// The definition of mounting panels (GED-075).
pub const MOUNTING_PANEL: &str =
    "general/general_special_functions/mounting_panel/mounting_panel/mounting_panel";
/// The definition of a placement of a "normal item" (GED-077).
pub const PLACEMENT: &str =
    "general/general_special_functions/part_placement/part_placement/part_placement_general_device";
/// The common part of every part placement definition's key.
const PLACEMENT_PREFIX: &str = "general/general_special_functions/part_placement/";

/// Locked areas (GED-079): rectangles on a panel layout page refusing placements.
pub const LOCKED_AREA_CLASS: &str = "locked_area";

/// A placement's mounting clearances in mm, as taken from its part (GED-074): stored on it
/// so a later change of the part shows only after "Update part dimensions".
pub const CLEARANCE_LEFT_KEY: &str = "placement.clearance_left";
pub const CLEARANCE_RIGHT_KEY: &str = "placement.clearance_right";
pub const CLEARANCE_ABOVE_KEY: &str = "placement.clearance_above";
pub const CLEARANCE_BELOW_KEY: &str = "placement.clearance_below";

/// A placement's rotation in quarter turns counter-clockwise (GED-086), stored when not 0:
/// its rectangle is the part's turned, so updating its dimensions turns them again.
pub const ROTATION_KEY: &str = "placement.rotation";
/// GED-086: a placement whose extension and distances were entered by hand; updating part
/// dimensions from master data leaves it alone.
pub const MANUAL_KEY: &str = "placement.manual";

const PART_CLEARANCES: [(&str, &str); 4] = [
    ("part.mounting_clearance_width_left", CLEARANCE_LEFT_KEY),
    ("part.mounting_clearance_width_right", CLEARANCE_RIGHT_KEY),
    ("part.mounting_clearance_height_above", CLEARANCE_ABOVE_KEY),
    ("part.mounting_clearance_height_below", CLEARANCE_BELOW_KEY),
];

/// Whether `o` is a mounting panel.
pub fn is_panel(o: &Object) -> bool {
    o.class == function::CLASS && Function(o).definition_key() == MOUNTING_PANEL
}

/// Whether `o` is a part placement.
pub fn is_placement(o: &Object) -> bool {
    o.class == function::CLASS && Function(o).definition_key().starts_with(PLACEMENT_PREFIX)
}

/// Whether `o` is a detailed placement: shown again, never counted (GED-074).
pub fn is_detailed(o: &Object) -> bool {
    is_placement(o) && Function(o).representation() == Representation::DetailedPanelLayout
}

/// Whether `o` is a locked area.
pub fn is_locked_area(o: &Object) -> bool {
    o.class == LOCKED_AREA_CLASS
}

fn rect_of(o: &Object) -> Option<Rect> {
    match crate::graphics::shape_of(o)? {
        s @ Shape::Rectangle { .. } => Some(s.bounds()),
        _ => None,
    }
}

/// A part's footprint: its body and its mounting clearances, in mm.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Footprint {
    pub width: f64,
    pub height: f64,
    pub left: f64,
    pub right: f64,
    pub above: f64,
    pub below: f64,
}

fn number(o: &Object, key: &str) -> Option<f64> {
    match o.get(key)? {
        Value::Dec(d) => Some(*d),
        Value::Int(n) => Some(*n as f64),
        Value::Text(t) => t.replace(',', ".").trim().parse().ok(),
        _ => None,
    }
}

impl Footprint {
    /// The footprint of part `part` from its width, height and clearances; none without a
    /// width and height greater than 0 (GED-077: only those are accepted).
    pub fn of_part(part: &Object) -> Option<Footprint> {
        let width = number(part, crate::part_data::WIDTH_KEY).filter(|w| *w > 0.0)?;
        let height = number(part, crate::part_data::HEIGHT_KEY).filter(|h| *h > 0.0)?;
        let c = |k: &str| number(part, k).unwrap_or(0.0).max(0.0);
        Some(Footprint {
            width,
            height,
            left: c(PART_CLEARANCES[0].0),
            right: c(PART_CLEARANCES[1].0),
            above: c(PART_CLEARANCES[2].0),
            below: c(PART_CLEARANCES[3].0),
        })
    }

    /// The footprint stored on placement `o`.
    pub fn of_placement(o: &Object) -> Option<Footprint> {
        let r = rect_of(o)?;
        let c = |k: &str| number(o, k).unwrap_or(0.0);
        Some(Footprint {
            width: r.width(),
            height: r.height(),
            left: c(CLEARANCE_LEFT_KEY),
            right: c(CLEARANCE_RIGHT_KEY),
            above: c(CLEARANCE_ABOVE_KEY),
            below: c(CLEARANCE_BELOW_KEY),
        })
    }

    /// The footprint turned by `quarter_turns` counter-clockwise (GED-086): width and
    /// height swap at odd turns, and each clearance moves with the side it belongs to.
    pub fn rotated(&self, quarter_turns: u8) -> Footprint {
        let mut f = *self;
        for _ in 0..quarter_turns % 4 {
            // A quarter turn counter-clockwise: the right side goes up, the top left.
            f = Footprint {
                width: f.height,
                height: f.width,
                left: f.above,
                above: f.right,
                right: f.below,
                below: f.left,
            };
        }
        f
    }

    /// The body placed with handle `handle` at `at` (GED-086).
    pub fn body_with(&self, at: Point, handle: Handle) -> Rect {
        let (h, v) = handle.offsets();
        let min = Point::new(at.x - h * self.width, at.y - v * self.height);
        Rect::from_corners(min, Point::new(min.x + self.width, min.y + self.height))
    }

    /// The body placed with its handle, the middle of its left edge (GED-074), at `at`.
    pub fn body_at(&self, at: Point) -> Rect {
        Rect::from_corners(
            Point::new(at.x, at.y - self.height / 2.0),
            Point::new(at.x + self.width, at.y + self.height / 2.0),
        )
    }

    /// `body` grown by the clearances: the space the part takes.
    pub fn outer(&self, body: Rect) -> Rect {
        Rect::from_corners(
            Point::new(body.min.x - self.left, body.min.y - self.below),
            Point::new(body.max.x + self.right, body.max.y + self.above),
        )
    }
}

crate::format::choice_enum!(
    /// Where on a part its handle lies (GED-086): the point that goes where the user
    /// clicks. Placements are rectangles, so the handle is one of its nine reference points.
    Handle {
        TopLeft = 0 => "Top left",
        TopCenter = 1 => "Top center",
        TopRight = 2 => "Top right",
        MiddleLeft = 3 => "Middle left",
        Center = 4 => "Center",
        MiddleRight = 5 => "Middle right",
        BottomLeft = 6 => "Bottom left",
        BottomCenter = 7 => "Bottom center",
        BottomRight = 8 => "Bottom right",
    }
);

impl Handle {
    /// The handle's place on the body as fractions of its width and height from the lower
    /// left corner.
    fn offsets(self) -> (f64, f64) {
        let code = self.code();
        let h = [0.0, 0.5, 1.0][(code % 3) as usize];
        // Codes run from the top row down; y grows upwards.
        let v = [1.0, 0.5, 0.0][(code / 3) as usize];
        (h, v)
    }
}

/// Whether `a` and `b` share more than an edge: abutting rectangles do not overlap.
fn overlap(a: Rect, b: Rect) -> bool {
    const EPS: f64 = 1e-6;
    a.min.x < b.max.x - EPS
        && b.min.x < a.max.x - EPS
        && a.min.y < b.max.y - EPS
        && b.min.y < a.max.y - EPS
}

/// Where part placement `outer` (body with clearances) may go on `page` (GED-072, GED-074,
/// GED-079): the panel holding it, or why it is refused. `ignore` is a placement being
/// moved, which does not block itself.
pub fn check(
    doc: &Document,
    page: ObjectId,
    outer: Rect,
    ignore: Option<ObjectId>,
) -> Result<ObjectId, String> {
    let p = doc.get(page).ok_or("No such page")?;
    if crate::page::PageRef(p).page_type() != PageType::PanelLayout {
        return Err("Parts are placed on panel layout pages only".into());
    }
    let content: Vec<&Object> = doc.children(page).collect();
    let panel = content
        .iter()
        .filter(|o| is_panel(o))
        .find(|o| rect_of(o).is_some_and(|r| r.contains_rect(outer)))
        .ok_or("A part is placed on a mounting panel only: this lies outside every panel")?;
    if content
        .iter()
        .filter(|o| is_locked_area(o))
        .filter_map(|o| rect_of(o))
        .any(|r| overlap(r, outer))
    {
        return Err("The place lies in a locked area".into());
    }
    if let Some(o) = content
        .iter()
        .filter(|o| is_placement(o) && Some(o.id) != ignore)
        .find(|o| {
            Footprint::of_placement(o)
                .zip(rect_of(o))
                .is_some_and(|(f, body)| overlap(f.outer(body), outer))
        })
    {
        return Err(format!(
            "The place overlaps the placement of {}",
            o.text(Block::Device.key())
        ));
    }
    Ok(panel.id)
}

/// The equipment direction of multiple placement (GED-074).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Left to right.
    Horizontal,
    /// Top to bottom.
    Vertical,
}

/// One part to place: its part and its DT.
#[derive(Debug, Clone)]
pub struct Item<'a> {
    pub part: &'a Object,
    pub tag: Vec<(Block, String)>,
    /// GED-086 manual input: the extension and distances entered for it, instead of the
    /// part's dimensions.
    pub manual: Option<Footprint>,
    /// GED-081: a new device, which takes the structure identifiers of the panel it is
    /// placed on where its DT names none.
    pub inherit: bool,
}

impl<'a> Item<'a> {
    pub fn new(part: &'a Object, tag: Vec<(Block, String)>) -> Item<'a> {
        Item {
            part,
            tag,
            manual: None,
            inherit: false,
        }
    }

    /// Its unturned footprint: the manual one, else its part's; refused for a part without
    /// dimensions.
    pub fn footprint(&self) -> Result<Footprint, String> {
        self.manual
            .or_else(|| Footprint::of_part(self.part))
            .ok_or_else(|| {
                format!(
                    "Part {} has no width and height: it cannot be placed",
                    crate::parts::Part(self.part).number()
                )
            })
    }
}

/// How parts are placed (GED-086): the equipment direction of multiple placement, the
/// rotation and where the handle lies.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placing {
    pub direction: Direction,
    /// Counter-clockwise quarter turns.
    pub quarter_turns: u8,
    pub handle: Handle,
}

impl Default for Placing {
    fn default() -> Placing {
        Placing {
            direction: Direction::Horizontal,
            quarter_turns: 0,
            handle: Handle::MiddleLeft,
        }
    }
}

/// GED-086: the panel layout defaults of the user settings.
pub const DIRECTION_SETTING: &str = "user.panel_layout.direction";
pub const ROTATION_SETTING: &str = "user.panel_layout.rotation";
pub const HANDLE_SETTING: &str = "user.panel_layout.handle";
/// "dimensions" (from parts master data) or "manual" (the Extension and distance dialog).
pub const APPLY_SETTING: &str = "user.panel_layout.apply";

/// The stored values of [`HANDLE_SETTING`], in [`Handle`] code order.
pub const HANDLE_CODES: [&str; 9] = [
    "top_left",
    "top_center",
    "top_right",
    "middle_left",
    "center",
    "middle_right",
    "bottom_left",
    "bottom_center",
    "bottom_right",
];

impl Placing {
    /// The defaults of the user settings (GED-086).
    pub fn from_settings(s: &crate::settings::Settings) -> Placing {
        let handle = HANDLE_CODES
            .iter()
            .position(|c| *c == s.text(HANDLE_SETTING))
            .map_or(Handle::MiddleLeft, |k| Handle::from_code(k as i64));
        Placing {
            direction: if s.text(DIRECTION_SETTING) == "vertical" {
                Direction::Vertical
            } else {
                Direction::Horizontal
            },
            quarter_turns: (s.text(ROTATION_SETTING).parse::<u16>().unwrap_or(0) / 90 % 4) as u8,
            handle,
        }
    }
}

/// Whether the user settings ask for manual input of each placement's extension and
/// distances (GED-086).
pub fn manual_input(s: &crate::settings::Settings) -> bool {
    s.text(APPLY_SETTING) == "manual"
}

/// The middle of the left edge of footprint `fp` placed with `handle` at `at`: the point
/// [`place`] and [`place_strip`] take.
pub fn anchor(fp: &Footprint, at: Point, handle: Handle) -> Point {
    let b = fp.body_with(at, handle);
    Point::new(b.min.x, (b.min.y + b.max.y) / 2.0)
}

fn rectangle(r: Rect) -> Shape {
    Shape::Rectangle {
        corner: r.min,
        width: r.width(),
        height: r.height(),
        angle: 0.0,
    }
}

/// The changes making a placement of `item` turned by `quarter_turns`, the middle of its
/// left edge at `at`, on `page` (GED-074): a function of the placement definition of its
/// part's classification (GED-077) and the panel layout representation, its rectangle the
/// part's size (or the manual one), its clearances the part's, one part reference of
/// quantity 1. Refused by the placement rule, or for a part without dimensions.
pub fn place(
    doc: &Document,
    page: ObjectId,
    at: Point,
    item: &Item<'_>,
    quarter_turns: u8,
    c: &Completion,
) -> Result<(ObjectId, Vec<Change>), String> {
    let part = crate::parts::Part(item.part);
    let fp = item.footprint()?.rotated(quarter_turns);
    let body = fp.body_at(at);
    let panel = check(doc, page, fp.outer(body), None)?;
    let tag = match doc.get(panel) {
        Some(p) if item.inherit => inherited(p, &item.tag),
        _ => item.tag.clone(),
    };
    let definition = placement_definition(item.part);
    let (id, mut changes) = placement_function(doc, page, &definition, body, &fp, &tag, c)?;
    if let Some(Change::Insert(o)) = changes.first_mut() {
        if !quarter_turns.is_multiple_of(4) {
            o.props
                .insert_raw(ROTATION_KEY, 0, Value::Int(i64::from(quarter_turns % 4)));
        }
        if item.manual.is_some() {
            o.props.insert_raw(MANUAL_KEY, 0, Value::Bool(true));
        }
    }
    changes.extend(pr::new_references(
        id,
        &[pr::Row::new(part.number(), part.variant())],
    )?);
    Ok((id, changes))
}

/// Multiple placement (GED-074, GED-086): the first item with its handle `how.handle` at
/// `at`, each next one beside the previous in `how.direction`, their clearances abutting,
/// until one does not fit; every one turned by `how.quarter_turns`. Returns the placements
/// made, their changes, and why the rest stopped, if it did.
pub fn place_multiple(
    doc: &Document,
    page: ObjectId,
    at: Point,
    items: &[Item<'_>],
    how: &Placing,
    c: &Completion,
) -> (Vec<ObjectId>, Vec<Change>, Option<String>) {
    let direction = how.direction;
    // Each placement is checked against the ones before it: on a scratch copy of `doc`.
    let mut scratch = doc.clone();
    let (mut ids, mut out) = (Vec::new(), Vec::new());
    let mut next = at;
    for item in items {
        let fp = match item.footprint() {
            Ok(fp) => fp.rotated(how.quarter_turns),
            Err(e) => return (ids, out, Some(e)),
        };
        if ids.is_empty() {
            next = anchor(&fp, at, how.handle);
        } else {
            // `next` holds the outer edge of the previous placement: step over this one's
            // own clearance to its handle.
            next = match direction {
                Direction::Horizontal => Point::new(next.x + fp.left, next.y),
                Direction::Vertical => Point::new(next.x, next.y - fp.above - fp.height / 2.0),
            };
        }
        match place(&scratch, page, next, item, how.quarter_turns, c) {
            Ok((id, changes)) => {
                for ch in &changes {
                    crate::compress::apply_to(&mut scratch, ch);
                }
                out.extend(changes);
                ids.push(id);
                let body = fp.body_at(next);
                next = match direction {
                    Direction::Horizontal => Point::new(body.max.x + fp.right, next.y),
                    Direction::Vertical => Point::new(next.x, body.min.y - fp.below),
                };
            }
            Err(e) => return (ids, out, Some(e)),
        }
    }
    (ids, out, None)
}

/// The changes making a mounting panel `r` on `page` with DT `tag` (GED-075): a free panel,
/// the main function of its device.
pub fn new_panel(
    doc: &Document,
    page: ObjectId,
    r: Rect,
    tag: &[(Block, String)],
    c: &Completion,
) -> Result<(ObjectId, Vec<Change>), String> {
    let p = doc.get(page).ok_or("No such page")?;
    if crate::page::PageRef(p).page_type() != PageType::PanelLayout {
        return Err("Mounting panels lie on panel layout pages only".into());
    }
    if r.width() <= 0.0 || r.height() <= 0.0 {
        return Err("A mounting panel needs a width and a height".into());
    }
    let (id, mut changes) = function::create(doc, page, MOUNTING_PANEL, tag, c)?;
    let Some(Change::Insert(o)) = changes.first_mut() else {
        unreachable!("function::create inserts the function first");
    };
    o.props.insert_raw(
        function::REPRESENTATION_KEY,
        0,
        Value::Int(Representation::PanelLayout.code()),
    );
    o.props
        .insert_raw(crate::graphics::GEOMETRY_KEY, 0, Value::Shape(rectangle(r)));
    Ok((id, changes))
}

/// The changes making a mounting panel of part `part` with its lower left corner at
/// `corner` (GED-074 "mounting panel as device"): sized by the part, which it carries.
/// Refused for a part without dimensions.
pub fn new_panel_of_part(
    doc: &Document,
    page: ObjectId,
    corner: Point,
    part: &Object,
    tag: &[(Block, String)],
    c: &Completion,
) -> Result<(ObjectId, Vec<Change>), String> {
    let p = crate::parts::Part(part);
    let fp = Footprint::of_part(part).ok_or_else(|| {
        format!(
            "Part {} has no width and height: the panel cannot be placed",
            p.number()
        )
    })?;
    let r = Rect::from_corners(
        corner,
        Point::new(corner.x + fp.width, corner.y + fp.height),
    );
    let (id, mut changes) = new_panel(doc, page, r, tag, c)?;
    changes.extend(pr::new_references(
        id,
        &[pr::Row::new(p.number(), p.variant())],
    )?);
    Ok((id, changes))
}

/// The change making locked area `r` on `page` (GED-079).
pub fn new_locked_area(
    doc: &Document,
    page: ObjectId,
    r: Rect,
) -> Result<(ObjectId, Change), String> {
    let p = doc.get(page).ok_or("No such page")?;
    if crate::page::PageRef(p).page_type() != PageType::PanelLayout {
        return Err("Locked areas lie on panel layout pages only".into());
    }
    let mut o = Object::new(LOCKED_AREA_CLASS);
    o.parent = Some(page);
    o.props
        .insert_raw(crate::graphics::GEOMETRY_KEY, 0, Value::Shape(rectangle(r)));
    let id = o.id;
    Ok((id, Change::Insert(o)))
}

/// The functions holding a device's parts besides its placements (PDAT-025): its main
/// functions, every main terminal of a strip among them.
fn holders<'a>(doc: &'a Document, functions: &[ObjectId]) -> Vec<&'a Object> {
    functions
        .iter()
        .filter_map(|f| doc.get(*f))
        .filter(|o| Function(o).is_main() && !is_placement(o))
        .collect()
}

/// PDAT-025: each part placement with its device's holders, the main functions that may
/// hold its part.
pub fn placement_holders(doc: &Document, c: &Completion) -> HashMap<ObjectId, Vec<ObjectId>> {
    let mut out = HashMap::new();
    for d in function::devices(doc, c) {
        let held: Vec<ObjectId> = holders(doc, &d.functions).iter().map(|o| o.id).collect();
        for f in d.functions.iter().filter_map(|f| doc.get(*f)) {
            if is_placement(f) {
                out.insert(f.id, held.clone());
            }
        }
    }
    out
}

fn part_key(o: &Object) -> (String, String) {
    (
        o.text(pr::NUMBER_KEY).to_string(),
        o.text(pr::VARIANT_KEY).to_string(),
    )
}

fn holds(doc: &Document, holders: &[&Object], r: &Object) -> bool {
    holders.iter().any(|h| {
        pr::references(doc, h.id)
            .into_iter()
            .any(|m| part_key(m) == part_key(r))
    })
}

/// PDAT-025: whether part reference `r` of `placement` is counted in the bill of
/// materials, given its device's `holders`: a detailed placement's never; a part a holder
/// also has is that same part, counted at the holder.
pub fn counted(doc: &Document, placement: &Object, r: &Object, holders: &[&Object]) -> bool {
    !is_detailed(placement) && !holds(doc, holders, r)
}

/// PDAT-025: the placements whose part their device's holders lack, each with the part
/// number: an error, though the part is listed. A device of placements only has none.
pub fn part_conflicts(doc: &Document, c: &Completion) -> Vec<(ObjectId, String)> {
    let mut out = Vec::new();
    for d in function::devices(doc, c) {
        let held = holders(doc, &d.functions);
        if held.is_empty() {
            continue;
        }
        for p in d.functions.iter().filter_map(|f| doc.get(*f)) {
            if !is_placement(p) || is_detailed(p) {
                continue;
            }
            for r in pr::references(doc, p.id) {
                if !holds(doc, &held, r) {
                    out.push((p.id, r.text(pr::NUMBER_KEY).to_string()));
                }
            }
        }
    }
    out
}

/// The placement definition of part `part` by its classification (GED-077): a terminal
/// strip for terminals of the mounting rail subgroup, a terminal for other terminals, a
/// plug for plugs, a PLC card for PLC parts, a general device ("normal item") otherwise.
pub fn placement_definition(part: &Object) -> String {
    let group = part.text(crate::parts::GROUP_KEY);
    let subgroup = part.text(crate::parts::SUBGROUP_KEY);
    let name = match group {
        "terminals" if subgroup == "mounting_rail" => "part_placement_terminal_strip",
        "terminals" => "part_placement_terminal",
        "plugs" => "part_placement_plug_male_female_pin",
        "plc" => "part_placement_plc_card",
        _ => return PLACEMENT.into(),
    };
    format!("{PLACEMENT_PREFIX}part_placement/{name}")
}

/// The mounting panel placement `o` lies on: the panel of its page holding its rectangle
/// with its clearances; none when it was moved off every panel ("incorrectly placed",
/// GED-073).
pub fn panel_of(doc: &Document, o: &Object) -> Option<ObjectId> {
    let outer = Footprint::of_placement(o)?.outer(rect_of(o)?);
    doc.children(o.parent?)
        .filter(|p| is_panel(p))
        .find(|p| rect_of(p).is_some_and(|r| r.contains_rect(outer)))
        .map(|p| p.id)
}

/// One part of a device as the panel layout navigator lists it (GED-073): how many the
/// device has and how many are placed.
#[derive(Debug, Clone, PartialEq)]
pub struct PartRow {
    /// The device's function holding the part; for a part only placements have, the first
    /// of them.
    pub function: ObjectId,
    pub dt: String,
    pub number: String,
    pub variant: String,
    pub quantity: i64,
    pub placed: i64,
    /// The placements of the part.
    pub placements: Vec<ObjectId>,
}

impl PartRow {
    pub fn unplaced(&self) -> i64 {
        (self.quantity - self.placed).max(0)
    }
}

/// The parts of every device and how many of each are placed (GED-073, GED-076): a
/// placement places one of its part; a whole terminal strip's placement places every part of
/// the strip; a panel's own parts are placed by the panel. Detailed placements place
/// nothing. A part only placements have is listed with them.
pub fn part_rows(doc: &Document, c: &Completion) -> Vec<PartRow> {
    let mut out = Vec::new();
    for d in function::devices(doc, c) {
        let functions: Vec<&Object> = d.functions.iter().filter_map(|f| doc.get(*f)).collect();
        let placements: Vec<&Object> = functions
            .iter()
            .copied()
            .filter(|o| is_placement(o) && !is_detailed(o))
            .collect();
        let strip_placed: Vec<ObjectId> = placements
            .iter()
            .filter(|o| {
                Function(o)
                    .definition_key()
                    .ends_with("part_placement_terminal_strip")
            })
            .map(|o| o.id)
            .collect();
        // Each placement's part reference, consumed by the first row of its part.
        let mut free: Vec<(ObjectId, (String, String))> = placements
            .iter()
            .flat_map(|p| {
                pr::references(doc, p.id)
                    .into_iter()
                    .map(|r| (p.id, part_key(r)))
            })
            .collect();
        let dt = functions
            .first()
            .map(|o| crate::device_tag::shown(doc, o, c))
            .unwrap_or_default();
        for h in holders(doc, &d.functions) {
            for r in pr::references(doc, h.id) {
                let key = part_key(r);
                let quantity = r.get(pr::COUNT_KEY).and_then(Value::as_int).unwrap_or(1);
                let mut row = PartRow {
                    function: h.id,
                    dt: dt.clone(),
                    number: key.0.clone(),
                    variant: key.1.clone(),
                    quantity,
                    placed: 0,
                    placements: Vec::new(),
                };
                if is_panel(h) || !strip_placed.is_empty() {
                    row.placed = quantity;
                    row.placements = if is_panel(h) {
                        vec![h.id]
                    } else {
                        strip_placed.clone()
                    };
                } else {
                    while row.placements.len() < quantity as usize {
                        let Some(k) = free.iter().position(|(_, p)| *p == key) else {
                            break;
                        };
                        row.placements.push(free.remove(k).0);
                    }
                    row.placed = row.placements.len() as i64;
                }
                out.push(row);
            }
        }
        // Parts only placements have (PDAT-025), and placements beyond the quantity.
        while let Some((first, key)) = free.first().cloned() {
            let ids: Vec<ObjectId> = free
                .iter()
                .filter(|(_, k)| *k == key)
                .map(|(id, _)| *id)
                .collect();
            free.retain(|(_, k)| *k != key);
            let n = ids.len() as i64;
            out.push(PartRow {
                function: first,
                dt: dt.clone(),
                number: key.0,
                variant: key.1,
                quantity: n,
                placed: n,
                placements: ids,
            });
        }
    }
    out.sort_by(|a, b| {
        crate::page::NaturalKey::new(&a.dt).cmp(&crate::page::NaturalKey::new(&b.dt))
    });
    out
}

/// Whether part reference `r` is placed in a layout (PDAT-026: then it cannot be deleted):
/// a placement's own reference, or a reference some placement places.
pub fn reference_placed(doc: &Document, c: &Completion, r: ObjectId) -> bool {
    let Some(o) = doc.get(r) else {
        return false;
    };
    let Some(parent) = o.parent.and_then(|p| doc.get(p)) else {
        return false;
    };
    if is_placement(parent) && !is_detailed(parent) {
        return true;
    }
    let key = part_key(o);
    part_rows(doc, c).iter().any(|row| {
        row.function == parent.id
            && (row.number.clone(), row.variant.clone()) == key
            && row.placed > 0
            && !row.placements.contains(&parent.id)
    })
}

/// The footprint of a whole terminal strip (GED-076): as wide as its terminals' parts
/// together, as high as the highest; none when a part lacks its dimensions.
pub fn strip_footprint(parts: &[&Object]) -> Option<Footprint> {
    let fps: Vec<Footprint> = parts
        .iter()
        .map(|p| Footprint::of_part(p))
        .collect::<Option<_>>()?;
    let first = fps.first()?;
    let last = fps.last()?;
    Some(Footprint {
        width: fps.iter().map(|f| f.width).sum(),
        height: fps.iter().map(|f| f.height).fold(0.0, f64::max),
        left: first.left,
        right: last.right,
        above: fps.iter().map(|f| f.above).fold(0.0, f64::max),
        below: fps.iter().map(|f| f.below).fold(0.0, f64::max),
    })
}

/// The changes placing a whole terminal strip of DT `tag` (GED-076) with its handle at
/// `at`: one strip placement of `fp`, carrying no part of its own (its terminals carry
/// them), which marks every part of the strip placed.
pub fn place_strip(
    doc: &Document,
    page: ObjectId,
    at: Point,
    fp: &Footprint,
    tag: &[(Block, String)],
    c: &Completion,
) -> Result<(ObjectId, Vec<Change>), String> {
    let body = fp.body_at(at);
    check(doc, page, fp.outer(body), None)?;
    let key = format!("{PLACEMENT_PREFIX}part_placement/part_placement_terminal_strip");
    placement_function(doc, page, &key, body, fp, tag, c)
}

fn placement_function(
    doc: &Document,
    page: ObjectId,
    definition: &str,
    body: Rect,
    fp: &Footprint,
    tag: &[(Block, String)],
    c: &Completion,
) -> Result<(ObjectId, Vec<Change>), String> {
    let (id, mut changes) = function::create(doc, page, definition, tag, c)?;
    let Some(Change::Insert(o)) = changes.first_mut() else {
        unreachable!("function::create inserts the function first");
    };
    // GED-080: a placement always has quantity 1; it is never the device's main function.
    o.props
        .insert_raw(function::MAIN_KEY, 0, Value::Bool(false));
    o.props.insert_raw(
        function::REPRESENTATION_KEY,
        0,
        Value::Int(Representation::PanelLayout.code()),
    );
    o.props.insert_raw(
        crate::graphics::GEOMETRY_KEY,
        0,
        Value::Shape(rectangle(body)),
    );
    for ((_, key), value) in PART_CLEARANCES
        .iter()
        .zip([fp.left, fp.right, fp.above, fp.below])
    {
        if value > 0.0 {
            o.props.insert_raw(key, 0, Value::Dec(value));
        }
    }
    Ok((id, changes))
}

/// The straight runs of rail shape `s` (GED-078): a line, polyline, polygon or rectangle;
/// none for other shapes, which are no rails.
pub fn rail_segments(s: &Shape) -> Option<Vec<(Point, Point)>> {
    match s {
        Shape::Line { a, b } => Some(vec![(*a, *b)]),
        Shape::Polyline {
            points,
            closed,
            bulges,
        } if bulges.iter().all(|b| *b == 0.0) => {
            let mut v: Vec<(Point, Point)> = points.windows(2).map(|w| (w[0], w[1])).collect();
            if *closed && points.len() > 2 {
                v.push((points[points.len() - 1], points[0]));
            }
            Some(v)
        }
        Shape::Rectangle { .. } => {
            let c = s.bounds().corners();
            Some((0..4).map(|i| (c[i], c[(i + 1) % 4])).collect())
        }
        _ => None,
    }
}

/// Where on rail shape `rail` part footprint `fp` goes when the user points at `at`
/// (GED-078): its handle on the nearest horizontal run of the rail, at the projection of
/// `at`, moved right past the placements already on that run until a free section holds
/// it. Refused for shapes that are no rails, rails without a horizontal run, and when no
/// free section is left before the run's end.
pub fn rail_position(
    doc: &Document,
    page: ObjectId,
    rail: &Shape,
    at: Point,
    fp: &Footprint,
) -> Result<Point, String> {
    const EPS: f64 = 1e-6;
    let segments = rail_segments(rail).ok_or("A rail is a line, polyline, polygon or rectangle")?;
    let (a, b) = segments
        .into_iter()
        .filter(|(a, b)| (a.y - b.y).abs() < EPS && (a.x - b.x).abs() > EPS)
        .map(|(a, b)| if a.x <= b.x { (a, b) } else { (b, a) })
        .min_by(|x, y| {
            let d = |(a, b): &(Point, Point)| {
                let px = at.x.clamp(a.x, b.x);
                Point::new(px, a.y).distance(at)
            };
            d(x).total_cmp(&d(y))
        })
        .ok_or("Parts are placed on horizontal rail runs only")?;
    let others: Vec<Rect> = doc
        .children(page)
        .filter(|o| is_placement(o))
        .filter_map(|o| Some(Footprint::of_placement(o)?.outer(rect_of(o)?)))
        .collect();
    let mut x = at.x.clamp(a.x + fp.left, b.x);
    loop {
        let handle = Point::new(x, a.y);
        let outer = fp.outer(fp.body_at(handle));
        if outer.max.x - fp.right > b.x + EPS {
            return Err("No free section of the rail holds the part".into());
        }
        match others
            .iter()
            .filter(|r| overlap(**r, outer))
            .map(|r| r.max.x)
            .fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.max(v))))
        {
            None => return Ok(handle),
            Some(end) => x = end + fp.left,
        }
    }
}

/// Inherits the structure identifiers of `panel` into `tag` where it names none (GED-081).
fn inherited(panel: &Object, tag: &[(Block, String)]) -> Vec<(Block, String)> {
    let mut out = tag.to_vec();
    for b in crate::identifier::DEVICE_BLOCKS
        .iter()
        .filter(|b| **b != Block::Device)
    {
        let v = panel.text(b.key());
        if v.is_empty() {
            continue;
        }
        match out.iter_mut().find(|(k, _)| k == b) {
            Some((_, cur)) if cur.is_empty() => *cur = v.to_string(),
            Some(_) => {}
            None => out.push((*b, v.to_string())),
        }
    }
    out
}

/// GED-081: whether placement `placement` contradicts the structure identifiers of mounting
/// panel `panel`: a structure block the panel names (`=A1+O1-MP1`) that the placement's
/// device has otherwise (`=A1+O2-K1`). Blocks the panel leaves empty compare as anything.
pub fn location_contradicts(panel: &Object, placement: &Object) -> bool {
    crate::identifier::DEVICE_BLOCKS
        .iter()
        .filter(|b| **b != Block::Device)
        .any(|b| {
            let p = panel.text(b.key());
            !p.is_empty() && p != placement.text(b.key())
        })
}

/// GED-081: every placement lying on a mounting panel whose structure identifiers its own
/// contradict, with that panel.
pub fn location_conflicts(doc: &Document) -> Vec<(ObjectId, ObjectId)> {
    doc.of_class(function::CLASS)
        .filter(|o| is_placement(o))
        .filter_map(|o| {
            let panel = doc.get(panel_of(doc, o)?)?;
            location_contradicts(panel, o).then_some((o.id, panel.id))
        })
        .collect()
}

/// GED-081: why placement `id` does not belong on its panel, for the message shown while
/// placing; none when it does.
pub fn location_problem(doc: &Document, id: ObjectId, c: &Completion) -> Option<String> {
    let o = doc.get(id)?;
    let panel = doc.get(panel_of(doc, o)?)?;
    location_contradicts(panel, o).then(|| {
        format!(
            "Device {} does not belong to mounting panel {}: their structure identifiers differ",
            function::Function(o).device_tag(&c.syntax),
            function::Function(panel).device_tag(&c.syntax),
        )
    })
}

/// GED-084 Update main elements: for each device of `placements`, its main function's
/// parts replaced by those of every counted placement of the device (one row per part, its
/// quantity the number of placements). Devices without a main function are left out.
/// Refused for a protected main function (through [`pr::set_rows`]).
pub fn update_main_elements(
    doc: &Document,
    c: &Completion,
    placements: &[ObjectId],
) -> Result<Vec<Change>, String> {
    let mut out = Vec::new();
    for d in function::devices(doc, c) {
        if !d.functions.iter().any(|f| placements.contains(f)) {
            continue;
        }
        let Some(main) = holders(doc, &d.functions)
            .into_iter()
            .find(|o| !is_panel(o))
        else {
            continue;
        };
        let mut rows: Vec<pr::Row> = Vec::new();
        for p in d.functions.iter().filter_map(|f| doc.get(*f)) {
            if !is_placement(p) || is_detailed(p) {
                continue;
            }
            for r in pr::references(doc, p.id) {
                let (number, variant) = part_key(r);
                match rows
                    .iter_mut()
                    .find(|x| x.number == number && x.variant == variant)
                {
                    Some(x) => x.count += 1,
                    None => rows.push(pr::Row::new(&number, &variant)),
                }
            }
        }
        out.extend(pr::set_rows(doc, main.id, &rows)?);
    }
    Ok(out)
}

/// GED-084: a part whose master dimensions differ from those of its placements.
#[derive(Debug, Clone, PartialEq)]
pub struct DimensionUpdate {
    pub number: String,
    pub variant: String,
    /// The placements of the part whose rectangle or clearances differ.
    pub placements: Vec<ObjectId>,
    /// The first of them as placed, unturned.
    pub old: Footprint,
    /// The master data's.
    pub new: Footprint,
}

fn quarter_turns(o: &Object) -> u8 {
    o.get(ROTATION_KEY)
        .and_then(Value::as_int)
        .map_or(0, |n| n.rem_euclid(4) as u8)
}

/// GED-084 Update part dimensions: every part whose dimensions in the master data
/// (`master`, by number and variant) differ from its placements'. Placements of manual
/// input and parts without master dimensions are left out.
pub fn dimension_updates<'a>(
    doc: &Document,
    master: impl Fn(&str, &str) -> Option<&'a Object>,
) -> Vec<DimensionUpdate> {
    let mut out: Vec<DimensionUpdate> = Vec::new();
    for o in doc.of_class(function::CLASS).filter(|o| is_placement(o)) {
        if o.get(MANUAL_KEY).and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let Some(placed) = Footprint::of_placement(o) else {
            continue;
        };
        let turns = quarter_turns(o);
        for r in pr::references(doc, o.id) {
            let (number, variant) = part_key(r);
            let Some(new) = master(&number, &variant).and_then(Footprint::of_part) else {
                continue;
            };
            if same(&placed, &new.rotated(turns)) {
                continue;
            }
            match out
                .iter_mut()
                .find(|u| u.number == number && u.variant == variant)
            {
                Some(u) => u.placements.push(o.id),
                None => out.push(DimensionUpdate {
                    number,
                    variant,
                    placements: vec![o.id],
                    old: placed.rotated((4 - turns) % 4),
                    new,
                }),
            }
        }
    }
    out
}

fn same(a: &Footprint, b: &Footprint) -> bool {
    const EPS: f64 = 1e-6;
    [
        (a.width, b.width),
        (a.height, b.height),
        (a.left, b.left),
        (a.right, b.right),
        (a.above, b.above),
        (a.below, b.below),
    ]
    .iter()
    .all(|(x, y)| (x - y).abs() < EPS)
}

/// The changes writing accepted update `u` into its placements (GED-084): each rectangle
/// resized about its handle, the middle of its left edge, turned as the placement is, and
/// the clearances replaced.
pub fn apply_dimensions(doc: &Document, u: &DimensionUpdate) -> Vec<Change> {
    let mut out = Vec::new();
    for o in u.placements.iter().filter_map(|id| doc.get(*id)) {
        let Some(r) = rect_of(o) else { continue };
        let fp = u.new.rotated(quarter_turns(o));
        let body = fp.body_at(Point::new(r.min.x, (r.min.y + r.max.y) / 2.0));
        out.push(Change::set(
            o.id,
            crate::graphics::GEOMETRY_KEY,
            Value::Shape(rectangle(body)),
        ));
        for ((_, key), value) in PART_CLEARANCES
            .iter()
            .zip([fp.left, fp.right, fp.above, fp.below])
        {
            out.push(Change::set(o.id, key, Value::Dec(value)));
        }
    }
    out
}

/// GED-084 Go to (graphic), back to the schematic: the main function of placement `id`'s
/// device; none for a device of placements only.
pub fn main_function_of(doc: &Document, c: &Completion, id: ObjectId) -> Option<ObjectId> {
    function::devices(doc, c)
        .into_iter()
        .find(|d| d.functions.contains(&id))
        .and_then(|d| {
            holders(doc, &d.functions)
                .into_iter()
                .find(|o| !is_panel(o))
                .map(|o| o.id)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::{PropertyRegistry, class};

    struct Fixture {
        s: Session,
        page: ObjectId,
        c: Completion,
    }

    fn fixture() -> Fixture {
        let root = Object::new(class::PROJECT);
        let mut page = Object::new(class::PAGE);
        page.parent = Some(root.id);
        page.props
            .insert_raw("page_type", 0, Value::Text("panel_layout".into()));
        let id = page.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root), Change::Insert(page)])
            .unwrap();
        Fixture {
            s,
            page: id,
            c: Completion::default(),
        }
    }

    /// A part `number` of `w` × `h` mm with clearances left, right (`side`) and above,
    /// below (`top`).
    fn part(number: &str, w: f64, h: f64, side: f64, top: f64) -> Object {
        let mut o = Object::new(crate::parts::CLASS);
        let mut set = |k: &str, v: Value| {
            o.props.insert_raw(k, 0, v);
        };
        set(crate::parts::NUMBER_KEY, Value::Text(number.into()));
        set(crate::part_data::WIDTH_KEY, Value::Dec(w));
        set(crate::part_data::HEIGHT_KEY, Value::Dec(h));
        for (k, v) in [
            (PART_CLEARANCES[0].0, side),
            (PART_CLEARANCES[1].0, side),
            (PART_CLEARANCES[2].0, top),
            (PART_CLEARANCES[3].0, top),
        ] {
            set(k, Value::Dec(v));
        }
        o
    }

    fn tag(dt: &str) -> Vec<(Block, String)> {
        vec![(Block::Device, dt.into())]
    }

    impl Fixture {
        fn doc(&self) -> &Document {
            &self.s.doc
        }

        fn commit(&mut self, changes: Vec<Change>) {
            self.s.commit("t", changes).unwrap();
        }

        fn panel(&mut self, dt: &str, a: (f64, f64), b: (f64, f64)) -> ObjectId {
            let r = Rect::from_corners(Point::new(a.0, a.1), Point::new(b.0, b.1));
            let (id, ch) = new_panel(self.doc(), self.page, r, &tag(dt), &self.c).unwrap();
            self.commit(ch);
            id
        }

        fn place(&mut self, p: &Object, dt: &str, at: (f64, f64)) -> Result<ObjectId, String> {
            let item = Item::new(p, tag(dt));
            let (id, ch) = place(
                self.doc(),
                self.page,
                Point::new(at.0, at.1),
                &item,
                0,
                &self.c,
            )?;
            self.commit(ch);
            Ok(id)
        }
    }

    #[test]
    fn a_part_is_placed_on_a_panel_only() {
        // GED-072 acceptance: placing a part outside a panel is rejected with a message;
        // inside, it becomes a panel layout placement of the part's size carrying the part.
        let mut f = fixture();
        f.panel("MP1", (0.0, 0.0), (400.0, 300.0));
        let k = part("ACME.K", 45.0, 80.0, 5.0, 10.0);
        let e = f.place(&k, "K1", (500.0, 100.0)).unwrap_err();
        assert!(e.contains("outside every panel"), "{e}");
        // The clearances count: a body touching the panel edge leaves its clearance out.
        assert!(f.place(&k, "K1", (0.0, 100.0)).is_err());
        let id = f.place(&k, "K1", (10.0, 100.0)).unwrap();
        let o = f.doc().get(id).unwrap();
        assert!(is_placement(o) && !Function(o).is_main());
        assert_eq!(Function(o).representation(), Representation::PanelLayout);
        let body = rect_of(o).unwrap();
        assert!((body.width() - 45.0).abs() < 1e-9 && (body.height() - 80.0).abs() < 1e-9);
        assert_eq!(
            (body.min.x, body.min.y),
            (10.0, 60.0),
            "handle: middle left"
        );
        let refs = pr::rows(f.doc(), id);
        assert_eq!(refs.len(), 1);
        assert_eq!((refs[0].number.as_str(), refs[0].count), ("ACME.K", 1));
        // A placement alone makes a device without a main-function problem (PDAT-025).
        let d = function::devices(f.doc(), &f.c);
        let k1 = d.iter().find(|d| d.functions.contains(&id)).unwrap();
        assert!(k1.problems.is_empty());
        // Elsewhere than on a panel layout page, never.
        let mut other = Object::new(crate::props::class::PAGE);
        other.parent = f.doc().get(f.page).unwrap().parent;
        let other_id = other.id;
        f.commit(vec![Change::Insert(other)]);
        let outer = Rect::from_corners(Point::new(10.0, 10.0), Point::new(20.0, 20.0));
        assert!(check(f.doc(), other_id, outer, None).is_err());
        // A part without dimensions is refused.
        let mut bare = part("BARE", 1.0, 1.0, 0.0, 0.0);
        bare.props
            .insert_raw(crate::part_data::WIDTH_KEY, 0, Value::Dec(0.0));
        assert!(
            f.place(&bare, "K2", (100.0, 100.0))
                .unwrap_err()
                .contains("width")
        );
    }

    #[test]
    fn a_free_panel_is_a_device_of_its_tag() {
        // GED-075 acceptance: a free panel "MP1" is a device the navigator lists, as main
        // function; a catalogue panel takes its part's size and carries the part.
        let mut f = fixture();
        let mp1 = f.panel("MP1", (0.0, 0.0), (400.0, 300.0));
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let fmt =
            crate::value::DisplayFormat::from_settings(&settings, crate::value::Lang::new("en"));
        let ctx = crate::derived::Context::new(f.doc(), &settings, fmt);
        let tree = crate::device_tree::tree(&ctx, None);
        let listed = tree
            .iter()
            .flat_map(|s| &s.devices)
            .find(|d| d.functions.iter().any(|r| r.id == mp1))
            .expect("the panel is listed")
            .clone();
        drop(tree);
        drop(ctx);
        assert_eq!(listed.name, "-MP1");
        assert!(listed.functions[0].main && !listed.problem);
        assert_eq!(listed.functions[0].label, "Mounting panel");
        let plate = part("ACME.MP", 600.0, 800.0, 0.0, 0.0);
        let (id, ch) = new_panel_of_part(
            f.doc(),
            f.page,
            Point::new(1000.0, 0.0),
            &plate,
            &tag("MP2"),
            &f.c,
        )
        .unwrap();
        f.commit(ch);
        let r = rect_of(f.doc().get(id).unwrap()).unwrap();
        assert!((r.width() - 600.0).abs() < 1e-9 && (r.height() - 800.0).abs() < 1e-9);
        assert_eq!(pr::rows(f.doc(), id)[0].number, "ACME.MP");
    }

    #[test]
    fn multiple_placement_abuts_with_clearances() {
        // GED-074 acceptance: three parts multi-placed horizontally abut at their
        // clearances, until one does not fit; vertically they go top to bottom.
        let mut f = fixture();
        f.panel("MP1", (0.0, 0.0), (200.0, 300.0));
        let a = part("A", 20.0, 40.0, 2.0, 5.0);
        let b = part("B", 30.0, 40.0, 3.0, 5.0);
        let items: Vec<Item<'_>> = [(&a, "K1"), (&b, "K2"), (&a, "K3")]
            .into_iter()
            .map(|(p, dt)| Item::new(p, tag(dt)))
            .collect();
        let (ids, ch, stop) = place_multiple(
            f.doc(),
            f.page,
            Point::new(10.0, 250.0),
            &items,
            &Placing::default(),
            &f.c,
        );
        assert_eq!((ids.len(), stop), (3, None));
        f.commit(ch);
        let bodies: Vec<Rect> = ids
            .iter()
            .map(|id| rect_of(f.doc().get(*id).unwrap()).unwrap())
            .collect();
        // A at 10..30, its right clearance 2, B's left 3: B at 35..65; then 3 + 2: A at 70.
        assert_eq!(bodies[0].min.x, 10.0);
        assert_eq!(bodies[1].min.x, 35.0);
        assert_eq!(bodies[2].min.x, 70.0);
        assert!(bodies.iter().all(|r| r.center().y == 250.0));
        // Placing over them is refused; a fourth row past the panel's edge stops.
        assert!(
            f.place(&a, "K9", (40.0, 250.0))
                .unwrap_err()
                .contains("overlaps")
        );
        let many: Vec<Item<'_>> = (0..10)
            .map(|n| Item::new(&b, tag(&format!("Q{n}"))))
            .collect();
        let (ids, _, stop) = place_multiple(
            f.doc(),
            f.page,
            Point::new(10.0, 150.0),
            &many,
            &Placing::default(),
            &f.c,
        );
        assert_eq!(ids.len(), 5, "36 mm each from 7 mm: the sixth passes 200");
        assert!(stop.unwrap().contains("outside every panel"));
        // Vertical: top to bottom, abutting above and below.
        let (ids, ch, stop) = place_multiple(
            f.doc(),
            f.page,
            Point::new(150.0, 100.0),
            &items[..2],
            &Placing {
                direction: Direction::Vertical,
                ..Placing::default()
            },
            &f.c,
        );
        assert!(stop.is_none());
        f.commit(ch);
        let r: Vec<Rect> = ids
            .iter()
            .map(|id| rect_of(f.doc().get(*id).unwrap()).unwrap())
            .collect();
        assert_eq!(r[0].min.y - 5.0, r[1].max.y + 5.0);
        assert_eq!(r[0].min.x, r[1].min.x);
    }

    #[test]
    fn a_locked_area_refuses_placements() {
        // GED-079 acceptance: a placement into a locked area is refused; beside it, fine.
        let mut f = fixture();
        f.panel("MP1", (0.0, 0.0), (400.0, 300.0));
        let r = Rect::from_corners(Point::new(100.0, 0.0), Point::new(200.0, 300.0));
        let (_, ch) = new_locked_area(f.doc(), f.page, r).unwrap();
        f.commit(vec![ch]);
        let k = part("K", 40.0, 40.0, 0.0, 0.0);
        let e = f.place(&k, "K1", (120.0, 100.0)).unwrap_err();
        assert!(e.contains("locked area"), "{e}");
        // Abutting it is not inside it.
        f.place(&k, "K1", (60.0, 100.0)).unwrap();
    }

    #[test]
    fn placements_merge_with_the_main_function_in_the_bill_of_materials() {
        // PDAT-025: the resolution table.
        use crate::bom::{Include, entries};
        let mut f = fixture();
        f.panel("MP1", (0.0, 0.0), (1000.0, 300.0));
        let main = |f: &mut Fixture, dt: &str, parts: &[&str]| {
            let key = crate::function_definitions::library()
                .definitions
                .iter()
                .find(|d| d.report == crate::function_definitions::ReportRole::Device)
                .unwrap()
                .key
                .clone();
            let root = f.doc().get(f.page).unwrap().parent.unwrap();
            let (id, ch) = function::create(f.doc(), root, &key, &tag(dt), &f.c).unwrap();
            f.commit(ch);
            let rows: Vec<pr::Row> = parts.iter().map(|n| pr::Row::new(n, "")).collect();
            let ch = pr::set_rows(f.doc(), id, &rows).unwrap();
            f.commit(ch);
        };
        let listed = |f: &Fixture, dt: &str| -> Vec<String> {
            entries(f.doc(), &f.c, &Include::default())
                .into_iter()
                .filter(|e| e.dt.ends_with(dt) && !e.number.is_empty())
                .map(|e| e.number)
                .collect()
        };
        let (pa, pb, pc) = (
            part("A", 10.0, 10.0, 0.0, 0.0),
            part("B", 10.0, 10.0, 0.0, 0.0),
            part("C", 10.0, 10.0, 0.0, 0.0),
        );
        // Main A,B with placements A and B: A,B, no error.
        main(&mut f, "K1", &["A", "B"]);
        f.place(&pa, "K1", (10.0, 50.0)).unwrap();
        f.place(&pb, "K1", (30.0, 50.0)).unwrap();
        assert_eq!(listed(&f, "K1"), ["A", "B"]);
        // No main function, placement C: C, no error.
        f.place(&pc, "K2", (50.0, 50.0)).unwrap();
        assert_eq!(listed(&f, "K2"), ["C"]);
        // Main A,B with placement C: error, A,B,C.
        main(&mut f, "K3", &["A", "B"]);
        let k3c = f.place(&pc, "K3", (70.0, 50.0)).unwrap();
        let mut k3 = listed(&f, "K3");
        k3.sort();
        assert_eq!(k3, ["A", "B", "C"]);
        // Main function without parts, placement C: error, C.
        main(&mut f, "K4", &[]);
        let k4c = f.place(&pc, "K4", (90.0, 50.0)).unwrap();
        assert_eq!(listed(&f, "K4"), ["C"]);
        let mut conflicts = part_conflicts(f.doc(), &f.c);
        conflicts.sort();
        let mut expected = vec![(k3c, "C".to_string()), (k4c, "C".to_string())];
        expected.sort();
        assert_eq!(conflicts, expected);
        // A detailed placement is never counted.
        let k5 = f.place(&pc, "K5", (110.0, 50.0)).unwrap();
        f.commit(vec![Change::set(
            k5,
            function::REPRESENTATION_KEY,
            Value::Int(Representation::DetailedPanelLayout.code()),
        )]);
        assert!(listed(&f, "K5").is_empty());
    }

    fn classified(mut p: Object, group: &str, subgroup: &str) -> Object {
        p.props
            .insert_raw(crate::parts::GROUP_KEY, 0, Value::Text(group.into()));
        p.props
            .insert_raw(crate::parts::SUBGROUP_KEY, 0, Value::Text(subgroup.into()));
        p
    }

    #[test]
    fn the_placement_definition_follows_the_classification() {
        // GED-077 acceptance: a contactor becomes a "normal item" (general device); terminals,
        // strips, plugs and PLC cards their own; every key is a library definition.
        let lib = crate::function_definitions::library();
        let p = |g: &str, sg: &str| {
            placement_definition(&classified(part("P", 1.0, 1.0, 0.0, 0.0), g, sg))
        };
        assert_eq!(p("switchgear", "contactors"), PLACEMENT);
        for (g, sg, end) in [
            ("terminals", "mounting_rail", "terminal_strip"),
            ("terminals", "terminal", "terminal"),
            ("plugs", "general", "plug_male_female_pin"),
            ("plc", "general", "plc_card"),
        ] {
            let key = p(g, sg);
            assert!(key.ends_with(end), "{key}");
            assert!(lib.get(&key).is_some(), "{key} is a definition");
        }
        assert!(lib.get(MOUNTING_PANEL).is_some() && lib.get(PLACEMENT).is_some());
    }

    #[test]
    fn rows_count_placed_and_unplaced_parts() {
        // GED-073 acceptance: placing a part raises its placed quantity and lowers the
        // unplaced one; a placement moved off its panel has none.
        let mut f = fixture();
        let mp = f.panel("MP1", (0.0, 0.0), (400.0, 300.0));
        let key = crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| d.report == crate::function_definitions::ReportRole::Device)
            .unwrap()
            .key
            .clone();
        let root = f.doc().get(f.page).unwrap().parent.unwrap();
        let (k1, ch) = function::create(f.doc(), root, &key, &tag("K1"), &f.c).unwrap();
        f.commit(ch);
        let mut row = pr::Row::new("A", "");
        row.count = 2;
        let ch = pr::set_rows(f.doc(), k1, &[row]).unwrap();
        f.commit(ch);
        let row = |f: &Fixture| {
            part_rows(f.doc(), &f.c)
                .into_iter()
                .find(|r| r.number == "A")
                .unwrap()
        };
        assert_eq!((row(&f).quantity, row(&f).unplaced()), (2, 2));
        let a = part("A", 20.0, 20.0, 0.0, 0.0);
        let id = f.place(&a, "K1", (10.0, 100.0)).unwrap();
        let r = row(&f);
        assert_eq!(
            (r.placed, r.unplaced(), r.placements.clone()),
            (1, 1, vec![id])
        );
        assert_eq!(panel_of(f.doc(), f.doc().get(id).unwrap()), Some(mp));
        // Moved off the panel: incorrectly placed.
        f.commit(vec![crate::graphics::set_shape(
            id,
            rectangle(Rect::from_corners(
                Point::new(500.0, 0.0),
                Point::new(520.0, 20.0),
            )),
        )]);
        assert_eq!(panel_of(f.doc(), f.doc().get(id).unwrap()), None);
    }

    #[test]
    fn a_whole_strip_is_as_wide_as_its_terminals() {
        // GED-076 acceptance: a terminal strip placed as a whole is as wide as its
        // terminals' parts together, as high as the highest.
        let mut f = fixture();
        f.panel("MP1", (0.0, 0.0), (400.0, 300.0));
        let (t1, t2) = (
            part("T", 5.2, 42.5, 0.0, 0.0),
            part("T2", 6.2, 47.0, 0.0, 0.0),
        );
        let fp = strip_footprint(&[&t1, &t1, &t2]).unwrap();
        assert!((fp.width - 16.6).abs() < 1e-9 && fp.height == 47.0);
        let (id, ch) = place_strip(
            f.doc(),
            f.page,
            Point::new(10.0, 100.0),
            &fp,
            &tag("X1"),
            &f.c,
        )
        .unwrap();
        f.commit(ch);
        let o = f.doc().get(id).unwrap();
        assert!(is_placement(o) && pr::references(f.doc(), id).is_empty());
        assert!((rect_of(o).unwrap().width() - 16.6).abs() < 1e-9);
        assert!(strip_footprint(&[&t1, &part("BARE", 0.0, 1.0, 0.0, 0.0)]).is_none());
    }

    #[test]
    fn parts_on_a_rail_take_distinct_sections() {
        // GED-078 acceptance: two parts pointed at the same spot of a line rail occupy
        // distinct sections, left to right; past the rail's end, refused; a circle is no rail.
        let mut f = fixture();
        f.panel("MP1", (0.0, 0.0), (400.0, 300.0));
        let rail = Shape::Line {
            a: Point::new(20.0, 150.0),
            b: Point::new(120.0, 150.0),
        };
        let a = part("A", 40.0, 60.0, 1.0, 0.0);
        let fp = Footprint::of_part(&a).unwrap();
        let at = rail_position(f.doc(), f.page, &rail, Point::new(30.0, 160.0), &fp).unwrap();
        assert_eq!(at, Point::new(30.0, 150.0));
        f.place(&a, "K1", (at.x, at.y)).unwrap();
        let at2 = rail_position(f.doc(), f.page, &rail, Point::new(30.0, 160.0), &fp).unwrap();
        assert_eq!(
            at2,
            Point::new(72.0, 150.0),
            "after the first, clearances abutting"
        );
        f.place(&a, "K2", (at2.x, at2.y)).unwrap();
        assert!(rail_position(f.doc(), f.page, &rail, Point::new(30.0, 160.0), &fp).is_err());
        let circle = Shape::Circle {
            center: Point::new(0.0, 0.0),
            radius: 5.0,
        };
        assert!(rail_position(f.doc(), f.page, &circle, Point::new(0.0, 0.0), &fp).is_err());
    }

    fn located(fun: &str, loc: &str, dt: &str) -> Vec<(Block, String)> {
        vec![
            (Block::FunctionDesignation, fun.into()),
            (Block::LocationDesignation, loc.into()),
            (Block::Device, dt.into()),
        ]
    }

    #[test]
    fn a_device_of_another_location_is_reported_on_its_panel() {
        // GED-081 acceptance: =A1+O2-K1 on panel =A1+O1-MP1 is an error, =A1+O1-K2 is not;
        // a new device takes the panel's structure where its DT names none.
        let mut f = fixture();
        let r = Rect::from_corners(Point::new(0.0, 0.0), Point::new(400.0, 300.0));
        let (panel, ch) = new_panel(f.doc(), f.page, r, &located("A1", "O1", "MP1"), &f.c).unwrap();
        f.commit(ch);
        let a = part("A", 20.0, 40.0, 0.0, 0.0);
        let put = |f: &mut Fixture, item: Item<'_>, x: f64| {
            let (id, ch) = place(f.doc(), f.page, Point::new(x, 100.0), &item, 0, &f.c).unwrap();
            f.commit(ch);
            id
        };
        let k1 = put(&mut f, Item::new(&a, located("A1", "O2", "K1")), 10.0);
        let k2 = put(&mut f, Item::new(&a, located("A1", "O1", "K2")), 50.0);
        let k3 = put(
            &mut f,
            Item {
                inherit: true,
                ..Item::new(&a, tag("K3"))
            },
            90.0,
        );
        assert_eq!(location_conflicts(f.doc()), [(k1, panel)]);
        let e = location_problem(f.doc(), k1, &f.c).unwrap();
        assert!(e.contains("=A1+O2-K1") && e.contains("=A1+O1-MP1"), "{e}");
        assert!(location_problem(f.doc(), k2, &f.c).is_none());
        let o3 = f.doc().get(k3).unwrap();
        assert_eq!(o3.text(Block::LocationDesignation.key()), "O1");
        assert_eq!(o3.text(Block::FunctionDesignation.key()), "A1");
        // The check run reports it as 010002.
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let ctx = crate::check::CheckContext {
            doc: f.doc(),
            completion: &f.c,
            settings: &settings,
            pages: None,
            objects: None,
        };
        let found = crate::check::rule(crate::check::numbers::PLACEMENT_WRONG_PANEL)
            .unwrap()
            .check(&ctx);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].object, Some(k1));
    }

    #[test]
    fn rotation_and_handle_place_the_turned_part_at_the_click() {
        // GED-086: a quarter turn swaps width and height and turns the clearances; the
        // handle at the top left puts that corner at the click.
        let mut f = fixture();
        f.panel("MP1", (0.0, 0.0), (400.0, 300.0));
        let mut a = part("A", 20.0, 40.0, 0.0, 0.0);
        for (k, v) in [
            (PART_CLEARANCES[0].0, 1.0),
            (PART_CLEARANCES[1].0, 2.0),
            (PART_CLEARANCES[2].0, 3.0),
            (PART_CLEARANCES[3].0, 4.0),
        ] {
            a.props.insert_raw(k, 0, Value::Dec(v));
        }
        let fp = Footprint::of_part(&a).unwrap().rotated(1);
        assert_eq!(
            (fp.width, fp.height, fp.left, fp.above, fp.right, fp.below),
            (40.0, 20.0, 3.0, 2.0, 4.0, 1.0)
        );
        assert_eq!(
            Footprint::of_part(&a).unwrap().rotated(4),
            Footprint::of_part(&a).unwrap()
        );
        let how = Placing {
            quarter_turns: 1,
            handle: Handle::TopLeft,
            ..Placing::default()
        };
        let items = [Item::new(&a, tag("K1")), Item::new(&a, tag("K2"))];
        let (ids, ch, stop) =
            place_multiple(f.doc(), f.page, Point::new(10.0, 250.0), &items, &how, &f.c);
        assert_eq!((ids.len(), stop), (2, None));
        f.commit(ch);
        let r0 = rect_of(f.doc().get(ids[0]).unwrap()).unwrap();
        assert_eq!(
            (r0.min, r0.max),
            (Point::new(10.0, 230.0), Point::new(50.0, 250.0))
        );
        // The second abuts: 4 right of the first, 3 left of itself.
        let r1 = rect_of(f.doc().get(ids[1]).unwrap()).unwrap();
        assert_eq!(r1.min.x, 57.0);
        assert_eq!(
            f.doc()
                .get(ids[0])
                .unwrap()
                .get(ROTATION_KEY)
                .and_then(Value::as_int),
            Some(1)
        );
    }

    #[test]
    fn changed_master_dimensions_update_the_placements() {
        // GED-084 acceptance: a part width changed in master data changes the placement
        // after the update; a turned placement turns the new size; manual input stays.
        let mut f = fixture();
        f.panel("MP1", (0.0, 0.0), (400.0, 300.0));
        let a = part("A", 20.0, 40.0, 0.0, 0.0);
        let k1 = f.place(&a, "K1", (10.0, 100.0)).unwrap();
        let (k2, ch) = place(
            f.doc(),
            f.page,
            Point::new(100.0, 100.0),
            &Item::new(&a, tag("K2")),
            1,
            &f.c,
        )
        .unwrap();
        f.commit(ch);
        let manual = Item {
            manual: Some(Footprint {
                width: 15.0,
                height: 15.0,
                ..Footprint::default()
            }),
            ..Item::new(&a, tag("K3"))
        };
        let (k3, ch) = place(f.doc(), f.page, Point::new(200.0, 100.0), &manual, 0, &f.c).unwrap();
        f.commit(ch);
        assert!(dimension_updates(f.doc(), |_, _| Some(&a)).is_empty());
        let wider = part("A", 30.0, 40.0, 0.0, 0.0);
        let updates = dimension_updates(f.doc(), |n, _| (n == "A").then_some(&wider));
        assert_eq!(updates.len(), 1);
        let u = &updates[0];
        assert!((u.old.width - 20.0).abs() < 1e-9 && u.new.width == 30.0);
        let mut ids = u.placements.clone();
        ids.sort();
        let mut expected = vec![k1, k2];
        expected.sort();
        assert_eq!(ids, expected, "not the manual one");
        let ch = apply_dimensions(f.doc(), u);
        f.commit(ch);
        let r1 = rect_of(f.doc().get(k1).unwrap()).unwrap();
        assert_eq!((r1.min.x, r1.width(), r1.height()), (10.0, 30.0, 40.0));
        let r2 = rect_of(f.doc().get(k2).unwrap()).unwrap();
        assert!(
            (r2.width() - 40.0).abs() < 1e-9 && (r2.height() - 30.0).abs() < 1e-9,
            "turned"
        );
        let r3 = rect_of(f.doc().get(k3).unwrap()).unwrap();
        assert_eq!(r3.width(), 15.0);
        assert!(dimension_updates(f.doc(), |_, _| Some(&wider)).is_empty());
    }

    #[test]
    fn update_main_elements_copies_the_placed_parts() {
        // GED-084: the main function's parts are replaced by its device's placed parts.
        let mut f = fixture();
        f.panel("MP1", (0.0, 0.0), (400.0, 300.0));
        let key = crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| d.report == crate::function_definitions::ReportRole::Device)
            .unwrap()
            .key
            .clone();
        let root = f.doc().get(f.page).unwrap().parent.unwrap();
        let (main, ch) = function::create(f.doc(), root, &key, &tag("K1"), &f.c).unwrap();
        f.commit(ch);
        let ch = pr::set_rows(f.doc(), main, &[pr::Row::new("OLD", "")]).unwrap();
        f.commit(ch);
        let (a, b) = (
            part("A", 10.0, 10.0, 0.0, 0.0),
            part("B", 10.0, 10.0, 0.0, 0.0),
        );
        let p1 = f.place(&a, "K1", (10.0, 50.0)).unwrap();
        f.place(&a, "K1", (30.0, 50.0)).unwrap();
        f.place(&b, "K1", (50.0, 50.0)).unwrap();
        assert_eq!(main_function_of(f.doc(), &f.c, p1), Some(main));
        let ch = update_main_elements(f.doc(), &f.c, &[p1]).unwrap();
        f.commit(ch);
        let rows: Vec<(String, i64)> = pr::rows(f.doc(), main)
            .into_iter()
            .map(|r| (r.number, r.count))
            .collect();
        assert_eq!(rows, [("A".to_string(), 2), ("B".to_string(), 1)]);
        assert!(part_conflicts(f.doc(), &f.c).is_empty());
    }
}
