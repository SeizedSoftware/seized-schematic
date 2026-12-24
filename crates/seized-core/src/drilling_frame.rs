//! Drilling pattern frames (T8.23, ADR-0139; spec MFG-037, MFG-038, EDT-026~): frames
//! drawn in macro projects around an item's drawing, their origin and members, and the
//! drilling pattern generated from the members' layers, user outlines written as NC
//! outline files.

use seized_geom::{Point, Shape};

use crate::command::Change;
use crate::drilling::{self as dr, Cutout, DrillType, Subtype};
use crate::format::Choice;
use crate::object::{Document, Object, ObjectId};
use crate::outline::{self as ol, Outline};
use crate::value::Value;

pub const CLASS: &str = "drilling_pattern_frame";
pub const NAME_KEY: &str = "drilling_frame.name";
pub const DESCRIPTION_KEY: &str = "drilling_frame.description";
/// Where its outline NC files go, below the macros folder; empty for the folder itself.
pub const DIRECTORY_KEY: &str = "drilling_frame.outline_directory";
pub const MANUAL_KEY: &str = "drilling_frame.manual_object_assignment";
pub const MEMBERS_KEY: &str = "drilling_frame.assigned_objects";
pub const ORIGIN_ACTIVE_KEY: &str = "drilling_frame.origin_active";
/// The custom origin, `x,y`.
pub const ORIGIN_KEY: &str = "drilling_frame.origin";

/// The reserved layers (MFG-038), by project setting and default name.
pub const LAYER_SETTINGS: [(&str, &str); 4] = [
    ("project.nc_dxf.layer_items", "NC_ITEMS"),
    ("project.nc_dxf.layer_drill_holes", "NC_DRILL"),
    ("project.nc_dxf.layer_threaded_holes", "NC_THREAD"),
    ("project.nc_dxf.layer_outlines", "NC_OUTLINE"),
];

/// What the property arrangements of drilling pattern frames are bound to (MFG-037).
pub fn arrangement_subject() -> crate::component::SymbolRef {
    crate::component::SymbolRef {
        library: "<drilling pattern frame>".into(),
        number: 0,
        variant: crate::symbol::VariantName::A,
    }
}

/// What frame `o` shows of its properties, from its upper left corner on: its name; the
/// predefined sets show its description too, or nothing.
pub fn arrangements(doc: &Document, o: &Object) -> crate::component::Arrangements {
    use crate::outline_page::arranged;
    let predefined = vec![
        (
            "Name and description".to_string(),
            arranged(&[NAME_KEY, DESCRIPTION_KEY]),
        ),
        ("Hidden".to_string(), arranged(&[])),
    ];
    crate::component::resolve(
        doc,
        o,
        arrangement_subject(),
        arranged(&[NAME_KEY]),
        predefined,
    )
}

/// The custom origin of frame `f`, if it is active (MFG-037).
pub fn custom_origin(f: &Object) -> Option<Point> {
    let (x, y) = f
        .text(ORIGIN_KEY)
        .split_once(',')
        .filter(|_| flag(f, ORIGIN_ACTIVE_KEY))?;
    Some(Point::new(x.trim().parse().ok()?, y.trim().parse().ok()?))
}

/// Whether `o` is a drilling pattern frame.
pub fn is(o: &Object) -> bool {
    o.class == CLASS
}

/// A new frame on `page` with outline `shape`, a rectangle or polygon (MFG-037, EDT-026);
/// only in macro projects.
pub fn new(
    page: ObjectId,
    shape: Shape,
    name: &str,
    macro_project: bool,
) -> Result<(ObjectId, Change), String> {
    if !macro_project {
        return Err("Drilling pattern frames are inserted in macro projects".into());
    }
    if !shape.is_closed() || !matches!(shape, Shape::Rectangle { .. } | Shape::Polyline { .. }) {
        return Err("Draw the frame as a rectangle or a closed polyline".into());
    }
    if name.trim().is_empty() {
        return Err("A drilling pattern frame needs a name".into());
    }
    let mut o = Object::new(CLASS);
    o.parent = Some(page);
    o.props
        .insert_raw(crate::graphics::GEOMETRY_KEY, 0, Value::Shape(shape));
    o.props
        .insert_raw(NAME_KEY, 0, Value::Text(name.trim().into()));
    o.props.insert_raw(
        crate::format::LINE_TYPE_KEY,
        0,
        Value::Int(crate::format::LineType::DashDot.code()),
    );
    Ok((o.id, Change::Insert(o)))
}

fn flag(o: &Object, k: &str) -> bool {
    matches!(o.get(k), Some(Value::Bool(true)))
}

/// The frame's members (MFG-037): its assigned objects with manual assignment, else the
/// elements its outline encloses.
pub fn members(doc: &Document, f: &Object) -> Vec<ObjectId> {
    if flag(f, MANUAL_KEY) {
        return f
            .text(MEMBERS_KEY)
            .lines()
            .filter_map(ObjectId::parse)
            .filter(|id| doc.get(*id).is_some())
            .collect();
    }
    crate::boxes::enclosed(doc, f)
}

/// Assign objects (MFG-037): `ids` become frame `f`'s members by hand; none restores the
/// automatic membership.
pub fn assign(f: ObjectId, ids: Option<&[ObjectId]>) -> Vec<Change> {
    match ids {
        Some(ids) => vec![
            Change::set(f, MANUAL_KEY, Value::Bool(true)),
            Change::set(
                f,
                MEMBERS_KEY,
                Value::Text(
                    ids.iter()
                        .map(ObjectId::to_string)
                        .collect::<Vec<_>>()
                        .join("\n"),
                ),
            ),
        ],
        None => vec![Change::set(f, MANUAL_KEY, Value::Bool(false))],
    }
}

/// The frame's origin (MFG-037): the custom one when active, else its bottom-left corner.
pub fn origin(f: &Object) -> Point {
    custom_origin(f)
        .or_else(|| Some(crate::boxes::area(f)?.bounds().min))
        .unwrap_or(Point::ORIGIN)
}

/// Move origin (MFG-037): the custom origin at `at`, made active.
pub fn move_origin(f: ObjectId, at: Point) -> Vec<Change> {
    vec![
        Change::set(f, ORIGIN_ACTIVE_KEY, Value::Bool(true)),
        Change::set(f, ORIGIN_KEY, Value::Text(format!("{},{}", at.x, at.y))),
    ]
}

/// What a frame generates (MFG-038).
#[derive(Debug, Clone, PartialEq)]
pub struct Generated {
    pub name: String,
    pub description: String,
    pub cutouts: Vec<Cutout>,
    /// User outlines: their file names (without extension) and outlines.
    pub outlines: Vec<(String, Outline)>,
    /// Members on no reserved layer, or of shapes the layer does not take.
    pub ignored: usize,
    pub messages: Vec<String>,
}

/// The reserved layers' ids in `doc` (MFG-038): items, drill holes, threaded holes,
/// outlines; none for a layer the project lacks.
pub fn layer_ids(doc: &Document, s: &crate::settings::Settings) -> [Option<i64>; 4] {
    let layers = crate::layers::Layers::of(doc);
    LAYER_SETTINGS.map(|(key, default)| {
        let name = s.text(key);
        let name = if name.trim().is_empty() {
            default
        } else {
            name.trim()
        };
        layers.by_name(name).map(|l| l.id)
    })
}

/// Generate (MFG-038): the drilling pattern frame `f`'s members give, by layer, relative to
/// its origin.
pub fn generate(doc: &Document, f: &Object, layers: [Option<i64>; 4]) -> Result<Generated, String> {
    let name = f.text(NAME_KEY).trim().to_string();
    if name.is_empty() {
        return Err("A drilling pattern frame needs a name".into());
    }
    let o = origin(f);
    let [items, drills, threads, outlines] = layers;
    let mut g = Generated {
        name: name.clone(),
        description: f.text(DESCRIPTION_KEY).to_string(),
        cutouts: Vec::new(),
        outlines: Vec::new(),
        ignored: 0,
        messages: Vec::new(),
    };
    let mut has_item = false;
    for id in members(doc, f) {
        let Some(m) = doc.get(id) else { continue };
        let (Some(shape), Some(layer)) = (crate::graphics::shape_of(m), crate::layers::layer_of(m))
        else {
            g.ignored += 1;
            continue;
        };
        let rel = |p: Point| (p.x - o.x, p.y - o.y);
        let hole = |kind, at, d: f64| Cutout {
            kind,
            subtype: Subtype::Square,
            at,
            angle: 0.0,
            dimensions: [d, 0.0, 0.0],
            outline: String::new(),
            always: false,
        };
        match shape {
            _ if Some(layer) == items => has_item = true,
            Shape::Circle { center, radius } if Some(layer) == drills => {
                g.cutouts
                    .push(hole(DrillType::Drill, rel(*center), 2.0 * radius));
            }
            Shape::Circle { center, radius } if Some(layer) == threads => {
                g.cutouts
                    .push(hole(DrillType::Thread, rel(*center), 2.0 * radius));
            }
            Shape::Rectangle {
                corner,
                width,
                height,
                angle,
            } if Some(layer) == drills => {
                let c = corner
                    .polar(*width / 2.0, *angle)
                    .polar(*height / 2.0, angle + 90.0);
                g.cutouts.push(Cutout {
                    kind: DrillType::Rectangle,
                    subtype: Subtype::Square,
                    at: rel(c),
                    angle: *angle,
                    dimensions: [*width, *height, 0.0],
                    outline: String::new(),
                    always: false,
                });
            }
            s if Some(layer) == outlines => {
                if !s.is_closed() {
                    g.messages
                        .push("An outline on the outline layer is not closed".into());
                    continue;
                }
                let b = s.bounds();
                let corner = b.min;
                let element = match s {
                    Shape::Rectangle {
                        corner: c,
                        width,
                        height,
                        angle,
                    } if *angle == 0.0 => ol::Element::Rectangle {
                        corner: Point::new(c.x - corner.x, c.y - corner.y),
                        width: *width,
                        height: *height,
                    },
                    Shape::Circle { center, radius } => ol::Element::Circle {
                        center: Point::new(center.x - corner.x, center.y - corner.y),
                        radius: *radius,
                    },
                    Shape::Polyline { points, bulges, .. } => ol::Element::Polyline {
                        points: points
                            .iter()
                            .map(|p| Point::new(p.x - corner.x, p.y - corner.y))
                            .collect(),
                        closed: true,
                        bulges: bulges.clone(),
                    },
                    _ => {
                        g.messages.push(
                            "An outline shape the outline editor cannot take was skipped".into(),
                        );
                        continue;
                    }
                };
                let file = format!("{name} {}", g.outlines.len() + 1);
                let mut outline = Outline::new(ol::Kind::Nc);
                outline.description = name.clone();
                outline.elements = vec![element];
                g.outlines.push((file.clone(), outline));
                g.cutouts.push(Cutout {
                    kind: DrillType::Outline,
                    subtype: Subtype::Square,
                    at: rel(corner),
                    angle: 0.0,
                    dimensions: [0.0; 3],
                    outline: file,
                    always: false,
                });
            }
            _ => g.ignored += 1,
        }
    }
    if !has_item {
        g.messages
            .push("The frame holds no item outline on the items layer".into());
    }
    if g.cutouts.is_empty() {
        return Err(format!(
            "The frame {name} holds no drill holes, threaded holes or outlines"
        ));
    }
    Ok(g)
}

/// A pattern of drill holes read from a machine's item file (MFG-036): positions and
/// diameters, a hole of one of the `threads` diameters as a threaded hole.
pub fn of_holes(name: &str, holes: &[(Point, f64)], threads: &[f64]) -> Generated {
    let cutout = |(at, d): &(Point, f64)| Cutout {
        kind: if threads.iter().any(|t| (t - d).abs() < 1e-6) {
            DrillType::Thread
        } else {
            DrillType::Drill
        },
        subtype: Subtype::Square,
        at: (at.x, at.y),
        angle: 0.0,
        dimensions: [*d, 0.0, 0.0],
        outline: String::new(),
        always: false,
    };
    Generated {
        name: name.to_string(),
        description: String::new(),
        cutouts: holes.iter().map(cutout).collect(),
        outlines: Vec::new(),
        ignored: 0,
        messages: Vec::new(),
    }
}

/// The changes writing `g` into parts database `doc` under `root` (MFG-038): a pattern of
/// that name replaced, its cut-outs as rows.
pub fn pattern_changes(doc: &Document, root: ObjectId, g: &Generated) -> Vec<Change> {
    let mut out = Vec::new();
    if let Some(old) = dr::pattern(doc, &g.name) {
        out.extend(crate::command::remove_subtree(doc, old.id));
    }
    let mut p = Object::new(dr::PATTERN_CLASS);
    p.parent = Some(root);
    p.props
        .insert_raw(dr::NAME_KEY, 0, Value::Text(g.name.clone()));
    if !g.description.is_empty() {
        p.props.insert_raw(
            dr::DESCRIPTION_KEY,
            0,
            Value::MlText(crate::value::MlText::single(
                crate::value::Lang::new("en"),
                g.description.clone(),
            )),
        );
    }
    let pid = p.id;
    out.push(Change::Insert(p));
    for (n, c) in g.cutouts.iter().enumerate() {
        let mut row = Object::new(dr::ITEM_CLASS);
        row.parent = Some(pid);
        let [d1, d2, d3] = c.dimensions;
        for (k, v) in [
            (dr::ITEM_POSITION_KEY, Value::Int(n as i64 + 1)),
            (dr::DRILL_TYPE_KEY, Value::Int(c.kind.code())),
            (dr::SUBTYPE_KEY, Value::Int(c.subtype.code())),
            (dr::X_KEY, Value::Dec(c.at.0)),
            (dr::Y_KEY, Value::Dec(c.at.1)),
            (dr::ANGLE_KEY, Value::Dec(c.angle)),
            (dr::DIMENSION_KEYS[0], Value::Dec(d1)),
            (dr::DIMENSION_KEYS[1], Value::Dec(d2)),
            (dr::DIMENSION_KEYS[2], Value::Dec(d3)),
        ] {
            row.props.insert_raw(k, 0, v);
        }
        if !c.outline.is_empty() {
            row.props
                .insert_raw(dr::OUTLINE_KEY, 0, Value::Text(c.outline.clone()));
        }
        out.push(Change::Insert(row));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::{PropertyRegistry, class};
    use seized_geom::pt;

    /// A macro project page with the four reserved layers; their ids.
    fn page() -> (Session, ObjectId, [Option<i64>; 4]) {
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut page = Object::new(class::PAGE);
        page.parent = Some(root_id);
        let page_id = page.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root), Change::Insert(page)])
            .unwrap();
        for (_, name) in LAYER_SETTINGS {
            let layers = crate::layers::Layers::of(&s.doc);
            let from = layers.iter().next().unwrap().clone();
            let (_, mut ch) = crate::layers::create(&layers, root_id, &from);
            if let Some(Change::Insert(o)) = ch.first_mut() {
                o.props
                    .insert_raw(crate::layers::NAME_KEY, 0, Value::Text(name.into()));
            }
            s.commit_system("layer", ch).unwrap();
        }
        let ids = layer_ids(&s.doc, &crate::settings::Settings::default());
        assert!(ids.iter().all(Option::is_some), "{ids:?}");
        (s, page_id, ids)
    }

    fn draw(s: &mut Session, page: ObjectId, shape: Shape, layer: Option<i64>) -> ObjectId {
        let (id, c) = crate::graphics::new_element(page, shape);
        s.commit_system("g", vec![c]).unwrap();
        s.commit_system(
            "layer",
            vec![Change::set(
                id,
                crate::layers::LAYER_KEY,
                Value::Int(layer.unwrap()),
            )],
        )
        .unwrap();
        id
    }

    #[test]
    fn a_circle_on_the_thread_layer_becomes_a_thread_cut_out() {
        // MFG-038 AC; MFG-037 AC: moving the origin shifts every coordinate.
        let (mut s, page, layers) = page();
        let [items, drills, threads, outlines] = layers;
        draw(
            &mut s,
            page,
            Shape::Rectangle {
                corner: pt(10.0, 10.0),
                width: 100.0,
                height: 60.0,
                angle: 0.0,
            },
            items,
        );
        draw(
            &mut s,
            page,
            Shape::Circle {
                center: pt(30.0, 30.0),
                radius: 2.5,
            },
            threads,
        );
        draw(
            &mut s,
            page,
            Shape::Circle {
                center: pt(80.0, 30.0),
                radius: 3.0,
            },
            drills,
        );
        draw(
            &mut s,
            page,
            Shape::Polyline {
                points: vec![
                    pt(50.0, 50.0),
                    pt(60.0, 50.0),
                    pt(60.0, 55.0),
                    pt(50.0, 55.0),
                ],
                closed: true,
                bulges: Vec::new(),
            },
            outlines,
        );
        assert!(
            new(
                page,
                Shape::Circle {
                    center: pt(0.0, 0.0),
                    radius: 1.0
                },
                "X",
                true
            )
            .is_err()
        );
        assert!(
            new(
                page,
                Shape::Rectangle {
                    corner: pt(0.0, 0.0),
                    width: 1.0,
                    height: 1.0,
                    angle: 0.0
                },
                "X",
                false
            )
            .is_err(),
            "macro projects only"
        );
        // EDT-026: a polygonal frame; its anchor is its leftmost vertex.
        let polygon = Shape::Polyline {
            points: vec![
                pt(0.0, 0.0),
                pt(150.0, 0.0),
                pt(150.0, 100.0),
                pt(60.0, 120.0),
                pt(0.0, 100.0),
            ],
            closed: true,
            bulges: Vec::new(),
        };
        let (fid, c) = new(page, polygon, "BOX-1", true).unwrap();
        s.commit_system("frame", vec![c]).unwrap();
        let f = s.doc.get(fid).unwrap();
        assert_eq!(crate::boxes::anchor(f), Some(pt(0.0, 100.0)));
        assert_eq!(members(&s.doc, f).len(), 4);
        let g = generate(&s.doc, f, layers).unwrap();
        let thread = g
            .cutouts
            .iter()
            .find(|c| c.kind == DrillType::Thread)
            .unwrap();
        assert_eq!((thread.at, thread.dimensions[0]), ((30.0, 30.0), 5.0));
        assert!(
            g.cutouts
                .iter()
                .any(|c| c.kind == DrillType::Drill && c.dimensions[0] == 6.0)
        );
        let out = g
            .cutouts
            .iter()
            .find(|c| c.kind == DrillType::Outline)
            .unwrap();
        assert_eq!((out.at, out.outline.as_str()), ((50.0, 50.0), "BOX-1 1"));
        assert_eq!(g.outlines.len(), 1);
        assert!(ol::check(&g.outlines[0].1).is_empty());
        assert!(g.messages.is_empty(), "{:?}", g.messages);
        // Move origin: every position shifts.
        s.commit_system("origin", move_origin(fid, pt(10.0, 10.0)))
            .unwrap();
        let g2 = generate(&s.doc, s.doc.get(fid).unwrap(), layers).unwrap();
        for (a, b) in g.cutouts.iter().zip(&g2.cutouts) {
            assert_eq!((a.at.0 - 10.0, a.at.1 - 10.0), b.at);
        }
        // Manual assignment: only the drill hole.
        let drill = s
            .doc
            .children(page)
            .find(|o| matches!(crate::graphics::shape_of(o), Some(Shape::Circle { radius, .. }) if *radius == 3.0))
            .unwrap()
            .id;
        s.commit_system("assign", assign(fid, Some(&[drill])))
            .unwrap();
        let g3 = generate(&s.doc, s.doc.get(fid).unwrap(), layers).unwrap();
        assert_eq!(g3.cutouts.len(), 1);
        assert!(g3.messages.iter().any(|m| m.contains("item outline")));
        // Into a parts database, replacing a pattern of the name.
        let mut db = Document::new();
        let root = crate::parts::new_database("T");
        let root_id = root.id;
        db.insert(root);
        for _ in 0..2 {
            for c in pattern_changes(&db, root_id, &g) {
                crate::compress::apply_to(&mut db, &c);
            }
        }
        let p = dr::pattern(&db, "BOX-1").unwrap();
        assert_eq!(db.of_class(dr::PATTERN_CLASS).count(), 1);
        assert_eq!(dr::ITEMS.of(&db, p.id).len(), 3);
        assert_eq!(dr::holes(&db, p, (0.0, 0.0), None).len(), 3);
    }
}
