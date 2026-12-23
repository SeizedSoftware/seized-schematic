//! The connection point pattern of a 3D placement (T14.9, ADR-0239; spec P3D-035, PART-028):
//! its table compared with the part's, a local pattern edited, adapted to the schematic
//! device, points defined and turned by picking, and a pattern of the parts database made
//! from it.

use std::borrow::Cow;

use crate::command::Change;
use crate::device_tag::Completion;
use crate::object::{Document, Object, ObjectId};
use crate::part_data as pd;
use crate::routing3d as r3;
use crate::value::Value;
use seized_geom::view3d::Vec3;

pub const PLUG_KEY: &str = "cpp_point.plug_designation";
pub const BUS_KEY: &str = "cpp_point.bus_interface_name";
pub const LEVEL_KEY: &str = "cpp_point.level";
pub const INDEX_KEY: &str = "cpp_point.internal_external_index";
/// What identifies a point: rows with equal values are the same connection point. They can
/// be given at a placement without a local pattern too.
pub const IDENTITY_KEYS: [&str; 5] = [
    pd::POINT_DESIGNATION_KEY,
    PLUG_KEY,
    BUS_KEY,
    LEVEL_KEY,
    INDEX_KEY,
];
/// The identifying values given at a placement for its part's points, as JSON.
pub const RENAMED_KEY: &str = "connection_point_identities";

/// The values of a point's [`IDENTITY_KEYS`] as text; a number 0 is none.
pub type Identity = [String; 5];

pub fn identity(o: &Object) -> Identity {
    IDENTITY_KEYS.map(|k| match o.get(k) {
        Some(Value::Text(t)) => t.trim().to_string(),
        Some(Value::Int(n)) if *n != 0 => n.to_string(),
        _ => String::new(),
    })
}

/// The identifying values a placement gives its part's points (P3D-035): each point's own
/// and the ones shown instead.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Renamed(Vec<(Identity, Identity)>);

impl Renamed {
    pub(crate) fn of(item: &Object) -> Renamed {
        Renamed(serde_json::from_str(item.text(RENAMED_KEY)).unwrap_or_default())
    }

    /// The changes keeping it at `item`; none when `item` has it already.
    pub(crate) fn store(&self, item: &Object) -> Option<Change> {
        let value = (!self.0.is_empty())
            .then(|| Value::Text(serde_json::to_string(&self.0).expect("texts serialize")));
        (item.get(RENAMED_KEY) != value.as_ref()).then(|| Change::SetProp {
            id: item.id,
            key: RENAMED_KEY.into(),
            slot: 0,
            value,
        })
    }

    /// Point `p` of the part as the placement shows it.
    pub(crate) fn apply<'d>(&self, p: &'d Object) -> Cow<'d, Object> {
        let own = identity(p);
        let Some((_, shown)) = self.0.iter().find(|(from, _)| *from == own) else {
            return Cow::Borrowed(p);
        };
        let mut p = p.clone();
        for (n, key) in IDENTITY_KEYS.iter().enumerate() {
            let (text, number) = (&shown[n], matches!(*key, LEVEL_KEY | INDEX_KEY));
            match text.parse() {
                _ if text.is_empty() => p.props.remove(key, 0),
                Ok(v) if number => p.props.insert_raw(key, 0, Value::Int(v)),
                _ => p.props.insert_raw(key, 0, Value::Text(text.clone())),
            };
        }
        Cow::Owned(p)
    }
}

/// How a row of a placement's table stands to the part's pattern (P3D-035).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// As the part defines it.
    Unchanged,
    /// The part's point with other values.
    Changed,
    /// Defined at the part, missing at the placement.
    PartOnly,
    /// Defined at the placement, missing at the part.
    PlacementOnly,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Unchanged => "As the part",
            Status::Changed => "Changed",
            Status::PartOnly => "On the part only",
            Status::PlacementOnly => "On the placement only",
        }
    }
}

/// A row of a placement's connection point table.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// The point; edited in the dialog before it is stored.
    pub point: Object,
    pub status: Status,
}

/// Whether points `a` and `b` have the same values, whatever their place in the table.
fn same(a: &Object, b: &Object) -> bool {
    let values = |o: &Object| -> Vec<(String, u16, Value)> {
        o.props
            .iter()
            .filter(|(k, _, _)| *k != pd::POINT_POSITION_KEY)
            .map(|(k, slot, v)| (k.to_string(), slot, v.clone()))
            .collect()
    };
    values(a) == values(b)
}

/// The rows of placement `item`'s table: the part's points, or its own compared with them.
pub fn rows(doc: &Document, item: &Object, c: &Completion) -> Vec<Row> {
    if !r3::is_local(item) {
        return as_the_part(r3::point_objects(doc, item, c));
    }
    let points = r3::point_objects(doc, item, c);
    compared(
        doc,
        item,
        points.into_iter().map(Cow::into_owned).collect(),
        c,
    )
}

/// The rows of placement `item` when nothing is given at it.
pub fn part_rows(doc: &Document, item: ObjectId, c: &Completion) -> Vec<Row> {
    let points = r3::part_points(doc, item, c);
    as_the_part(points.into_iter().map(Cow::Borrowed).collect())
}

fn as_the_part(points: Vec<Cow<'_, Object>>) -> Vec<Row> {
    points
        .into_iter()
        .map(|p| Row {
            point: p.into_owned(),
            status: Status::Unchanged,
        })
        .collect()
}

/// `points`, a local pattern of placement `item`, compared with its part's: the points only
/// the part has follow them.
pub fn compared(doc: &Document, item: &Object, points: Vec<Object>, c: &Completion) -> Vec<Row> {
    let mut part = r3::part_copies(doc, item, c);
    let mut out: Vec<Row> = points
        .into_iter()
        .map(|point| {
            let status = match part.iter().position(|q| identity(q) == identity(&point)) {
                Some(k) if same(&part.remove(k), &point) => Status::Unchanged,
                Some(_) => Status::Changed,
                None => Status::PlacementOnly,
            };
            Row { point, status }
        })
        .collect();
    out.extend(part.into_iter().map(|point| Row {
        point,
        status: Status::PartOnly,
    }));
    out
}

/// The changes storing `rows` as placement `item`'s pattern (P3D-035). `local`: as its own,
/// without the rows only the part has. Else the part's pattern applies again and of the rows
/// only the identifying values are kept.
pub fn store(
    doc: &Document,
    item: &Object,
    local: bool,
    rows: &[Row],
    c: &Completion,
) -> Vec<Change> {
    if !local {
        let mut changes = if r3::is_local(item) {
            r3::unmake_local(doc, item)
        } else {
            Vec::new()
        };
        let renamed = r3::part_points(doc, item.id, c)
            .into_iter()
            .filter_map(|p| {
                let row = rows.iter().find(|r| r.point.id == p.id)?;
                let (own, shown) = (identity(p), identity(&row.point));
                (own != shown).then_some((own, shown))
            })
            .collect();
        changes.extend(Renamed(renamed).store(item));
        return changes;
    }
    let mut changes = Vec::new();
    let mut lengths = Vec::new();
    if !r3::is_local(item) {
        changes.push(Change::set(item.id, r3::LOCAL_KEY, Value::Bool(true)));
        changes.extend(Renamed::default().store(item));
        // Cut off from the part, its points keep the additional length its pattern gives.
        lengths = r3::part_points(doc, item.id, c)
            .into_iter()
            .map(|p| (p.id, r3::extra_length(doc, p)))
            .filter(|(_, extra)| *extra > 0.0)
            .collect();
    }
    let kept: Vec<&Object> = rows
        .iter()
        .filter(|r| r.status != Status::PartOnly)
        .map(|r| &r.point)
        .collect();
    let old: Vec<&Object> = doc
        .children(item.id)
        .filter(|o| o.class == pd::POINT_CLASS)
        .collect();
    changes.extend(
        old.iter()
            .filter(|o| kept.iter().all(|p| p.id != o.id))
            .map(|o| Change::Remove(o.id)),
    );
    for (n, p) in kept.into_iter().enumerate() {
        let mut p = p.clone();
        p.props
            .insert_raw(pd::POINT_POSITION_KEY, 0, Value::Int(n as i64 + 1));
        match old.iter().find(|o| o.id == p.id) {
            Some(o) => changes.extend(differences(o, &p)),
            None => {
                if let Some((_, extra)) = lengths.iter().find(|(id, _)| *id == p.id)
                    && r3::dec(&p, r3::EXTRA_LENGTH_KEY) <= 0.0
                {
                    p.props
                        .insert_raw(r3::EXTRA_LENGTH_KEY, 0, Value::Coord(*extra));
                }
                p.id = ObjectId::new();
                p.parent = Some(item.id);
                changes.push(Change::Insert(p));
            }
        }
    }
    changes
}

/// The changes giving `old` the values of `new`.
fn differences(old: &Object, new: &Object) -> Vec<Change> {
    let gone = old
        .props
        .iter()
        .filter(|(k, slot, _)| new.props.get(k, *slot).is_none())
        .map(|(k, slot, _)| (k, slot, None));
    let set = new
        .props
        .iter()
        .filter(|(k, slot, v)| old.props.get(k, *slot) != Some(*v))
        .map(|(k, slot, v)| (k, slot, Some(v.clone())));
    gone.chain(set)
        .map(|(key, slot, value)| Change::SetProp {
            id: old.id,
            key: key.into(),
            slot,
            value,
        })
        .collect()
}

/// Adapt connection point pattern (P3D-035): the rows of a local pattern for placement
/// `item`. Where several rows have the designation of a point of the schematic device, those
/// on a level the device does not have it on contradict it and go; the device's points the
/// pattern lacks follow, without a position.
pub fn adapted(doc: &Document, item: &Object, c: &Completion) -> Vec<Row> {
    let device = crate::topology::generated_pattern(doc, item, c);
    let level = |o: &Object| o.get(LEVEL_KEY).and_then(Value::as_int).unwrap_or(0);
    let mut points: Vec<Object> = if r3::is_local(item) {
        r3::point_objects(doc, item, c)
            .into_iter()
            .map(Cow::into_owned)
            .collect()
    } else {
        r3::part_copies(doc, item, c)
    };
    let fits = |p: &Object| {
        let d = p.text(pd::POINT_DESIGNATION_KEY);
        device
            .iter()
            .any(|q| q.designation == d && q.level == level(p))
    };
    let agreed: Vec<String> = points
        .iter()
        .filter(|p| fits(p))
        .map(|p| p.text(pd::POINT_DESIGNATION_KEY).to_string())
        .collect();
    points.retain(|p| {
        fits(p)
            || !agreed
                .iter()
                .any(|d| d == p.text(pd::POINT_DESIGNATION_KEY))
    });
    for q in &device {
        if points
            .iter()
            .any(|p| p.text(pd::POINT_DESIGNATION_KEY) == q.designation)
        {
            continue;
        }
        let mut p = new_point(item.id, &q.designation);
        if q.level != 0 {
            p.props.insert_raw(LEVEL_KEY, 0, Value::Int(q.level));
        }
        points.push(p);
    }
    compared(doc, item, points, c)
}

/// A point of placement `item` designated `designation`, not placed yet.
pub fn new_point(item: ObjectId, designation: &str) -> Object {
    let mut o = Object::new(pd::POINT_CLASS);
    o.parent = Some(item);
    o.props.insert_raw(
        pd::POINT_DESIGNATION_KEY,
        0,
        Value::Text(designation.into()),
    );
    o
}

/// The designation the next point of placement `item` gets: the first of its schematic
/// device's points without a place of its own, else the lowest free number.
pub fn next_designation(doc: &Document, item: &Object, c: &Completion) -> String {
    let points = r3::point_objects(doc, item, c);
    let has = |d: &str, placed: bool| {
        points.iter().any(|p| {
            p.text(pd::POINT_DESIGNATION_KEY) == d
                && (!placed || r3::POSITION_KEYS.iter().any(|k| p.get(k).is_some()))
        })
    };
    crate::topology::generated_pattern(doc, item, c)
        .into_iter()
        .map(|p| p.designation)
        .find(|d| !has(d, true))
        .or_else(|| (1..).map(|n: u32| n.to_string()).find(|d| !has(d, false)))
        .unwrap_or_default()
}

fn vector(keys: [&str; 3], v: Vec3) -> Vec<(String, Option<Value>)> {
    keys.iter()
        .zip([v.x, v.y, v.z])
        .map(|(k, x)| (k.to_string(), Some(Value::Coord(x))))
        .collect()
}

/// Connection point > Define (P3D-035): point `designation` of placement `item` at
/// `position`, wires leaving it towards `direction` (both in the item's coordinates); the
/// pattern made local first. The point there already with this designation is placed there.
pub fn define_point(
    doc: &Document,
    item: &Object,
    designation: &str,
    position: Vec3,
    direction: Vec3,
    c: &Completion,
) -> Vec<Change> {
    let mut table = rows(doc, item, c);
    table.retain(|r| r.status != Status::PartOnly);
    let new = new_point(item.id, designation.trim());
    let k = match table
        .iter()
        .position(|r| identity(&r.point) == identity(&new))
    {
        Some(k) => k,
        None => {
            table.push(Row {
                point: new,
                status: Status::PlacementOnly,
            });
            table.len() - 1
        }
    };
    let point = &mut table[k].point;
    for (key, v) in vector(r3::POSITION_KEYS, position)
        .into_iter()
        .chain(vector(r3::VECTOR_KEYS, direction))
    {
        point.props.insert_raw(&key, 0, v.expect("a coordinate"));
    }
    store(doc, item, true, &table, c)
}

/// Change direction (P3D-035): wires leave point `point` of placement `item`, or every point
/// of it, towards `direction` (item coordinates); its pattern made local.
pub fn set_direction(
    doc: &Document,
    item: &Object,
    point: Option<ObjectId>,
    direction: Vec3,
    c: &Completion,
) -> Vec<Change> {
    set_points(doc, item, c, |id| {
        if point.is_none_or(|p| p == id) {
            vector(r3::VECTOR_KEYS, direction)
        } else {
            Vec::new()
        }
    })
}

/// The changes giving each point of placement `item` the values `values` has for it, the
/// pattern made local first.
pub(crate) fn set_points(
    doc: &Document,
    item: &Object,
    c: &Completion,
    values: impl Fn(ObjectId) -> Vec<(String, Option<Value>)>,
) -> Vec<Change> {
    let mut table = rows(doc, item, c);
    table.retain(|r| r.status != Status::PartOnly);
    for row in &mut table {
        for (key, v) in values(row.point.id) {
            match v {
                Some(v) => row.point.props.insert_raw(&key, 0, v),
                None => row.point.props.remove(&key, 0),
            };
        }
    }
    store(doc, item, true, &table, c)
}

/// Generate connection point pattern (P3D-035, PART-028): a pattern named `New_<n>` under
/// `root` of parts database `parts` with the points `points` of a placement.
pub fn generate_pattern(
    parts: &Document,
    root: ObjectId,
    points: &[Object],
) -> (ObjectId, Vec<Change>) {
    let name = (1..)
        .map(|n| format!("New_{n}"))
        .find(|n| pd::pattern(parts, n).is_none())
        .expect("a free name");
    let mut pattern = Object::new(pd::PATTERN_CLASS);
    pattern.parent = Some(root);
    pattern
        .props
        .insert_raw(pd::PATTERN_NAME_KEY, 0, Value::Text(name));
    let id = pattern.id;
    let copies = points.iter().enumerate().map(|(n, p)| {
        let mut p = p.clone();
        p.id = ObjectId::new();
        p.parent = Some(id);
        p.props
            .insert_raw(pd::POINT_POSITION_KEY, 0, Value::Int(n as i64 + 1));
        Change::Insert(p)
    });
    let changes = std::iter::once(Change::Insert(pattern))
        .chain(copies)
        .collect();
    (id, changes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::route3d::tests::P;
    use crate::routing3d::RoutingDirection;
    use seized_geom::view3d::v3;

    struct Placed {
        p: P,
        item: ObjectId,
        c: Completion,
    }

    impl Placed {
        /// Device K1, function point A1, whose part's pattern has A1 at (5, 80, 30).
        fn new() -> Placed {
            let mut p = P::new();
            let f = p.device("-K1", (100.0, 600.0));
            p.with_pattern(f);
            let c = Completion::default();
            let item = crate::route3d::placement_of(&p.s.doc, f, &c).unwrap().0.id;
            Placed { p, item, c }
        }

        fn item(&self) -> &Object {
            self.p.s.doc.get(self.item).unwrap()
        }

        fn rows(&self) -> Vec<Row> {
            rows(&self.p.s.doc, self.item(), &self.c)
        }

        fn points(&self) -> Vec<r3::Point> {
            r3::points(&self.p.s.doc, self.item(), &self.c)
        }

        fn commit(&mut self, changes: Vec<Change>) {
            self.p.s.commit("t", changes).unwrap();
        }

        fn store(&mut self, local: bool, rows: &[Row]) {
            let ch = store(&self.p.s.doc, self.item(), local, rows, &self.c);
            self.commit(ch);
        }

        fn compared(&self, rows: Vec<Row>) -> Vec<Row> {
            let points = rows
                .into_iter()
                .filter(|r| r.status != Status::PartOnly)
                .map(|r| r.point)
                .collect();
            compared(&self.p.s.doc, self.item(), points, &self.c)
        }

        fn set(point: &mut Object, key: &str, v: Value) {
            point.props.insert_raw(key, 0, v);
        }
    }

    fn table(rows: &[Row]) -> Vec<(&str, Status)> {
        rows.iter()
            .map(|r| (r.point.text(pd::POINT_DESIGNATION_KEY), r.status))
            .collect()
    }

    #[test]
    fn a_local_pattern_is_compared_with_the_part_s() {
        // P3D-035: unchanged, in the part but not here, here but not in the part.
        let mut t = Placed::new();
        assert_eq!(table(&t.rows()), [("A1", Status::Unchanged)]);
        let rows = t.rows();
        t.store(true, &rows);
        assert!(r3::is_local(t.item()));
        assert_eq!(table(&t.rows()), [("A1", Status::Unchanged)]);
        let mut rows = t.rows();
        Placed::set(
            &mut rows[0].point,
            "cpp_point.x_position",
            Value::Coord(9.0),
        );
        let rows = t.compared(rows);
        assert_eq!(table(&rows), [("A1", Status::Changed)]);
        t.store(true, &rows);
        assert_eq!(t.points()[0].position, v3(109.0, 680.0, 33.0));
        // Another designation: another point, and the part's is missing.
        let mut rows = t.rows();
        let id = rows[0].point.id;
        Placed::set(
            &mut rows[0].point,
            pd::POINT_DESIGNATION_KEY,
            Value::Text("A2".into()),
        );
        let rows = t.compared(rows);
        let expected = [("A2", Status::PlacementOnly), ("A1", Status::PartOnly)];
        assert_eq!(table(&rows), expected);
        t.store(true, &rows);
        assert_eq!(table(&t.rows()), expected, "the missing one is not stored");
        assert_eq!(t.rows()[0].point.id, id, "changed in place");
        assert_eq!(t.points().len(), 1);
        // Unticked: the part's again.
        let part = part_rows(&t.p.s.doc, t.item, &t.c);
        t.store(false, &part);
        assert!(!r3::is_local(t.item()));
        assert_eq!(table(&t.rows()), [("A1", Status::Unchanged)]);
        assert_eq!(t.points()[0].position, v3(105.0, 680.0, 33.0));
        assert!(
            t.p.s
                .doc
                .children(t.item)
                .all(|o| o.class != pd::POINT_CLASS)
        );
    }

    #[test]
    fn identifying_values_are_given_without_a_local_pattern() {
        // P3D-035: the rest stays the part's and follows it.
        let mut t = Placed::new();
        let mut rows = t.rows();
        Placed::set(
            &mut rows[0].point,
            pd::POINT_DESIGNATION_KEY,
            Value::Text("13".into()),
        );
        Placed::set(&mut rows[0].point, PLUG_KEY, Value::Text("X1".into()));
        Placed::set(&mut rows[0].point, LEVEL_KEY, Value::Int(2));
        t.store(false, &rows);
        assert!(!r3::is_local(t.item()));
        let p = &t.points()[0];
        assert_eq!((p.designation.as_str(), p.plug.as_str()), ("13", "X1"));
        assert_eq!(p.position, v3(105.0, 680.0, 33.0));
        let point = p.id;
        t.p.s
            .commit_system(
                "part",
                vec![Change::set(
                    point,
                    "cpp_point.x_position",
                    Value::Coord(8.0),
                )],
            )
            .unwrap();
        assert_eq!(t.points()[0].position.x, 108.0);
        // A local pattern takes them over.
        let rows = t.rows();
        t.store(true, &rows);
        assert!(t.item().get(RENAMED_KEY).is_none());
        assert_eq!(t.points()[0].designation, "13");
        assert_eq!(t.rows()[0].point.get(LEVEL_KEY), Some(&Value::Int(2)));
    }

    #[test]
    fn a_local_pattern_keeps_the_additional_length_of_the_part_s() {
        let mut t = Placed::new();
        let pattern = t.points()[0].id;
        let pattern = t.p.s.doc.get(pattern).unwrap().parent.unwrap();
        t.p.s
            .commit_system(
                "extra",
                vec![Change::set(
                    pattern,
                    "cpp.additional_length",
                    Value::Dec(25.0),
                )],
            )
            .unwrap();
        assert_eq!(t.points()[0].extra, 25.0);
        let rows = t.rows();
        t.store(true, &rows);
        assert_eq!(t.points()[0].extra, 25.0);
    }

    #[test]
    fn adapting_drops_what_contradicts_the_device_and_adds_what_it_lacks() {
        // P3D-035: A1 is on level 0 at the schematic device; A2 of the device has no place
        // of its own yet and lies at the bottom, being even.
        let mut t = Placed::new();
        let mut rows = t.rows();
        let mut other = rows[0].clone();
        other.point.id = ObjectId::new();
        Placed::set(&mut other.point, LEVEL_KEY, Value::Int(3));
        rows.push(other);
        t.store(true, &rows);
        let f = crate::function::device_of(&t.p.s.doc, t.item, &t.c)
            .into_iter()
            .find(|f| *f != t.item)
            .unwrap();
        t.commit(vec![
            Change::set(f, crate::function::DEFINITION_KEY, Value::Text(COIL.into())),
            Change::SetProp {
                id: f,
                key: crate::symbol::POINT_DESIGNATION.into(),
                slot: 2,
                value: Some(Value::Text("A2".into())),
            },
        ]);
        let rows = adapted(&t.p.s.doc, t.item(), &t.c);
        assert_eq!(
            table(&rows),
            [("A1", Status::Unchanged), ("A2", Status::PlacementOnly)]
        );
        t.store(true, &rows);
        let a2 = &t.points()[1];
        assert_eq!(a2.direction, v3(0.0, -1.0, 0.0));
        assert!(a2.position.y < 600.0, "{:?}", a2.position);
        // Which is where the next point picked goes.
        assert_eq!(next_designation(&t.p.s.doc, t.item(), &t.c), "A2");
        let ch = define_point(
            &t.p.s.doc,
            t.item(),
            "A2",
            v3(20.0, 0.0, 10.0),
            v3(0.0, 0.0, 1.0),
            &t.c,
        );
        t.commit(ch);
        assert_eq!(t.points().len(), 2);
        assert_eq!(t.points()[1].position, v3(120.0, 600.0, 13.0));
        assert_eq!(next_designation(&t.p.s.doc, t.item(), &t.c), "1");
    }

    /// A function definition with two connection points.
    const COIL: &str = "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general";

    #[test]
    fn one_point_or_all_of_them_are_turned() {
        // P3D-035: Change direction.
        let mut t = Placed::new();
        let ch = define_point(
            &t.p.s.doc,
            t.item(),
            "A2",
            v3(5.0, 0.0, 30.0),
            v3(0.0, -1.0, 0.0),
            &t.c,
        );
        t.commit(ch);
        let a2 = t.points()[1].id;
        let front = v3(0.0, 0.0, 1.0);
        let ch = set_direction(&t.p.s.doc, t.item(), Some(a2), front, &t.c);
        t.commit(ch);
        let up = v3(0.0, 1.0, 0.0);
        assert_eq!([up, front], [0, 1].map(|n| t.points()[n].direction));
        let left = v3(-1.0, 0.0, 0.0);
        let ch = set_direction(&t.p.s.doc, t.item(), None, left, &t.c);
        t.commit(ch);
        assert_eq!([left, left], [0, 1].map(|n| t.points()[n].direction));
        let ch = r3::set_routing_direction(&t.p.s.doc, &[t.item], RoutingDirection::Down, &t.c);
        t.commit(ch);
        assert!(
            t.points()
                .iter()
                .all(|p| p.routing == RoutingDirection::Down)
        );
    }

    #[test]
    fn a_pattern_of_the_parts_database_is_made_from_a_placement() {
        // P3D-035, PART-028: named New_<n>.
        let t = Placed::new();
        let mut parts = P::new();
        let points: Vec<Object> = t.rows().into_iter().map(|r| r.point).collect();
        for n in 1..=2 {
            let (id, ch) = generate_pattern(&parts.s.doc, parts.root, &points);
            parts.s.commit("t", ch).unwrap();
            let o = parts.s.doc.get(id).unwrap();
            assert_eq!(o.text(pd::PATTERN_NAME_KEY), format!("New_{n}"));
            let copies = pd::points(&parts.s.doc, id);
            assert_eq!(copies.len(), 1);
            assert!(same(copies[0], &points[0]));
            assert!(pd::check_pattern(&parts.s.doc, o).is_empty());
        }
    }
}
