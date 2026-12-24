//! Outlines as pages of the outline-editing project (ADR-0250; spec MD-054…059, MFG-006):
//! the drawing elements become graphical elements, blocks of them blocks, and the origin,
//! the outline definition points, the NC records with their drill holes and fins elements
//! of their own, so that every tool of the graphical editor works on them. The type, the
//! description and where the outline stands on the page are a property of the page.
//! [`outline_of`] reads the page back.

use seized_geom::{Point, Shape, Transform, pt};

use crate::command::Change;
use crate::graphics::{GEOMETRY_KEY, shape_of};
use crate::object::{Document, Object, ObjectId};
use crate::outline::{
    self as ol, Approach, DefinitionPoint, Element, Fin, Kind, NcRecord, Outline, PointKind,
};
use crate::props::class;
use crate::value::Value;

/// The outline's origin, a red circle (MD-055).
pub const ORIGIN_CLASS: &str = "outline_origin";
/// An outline definition point (MD-055, PRPA-030).
pub const POINT_CLASS: &str = "outline_definition_point";
/// An NC record, at its start point (MD-058).
pub const RECORD_CLASS: &str = "outline_nc_record";
/// A drill hole of an NC record.
pub const DRILL_CLASS: &str = "outline_nc_drill";
/// A fin of an NC record.
pub const FIN_CLASS: &str = "outline_nc_fin";
/// The classes only outline pages have.
pub const CLASSES: [&str; 5] = [
    ORIGIN_CLASS,
    POINT_CLASS,
    RECORD_CLASS,
    DRILL_CLASS,
    FIN_CLASS,
];

pub const KIND_KEY: &str = "outline_pt.kind";
pub const COUNTER_KEY: &str = "outline_pt.counter";
pub const SUBCOUNTER_KEY: &str = "outline_pt.subcounter";
/// A guide rail with alignment's direction, degrees.
pub const DIRECTION_KEY: &str = "outline_pt.direction";
/// What a record, drill hole or fin holds, as TOML.
pub const NC_KEY: &str = "outline_nc_data";
/// On an outline page: its type, description and place, as TOML.
pub const OUTLINE_KEY: &str = "outline_editor_outline";
/// On an outline page: the machine of the NC record shown (MFG-006, Next and Previous).
pub const SHOWN_KEY: &str = "outline_editor_record";

/// The arrangement subject of definition points, which have no symbol (as ADR-0103).
pub const ARRANGEMENT_LIBRARY: &str = "<outline definition point>";
/// How long the arrow showing a guide rail's direction is, mm.
pub const ARROW: f64 = 8.0;
const NAME: &str = "outline_pt.outline_definition_point_name";
const TYPE: &str = "outline_pt.outline_definition_point_type";

/// What an outline page keeps besides its elements.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Header {
    pub kind: Kind,
    #[serde(default)]
    pub description: String,
    /// Where the outline's zero point stands on the page.
    pub offset: Point,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct RecordData {
    machine: String,
    description: String,
    cutter: f64,
    approach: Approach,
}

/// A drill hole's diameter or a fin's width, and the machine whose record it is in.
#[derive(serde::Serialize, serde::Deserialize)]
struct SizeData {
    machine: String,
    size: f64,
}

fn point_element(class: &str, page: ObjectId, at: Point) -> Object {
    let mut o = Object::new(class);
    o.parent = Some(page);
    o.props
        .insert_raw(GEOMETRY_KEY, 0, Value::Shape(Shape::Point { at }));
    o
}

fn text<T: serde::Serialize>(v: &T) -> Value {
    Value::Text(toml::to_string(v).expect("outline data serialises"))
}

/// Where point element `o` stands.
pub fn at_of(o: &Object) -> Option<Point> {
    match shape_of(o)? {
        Shape::Point { at } => Some(*at),
        _ => None,
    }
}

/// Definition point `p` as an element of `page`, where it says.
pub fn new_point(page: ObjectId, p: &DefinitionPoint) -> Change {
    let mut o = point_element(POINT_CLASS, page, p.at);
    let props = &mut o.props;
    props.insert_raw(KIND_KEY, 0, Value::Text(p.kind.id().into()));
    props.insert_raw(COUNTER_KEY, 0, Value::Int(p.counter.into()));
    if p.sub > 0 {
        props.insert_raw(SUBCOUNTER_KEY, 0, Value::Int(p.sub.into()));
    }
    if let Some(d) = p.direction {
        props.insert_raw(DIRECTION_KEY, 0, Value::Dec(d));
    }
    if crate::arrangement::Arrangement::from_text(&p.display).is_some() {
        props.insert_raw(crate::arrangement::KEY, 0, Value::Text(p.display.clone()));
    } else if !p.display.is_empty() {
        props.insert_raw(
            crate::project_arrangements::REF_KEY,
            0,
            Value::Text(p.display.clone()),
        );
    }
    Change::Insert(o)
}

/// Element `o` as a definition point, where it stands on the page.
pub fn point(o: &Object) -> Option<DefinitionPoint> {
    if o.class != POINT_CLASS {
        return None;
    }
    let int = |k: &str| o.get(k).and_then(Value::as_int).unwrap_or(0);
    let kind = PointKind::from_id(o.text(KIND_KEY))?;
    let own = o.text(crate::arrangement::KEY);
    Some(DefinitionPoint {
        kind,
        counter: int(COUNTER_KEY).try_into().unwrap_or(1),
        sub: int(SUBCOUNTER_KEY).try_into().unwrap_or(0),
        at: at_of(o)?,
        direction: (kind == PointKind::GuideRailAligned)
            .then(|| crate::format::number(o, DIRECTION_KEY).unwrap_or(0.0)),
        display: if own.is_empty() {
            o.text(crate::project_arrangements::REF_KEY).to_string()
        } else {
            own.to_string()
        },
    })
}

/// The definition points of `page`, with their elements.
pub fn points(doc: &Document, page: ObjectId) -> Vec<(ObjectId, DefinitionPoint)> {
    crate::graphics::elements(doc, page)
        .into_iter()
        .filter_map(|o| Some((o.id, point(o)?)))
        .collect()
}

/// NC record `r` as an element of `page` at its start point, without its holes and fins.
pub fn new_record(page: ObjectId, r: &NcRecord) -> Change {
    let mut o = point_element(RECORD_CLASS, page, r.start);
    o.props.insert_raw(NC_KEY, 0, record_value(r));
    Change::Insert(o)
}

fn record_value(r: &NcRecord) -> Value {
    text(&RecordData {
        machine: r.machine.clone(),
        description: r.description.clone(),
        cutter: r.cutter,
        approach: r.approach,
    })
}

/// Element `o` as an NC record, without its holes and fins.
pub fn record(o: &Object) -> Option<NcRecord> {
    if o.class != RECORD_CLASS {
        return None;
    }
    let d: RecordData = toml::from_str(o.text(NC_KEY)).ok()?;
    Some(NcRecord {
        machine: d.machine,
        description: d.description,
        cutter: d.cutter,
        approach: d.approach,
        start: at_of(o)?,
        drills: Vec::new(),
        fins: Vec::new(),
    })
}

/// A drill hole of `diameter` in the record of `machine`, at `at`.
pub fn new_drill(page: ObjectId, machine: &str, at: Point, diameter: f64) -> Change {
    sized(DRILL_CLASS, page, machine, at, diameter)
}

/// A fin of `width` in the record of `machine`, at `at`.
pub fn new_fin(page: ObjectId, machine: &str, at: Point, width: f64) -> Change {
    sized(FIN_CLASS, page, machine, at, width)
}

fn sized(class: &str, page: ObjectId, machine: &str, at: Point, size: f64) -> Change {
    let mut o = point_element(class, page, at);
    let machine = machine.to_string();
    o.props
        .insert_raw(NC_KEY, 0, text(&SizeData { machine, size }));
    Change::Insert(o)
}

/// The machine and the diameter or width of drill hole or fin element `o`.
pub fn size_of(o: &Object) -> Option<(String, f64)> {
    if o.class != DRILL_CLASS && o.class != FIN_CLASS {
        return None;
    }
    let d: SizeData = toml::from_str(o.text(NC_KEY)).ok()?;
    Some((d.machine, d.size))
}

/// The change giving drill hole or fin `o` the diameter or width `size`.
pub fn set_size(o: &Object, size: f64) -> Option<Change> {
    let (machine, _) = size_of(o)?;
    Some(Change::set(o.id, NC_KEY, text(&SizeData { machine, size })))
}

/// The changes giving record element `id` the machine, description, cutter and approach of
/// `r`; the holes and fins follow a new machine.
pub fn set_record(doc: &Document, id: ObjectId, r: &NcRecord) -> Vec<Change> {
    let Some(old) = doc.get(id).and_then(record) else {
        return Vec::new();
    };
    let page = doc.get(id).and_then(|o| o.parent);
    let mut out = vec![Change::set(id, NC_KEY, record_value(r))];
    let Some(page) = page.filter(|_| old.machine != r.machine) else {
        return out;
    };
    for o in doc.children(page) {
        if let Some((machine, size)) = size_of(o)
            && machine == old.machine
        {
            let machine = r.machine.clone();
            out.push(Change::set(o.id, NC_KEY, text(&SizeData { machine, size })));
        }
    }
    if doc
        .get(page)
        .is_some_and(|p| p.text(SHOWN_KEY) == old.machine)
    {
        out.push(show_record(page, &r.machine));
    }
    out
}

/// The machines of the NC records on `page`, in their order.
pub fn machines(doc: &Document, page: ObjectId) -> Vec<String> {
    crate::graphics::elements(doc, page)
        .into_iter()
        .filter_map(|o| Some(record(o)?.machine))
        .collect()
}

/// The machine of the record `page` shows (MFG-006): the one chosen, else the first.
pub fn shown_record(doc: &Document, page: ObjectId) -> Option<String> {
    let all = machines(doc, page);
    let chosen = doc.get(page)?.text(SHOWN_KEY);
    let i = all.iter().position(|m| m == chosen).unwrap_or(0);
    all.into_iter().nth(i)
}

/// The change making `page` show the record of `machine`.
pub fn show_record(page: ObjectId, machine: &str) -> Change {
    Change::set(page, SHOWN_KEY, Value::Text(machine.to_string()))
}

/// Next or previous record (MFG-006): the machine of the one after, or before, the one shown,
/// round the end. None with fewer than two.
pub fn neighbour_record(doc: &Document, page: ObjectId, forward: bool) -> Option<String> {
    let all = machines(doc, page);
    if all.len() < 2 {
        return None;
    }
    let shown = shown_record(doc, page)?;
    let i = all.iter().position(|m| *m == shown)?;
    let step = if forward { 1 } else { all.len() - 1 };
    all.get((i + step) % all.len()).cloned()
}

/// Whether element `o` belongs to a record that is not the one its page shows.
pub fn is_hidden(doc: &Document, o: &Object) -> bool {
    let machine = record(o)
        .map(|r| r.machine)
        .or_else(|| size_of(o).map(|(m, _)| m));
    match (machine, o.parent) {
        (Some(m), Some(page)) => shown_record(doc, page).is_some_and(|s| s != m),
        _ => false,
    }
}

/// The page grid outlines are placed on, mm: whole so that whole coordinates stay whole.
const PLACE: f64 = 4.0;
/// Where an outline's lower left corner comes to stand.
const MARGIN: f64 = 40.0;

/// Where the zero point of `o` stands on its page: everything lies right of and above the
/// sheet's corner.
fn offset_of(o: &Outline) -> Point {
    let shapes =
        |e: &Element| -> Vec<Shape> { flat(e).into_iter().filter_map(Element::shape).collect() };
    let mut min = o.origin;
    for b in o.elements.iter().flat_map(shapes).map(|s| s.bounds()) {
        min = pt(min.x.min(b.min.x), min.y.min(b.min.y));
    }
    let whole = |v: f64| ((MARGIN - v) / PLACE).ceil() * PLACE;
    pt(whole(min.x), whole(min.y))
}

/// The elements in `e`, those of nested blocks alone.
fn flat(e: &Element) -> Vec<&Element> {
    match e {
        Element::Block { elements } => elements.iter().flat_map(flat).collect(),
        e => vec![e],
    }
}

/// The changes putting outline `o` on empty `page` (scale 1:1).
pub fn page_changes(page: ObjectId, o: &Outline) -> Vec<Change> {
    let offset = offset_of(o);
    let t = Transform::translate(offset);
    let header = Header {
        kind: o.kind(),
        description: o.description.clone(),
        offset,
    };
    let mut out = vec![set_header(page, &header)];
    for e in &o.elements {
        element_changes(page, &e.transform(&t), &mut out);
    }
    out.push(Change::Insert(point_element(
        ORIGIN_CLASS,
        page,
        o.origin + offset,
    )));
    for p in &o.points {
        let at = p.at + offset;
        out.push(new_point(page, &DefinitionPoint { at, ..p.clone() }));
    }
    for r in &o.records {
        let start = r.start + offset;
        out.push(new_record(page, &NcRecord { start, ..r.clone() }));
        for (at, d) in &r.drills {
            out.push(new_drill(page, &r.machine, *at + offset, *d));
        }
        for f in &r.fins {
            out.push(new_fin(page, &r.machine, f.at + offset, f.width));
        }
    }
    out
}

/// Inserts `e` on `page`, a block with what it holds; the ids of what was made.
fn element_changes(page: ObjectId, e: &Element, out: &mut Vec<Change>) -> Option<ObjectId> {
    if let Element::Block { elements } = e {
        let units: Vec<ObjectId> = elements
            .iter()
            .filter_map(|e| element_changes(page, e, out))
            .collect();
        if units.is_empty() {
            return None;
        }
        let (id, changes) = crate::groups::group(page, &units, Some("Block"));
        out.extend(changes);
        return Some(id);
    }
    let (id, c) = crate::graphics::new_element(page, e.shape()?);
    out.push(c);
    Some(id)
}

/// The change storing header `h` on `page`.
pub fn set_header(page: ObjectId, h: &Header) -> Change {
    Change::set(page, OUTLINE_KEY, text(h))
}

/// The header kept on `page`; none when it is no outline page.
pub fn header_of(doc: &Document, page: ObjectId) -> Option<Header> {
    toml::from_str(doc.get(page)?.text(OUTLINE_KEY)).ok()
}

/// Whether `o` is an outline page of the editing project.
pub fn is_outline_page(o: &Object) -> bool {
    !o.text(OUTLINE_KEY).is_empty()
}

/// Whether element `o` is only there on outline pages.
pub fn is_outline_element(o: &Object) -> bool {
    CLASSES.contains(&o.class.as_str())
}

/// The outline drawn on `page`, in stacking order, blocks as blocks. Groups are not kept:
/// they only help while drawing.
pub fn outline_of(doc: &Document, page: ObjectId) -> Result<Outline, String> {
    let h = header_of(doc, page).ok_or("Open an outline first")?;
    let back = Transform::translate(pt(-h.offset.x, -h.offset.y));
    let own = |p: Point| crate::outline::tidy(back.apply(p));
    let mut o = Outline::new(h.kind);
    o.description = h.description;
    let all = crate::graphics::elements(doc, page);
    let mut blocks: Vec<ObjectId> = Vec::new();
    for e in &all {
        if let Some(p) = point(e) {
            let at = own(p.at);
            o.points.push(DefinitionPoint { at, ..p });
        } else if let Some(r) = record(e) {
            let start = own(r.start);
            o.records.push(NcRecord { start, ..r });
        } else if e.class == ORIGIN_CLASS {
            o.origin = at_of(e).map_or(o.origin, own);
        } else if e.class == class::GRAPHICAL_ELEMENT {
            // The outermost block it is in stands for it, once.
            let unit = crate::groups::unit_of(doc, e.id, false);
            if unit == e.id {
                o.elements.extend(drawn(e, &back));
            } else if !blocks.contains(&unit) {
                blocks.push(unit);
                let elements = crate::groups::members(doc, unit)
                    .into_iter()
                    .filter_map(|id| drawn(doc.get(id)?, &back))
                    .collect();
                o.elements.push(Element::Block { elements });
            }
        }
    }
    for e in &all {
        let (Some((machine, size)), Some(at)) = (size_of(e), at_of(e)) else {
            continue;
        };
        let at = own(at);
        if let Some(r) = o.records.iter_mut().find(|r| r.machine == machine) {
            if e.class == DRILL_CLASS {
                r.drills.push((at, size));
            } else {
                r.fins.push(Fin { at, width: size });
            }
        }
    }
    Ok(o)
}

fn drawn(e: &Object, back: &Transform) -> Option<Element> {
    Element::of_shape(&shape_of(e)?.transform(back)).map(Element::tidy)
}

/// What on `page` an outline file cannot keep, by its kind's name, and how many.
pub fn not_kept(doc: &Document, page: ObjectId) -> Vec<(&'static str, usize)> {
    let mut out: Vec<(&'static str, usize)> = Vec::new();
    for e in crate::graphics::elements(doc, page) {
        let kept = is_outline_element(e)
            || (e.class == class::GRAPHICAL_ELEMENT
                && shape_of(e).is_some_and(|s| Element::of_shape(s).is_some()));
        if !kept {
            let name = crate::graphics::kind_name(e);
            match out.iter_mut().find(|(n, _)| *n == name) {
                Some((_, n)) => *n += 1,
                None => out.push((name, 1)),
            }
        }
    }
    out
}

/// Clean up (MD-059): the elements an outline must not have removed, blocks dissolved. The
/// changes and how many elements go.
pub fn clean_up(doc: &Document, page: ObjectId) -> (Vec<Change>, usize) {
    let mut out = Vec::new();
    let mut removed = 0;
    for e in crate::graphics::elements(doc, page) {
        let legal = is_outline_element(e)
            || (e.class == class::GRAPHICAL_ELEMENT
                && shape_of(e)
                    .and_then(Element::of_shape)
                    .is_some_and(|e| e.legal()));
        if !legal {
            out.push(Change::Remove(e.id));
            removed += 1;
        } else if crate::groups::group_of(e).is_some() {
            out.push(Change::SetProp {
                id: e.id,
                key: crate::groups::GROUP_KEY.into(),
                slot: 0,
                value: None,
            });
        }
    }
    let groups = doc.children(page).filter(|o| crate::groups::is_group(o));
    out.extend(groups.map(|g| Change::Remove(g.id)));
    (out, removed)
}

/// The next definition point of `kind` on `page` at `at` (MD-055), numbered.
pub fn next_point(
    doc: &Document,
    page: ObjectId,
    kind: PointKind,
    at: Point,
    direction: f64,
) -> Result<DefinitionPoint, String> {
    let h = header_of(doc, page).ok_or("Open an outline first")?;
    if h.kind != Kind::Extrusion {
        return Err("Outline definition points are for extrusion outlines".into());
    }
    let there: Vec<DefinitionPoint> = points(doc, page).into_iter().map(|(_, p)| p).collect();
    let (counter, sub) = ol::next_number(&there, kind);
    Ok(DefinitionPoint {
        kind,
        counter,
        sub,
        at,
        direction: (kind == PointKind::GuideRailAligned).then_some(direction),
        display: String::new(),
    })
}

/// What placing `p` on `page` is warned about (MD-055): its pair off one straight segment or
/// round the outline the wrong way.
pub fn point_warning(doc: &Document, page: ObjectId, p: &DefinitionPoint) -> Option<String> {
    let mut o = outline_of(doc, page).ok()?;
    let h = header_of(doc, page)?;
    let at = p.at - h.offset;
    o.points
        .retain(|q| (q.kind, q.counter) == (p.kind, p.counter) && q.sub != p.sub);
    o.points.push(DefinitionPoint { at, ..p.clone() });
    ol::pair_issues(&o).into_iter().next()
}

/// The properties `o` takes with it when it is turned or mirrored by `t`: a guide rail's
/// direction (MD-055).
pub fn transform_props(o: &Object, t: &Transform) -> Vec<(&'static str, Value)> {
    let Some(d) = point(o).and_then(|p| p.direction) else {
        return Vec::new();
    };
    let v = t.apply(Point::ORIGIN.polar(1.0, d)) - t.apply(Point::ORIGIN);
    vec![(DIRECTION_KEY, Value::Dec(v.angle()))]
}

/// What the arrangements of definition points are bound to.
pub fn arrangement_subject() -> crate::component::SymbolRef {
    crate::component::SymbolRef {
        library: ARRANGEMENT_LIBRARY.into(),
        number: 0,
        variant: crate::symbol::VariantName::A,
    }
}

/// `properties` below each other beside the point they belong to.
pub(crate) fn arranged(properties: &[&str]) -> crate::arrangement::Arrangement {
    use crate::format::Choice;
    let placed = |(k, property): (usize, &&str)| {
        let mut p = crate::arrangement::PlacedProperty::of(&crate::symbol::Placeholder {
            property: property.to_string(),
            slot: 0,
            at: pt(2.0, 2.0 - 3.5 * k as f64),
            align: crate::text::Alignment::MiddleLeft.code(),
            angle: 0.0,
            rotated: None,
        });
        p.size = Some(2.5);
        p
    };
    crate::arrangement::Arrangement {
        variant: crate::symbol::VariantName::A,
        properties: properties.iter().enumerate().map(placed).collect(),
    }
}

/// What definition point `o` shows of its properties (MD-055, the Display tab): by default
/// its name; the predefined sets show its type too, or nothing.
pub fn arrangements(doc: &Document, o: &Object) -> crate::component::Arrangements {
    let predefined = vec![
        ("Name and type".to_string(), arranged(&[NAME, TYPE])),
        ("Hidden".to_string(), arranged(&[])),
    ];
    crate::component::resolve(doc, o, arrangement_subject(), arranged(&[NAME]), predefined)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;

    fn page(o: &Outline) -> (Session, ObjectId) {
        let mut s = Session::new(Document::new(), crate::props::PropertyRegistry::standard());
        let root = Object::new(class::PROJECT);
        let mut page = Object::new(class::PAGE);
        page.parent = Some(root.id);
        let id = page.id;
        s.commit_system("p", vec![Change::Insert(root), Change::Insert(page)])
            .unwrap();
        s.commit("outline", page_changes(id, o)).unwrap();
        (s, id)
    }

    fn rect(w: f64, h: f64) -> Element {
        Element::Rectangle {
            corner: pt(0.0, 0.0),
            width: w,
            height: h,
        }
    }

    #[test]
    fn an_outline_survives_its_page() {
        // MD-054, MD-055, MD-058: elements with arcs, blocks, the origin, points, records.
        let mut o = Outline::new(Kind::Nc);
        o.description = "Slot".into();
        o.origin = pt(-3.0, 7.0);
        o.elements = vec![
            rect(100.0, 50.0),
            Element::Polyline {
                points: vec![pt(5.0, 5.0), pt(9.0, 5.0), pt(9.0, 8.0)],
                closed: true,
                bulges: vec![0.0, 1.0, 0.0],
            },
            Element::Block {
                elements: vec![Element::Circle {
                    center: pt(20.0, 20.0),
                    radius: 3.0,
                }],
            },
        ];
        o.records.push(NcRecord {
            machine: "perforex_bc".into(),
            description: "d".into(),
            cutter: 4.0,
            approach: Approach::Straight(2.0),
            start: pt(50.0, 0.0),
            drills: vec![(pt(1.0, 1.0), 5.0)],
            fins: vec![Fin {
                at: pt(100.0, 25.0),
                width: 4.0,
            }],
        });
        let (s, id) = page(&o);
        assert_eq!(outline_of(&s.doc, id).unwrap(), o);
        let mut e = Outline::new(Kind::Extrusion);
        e.elements = vec![rect(35.0, 7.5)];
        ol::add_point(
            &mut e,
            PointKind::GuideRailAligned,
            pt(0.0, 0.0),
            Some(90.0),
        )
        .unwrap();
        ol::add_point(&mut e, PointKind::MountingSurface, pt(0.0, 7.5), None).unwrap();
        e.points[1].display = "Hidden".into();
        let (s, id) = page(&e);
        assert_eq!(outline_of(&s.doc, id).unwrap(), e);
        // Everything lies on the sheet.
        for x in crate::graphics::elements(&s.doc, id) {
            let b = shape_of(x).unwrap().bounds();
            assert!(b.min.x >= MARGIN && b.min.y >= MARGIN);
        }
    }

    #[test]
    fn clean_up_removes_a_spline_and_dissolves_blocks() {
        // MD-059 AC.
        let mut o = Outline::new(Kind::Extrusion);
        o.elements = vec![
            Element::Block {
                elements: vec![rect(10.0, 10.0)],
            },
            Element::Spline {
                points: vec![pt(0.0, 0.0), pt(1.0, 5.0), pt(9.0, 5.0), pt(10.0, 0.0)],
            },
        ];
        let (mut s, id) = page(&o);
        let (changes, removed) = clean_up(&s.doc, id);
        assert_eq!(removed, 1);
        s.commit("clean", changes).unwrap();
        let o = outline_of(&s.doc, id).unwrap();
        assert_eq!(o.elements, vec![rect(10.0, 10.0)]);
        assert!(ol::check(&o).is_empty());
    }

    #[test]
    fn records_are_shown_one_at_a_time_and_a_renamed_one_takes_its_holes_along() {
        // MFG-006: Next and Previous.
        let mut o = Outline::new(Kind::Nc);
        o.elements = vec![rect(100.0, 50.0)];
        for machine in ["perforex_bc", "steinhauer"] {
            let r = NcRecord {
                machine: machine.into(),
                description: String::new(),
                cutter: 4.0,
                approach: Approach::TangentialArc,
                start: pt(50.0, 0.0),
                drills: vec![(pt(1.0, 1.0), 5.0)],
                fins: Vec::new(),
            };
            ol::add_record(&mut o, r).unwrap();
        }
        let (mut s, id) = page(&o);
        assert_eq!(shown_record(&s.doc, id).as_deref(), Some("perforex_bc"));
        let next = neighbour_record(&s.doc, id, true).unwrap();
        assert_eq!(next, "steinhauer");
        s.commit("next", vec![show_record(id, &next)]).unwrap();
        assert_eq!(
            neighbour_record(&s.doc, id, true).as_deref(),
            Some("perforex_bc")
        );
        let hidden = |s: &Session| {
            let all = crate::graphics::elements(&s.doc, id);
            all.into_iter().filter(|o| is_hidden(&s.doc, o)).count()
        };
        assert_eq!(hidden(&s), 2, "the other record and its hole");
        let (e, r) = crate::graphics::elements(&s.doc, id)
            .into_iter()
            .find_map(|o| Some((o.id, record(o).filter(|r| r.machine == "steinhauer")?)))
            .unwrap();
        let machine = "perforex_lc".to_string();
        let changes = set_record(&s.doc, e, &NcRecord { machine, ..r });
        s.commit("machine", changes).unwrap();
        assert_eq!(shown_record(&s.doc, id).as_deref(), Some("perforex_lc"));
        let o = outline_of(&s.doc, id).unwrap();
        assert_eq!(o.records[1].machine, "perforex_lc");
        assert_eq!(o.records[1].drills.len(), 1);
    }

    #[test]
    fn a_mounting_surface_placed_the_wrong_way_round_is_warned_at_once() {
        // MD-055 AC; a turned guide rail turns its direction.
        let mut o = Outline::new(Kind::Extrusion);
        o.elements = vec![rect(100.0, 50.0)];
        let (mut s, id) = page(&o);
        let off = header_of(&s.doc, id).unwrap().offset;
        let kind = PointKind::MountingSurface;
        let p1 = next_point(&s.doc, id, kind, pt(90.0, 50.0) + off, 0.0).unwrap();
        assert_eq!(p1.name(), "mounting surface 1.1");
        s.commit("p1", vec![new_point(id, &p1)]).unwrap();
        let p2 = next_point(&s.doc, id, kind, pt(10.0, 50.0) + off, 0.0).unwrap();
        assert_eq!(p2.name(), "mounting surface 1.2");
        let w = point_warning(&s.doc, id, &p2).unwrap();
        assert!(w.contains("counter-clockwise"), "{w}");
        let rail = next_point(&s.doc, id, PointKind::GuideRailAligned, off, 0.0).unwrap();
        let Change::Insert(rail) = new_point(id, &rail) else {
            unreachable!()
        };
        let turned = transform_props(&rail, &Transform::rotate(90.0, off));
        assert!(matches!(turned[0].1, Value::Dec(d) if (d - 90.0).abs() < 1e-9));
    }
}
