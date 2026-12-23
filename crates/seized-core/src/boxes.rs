//! Device and structure boxes (T3.11; spec EDT-020…031; ADR-0021): closed shapes on a page
//! whose insertion-point contents they complete. A structure box sets structure identifiers;
//! a device box is a device whose DT the DT-less components inside take and the components
//! with their own DT nest under. Containment is by insertion point; of overlapping boxes the
//! smallest containing one is the nearest.

use crate::device_tag::{Context, blocks_of};
use crate::function::{self, Function};
use crate::function_definitions::ReportRole;
use crate::identifier::{Block, DEVICE_BLOCKS};
use crate::object::{Document, Object, ObjectId};
use seized_geom::{Point, Shape};

/// A page element setting the structure identifiers of what lies inside it (EDT-028).
pub const STRUCTURE_BOX_CLASS: &str = "structure_box";

/// Project settings of what boxes pass on (PRJ-033, the inheritance tab).
pub const NEST_STRUCTURE_BOXES: &str = "project.inheritance.structure_boxes";
pub const NEST_GENERAL: &str = "project.inheritance.general_devices";
pub const NEST_TERMINALS: &str = "project.inheritance.terminals";
pub const NEST_PLUGS: &str = "project.inheritance.plugs";
pub const NEST_CABLES: &str = "project.inheritance.cables";
/// PRJ-033: device and PLC boxes pass their structure on to interruption points.
pub const NEST_FLUID: &str = "project.inheritance.fluid_devices";
pub const NEST_ACROSS_TRADES: &str = "project.inheritance.across_trades";
pub const NO_FLUID_ADOPTION: &str = "project.inheritance.no_fluid_adoption";
pub const INTERRUPTION_POINTS: &str = "project.inheritance.interruption_points";
/// Typed structure identifiers are strung onto the boxes' (PRJ-033, ADR-0025).
pub const ALWAYS_NEST: &str = "project.inheritance.always_nest";
/// Typed structure identifiers are strung onto the page's (PRJ-033, ADR-0025).
pub const PAGE_NESTING: &str = "project.inheritance.page_nesting";
/// Rectangular structure boxes are drawn with a recess for their identifiers (EDT-029).
pub const RECESS_SETTING: &str = "project.graphics.structure_box_recess";
/// Extended reference identification (PRJ-032, ADR-0024).
pub const EXTENDED_REFERENCE: &str = "project.structure.extended_reference";
/// The product aspect structures: structure boxes pass theirs on (PRJ-032, ADR-0024).
pub const PRODUCT_ASPECT: &str = "project.structure.product_aspect";

/// What boxes pass on to what lies inside them (PRJ-033).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Inheritance {
    /// Nested structure boxes all contribute (=A2.A3.A4); else only the innermost.
    pub structure_boxes: bool,
    /// Devices with their own DT nest under the device box, per kind.
    pub general: bool,
    pub terminals: bool,
    pub plugs: bool,
    pub cables: bool,
    pub fluid: bool,
    /// Devices nest under a device box of another trade too (electrical in a fluid box).
    pub across_trades: bool,
    /// Fluid functions take the DT of the functions and boxes around them (PRJ-033).
    pub fluid_adopts: bool,
    /// Extended reference identification (ADR-0024): pages give devices no structure.
    pub extended: bool,
    /// Structure boxes pass their product aspect on as a device prefix (ADR-0024); only
    /// with extended reference identification.
    pub product_aspect: bool,
    /// Typed structure identifiers nest into the boxes' (ADR-0025).
    pub always_nest: bool,
    /// Typed structure identifiers nest into the page's (ADR-0025).
    pub page_nesting: bool,
    /// Device boxes pass their structure on to interruption points (PRJ-033).
    pub interruption_points: bool,
}

impl Default for Inheritance {
    fn default() -> Self {
        Inheritance {
            structure_boxes: false,
            general: true,
            terminals: true,
            plugs: true,
            cables: true,
            fluid: true,
            across_trades: false,
            fluid_adopts: true,
            extended: false,
            product_aspect: false,
            always_nest: false,
            page_nesting: false,
            interruption_points: false,
        }
    }
}

impl Inheritance {
    pub fn from_settings(s: &crate::settings::Settings) -> Inheritance {
        Inheritance {
            structure_boxes: s.bool(NEST_STRUCTURE_BOXES),
            general: s.bool(NEST_GENERAL),
            terminals: s.bool(NEST_TERMINALS),
            plugs: s.bool(NEST_PLUGS),
            cables: s.bool(NEST_CABLES),
            fluid: s.bool(NEST_FLUID),
            across_trades: s.bool(NEST_ACROSS_TRADES),
            fluid_adopts: !s.bool(NO_FLUID_ADOPTION),
            extended: s.bool(EXTENDED_REFERENCE),
            product_aspect: s.bool(EXTENDED_REFERENCE) && s.bool(PRODUCT_ASPECT),
            always_nest: s.bool(ALWAYS_NEST),
            page_nesting: s.bool(PAGE_NESTING) && !s.bool(EXTENDED_REFERENCE),
            interruption_points: s.bool(INTERRUPTION_POINTS),
        }
    }

    /// Whether `o` takes part in DT adoption (PRJ-033): fluid functions may be left out.
    pub fn adopts(&self, o: &Object) -> bool {
        self.fluid_adopts || !crate::fluid_tag::is_fluid(o)
    }

    /// Whether `o`'s own DT nests under device box `device` around it.
    fn nests(&self, o: &Object, device: &Object) -> bool {
        let fluid = crate::fluid_tag::is_fluid(o);
        if !self.adopts(o) || (fluid != crate::fluid_tag::is_fluid(device) && !self.across_trades) {
            return false;
        }
        match Function(o).definition().map(|d| d.report) {
            Some(ReportRole::Terminal | ReportRole::TerminalStrip) => self.terminals,
            Some(ReportRole::Pin | ReportRole::Plug) => self.plugs,
            Some(ReportRole::Cable | ReportRole::Shield) => self.cables,
            _ if fluid => self.fluid,
            _ => self.general,
        }
    }
}

/// Whether `o` is a device box (or PLC box): a function of a box definition.
pub fn is_device_box(o: &Object) -> bool {
    o.class == function::CLASS
        && Function(o)
            .definition()
            .is_some_and(|d| matches!(d.report, ReportRole::DeviceBox | ReportRole::PlcBox))
}

/// Whether `o` is a box, device or structure.
pub fn is_box(o: &Object) -> bool {
    o.class == STRUCTURE_BOX_CLASS || is_device_box(o)
}

/// A box's area: its closed geometry.
pub fn area(o: &Object) -> Option<&Shape> {
    crate::graphics::shape_of(o).filter(|s| s.is_closed())
}

/// Where element `o` counts as being (EDT-022): a component's insertion point; a box's upper
/// left corner, a polygon's leftmost vertex (the topmost of several, EDT-026).
pub fn anchor(o: &Object) -> Option<Point> {
    match crate::graphics::shape_of(o)? {
        Shape::Point { at } => Some(*at),
        Shape::Polyline { points, .. } => points
            .iter()
            .copied()
            .min_by(|a, b| a.x.total_cmp(&b.x).then(b.y.total_cmp(&a.y))),
        s => {
            let b = s.bounds();
            Some(Point::new(b.min.x, b.max.y))
        }
    }
}

/// The elements of box `b`'s page whose anchor its outline encloses, `b` itself left out
/// (MAC-003 macro boxes, MFG-037 drilling pattern frames).
pub fn enclosed(doc: &Document, b: &Object) -> Vec<ObjectId> {
    let (Some(page), Some(area)) = (b.parent, area(b)) else {
        return Vec::new();
    };
    doc.children(page)
        .filter(|o| o.id != b.id)
        .filter(|o| anchor(o).is_some_and(|at| area.encloses(at)))
        .map(|o| o.id)
        .collect()
}

fn size(s: &Shape) -> f64 {
    let b = s.bounds();
    b.width() * b.height()
}

/// The boxes of `page` containing point `p`, largest (outermost) first, `except` left out.
fn containing(
    doc: &Document,
    page: ObjectId,
    p: Point,
    except: ObjectId,
    pick: fn(&Object) -> bool,
) -> Vec<&Object> {
    let mut v: Vec<(&Object, f64)> = doc
        .children(page)
        .filter(|o| o.id != except && pick(o))
        .filter_map(|o| {
            let a = area(o)?;
            a.encloses(p).then(|| (o, size(a)))
        })
        .collect();
    v.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.id.cmp(&b.0.id)));
    v.into_iter().map(|(o, _)| o).collect()
}

fn is_structure_box(o: &Object) -> bool {
    o.class == STRUCTURE_BOX_CLASS
}

/// The device box nearest around point `at` on `page`, if any.
pub fn device_box_at(doc: &Document, page: ObjectId, at: Point) -> Option<&Object> {
    // A fresh id excludes nothing.
    containing(doc, page, at, ObjectId::new(), is_device_box).pop()
}

/// The device boxes around `o` whose overlap leaves its box ambiguous (EDT-022): the nearest
/// and the next nearest, when the nearest does not lie inside the next one. Nested boxes
/// are no ambiguity.
pub fn ambiguous_boxes<'a>(doc: &'a Document, o: &Object) -> Option<(&'a Object, &'a Object)> {
    let page = o.parent?;
    let mut around = containing(doc, page, anchor(o)?, o.id, is_device_box);
    let nearest = around.pop()?;
    let next = around.pop()?;
    let inside = match (area(next), anchor(nearest)) {
        (Some(a), Some(at)) => a.encloses(at),
        _ => true,
    };
    (!inside).then_some((nearest, next))
}

/// The device box nearest around `o` (the smallest containing its anchor), if any.
pub fn device_box<'a>(doc: &'a Document, o: &Object) -> Option<&'a Object> {
    let page = o.parent?;
    containing(doc, page, anchor(o)?, o.id, is_device_box).pop()
}

/// The DT context of element `o` (ADR-0021): its page's structure identifiers, those of the
/// structure boxes around it overriding them (only the innermost box's, or, with nesting,
/// all boxes' joined from the outside in, PRJ-033); the device prefix of the device box
/// nearest around it (whose DT already holds the boxes around it) when `o`'s kind nests.
/// Blocks `o`'s device structure does not use are blank and listed as unused (ADR-0023).
/// With extended reference identification the page gives a component no structure, and
/// with the product aspect structuring, the structure boxes around it give it their
/// product aspects as a device prefix (ADR-0024).
pub fn context(doc: &Document, o: &Object, c: &crate::device_tag::Completion) -> Context {
    let mut ctx = surroundings(doc, o, c);
    ctx.per_block = c.inheritance.extended;
    if o.class == function::CLASS {
        ctx.superior = !c.inheritance.extended
            && c.structures
                .superior(crate::device_structure::DeviceCategory::of_function(o));
        ctx.unused = c.structures.for_function(o).unused();
        for (b, v) in ctx.blocks.iter_mut() {
            if ctx.unused.contains(b) {
                v.clear();
            }
        }
    }
    ctx
}

/// [`context`] before the device structure is applied.
fn surroundings(doc: &Document, o: &Object, c: &crate::device_tag::Completion) -> Context {
    let inh = &c.inheritance;
    let page = o.parent.and_then(|p| doc.get(p));
    let mut ctx = Context::of_page(page);
    if inh.extended && o.class == function::CLASS {
        for (_, v) in ctx.blocks.iter_mut() {
            v.clear();
        }
    }
    // ADR-0025: the page's values nest with page nesting; boxes' below override this.
    if inh.page_nesting {
        ctx.nests = ctx.blocks.iter().map(|(b, _)| *b).collect();
    }
    let (Some(page), Some(at)) = (o.parent, anchor(o)) else {
        return ctx;
    };
    let structure = containing(doc, page, at, o.id, is_structure_box);
    if inh.product_aspect {
        ctx.prefix = structure
            .iter()
            .map(|b| b.text(Block::Device.key()))
            .filter(|v| !v.is_empty())
            .collect::<Vec<_>>()
            .join(c.syntax.sign(Block::Device));
    }
    let applying: Vec<&Object> = if inh.structure_boxes {
        structure
    } else {
        structure.last().copied().into_iter().collect()
    };
    for (block, value) in ctx.blocks.iter_mut() {
        let parts: Vec<&str> = applying
            .iter()
            .map(|b| b.text(block.key()))
            .filter(|v| !v.is_empty())
            .collect();
        if !parts.is_empty() {
            *value = parts.join(".");
            set_nesting(&mut ctx.nests, *block, inh.always_nest);
        }
    }
    // PRJ-033: interruption points take a device box's structure only when the project says
    // so, and never its DT: they are no devices.
    let device_box = containing(doc, page, at, o.id, is_device_box)
        .pop()
        .filter(|_| !crate::interruption::is(o) || inh.interruption_points);
    if let Some(device) = device_box {
        if !crate::interruption::is(o) && inh.nests(o, device) {
            ctx.prefix = device.text(Block::Device.key()).to_string();
        }
        // The box's structure is the context's: its contents are its device's parts.
        for (block, value) in ctx.blocks.iter_mut() {
            *value = device.text(block.key()).to_string();
            set_nesting(&mut ctx.nests, *block, inh.always_nest);
        }
    }
    ctx
}

/// Marks `block` nesting or not, as the source of its context value decides.
fn set_nesting(nests: &mut Vec<Block>, block: Block, nest: bool) {
    nests.retain(|b| *b != block);
    if nest {
        nests.push(block);
    }
}

/// The outline of rectangle `shape` with its upper left corner left out for a label of
/// `width` by `height` mm (EDT-029); other shapes as they are.
pub fn recessed(shape: &Shape, width: f64, height: f64) -> Shape {
    match shape {
        Shape::Rectangle {
            corner,
            width: w,
            height: h,
            angle,
        } if *angle == 0.0 && width < *w && height < *h => {
            let (x0, y0, x1, y1) = (corner.x, corner.y, corner.x + w, corner.y + h);
            Shape::Polyline {
                points: vec![
                    seized_geom::Point::new(x0 + width, y1),
                    seized_geom::Point::new(x1, y1),
                    seized_geom::Point::new(x1, y0),
                    seized_geom::Point::new(x0, y0),
                    seized_geom::Point::new(x0, y1 - height),
                    seized_geom::Point::new(x0 + width, y1 - height),
                ],
                closed: true,
                bulges: Vec::new(),
            }
        }
        _ => shape.clone(),
    }
}

/// Whether `o` is a device connection point (EDT-025).
pub fn is_device_connection_point(o: &Object) -> bool {
    o.class == function::CLASS
        && Function(o)
            .definition()
            .is_some_and(|d| d.report == ReportRole::DeviceConnectionPoint)
}

/// A device connection point's displayed DT entry split into its DT and its connection
/// point designation (EDT-023): `-H4:1` is DT `-H4` and designation `1`; `-H4` has none.
pub fn split_point_entry(text: &str) -> (&str, Option<&str>) {
    match text.split_once(':') {
        Some((dt, designation)) => (dt.trim(), Some(designation.trim())),
        None => (text.trim(), None),
    }
}

/// The DT a new box or mounting panel of `definition` at `at` of `page` gets: the page's
/// structure and the next free identifier with `letters`, unless the project names others,
/// as online numbering gives it (GED-080).
pub fn suggested_tag(
    doc: &Document,
    page: ObjectId,
    definition: &str,
    letters: &str,
    at: seized_geom::Point,
    c: &crate::device_tag::Completion,
) -> Result<Vec<(Block, String)>, String> {
    let page_obj = doc.get(page).ok_or("no such page")?;
    let scheme = c.structures.of(crate::device_structure::DeviceCategory::of(
        crate::function_definitions::library()
            .get(definition)
            .ok_or("no box definition")?,
    ));
    let mut tag: Vec<(Block, String)> = DEVICE_BLOCKS
        .iter()
        .filter(|b| **b != Block::Device)
        .map(|b| {
            let v = if scheme.uses(*b) {
                page_obj.text(b.key())
            } else {
                ""
            };
            (*b, v.to_string())
        })
        .collect();
    let place = crate::numbering::Placement {
        blocks: &tag,
        page: Some(page_obj),
        at: Some(at),
    };
    let identifier = c.online.identifier(definition, letters).to_string();
    let id =
        crate::numbering::device_identifier(doc, &place, definition, &identifier, &c.online, false)
            .unwrap_or_default();
    tag.push((Block::Device, id));
    Ok(tag)
}

/// The definition of a container (PRE-052), drawn as a symbol or as a box of any size.
pub const CONTAINER_BOX_KEY: &str = "process_engineering/container/container/container/container";

/// The definition a new device box takes.
pub const DEVICE_BOX_KEY: &str = "electrical_engineering/special_function_in_electrical_engineering/device_box/device_box/device_box";

/// A new device box (or PLC box, PLC-011: `definition`) on `page` with outline `shape`
/// (EDT-024, EDT-027): the page's
/// structure (the blocks its device structure uses, ADR-0023) and the next free `A` device
/// identifier, drawn dash-dotted.
pub fn new_device_box(
    doc: &Document,
    page: ObjectId,
    definition: &str,
    shape: Shape,
    c: &crate::device_tag::Completion,
) -> Result<(ObjectId, Vec<crate::command::Change>), String> {
    let b = shape.bounds();
    // The box's upper left corner, where it counts as being (EDT-022).
    let at = seized_geom::Point::new(b.min.x, b.max.y);
    let tag = suggested_tag(doc, page, definition, "A", at, c)?;
    let (id, mut changes) = function::create(doc, page, definition, &tag, c)?;
    if let Some(crate::command::Change::Insert(o)) = changes.first_mut() {
        dress(o, shape);
    }
    Ok((id, changes))
}

/// A new container on `page` drawn as a box of outline `shape` (PRE-052), with the identifier
/// letters of the container symbol.
pub fn new_container(
    doc: &Document,
    page: ObjectId,
    shape: Shape,
    c: &crate::device_tag::Completion,
) -> Result<(ObjectId, Vec<crate::command::Change>), String> {
    let letters = crate::project_symbols::for_definition(doc, CONTAINER_BOX_KEY)
        .map_or_else(|| "B".to_string(), |(_, s)| s.letters().to_string());
    let b = shape.bounds();
    let at = seized_geom::Point::new(b.min.x, b.max.y);
    let tag = suggested_tag(doc, page, CONTAINER_BOX_KEY, &letters, at, c)?;
    let (id, mut changes) = function::create(doc, page, CONTAINER_BOX_KEY, &tag, c)?;
    if let Some(crate::command::Change::Insert(o)) = changes.first_mut() {
        o.props.insert_raw(
            crate::graphics::GEOMETRY_KEY,
            0,
            crate::value::Value::Shape(shape),
        );
    }
    Ok((id, changes))
}

/// A new structure box on `page` with outline `shape` (EDT-029); its identifiers follow in
/// its dialog.
pub fn new_structure_box(page: ObjectId, shape: Shape) -> (ObjectId, crate::command::Change) {
    let mut o = Object::new(STRUCTURE_BOX_CLASS);
    o.parent = Some(page);
    dress(&mut o, shape);
    (o.id, crate::command::Change::Insert(o))
}

/// A box's outline, dash-dotted like boxes are drawn (EDT-028).
/// The changes placing unplaced box `id` on `page` with outline `shape` (PLC-012): it keeps
/// its data and DT and takes the outline and line type of a drawn box.
pub fn place_existing(
    doc: &Document,
    id: ObjectId,
    page: ObjectId,
    shape: Shape,
) -> Result<Vec<crate::command::Change>, String> {
    use crate::command::Change;
    let o = doc.get(id).ok_or("the box no longer exists")?;
    // ADR-0266: a wire harness or cable unit definition is drawn as a box too.
    if !is_device_box(o) && crate::harness::definition_kind(o).is_none() {
        return Err("Only boxes are drawn".into());
    }
    if Function(o).is_placed(doc) {
        return Err("The box is placed already".into());
    }
    let mut dressed = Object::new(function::CLASS);
    dress(&mut dressed, shape);
    let mut changes = vec![Change::SetParent {
        id,
        parent: Some(page),
    }];
    changes.extend(dressed.props.iter().map(|(k, slot, v)| Change::SetProp {
        id,
        key: k.to_string(),
        slot,
        value: Some(v.clone()),
    }));
    Ok(changes)
}

fn dress(o: &mut Object, shape: Shape) {
    use crate::format::Choice;
    o.props.insert_raw(
        crate::graphics::GEOMETRY_KEY,
        0,
        crate::value::Value::Shape(shape),
    );
    o.props.insert_raw(
        crate::format::LINE_TYPE_KEY,
        0,
        crate::value::Value::Int(crate::format::LineType::DashDot.code()),
    );
}

/// The structure blocks a structure box sets (empty where it sets none).
pub fn structure_blocks(o: &Object) -> Vec<(Block, String)> {
    DEVICE_BLOCKS
        .iter()
        .filter(|b| **b != Block::Device)
        .map(|b| (*b, o.text(b.key()).to_string()))
        .collect()
}

/// The full DT a DT-less component inside device box `b` takes (EDT-021): the box's.
pub fn box_dt(b: &Object) -> Vec<(Block, String)> {
    blocks_of(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Change, Session};
    use crate::value::Value;
    use seized_geom::pt;

    const BOX: &str = DEVICE_BOX_KEY;

    fn session() -> (Session, ObjectId) {
        let mut s = Session::new(Document::new(), crate::props::PropertyRegistry::standard());
        let page = Object::new(crate::props::class::PAGE);
        let id = page.id;
        s.commit("page", vec![Change::Insert(page)]).unwrap();
        (s, id)
    }

    fn element(
        s: &mut Session,
        page: ObjectId,
        class: &str,
        shape: Shape,
        props: &[(&str, &str)],
    ) -> ObjectId {
        let mut o = Object::new(class);
        o.parent = Some(page);
        o.props
            .insert_raw(crate::graphics::GEOMETRY_KEY, 0, Value::Shape(shape));
        for (k, v) in props {
            o.props.insert_raw(k, 0, Value::Text((*v).into()));
        }
        let id = o.id;
        s.commit("element", vec![Change::Insert(o)]).unwrap();
        id
    }

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Shape {
        Shape::Rectangle {
            corner: pt(x, y),
            width: w,
            height: h,
            angle: 0.0,
        }
    }

    #[test]
    fn the_box_definition_key_exists() {
        let def = crate::function_definitions::library().get(BOX).unwrap();
        assert_eq!(def.report, ReportRole::DeviceBox);
    }

    #[test]
    fn contexts_come_from_the_boxes_around_the_insertion_point() {
        // EDT-020 acceptance: a box -A1 containing terminal strip -X1 yields -A1-X1 (the
        // prefix); EDT-028: a structure box sets the identifiers inside it.
        let (mut s, page) = session();
        let outer = element(
            &mut s,
            page,
            STRUCTURE_BOX_CLASS,
            rect(0.0, 0.0, 200.0, 200.0),
            &[("location_designation", "S1")],
        );
        let device = element(
            &mut s,
            page,
            function::CLASS,
            rect(50.0, 50.0, 100.0, 100.0),
            &[(function::DEFINITION_KEY, BOX), ("device_identifier", "A1")],
        );
        let inner = element(
            &mut s,
            page,
            function::CLASS,
            Shape::Point {
                at: pt(100.0, 100.0),
            },
            &[],
        );
        let outside = element(
            &mut s,
            page,
            function::CLASS,
            Shape::Point {
                at: pt(300.0, 100.0),
            },
            &[],
        );
        let doc = &s.doc;
        assert!(is_device_box(doc.get(device).unwrap()));
        assert_eq!(
            anchor(doc.get(device).unwrap()),
            Some(pt(50.0, 150.0)),
            "upper left"
        );
        let c = context(doc, doc.get(inner).unwrap(), &Default::default());
        assert_eq!(c.prefix, "A1");
        let c = context(doc, doc.get(device).unwrap(), &Default::default());
        assert_eq!(
            c.block(Block::LocationDesignation),
            "S1",
            "the box in the structure box"
        );
        assert_eq!(c.prefix, "", "a box is not in itself");
        let c = context(doc, doc.get(outside).unwrap(), &Default::default());
        assert_eq!(
            (c.prefix.as_str(), c.block(Block::LocationDesignation)),
            ("", "")
        );
        assert_eq!(
            device_box(doc, doc.get(inner).unwrap()).map(|b| b.id),
            Some(device)
        );
        let _ = outer;
        // A polygon's insertion point is its leftmost vertex.
        let poly = Object::new(STRUCTURE_BOX_CLASS);
        let mut poly = poly;
        poly.props.insert_raw(
            crate::graphics::GEOMETRY_KEY,
            0,
            Value::Shape(Shape::polyline(
                vec![
                    pt(10.0, 0.0),
                    pt(0.0, 5.0),
                    pt(0.0, 9.0),
                    pt(20.0, 20.0),
                    pt(30.0, 0.0),
                ],
                true,
            )),
        );
        assert_eq!(
            anchor(&poly),
            Some(pt(0.0, 9.0)),
            "leftmost, the topmost of two"
        );
    }

    fn moved(s: &mut Session, page: ObjectId, id: ObjectId, shape: Shape) {
        let c = crate::device_tag::Completion::default();
        let before = crate::adoption::snapshot(&s.doc, page, &c);
        s.commit_edit_then(
            "move",
            crate::command::Edit {
                user: vec![Change::set(
                    id,
                    crate::graphics::GEOMETRY_KEY,
                    Value::Shape(shape),
                )],
                system: Vec::new(),
            },
            |doc| crate::adoption::refresh(doc, &before, &c),
        )
        .unwrap();
    }

    fn full(s: &Session, id: ObjectId) -> String {
        crate::device_tag::full(
            &blocks_of(s.doc.get(id).unwrap()),
            &crate::identifier::Syntax::default(),
        )
    }

    #[test]
    fn components_follow_the_device_box_they_are_moved_into() {
        // EDT-021 acceptance: a DT-less symbol moved into box -U1 shows -U1 as full DT;
        // pulled out it is DT-less again. EDT-022: lamp -U1-H2 moved into -U1 becomes
        // -U1-U1-H2; moved out it is -U1-H2 again.
        let (mut s, page) = session();
        let u1 = element(
            &mut s,
            page,
            function::CLASS,
            rect(50.0, 50.0, 100.0, 100.0),
            &[(function::DEFINITION_KEY, BOX), ("device_identifier", "U1")],
        );
        let point = |x: f64| Shape::Point { at: pt(x, 100.0) };
        let lamp_def = crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| d.report == ReportRole::Device && d.point_count() == Some(2))
            .unwrap()
            .key
            .clone();
        let dtless = element(
            &mut s,
            page,
            function::CLASS,
            point(300.0),
            &[(function::DEFINITION_KEY, &lamp_def)],
        );
        moved(&mut s, page, dtless, point(100.0));
        assert_eq!(full(&s, dtless), "-U1", "takes the box's DT");
        moved(&mut s, page, dtless, point(300.0));
        assert_eq!(full(&s, dtless), "", "DT-less outside");
        let lamp = element(
            &mut s,
            page,
            function::CLASS,
            point(300.0),
            &[
                (function::DEFINITION_KEY, &lamp_def),
                ("device_identifier", "U1-H2"),
            ],
        );
        moved(&mut s, page, lamp, point(120.0));
        assert_eq!(full(&s, lamp), "-U1-U1-H2", "nested");
        moved(&mut s, page, lamp, point(300.0));
        assert_eq!(full(&s, lamp), "-U1-H2", "restored");
        // Renaming the box renames what is nested in it.
        moved(&mut s, page, lamp, point(120.0));
        let c = crate::device_tag::Completion::default();
        let before = crate::adoption::snapshot(&s.doc, page, &c);
        s.commit_edit_then(
            "rename",
            crate::command::Edit {
                user: vec![Change::set(
                    u1,
                    "device_identifier",
                    Value::Text("U7".into()),
                )],
                system: Vec::new(),
            },
            |doc| crate::adoption::refresh(doc, &before, &c),
        )
        .unwrap();
        assert_eq!(full(&s, lamp), "-U7-U1-H2");
    }

    #[test]
    fn a_component_moved_into_a_structure_box_takes_its_identifiers() {
        // EDT-028 acceptance: moving a component into a structure box changes its full DT;
        // its displayed DT stays.
        let (mut s, page) = session();
        element(
            &mut s,
            page,
            STRUCTURE_BOX_CLASS,
            rect(0.0, 0.0, 100.0, 100.0),
            &[("location_designation", "S2")],
        );
        let k1 = element(
            &mut s,
            page,
            function::CLASS,
            Shape::Point {
                at: pt(200.0, 50.0),
            },
            &[("device_identifier", "K1")],
        );
        moved(&mut s, page, k1, Shape::Point { at: pt(50.0, 50.0) });
        assert_eq!(full(&s, k1), "+S2-K1");
        moved(
            &mut s,
            page,
            k1,
            Shape::Point {
                at: pt(200.0, 50.0),
            },
        );
        assert_eq!(full(&s, k1), "-K1");
    }

    #[test]
    fn a_device_connection_points_entry_holds_its_designation() {
        // EDT-023 acceptance: entering -H4:1 sets designation 1 and DT -H4.
        assert_eq!(split_point_entry("-H4:1"), ("-H4", Some("1")));
        assert_eq!(split_point_entry("-H4"), ("-H4", None));
        assert_eq!(split_point_entry(" -X2 : PE "), ("-X2", Some("PE")));
    }

    #[test]
    fn a_recessed_outline_leaves_the_label_corner_out() {
        // EDT-029: a 100 x 50 box with a 20 x 5 label: the outline steps around the corner.
        let r = rect(0.0, 0.0, 100.0, 50.0);
        let Shape::Polyline { points, closed, .. } = recessed(&r, 20.0, 5.0) else {
            panic!("a polyline")
        };
        assert!(closed);
        assert_eq!(
            points,
            [
                pt(20.0, 50.0),
                pt(100.0, 50.0),
                pt(100.0, 0.0),
                pt(0.0, 0.0),
                pt(0.0, 45.0),
                pt(20.0, 45.0)
            ]
        );
        assert_eq!(
            recessed(&r, 200.0, 5.0),
            r,
            "a label wider than the box: as it is"
        );
    }

    #[test]
    fn superior_devices_typed_without_a_sign_have_no_structure() {
        // PRJ-026: with the superior option for terminal strips on a page =Z1+A1, X3 stays X3
        // and -X3 is =Z1+A1-X3; both read back from what they display.
        use crate::device_structure::DeviceCategory;
        use crate::device_tag::{Completion, displayed, from_displayed};
        let (mut s, page) = session();
        s.commit(
            "page",
            vec![
                Change::set(
                    page,
                    Block::FunctionDesignation.key(),
                    Value::Text("Z1".into()),
                ),
                Change::set(
                    page,
                    Block::LocationDesignation.key(),
                    Value::Text("A1".into()),
                ),
            ],
        )
        .unwrap();
        let terminal = crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| d.report == ReportRole::Terminal)
            .unwrap()
            .key
            .clone();
        let t = element(
            &mut s,
            page,
            function::CLASS,
            Shape::Point { at: pt(10.0, 10.0) },
            &[(function::DEFINITION_KEY, terminal.as_str())],
        );
        let mut c = Completion::default();
        c.structures
            .set_superior(DeviceCategory::TerminalStrips, true);
        let o = s.doc.get(t).unwrap();
        let ctx = context(&s.doc, o, &c);
        let read = |typed: &str| {
            let blocks = from_displayed(typed, &ctx, &c.syntax, &c.dt).unwrap();
            let shown = displayed(&blocks, &ctx, &c.syntax, &c.dt);
            assert_eq!(
                from_displayed(&shown, &ctx, &c.syntax, &c.dt).unwrap(),
                blocks
            );
            (crate::device_tag::full(&blocks, &c.syntax), shown)
        };
        assert_eq!(read("X3"), ("-X3".into(), "X3".into()), "no structure");
        assert_eq!(read("-X3"), ("=Z1+A1-X3".into(), "-X3".into()));
        // Not for general devices, nor under extended reference identification.
        c.inheritance.extended = true;
        assert!(!context(&s.doc, o, &c).superior);
    }

    #[test]
    fn page_nesting_always_nesting_and_complete_dts() {
        // PRJ-033 acceptance, ADR-0025: motor =DD+EE-M1 on page =AB+OC is =AB.DD+OC.EE-M1
        // with page nesting and =DD+EE-M1 without; =.A2-F1 in a structure box =A.A1 is
        // =A.A1.A2-F1 when always nesting; a DT marked > is complete. Every DT reads back
        // from what is displayed.
        use crate::device_tag::{Completion, displayed, from_displayed};
        let (fd, ld) = (Block::FunctionDesignation, Block::LocationDesignation);
        let (mut s, page) = session();
        s.commit(
            "page",
            vec![
                Change::set(page, fd.key(), Value::Text("AB".into())),
                Change::set(page, ld.key(), Value::Text("OC".into())),
            ],
        )
        .unwrap();
        let motor = element(
            &mut s,
            page,
            function::CLASS,
            Shape::Point {
                at: pt(500.0, 500.0),
            },
            &[],
        );
        element(
            &mut s,
            page,
            STRUCTURE_BOX_CLASS,
            rect(0.0, 0.0, 100.0, 100.0),
            &[(fd.key(), "A.A1")],
        );
        let fuse = element(
            &mut s,
            page,
            function::CLASS,
            Shape::Point { at: pt(50.0, 50.0) },
            &[],
        );
        let full = |id: ObjectId, typed: &str, c: &Completion| {
            let o = s.doc.get(id).unwrap();
            let ctx = context(&s.doc, o, c);
            let blocks = from_displayed(typed, &ctx, &c.syntax, &c.dt).unwrap();
            let shown = displayed(&blocks, &ctx, &c.syntax, &c.dt);
            assert_eq!(
                from_displayed(&shown, &ctx, &c.syntax, &c.dt).unwrap(),
                blocks,
                "{typed} shown as {shown} reads back"
            );
            (crate::device_tag::full(&blocks, &c.syntax), shown)
        };
        let mut c = Completion::default();
        assert_eq!(full(motor, "=DD+EE-M1", &c).0, "=DD+EE-M1");
        c.inheritance.page_nesting = true;
        assert_eq!(
            full(motor, "=DD+EE-M1", &c),
            ("=AB.DD+OC.EE-M1".into(), "=DD+EE-M1".into())
        );
        assert_eq!(
            full(motor, ">=DD+EE-M1", &c),
            ("=DD+EE-M1".into(), ">=DD+EE-M1".into()),
            "complete"
        );
        assert_eq!(full(motor, "-M1", &c).0, "=AB+OC-M1");
        // The structure box: replacing, then nesting.
        let mut c = Completion::default();
        assert_eq!(
            full(fuse, "=.A2-F1", &c).0,
            "=.A2+OC-F1",
            "replaces the box's"
        );
        c.inheritance.always_nest = true;
        assert_eq!(
            full(fuse, "=.A2-F1", &c),
            ("=A.A1.A2+OC-F1".into(), "=A2-F1".into())
        );
        assert_eq!(full(fuse, "=A2-F1", &c).0, "=A.A1.A2+OC-F1");
        // A component with no function designation where the box gives one: complete.
        let o = s.doc.get(fuse).unwrap();
        let ctx = context(&s.doc, o, &c);
        let bare = vec![
            (Block::FunctionalAssignment, String::new()),
            (fd, String::new()),
            (Block::InstallationSite, String::new()),
            (ld, "OC".to_string()),
            (Block::UserDefined, String::new()),
            (Block::Device, "F1".to_string()),
        ];
        let shown = displayed(&bare, &ctx, &c.syntax, &c.dt);
        assert_eq!(shown, ">+OC-F1");
        assert_eq!(
            from_displayed(&shown, &ctx, &c.syntax, &c.dt).unwrap(),
            bare
        );
    }

    #[test]
    fn extended_reference_identification_and_the_product_aspect() {
        // PRJ-032, ADR-0024: with extended reference identification the page =A1 gives the
        // fuse no structure; with the product aspect structuring, the structure box -K01
        // around it makes its -F3 the product aspect's part: -K01-F3.
        use crate::device_tag::{Completion, from_displayed};
        let (mut s, page) = session();
        s.commit(
            "page",
            vec![Change::set(
                page,
                Block::FunctionDesignation.key(),
                Value::Text("A1".into()),
            )],
        )
        .unwrap();
        element(
            &mut s,
            page,
            STRUCTURE_BOX_CLASS,
            rect(0.0, 0.0, 100.0, 100.0),
            &[(Block::Device.key(), "K01")],
        );
        let fuse = element(
            &mut s,
            page,
            function::CLASS,
            Shape::Point { at: pt(50.0, 50.0) },
            &[],
        );
        let full = |c: &Completion| {
            let o = s.doc.get(fuse).unwrap();
            from_displayed("-F3", &context(&s.doc, o, c), &c.syntax, &c.dt).unwrap()
        };
        let pick = |blocks: Vec<(Block, String)>, b: Block| {
            blocks.into_iter().find(|(k, _)| *k == b).unwrap().1
        };
        let plain = Completion::default();
        assert_eq!(
            pick(full(&plain), Block::FunctionDesignation),
            "A1",
            "the page's"
        );
        assert_eq!(pick(full(&plain), Block::Device), "F3", "no product aspect");
        let mut extended = Completion::default();
        extended.inheritance.extended = true;
        assert_eq!(
            pick(full(&extended), Block::FunctionDesignation),
            "",
            "not the page's"
        );
        assert_eq!(pick(full(&extended), Block::Device), "F3");
        extended.inheritance.product_aspect = true;
        assert_eq!(
            pick(full(&extended), Block::Device),
            "K01-F3",
            "under the product aspect"
        );
    }

    #[test]
    fn nesting_settings_decide_what_boxes_pass_on() {
        // PRJ-033 acceptance (structure boxes): F3 inside =A4+O4 inside =A3+O3 inside
        // =A2+O2 is =A2.A3.A4+O2.O3.O4-F3 with nesting on, =A4+O4-F3 with it off. General
        // devices in a device box: off, H1 in U1 keeps -H1.
        let (mut s, page) = session();
        for (k, (a, o)) in [("A2", "O2"), ("A3", "O3"), ("A4", "O4")]
            .iter()
            .enumerate()
        {
            let m = 10.0 * k as f64;
            element(
                &mut s,
                page,
                STRUCTURE_BOX_CLASS,
                rect(m, m, 200.0 - 2.0 * m, 200.0 - 2.0 * m),
                &[("function_designation", a), ("location_designation", o)],
            );
        }
        let f3 = element(
            &mut s,
            page,
            function::CLASS,
            Shape::Point {
                at: pt(100.0, 100.0),
            },
            &[],
        );
        let syntax = crate::identifier::Syntax::default();
        let dt = crate::device_tag::DtSettings::default();
        let full_of = |inh: &Inheritance| {
            let ctx = context(
                &s.doc,
                s.doc.get(f3).unwrap(),
                &crate::device_tag::Completion {
                    inheritance: *inh,
                    ..Default::default()
                },
            );
            crate::device_tag::full(
                &crate::device_tag::from_displayed("-F3", &ctx, &syntax, &dt).unwrap(),
                &syntax,
            )
        };
        let on = Inheritance {
            structure_boxes: true,
            ..Default::default()
        };
        assert_eq!(full_of(&on), "=A2.A3.A4+O2.O3.O4-F3");
        assert_eq!(full_of(&Inheritance::default()), "=A4+O4-F3");
        element(
            &mut s,
            page,
            function::CLASS,
            rect(300.0, 0.0, 100.0, 100.0),
            &[(function::DEFINITION_KEY, BOX), ("device_identifier", "U1")],
        );
        let h1 = element(
            &mut s,
            page,
            function::CLASS,
            Shape::Point {
                at: pt(350.0, 50.0),
            },
            &[],
        );
        let off = Inheritance {
            general: false,
            ..Default::default()
        };
        let ctx = context(
            &s.doc,
            s.doc.get(h1).unwrap(),
            &crate::device_tag::Completion {
                inheritance: off,
                ..Default::default()
            },
        );
        assert_eq!(ctx.prefix, "");
        let ctx = context(&s.doc, s.doc.get(h1).unwrap(), &Default::default());
        assert_eq!(ctx.prefix, "U1");
    }
}
