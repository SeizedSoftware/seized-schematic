//! Components: placed functions (T3.5; spec DEV-022, DEV-025, FUN-005; ADR-0018).
//!
//! A component is a function on a page drawn by a symbol of the project's symbol copies.
//! It is page content like any element: its geometry is its insertion point, so selecting,
//! moving, copying and deleting work as for graphics. It names its symbol by library,
//! number and variant.

use crate::command::Change;
use crate::function::{self, Function};
use crate::graphics::GEOMETRY_KEY;
use crate::identifier::{Block, DEVICE_BLOCKS};
use crate::object::{Document, Object, ObjectId};
use crate::symbol::{POINT_DESIGNATION, PlacedPoint, Symbol, Variant, VariantName};
use crate::value::Value;
use seized_geom::{Point, Shape, Transform};
use std::rc::Rc;

pub const LIBRARY_KEY: &str = "symbol_library";
pub const NUMBER_KEY: &str = "symbol_number";
pub const VARIANT_KEY: &str = "symbol_variant";

/// What a component names: its symbol's library, number and variant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolRef {
    pub library: String,
    pub number: u32,
    pub variant: VariantName,
}

impl SymbolRef {
    pub fn of(o: &Object) -> Option<SymbolRef> {
        let number = match o.get(NUMBER_KEY) {
            Some(Value::Int(n)) => u32::try_from(*n).ok()?,
            _ => return None,
        };
        Some(SymbolRef {
            library: o.text(LIBRARY_KEY).to_string(),
            number,
            variant: VariantName::parse(o.text(VARIANT_KEY)).unwrap_or(VariantName::A),
        })
    }
}

/// The project's copy of symbol `number` of `library`, parsed once per content.
pub fn symbol(doc: &Document, library: &str, number: u32) -> Option<Rc<Symbol>> {
    let lib = doc
        .of_class(crate::project_symbols::LIBRARY_CLASS)
        .find(|o| o.text(crate::project_symbols::NAME_KEY) == library)?;
    let copy = doc
        .children(lib.id)
        .filter(|o| o.class == crate::project_symbols::SYMBOL_CLASS)
        .find(|o| matches!(o.get(crate::project_symbols::NUMBER_KEY), Some(Value::Int(n)) if *n == i64::from(number)))?;
    crate::project_symbols::parsed(copy)
}

/// The insertion point of a component.
pub fn insertion_point(o: &Object) -> Option<Point> {
    match crate::graphics::shape_of(o)? {
        Shape::Point { at } => Some(*at),
        _ => None,
    }
}

/// The insertion point of `o` if it is a component (keyboard jumps, GED-005).
pub fn insertion_point_of_component(o: &Object) -> Option<Point> {
    (o.class == function::CLASS)
        .then(|| insertion_point(o))
        .flatten()
}

/// The variant a component is drawn with: its own, or A when its symbol lacks it.
fn variant_name(symbol: &Symbol, r: &SymbolRef) -> Option<VariantName> {
    [r.variant, VariantName::A]
        .into_iter()
        .find(|v| symbol.variants.contains_key(v))
}

/// How a component's property arrangement is chosen (ADR-0019).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArrangementChoice {
    /// Its own, user-defined arrangement.
    Own,
    /// The named arrangement of the project.
    Named(String),
    /// The variant's placeholders, whatever is flagged default.
    DefaultSetting,
    /// Nothing chosen: the default of its variant, else the placeholders.
    Automatic,
}

/// What a component's arrangement shows and why (DEV-040, ADR-0019).
#[derive(Debug, Clone, PartialEq)]
pub struct Arrangements {
    /// What the component shows, relative to its insertion point.
    pub shown: crate::arrangement::Arrangement,
    pub choice: ArrangementChoice,
    /// The variant's placeholders: the "Default setting".
    pub placeholders: crate::arrangement::Arrangement,
    /// The symbol's own arrangements of the variant (ADR-0028), by name, except those a
    /// named arrangement of the project shadows.
    pub predefined: Vec<(String, crate::arrangement::Arrangement)>,
    /// The symbol and variant the component is drawn with.
    pub symbol: SymbolRef,
}

/// The property arrangement `o` shows: its own when made for its variant, else the named
/// one it chooses (the project's, else the symbol's) or its variant's default, else the
/// placeholders. Placeholder objects (ADR-0103), part placements and mounting panels
/// (ADR-0256) have no symbol but a fixed subject, 3D placements their function definition.
pub fn arrangements(doc: &Document, o: &Object) -> Option<Arrangements> {
    use crate::arrangement::Arrangement;
    use crate::project_arrangements as pa;
    if crate::placeholder::is(o) {
        return Some(crate::placeholder::arrangements(doc, o));
    }
    if o.class == crate::outline_page::POINT_CLASS {
        return Some(crate::outline_page::arrangements(doc, o));
    }
    if crate::drilling_frame::is(o) {
        return Some(crate::drilling_frame::arrangements(doc, o));
    }
    if crate::segment_graphics::is(o) {
        return Some(crate::segment_graphics::arrangements(doc, o));
    }
    if let Some(subject) = crate::panel_layout::arrangement_subject(o) {
        let default = crate::panel_layout::default_arrangement(o);
        return Some(resolve(doc, o, subject, default, Vec::new()));
    }
    if let Some(subject) = crate::placement3d::arrangement_subject(o) {
        let default = crate::placement3d::default_arrangement(doc, o);
        return Some(resolve(doc, o, subject, default, Vec::new()));
    }
    let r = SymbolRef::of(o)?;
    let s = symbol(doc, &r.library, r.number)?;
    let variant = variant_name(&s, &r)?;
    // ADR-0028: the variant's default arrangement, else its own placeholders.
    let placeholders = Arrangement::default_for(variant, s.placeholders(variant));
    let symbol = SymbolRef { variant, ..r };
    let project = pa::for_symbol(doc, &symbol);
    let predefined: Vec<(String, Arrangement)> = s
        .arrangements
        .iter()
        .filter(|a| a.variant == variant && !project.iter().any(|n| n.name == a.name))
        .map(|a| (a.name.clone(), Arrangement::default_for(variant, &a.texts)))
        .collect();
    Some(resolve(doc, o, symbol, placeholders, predefined))
}

/// What object `o`, bound to arrangement subject `symbol` (a symbol variant, or the fixed
/// one of placeholder objects, ADR-0103), shows: its own arrangement made for the variant,
/// else the predefined or named one it references, else the subject's default named one,
/// else `placeholders` (its "Default setting").
pub fn resolve(
    doc: &Document,
    o: &Object,
    symbol: SymbolRef,
    placeholders: crate::arrangement::Arrangement,
    predefined: Vec<(String, crate::arrangement::Arrangement)>,
) -> Arrangements {
    use crate::project_arrangements as pa;
    let reference = o.text(pa::REF_KEY);
    let (shown, choice) = if let Some(own) = crate::arrangement::own(o, symbol.variant) {
        (own, ArrangementChoice::Own)
    } else if let Some((name, a)) = predefined.iter().find(|(n, _)| n == reference) {
        (a.clone(), ArrangementChoice::Named(name.clone()))
    } else {
        let named = pa::chosen(doc, o, &symbol);
        let choice = match reference {
            crate::symbol::DEFAULT_SETTING => ArrangementChoice::DefaultSetting,
            name if named.as_ref().is_some_and(|n| n.name == name) => {
                ArrangementChoice::Named(name.to_string())
            }
            _ => ArrangementChoice::Automatic,
        };
        (
            named.map_or_else(|| placeholders.clone(), |n| n.arrangement()),
            choice,
        )
    };
    Arrangements {
        shown,
        choice,
        placeholders,
        predefined,
        symbol,
    }
}

/// The changes making `choice` component `o`'s arrangement; `own` is stored for
/// `ArrangementChoice::Own` (ADR-0019: a component has its own or a reference, not both).
pub fn choice_changes(
    o: &Object,
    choice: &ArrangementChoice,
    own: &crate::arrangement::Arrangement,
) -> Vec<Change> {
    use crate::project_arrangements as pa;
    let (data, reference) = match choice {
        ArrangementChoice::Own => (Some(Value::Text(own.to_text())), None),
        ArrangementChoice::Named(name) => (None, Some(Value::Text(name.clone()))),
        ArrangementChoice::DefaultSetting => (
            None,
            Some(Value::Text(crate::symbol::DEFAULT_SETTING.to_string())),
        ),
        ArrangementChoice::Automatic => (None, None),
    };
    [(crate::arrangement::KEY, data), (pa::REF_KEY, reference)]
        .into_iter()
        .filter(|(key, value)| o.get(key) != value.as_ref())
        .map(|(key, value)| Change::SetProp {
            id: o.id,
            key: key.into(),
            slot: 0,
            value,
        })
        .collect()
}

/// The changes moving placed property `index` of component `o` by `d` (DEV-040): the moved
/// text makes the arrangement the component's own.
pub fn move_placed(doc: &Document, o: &Object, index: usize, d: Point) -> Vec<Change> {
    let Some(mut a) = arrangements(doc, o).map(|a| a.shown) else {
        return Vec::new();
    };
    // ADR-0256: the texts of a turned part are arranged in its own directions.
    let d = match crate::panel_layout::text_frame(o) {
        Some((angle, _)) => seized_geom::Transform::rotate(-angle, Point::ORIGIN).apply(d),
        None => d,
    };
    let Some(p) = a.properties.get_mut(index) else {
        return Vec::new();
    };
    p.at = Point::new(p.at.x + d.x, p.at.y + d.y);
    choice_changes(o, &ArrangementChoice::Own, &a)
}

/// A component's variant moved to its insertion point.
pub fn placed_variant(doc: &Document, o: &Object) -> Option<(Rc<Symbol>, Variant)> {
    let r = SymbolRef::of(o)?;
    let s = symbol(doc, &r.library, r.number)?;
    let v = &s.variants[&variant_name(&s, &r)?];
    let at = insertion_point(o)?;
    let moved = v.transformed(&Transform::translate(at), (false, false));
    Some((s, moved))
}

/// The variant after `v` when the connection direction turns 90° counter-clockwise (Tab,
/// DEV-025): A→B→C→D→A and E→F→G→H→E; the special variants stay.
pub fn turned(v: VariantName) -> VariantName {
    use VariantName::*;
    match v {
        A => B,
        B => C,
        C => D,
        D => A,
        E => F,
        F => G,
        G => H,
        H => E,
        other => other,
    }
}

/// The next of `symbol`'s variants A–H after `v`, round (Ctrl and mouse movement while
/// placing, DEV-025).
pub fn next_variant(symbol: &Symbol, v: VariantName) -> VariantName {
    let letters = VariantName::LETTERS;
    let at = letters.iter().position(|l| *l == v).unwrap_or(0);
    (1..=letters.len())
        .map(|k| letters[(at + k) % letters.len()])
        .find(|l| symbol.variants.contains_key(l))
        .unwrap_or(v)
}

/// The variant a component takes when its symbol is turned or flipped by `t` (GED-014):
/// symbols turn in 90° steps and flip across horizontal or vertical axes by swapping
/// variants, A–D turned by 0°, 90°, 180°, 270° and E–H the same mirrored. `None` when `t`
/// turns by another angle or mirrors across a slanted axis. The contact-image and
/// connection-point variants stay.
pub fn variant_after(v: VariantName, t: &Transform) -> Option<VariantName> {
    use VariantName::*;
    let index = |v: VariantName| match v {
        A => Some((false, 0)),
        B => Some((false, 1)),
        C => Some((false, 2)),
        D => Some((false, 3)),
        E => Some((true, 0)),
        F => Some((true, 1)),
        G => Some((true, 2)),
        H => Some((true, 3)),
        _ => None,
    };
    let Some((mirrored, quarter)) = index(v) else {
        return Some(v);
    };
    let origin = Point::new(0.0, 0.0);
    // A variant as its turn and flip from A.
    let of = |m: bool, q: i32| {
        let mut x = Transform::rotate(0.0, origin);
        if m {
            x = x.then(Transform::mirror(origin, Point::new(0.0, 1.0)));
        }
        x.then(Transform::rotate(f64::from(q) * 90.0, origin))
    };
    // Where the variant's unit vectors end up after `t`, its scale taken out.
    let k = t.scale_factor();
    let units = [Point::new(1.0, 0.0), Point::new(0.0, 1.0)];
    let current = of(mirrored, quarter);
    let target: Vec<Point> = units
        .iter()
        .map(|u| {
            let p = t.apply_vector(current.apply_vector(*u));
            Point::new(p.x / k, p.y / k)
        })
        .collect();
    LETTERS_BY_TURN
        .iter()
        .find(|(_, m, q)| {
            let x = of(*m, *q);
            units
                .iter()
                .zip(&target)
                .all(|(u, w)| x.apply_vector(*u).distance(*w) < 1e-9)
        })
        .map(|(v, _, _)| *v)
}

const LETTERS_BY_TURN: [(VariantName, bool, i32); 8] = [
    (VariantName::A, false, 0),
    (VariantName::B, false, 1),
    (VariantName::C, false, 2),
    (VariantName::D, false, 3),
    (VariantName::E, true, 0),
    (VariantName::F, true, 1),
    (VariantName::G, true, 2),
    (VariantName::H, true, 3),
];

/// The slot of the function property a placed property `key` at `slot` shows: a symbol
/// point's designation or description is that of the function point it stands for
/// (`mapping`, FUN-009); none when it stands for none.
pub fn stored_slot(mapping: &[Option<usize>], key: &str, slot: u16) -> Option<u16> {
    if key == POINT_DESIGNATION || key == function::POINT_DESCRIPTION {
        mapping
            .get(usize::from(slot).checked_sub(1)?)
            .copied()
            .flatten()
            .and_then(|fp| u16::try_from(fp).ok())
    } else {
        Some(slot)
    }
}

/// Which function connection point each symbol connection point stands for (FUN-009): with
/// equal counts point n is point n; otherwise the function's symbol point assignments
/// (logic dialog) decide, and unassigned symbol points take the function point of the
/// same number. Index = symbol point − 1; value = function point (1-based), none past
/// the function's points.
pub fn point_mapping(f: Function<'_>, symbol_points: usize) -> Vec<Option<usize>> {
    let logic = f.logic();
    let assigned: Vec<(usize, u16)> = logic
        .iter()
        .enumerate()
        .filter_map(|(k, p)| p.symbol_point.map(|s| (k + 1, s)))
        .collect();
    (1..=symbol_points)
        .map(|s| {
            if logic.len() != symbol_points
                && let Some((fp, _)) = assigned.iter().find(|(_, sp)| usize::from(*sp) == s)
            {
                return Some(*fp);
            }
            (s <= logic.len()).then_some(s)
        })
        .collect()
}

/// Whether the assignment of function points to `symbol_points` symbol points is complete
/// (FUN-009): with more function points than the symbol has, each symbol point must be
/// assigned to exactly one function point, and none to a point the symbol lacks.
pub fn check_assignment(
    logic: &[crate::point_logic::PointLogic],
    symbol_points: usize,
) -> Result<(), String> {
    if logic.len() <= symbol_points {
        return Ok(());
    }
    for s in 1..=symbol_points {
        let n = logic
            .iter()
            .filter(|p| p.symbol_point.map(usize::from) == Some(s))
            .count();
        if n != 1 {
            return Err(format!(
                "Assign symbol connection point {s} to exactly one function connection point (Logic…)"
            ));
        }
    }
    if logic.iter().any(|p| {
        p.symbol_point
            .is_some_and(|s| usize::from(s) > symbol_points)
    }) {
        return Err(format!(
            "The symbol has only {symbol_points} connection points"
        ));
    }
    Ok(())
}

/// The connection points of the placed components of `page`, moved into place.
pub fn points_on(doc: &Document, page: ObjectId) -> Vec<(ObjectId, PlacedPoint)> {
    doc.children(page)
        .filter(|o| o.class == function::CLASS)
        .filter_map(|o| Some((o.id, placed_variant(doc, o)?.1)))
        .flat_map(|(id, v)| v.points.into_iter().map(move |p| (id, p)))
        .collect()
}

/// Whether placing variant `v` at `at` would put a connection point onto one of `page` with
/// the same direction (DEV-022: refused).
pub fn coincides(doc: &Document, page: ObjectId, v: &Variant, at: Point) -> bool {
    let existing = points_on(doc, page);
    v.points.iter().any(|p| {
        let q = Point::new(p.at.x + at.x, p.at.y + at.y);
        existing
            .iter()
            .any(|(_, e)| e.direction == p.direction && e.at.distance(q) < 1e-6)
    })
}

/// The DT proposed for a new component of `symbol` on `page` at `at` (DEV-030, NUM-020…026):
/// the page's structure and the next free identifier of the project's online numbering,
/// its identifier from the identifier set, else the letters the symbol's name starts with.
/// Nothing at all in the empty-field mode.
pub fn proposed_tag(
    doc: &Document,
    page: &Object,
    symbol: &Symbol,
    at: Point,
    c: &crate::device_tag::Completion,
) -> Vec<(Block, String)> {
    let definition = symbol.function.as_deref().unwrap_or("");
    // TRM-022: a terminal placed along a terminal in the DT search direction joins its strip
    // (its DT adopted, so none shows); otherwise it starts a strip of its own.
    if let Some(src) = crate::terminal::strip_along(doc, page.id, at, definition) {
        return crate::device_tag::blocks_of(src);
    }
    numbered_tag(doc, page, symbol, at, c)
}

/// The DT a new component of `symbol` gets from online numbering, adopting none (TRM-022:
/// Shift places a terminal in a strip of its own).
pub fn numbered_tag(
    doc: &Document,
    page: &Object,
    symbol: &Symbol,
    at: Point,
    c: &crate::device_tag::Completion,
) -> Vec<(Block, String)> {
    let mut tag: Vec<(Block, String)> = DEVICE_BLOCKS
        .iter()
        .filter(|b| **b != Block::Device)
        .map(|b| (*b, page.text(b.key()).to_string()))
        .collect();
    let letters = symbol.letters();
    let definition = symbol.function.as_deref().unwrap_or("");
    let place = crate::numbering::Placement {
        blocks: &tag,
        page: Some(page),
        at: Some(at),
    };
    let identifier = c.online.identifier(definition, letters).to_string();
    // NUM-023: without "number nested components" a component placed in a device box takes
    // the box's DT (EDT-021) rather than a number of its own.
    if let Some(b) = crate::boxes::device_box_at(doc, page.id, at) {
        // PLC-011: a PLC connection point placed in a PLC box is a point of that card.
        let plc_point = crate::function_definitions::library()
            .get(definition)
            .is_some_and(|d| d.report == crate::function_definitions::ReportRole::PlcPoint);
        if !c.online.nested || (plc_point && crate::plc::is_box(b)) {
            return crate::boxes::box_dt(b);
        }
    }
    match crate::numbering::device_identifier(
        doc,
        &place,
        definition,
        &identifier,
        &c.online,
        false,
    ) {
        Some(id) => tag.push((Block::Device, id)),
        // NUM-026: neither displayed nor full DT.
        None => tag = DEVICE_BLOCKS.iter().map(|b| (*b, String::new())).collect(),
    }
    tag
}

/// The DT proposed for a new device of `definition` created without placing it (NUM-026:
/// New in the device navigator): `structure` (empty on the project root) and the next free
/// identifier of online numbering, with the letters the project's symbol of the definition
/// would give it placed. Nothing at all in the empty-field mode.
pub fn proposed_unplaced(
    doc: &Document,
    structure: &[(Block, String)],
    definition: &str,
    c: &crate::device_tag::Completion,
) -> Vec<(Block, String)> {
    let mut tag: Vec<(Block, String)> = DEVICE_BLOCKS
        .iter()
        .filter(|b| **b != Block::Device)
        .map(|b| {
            let v = structure
                .iter()
                .find(|(k, _)| k == b)
                .map_or_else(String::new, |(_, v)| v.clone());
            (*b, v)
        })
        .collect();
    let place = crate::numbering::Placement {
        blocks: &tag,
        page: None,
        at: None,
    };
    let mut identifier = c.online.identifier(definition, "").to_string();
    if identifier.is_empty()
        && let Some((_, symbol)) = crate::project_symbols::for_definition(doc, definition)
    {
        identifier = symbol.letters().to_string();
    }
    match crate::numbering::device_identifier(
        doc,
        &place,
        definition,
        &identifier,
        &c.online,
        false,
    ) {
        Some(id) => tag.push((Block::Device, id)),
        None => tag = DEVICE_BLOCKS.iter().map(|b| (*b, String::new())).collect(),
    }
    tag
}

/// Place `symbol` of `library` as a new component on `page` at `at`: a new function of the
/// symbol's definition with the proposed DT, the first designation set of its definition,
/// and the symbol reference (FUN-005, DEV-030).
pub fn place(
    doc: &Document,
    page: ObjectId,
    library: &str,
    symbol: &Symbol,
    variant: VariantName,
    at: Point,
    c: &crate::device_tag::Completion,
) -> Result<(ObjectId, Vec<Change>), String> {
    let key = symbol
        .function
        .as_deref()
        .ok_or_else(|| format!("Symbol {} has no function definition", symbol.name))?;
    if symbol.prevent_placement {
        return Err(format!(
            "Symbol {} is locked against new placement",
            symbol.name
        ));
    }
    let page_obj = doc.get(page).ok_or("no such page")?;
    let v = symbol
        .variants
        .get(&variant)
        .ok_or_else(|| format!("Symbol {} has no variant {}", symbol.name, variant.label()))?;
    if coincides(doc, page, v, at) {
        return Err("A connection point would lie on another with the same direction".into());
    }
    // ADR-0023: only the blocks the category's device structure uses.
    let scheme = crate::function_definitions::library().get(key).map(|d| {
        c.structures
            .of(crate::device_structure::DeviceCategory::of(d))
    });
    let tag: Vec<(Block, String)> = proposed_tag(doc, page_obj, symbol, at, c)
        .into_iter()
        .map(|(b, v)| match scheme {
            Some(s) if !s.uses(b) => (b, String::new()),
            _ => (b, v),
        })
        .collect();
    let (id, mut changes) = function::create(doc, page, key, &tag, c)?;
    let Some(Change::Insert(o)) = changes.first_mut() else {
        unreachable!("create inserts the function first");
    };
    o.props
        .insert_raw(LIBRARY_KEY, 0, Value::Text(library.into()));
    o.props
        .insert_raw(NUMBER_KEY, 0, Value::Int(i64::from(symbol.number)));
    o.props
        .insert_raw(VARIANT_KEY, 0, Value::Text(variant.label().into()));
    o.props
        .insert_raw(GEOMETRY_KEY, 0, Value::Shape(Shape::Point { at }));
    // A function takes the representation type of the page it is placed on: graphical on
    // graphics pages (DEV-037), single-line and overview on theirs (EDT-018, EDT-009).
    let representation = match crate::page::PageRef(page_obj).page_type() {
        // CAB-043: so is a topology symbol on any page.
        _ if symbol.topology.is_some() => Some(function::Representation::Topology),
        crate::PageType::Graphics => Some(function::Representation::Graphical),
        crate::PageType::SchematicSingleLine => Some(function::Representation::SingleLine),
        crate::PageType::Overview => Some(function::Representation::Overview),
        // CAB-040: symbols placed on topology pages are topology functions.
        crate::PageType::Topology => Some(function::Representation::Topology),
        t => fluid_representation(t, o),
    };
    if let Some(r) = representation {
        o.props
            .insert_raw(function::REPRESENTATION_KEY, 0, Value::Int(r.code()));
        // FLU-024: a solenoid on a fluid schematic refers to its electrical coil only while
        // it is no main function; an overview function shows a device drawn elsewhere.
        if crate::trade::is_fluid_page(crate::page::PageRef(page_obj).page_type()) {
            o.props
                .insert_raw(function::MAIN_KEY, 0, Value::Bool(false));
        }
    }
    let f = Function(o);
    // CAB-043: a topology symbol says nothing about its function's connection points.
    if symbol.topology.is_none() && f.definition().and_then(|d| d.point_count()).is_none() {
        o.props.insert_raw(
            function::POINT_COUNT_KEY,
            0,
            Value::Int(symbol.point_count() as i64),
        );
    }
    // MD-018: the symbol's own connection point logic overrides its definition's.
    if !symbol.logic.is_empty() {
        let overrides = function::logic_changes(Function(o), &symbol.logic);
        for c in overrides {
            if let Change::SetProp {
                key,
                slot,
                value: Some(v),
                ..
            } = c
            {
                o.props.insert_raw(&key, slot, v);
            }
        }
    }
    // EDT-049: the symbol's block property formats.
    for (slot, v) in crate::block_format::from_symbol(symbol, o) {
        o.props.insert_raw(crate::block_format::FORMAT_KEY, slot, v);
    }
    let first_set = Function(o)
        .definition()
        .and_then(|d| c.online.designations(d).first().cloned())
        .unwrap_or_default();
    for (k, d) in first_set.iter().enumerate() {
        o.props
            .insert_raw(POINT_DESIGNATION, k as u16 + 1, Value::Text(d.clone()));
    }
    online_designation(doc, o, page_obj, at, &tag, c);
    Ok((id, changes))
}

/// NUM-023: a new terminal, pin or device or busbar connection point takes the next free
/// designation of its point group's format among the functions of its device, unless
/// protected (PE, N and SH terminals and pins); a new terminal of a strip with sort codes
/// takes the next sort code.
fn online_designation(
    doc: &Document,
    o: &mut Object,
    page: &Object,
    at: Point,
    tag: &[(Block, String)],
    c: &crate::device_tag::Completion,
) {
    use crate::function_definitions::ReportRole;
    let Some(role) = Function(o).definition().map(|d| d.report) else {
        return;
    };
    let Some(group_key) = crate::numbering::designation_group_of(role) else {
        return;
    };
    let protected = match role {
        ReportRole::Terminal => c.online.protect_terminals,
        ReportRole::Pin => c.online.protect_pins,
        _ => false,
    } && Function(o).logic().iter().any(|l| {
        matches!(
            l.potential,
            crate::point_logic::Potential::PE
                | crate::point_logic::Potential::N
                | crate::point_logic::Potential::SH
        )
    });
    let in_terminal_key = matches!(role, ReportRole::Terminal | ReportRole::Pin);
    let designation = |f: &Object| -> String {
        if in_terminal_key {
            f.text(crate::terminal::DESIGNATION_KEY).to_string()
        } else {
            f.props
                .get(POINT_DESIGNATION, 1)
                .and_then(Value::as_text)
                .unwrap_or("")
                .to_string()
        }
    };
    let siblings: Vec<&Object> = doc
        .of_class(function::CLASS)
        .filter(|f| {
            let blocks = crate::device_tag::blocks_of(f);
            Function(f).definition().map(|d| d.report) == Some(role)
                && blocks.len() == tag.len()
                && tag.iter().all(|b| blocks.contains(b))
        })
        .collect();
    let group = c.online.designation_group(group_key);
    if group.enabled && !protected && !tag.iter().all(|(_, v)| v.is_empty()) {
        let existing: Vec<String> = siblings.iter().map(|f| designation(f)).collect();
        let parts = crate::numbering::Parts {
            identifier: "",
            page: crate::page::PageRef(page).name(),
            column: &crate::plot_frame::column_at(doc, page, at.x),
            row: &crate::plot_frame::row_at(doc, page, at.y),
        };
        let d = group
            .format
            .next_free(&parts, existing.iter().map(String::as_str), true);
        if in_terminal_key {
            o.props
                .insert_raw(crate::terminal::DESIGNATION_KEY, 0, Value::Text(d));
        } else {
            o.props.insert_raw(POINT_DESIGNATION, 1, Value::Text(d));
        }
    }
    if role == ReportRole::Terminal && c.online.sort_codes {
        let highest = siblings
            .iter()
            .map(|f| crate::terminal::sort_code(f))
            .max()
            .unwrap_or(0);
        if highest > 0 {
            o.props.insert_raw(
                crate::terminal::SORT_KEY,
                0,
                Value::Text((highest + 1).to_string()),
            );
        }
    }
}

/// Place `symbol` at each of `ats` as one edit (DEV-022 multi-connect): every component
/// gets its own proposed DT, as if placed one after the other. Returns the new ids with
/// the changes.
pub fn place_many(
    doc: &Document,
    page: ObjectId,
    library: &str,
    symbol: &Symbol,
    variant: VariantName,
    ats: &[Point],
    c: &crate::device_tag::Completion,
) -> Result<(Vec<ObjectId>, Vec<Change>), String> {
    // Each placement sees the ones before it, so the next free counters differ.
    let mut scratch = doc.clone();
    let mut ids = Vec::with_capacity(ats.len());
    let mut changes = Vec::new();
    for at in ats {
        let (id, placed) = place(&scratch, page, library, symbol, variant, *at, c)?;
        for ch in &placed {
            if let Change::Insert(o) = ch {
                scratch.insert(o.clone());
            }
        }
        ids.push(id);
        changes.extend(placed);
    }
    Ok((ids, changes))
}

/// The graphical data of a placement: its insertion point, symbol and property texts; the
/// rest of a component's properties are its function's data.
pub const PLACEMENT_KEYS: [&str; 6] = [
    GEOMETRY_KEY,
    LIBRARY_KEY,
    NUMBER_KEY,
    VARIANT_KEY,
    crate::arrangement::KEY,
    crate::project_arrangements::REF_KEY,
];

/// The representation type function `o` takes on a fluid page of type `t` (FLU-015): an
/// electrical function on a fluid power schematic is a pair cross-reference; on a function
/// overview (fluid power), every function is of that type. None elsewhere.
fn fluid_representation(t: crate::PageType, o: &Object) -> Option<function::Representation> {
    match t {
        crate::PageType::FluidSchematic
            if crate::trade::of_definition(Function(o).definition_key())
                == crate::trade::Trade::ElectricalEngineering =>
        {
            Some(function::Representation::PairCrossReference)
        }
        crate::PageType::FluidFunctionOverview => {
            Some(function::Representation::FluidFunctionOverview)
        }
        _ => None,
    }
}

/// Places unplaced function `id` on `page` at `at` with `symbol` of `library` (FUN-029):
/// it moves onto the page with the symbol reference; all its function data stays.
pub fn place_existing(
    doc: &Document,
    page: ObjectId,
    id: ObjectId,
    library: &str,
    symbol: &Symbol,
    variant: VariantName,
    at: Point,
) -> Result<Vec<Change>, String> {
    let o = doc.get(id).ok_or("the function no longer exists")?;
    if o.class != function::CLASS || Function(o).is_placed(doc) {
        return Err("Only unplaced functions can be placed".into());
    }
    if symbol.prevent_placement {
        return Err(format!(
            "Symbol {} is locked against new placement",
            symbol.name
        ));
    }
    let v = symbol
        .variants
        .get(&variant)
        .ok_or_else(|| format!("Symbol {} has no variant {}", symbol.name, variant.label()))?;
    if coincides(doc, page, v, at) {
        return Err("A connection point would lie on another with the same direction".into());
    }
    let mut changes = vec![
        Change::SetParent {
            id,
            parent: Some(page),
        },
        Change::set(id, LIBRARY_KEY, Value::Text(library.into())),
        Change::set(id, NUMBER_KEY, Value::Int(i64::from(symbol.number))),
        Change::set(id, VARIANT_KEY, Value::Text(variant.label().into())),
        Change::set(id, GEOMETRY_KEY, Value::Shape(Shape::Point { at })),
    ];
    // FLU-001: placed on a single-line page it becomes single-line; a single-line function
    // placed on a multi-line page becomes multi-line.
    let page_type = doc.get(page).map(|p| crate::page::PageRef(p).page_type());
    let current = Function(o).representation();
    let representation = match page_type {
        _ if symbol.topology.is_some() => Some(function::Representation::Topology),
        Some(crate::PageType::SchematicSingleLine) => Some(function::Representation::SingleLine),
        // CAB-040: on a topology page, a topology function.
        Some(crate::PageType::Topology) => Some(function::Representation::Topology),
        Some(t) if fluid_representation(t, o).is_some() => fluid_representation(t, o),
        Some(crate::PageType::SchematicMultiLine)
            if current == function::Representation::SingleLine =>
        {
            Some(function::Representation::MultiLine)
        }
        _ => None,
    };
    if let Some(r) = representation.filter(|r| *r != current) {
        changes.push(Change::set(
            id,
            function::REPRESENTATION_KEY,
            Value::Int(r.code()),
        ));
    }
    // FUN-021: an unplaced device group comes along with its first function placed.
    changes.extend(crate::groups::place_device_group(doc, id, page));
    // EDT-049: the symbol's block property formats, where the function has none.
    changes.extend(
        crate::block_format::from_symbol(symbol, o)
            .into_iter()
            .map(|(slot, v)| Change::SetProp {
                id,
                key: crate::block_format::FORMAT_KEY.into(),
                slot,
                value: Some(v),
            }),
    );
    Ok(changes)
}

/// The changes assigning function `source` to component `target` (FUN-016). An unplaced
/// source takes over the component's placement (insertion point, symbol, property texts)
/// and the component's own function is deleted; a placed source's function data is copied
/// onto the component, the source unchanged. The source needs at least as many connection
/// points as the component's symbol.
///
/// DEV-065: a component whose main function manages its unplaced auxiliaries loses them
/// with its function, unless the source is of the same device. A managing source needs
/// nothing more: its auxiliaries share its DT, which the component takes.
pub fn assign(
    doc: &Document,
    source: ObjectId,
    target: ObjectId,
    c: &crate::device_tag::Completion,
) -> Result<Vec<Change>, String> {
    let mut changes = assign_function(doc, source, target)?;
    let (Some(s), Some(t)) = (doc.get(source), doc.get(target)) else {
        return Ok(changes);
    };
    crate::plc::transfer(doc, s, t, &mut changes, c);
    if crate::device_tag::blocks_of(s) != crate::device_tag::blocks_of(t) {
        changes.extend(
            function::with_managed_auxiliaries(doc, &[target], c)
                .into_iter()
                .filter(|id| *id != target && *id != source)
                .map(Change::Remove),
        );
    }
    Ok(changes)
}

fn assign_function(
    doc: &Document,
    source: ObjectId,
    target: ObjectId,
) -> Result<Vec<Change>, String> {
    let s = doc.get(source).ok_or("the function no longer exists")?;
    let t = doc.get(target).ok_or("the component no longer exists")?;
    if s.class != function::CLASS || t.class != function::CLASS || source == target {
        return Err("Assign a function to another component".into());
    }
    if !Function(t).is_placed(doc) {
        return Err("Assign to a placed component".into());
    }
    // DEV-064: a protected target is refused.
    if crate::protection::device(t) {
        return Err("The component is device-protected: assign to an unprotected one".into());
    }
    let r = SymbolRef::of(t).ok_or("the component has no symbol")?;
    let symbol_points = symbol(doc, &r.library, r.number).map_or(0, |s| s.point_count());
    if Function(s).point_count() < symbol_points {
        return Err(format!(
            "The function has {} connection points, the component {symbol_points}",
            Function(s).point_count()
        ));
    }
    if !Function(s).is_placed(doc) {
        let mut changes = vec![Change::SetParent {
            id: source,
            parent: t.parent,
        }];
        changes.extend(
            PLACEMENT_KEYS
                .iter()
                .filter_map(|k| t.get(k).cloned().map(|v| Change::set(source, k, v))),
        );
        changes.push(Change::Remove(target));
        return Ok(changes);
    }
    // A placed source: its function data, not its placement, onto the component.
    let mut changes: Vec<Change> = s
        .props
        .iter()
        .filter(|(k, _, _)| !PLACEMENT_KEYS.contains(k))
        .filter(|(k, slot, v)| t.props.get(k, *slot) != Some(*v))
        .map(|(k, slot, v)| Change::SetProp {
            id: target,
            key: k.to_string(),
            slot,
            value: Some(v.clone()),
        })
        .collect();
    changes.extend(
        t.props
            .iter()
            .filter(|(k, _, _)| !PLACEMENT_KEYS.contains(k))
            .filter(|(k, slot, _)| s.props.get(k, *slot).is_none())
            .map(|(k, slot, _)| Change::SetProp {
                id: target,
                key: k.to_string(),
                slot,
                value: None,
            }),
    );
    // DEV-064: a protected source passes everything, its protection too, and goes.
    if crate::protection::device(s) {
        changes.push(crate::protection::set_device(source, false));
        changes.push(Change::Remove(source));
    }
    Ok(changes)
}

/// The changes converting component `id` into plain graphics (GED-030): its symbol's
/// shapes as graphical elements and its fixed labels as texts, grouped, in its place; the
/// function goes with all its logic (no longer reported, never a device again).
pub fn to_graphic(doc: &Document, id: ObjectId) -> Result<Vec<Change>, String> {
    let o = doc.get(id).ok_or("the component no longer exists")?;
    let page = o
        .parent
        .filter(|_| Function(o).is_placed(doc))
        .ok_or("Only placed components convert")?;
    let (_, v) = placed_variant(doc, o).ok_or("the component has no symbol")?;
    let (members, mut changes) = variant_graphics(page, &v);
    if members.len() > 1 {
        let (_, g) = crate::groups::group(page, &members, None);
        changes.extend(g);
    }
    changes.push(Change::Remove(id));
    Ok(changes)
}

/// Variant `v`, already where it goes, as graphics on `page` (GED-030, GED-089): its shapes
/// as graphical elements and its fixed labels as texts, ungrouped.
pub fn variant_graphics(page: ObjectId, v: &Variant) -> (Vec<ObjectId>, Vec<Change>) {
    let mut changes = Vec::new();
    let mut members = Vec::new();
    for shape in &v.shapes {
        let (eid, c) = crate::graphics::new_element(page, shape.clone());
        members.push(eid);
        changes.push(c);
    }
    for label in &v.labels {
        let (tid, c) = crate::text::new_text(
            page,
            label.at,
            [
                (crate::text::CONTENT_KEY, Value::Text(label.text.clone())),
                (crate::text::SIZE_KEY, Value::Coord(label.size)),
                (crate::text::ALIGNMENT_KEY, Value::Int(label.align)),
            ],
        );
        members.push(tid);
        changes.push(c);
    }
    (members, changes)
}

/// The symbol a function placed on `page` with symbol `number` of `library` takes (FLU-001,
/// ADR-0107): its single-line counterpart on a single-line page, its multi-line one on a
/// multi-line page, where the project has one; else that symbol.
pub fn symbol_for_page(
    doc: &Document,
    page: ObjectId,
    library: &str,
    number: u32,
) -> (String, u32) {
    let wanted = match doc.get(page).map(|p| crate::page::PageRef(p).page_type()) {
        Some(crate::PageType::SchematicSingleLine) => Some(true),
        Some(crate::PageType::SchematicMultiLine) => Some(false),
        _ => None,
    };
    match wanted {
        Some(single) if crate::project_symbols::is_single_line(doc, library) != single => {
            crate::project_symbols::counterpart(doc, library, number)
                .unwrap_or_else(|| (library.to_string(), number))
        }
        _ => (library.to_string(), number),
    }
}

/// The changes swapping component `id` to its counterpart in the other representation
/// (FLU-002, ADR-0107): the counterpart symbol, the representation type with it; DT,
/// function data and designations stay. Refused without a counterpart.
pub fn swap_representation(doc: &Document, id: ObjectId) -> Result<Vec<Change>, String> {
    let o = doc.get(id).ok_or("the component no longer exists")?;
    let r = SymbolRef::of(o).ok_or("the function has no symbol")?;
    let (library, number) = crate::project_symbols::counterpart(doc, &r.library, r.number)
        .ok_or("The symbol has no counterpart of the other representation type")?;
    let representation = if crate::project_symbols::is_single_line(doc, &library) {
        function::Representation::SingleLine
    } else {
        function::Representation::MultiLine
    };
    let mut changes = swap_symbol(doc, id, &library, number, false)?;
    changes.push(Change::set(
        id,
        function::REPRESENTATION_KEY,
        Value::Int(representation.code()),
    ));
    Ok(changes)
}

/// The changes swapping component `id`'s symbol for symbol `number` of `library` (DEV-024,
/// FUN-011): the drawing changes, the DT stays; with `component` its function definition
/// becomes the symbol's too. The symbol may have no more connection points than the
/// function (any number for a definition with a variable count); the variant stays when
/// the symbol has it.
pub fn swap_symbol(
    doc: &Document,
    id: ObjectId,
    library: &str,
    number: u32,
    component: bool,
) -> Result<Vec<Change>, String> {
    let o = doc.get(id).ok_or("the component no longer exists")?;
    let r = SymbolRef::of(o).ok_or("the function has no symbol")?;
    let s = symbol(doc, library, number)
        .ok_or_else(|| format!("Symbol {number} of {library} is not in the project"))?;
    if s.connection.is_some() {
        // ADR-0042: connection symbols carry no function.
        return Err(format!(
            "{} is a connection symbol, not a component",
            s.name
        ));
    }
    let f = Function(o);
    // CAB-043: a function of a schematic would lose its connection points.
    if s.topology.is_some() && f.representation() != function::Representation::Topology {
        return Err(format!("{} is a topology symbol", s.name));
    }
    let variable = f.definition().is_some_and(|d| d.point_count().is_none());
    if !component && !variable && s.point_count() > f.point_count() {
        return Err(format!(
            "Symbol {} has {} connection points, the function {}",
            s.name,
            s.point_count(),
            f.point_count()
        ));
    }
    let variant = if s.variants.contains_key(&r.variant) {
        r.variant
    } else {
        VariantName::A
    };
    let mut changes = vec![
        Change::set(id, LIBRARY_KEY, Value::Text(library.into())),
        Change::set(id, NUMBER_KEY, Value::Int(i64::from(number))),
        Change::set(id, VARIANT_KEY, Value::Text(variant.label().into())),
    ];
    if component && let Some(key) = s.function.as_deref() {
        changes.extend(function::swap_definition(f, key, false)?);
        changes.extend(crate::trade::on_new_definition(doc, f.0, key));
    }
    Ok(changes)
}

/// The changes returning the placements of `ids` (FUN-055): each placed function that can
/// exist unplaced (not graphical or external, DEV-037) moves under `root` without its
/// graphical data, keeping its function data and representation type, and a PLC point the
/// plug and channel designations it adopted (FUN-032); others stay.
pub fn unplace(doc: &Document, root: ObjectId, ids: &[ObjectId]) -> Vec<Change> {
    ids.iter()
        .filter_map(|id| doc.get(*id))
        .filter(|o| o.class == function::CLASS && Function(o).can_unplace(doc))
        .flat_map(|o| {
            // FUN-032: what a PLC point adopted where it was stays on it.
            let mut c = crate::plc::keep_designations(
                doc,
                &[o.id],
                &crate::device_tag::Completion::default(),
            );
            c.push(Change::SetParent {
                id: o.id,
                parent: Some(root),
            });
            c.extend(
                PLACEMENT_KEYS
                    .iter()
                    .filter(|k| o.get(k).is_some())
                    .map(|k| Change::SetProp {
                        id: o.id,
                        key: (*k).into(),
                        slot: 0,
                        value: None,
                    }),
            );
            c
        })
        .collect()
}

/// Unplaced copies under `root` of the functions among `objects` (FUN-031: what is pasted
/// into the device navigator): placement properties left behind, full DT kept less the
/// blocks the device structures of `c` do not use (PRJ-034, ADR-0022, ADR-0023). Each
/// copied function's id with its copy's, and the changes inserting them.
pub fn unplaced_copies(
    objects: &[Object],
    root: ObjectId,
    c: &crate::device_tag::Completion,
) -> (Vec<(ObjectId, ObjectId)>, Vec<Change>) {
    objects
        .iter()
        .filter(|o| o.class == function::CLASS)
        .map(|o| {
            let mut copy = o.clone();
            copy.id = ObjectId::new();
            copy.parent = Some(root);
            crate::protection::strip_for_copy(&mut copy);
            for k in PLACEMENT_KEYS {
                copy.props.remove(k, 0);
            }
            crate::adoption::drop_unused(&mut copy, c);
            ((o.id, copy.id), Change::Insert(copy))
        })
        .unzip()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identifier::Syntax;
    use crate::symbol_starter;

    fn project() -> (Document, ObjectId) {
        project_with(&symbol_starter::library())
    }

    #[test]
    fn a_device_made_in_the_navigator_gets_a_proposed_dt() {
        // NUM-026: New on a structure level proposes its identifiers and the next free
        // identifier; on the project root, no structure; in the empty-field mode nothing.
        let (doc, _) = project();
        let coil = symbol_starter::library().symbols[&1]
            .function
            .clone()
            .unwrap();
        let mut c = crate::device_tag::Completion::default();
        let tag = proposed_unplaced(
            &doc,
            &[(Block::LocationDesignation, "S1".into())],
            &coil,
            &c,
        );
        let value = |b: Block| {
            tag.iter()
                .find(|(k, _)| *k == b)
                .map(|(_, v)| v.clone())
                .unwrap_or_default()
        };
        assert_eq!(value(Block::LocationDesignation), "S1");
        assert_eq!(
            value(Block::Device),
            "K1",
            "the letters of the coil's symbol"
        );
        // A power contactor's coil has no symbol of its own: the general coil's letters.
        let power = crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| {
                !d.general
                    && d.key != coil
                    && d.key.rsplit_once('/').map(|(g, _)| g)
                        == coil.rsplit_once('/').map(|(g, _)| g)
            })
            .unwrap();
        assert!(crate::project_symbols::showing(&doc, &power.key).is_none());
        let tag = proposed_unplaced(&doc, &[], &power.key, &c);
        assert!(tag.contains(&(Block::Device, "K1".into())), "{tag:?}");
        let root = proposed_unplaced(&doc, &[], &coil, &c);
        assert!(
            root.iter()
                .all(|(b, v)| *b == Block::Device || v.is_empty())
        );
        c.online.new_mode = crate::numbering::NewMode::Empty;
        let empty = proposed_unplaced(
            &doc,
            &[(Block::LocationDesignation, "S1".into())],
            &coil,
            &c,
        );
        assert!(empty.iter().all(|(_, v)| v.is_empty()));
    }

    /// A project holding library `lib` (named as the starter library) and one page.
    fn project_with(lib: &crate::symbol::SymbolLibrary) -> (Document, ObjectId) {
        let mut doc = Document::new();
        let root = Object::new(crate::props::class::PROJECT);
        let root_id = root.id;
        doc.insert(root);
        let (_, c) = crate::project_symbols::add(&doc, root_id, lib).unwrap();
        for ch in c {
            if let Change::Insert(o) = ch {
                doc.insert(o);
            }
        }
        let mut page = Object::new(crate::props::class::PAGE);
        page.parent = Some(root_id);
        page.props
            .insert_raw("location_designation", 0, Value::Text("S1".into()));
        let page_id = page.id;
        doc.insert(page);
        (doc, page_id)
    }

    fn place_at(
        doc: &mut Document,
        page: ObjectId,
        number: u32,
        x: f64,
    ) -> Result<ObjectId, String> {
        let s = symbol(doc, symbol_starter::NAME, number).unwrap();
        let (id, changes) = place(
            doc,
            page,
            symbol_starter::NAME,
            &s,
            VariantName::A,
            Point::new(x, 100.0),
            &Default::default(),
        )?;
        for c in changes {
            if let Change::Insert(o) = c {
                doc.insert(o);
            }
        }
        Ok(id)
    }

    #[test]
    fn placing_a_symbol_makes_a_device_with_a_proposed_dt() {
        // DEV-030 acceptance: a placed contact is a device with a proposed DT.
        let (mut doc, page) = project();
        let coil = place_at(&mut doc, page, 1, 20.0).unwrap();
        let contact = place_at(&mut doc, page, 4, 40.0).unwrap();
        let s = Syntax::default();
        let second = place_at(&mut doc, page, 1, 60.0).unwrap();
        let f = |id| Function(doc.get(id).unwrap());
        assert_eq!(f(coil).device_tag(&s), "+S1-K1");
        assert_eq!(f(contact).device_tag(&s), "+S1-SL1");
        assert!(f(coil).is_placed(&doc));
        assert_eq!(
            doc.get(coil).unwrap().props.get(POINT_DESIGNATION, 2),
            Some(&Value::Text("A2".into()))
        );
        assert_eq!(f(second).device_tag(&s), "+S1-K2");
        let devices = crate::function::devices(&doc, &Default::default());
        assert_eq!(devices.len(), 3);
        // Drawn at its insertion point.
        let (_, v) = placed_variant(&doc, doc.get(coil).unwrap()).unwrap();
        assert_eq!(v.points[1].at, Point::new(20.0, 92.0));
    }

    #[test]
    fn coinciding_connection_points_refuse_the_placement() {
        // DEV-022: same position and direction is refused.
        let (mut doc, page) = project();
        place_at(&mut doc, page, 4, 20.0).unwrap();
        assert!(place_at(&mut doc, page, 4, 20.0).is_err());
        assert!(place_at(&mut doc, page, 4, 24.0).is_ok());
    }

    #[test]
    fn tab_turns_the_variant_counter_clockwise() {
        // DEV-025 acceptance: Tab turns the orientation by 90° counter-clockwise.
        let lib = symbol_starter::library();
        let s = &lib.symbols[&4];
        let a = &s.variants[&VariantName::A];
        let b = &s.variants[&turned(VariantName::A)];
        let rotated = a.transformed(
            &Transform::rotate(90.0, Point::new(0.0, 0.0)),
            (false, false),
        );
        assert_eq!(b.points, rotated.points);
        assert_eq!(turned(VariantName::D), VariantName::A);
        assert_eq!(next_variant(s, VariantName::H), VariantName::A);
        let mut only_ac = s.clone();
        only_ac
            .variants
            .retain(|k, _| matches!(k, VariantName::A | VariantName::C));
        assert_eq!(next_variant(&only_ac, VariantName::A), VariantName::C);
        assert_eq!(turned(VariantName::H), VariantName::E);
    }

    #[test]
    fn turning_and_flipping_swap_variants() {
        // GED-014 acceptance: turned three times by 90°, a symbol takes B, C, D.
        let o = Point::new(5.0, 5.0);
        let quarter = Transform::rotate(90.0, o);
        let mut v = VariantName::A;
        let mut seen = vec![];
        for _ in 0..3 {
            v = variant_after(v, &quarter).unwrap();
            seen.push(v);
        }
        assert_eq!(seen, [VariantName::B, VariantName::C, VariantName::D]);
        // Flipping across a vertical axis gives E, across a horizontal one G.
        let vertical = Transform::mirror(o, Point::new(5.0, 9.0));
        let horizontal = Transform::mirror(o, Point::new(9.0, 5.0));
        assert_eq!(
            variant_after(VariantName::A, &vertical),
            Some(VariantName::E)
        );
        assert_eq!(
            variant_after(VariantName::A, &horizontal),
            Some(VariantName::G)
        );
        assert_eq!(
            variant_after(VariantName::E, &vertical),
            Some(VariantName::A)
        );
        // The variant follows its drawing: B flipped is the variant whose points match.
        let lib = symbol_starter::library();
        let s = &lib.symbols[&4];
        for v in VariantName::LETTERS {
            for t in [quarter, vertical, horizontal] {
                let after = variant_after(v, &t).unwrap();
                let moved = s.variants[&v].transformed(&t, (false, false));
                let expected = s.variants[&after].transformed(
                    &Transform::translate(t.apply(Point::new(0.0, 0.0))),
                    (false, false),
                );
                for (a, b) in moved.points.iter().zip(&expected.points) {
                    assert!(a.at.distance(b.at) < 1e-9, "{v:?} {after:?}");
                    assert_eq!(a.direction, b.direction);
                }
            }
        }
        // Other angles and slanted axes have no variant.
        assert_eq!(
            variant_after(VariantName::A, &Transform::rotate(45.0, o)),
            None
        );
        assert_eq!(
            variant_after(VariantName::ContactImage, &quarter),
            Some(VariantName::ContactImage)
        );
    }

    #[test]
    fn components_on_graphics_pages_are_graphical() {
        // DEV-037: placed on a graphics page, a function is graphical and no device.
        let (mut doc, _) = project();
        let mut g = Object::new(crate::props::class::PAGE);
        g.parent = doc
            .of_class(crate::props::class::PROJECT)
            .next()
            .map(|p| p.id);
        g.props
            .insert_raw("page_type", 0, Value::Text("graphics".into()));
        let gid = g.id;
        doc.insert(g);
        let id = place_at(&mut doc, gid, 1, 20.0).unwrap();
        let f = Function(doc.get(id).unwrap());
        assert_eq!(f.representation(), function::Representation::Graphical);
        assert!(function::devices(&doc, &Default::default()).is_empty());
    }

    #[test]
    fn a_two_point_symbol_on_a_change_over_function_needs_its_points_assigned() {
        // FUN-009 acceptance: a 2-point symbol for a 3-point change-over function; the
        // assignment is required, then the designations follow it.
        let (mut doc, page) = project();
        let id = place_at(&mut doc, page, 4, 20.0).unwrap();
        let co = "electrical_engineering/coils_contacts_and_protective_circuits/change_over_contact/change_over_contact_3_connection_points/change_over_contact_general";
        let o = doc.get(id).unwrap();
        for c in function::swap_definition(Function(o), co, false).unwrap() {
            if let Change::SetProp {
                id,
                key,
                slot,
                value,
            } = c
            {
                let o = doc.get_mut(id).unwrap();
                match value {
                    Some(v) => o.props.insert_raw(&key, slot, v),
                    None => o.props.remove(&key, slot),
                };
            }
        }
        let f = Function(doc.get(id).unwrap());
        let mut logic = f.logic();
        assert_eq!(logic.len(), 3);
        assert!(check_assignment(&logic, 2).is_err(), "assignment required");
        // Symbol point 1 is the common (function point 1), 2 the NO (function point 3).
        logic[0].symbol_point = Some(1);
        logic[2].symbol_point = Some(2);
        assert!(check_assignment(&logic, 2).is_ok());
        logic[1].symbol_point = Some(2);
        assert!(check_assignment(&logic, 2).is_err(), "twice");
        logic[1].symbol_point = None;
        for c in function::logic_changes(f, &logic) {
            if let Change::SetProp {
                id,
                key,
                slot,
                value,
            } = c
            {
                let o = doc.get_mut(id).unwrap();
                match value {
                    Some(v) => o.props.insert_raw(&key, slot, v),
                    None => o.props.remove(&key, slot),
                };
            }
        }
        let f = Function(doc.get(id).unwrap());
        assert_eq!(point_mapping(f, 2), vec![Some(1), Some(3)]);
        // Equal counts map straight through.
        let contact = place_at(&mut doc, page, 4, 40.0).unwrap();
        assert_eq!(
            point_mapping(Function(doc.get(contact).unwrap()), 2),
            vec![Some(1), Some(2)]
        );
    }

    #[test]
    fn locked_symbols_cannot_be_placed() {
        // DEV-023.
        let (doc, page) = project();
        let mut s = (*symbol(&doc, symbol_starter::NAME, 1).unwrap()).clone();
        s.prevent_placement = true;
        let r = place(
            &doc,
            page,
            symbol_starter::NAME,
            &s,
            VariantName::A,
            Point::new(0.0, 0.0),
            &Default::default(),
        );
        assert!(r.is_err());
    }

    #[test]
    fn a_placement_returns_and_places_again_with_its_data() {
        // FUN-055 / FUN-029 acceptance: delete placement, then place again keeps all
        // function data; graphical functions are not returned.
        let (mut doc, page) = project();
        let root = doc.get(page).unwrap().parent.unwrap();
        let apply = |doc: &mut Document, changes: Vec<Change>| {
            for c in changes {
                match c {
                    Change::SetParent { id, parent } => doc.get_mut(id).unwrap().parent = parent,
                    Change::SetProp {
                        id,
                        key,
                        slot,
                        value,
                    } => {
                        let o = doc.get_mut(id).unwrap();
                        match value {
                            Some(v) => o.props.insert_raw(&key, slot, v),
                            None => o.props.remove(&key, slot),
                        };
                    }
                    Change::Insert(o) => {
                        doc.insert(o);
                    }
                    Change::Remove(id) => {
                        doc.remove(id);
                    }
                }
            }
        };
        let contact = place_at(&mut doc, page, 4, 40.0).unwrap();
        let graphic = place_at(&mut doc, page, 1, 80.0).unwrap();
        doc.get_mut(graphic).unwrap().props.insert_raw(
            function::REPRESENTATION_KEY,
            0,
            Value::Int(function::Representation::Graphical.code()),
        );
        doc.get_mut(contact).unwrap().props.insert_raw(
            "function_text",
            0,
            Value::Text("Pump on".into()),
        );
        let before = doc.get(contact).unwrap().clone();
        let back = unplace(&doc, root, &[contact, graphic]);
        apply(&mut doc, back);
        let o = doc.get(contact).unwrap();
        assert_eq!(o.parent, Some(root));
        assert!(!Function(o).is_placed(&doc));
        assert!(insertion_point(o).is_none());
        assert_eq!(o.text("function_text"), "Pump on");
        assert_eq!(o.text(POINT_DESIGNATION), before.text(POINT_DESIGNATION));
        assert_eq!(
            doc.get(graphic).unwrap().parent,
            Some(page),
            "graphical: stays"
        );
        // Placed again with the symbol: back on the page, data unchanged.
        let s = symbol(&doc, symbol_starter::NAME, 4).unwrap();
        let again = place_existing(
            &doc,
            page,
            contact,
            symbol_starter::NAME,
            &s,
            VariantName::A,
            Point::new(140.0, 100.0),
        )
        .unwrap();
        apply(&mut doc, again);
        let o = doc.get(contact).unwrap();
        assert!(Function(o).is_placed(&doc));
        assert_eq!(insertion_point(o), Some(Point::new(140.0, 100.0)));
        assert_eq!(o.text("function_text"), "Pump on");
        assert_eq!(
            crate::device_tag::blocks_of(o),
            crate::device_tag::blocks_of(&before)
        );
        assert!(
            place_existing(
                &doc,
                page,
                contact,
                symbol_starter::NAME,
                &s,
                VariantName::A,
                Point::new(200.0, 100.0)
            )
            .is_err(),
            "placed already"
        );
    }

    #[test]
    fn a_symbols_own_logic_is_the_placed_components() {
        // MD-018: a symbol with its own connection point logic gives it to the component
        // placed from it, over its function definition's.
        let (doc, page) = project();
        let mut s = (*symbol(&doc, symbol_starter::NAME, 1).unwrap()).clone();
        let (_, changes) = place(
            &doc,
            page,
            symbol_starter::NAME,
            &s,
            VariantName::A,
            Point::new(10.0, 100.0),
            &Default::default(),
        )
        .unwrap();
        let plain = {
            let Change::Insert(o) = &changes[0] else {
                panic!()
            };
            Function(o).logic()
        };
        let mut own = plain.clone();
        own[1].potential = crate::point_logic::Potential::PE;
        s.logic = own.clone();
        let (_, changes) = place(
            &doc,
            page,
            symbol_starter::NAME,
            &s,
            VariantName::A,
            Point::new(40.0, 100.0),
            &Default::default(),
        )
        .unwrap();
        let Change::Insert(o) = &changes[0] else {
            panic!()
        };
        assert_eq!(Function(o).logic(), own);
        assert_ne!(Function(o).logic(), plain);
    }

    #[test]
    fn a_symbols_arrangements_are_offered_and_its_default_shown() {
        // ADR-0028: the variant's default arrangement is what a new component shows; the
        // symbol's arrangements can be chosen by name; a project arrangement of the same
        // name shadows the symbol's.
        use crate::arrangement::{Arrangement, PlacedProperty};
        use crate::project_arrangements as pa;
        let mut lib = symbol_starter::library();
        let coil = lib.symbols.get_mut(&1).unwrap();
        let own = coil.variants[&VariantName::A].texts.clone();
        assert!(own.len() > 1);
        for (name, texts) in [("Only DT", &own[..1]), ("None", &own[..0])] {
            coil.arrangements.push(crate::symbol::SymbolArrangement {
                name: name.into(),
                variant: VariantName::A,
                texts: texts.to_vec(),
            });
        }
        coil.default_arrangements
            .insert(VariantName::A, "Only DT".into());
        let (mut doc, page) = project_with(&lib);
        let id = place_at(&mut doc, page, 1, 20.0).unwrap();
        let a = arrangements(&doc, doc.get(id).unwrap()).unwrap();
        assert_eq!(a.choice, ArrangementChoice::Automatic);
        assert_eq!(a.shown, Arrangement::default_for(VariantName::A, &own[..1]));
        assert_eq!(
            a.placeholders, a.shown,
            "the default is the Default setting"
        );
        let names: Vec<&str> = a.predefined.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["Only DT", "None"]);
        // Chosen by name.
        doc.get_mut(id)
            .unwrap()
            .props
            .insert_raw(pa::REF_KEY, 0, Value::Text("None".into()));
        let a = arrangements(&doc, doc.get(id).unwrap()).unwrap();
        assert_eq!(a.choice, ArrangementChoice::Named("None".into()));
        assert!(a.shown.properties.is_empty());
        // A project arrangement named alike wins.
        let root = doc.get(page).unwrap().parent.unwrap();
        let r = a.symbol.clone();
        let mine = vec![PlacedProperty::of(&own[1])];
        for c in pa::save(&doc, root, "None", &r, &mine, false).unwrap() {
            if let Change::Insert(o) = c {
                doc.insert(o);
            }
        }
        let a = arrangements(&doc, doc.get(id).unwrap()).unwrap();
        assert_eq!(a.choice, ArrangementChoice::Named("None".into()));
        assert_eq!(a.shown.properties, mine);
        let names: Vec<&str> = a.predefined.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["Only DT"], "shadowed");
    }

    #[test]
    fn an_unplaced_function_assigned_to_a_component_replaces_its_function() {
        // FUN-016 acceptance: assign an unplaced 2-point function to a placed 2-point
        // component; the component's function is replaced.
        let (mut doc, page) = project();
        let root = doc.get(page).unwrap().parent.unwrap();
        let apply = |doc: &mut Document, changes: Vec<Change>| {
            for c in changes {
                match c {
                    Change::SetParent { id, parent } => doc.get_mut(id).unwrap().parent = parent,
                    Change::SetProp {
                        id,
                        key,
                        slot,
                        value,
                    } => {
                        let o = doc.get_mut(id).unwrap();
                        match value {
                            Some(v) => o.props.insert_raw(&key, slot, v),
                            None => o.props.remove(&key, slot),
                        };
                    }
                    Change::Insert(o) => {
                        doc.insert(o);
                    }
                    Change::Remove(id) => {
                        doc.remove(id);
                    }
                }
            }
        };
        let source = place_at(&mut doc, page, 4, 40.0).unwrap();
        doc.get_mut(source).unwrap().props.insert_raw(
            "device_identifier",
            0,
            Value::Text("K9".into()),
        );
        let back = unplace(&doc, root, &[source]);
        apply(&mut doc, back);
        let target = place_at(&mut doc, page, 4, 80.0).unwrap();
        // DEV-065: the component's main function manages an unplaced auxiliary of -K1.
        for (k, v) in [
            (function::MAIN_KEY, Value::Bool(true)),
            (function::MANAGE_AUXILIARIES_KEY, Value::Bool(true)),
            ("device_identifier", Value::Text("K1".into())),
        ] {
            doc.get_mut(target).unwrap().props.insert_raw(k, 0, v);
        }
        let key = Function(doc.get(target).unwrap())
            .definition_key()
            .to_string();
        let k1 = crate::device_tag::blocks_of(doc.get(target).unwrap());
        let (aux, c) = function::create(&doc, root, &key, &k1, &Default::default()).unwrap();
        apply(&mut doc, c);
        let changes = assign(&doc, source, target, &Default::default()).unwrap();
        apply(&mut doc, changes);
        assert!(
            doc.get(target).is_none(),
            "the component's function is gone"
        );
        assert!(doc.get(aux).is_none(), "with the auxiliary it managed");
        let o = doc.get(source).unwrap();
        assert!(Function(o).is_placed(&doc));
        assert_eq!(insertion_point(o), Some(Point::new(80.0, 100.0)));
        assert_eq!(o.text("device_identifier"), "K9");
        // A function with fewer points than the component's symbol is refused.
        let variable = crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| d.point_count().is_none())
            .unwrap()
            .key
            .clone();
        let (one, c) = function::create(&doc, root, &variable, &[], &Default::default()).unwrap();
        apply(&mut doc, c);
        doc.get_mut(one)
            .unwrap()
            .props
            .insert_raw(function::POINT_COUNT_KEY, 0, Value::Int(1));
        assert!(assign(&doc, one, source, &Default::default()).is_err());
    }

    #[test]
    fn a_component_converts_to_grouped_graphics_and_swaps_its_symbol() {
        // GED-030: the converted contact is graphics only, no longer a device. DEV-024: a
        // symbol with more points than the function is refused unless the component is
        // swapped too; the DT stays.
        let (mut doc, page) = project();
        let contact = place_at(&mut doc, page, 4, 40.0).unwrap();
        let apply = |doc: &mut Document, changes: Vec<Change>| {
            for c in changes {
                match c {
                    Change::Insert(o) => {
                        doc.insert(o);
                    }
                    Change::Remove(id) => {
                        doc.remove(id);
                    }
                    Change::SetProp {
                        id,
                        key,
                        slot,
                        value,
                    } => {
                        let o = doc.get_mut(id).unwrap();
                        match value {
                            Some(v) => o.props.insert_raw(&key, slot, v),
                            None => o.props.remove(&key, slot),
                        };
                    }
                    Change::SetParent { id, parent } => doc.get_mut(id).unwrap().parent = parent,
                }
            }
        };
        let s = Syntax::default();
        let tag = Function(doc.get(contact).unwrap()).device_tag(&s);
        // Swapping to the main switch (6 points) is refused for the 2-point contact...
        assert!(swap_symbol(&doc, contact, symbol_starter::NAME, 36, false).is_err());
        // ...but a symbol of 2 points is fine: the drawing changes, the DT stays.
        let c = swap_symbol(&doc, contact, symbol_starter::NAME, 1, false).unwrap();
        apply(&mut doc, c);
        let o = doc.get(contact).unwrap();
        assert_eq!(SymbolRef::of(o).unwrap().number, 1);
        assert_eq!(Function(o).device_tag(&s), tag);
        // Swapping the component brings the symbol's definition.
        let c = swap_symbol(&doc, contact, symbol_starter::NAME, 36, true).unwrap();
        apply(&mut doc, c);
        assert_eq!(Function(doc.get(contact).unwrap()).point_count(), 6);
        // Converted to graphics: grouped shapes, no function left.
        let elements_before = doc.children(page).count();
        let c = to_graphic(&doc, contact).unwrap();
        apply(&mut doc, c);
        assert!(doc.get(contact).is_none());
        assert!(
            !function::devices(&doc, &Default::default())
                .iter()
                .any(|d| d.functions.contains(&contact))
        );
        let groups = doc
            .children(page)
            .filter(|o| crate::groups::is_group(o))
            .count();
        assert_eq!(groups, 1);
        assert!(doc.children(page).count() > elements_before);
    }
}
