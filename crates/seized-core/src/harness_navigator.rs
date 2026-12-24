//! The part navigator and placing parts (T10.7; spec HPRT-011, HPRJ-028, HPRJ-062, HPRJ-037,
//! HWS-007, HWS-009, HPRT-016~): one query over a library's parts (search, tag, pin count,
//! connectable object and pin type buttons, AND-combined conditions, the caller's types;
//! obsolete parts never offered), and placing a part: freely, with an offset above a surface,
//! or onto another part's mounting point, which creates a constraint.

use std::collections::BTreeSet;

use seized_geom::model3d::Quat;
use seized_geom::primitives::Placement;
use seized_geom::view3d::{Vec3, v3};

use crate::command::Change;
use crate::harness_doc as hd;
use crate::harness_library::{self as hl, ItemType};
use crate::harness_manipulate as hm;
use crate::harness_part as hp;
use crate::harness_pins as pn;
use crate::object::{Document, Object, ObjectId};
use crate::parts;
use crate::value::Value;

/// A part's tags, one per line (HPRJ-028: the Tags drop-down).
pub const TAGS_KEY: &str = "part.harness_tags";

/// How a condition compares (HPRT-011: the operators depend on the property).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Equals,
    NotEquals,
    Contains,
    Greater,
    Less,
}

/// One row of the conditions table.
#[derive(Debug, Clone, PartialEq)]
pub struct Condition {
    pub key: String,
    pub op: Op,
    pub value: String,
}

/// The pin types of the Connector type buttons (HPRT-011).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PinType {
    Single,
    Grouped,
    RibbonGrouped,
}

/// A navigator query (HPRT-011, HPRJ-028).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Query {
    /// Matches part number, description and designation.
    pub search: String,
    pub tag: String,
    pub category: Option<String>,
    pub pins: Option<usize>,
    /// The connectable object type groups clicked off (all shown when empty).
    pub hidden_connectable: BTreeSet<String>,
    /// The pin types clicked off.
    pub hidden_pins: BTreeSet<PinType>,
    pub conditions: Vec<Condition>,
    /// The item types the caller places; all when empty (HPRJ-028: contents depend on where
    /// the navigator was opened from).
    pub types: Vec<ItemType>,
    /// Statuses whose parts are not offered, besides obsolete (HDOC-063: disabled statuses).
    pub disabled: Vec<hp::Status>,
}

fn pin_types(doc: &Document, part: ObjectId) -> Vec<PinType> {
    let mut out = Vec::new();
    for p in pn::top_pins(doc, part) {
        let t = match p.text(pn::PIN_KIND_KEY) {
            "grouped" => PinType::Grouped,
            "ribbon_grouped" => PinType::RibbonGrouped,
            "connection" => continue,
            _ => PinType::Single,
        };
        if !out.contains(&t) {
            out.push(t);
        }
    }
    out
}

fn compare(have: &str, op: Op, want: &str) -> bool {
    let num = |s: &str| {
        s.trim()
            .replace(',', ".")
            .split_whitespace()
            .next()
            .and_then(|x| x.parse::<f64>().ok())
    };
    match op {
        Op::Equals => match (num(have), num(want)) {
            (Some(a), Some(b)) => (a - b).abs() < 1e-9,
            _ => have.eq_ignore_ascii_case(want.trim()),
        },
        Op::NotEquals => !compare(have, Op::Equals, want),
        Op::Contains => have.to_lowercase().contains(&want.trim().to_lowercase()),
        Op::Greater => matches!((num(have), num(want)), (Some(a), Some(b)) if a > b),
        Op::Less => matches!((num(have), num(want)), (Some(a), Some(b)) if a < b),
    }
}

/// Whether part `o` of library `doc` answers `q`; `fmt` shows values as the conditions read
/// them.
pub fn matches(doc: &Document, o: &Object, q: &Query, fmt: &crate::value::DisplayFormat) -> bool {
    let Some(t) = hl::item_type(o) else {
        return false;
    };
    // HPRT-011: obsolete parts are not selectable.
    let status = hp::status(o);
    if status == hp::Status::Obsolete || q.disabled.contains(&status) {
        return false;
    }
    if !q.types.is_empty() && !q.types.contains(&t) {
        return false;
    }
    if let Some(c) = &q.category {
        let mine = o.text(hl::CATEGORY_KEY);
        if mine != c && !mine.starts_with(&format!("{c}/")) {
            return false;
        }
    }
    let shown = |key: &str| o.get(key).map(|v| v.display(fmt)).unwrap_or_default();
    let s = q.search.trim().to_lowercase();
    // The search also reads the free properties (T10.17: a date free property finds it).
    if !s.is_empty()
        && ![
            parts::NUMBER_KEY,
            "part.description",
            "part.harness_designation_1",
        ]
        .iter()
        .any(|k| shown(k).to_lowercase().contains(&s))
        && !crate::harness_part_extras::free_texts(o)
            .iter()
            .any(|t| t.to_lowercase().contains(&s))
    {
        return false;
    }
    if !q.tag.is_empty()
        && !o
            .text(TAGS_KEY)
            .lines()
            .any(|l| l.trim().eq_ignore_ascii_case(&q.tag))
    {
        return false;
    }
    if let Some(n) = q.pins
        && pn::pins(doc, o.id).len() != n
    {
        return false;
    }
    if q.hidden_connectable
        .contains(pn::connectable_type(doc, o.id))
    {
        return false;
    }
    let types = pin_types(doc, o.id);
    if !q.hidden_pins.is_empty()
        && !types.is_empty()
        && types.iter().all(|t| q.hidden_pins.contains(t))
    {
        return false;
    }
    q.conditions
        .iter()
        .all(|c| compare(&shown(&c.key), c.op, &c.value))
}

/// The parts of library `doc` answering `q`, by part number and variant.
pub fn run(doc: &Document, q: &Query, fmt: &crate::value::DisplayFormat) -> Vec<ObjectId> {
    let mut out: Vec<&Object> = parts::parts(doc)
        .filter(|o| matches(doc, o, q, fmt))
        .collect();
    out.sort_by(|a, b| {
        (parts::Part(a).number(), parts::Part(a).variant())
            .cmp(&(parts::Part(b).number(), parts::Part(b).variant()))
    });
    out.into_iter().map(|o| o.id).collect()
}

/// The item types placed by the Place menu's part placing (HPRJ-062).
pub const PLACEABLE: &[ItemType] = {
    use ItemType::*;
    &[
        Connector,
        ConnectableObject,
        Terminal,
        LeadingPart,
        Clip,
        Grommet,
        Part,
        Backshell,
        ConnectorHousing,
        Assembly,
        Device,
    ]
};

/// The mounting point of the master that holds a constraint's slave (HPRJ-062).
pub const POINT_KEY: &str = "harness_constraint.mounting_point";
/// A placement's mounting points, `x y z` per line, in its own coordinates (HPRJ-062; from
/// its 3D window, ADR-0160).
pub const MOUNTING_POINTS_KEY: &str = "harness_placement.mounting_points";

/// The mounting points typed on a placement, in document coordinates;
/// [`crate::harness_part_logic::placed_mounting_points`] adds its part's window's.
pub fn typed_mounting_points(o: &Object) -> Vec<[f64; 3]> {
    let at = hd::frame(o);
    o.text(MOUNTING_POINTS_KEY)
        .lines()
        .filter_map(|l| {
            let v: Vec<f64> = l
                .split_whitespace()
                .filter_map(|t| t.parse().ok())
                .collect();
            (v.len() == 3).then(|| {
                let p = at.apply(v3(v[0], v[1], v[2]));
                [p.x, p.y, p.z]
            })
        })
        .collect()
}

/// Where a part is placed (HPRJ-062, HPRJ-037).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum At {
    /// A point, freely or typed.
    Free([f64; 3]),
    /// A point on a surface of placement `on` with its unit normal: the part sits `offset`
    /// above it.
    Surface {
        on: ObjectId,
        point: [f64; 3],
        normal: [f64; 3],
        offset: f64,
    },
    /// A mounting point of another placement.
    MountingPoint { target: ObjectId, index: usize },
    /// A point of a path, which a special component parts or sits on (HWS-008).
    Path { path: ObjectId, point: [f64; 3] },
}

/// How a part being placed is held (HPRJ-062): turned, and by which of its points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hold {
    pub turn: Quat,
    /// The point put where the part goes, from its main handle, in the part's own axes.
    pub by: Vec3,
}

impl Default for Hold {
    fn default() -> Self {
        Hold {
            turn: Quat::IDENTITY,
            by: v3(0.0, 0.0, 0.0),
        }
    }
}

/// [`place_held`] unturned and by the main handle.
pub fn place(
    doc: &Document,
    document: ObjectId,
    part: &Object,
    at: At,
) -> Result<(ObjectId, Vec<Change>), String> {
    place_held(doc, document, part, at, &Hold::default())
}

/// Where a part held as `hold` stands when it goes to `at`: on another part it is turned
/// with that part.
pub fn pose(doc: &Document, at: At, hold: &Hold) -> Result<Placement, String> {
    let (point, on) = match at {
        At::Free(p) | At::Path { point: p, .. } => (v3(p[0], p[1], p[2]), None),
        At::Surface {
            point: p,
            normal: n,
            offset,
            on,
        } => {
            let n = v3(n[0], n[1], n[2]);
            (v3(p[0], p[1], p[2]) + n * offset, Some(on))
        }
        At::MountingPoint { target, index } => {
            let o = doc.get(target).ok_or("No such part to mount on")?;
            let [x, y, z] = crate::harness_part_logic::placed_mounting_points(doc, o)
                .get(index)
                .ok_or("The part has no such mounting point")?
                .1;
            (v3(x, y, z), Some(target))
        }
    };
    let under = on
        .and_then(|id| doc.get(id))
        .map_or(Quat::IDENTITY, hm::orientation);
    let q = (under * hold.turn).normalized();
    Ok(Placement {
        t: point - q.rotate(hold.by),
        q,
        scale: 1.0,
    })
}

/// The changes placing part `part` (the project's copy) in document `document` (HPRJ-062):
/// the placement, named after the item type's next free designation, and on another part the
/// offset constraint making that part its master (HPRJ-060).
pub fn place_held(
    doc: &Document,
    document: ObjectId,
    part: &Object,
    at: At,
    hold: &Hold,
) -> Result<(ObjectId, Vec<Change>), String> {
    let t = hl::item_type(part).ok_or("The harness library does not support this part")?;
    // HWS-008: a special component also stands alone until it goes onto a path.
    if !PLACEABLE.contains(&t) && !t.is_special_component() {
        return Err(format!("{} parts are not placed this way", t.label()));
    }
    let pose = pose(doc, at, hold)?;
    let (name, counter) = next_designation(doc, document, t);
    let (id, c) = hd::new_placement(
        document,
        parts::Part(part).number(),
        parts::Part(part).variant(),
        t,
        &name,
        [pose.t.x, pose.t.y, pose.t.z],
    );
    let mut out = vec![c];
    if pose.q != Quat::IDENTITY {
        let q = [pose.q.w, pose.q.x, pose.q.y, pose.q.z];
        for (k, v) in hd::TRANSFORM_KEYS[3..].iter().zip(q) {
            out.push(Change::set(id, k, Value::Dec(v)));
        }
    }
    out.extend(counter);
    let master = match at {
        At::Free(_) | At::Path { .. } => None,
        At::Surface { on, offset, .. } => Some((on, offset)),
        At::MountingPoint { target, .. } => Some((target, 0.0)),
    };
    if let Some((master, offset)) = master {
        let mut k = hm::new_constraint(document, master, id, hm::OFFSET, offset);
        match at {
            At::Surface { normal, .. } => {
                let n = v3(normal[0], normal[1], normal[2]);
                let m = doc.get(master).ok_or("No such part to place on")?;
                hm::set_normal(&mut k, m, n);
            }
            At::MountingPoint { index, .. } => {
                k.props.insert_raw(POINT_KEY, 0, Value::Int(index as i64));
            }
            At::Free(_) | At::Path { .. } => {}
        }
        out.push(Change::Insert(k));
    }
    if let At::Path {
        path,
        point: [x, y, z],
    } = at
    {
        use crate::harness_merge::{Spot, merge};
        let mut work = doc.clone();
        crate::command::apply_raw(&mut work, out.clone());
        let at = v3(x, y, z);
        let onto = Spot::Path { path, at };
        out.extend(merge(
            &work,
            document,
            Spot::Part { part: id, at: None },
            onto,
        )?);
    }
    Ok((id, out))
}

/// The next free designation of item type `t` in `document`: X1, X2 … for connectors, F for
/// fuses, … (REFDES, HPRJ-034).
///
/// With a name template for the type (HDOC-075), the template's next free value, with the
/// change moving its counter on, which the caller commits with the placement.
pub fn next_designation(
    doc: &Document,
    document: ObjectId,
    t: ItemType,
) -> (String, Option<Change>) {
    use ItemType::*;
    let taken = |n: &str| {
        doc.children(document)
            .any(|o| o.class == hd::PLACEMENT_CLASS && o.text(hd::NAME_KEY) == n)
    };
    if let Some((name, c)) = crate::harness_names::designate(doc, document, t, taken) {
        return (name, Some(c));
    }
    let prefix = match t {
        Connector | ConnectableObject => "X",
        Terminal => "XT",
        Fuse => "F",
        Splice => "SP",
        Assembly | Device => "A",
        LeadingPart | Clip | Grommet => "CL",
        _ => "P",
    };
    let taken: Vec<String> = doc
        .children(document)
        .filter(|o| o.class == hd::PLACEMENT_CLASS)
        .map(|o| o.text(hd::NAME_KEY).to_string())
        .collect();
    let name = (1..)
        .map(|n| format!("{prefix}{n}"))
        .find(|c| !taken.contains(c))
        .expect("a free designation");
    (name, None)
}

/// The electrical pins of placement `o` (HWS-009: backshells, housings and other mechanical
/// parts have none): its part's pins in the project's parts copy.
pub fn electrical_pins<'a>(project: &'a Document, o: &Object) -> Vec<&'a Object> {
    let Some(t) = hd::item_type(o) else {
        return Vec::new();
    };
    if !t.is_connectable() {
        return Vec::new();
    }
    match crate::part_reference::stored(project, o.text(hd::PART_KEY), o.text(hd::VARIANT_KEY)) {
        Some(p) => pn::pins(project, p.id),
        None => Vec::new(),
    }
}

/// A placed terminal's designation per level, `level = designation` per line (HPRT-016~: the
/// terminal designation per level in the document).
pub const LEVELS_KEY: &str = "harness_placement.level_designations";

/// The terminal designation of `level` on placement `o`, if the document sets one.
pub fn level_designation(o: &Object, level: &str) -> Option<String> {
    o.text(LEVELS_KEY).lines().find_map(|l| {
        l.split_once('=')
            .filter(|(k, _)| k.trim() == level)
            .map(|(_, v)| v.trim().to_string())
    })
}

/// The change setting the designation of `level` on placed terminal `o` (HPRT-016 AC: every
/// pin on the level takes it).
pub fn set_level_designation(o: &Object, level: &str, value: &str) -> Change {
    let mut lines: Vec<String> = o
        .text(LEVELS_KEY)
        .lines()
        .filter(|l| l.split_once('=').is_some_and(|(k, _)| k.trim() != level))
        .map(String::from)
        .collect();
    lines.push(format!("{level} = {}", value.trim()));
    Change::set(o.id, LEVELS_KEY, Value::Text(lines.join("\n")))
}

/// Full pin name of library pin `pin` on placed part `o` of type `t` (HPRT-016): the
/// document's level designation replaces the pin's own.
pub fn placed_pin_name(t: ItemType, o: &Object, pin: &Object) -> String {
    placed_pin_name_by(t, o, pin, &crate::harness_prefs::naming())
}

/// [`placed_pin_name`] with separators `by`.
pub fn placed_pin_name_by(
    t: ItemType,
    o: &Object,
    pin: &Object,
    by: &crate::harness_prefs::Naming,
) -> String {
    if t == ItemType::Terminal
        && let Some(d) = level_designation(o, pin.text(pn::LEVEL_KEY))
    {
        let mut p = pin.clone();
        p.props.insert_raw(pn::TERMINAL_KEY, 0, Value::Text(d));
        return pn::full_name_by(t, &p, by);
    }
    pn::full_name_by(t, pin, by)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;

    fn library() -> (Session, ObjectId) {
        crate::harness_part::test_library::library_named(&[
            ("Connectors", ItemType::Connector),
            ("Shells", ItemType::Backshell),
            ("Terminals", ItemType::Terminal),
        ])
    }

    fn connector(
        s: &mut Session,
        root: ObjectId,
        number: &str,
        pins: usize,
        ribbon: bool,
    ) -> ObjectId {
        let data = hp::NewItem {
            number: number.into(),
            category: "Connectors".into(),
            ..hp::NewItem::default()
        };
        let (id, c) = hp::new_item(&s.doc, root, ItemType::Connector, &data).unwrap();
        s.commit("new", vec![c]).unwrap();
        let rib = ribbon.then_some(([5.0, 1.0, 2.0], false));
        let (_, g) = pn::add_group(&s.doc, id, rib).unwrap();
        s.commit("group", g).unwrap();
        let p = pn::add_table_pins(&s.doc, id, pins).unwrap();
        s.commit("pins", p).unwrap();
        id
    }

    #[test]
    fn the_query_combines_its_parts_with_and() {
        let (mut s, root) = library();
        let fmt = crate::value::DisplayFormat::new(
            crate::value::Lang::new("en"),
            crate::value::Lang::new("en"),
        );
        let a = connector(&mut s, root, "C-4A", 4, false);
        let b = connector(&mut s, root, "C-4B", 4, false);
        connector(&mut s, root, "C-6", 6, false);
        let r = connector(&mut s, root, "R-4", 4, true);
        s.commit(
            "color",
            vec![Change::set(
                a,
                "part.color",
                Value::MlText(crate::value::MlText::single(
                    crate::value::Lang::new("en"),
                    "black",
                )),
            )],
        )
        .unwrap();
        // HPRT-011 AC: pins = 4 AND a property condition.
        let q = Query {
            pins: Some(4),
            conditions: vec![Condition {
                key: "part.color".into(),
                op: Op::Equals,
                value: "black".into(),
            }],
            ..Query::default()
        };
        assert_eq!(run(&s.doc, &q, &fmt), vec![a]);
        // The ribbon grouped button alone leaves only such connectors.
        let q = Query {
            hidden_pins: [PinType::Single, PinType::Grouped].into_iter().collect(),
            ..Query::default()
        };
        assert_eq!(run(&s.doc, &q, &fmt), vec![r]);
        // An obsolete part is missing.
        s.commit(
            "obs",
            vec![Change::set(
                b,
                hp::STATUS_KEY,
                Value::Text("obsolete".into()),
            )],
        )
        .unwrap();
        let q = Query {
            pins: Some(4),
            ..Query::default()
        };
        assert_eq!(run(&s.doc, &q, &fmt), vec![a, r]);
        // Search and category.
        let q = Query {
            search: "c-6".into(),
            category: Some("Connectors".into()),
            ..Query::default()
        };
        assert_eq!(run(&s.doc, &q, &fmt).len(), 1);
    }

    #[test]
    fn placing_with_offset_on_a_mounting_point_and_pins() {
        let (mut s, root) = library();
        let con = connector(&mut s, root, "C-1", 2, false);
        let data = hp::NewItem {
            number: "BS-1".into(),
            category: "Shells".into(),
            ..hp::NewItem::default()
        };
        let (shell, c) = hp::new_item(&s.doc, root, ItemType::Backshell, &data).unwrap();
        s.commit("shell", vec![c]).unwrap();
        // A document to place in.
        let mut doc = Document::new();
        let d = Object::new(crate::harness_project::DOCUMENT_CLASS);
        let did = d.id;
        doc.insert(d);
        let apply = |doc: &mut Document, changes: Vec<Change>| {
            for c in changes {
                if let Change::Insert(o) = c {
                    doc.insert(o);
                }
            }
        };
        let (plate, c) = hd::new_placement(did, "", "", ItemType::Part, "Plate", [0.0; 3]);
        apply(&mut doc, vec![c]);
        // T10.7 AC: a connector placed with offset 5 sits 5 above the face.
        let part = s.doc.get(con).unwrap().clone();
        let (x1, c) = place(
            &doc,
            did,
            &part,
            At::Surface {
                on: plate,
                point: [0.0, 0.0, 10.0],
                normal: [0.0, 0.0, 1.0],
                offset: 5.0,
            },
        )
        .unwrap();
        apply(&mut doc, c);
        assert_eq!(hd::position(doc.get(x1).unwrap()), [0.0, 0.0, 15.0]);
        assert_eq!(doc.get(x1).unwrap().text(hd::NAME_KEY), "X1");
        // HPRJ-060: the face's part is its master; the offset can be changed.
        let k = hm::constraints_of(&doc, did, x1)[0].id;
        assert_eq!(hm::ends(doc.get(k).unwrap()), Some((plate, x1)));
        let cs = hm::set_offset(&doc, did, k, 8.0).unwrap();
        let mut moved = doc.clone();
        crate::command::apply_raw(&mut moved, cs);
        assert_eq!(hd::position(moved.get(x1).unwrap()), [0.0, 0.0, 18.0]);
        // T10.7 AC: dropped onto a mounting point, a constraint is created.
        doc.get_mut(x1).unwrap().props.insert_raw(
            MOUNTING_POINTS_KEY,
            0,
            Value::Text("10 0 0".into()),
        );
        let (x2, c) = place(
            &doc,
            did,
            &part,
            At::MountingPoint {
                target: x1,
                index: 0,
            },
        )
        .unwrap();
        apply(&mut doc, c);
        assert_eq!(hd::position(doc.get(x2).unwrap()), [10.0, 0.0, 15.0]);
        assert_eq!(hm::constraints_of(&doc, did, x2).len(), 1);
        // A part on a mounting point follows its master, and a turned master's mounting
        // points and pins turn with it.
        let cs = hm::rotate_objects(&doc, did, &[x1], 2, 90.0, true).unwrap();
        let mut turned = doc.clone();
        crate::command::apply_raw(&mut turned, cs);
        let near = |a: [f64; 3], b: [f64; 3]| (0..3).all(|k| (a[k] - b[k]).abs() < 1e-6);
        let at = |id| hd::position(turned.get(id).unwrap());
        assert!(near(at(x2), [0.0, 10.0, 15.0]), "{:?}", at(x2));
        let points = typed_mounting_points(turned.get(x1).unwrap());
        assert!(near(points[0], [0.0, 10.0, 15.0]), "{points:?}");
        assert!(
            place(
                &doc,
                did,
                &part,
                At::MountingPoint {
                    target: x1,
                    index: 3
                }
            )
            .is_err()
        );
        // T10.7 AC: a placed backshell has no electrical pins.
        let bs = s.doc.get(shell).unwrap().clone();
        let (b1, c) = place(&doc, did, &bs, At::Free([0.0; 3])).unwrap();
        apply(&mut doc, c);
        assert!(electrical_pins(&s.doc, doc.get(b1).unwrap()).is_empty());
    }

    #[test]
    fn a_placed_terminal_renames_a_level() {
        // T10.7 AC: changing the level-2 designation of a placed terminal renames its
        // level-2 pins.
        let mut pin = Object::new(pn::PIN_CLASS);
        pin.props
            .insert_raw(pn::TERMINAL_KEY, 0, Value::Text("2".into()));
        pin.props.insert_raw(pn::CP_KEY, 0, Value::Text("A".into()));
        pin.props
            .insert_raw(pn::LEVEL_KEY, 0, Value::Text("Level 2".into()));
        let (_, c) = hd::new_placement(
            ObjectId::new(),
            "T",
            "",
            ItemType::Terminal,
            "XT1",
            [0.0; 3],
        );
        let Change::Insert(mut t) = c else {
            unreachable!()
        };
        assert_eq!(
            placed_pin_name(ItemType::Terminal, &t, &pin),
            "2:A - Level 2"
        );
        let Change::SetProp { key, value, .. } = set_level_designation(&t, "Level 2", "7") else {
            unreachable!()
        };
        t.props.insert_raw(&key, 0, value.unwrap());
        assert_eq!(
            placed_pin_name(ItemType::Terminal, &t, &pin),
            "7:A - Level 2"
        );
        assert_eq!(level_designation(&t, "Level 1"), None);
    }
}
