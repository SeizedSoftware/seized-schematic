//! The 2D panel layout (T7.1, ADR-0106; spec GED-072, GED-074, GED-075, GED-079, PDAT-025).
//!
//! On a panel layout page, mounting panels and part placements are functions with a
//! rectangle for geometry, as device boxes are: a panel of the "Mounting panel" definition,
//! a placement of a "Part placement" definition with the panel layout (or detailed panel
//! layout) representation type, turned by any angle and drawn by its part's macro when it has
//! one (ADR-0256). Locked areas are rectangles of a class of their own. The
//! placement rule here decides where a part may go: inside one panel, outside every locked
//! area, clear of every other placement, each with its mounting clearances.

use std::collections::HashMap;

use seized_geom::{Point, Rect, Shape, Transform};

use crate::command::Change;
use crate::device_tag::Completion;
use crate::format::Choice;
use crate::function::{self, Function, Representation};
use crate::identifier::Block;
use crate::macro_graphic;
use crate::object::{Document, Object, ObjectId};
use crate::page::PageType;
use crate::part_reference as pr;
use crate::symbol::Variant;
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

/// GED-086: a placement whose extension is not its part's dimensions: entered by hand, or
/// the size of its macro. Updating part dimensions from master data leaves it alone.
pub const MANUAL_KEY: &str = "placement.manual";
/// The graphic a placement is drawn with instead of its rectangle (GED-072, ADR-0256): its
/// part's macro as a symbol variant about the macro's handle, in JSON.
pub const GRAPHIC_KEY: &str = "placement.graphic";
/// The element a placement was placed along (GED-078).
pub const RAIL_KEY: &str = "placement.rail";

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

/// The part placement definitions a placement can have (GED-080), as keys.
pub fn placement_definitions() -> impl Iterator<Item = &'static str> {
    crate::function_definitions::library()
        .definitions
        .iter()
        .map(|d| d.key.as_str())
        .filter(|k| k.starts_with(PLACEMENT_PREFIX))
}

/// Whether the placement definition `key` is a terminal's: only those have a designation
/// (GED-080).
pub fn is_terminal_placement(key: &str) -> bool {
    key.strip_prefix(PLACEMENT_PREFIX) == Some("part_placement/part_placement_terminal")
}

/// Whether `o` is a detailed placement: shown again, never counted (GED-074).
pub fn is_detailed(o: &Object) -> bool {
    is_placement(o) && Function(o).representation() == Representation::DetailedPanelLayout
}

/// Whether `o` is a locked area.
pub fn is_locked_area(o: &Object) -> bool {
    o.class == LOCKED_AREA_CLASS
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
        Some(Footprint {
            width,
            height,
            ..Footprint::clearances_of(part)
        })
    }

    /// The mounting clearances of `part`, about nothing.
    fn clearances_of(part: &Object) -> Footprint {
        let c = |k: &str| number(part, k).unwrap_or(0.0).max(0.0);
        Footprint {
            left: c(PART_CLEARANCES[0].0),
            right: c(PART_CLEARANCES[1].0),
            above: c(PART_CLEARANCES[2].0),
            below: c(PART_CLEARANCES[3].0),
            ..Footprint::default()
        }
    }
}

/// A footprint lying on a page (GED-086): turned by any angle about its lower left corner,
/// its clearances turned with it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Body {
    pub corner: Point,
    /// Degrees counter-clockwise.
    pub angle: f64,
    pub footprint: Footprint,
}

impl Body {
    /// `footprint` turned by `angle`, its own point `on` (from its lower left corner,
    /// unturned) at `at`.
    pub fn new(footprint: Footprint, on: Point, angle: f64, at: Point) -> Body {
        let turned = Transform::rotate(angle, Point::ORIGIN).apply(on);
        Body {
            corner: at - turned,
            angle,
            footprint,
        }
    }

    /// The rectangle of placement, mounting panel or locked area `o` with its clearances.
    pub fn of(o: &Object) -> Option<Body> {
        let Shape::Rectangle {
            corner,
            width,
            height,
            angle,
        } = crate::graphics::shape_of(o)?
        else {
            return None;
        };
        let c = |k: &str| number(o, k).unwrap_or(0.0);
        Some(Body {
            corner: *corner,
            angle: *angle,
            footprint: Footprint {
                width: *width,
                height: *height,
                left: c(CLEARANCE_LEFT_KEY),
                right: c(CLEARANCE_RIGHT_KEY),
                above: c(CLEARANCE_ABOVE_KEY),
                below: c(CLEARANCE_BELOW_KEY),
            },
        })
    }

    /// From the part's own coordinates, about its unturned lower left corner, to the page's.
    pub fn transform(&self) -> Transform {
        Transform::rotate(self.angle, Point::ORIGIN).then(Transform::translate(self.corner))
    }

    fn corners(&self, min: Point, max: Point) -> [Point; 4] {
        let t = self.transform();
        Rect::from_corners(min, max).corners().map(|p| t.apply(p))
    }

    /// The body's corners.
    pub fn outline(&self) -> [Point; 4] {
        let f = &self.footprint;
        self.corners(Point::ORIGIN, Point::new(f.width, f.height))
    }

    /// The corners of the space the part takes: the body grown by the clearances.
    pub fn outer(&self) -> [Point; 4] {
        let f = &self.footprint;
        self.corners(
            Point::new(-f.left, -f.below),
            Point::new(f.width + f.right, f.height + f.above),
        )
    }

    pub fn bounds(&self) -> Rect {
        Rect::around(self.outline()).expect("a body has corners")
    }

    fn outer_bounds(&self) -> Rect {
        Rect::around(self.outer()).expect("a body has corners")
    }

    /// Where the part's handle `h` lies on the page.
    pub fn handle(&self, h: Handle) -> Point {
        self.transform().apply(h.on(&self.footprint))
    }

    fn moved(self, by: Point) -> Body {
        Body {
            corner: self.corner + by,
            ..self
        }
    }

    pub fn shape(&self) -> Shape {
        Shape::Rectangle {
            corner: self.corner,
            width: self.footprint.width,
            height: self.footprint.height,
            angle: self.angle,
        }
    }
}

crate::format::choice_enum!(
    /// Where on a part its handle lies (GED-086): the point that goes where the user
    /// clicks, one of nine on the part's rectangle, turned with the part.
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
    /// The handle's place on a part of footprint `fp`, from its lower left corner.
    pub fn on(self, fp: &Footprint) -> Point {
        let code = self.code();
        let h = [0.0, 0.5, 1.0][(code % 3) as usize];
        // Codes run from the top row down; y grows upwards.
        let v = [1.0, 0.5, 0.0][(code / 3) as usize];
        Point::new(h * fp.width, v * fp.height)
    }
}

/// The arrangement subjects of part placements and of mounting panels (GED-080, ADR-0256):
/// they have no symbol, so their named arrangements are bound to these.
pub const PLACEMENT_ARRANGEMENT: &str = "<part placement>";
pub const PANEL_ARRANGEMENT: &str = "<mounting panel>";

/// What the arrangements of placement or mounting panel `o` are bound to.
pub fn arrangement_subject(o: &Object) -> Option<crate::component::SymbolRef> {
    let library = if is_placement(o) {
        PLACEMENT_ARRANGEMENT
    } else if is_panel(o) {
        PANEL_ARRANGEMENT
    } else {
        return None;
    };
    Some(crate::component::SymbolRef {
        library: library.into(),
        number: 0,
        variant: crate::symbol::VariantName::A,
    })
}

/// The "Default setting" of placement or mounting panel `o`: its DT in the top left corner,
/// for a placement an enclosure legend numbers its legend item instead (GED-082); under it
/// the cross-reference to its main function, where the project shows one (EDT-010).
pub fn default_arrangement(o: &Object) -> crate::arrangement::Arrangement {
    use crate::arrangement::{Dock, PlacedProperty};
    let name = if is_placement(o) && crate::report_panel::legend_item(o).is_some() {
        crate::report_panel::LEGEND_ITEM_KEY
    } else {
        crate::symbol_starter::DT_KEY
    };
    let placed = |key: &str| {
        PlacedProperty::of(&crate::symbol::Placeholder {
            property: key.into(),
            slot: 0,
            at: Point::new(1.0, -1.0),
            align: crate::text::Alignment::UpperLeft.code(),
            angle: 0.0,
            rotated: None,
        })
    };
    let mut main = placed(name);
    main.dock = Dock::Bottom.code();
    let mut reference = placed(crate::xref::KEY);
    reference.docked = true;
    crate::arrangement::Arrangement {
        variant: crate::symbol::VariantName::A,
        properties: vec![main, reference],
    }
}

/// The angle and place on the page of the frame the texts of placement or mounting panel
/// `o` are arranged in: its top left corner, turned with it. A part standing on its head
/// keeps readable texts, from the corner that is then its top left.
pub fn text_frame(o: &Object) -> Option<(f64, Transform)> {
    arrangement_subject(o)?;
    let body = Body::of(o)?;
    let turn = body.angle.rem_euclid(360.0);
    let (angle, corner) = if turn > 90.0 + 1e-6 && turn <= 270.0 + 1e-6 {
        (turn - 180.0, Handle::BottomRight)
    } else {
        (turn, Handle::TopLeft)
    };
    let at =
        Transform::rotate(angle, Point::ORIGIN).then(Transform::translate(body.handle(corner)));
    Some((angle, at))
}

/// How the graphic `v` of a part lies in footprint `fp`, from the graphic's coordinates to
/// the part's: scaled to fit, centred. None for a graphic without extent.
fn fit(v: &Variant, fp: &Footprint) -> Option<Transform> {
    let b = macro_graphic::bounds(v).filter(|b| b.width() > 0.0 && b.height() > 0.0)?;
    let k = (fp.width / b.width()).min(fp.height / b.height());
    let middle = Point::new(fp.width / 2.0, fp.height / 2.0);
    Some(Transform::scale(k, b.center()).then(Transform::translate(middle - b.center())))
}

/// `v`, a part's graphic, in the rectangle of `body` on the page.
fn laid(v: &Variant, body: &Body) -> Option<Variant> {
    let inside = fit(v, &body.footprint)?;
    let mut out = v.transformed(&inside.then(body.transform()), (false, false));
    for l in &mut out.labels {
        l.size *= inside.scale_factor();
    }
    Some(out)
}

/// The shapes a part shows as `body` with `graphic`, for the preview while it is placed.
pub fn outline_of(body: &Body, graphic: Option<&Variant>) -> Vec<Shape> {
    graphic
        .and_then(|v| laid(v, body))
        .map_or_else(|| vec![body.shape()], |v| v.shapes)
}

/// What placement or mounting panel `o` is drawn with on its page and the angle of its texts (GED-072): its
/// part's macro in its rectangle; none for one drawn as the rectangle.
pub fn drawn(o: &Object) -> Option<(Variant, f64)> {
    let v: Variant = serde_json::from_str(o.get(GRAPHIC_KEY)?.as_text()?).ok()?;
    let body = Body::of(o)?;
    Some((laid(&v, &body)?, body.angle))
}

/// How far two outlines may share space and still count as abutting (mm).
const TOUCH: f64 = 1e-6;

/// Whether the convex outlines `a` and `b` share more than an edge: no side of either has
/// the other wholly beyond it.
fn overlap(a: &[Point; 4], b: &[Point; 4]) -> bool {
    let apart = |a: &[Point; 4], b: &[Point; 4]| {
        (0..4).any(|i| {
            let side = a[(i + 1) % 4] - a[i];
            let length = side.length();
            if length == 0.0 {
                return false;
            }
            let normal = Point::new(side.y / length, -side.x / length);
            let along = |p: &Point| p.dot(normal);
            let (a_min, a_max) = extent(a, along);
            let (b_min, b_max) = extent(b, along);
            b_min >= a_max - TOUCH || a_min >= b_max - TOUCH
        })
    };
    !apart(a, b) && !apart(b, a)
}

fn extent(outline: &[Point; 4], along: impl Fn(&Point) -> f64) -> (f64, f64) {
    outline
        .iter()
        .map(along)
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(min, max), v| {
            (min.min(v), max.max(v))
        })
}

/// Whether `outer` lies wholly on `panel`.
fn holds_outline(panel: &Body, outer: &[Point; 4]) -> bool {
    let back = Transform::translate(Point::ORIGIN - panel.corner)
        .then(Transform::rotate(-panel.angle, Point::ORIGIN));
    let area = Rect::from_corners(
        Point::ORIGIN,
        Point::new(panel.footprint.width, panel.footprint.height),
    );
    outer.iter().all(|p| area.contains(back.apply(*p)))
}

/// Where a part's `body` may go on `page` (GED-072, GED-074, GED-079): the panel holding it
/// with its clearances, or why it is refused.
pub fn check(doc: &Document, page: ObjectId, body: &Body) -> Result<ObjectId, String> {
    let outer = body.outer();
    let p = doc.get(page).ok_or("No such page")?;
    if crate::page::PageRef(p).page_type() != PageType::PanelLayout {
        return Err("Parts are placed on panel layout pages only".into());
    }
    let content: Vec<&Object> = doc.children(page).collect();
    let panel = content
        .iter()
        .filter(|o| is_panel(o))
        .find(|o| Body::of(o).is_some_and(|p| holds_outline(&p, &outer)))
        .ok_or("A part is placed on a mounting panel only: this lies outside every panel")?;
    if content
        .iter()
        .filter(|o| is_locked_area(o))
        .filter_map(|o| Body::of(o))
        .any(|b| overlap(&b.outline(), &outer))
    {
        return Err("The place lies in a locked area".into());
    }
    if let Some(o) = content
        .iter()
        .filter(|o| is_placement(o))
        .find(|o| Body::of(o).is_some_and(|b| overlap(&b.outer(), &outer)))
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
    /// The graphic of its part's macro, about the macro's handle (GED-072).
    pub graphic: Option<Variant>,
    /// GED-086 "macro from parts master data": the macro in its own size, the part's
    /// dimensions left aside.
    pub macro_size: bool,
    /// The element it is placed along (GED-078).
    pub rail: Option<ObjectId>,
}

impl<'a> Item<'a> {
    pub fn new(part: &'a Object, tag: Vec<(Block, String)>) -> Item<'a> {
        Item {
            part,
            tag,
            manual: None,
            inherit: false,
            graphic: None,
            macro_size: false,
            rail: None,
        }
    }

    /// Its footprint: the manual one, its macro's size, or its part's; refused for a part
    /// without dimensions.
    pub fn footprint(&self) -> Result<Footprint, String> {
        if let Some(m) = self.manual {
            return Ok(m);
        }
        let of_macro = self
            .graphic
            .as_ref()
            .filter(|_| self.macro_size)
            .and_then(macro_graphic::bounds)
            .filter(|b| b.width() > 0.0 && b.height() > 0.0);
        match of_macro {
            Some(b) => Some(Footprint {
                width: b.width(),
                height: b.height(),
                ..Footprint::clearances_of(self.part)
            }),
            None => Footprint::of_part(self.part),
        }
        .ok_or_else(|| {
            format!(
                "Part {} has no width and height: it cannot be placed",
                crate::parts::Part(self.part).number()
            )
        })
    }

    /// Its body placed as `how` says with its handle at `at`.
    pub fn body(&self, at: Point, how: &Placing) -> Result<Body, String> {
        let fp = self.footprint()?;
        // GED-086 "by preference from macro": the point the macro was saved about.
        let of_macro = self
            .graphic
            .as_ref()
            .filter(|_| how.macro_handle)
            .and_then(|v| fit(v, &fp))
            .map(|t| t.apply(Point::ORIGIN));
        let on = of_macro.unwrap_or_else(|| how.handle.on(&fp));
        Ok(Body::new(fp, on, how.angle, at))
    }

    fn own_extent(&self) -> bool {
        self.manual.is_some() || (self.macro_size && self.graphic.is_some())
    }
}

/// How parts are placed (GED-086): the equipment direction of multiple placement, the
/// rotation and where the handle lies.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placing {
    pub direction: Direction,
    /// Degrees counter-clockwise.
    pub angle: f64,
    pub handle: Handle,
    /// The handle of a part's macro goes before `handle` ("by preference from macro").
    pub macro_handle: bool,
}

impl Default for Placing {
    fn default() -> Placing {
        Placing {
            direction: Direction::Horizontal,
            angle: 0.0,
            handle: Handle::MiddleLeft,
            macro_handle: false,
        }
    }
}

/// GED-086: the panel layout defaults of the user settings.
pub const DIRECTION_SETTING: &str = "user.panel_layout.direction";
pub const ROTATION_SETTING: &str = "user.panel_layout.rotation";
pub const HANDLE_SETTING: &str = "user.panel_layout.handle";
/// One of [`Apply::CODES`].
pub const APPLY_SETTING: &str = "user.panel_layout.apply";
pub const MACRO_HANDLE_SETTING: &str = "user.panel_layout.macro_handle";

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
            angle: s.dec(ROTATION_SETTING),
            handle,
            macro_handle: s.bool(MACRO_HANDLE_SETTING),
        }
    }
}

/// Where a placement's extension and look come from (GED-086).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Apply {
    /// A rectangle of the part's dimensions.
    Dimensions,
    /// The part's macro, scaled into the part's dimensions.
    MacroAndDimensions,
    /// The part's macro in its own size.
    Macro,
    /// The Extension and distance dialog before each placement.
    Manual,
    /// That dialog, the macro scaled into what is entered.
    ManualWithMacro,
}

impl Apply {
    const ALL: [Apply; 5] = [
        Apply::Dimensions,
        Apply::MacroAndDimensions,
        Apply::Macro,
        Apply::Manual,
        Apply::ManualWithMacro,
    ];
    /// The stored values of [`APPLY_SETTING`], in the order of the options.
    pub const CODES: [&'static str; 5] = [
        "dimensions",
        "macro_dimensions",
        "macro_only",
        "manual",
        "manual_macro",
    ];

    pub fn from_settings(s: &crate::settings::Settings) -> Apply {
        let code = s.text(APPLY_SETTING);
        Apply::CODES
            .iter()
            .position(|c| *c == code)
            .map_or(Apply::MacroAndDimensions, |k| Apply::ALL[k])
    }

    /// Whether each placement asks for its extension and distances.
    pub fn is_manual(self) -> bool {
        matches!(self, Apply::Manual | Apply::ManualWithMacro)
    }

    /// Whether parts are drawn by their macro.
    pub fn draws_macro(self) -> bool {
        !matches!(self, Apply::Dimensions | Apply::Manual)
    }
}

/// The property holding graphic `v` on a placement.
fn graphic_value(v: &Variant) -> Value {
    Value::Text(serde_json::to_string(v).expect("a graphic is plain data"))
}

/// The changes making a placement of `item` on `page`, its handle at `at` and turned as
/// `how` says (GED-074, GED-086): a function of the placement definition of its part's
/// classification (GED-077) and the panel layout representation, its rectangle and
/// clearances its footprint's, one part reference of quantity 1. Refused by the placement
/// rule, or for a part without dimensions.
pub fn place(
    doc: &Document,
    page: ObjectId,
    at: Point,
    item: &Item<'_>,
    how: &Placing,
    c: &Completion,
) -> Result<(ObjectId, Vec<Change>), String> {
    place_body(doc, page, item, &item.body(at, how)?, c)
}

/// [`place`] with the body worked out already: beside another part, or along a rail.
pub fn place_body(
    doc: &Document,
    page: ObjectId,
    item: &Item<'_>,
    body: &Body,
    c: &Completion,
) -> Result<(ObjectId, Vec<Change>), String> {
    let part = crate::parts::Part(item.part);
    let panel = check(doc, page, body)?;
    let tag = match doc.get(panel) {
        Some(p) if item.inherit => inherited(p, &item.tag),
        _ => item.tag.clone(),
    };
    let definition = placement_definition(item.part);
    let (id, mut changes) = placement_function(doc, page, &definition, body, &tag, c)?;
    if let Some(Change::Insert(o)) = changes.first_mut() {
        let p = &mut o.props;
        if item.own_extent() {
            p.insert_raw(MANUAL_KEY, 0, Value::Bool(true));
        }
        if let Some(v) = &item.graphic {
            p.insert_raw(GRAPHIC_KEY, 0, graphic_value(v));
        }
        if let Some(r) = item.rail {
            p.insert_raw(RAIL_KEY, 0, Value::Text(r.to_string()));
        }
    }
    changes.extend(pr::new_references(
        id,
        &[pr::Row::new(part.number(), part.variant())],
    )?);
    Ok((id, changes))
}

/// Multiple placement (GED-074, GED-086): the first item with its handle at `at`, each next
/// one beside the previous in `how.direction`, their clearances abutting, until one does
/// not fit. Returns the placements made, their changes, and why the rest stopped, if it did.
pub fn place_multiple(
    doc: &Document,
    page: ObjectId,
    at: Point,
    items: &[Item<'_>],
    how: &Placing,
    c: &Completion,
) -> (Vec<ObjectId>, Vec<Change>, Option<String>) {
    // Each placement is checked against the ones before it: on a scratch copy of `doc`.
    let mut scratch = doc.clone();
    let (mut ids, mut out) = (Vec::new(), Vec::new());
    let mut previous: Option<Body> = None;
    for item in items {
        let placed = item.body(at, how).and_then(|body| {
            let body = previous.map_or(body, |p| beside(&p, body, how.direction));
            let (id, changes) = place_body(&scratch, page, item, &body, c)?;
            Ok((body, id, changes))
        });
        match placed {
            Ok((body, id, changes)) => {
                for ch in &changes {
                    crate::compress::apply_to(&mut scratch, ch);
                }
                out.extend(changes);
                ids.push(id);
                previous = Some(body);
            }
            Err(e) => return (ids, out, Some(e)),
        }
    }
    (ids, out, None)
}

/// `body` moved beside `previous`: right of it with their middles level, or below it with
/// their left edges in line, the clearances abutting.
fn beside(previous: &Body, body: Body, direction: Direction) -> Body {
    let (p, b) = (previous.bounds(), body.bounds());
    let (po, bo) = (previous.outer_bounds(), body.outer_bounds());
    body.moved(match direction {
        Direction::Horizontal => Point::new(po.max.x - bo.min.x, p.center().y - b.center().y),
        Direction::Vertical => Point::new(p.min.x - b.min.x, po.min.y - bo.max.y),
    })
}

/// Whether part `part` is a mounting panel by its product classification (GED-074): placed,
/// it becomes a panel of its size, not a placement on one.
pub fn is_panel_part(part: &Object) -> bool {
    crate::function_template::is_mechanics(part)
        && [crate::parts::GROUP_KEY, crate::parts::SUBGROUP_KEY]
            .iter()
            .any(|k| part.text(k) == "mounting_panels")
}

fn outline(r: Rect) -> Shape {
    Shape::rect(r.min, r.max)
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
        .insert_raw(crate::graphics::GEOMETRY_KEY, 0, Value::Shape(outline(r)));
    Ok((id, changes))
}

/// The body of a mounting panel of part `part` drawn by its macro `graphic`, its lower left
/// corner at `corner` (GED-074): the part's size, else the macro's; refused without either.
pub fn panel_body(part: &Object, graphic: Option<&Variant>, corner: Point) -> Result<Body, String> {
    let macro_size = graphic
        .and_then(crate::macro_graphic::bounds)
        .map(|b| Footprint {
            width: b.width(),
            height: b.height(),
            ..Footprint::default()
        });
    let fp = Footprint::of_part(part).or(macro_size).ok_or_else(|| {
        format!(
            "Part {} has no width and height: the panel cannot be placed",
            crate::parts::Part(part).number()
        )
    })?;
    Ok(Body {
        corner,
        angle: 0.0,
        footprint: fp,
    })
}

/// The changes making a mounting panel of part `part` with its lower left corner at
/// `corner` (GED-074 "mounting panel as device"): drawn by the part's macro `graphic` and
/// sized by the part, else by the macro. Refused without either size.
pub fn new_panel_of_part(
    doc: &Document,
    page: ObjectId,
    corner: Point,
    part: &Object,
    graphic: Option<&Variant>,
    tag: &[(Block, String)],
    c: &Completion,
) -> Result<(ObjectId, Vec<Change>), String> {
    let p = crate::parts::Part(part);
    let r = panel_body(part, graphic, corner)?.bounds();
    let (id, mut changes) = new_panel(doc, page, r, tag, c)?;
    if let (Some(v), Some(Change::Insert(o))) = (graphic, changes.first_mut()) {
        o.props.insert_raw(GRAPHIC_KEY, 0, graphic_value(v));
    }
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
        .insert_raw(crate::graphics::GEOMETRY_KEY, 0, Value::Shape(outline(r)));
    let id = o.id;
    Ok((id, Change::Insert(o)))
}

/// The functions holding a device's parts besides its placements (PDAT-025): its main
/// functions, every main terminal of a strip among them.
fn holders<'a>(doc: &'a Document, functions: &[ObjectId]) -> Vec<&'a Object> {
    let mut v: Vec<&Object> = functions
        .iter()
        .filter_map(|f| doc.get(*f))
        .filter(|o| Function(o).is_main() && !is_placement(o))
        .collect();
    // GED-073: a strip's terminals in the terminal strip editor's order.
    v.sort_by(|a, b| {
        let terminal = crate::terminal::is_terminal;
        match (terminal(a), terminal(b)) {
            (true, true) => crate::terminal::compare(a, b),
            (a, b) => a.cmp(&b),
        }
    });
    v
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
    let outer = Body::of(o)?.outer();
    doc.children(o.parent?)
        .filter(|p| is_panel(p))
        .find(|p| Body::of(p).is_some_and(|b| holds_outline(&b, &outer)))
        .map(|p| p.id)
}

/// One part of a device as the panel layout navigator lists it (GED-073): how many the
/// device has and how many are placed.
#[derive(Debug, Clone, PartialEq)]
pub struct PartRow {
    /// The part reference: what identifies the row.
    pub reference: ObjectId,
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
        let mut free: Vec<(ObjectId, (String, String), ObjectId)> = placements
            .iter()
            .flat_map(|p| {
                pr::references(doc, p.id)
                    .into_iter()
                    .map(|r| (p.id, part_key(r), r.id))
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
                    reference: r.id,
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
                        let Some(k) = free.iter().position(|(_, p, _)| *p == key) else {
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
        while let Some((first, key, reference)) = free.first().cloned() {
            let ids: Vec<ObjectId> = free
                .iter()
                .filter(|(_, k, _)| *k == key)
                .map(|(id, _, _)| *id)
                .collect();
            free.retain(|(_, k, _)| *k != key);
            let n = ids.len() as i64;
            out.push(PartRow {
                reference,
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

/// The changes placing a whole terminal strip of DT `tag` (GED-076) as `body`: one strip
/// placement, carrying no part of its own (its terminals carry them), which marks every
/// part of the strip placed.
pub fn place_strip(
    doc: &Document,
    page: ObjectId,
    body: &Body,
    tag: &[(Block, String)],
    c: &Completion,
) -> Result<(ObjectId, Vec<Change>), String> {
    check(doc, page, body)?;
    let key = format!("{PLACEMENT_PREFIX}part_placement/part_placement_terminal_strip");
    placement_function(doc, page, &key, body, tag, c)
}

fn placement_function(
    doc: &Document,
    page: ObjectId,
    definition: &str,
    body: &Body,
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
    o.props
        .insert_raw(crate::graphics::GEOMETRY_KEY, 0, Value::Shape(body.shape()));
    let fp = &body.footprint;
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

/// The runs of rail shape `s` parts are lined up along (GED-078): each straight side of a
/// line, polyline, polygon or rectangle, each arc of one, and a spline as a whole, from
/// left to right (a vertical one downwards); none for other shapes, which are no rails.
pub fn rail_runs(s: &Shape) -> Option<Vec<Vec<Point>>> {
    let mut runs: Vec<Vec<Point>> = match s {
        Shape::Polyline { .. } => s
            .segments()
            .into_iter()
            .flat_map(|(a, b, bulge)| {
                Shape::Polyline {
                    points: vec![a, b],
                    closed: false,
                    bulges: vec![bulge],
                }
                .flatten(RAIL_TOLERANCE)
            })
            .collect(),
        Shape::Rectangle { .. } => s.flatten(RAIL_TOLERANCE)[0]
            .windows(2)
            .map(<[Point]>::to_vec)
            .collect(),
        Shape::Line { .. } | Shape::Spline { .. } => s.flatten(RAIL_TOLERANCE),
        _ => return None,
    };
    runs.retain(|r| r.len() > 1 && run_length(r) > TOUCH);
    for r in &mut runs {
        let (a, b) = (r[0], r[r.len() - 1]);
        if b.x < a.x - TOUCH || ((b.x - a.x).abs() <= TOUCH && b.y > a.y) {
            r.reverse();
        }
    }
    Some(runs)
}

/// How far (mm) the drawn curve of a rail and the runs worked with may differ.
const RAIL_TOLERANCE: f64 = 0.01;

fn run_length(run: &[Point]) -> f64 {
    run.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// The point `s` mm along `run`, and the index of the piece it lies on.
fn point_along(run: &[Point], mut s: f64) -> (Point, usize) {
    for (k, w) in run.windows(2).enumerate() {
        let length = w[0].distance(w[1]);
        if s <= length || k + 2 == run.len() {
            let t = if length > 0.0 {
                (s / length).clamp(0.0, 1.0)
            } else {
                0.0
            };
            return (w[0].lerp(w[1], t), k);
        }
        s -= length;
    }
    (run[0], 0)
}

/// How far along `run` its point nearest `p` lies, and how far from `p` that is.
fn nearest_along(run: &[Point], p: Point) -> (f64, f64) {
    let mut before = 0.0;
    let mut best = (0.0, f64::INFINITY);
    for w in run.windows(2) {
        let (_, q) = seized_geom::segment_nearest(p, w[0], w[1]);
        let d = q.distance(p);
        if d < best.1 {
            best = (before + w[0].distance(q), d);
        }
        before += w[0].distance(w[1]);
    }
    best
}

/// `fp` turned by `angle` against `run`, standing on it `s` mm along with the middle of its
/// left side as the rail runs, its right side on the run again: on a curve the part is a
/// chord. None when the run ends before.
fn standing(run: &[Point], s: f64, fp: &Footprint, angle: f64) -> Option<Body> {
    let flat = Body {
        corner: Point::ORIGIN,
        angle,
        footprint: *fp,
    };
    let b = flat.bounds();
    let (start, k) = point_along(run, s);
    let width = b.width();
    // The first point after `start` a width away.
    let end = std::iter::once((start, run[k + 1]))
        .chain(run[k + 1..].windows(2).map(|w| (w[0], w[1])))
        .find(|(_, q)| q.distance(start) >= width - TOUCH)
        .map(|(p, q)| {
            let (mut near, mut far) = (0.0, 1.0);
            for _ in 0..60 {
                let t = (near + far) / 2.0;
                if p.lerp(q, t).distance(start) < width {
                    near = t;
                } else {
                    far = t;
                }
            }
            p.lerp(q, far)
        })?;
    let along = (end - start).angle();
    let turned = Transform::rotate(along, Point::ORIGIN)
        .apply(flat.corner - Point::new(b.min.x, b.center().y));
    Some(Body {
        corner: start + turned,
        angle: angle + along,
        footprint: *fp,
    })
}

/// Where on rail shape `rail` a part of footprint `fp` goes when the user points at `at`
/// (GED-078): on the run nearest `at`, there or, past the parts already on it, at the next
/// free section that holds it; turned with the rail, and by `angle` against it. Refused for
/// shapes that are no rails and when no free section is left before the run's end.
pub fn rail_position(
    doc: &Document,
    page: ObjectId,
    rail: &Shape,
    at: Point,
    fp: &Footprint,
    angle: f64,
) -> Result<Body, String> {
    /// How fine curves are searched for a free section (mm); its edge is then narrowed down.
    const STEP: f64 = 0.5;
    let full = || "No free section of the rail holds the part".to_string();
    let runs = rail_runs(rail).ok_or("Pick a line, polyline, polygon, rectangle or spline")?;
    let (run, mut s) = runs
        .iter()
        .map(|r| (r, nearest_along(r, at)))
        .min_by(|a, b| a.1.1.total_cmp(&b.1.1))
        .map(|(r, (s, _))| (r, s))
        .ok_or("The rail has no length")?;
    let others: Vec<[Point; 4]> = doc
        .children(page)
        .filter(|o| is_placement(o))
        .filter_map(|o| Some(Body::of(o)?.outer()))
        .collect();
    let blocking = |b: &Body| {
        let outer = b.outer();
        others.iter().filter(move |o| overlap(o, &outer))
    };
    if let [a, b] = run[..] {
        // On a straight run the section after a part starts where the part ends.
        let direction = Point::ORIGIN.polar(1.0, (b - a).angle());
        let along = |p: &Point| (*p - a).dot(direction);
        loop {
            let body = standing(run, s, fp, angle).ok_or_else(full)?;
            let Some(end) = blocking(&body).map(|o| extent(o, along).1).reduce(f64::max) else {
                return Ok(body);
            };
            let next = s + end - extent(&body.outer(), along).0;
            s = next.max(s + TOUCH);
        }
    }
    let mut blocked = None;
    loop {
        let body = standing(run, s, fp, angle).ok_or_else(full)?;
        if blocking(&body).next().is_some() {
            blocked = Some(s);
            s += STEP;
            continue;
        }
        let Some(mut low) = blocked else {
            return Ok(body);
        };
        let mut best = body;
        for _ in 0..40 {
            let middle = (low + s) / 2.0;
            match standing(run, middle, fp, angle).filter(|b| blocking(b).next().is_none()) {
                Some(b) => (best, s) = (b, middle),
                None => low = middle,
            }
        }
        return Ok(best);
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

/// Where a device or panel is mounted, as its user describes it.
pub const MOUNTING_SITE_KEY: &str = "mounting_site_describing";

fn mounting_site(o: &Object) -> Option<&Value> {
    o.get(MOUNTING_SITE_KEY).filter(|v| match v {
        Value::Text(t) => !t.trim().is_empty(),
        Value::MlText(t) => t.0.values().any(|t| !t.trim().is_empty()),
        _ => false,
    })
}

/// GED-081: every placement that does not belong to the mounting panel it lies on, with
/// that panel: their structure identifiers contradict each other, or the panel and the
/// device's main function name different mounting sites.
pub fn location_conflicts(doc: &Document, c: &Completion) -> Vec<(ObjectId, ObjectId)> {
    let mut main: Option<HashMap<ObjectId, Vec<ObjectId>>> = None;
    doc.of_class(function::CLASS)
        .filter(|o| is_placement(o))
        .filter_map(|o| {
            let panel = doc.get(panel_of(doc, o)?)?;
            let site = mounting_site(panel);
            let wrong = location_contradicts(panel, o)
                // The devices are looked up once, and only when a panel names its site.
                || site.is_some()
                    && main
                        .get_or_insert_with(|| placement_holders(doc, c))
                        .get(&o.id)
                        .into_iter()
                        .flatten()
                        .filter_map(|m| mounting_site(doc.get(*m)?))
                        .any(|s| Some(s) != site);
            wrong.then_some((o.id, panel.id))
        })
        .collect()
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
    /// The first of them as placed.
    pub old: Footprint,
    /// The master data's.
    pub new: Footprint,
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
        let Some(placed) = Body::of(o).map(|b| b.footprint) else {
            continue;
        };
        for r in pr::references(doc, o.id) {
            let (number, variant) = part_key(r);
            let Some(new) = master(&number, &variant).and_then(Footprint::of_part) else {
                continue;
            };
            if same(&placed, &new) {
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
                    old: placed,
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
/// resized about the middle of its left edge, and the clearances replaced.
pub fn apply_dimensions(doc: &Document, u: &DimensionUpdate) -> Vec<Change> {
    let mut out = Vec::new();
    for o in u.placements.iter().filter_map(|id| doc.get(*id)) {
        out.extend(resized(o, &u.new));
    }
    out
}

/// The changes giving placement `o` the footprint `fp`, about the middle of its left edge.
fn resized(o: &Object, fp: &Footprint) -> Vec<Change> {
    let Some(b) = Body::of(o) else {
        return Vec::new();
    };
    let on = Handle::MiddleLeft;
    let body = Body::new(*fp, on.on(fp), b.angle, b.handle(on));
    let mut out = vec![Change::set(
        o.id,
        crate::graphics::GEOMETRY_KEY,
        Value::Shape(body.shape()),
    )];
    for ((_, key), value) in PART_CLEARANCES
        .iter()
        .zip([fp.left, fp.right, fp.above, fp.below])
    {
        out.push(Change::set(o.id, key, Value::Dec(value)));
    }
    out
}

/// The changes drawing placement `o` as another part (GED-080): the size of `part`, unless
/// the placement's was entered by hand or `part` has none, and its `graphic`.
pub fn redrawn(o: &Object, part: &Object, graphic: Option<&Variant>) -> Vec<Change> {
    let manual = o.get(MANUAL_KEY).and_then(Value::as_bool) == Some(true);
    let mut out = Footprint::of_part(part)
        .filter(|_| !manual)
        .map(|fp| resized(o, &fp))
        .unwrap_or_default();
    let graphic = graphic.map(graphic_value);
    if o.get(GRAPHIC_KEY) != graphic.as_ref() {
        out.push(Change::SetProp {
            id: o.id,
            key: GRAPHIC_KEY.into(),
            slot: 0,
            value: graphic,
        });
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

    fn rect_of(o: &Object) -> Option<Rect> {
        Body::of(o).map(|b| b.bounds())
    }

    fn turned(angle: f64) -> Placing {
        Placing {
            angle,
            ..Placing::default()
        }
    }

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
                &Placing::default(),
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
        let body = Item::new(&k, Vec::new())
            .body(Point::new(10.0, 10.0), &Placing::default())
            .unwrap();
        assert!(check(f.doc(), other_id, &body).is_err());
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
            None,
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
            outline(Rect::from_corners(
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
            &Body::new(fp, Handle::MiddleLeft.on(&fp), 0.0, Point::new(10.0, 100.0)),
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
        let put = |f: &mut Fixture, dt: &str| {
            let body = rail_position(f.doc(), f.page, &rail, Point::new(30.0, 160.0), &fp, 0.0)?;
            let (id, ch) =
                place_body(f.doc(), f.page, &Item::new(&a, tag(dt)), &body, &f.c).unwrap();
            f.commit(ch);
            Ok::<_, String>((id, body.handle(Handle::MiddleLeft)))
        };
        let (_, at) = put(&mut f, "K1").unwrap();
        assert!(at.approx_eq(Point::new(30.0, 150.0)));
        let (_, at2) = put(&mut f, "K2").unwrap();
        assert!(
            at2.approx_eq(Point::new(72.0, 150.0)),
            "after the first, clearances abutting: {at2:?}"
        );
        assert!(put(&mut f, "K3").is_err());
        let circle = Shape::Circle {
            center: Point::new(0.0, 0.0),
            radius: 5.0,
        };
        assert!(rail_position(f.doc(), f.page, &circle, Point::ORIGIN, &fp, 0.0).is_err());
    }

    #[test]
    fn parts_follow_slanted_and_curved_rails() {
        // GED-078: a rail at any angle turns its parts; along a spline each part's two
        // sides lie on the curve and neighbours abut without overlapping.
        let mut f = fixture();
        f.panel("MP1", (0.0, 0.0), (400.0, 300.0));
        let a = part("A", 20.0, 10.0, 0.0, 0.0);
        let fp = Footprint::of_part(&a).unwrap();
        let slanted = Shape::Line {
            a: Point::new(150.0, 150.0),
            b: Point::new(50.0, 50.0),
        };
        let body =
            rail_position(f.doc(), f.page, &slanted, Point::new(60.0, 60.0), &fp, 0.0).unwrap();
        assert!((body.angle - 45.0).abs() < 1e-9);
        assert!(
            body.handle(Handle::MiddleLeft)
                .approx_eq(Point::new(60.0, 60.0))
        );
        let spline = Shape::Spline {
            start: Point::new(50.0, 200.0),
            c1: Point::new(150.0, 290.0),
            c2: Point::new(250.0, 110.0),
            end: Point::new(350.0, 200.0),
        };
        let mut before: Option<Body> = None;
        for k in 0..4 {
            let at = Point::new(60.0, 210.0);
            let body = rail_position(f.doc(), f.page, &spline, at, &fp, 0.0).unwrap();
            let run = &rail_runs(&spline).unwrap()[0];
            for h in [Handle::MiddleLeft, Handle::MiddleRight] {
                assert!(nearest_along(run, body.handle(h)).1 < 1e-3, "on the curve");
            }
            if let Some(b) = before {
                assert!(!overlap(&b.outer(), &body.outer()));
                let gap = b
                    .handle(Handle::MiddleRight)
                    .distance(body.handle(Handle::MiddleLeft));
                assert!(gap < 5.0, "the next section: {gap}");
            }
            let item = Item::new(&a, tag(&format!("K{k}")));
            let (_, ch) = place_body(f.doc(), f.page, &item, &body, &f.c).unwrap();
            f.commit(ch);
            before = Some(body);
        }
        // Turned a quarter against the rail, a part stands on it with its width.
        let body = rail_position(
            f.doc(),
            f.page,
            &Shape::Line {
                a: Point::new(20.0, 30.0),
                b: Point::new(120.0, 30.0),
            },
            Point::new(20.0, 30.0),
            &fp,
            90.0,
        )
        .unwrap();
        let b = body.bounds();
        assert!(b.min.approx_eq(Point::new(20.0, 20.0)) && b.max.approx_eq(Point::new(30.0, 40.0)));
    }

    #[test]
    fn a_part_is_drawn_by_its_macro_in_its_rectangle() {
        // GED-072, GED-086: the macro scaled into the part's dimensions and turned with it,
        // or in its own size; its handle wins where the settings prefer it.
        let mut f = fixture();
        f.panel("MP1", (0.0, 0.0), (400.0, 300.0));
        let a = part("A", 20.0, 40.0, 0.0, 0.0);
        let graphic = Variant {
            shapes: vec![Shape::rect(Point::new(-5.0, -10.0), Point::new(5.0, 10.0))],
            labels: vec![crate::symbol::Label {
                text: "A".into(),
                at: Point::ORIGIN,
                size: 2.0,
                align: 0,
            }],
            ..Variant::default()
        };
        let item = Item {
            graphic: Some(graphic),
            ..Item::new(&a, tag("K1"))
        };
        let how = Placing {
            macro_handle: true,
            ..turned(30.0)
        };
        let at = Point::new(100.0, 100.0);
        let (id, ch) = place(f.doc(), f.page, at, &item, &how, &f.c).unwrap();
        f.commit(ch);
        let o = f.doc().get(id).unwrap();
        let (v, angle) = drawn(o).unwrap();
        assert_eq!(angle, 30.0);
        assert!(v.labels[0].at.approx_eq(at), "the macro's handle");
        assert_eq!(v.labels[0].size, 4.0, "twice as large");
        let b = v.shapes[0].bounds();
        assert!(b.min.approx_eq(rect_of(o).unwrap().min));
        let own = Item {
            macro_size: true,
            tag: tag("K2"),
            ..item
        };
        let at = Point::new(200.0, 100.0);
        let (id, ch) = place(f.doc(), f.page, at, &own, &how, &f.c).unwrap();
        f.commit(ch);
        assert_eq!(
            Body::of(f.doc().get(id).unwrap()).unwrap().footprint.width,
            10.0
        );
        // Its size is not its part's: updating dimensions leaves it.
        let wider = part("A", 30.0, 40.0, 0.0, 0.0);
        let updates = dimension_updates(f.doc(), |_, _| Some(&wider));
        assert_eq!(updates.len(), 1);
        assert!(!updates[0].placements.contains(&id));
    }

    #[test]
    fn turned_parts_may_lie_closer_than_their_bounds() {
        // GED-086: the space a turned part takes is its own rectangle, not the one around it.
        let mut f = fixture();
        f.panel("MP1", (0.0, 0.0), (400.0, 300.0));
        let a = part("A", 100.0, 10.0, 0.0, 0.0);
        let mut put = |dt: &str, x: f64, y: f64| {
            let item = Item::new(&a, tag(dt));
            let (_, ch) = place(
                f.doc(),
                f.page,
                Point::new(x, y),
                &item,
                &turned(45.0),
                &f.c,
            )?;
            f.commit(ch);
            Ok::<_, String>(())
        };
        put("K1", 100.0, 100.0).unwrap();
        put("K2", 120.0, 100.0).unwrap();
        assert!(put("K3", 110.0, 100.0).is_err());
        // Turned over the panel's edge.
        assert!(put("K4", 390.0, 100.0).is_err());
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
            let (id, ch) = place(
                f.doc(),
                f.page,
                Point::new(x, 100.0),
                &item,
                &Placing::default(),
                &f.c,
            )
            .unwrap();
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
        assert_eq!(location_conflicts(f.doc(), &f.c), [(k1, panel)]);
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
        let site = |t: &str| {
            Value::MlText(crate::value::MlText::single(
                crate::value::Lang::new("en"),
                t,
            ))
        };
        // The mounting sites of the panel and the device's main function are compared too.
        let mut main = Object::new(function::CLASS);
        main.parent = f.doc().get(f.page).unwrap().parent;
        for (b, v) in located("A1", "O1", "K2") {
            main.props.insert_raw(b.key(), 0, Value::Text(v));
        }
        main.props
            .insert_raw(function::MAIN_KEY, 0, Value::Bool(true));
        main.props.insert_raw(MOUNTING_SITE_KEY, 0, site("Door"));
        f.commit(vec![Change::Insert(main)]);
        assert_eq!(location_conflicts(f.doc(), &f.c).len(), 1);
        f.commit(vec![Change::set(
            panel,
            MOUNTING_SITE_KEY,
            site("Back plate"),
        )]);
        let wrong = location_conflicts(f.doc(), &f.c);
        assert_eq!(wrong.len(), 2);
        assert!(wrong.contains(&(k2, panel)));
    }

    #[test]
    fn rotation_and_handle_place_the_turned_part_at_the_click() {
        // GED-086: turned, a part's clearances and handle turn with it; the click is where
        // its handle goes.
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
        let how = Placing {
            handle: Handle::TopLeft,
            ..turned(90.0)
        };
        let items = [Item::new(&a, tag("K1")), Item::new(&a, tag("K2"))];
        let (ids, ch, stop) =
            place_multiple(f.doc(), f.page, Point::new(10.0, 250.0), &items, &how, &f.c);
        assert_eq!((ids.len(), stop), (2, None));
        f.commit(ch);
        // A quarter turn: the top left corner is now the lower left one.
        let r0 = rect_of(f.doc().get(ids[0]).unwrap()).unwrap();
        assert!(r0.min.approx_eq(Point::new(10.0, 250.0)));
        assert!(r0.max.approx_eq(Point::new(50.0, 270.0)));
        // The second abuts: the first's right side now is its bottom, 4 mm, and the
        // second's left its top, 3 mm.
        let r1 = rect_of(f.doc().get(ids[1]).unwrap()).unwrap();
        assert!((r1.min.x - 57.0).abs() < 1e-9);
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
            &turned(90.0),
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
        let (k3, ch) = place(
            f.doc(),
            f.page,
            Point::new(200.0, 100.0),
            &manual,
            &Placing::default(),
            &f.c,
        )
        .unwrap();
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
        assert!((r1.min.x - 10.0).abs() < 1e-9 && (r1.width() - 30.0).abs() < 1e-9);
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
