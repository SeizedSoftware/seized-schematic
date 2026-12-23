//! Symbol variants as pages of the editing project (ADR-0027; spec MD-014…024): a variant's
//! shapes become graphical elements, its fixed labels texts, its connection points
//! `symbol_point` elements, its placed properties `symbol_placeholder` elements, and its
//! insertion point a `symbol_origin` element. [`variant_of`] reads the page back, every
//! position relative to the insertion point, so a variant survives the round trip.

use crate::command::Change;
use crate::object::{Document, Object, ObjectId};
use crate::symbol::{
    Direction, Label, PlacedPoint, Placeholder, Symbol, SymbolArrangement, Variant, VariantName,
};
use crate::value::Value;
use seized_geom::{Point, Shape, Transform};

/// A connection point of the symbol being edited (MD-020).
pub const POINT_CLASS: &str = "symbol_point";
/// A placed property of the symbol being edited (MD-021).
pub const PLACEHOLDER_CLASS: &str = "symbol_placeholder";
/// The insertion point of the symbol being edited (MD-014): moved, never deleted.
pub const ORIGIN_CLASS: &str = "symbol_origin";

/// The direction a connection leaves a `symbol_point` (`up`, `down`, `left`, `right`).
pub const DIRECTION_KEY: &str = "connection_point_direction";
/// The connection point's number, from 1.
pub const NUMBER_KEY: &str = "connection_point_number";
/// The property a placeholder shows, and the index of an indexed one.
pub const PROPERTY_KEY: &str = "placed_property";
pub const SLOT_KEY: &str = "placed_property_index";
/// User settings of the symbol editor's view (MD-020): placed properties in their rotated
/// placements, and as numbers instead of names (printed so too).
pub const SHOW_ROTATED_SETTING: &str = "user.symbols.show_rotated";
pub const NUMBERS_SETTING: &str = "user.symbols.properties_as_numbers";
/// On a variant page: the contact image its components show by default (MD-021), as TOML.
pub const CONTACT_IMAGE_KEY: &str = "symbol_contact_image";
/// On a placeholder: it is the rotated placement of its property (MD-020).
pub const ROTATED_KEY: &str = "placed_property_rotated";
/// The arrangement a variant page shows (ADR-0028); empty: the variant's own placeholders.
pub const ARRANGEMENT_KEY: &str = "symbol_arrangement";

/// Whether `o` is one of the symbol editor's own elements.
pub fn is_symbol_element(o: &Object) -> bool {
    matches!(
        o.class.as_str(),
        POINT_CLASS | PLACEHOLDER_CLASS | ORIGIN_CLASS
    )
}

fn direction_key(d: Direction) -> &'static str {
    match d {
        Direction::Up => "up",
        Direction::Down => "down",
        Direction::Left => "left",
        Direction::Right => "right",
    }
}

/// The direction of connection point element `o` (right when unset).
pub fn direction_of(o: &Object) -> Direction {
    match o.text(DIRECTION_KEY) {
        "up" => Direction::Up,
        "down" => Direction::Down,
        "left" => Direction::Left,
        _ => Direction::Right,
    }
}

/// The value storing direction `d`.
pub fn direction_value(d: Direction) -> Value {
    Value::Text(direction_key(d).into())
}

fn at(o: &Object) -> Option<Point> {
    match crate::graphics::shape_of(o)? {
        Shape::Point { at } => Some(*at),
        _ => None,
    }
}

fn element(class: &str, page: ObjectId, at: Point, props: Vec<(&str, Value)>) -> Change {
    let mut o = Object::new(class);
    o.parent = Some(page);
    o.props.insert_raw(
        crate::graphics::GEOMETRY_KEY,
        0,
        Value::Shape(Shape::Point { at }),
    );
    for (k, v) in props {
        o.props.insert_raw(k, 0, v);
    }
    Change::Insert(o)
}

/// A new connection point element on `page` at `at`, numbered `number`.
pub fn new_point(page: ObjectId, at: Point, direction: Direction, number: i64) -> Change {
    element(
        POINT_CLASS,
        page,
        at,
        vec![
            (DIRECTION_KEY, direction_value(direction)),
            (NUMBER_KEY, Value::Int(number)),
        ],
    )
}

/// A new placeholder element on `page` at `at` showing `property` (index `slot`).
pub fn new_placeholder(page: ObjectId, at: Point, property: &str, slot: u16) -> Change {
    element(
        PLACEHOLDER_CLASS,
        page,
        at,
        vec![
            (PROPERTY_KEY, Value::Text(property.into())),
            (SLOT_KEY, Value::Int(slot.into())),
        ],
    )
}

/// The changes putting `variant` on empty `page`, its insertion point at `origin`.
pub fn page_changes(page: ObjectId, variant: &Variant, origin: Point) -> Vec<Change> {
    let variant = &variant.transformed(&Transform::translate(origin), (false, false));
    let mut changes = vec![element(ORIGIN_CLASS, page, origin, Vec::new())];
    changes.extend(
        variant
            .shapes
            .iter()
            .map(|s| crate::graphics::new_element(page, s.clone()).1),
    );
    changes.extend(variant.labels.iter().map(|l| {
        crate::text::new_text(
            page,
            l.at,
            [
                (crate::text::CONTENT_KEY, Value::Text(l.text.clone())),
                (crate::text::SIZE_KEY, Value::Coord(l.size)),
                (crate::text::ALIGNMENT_KEY, Value::Int(l.align)),
            ],
        )
        .1
    }));
    changes.extend(
        variant
            .points
            .iter()
            .enumerate()
            .map(|(n, p)| new_point(page, p.at, p.direction, n as i64 + 1)),
    );
    changes.extend(
        variant
            .texts
            .iter()
            .flat_map(|t| placeholder_change(page, t)),
    );
    if let Some(ci) = &variant.contact_image {
        changes.push(Change::set(
            page,
            CONTACT_IMAGE_KEY,
            Value::Text(ci.to_text()),
        ));
    }
    changes
}

/// A placeholder element on `page` as `t` places it, at its absolute position.
fn placeholder_change(page: ObjectId, t: &Placeholder) -> Vec<Change> {
    let element = |at: Point, align: i64, angle: f64, rotated: bool| {
        let Change::Insert(mut o) = new_placeholder(page, at, &t.property, t.slot) else {
            unreachable!("a new element is an insert")
        };
        o.props
            .insert_raw(crate::text::ALIGNMENT_KEY, 0, Value::Int(align));
        o.props
            .insert_raw(crate::text::ANGLE_KEY, 0, Value::Dec(angle));
        if rotated {
            o.props.insert_raw(ROTATED_KEY, 0, Value::Bool(true));
        }
        Change::Insert(o)
    };
    let mut out = vec![element(t.at, t.align, t.angle, false)];
    if let Some(r) = t.rotated {
        out.push(element(r.at, r.align, r.angle, true));
    }
    out
}

/// Whether placeholder element `o` is a rotated placement (MD-020).
pub fn is_rotated(o: &Object) -> bool {
    matches!(o.get(ROTATED_KEY), Some(Value::Bool(true)))
}

/// The variant drawn on `page`, positions relative to its insertion point. Connection
/// points come in number order, renumbered from 1 without gaps (MD-020).
pub fn variant_of(doc: &Document, page: ObjectId) -> Result<Variant, String> {
    let elements = crate::graphics::elements(doc, page);
    let origin = elements
        .iter()
        .find(|o| o.class == ORIGIN_CLASS)
        .and_then(|o| at(o))
        .ok_or("the page has no insertion point")?;
    let to_symbol = Transform::translate(Point::new(-origin.x, -origin.y));
    let rel = |p: Point| Point::new(p.x - origin.x, p.y - origin.y);
    let mut variant = Variant {
        contact_image: doc
            .get(page)
            .and_then(|p| p.get(CONTACT_IMAGE_KEY))
            .and_then(Value::as_text)
            .and_then(|t| toml::from_str(t).ok()),
        ..Variant::default()
    };
    let mut points: Vec<(i64, ObjectId, PlacedPoint)> = Vec::new();
    let mut rotated: Vec<(String, i64, crate::symbol::Rotated)> = Vec::new();
    for o in &elements {
        match o.class.as_str() {
            crate::props::class::GRAPHICAL_ELEMENT => {
                if let Some(s) = crate::graphics::shape_of(o) {
                    variant.shapes.push(s.transform(&to_symbol));
                }
            }
            crate::props::class::TEXT => {
                let Some(p) = at(o) else { continue };
                variant.labels.push(Label {
                    text: crate::text::content_of(o, &crate::value::Lang::new("")),
                    at: rel(p),
                    size: crate::format::number(o, crate::text::SIZE_KEY).unwrap_or(2.5),
                    align: o
                        .get(crate::text::ALIGNMENT_KEY)
                        .and_then(Value::as_int)
                        .unwrap_or(0),
                });
            }
            POINT_CLASS => {
                let Some(p) = at(o) else { continue };
                let number = o
                    .get(NUMBER_KEY)
                    .and_then(Value::as_int)
                    .unwrap_or(i64::MAX);
                points.push((
                    number,
                    o.id,
                    PlacedPoint {
                        at: rel(p),
                        direction: direction_of(o),
                    },
                ));
            }
            PLACEHOLDER_CLASS if is_rotated(o) => {
                if let Some(p) = at(o) {
                    rotated.push((
                        o.text(PROPERTY_KEY).to_string(),
                        o.get(SLOT_KEY).and_then(Value::as_int).unwrap_or(0),
                        crate::symbol::Rotated {
                            at: rel(p),
                            align: o
                                .get(crate::text::ALIGNMENT_KEY)
                                .and_then(Value::as_int)
                                .unwrap_or(0),
                            angle: crate::format::number(o, crate::text::ANGLE_KEY).unwrap_or(0.0),
                        },
                    ));
                }
            }
            PLACEHOLDER_CLASS => {
                let Some(p) = at(o) else { continue };
                variant.texts.push(Placeholder {
                    property: o.text(PROPERTY_KEY).to_string(),
                    slot: o
                        .get(SLOT_KEY)
                        .and_then(Value::as_int)
                        .and_then(|n| u16::try_from(n).ok())
                        .unwrap_or(0),
                    at: rel(p),
                    align: o
                        .get(crate::text::ALIGNMENT_KEY)
                        .and_then(Value::as_int)
                        .unwrap_or(0),
                    angle: crate::format::number(o, crate::text::ANGLE_KEY).unwrap_or(0.0),
                    rotated: None,
                });
            }
            _ => {}
        }
    }
    // A rotated placement belongs to its property's placeholder; one without it is dropped.
    for (property, slot, r) in rotated {
        if let Some(t) = variant
            .texts
            .iter_mut()
            .find(|t| t.property == property && i64::from(t.slot) == slot && t.rotated.is_none())
        {
            t.rotated = Some(r);
        }
    }
    points.sort_by_key(|(n, id, _)| (*n, *id));
    variant.points = points.into_iter().map(|(_, _, p)| p).collect();
    Ok(variant)
}

/// How a variant names its page after the symbol number: `A` … `H`, `CI` for the contact
/// image, `CP` for the connection point variant (`12.B`, `12.CI`).
pub fn variant_code(v: crate::symbol::VariantName) -> &'static str {
    use crate::symbol::VariantName as V;
    match v {
        V::ContactImage => "CI",
        V::ConnectionPoint => "CP",
        _ => v.label(),
    }
}

/// The name of overview page `k` (1, 2, …) of a printed library (PAGE-054).
pub fn overview_name(k: usize) -> String {
    format!("Overview {k}")
}

/// Whether page `name` is an overview page of a printed library.
pub fn is_overview(name: &str) -> bool {
    name.strip_prefix("Overview ")
        .is_some_and(|k| k.parse::<usize>().is_ok())
}

/// The overview pages of the editing project, made for printing a library.
pub fn overview_pages(doc: &Document) -> Vec<ObjectId> {
    doc.of_class(crate::props::class::PAGE)
        .filter(|p| is_overview(crate::page::PageRef(p).name()))
        .map(|p| p.id)
        .collect()
}

/// The changes laying library `lib`'s symbols out on overview pages under `root`, for
/// printing the library (PAGE-054): variant A of each symbol (its default variant when it
/// has no A) in a cell of a grid without its placed properties, its number and name below;
/// with the new pages' ids.
pub fn overview_changes(
    doc: &Document,
    root: ObjectId,
    lib: &crate::symbol::SymbolLibrary,
    at: Opening<'_>,
    st: &crate::page::PageStructure,
) -> Result<(Vec<ObjectId>, Vec<Change>), String> {
    const MARGIN: f64 = 25.0;
    const CELL_W: f64 = 60.0;
    const CELL_H: f64 = 50.0;
    const CAPTION: f64 = 2.5;
    let symbols: Vec<&crate::symbol::Symbol> = lib.symbols.values().collect();
    let mut ids = Vec::new();
    let mut changes = Vec::new();
    let mut rest = &symbols[..];
    while !rest.is_empty() || ids.is_empty() {
        let spec = crate::page::NewPage {
            name: overview_name(ids.len() + 1),
            page_type: crate::PageType::Graphics,
            description: Some((
                crate::value::Lang::new(""),
                format!("{};{}", lib.name, lib.info.description),
            )),
            structure: Vec::new(),
            grid_mm: Some(at.grid_mm),
            plot_frame: None,
            document: None,
            creator: at.creator.into(),
            now: at.now,
        };
        let (page, c) =
            crate::page::create_page(doc, root, &spec, st).map_err(|e| e.to_string())?;
        let (w, h) = c
            .iter()
            .find_map(|c| match c {
                Change::Insert(o) if o.id == page => Some(crate::page::PageRef(o).sheet_mm(doc)),
                _ => None,
            })
            .unwrap_or((420.0, 297.0));
        changes.extend(c);
        ids.push(page);
        let cols = (((w - 2.0 * MARGIN) / CELL_W).floor() as usize).max(1);
        let rows = (((h - 2.0 * MARGIN) / CELL_H).floor() as usize).max(1);
        let here = rest.len().min(cols * rows);
        for (k, s) in rest[..here].iter().enumerate() {
            let (col, row) = (k % cols, k / cols);
            // Rows from the top; Y grows upwards.
            let left = MARGIN + col as f64 * CELL_W;
            let top = h - MARGIN - row as f64 * CELL_H;
            let origin = Point::new(left + CELL_W / 2.0, top - CELL_H / 2.0 + CAPTION);
            let variant = s
                .variants
                .get(&VariantName::A)
                .or_else(|| s.variants.values().next());
            // The drawing, fixed texts and connection points: placeholder names such as
            // "<Connection point designation 1>" would bury small symbols.
            if let Some(v) = variant {
                let drawn = Variant {
                    texts: Vec::new(),
                    ..v.clone()
                };
                changes.extend(page_changes(page, &drawn, origin));
            }
            changes.push(
                crate::text::new_text(
                    page,
                    Point::new(left + CELL_W / 2.0, top - CELL_H + CAPTION),
                    [
                        (
                            crate::text::CONTENT_KEY,
                            Value::Text(format!("{}  {}", s.number, s.name)),
                        ),
                        (crate::text::SIZE_KEY, Value::Coord(CAPTION)),
                        (
                            crate::text::ALIGNMENT_KEY,
                            Value::Int(crate::format::Choice::code(
                                crate::text::Alignment::LowerCentre,
                            )),
                        ),
                    ],
                )
                .1,
            );
        }
        rest = &rest[here..];
    }
    Ok((ids, changes))
}

/// The symbol number and variant an editing page named `name` holds.
pub fn parse_page_name(name: &str) -> Option<(u32, crate::symbol::VariantName)> {
    let (number, code) = name.split_once('.')?;
    let variant = crate::symbol::VariantName::ALL
        .into_iter()
        .find(|v| variant_code(*v) == code)?;
    Some((number.parse().ok()?, variant))
}

/// The page of the editing project holding variant `variant` of symbol `number`.
pub fn page_of(
    doc: &Document,
    number: u32,
    variant: crate::symbol::VariantName,
) -> Option<ObjectId> {
    doc.of_class(crate::props::class::PAGE)
        .find(|p| parse_page_name(crate::page::PageRef(p).name()) == Some((number, variant)))
        .map(|p| p.id)
}

/// Where symbols are opened for editing: the library, its grid, and who opens them when.
#[derive(Debug, Clone, Copy)]
pub struct Opening<'a> {
    pub library: &'a str,
    pub grid_mm: f64,
    pub creator: &'a str,
    pub now: i64,
}

/// The changes opening every variant of `symbol` as pages of the editing project under
/// `root` (ADR-0027): named `<number>.<variant>`, described `library;name:number;variant`
/// (MD-019), without plot frame, on the library's grid; with the ids of the new pages.
pub fn open_changes(
    doc: &Document,
    root: ObjectId,
    symbol: &crate::symbol::Symbol,
    at: Opening<'_>,
    st: &crate::page::PageStructure,
) -> Result<(Vec<ObjectId>, Vec<Change>), String> {
    let Opening {
        library,
        grid_mm,
        creator,
        now,
    } = at;
    let mut ids = Vec::new();
    let mut changes = Vec::new();
    for (v, variant) in &symbol.variants {
        let spec = crate::page::NewPage {
            name: format!("{}.{}", symbol.number, variant_code(*v)),
            page_type: crate::PageType::Graphics,
            description: Some((
                crate::value::Lang::new(""),
                format!("{library};{}:{};{}", symbol.name, symbol.number, v.label()),
            )),
            structure: Vec::new(),
            grid_mm: Some(grid_mm),
            plot_frame: None,
            document: None,
            creator: creator.into(),
            now,
        };
        let (id, c) = crate::page::create_page(doc, root, &spec, st).map_err(|e| e.to_string())?;
        // The insertion point in the middle of the sheet, clear of the plot frame.
        let sheet = c
            .iter()
            .find_map(|c| match c {
                Change::Insert(o) if o.id == id => Some(crate::page::PageRef(o).sheet_mm(doc)),
                _ => None,
            })
            .unwrap_or((420.0, 297.0));
        let origin = Point::new((sheet.0 / 2.0).round(), (sheet.1 / 2.0).round());
        changes.extend(c);
        changes.extend(page_changes(id, variant, origin));
        ids.push(id);
    }
    Ok((ids, changes))
}

/// Symbol `number` of library `library` as its editing pages show it: its data from the
/// project's copy, its variants from the pages (ADR-0027); one connection point
/// description per point of variant A, the ones it had kept.
pub fn symbol_of(
    doc: &Document,
    library: &str,
    number: u32,
) -> Result<crate::symbol::Symbol, String> {
    let copy = crate::project_symbols::find(doc, library, number)
        .ok_or_else(|| format!("Symbol {number} of {library} is not open"))?;
    let mut symbol = copy.clone();
    symbol.variants.clear();
    for p in doc.of_class(crate::props::class::PAGE) {
        if let Some((n, v)) = parse_page_name(crate::page::PageRef(p).name())
            && n == number
        {
            let mut variant = variant_of(doc, p.id)?;
            // ADR-0028: a page showing an arrangement holds that arrangement's placed
            // properties; the variant's own are the copy's.
            let shown = p.text(ARRANGEMENT_KEY);
            if !shown.is_empty() {
                let own = copy.variants.get(&v).map(|x| x.texts.clone());
                let texts = std::mem::replace(&mut variant.texts, own.unwrap_or_default());
                match symbol
                    .arrangements
                    .iter_mut()
                    .find(|a| a.variant == v && a.name == shown)
                {
                    Some(a) => a.texts = texts,
                    None => symbol.arrangements.push(SymbolArrangement {
                        name: shown.to_string(),
                        variant: v,
                        texts,
                    }),
                }
            }
            symbol.variants.insert(v, variant);
        }
    }
    // Arrangements of deleted variants go with them.
    let variants = symbol.variants.clone();
    symbol
        .arrangements
        .retain(|a| variants.contains_key(&a.variant));
    symbol
        .default_arrangements
        .retain(|v, _| variants.contains_key(v));
    let points = symbol
        .variants
        .get(&crate::symbol::VariantName::A)
        .map_or(0, |a| a.points.len());
    symbol.point_descriptions.resize(points, String::new());
    Ok(symbol)
}

/// What checking a symbol finds (MD-024): repairs made without asking, and what is only
/// reported.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Check {
    pub repairs: Vec<Change>,
    pub messages: Vec<String>,
}

/// Checks symbol `number` of `library` as its editing pages show it (MD-024). Repaired:
/// connection points numbered with duplicates or gaps (renumbered 1, 2, … in their order),
/// connection points lying on one another (all but the first removed), elements on
/// user-defined layers (back on their standard layer). Reported: variants with differing
/// numbers of connection points, and a number differing from the function definition's.
pub fn check(doc: &Document, library: &str, number: u32) -> Result<Check, String> {
    let copy = crate::project_symbols::find(doc, library, number)
        .ok_or_else(|| format!("Symbol {number} of {library} is not open"))?;
    let mut out = Check::default();
    let mut counts: Vec<(crate::symbol::VariantName, usize)> = Vec::new();
    for p in doc.of_class(crate::props::class::PAGE) {
        let Some((n, v)) = parse_page_name(crate::page::PageRef(p).name()) else {
            continue;
        };
        if n != number {
            continue;
        }
        let elements = crate::graphics::elements(doc, p.id);
        for e in &elements {
            if e.get(crate::layers::LAYER_KEY)
                .and_then(Value::as_int)
                .is_some_and(|l| l >= crate::layers::FIRST_USER_ID)
            {
                out.repairs.push(Change::SetProp {
                    id: e.id,
                    key: crate::layers::LAYER_KEY.into(),
                    slot: 0,
                    value: None,
                });
            }
        }
        let mut points: Vec<(i64, ObjectId, Point)> = elements
            .iter()
            .filter(|o| o.class == POINT_CLASS)
            .filter_map(|o| {
                Some((
                    o.get(NUMBER_KEY)
                        .and_then(Value::as_int)
                        .unwrap_or(i64::MAX),
                    o.id,
                    at(o)?,
                ))
            })
            .collect();
        points.sort_by_key(|(n, id, _)| (*n, *id));
        let mut kept: Vec<(i64, ObjectId, Point)> = Vec::new();
        for p in points {
            if kept.iter().any(|(_, _, q)| q.approx_eq(p.2)) {
                out.repairs.push(Change::Remove(p.1));
            } else {
                kept.push(p);
            }
        }
        for (k, (n, id, _)) in kept.iter().enumerate() {
            let want = k as i64 + 1;
            if *n != want {
                out.repairs
                    .push(Change::set(*id, NUMBER_KEY, Value::Int(want)));
            }
        }
        counts.push((v, kept.len()));
    }
    counts.sort_by_key(|(v, _)| *v);
    if !counts
        .iter()
        .any(|(v, _)| *v == crate::symbol::VariantName::A)
    {
        out.messages.push("The symbol has no variant A".into());
    }
    if let Some((_, a)) = counts
        .iter()
        .find(|(v, _)| *v == crate::symbol::VariantName::A)
    {
        for (v, n) in &counts {
            if n != a {
                out.messages.push(format!(
                    "Variant {} has {n} connection point(s), variant A {a}",
                    v.label()
                ));
            }
        }
        if let Some(def) = copy
            .function
            .as_deref()
            .and_then(|k| crate::function_definitions::library().get(k))
            && let Some(want) = def.point_count()
            && want != *a
        {
            out.messages.push(format!(
                "The symbol has {a} connection point(s), its function definition {want}"
            ));
        }
    }
    Ok(out)
}

/// The symbol number and variant of editing page `page`, with the arrangement it shows
/// (empty: the variant's own placeholders).
fn shown_on(doc: &Document, page: ObjectId) -> Result<(u32, VariantName, String), String> {
    let p = doc.get(page).ok_or("the page is gone")?;
    let (n, v) = parse_page_name(crate::page::PageRef(p).name())
        .ok_or("the page is not a symbol variant")?;
    Ok((n, v, p.text(ARRANGEMENT_KEY).to_string()))
}

/// The arrangement editing page `page` shows (ADR-0028); empty: the variant's own
/// placeholders.
pub fn shown_arrangement(doc: &Document, page: ObjectId) -> String {
    doc.get(page)
        .map(|p| p.text(ARRANGEMENT_KEY).to_string())
        .unwrap_or_default()
}

/// The changes storing `symbol` (as the pages and the editor have it) in the project's
/// copy and showing arrangement `to` on variant page `page`: its placeholder elements
/// replaced, the page's arrangement set (ADR-0028).
fn show(
    doc: &Document,
    library: &str,
    page: ObjectId,
    symbol: &Symbol,
    to: &str,
) -> Result<Vec<Change>, String> {
    let (_, v, shown) = shown_on(doc, page)?;
    let mut changes = crate::project_symbols::update_symbol(doc, library, symbol)?;
    if shown == to {
        return Ok(changes);
    }
    let texts = if to.is_empty() {
        &symbol.variants.get(&v).ok_or("the variant is gone")?.texts
    } else {
        &symbol
            .arrangement(v, to)
            .ok_or_else(|| format!("There is no arrangement {to}"))?
            .texts
    };
    let elements = crate::graphics::elements(doc, page);
    let origin = elements
        .iter()
        .find(|o| o.class == ORIGIN_CLASS)
        .and_then(|o| at(o))
        .ok_or("the page has no insertion point")?;
    changes.extend(
        elements
            .iter()
            .filter(|o| o.class == PLACEHOLDER_CLASS)
            .map(|o| Change::Remove(o.id)),
    );
    let moved =
        crate::symbol::transformed_texts(texts, &Transform::translate(origin), (false, false));
    changes.extend(moved.iter().flat_map(|t| placeholder_change(page, t)));
    changes.push(Change::SetProp {
        id: page,
        key: ARRANGEMENT_KEY.into(),
        slot: 0,
        value: (!to.is_empty()).then(|| Value::Text(to.to_string())),
    });
    Ok(changes)
}

/// The changes showing arrangement `to` (empty: the variant's own placeholders) on variant
/// page `page` of a symbol of `library` (MD-021, ADR-0028).
pub fn switch_arrangement(
    doc: &Document,
    library: &str,
    page: ObjectId,
    to: &str,
) -> Result<Vec<Change>, String> {
    let (n, ..) = shown_on(doc, page)?;
    let symbol = symbol_of(doc, library, n)?;
    show(doc, library, page, &symbol, to)
}

/// The changes adding arrangement `name` to the variant on `page` and showing it: a copy
/// of the placed properties shown, or empty (MD-021).
pub fn add_arrangement(
    doc: &Document,
    library: &str,
    page: ObjectId,
    name: &str,
    copy_shown: bool,
) -> Result<Vec<Change>, String> {
    let (n, v, _) = shown_on(doc, page)?;
    let mut symbol = symbol_of(doc, library, n)?;
    let texts = if copy_shown {
        variant_of(doc, page)?.texts
    } else {
        Vec::new()
    };
    symbol.arrangements.push(SymbolArrangement {
        name: name.trim().to_string(),
        variant: v,
        texts,
    });
    symbol.validate().map_err(|e| e.to_string())?;
    show(doc, library, page, &symbol, name.trim())
}

/// The changes deleting arrangement `name` of the variant on `page` (MD-021): the page
/// shows the variant's own placeholders if it showed it, and it is no default any more.
pub fn delete_arrangement(
    doc: &Document,
    library: &str,
    page: ObjectId,
    name: &str,
) -> Result<Vec<Change>, String> {
    let (n, v, shown) = shown_on(doc, page)?;
    let mut symbol = symbol_of(doc, library, n)?;
    let before = symbol.arrangements.len();
    symbol
        .arrangements
        .retain(|a| !(a.variant == v && a.name == name));
    if symbol.arrangements.len() == before {
        return Err(format!("There is no arrangement {name}"));
    }
    if symbol.default_arrangements.get(&v).map(String::as_str) == Some(name) {
        symbol.default_arrangements.remove(&v);
    }
    let to = if shown == name { "" } else { shown.as_str() };
    show(doc, library, page, &symbol, to)
}

/// The changes making arrangement `name` the default of the variant on `page` (none: its
/// own placeholders) (MD-021).
pub fn set_default_arrangement(
    doc: &Document,
    library: &str,
    page: ObjectId,
    name: Option<&str>,
) -> Result<Vec<Change>, String> {
    let (n, v, shown) = shown_on(doc, page)?;
    let mut symbol = symbol_of(doc, library, n)?;
    match name {
        Some(name) => symbol.default_arrangements.insert(v, name.to_string()),
        None => symbol.default_arrangements.remove(&v),
    };
    symbol.validate().map_err(|e| e.to_string())?;
    show(doc, library, page, &symbol, &shown)
}

/// How a variant's connection points are numbered (MD-020).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Numbering {
    /// Horizontal/vertical: down each column, the columns left to right.
    #[default]
    Columns,
    /// Vertical/horizontal: along each row, the rows top to bottom.
    Rows,
}

/// The changes numbering the connection points on `page` 1, 2, … in `order` (MD-020).
/// Points are compared to a hundredth of a millimetre, so ones drawn on one grid line count
/// as one column or row.
pub fn number_points(doc: &Document, page: ObjectId, order: Numbering) -> Vec<Change> {
    let key = |v: f64| (v * 100.0).round() as i64;
    let mut points: Vec<(i64, i64, ObjectId, Option<i64>)> = crate::graphics::elements(doc, page)
        .iter()
        .filter(|o| o.class == POINT_CLASS)
        .filter_map(|o| {
            let p = at(o)?;
            let number = o.get(NUMBER_KEY).and_then(Value::as_int);
            // Y grows upwards: top first is the larger y first.
            Some(match order {
                Numbering::Columns => (key(p.x), -key(p.y), o.id, number),
                Numbering::Rows => (-key(p.y), key(p.x), o.id, number),
            })
        })
        .collect();
    points.sort_unstable_by_key(|(a, b, id, _)| (*a, *b, *id));
    points
        .into_iter()
        .enumerate()
        .filter(|(k, (.., n))| *n != Some(*k as i64 + 1))
        .map(|(k, (_, _, id, _))| Change::set(id, NUMBER_KEY, Value::Int(k as i64 + 1)))
        .collect()
}

/// A new variant made from an existing one (MD-019): `source` flipped across the Y axis
/// through the insertion point if `flip`, then turned by `angle` degrees; `turn_texts`
/// turns the connection point designations and the other placed properties along.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Derivation {
    pub source: crate::symbol::VariantName,
    pub target: crate::symbol::VariantName,
    pub angle: f64,
    pub flip: bool,
    pub turn_texts: (bool, bool),
}

/// The changes adding variant `d.target` of symbol `number` (library `at.library`) as a new
/// editing page under `root` (MD-019), derived from the source as the pages show it; with
/// the new page's id.
pub fn new_variant_changes(
    doc: &Document,
    root: ObjectId,
    number: u32,
    d: Derivation,
    at: Opening<'_>,
    st: &crate::page::PageStructure,
) -> Result<(ObjectId, Vec<Change>), String> {
    let target = d.target;
    let mut symbol = symbol_of(doc, at.library, number)?;
    symbol
        .derive_variant(d.source, target, d.angle, d.flip, d.turn_texts)
        .map_err(|e| e.to_string())?;
    let variant = symbol.variants.remove(&target).expect("derived");
    symbol.variants = [(target, variant)].into();
    let (ids, changes) = open_changes(doc, root, &symbol, at, st)?;
    Ok((ids[0], changes))
}

/// The page of variant `variant` of symbol `number`, to delete (MD-019); variant A, which
/// every symbol has, cannot be deleted.
pub fn deletable_variant(
    doc: &Document,
    number: u32,
    variant: crate::symbol::VariantName,
) -> Result<ObjectId, String> {
    if variant == crate::symbol::VariantName::A {
        return Err("Variant A cannot be deleted: every symbol has it".into());
    }
    page_of(doc, number, variant)
        .ok_or_else(|| format!("Symbol {number} has no variant {}", variant.label()))
}

/// The variants of symbol `number` open as editing pages.
pub fn variants_of(doc: &Document, number: u32) -> Vec<crate::symbol::VariantName> {
    let mut v: Vec<_> = doc
        .of_class(crate::props::class::PAGE)
        .filter_map(|p| parse_page_name(crate::page::PageRef(p).name()))
        .filter(|(n, _)| *n == number)
        .map(|(_, v)| v)
        .collect();
    v.sort_unstable();
    v
}

/// The numbers of the symbols open as editing pages, ascending.
pub fn open_numbers(doc: &Document) -> Vec<u32> {
    let mut v: Vec<u32> = doc
        .of_class(crate::props::class::PAGE)
        .filter_map(|p| parse_page_name(crate::page::PageRef(p).name()).map(|(n, _)| n))
        .collect();
    v.sort_unstable();
    v.dedup();
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;

    /// A value as compared after a round trip: to a millionth of a millimetre, with no sign
    /// on zero. Shifting to the insertion point and back may round away float noise of
    /// derived variants (2.9999999999999996 comes back as 3, -0 as 0).
    fn same(v: &impl std::fmt::Debug) -> String {
        format!("{v:.6?}").replace("-0.000000", "0.000000")
    }

    #[test]
    fn symbols_open_as_pages_and_come_back() {
        // ADR-0027: a symbol opened into an editing project has one page per variant, named
        // and described as MD-019 has it, and reads back as it was.
        let lib = crate::symbol_starter::library();
        let mut s = Session::new(Document::new(), crate::props::PropertyRegistry::builtin());
        let root = Object::new(crate::props::class::PROJECT);
        let root_id = root.id;
        s.commit_system("root", vec![Change::Insert(root)]).unwrap();
        let (_, c) = crate::project_symbols::add(&s.doc, root_id, &lib).unwrap();
        s.commit_system("library", c).unwrap();
        let symbol = lib.symbols.values().find(|s| s.variants.len() > 1).unwrap();
        let st = crate::page::PageStructure::default();
        let at = Opening {
            library: &lib.name,
            grid_mm: 4.0,
            creator: "me",
            now: 0,
        };
        let (pages, c) = open_changes(&s.doc, root_id, symbol, at, &st).unwrap();
        s.commit("open", c).unwrap();
        assert_eq!(pages.len(), symbol.variants.len());
        let first = crate::page::PageRef(s.doc.get(pages[0]).unwrap());
        assert_eq!(first.name(), format!("{}.A", symbol.number));
        assert_eq!(
            page_of(&s.doc, symbol.number, crate::symbol::VariantName::A),
            Some(pages[0])
        );
        assert_eq!(open_numbers(&s.doc), [symbol.number]);
        assert_eq!(
            same(&symbol_of(&s.doc, &lib.name, symbol.number).unwrap()),
            same(symbol)
        );
        assert_eq!(
            parse_page_name("12.CI"),
            Some((12, crate::symbol::VariantName::ContactImage))
        );
    }

    const MINE: Opening<'static> = Opening {
        library: "Mine",
        grid_mm: 4.0,
        creator: "me",
        now: 0,
    };

    /// Starter symbol `number`, as library Mine, open for editing: the session, the project
    /// root and the variant pages.
    fn editing(number: u32) -> (Session, ObjectId, Vec<ObjectId>) {
        let mut lib = crate::symbol_starter::library();
        lib.name = "Mine".into();
        let mut s = Session::new(
            Document::new(),
            crate::props::PropertyRegistry::shared().clone(),
        );
        let root = Object::new(crate::props::class::PROJECT);
        let root_id = root.id;
        s.commit_system("root", vec![Change::Insert(root)]).unwrap();
        let (_, c) = crate::project_symbols::add(&s.doc, root_id, &lib).unwrap();
        s.commit_system("library", c).unwrap();
        let st = crate::page::PageStructure::default();
        let (pages, c) = open_changes(&s.doc, root_id, &lib.symbols[&number], MINE, &st).unwrap();
        s.commit("open", c).unwrap();
        (s, root_id, pages)
    }

    /// The placed properties on `page`, as (property, slot), in element order.
    /// The placed properties on `page`; a rotated placement belongs to its property.
    fn placed(s: &Session, page: ObjectId) -> Vec<(String, i64)> {
        crate::graphics::elements(&s.doc, page)
            .iter()
            .filter(|o| o.class == PLACEHOLDER_CLASS && !is_rotated(o))
            .map(|o| {
                (
                    o.text(PROPERTY_KEY).to_string(),
                    o.get(SLOT_KEY).and_then(Value::as_int).unwrap_or(0),
                )
            })
            .collect()
    }

    #[test]
    fn a_library_is_laid_out_on_overview_pages_for_printing() {
        // PAGE-054: printing a library prints overview pages with every symbol in a cell,
        // captioned with its number and name.
        let (mut s, root, _) = editing(1);
        let lib = crate::symbol_starter::library();
        let st = crate::page::PageStructure::default();
        let (pages, c) = overview_changes(&s.doc, root, &lib, MINE, &st).unwrap();
        s.commit("overview", c).unwrap();
        assert!(pages.len() >= 2, "38 symbols need more than one sheet");
        // The captions, besides the symbols' own fixed texts (M, 3~ …).
        let texts: Vec<String> = pages
            .iter()
            .flat_map(|p| crate::graphics::elements(&s.doc, *p))
            .filter(|o| o.class == crate::props::class::TEXT)
            .map(|o| o.text(crate::text::CONTENT_KEY).to_string())
            .collect();
        for x in lib.symbols.values() {
            let caption = format!("{}  {}", x.number, x.name);
            assert_eq!(
                texts.iter().filter(|t| **t == caption).count(),
                1,
                "{caption}"
            );
        }
        for p in &pages {
            let name = crate::page::PageRef(s.doc.get(*p).unwrap())
                .name()
                .to_string();
            assert!(is_overview(&name), "{name}");
            assert!(parse_page_name(&name).is_none(), "not a symbol's page");
        }
        // Again, after the earlier ones are deleted; an empty library still gets a page.
        assert_eq!(overview_pages(&s.doc).len(), pages.len());
        let c = crate::page::delete_pages(&s.doc, &overview_pages(&s.doc)).unwrap();
        s.commit("delete", c).unwrap();
        let empty = crate::symbol::SymbolLibrary::new("Empty", "");
        let (pages, _) = overview_changes(&s.doc, root, &empty, MINE, &st).unwrap();
        assert_eq!(pages.len(), 1);
    }

    #[test]
    fn arrangements_are_added_shown_saved_and_deleted() {
        // MD-021, ADR-0028: an arrangement copies the placed properties shown and is shown;
        // changing it leaves the variant's own placeholders alone; both are saved; the
        // default arrangement is what components get; deleting returns the page to the
        // variant's own.
        let (mut s, _, pages) = editing(1);
        let a = pages[0];
        let own = placed(&s, a);
        assert!(!own.is_empty(), "the starter coil places the DT and more");
        assert_eq!(shown_arrangement(&s.doc, a), "");
        let c = add_arrangement(&s.doc, "Mine", a, "Compact", true).unwrap();
        s.commit_system("add", c).unwrap();
        assert_eq!(shown_arrangement(&s.doc, a), "Compact");
        assert_eq!(placed(&s, a), own, "a copy of what was shown");
        assert!(
            add_arrangement(&s.doc, "Mine", a, "Compact", false).is_err(),
            "names are unique per variant"
        );
        assert!(add_arrangement(&s.doc, "Mine", a, crate::symbol::DEFAULT_SETTING, false).is_err());
        // Only the DT in the arrangement.
        let doomed: Vec<Change> = crate::graphics::elements(&s.doc, a)
            .iter()
            .filter(|o| {
                o.class == PLACEHOLDER_CLASS
                    && o.text(PROPERTY_KEY) != crate::symbol_starter::DT_KEY
            })
            .map(|o| Change::Remove(o.id))
            .collect();
        s.commit("only the DT", doomed).unwrap();
        let symbol = symbol_of(&s.doc, "Mine", 1).unwrap();
        let compact = symbol.arrangement(VariantName::A, "Compact").unwrap();
        assert_eq!(compact.texts.len(), 1);
        assert_eq!(
            symbol.variants[&VariantName::A].texts.len(),
            own.len(),
            "untouched"
        );
        // Back to the variant's own and again: each set as it was left.
        let c = switch_arrangement(&s.doc, "Mine", a, "").unwrap();
        s.commit_system("show own", c).unwrap();
        assert_eq!(placed(&s, a), own);
        let c = switch_arrangement(&s.doc, "Mine", a, "Compact").unwrap();
        s.commit_system("show compact", c).unwrap();
        assert_eq!(placed(&s, a).len(), 1);
        // The default is what components of variant A show.
        let c = set_default_arrangement(&s.doc, "Mine", a, Some("Compact")).unwrap();
        s.commit_system("default", c).unwrap();
        let symbol = symbol_of(&s.doc, "Mine", 1).unwrap();
        assert_eq!(symbol.placeholders(VariantName::A).len(), 1);
        assert_eq!(
            symbol.placeholders(VariantName::B).len(),
            symbol.variants[&VariantName::B].texts.len()
        );
        assert!(symbol.validate().is_ok());
        assert!(set_default_arrangement(&s.doc, "Mine", a, Some("Missing")).is_err());
        // Deleting the shown arrangement shows the variant's own and drops the default.
        let c = delete_arrangement(&s.doc, "Mine", a, "Compact").unwrap();
        s.commit_system("delete", c).unwrap();
        assert_eq!(shown_arrangement(&s.doc, a), "");
        assert_eq!(placed(&s, a), own);
        let symbol = symbol_of(&s.doc, "Mine", 1).unwrap();
        assert!(symbol.arrangements.is_empty() && symbol.default_arrangements.is_empty());
        assert!(delete_arrangement(&s.doc, "Mine", a, "Compact").is_err());
        // Undo brings it back, shown.
        s.undo().unwrap();
        assert_eq!(shown_arrangement(&s.doc, a), "Compact");
    }

    #[test]
    fn variants_are_derived_and_deleted_and_points_numbered() {
        use crate::symbol::VariantName as V;
        // MD-019 acceptance: a variant made from A, turned 90° and flipped, has A's
        // connection points; variant A cannot be deleted, the others can.
        let (mut s, root, pages) = editing(1);
        let st = crate::page::PageStructure::default();
        assert_eq!(
            variants_of(&s.doc, 1),
            V::LETTERS,
            "the starter symbol has A–H"
        );
        assert!(deletable_variant(&s.doc, 1, V::A).is_err());
        let free = V::H;
        let h = deletable_variant(&s.doc, 1, free).unwrap();
        let c = crate::page::delete_pages(&s.doc, &[h]).unwrap();
        s.commit("delete", c).unwrap();
        assert!(!variants_of(&s.doc, 1).contains(&free));
        assert!(deletable_variant(&s.doc, 1, free).is_err(), "gone");
        let d = Derivation {
            source: V::A,
            target: free,
            angle: 90.0,
            flip: true,
            turn_texts: (true, false),
        };
        let (page, c) = new_variant_changes(&s.doc, root, 1, d, MINE, &st).unwrap();
        s.commit("variant", c).unwrap();
        assert_eq!(page_of(&s.doc, 1, free), Some(page));
        assert!(variants_of(&s.doc, 1).contains(&free));
        let symbol = symbol_of(&s.doc, "Mine", 1).unwrap();
        assert_eq!(
            symbol.variants[&free].points.len(),
            symbol.variants[&V::A].points.len()
        );
        let mut expected = symbol.clone();
        expected.variants.remove(&free);
        expected
            .derive_variant(V::A, free, 90.0, true, (true, false))
            .unwrap();
        assert_eq!(
            same(&symbol.variants[&free]),
            same(&expected.variants[&free])
        );
        assert!(
            new_variant_changes(&s.doc, root, 1, d, MINE, &st).is_err(),
            "it exists already"
        );
        // MD-020 acceptance: four points numbered down each column, columns left to right,
        // come out 1…4 without gaps; along the rows the order differs.
        let a = pages[0];
        let old: Vec<ObjectId> = crate::graphics::elements(&s.doc, a)
            .iter()
            .filter(|o| o.class == POINT_CLASS)
            .map(|o| o.id)
            .collect();
        s.commit("clear", old.into_iter().map(Change::Remove).collect())
            .unwrap();
        let o = Point::new(0.0, 0.0);
        let origin = crate::graphics::elements(&s.doc, a)
            .iter()
            .find(|o| o.class == ORIGIN_CLASS)
            .and_then(|o| at_of(o))
            .unwrap_or(o);
        let p = |x: f64, y: f64| Point::new(origin.x + x, origin.y + y);
        // Upper left, lower right, lower left, upper right; numbered badly.
        let corners = [p(0.0, 4.0), p(8.0, -4.0), p(0.0, -4.0), p(8.0, 4.0)];
        s.commit(
            "points",
            corners
                .iter()
                .map(|q| new_point(a, *q, Direction::Up, 9))
                .collect(),
        )
        .unwrap();
        let numbers = |s: &Session| {
            let mut v: Vec<(i64, Point)> = crate::graphics::elements(&s.doc, a)
                .iter()
                .filter(|o| o.class == POINT_CLASS)
                .map(|o| {
                    (
                        o.get(NUMBER_KEY).and_then(Value::as_int).unwrap(),
                        at_of(o).unwrap(),
                    )
                })
                .collect();
            v.sort_by_key(|(n, _)| *n);
            v
        };
        let c = number_points(&s.doc, a, Numbering::Columns);
        s.commit("number", c).unwrap();
        assert_eq!(
            numbers(&s),
            [
                (1, corners[0]),
                (2, corners[2]),
                (3, corners[3]),
                (4, corners[1])
            ]
        );
        assert!(
            number_points(&s.doc, a, Numbering::Columns).is_empty(),
            "numbered already"
        );
        let c = number_points(&s.doc, a, Numbering::Rows);
        s.commit("number", c).unwrap();
        assert_eq!(
            numbers(&s),
            [
                (1, corners[0]),
                (2, corners[3]),
                (3, corners[2]),
                (4, corners[1])
            ]
        );
    }

    #[test]
    fn checking_repairs_numbers_and_overlaps_and_reports_counts() {
        // MD-024 acceptance: variants with 2 and 3 connection points produce a message;
        // duplicate numbers and a point lying on another are repaired.
        let (mut s, _, pages) = editing(1);
        assert_eq!(check(&s.doc, "Mine", 1).unwrap(), Check::default(), "clean");
        // Variant B gets a third point, with the number of the first, and another on top.
        let b = pages[1];
        let origin = crate::graphics::elements(&s.doc, b)
            .iter()
            .find(|o| o.class == ORIGIN_CLASS)
            .and_then(|o| at_of(o))
            .unwrap();
        let p = Point::new(origin.x + 5.0, origin.y);
        s.commit(
            "points",
            vec![
                new_point(b, p, Direction::Right, 1),
                new_point(b, p, Direction::Right, 7),
            ],
        )
        .unwrap();
        let found = check(&s.doc, "Mine", 1).unwrap();
        assert!(
            found.repairs.iter().any(|c| matches!(c, Change::Remove(_))),
            "the overlap"
        );
        s.commit("repair", found.repairs).unwrap();
        let again = check(&s.doc, "Mine", 1).unwrap();
        assert!(again.repairs.is_empty(), "repaired");
        assert_eq!(
            again.messages,
            ["Variant B has 3 connection point(s), variant A 2"],
        );
        let numbers: Vec<i64> = crate::graphics::elements(&s.doc, b)
            .iter()
            .filter(|o| o.class == POINT_CLASS)
            .filter_map(|o| o.get(NUMBER_KEY).and_then(Value::as_int))
            .collect();
        let mut sorted = numbers.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, [1, 2, 3], "numbered without gaps or duplicates");
        // A page deleted in the page navigator can take variant A along: reported.
        let c = crate::page::delete_pages(&s.doc, &[pages[0]]).unwrap();
        s.commit("delete", c).unwrap();
        assert!(
            check(&s.doc, "Mine", 1)
                .unwrap()
                .messages
                .contains(&"The symbol has no variant A".to_string())
        );
    }

    fn at_of(o: &Object) -> Option<Point> {
        super::at(o)
    }

    #[test]
    fn a_variant_round_trips_through_its_page() {
        // ADR-0027: every variant of the starter library comes back as it went, also with
        // its insertion point moved.
        let lib = crate::symbol_starter::library();
        let mut s = Session::new(Document::new(), crate::props::PropertyRegistry::builtin());
        for symbol in lib.symbols.values() {
            for v in symbol.variants.values() {
                let page = Object::new(crate::props::class::PAGE);
                let id = page.id;
                s.commit("page", vec![Change::Insert(page)]).unwrap();
                s.commit("variant", page_changes(id, v, Point::new(100.0, 50.0)))
                    .unwrap();
                let back = variant_of(&s.doc, id).unwrap();
                // Shifting to the insertion point and back may round away float noise of
                // derived variants (2.9999999999999996 comes back as 3).
                assert_eq!(same(&back), same(v), "symbol {}", symbol.number);
            }
        }
        // MD-020, MD-021: rotated placements and the variant's contact image come back too.
        let coil = &lib.symbols[&1].variants[&crate::symbol::VariantName::A];
        assert!(coil.texts.iter().any(|t| t.rotated.is_some()));
        let with_image = crate::symbol::Variant {
            contact_image: Some(crate::contact_image::ContactImage {
                alignment: 1,
                auto: false,
                offset: (4.0, -6.0),
                ..Default::default()
            }),
            ..coil.clone()
        };
        let page = Object::new(crate::props::class::PAGE);
        let id = page.id;
        s.commit("page", vec![Change::Insert(page)]).unwrap();
        s.commit(
            "variant",
            page_changes(id, &with_image, Point::new(20.0, 20.0)),
        )
        .unwrap();
        let back = variant_of(&s.doc, id).unwrap();
        assert_eq!(back.contact_image, with_image.contact_image);
        assert_eq!(back.texts, coil.texts);
        // Moving everything, the insertion point included, changes nothing.
        let symbol = lib.symbols.values().next().unwrap();
        let v = symbol.variants.values().next().unwrap();
        let page = Object::new(crate::props::class::PAGE);
        let id = page.id;
        s.commit("page", vec![Change::Insert(page)]).unwrap();
        let shift = Transform::translate(Point::new(30.0, -12.0));
        let moved: Vec<Change> = page_changes(id, v, Point::new(0.0, 0.0))
            .into_iter()
            .map(|c| match c {
                Change::Insert(mut o) => {
                    let s = crate::graphics::shape_of(&o).unwrap().transform(&shift);
                    o.props
                        .insert_raw(crate::graphics::GEOMETRY_KEY, 0, Value::Shape(s));
                    Change::Insert(o)
                }
                c => c,
            })
            .collect();
        s.commit("moved", moved).unwrap();
        let back = variant_of(&s.doc, id).unwrap();
        assert_eq!(back.points, v.points);
        assert_eq!(back.texts, v.texts);
    }
}
