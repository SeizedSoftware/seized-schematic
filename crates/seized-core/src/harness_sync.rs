//! Synchronizing a harness library kept apart from the master data with it (ADR-0286; spec
//! HLIB-024): the records of what both sides had in common, the plan of a pass, and the
//! changes each task of it makes on both sides.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::command::Change;
use crate::harness_library as hl;
use crate::object::{Document, Object, ObjectId, follow_copies};
use crate::part_data as pd;
use crate::parts::{self, Part};
use crate::value::Value;

/// The library's master database, on its root: a location as in a connection file. Without
/// one the library is its own master data (ADR-0153).
pub const MASTER_KEY: &str = "parts_db.harness_master";
/// The setting of the synchronizer inside the program (HLIB-066).
pub const INTEGRATED_SETTING: &str = "user.harness.integrated_synchronizer";
/// A record: what a part had in common with its counterpart when they were last alike.
pub const RECORD_CLASS: &str = "harness_sync_record";
/// The part's id in the library.
pub const LIBRARY_PART_KEY: &str = "harness_sync.library_part";
/// Its counterpart's id in the master database.
pub const MASTER_PART_KEY: &str = "harness_sync.master_part";
/// The modification stamp both had.
pub const STAMP_KEY: &str = "harness_sync.stamp";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Library,
    Master,
}

impl Side {
    pub fn other(self) -> Side {
        match self {
            Side::Library => Side::Master,
            Side::Master => Side::Library,
        }
    }
}

/// What a task does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// `source` of side `from` goes to the other side, onto `target` when it is there.
    Copy {
        from: Side,
        source: ObjectId,
        target: Option<ObjectId>,
    },
    /// The part was deleted on the other side: it goes on `side` too.
    Delete { side: Side, part: ObjectId },
    /// Both sides are alike already; only the record is missing or old.
    Agree { library: ObjectId, master: ObjectId },
    /// The part is gone on both sides.
    Forget,
}

/// One part of a pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    pub number: String,
    pub variant: String,
    pub action: Action,
    /// The part's record, if it has one.
    pub record: Option<ObjectId>,
}

/// What a pass has to do.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    pub tasks: Vec<Task>,
    /// Whether something waits that a later pass finds without another change.
    pub later: bool,
}

/// The changes of a task on both sides; the record's are the library's.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Changes {
    pub library: Vec<Change>,
    pub master: Vec<Change>,
}

struct Record {
    id: ObjectId,
    library: ObjectId,
    master: ObjectId,
    stamp: i64,
}

fn records(library: &Document) -> impl Iterator<Item = Record> {
    library.of_class(RECORD_CLASS).filter_map(|o| {
        Some(Record {
            id: o.id,
            library: ObjectId::parse(o.text(LIBRARY_PART_KEY))?,
            master: ObjectId::parse(o.text(MASTER_PART_KEY))?,
            stamp: time(o, STAMP_KEY),
        })
    })
}

fn time(o: &Object, key: &str) -> i64 {
    match o.get(key) {
        Some(Value::DateTime(t)) => *t,
        _ => 0,
    }
}

fn stamp(o: &Object) -> i64 {
    time(o, parts::MODIFIED_KEY)
}

/// The master database library `doc` is linked to, as stored; empty for none.
pub fn master(doc: &Document) -> &str {
    root(doc).map_or("", |r| r.text(MASTER_KEY))
}

fn root(doc: &Document) -> Option<&Object> {
    doc.of_class(parts::DATABASE_CLASS)
        .find(|o| o.parent.is_none())
}

/// The saved parts of library `doc` that wait for synchronization (HLIB-024: shown light
/// gray); none in a library without a master database.
pub fn waiting(doc: &Document) -> BTreeSet<ObjectId> {
    if master(doc).is_empty() {
        return BTreeSet::new();
    }
    let known: HashMap<ObjectId, i64> = records(doc).map(|r| (r.library, r.stamp)).collect();
    parts::parts(doc)
        .filter(|p| hl::item_type(p).is_some() && !crate::harness_library_ops::is_draft(p))
        .filter(|p| known.get(&p.id) != Some(&stamp(p)))
        .map(|p| p.id)
        .collect()
}

/// What a pass has to do that read both databases during the seconds `read`. Parts of the
/// library in `busy` are open at another user's and wait, as do drafts and parts changed in
/// one of these seconds: another edit in it, after the reading, would leave the same stamp.
pub fn plan(
    library: &Document,
    master: &Document,
    busy: &BTreeSet<ObjectId>,
    read: std::ops::RangeInclusive<i64>,
) -> Plan {
    let mut out = Vec::new();
    let mut later = false;
    let mut seen: BTreeSet<ObjectId> = BTreeSet::new();
    let part = |doc: &'_ Document, id: ObjectId| -> Option<ObjectId> {
        doc.get(id)
            .filter(|o| o.class == parts::CLASS)
            .map(|o| o.id)
    };
    for r in records(library) {
        seen.extend([r.library, r.master]);
        let (l, m) = (
            part(library, r.library).and_then(|id| library.get(id)),
            part(master, r.master).and_then(|id| master.get(id)),
        );
        if let Some(l) = l
            && waits(l, busy)
        {
            later |= busy.contains(&l.id);
            continue;
        }
        let copy = |from: Side, source: ObjectId, target: Option<ObjectId>| Action::Copy {
            from,
            source,
            target,
        };
        let action = match (l, m) {
            (Some(l), Some(m)) => {
                let (at_l, at_m) = (stamp(l), stamp(m));
                if at_l == at_m {
                    if at_l == r.stamp {
                        continue;
                    }
                    Action::Agree {
                        library: l.id,
                        master: m.id,
                    }
                } else if at_m == r.stamp || (at_l != r.stamp && at_l > at_m) {
                    copy(Side::Library, l.id, Some(m.id))
                } else {
                    copy(Side::Master, m.id, Some(l.id))
                }
            }
            // Deleted on one side; edited on the other since, the part stays (ADR-0286).
            (Some(l), None) if stamp(l) != r.stamp => copy(Side::Library, l.id, None),
            (Some(l), None) => Action::Delete {
                side: Side::Library,
                part: l.id,
            },
            (None, Some(m)) if stamp(m) != r.stamp => copy(Side::Master, m.id, None),
            (None, Some(m)) => Action::Delete {
                side: Side::Master,
                part: m.id,
            },
            (None, None) => Action::Forget,
        };
        push(&mut out, l.or(m), action, Some(r.id));
    }
    // Parts without a record: pairs by number and variant, the rest new on their side.
    let key = |o: &Object| (Part(o).number().to_string(), Part(o).variant().to_string());
    let mut masters: BTreeMap<(String, String), &Object> = parts::parts(master)
        .filter(|m| !seen.contains(&m.id))
        .map(|m| (key(m), m))
        .collect();
    for l in parts::parts(library).filter(|l| !seen.contains(&l.id)) {
        let m = masters.remove(&key(l));
        later |= busy.contains(&l.id);
        if waits(l, busy) || (m.is_none() && hl::item_type(l).is_none()) {
            continue;
        }
        let action = match m {
            None => Action::Copy {
                from: Side::Library,
                source: l.id,
                target: None,
            },
            Some(m) if stamp(l) == stamp(m) && stamp(l) != 0 => Action::Agree {
                library: l.id,
                master: m.id,
            },
            Some(m) if stamp(l) > stamp(m) => Action::Copy {
                from: Side::Library,
                source: l.id,
                target: Some(m.id),
            },
            Some(m) => Action::Copy {
                from: Side::Master,
                source: m.id,
                target: Some(l.id),
            },
        };
        push(&mut out, Some(l), action, None);
    }
    for m in masters.into_values() {
        if hl::item_type(m).is_some() {
            let action = Action::Copy {
                from: Side::Master,
                source: m.id,
                target: None,
            };
            push(&mut out, Some(m), action, None);
        }
    }
    out.retain(|t| match t.action {
        Action::Copy { from, source, .. } => {
            let doc = match from {
                Side::Library => library,
                Side::Master => master,
            };
            let settled = doc.get(source).is_some_and(|o| !read.contains(&stamp(o)));
            later |= !settled;
            settled
        }
        _ => true,
    });
    Plan { tasks: out, later }
}

fn waits(part: &Object, busy: &BTreeSet<ObjectId>) -> bool {
    busy.contains(&part.id) || crate::harness_library_ops::is_draft(part)
}

fn push(out: &mut Vec<Task>, part: Option<&Object>, action: Action, record: Option<ObjectId>) {
    let (number, variant) = part.map_or_else(Default::default, |p| {
        (Part(p).number().to_string(), Part(p).variant().to_string())
    });
    out.push(Task {
        number,
        variant,
        action,
        record,
    });
}

/// The changes of `task` on both sides.
pub fn changes(task: &Task, library: &Document, master: &Document) -> Result<Changes, String> {
    let mut out = Changes::default();
    match task.action {
        Action::Forget => out.library.extend(task.record.map(Change::Remove)),
        Action::Delete { side, part } => {
            match side {
                Side::Library => out.library = crate::command::remove_subtree(library, part),
                Side::Master => out.master = crate::command::remove_subtree(master, part),
            }
            out.library.extend(task.record.map(Change::Remove));
        }
        Action::Agree {
            library: l,
            master: m,
        } => {
            let at = library.get(l).map_or(0, stamp);
            out.library.extend(record(task, library, l, m, at)?);
        }
        Action::Copy {
            from,
            source,
            target,
        } => {
            // References to other parts follow them to their counterparts.
            let pairs = records(library).map(|r| match from {
                Side::Library => (r.library, r.master),
                Side::Master => (r.master, r.library),
            });
            let (there, here) = match from {
                Side::Library => (library, master),
                Side::Master => (master, library),
            };
            let (id, changes) = copy(there, source, here, target, pairs.collect())?;
            let at = there.get(source).map_or(0, stamp);
            match from {
                Side::Library => {
                    out.master = changes;
                    out.library = record(task, library, source, id, at)?;
                }
                Side::Master => {
                    out.library = changes;
                    out.library.extend(record(task, library, id, source, at)?);
                }
            }
        }
    }
    Ok(out)
}

/// The record that library part `l` and master part `m` were alike at stamp `at`.
fn record(
    task: &Task,
    library: &Document,
    l: ObjectId,
    m: ObjectId,
    at: i64,
) -> Result<Vec<Change>, String> {
    let values = [
        (LIBRARY_PART_KEY, Value::Text(l.to_string())),
        (MASTER_PART_KEY, Value::Text(m.to_string())),
        (STAMP_KEY, Value::DateTime(at)),
    ];
    if let Some(id) = task.record {
        let sets = values.into_iter().map(|(k, v)| Change::set(id, k, v));
        return Ok(sets.collect());
    }
    let mut o = Object::new(RECORD_CLASS);
    o.parent = Some(root(library).ok_or("No library")?.id);
    for (k, v) in values {
        o.props.insert_raw(k, 0, v);
    }
    Ok(vec![Change::Insert(o)])
}

/// Part `source` of `from` with everything under it in `to`, onto part `target` when given,
/// with what it names and `to` lacks; and the part's id there. `copies` tells the
/// counterparts of other parts.
fn copy(
    from: &Document,
    source: ObjectId,
    to: &Document,
    target: Option<ObjectId>,
    mut copies: HashMap<ObjectId, ObjectId>,
) -> Result<(ObjectId, Vec<Change>), String> {
    let part = from.get(source).ok_or("The part is gone")?;
    let to_root = root(to).ok_or("No parts database")?.id;
    let mut out = companions(from, part, to, to_root)?;
    // The ids stay where they are free, so that references by id hold on both sides.
    let mine: BTreeSet<ObjectId> = target
        .map(|t| to.subtree(t).into_iter().collect())
        .unwrap_or_default();
    let tree = from.subtree(source);
    for id in &tree {
        let there = match target {
            Some(t) if *id == source => t,
            _ if to.get(*id).is_none() || (mine.contains(id) && Some(*id) != target) => *id,
            _ => ObjectId::new(),
        };
        copies.insert(*id, there);
    }
    // What the part had and has no more goes first, from the leaves up.
    let kept: BTreeSet<ObjectId> = tree.iter().map(|id| copies[id]).collect();
    out.extend(
        target
            .map(|t| crate::command::remove_subtree(to, t))
            .unwrap_or_default()
            .into_iter()
            .filter(|c| !kept.contains(&c.target())),
    );
    for id in &tree {
        let o = from.get(*id).expect("an object of the subtree");
        let mut new = o.clone();
        new.id = copies[id];
        new.parent = if *id == source {
            Some(to_root)
        } else {
            o.parent.map(|p| copies[&p])
        };
        follow_copies(&mut new, &copies);
        match to.get(new.id) {
            Some(old) if old.class == new.class => out.extend(difference(old, &new)),
            Some(_) => return Err("An object of the part has another class there".into()),
            None => out.push(Change::Insert(new)),
        }
    }
    let id = copies[&source];
    // Said even when it is the same: it tells the target's rules not to stamp the part.
    if to.get(id).is_some() {
        out.push(Change::set(
            id,
            parts::MODIFIED_KEY,
            Value::DateTime(stamp(part)),
        ));
    }
    Ok((id, out))
}

/// The changes making `old` like `new`.
fn difference(old: &Object, new: &Object) -> Vec<Change> {
    let mut out = Vec::new();
    if old.parent != new.parent {
        out.push(Change::SetParent {
            id: old.id,
            parent: new.parent,
        });
    }
    for (key, slot, v) in new.props.iter() {
        if key != parts::MODIFIED_KEY && old.props.get(key, slot) != Some(v) {
            out.push(Change::SetProp {
                id: old.id,
                key: key.into(),
                slot,
                value: Some(v.clone()),
            });
        }
    }
    for (key, slot, _) in old.props.iter() {
        if new.props.get(key, slot).is_none() {
            out.push(Change::SetProp {
                id: old.id,
                key: key.into(),
                slot,
                value: None,
            });
        }
    }
    out
}

/// What `part` of `from` names and `to` lacks (ADR-0286): its category, addresses, patterns,
/// free properties, materials and hatches.
fn companions(
    from: &Document,
    part: &Object,
    to: &Document,
    to_root: ObjectId,
) -> Result<Vec<Change>, String> {
    use crate::harness_style as hs;
    use crate::user_properties as up;
    let mut out = categories(from, part, to, to_root)?;
    let mut missing: Vec<&Object> = Vec::new();
    let mut need = |there: Option<&Object>, here: Option<&'_ Object>| {
        if let (Some(o), None) = (there.and_then(|o| from.get(o.id)), here)
            && !missing.iter().any(|m| m.id == o.id)
        {
            missing.push(o);
        }
    };
    for key in [parts::MANUFACTURER_KEY, parts::SUPPLIER_KEY] {
        let short = part.text(key);
        if !short.is_empty() {
            need(parts::address(from, short), parts::address(to, short));
        }
    }
    for (class, name) in pd::pattern_names(from, part) {
        need(
            pd::pattern_of(from, class, &name),
            pd::pattern_of(to, class, &name),
        );
    }
    let subtree = from.subtree(part.id);
    for o in subtree.iter().filter_map(|id| from.get(*id)) {
        for (key, class) in [
            (hs::MATERIAL_KEY, hs::MATERIAL_CLASS),
            (hs::HATCH_KEY, hs::HATCH_CLASS),
        ] {
            let name = o.text(key);
            if !name.is_empty() {
                need(hs::find(from, class, name), hs::find(to, class, name));
            }
        }
    }
    let property = |doc: &'_ Document, key: &str| -> Option<ObjectId> {
        doc.of_class(up::CLASS)
            .find(|o| o.text(up::NAME_KEY) == key)
            .map(|o| o.id)
    };
    for (key, _, _) in part.props.iter() {
        if let Some(id) = property(from, key) {
            need(from.get(id), property(to, key).and_then(|id| to.get(id)));
        }
    }
    for o in missing {
        // With what is under it, a pattern's points for one.
        let mut copies: HashMap<ObjectId, ObjectId> = HashMap::new();
        for id in from.subtree(o.id) {
            let new = if to.get(id).is_none() {
                id
            } else {
                ObjectId::new()
            };
            copies.insert(id, new);
        }
        for id in from.subtree(o.id) {
            let mut c = from.get(id).expect("an object of the subtree").clone();
            c.id = copies[&id];
            c.parent = if id == o.id {
                Some(to_root)
            } else {
                c.parent.map(|p| copies[&p])
            };
            follow_copies(&mut c, &copies);
            out.push(Change::Insert(c));
        }
    }
    Ok(out)
}

/// The category of `part` with its parents, where `to` lacks them.
fn categories(
    from: &Document,
    part: &Object,
    to: &Document,
    to_root: ObjectId,
) -> Result<Vec<Change>, String> {
    let key = part.text(hl::CATEGORY_KEY);
    let theirs = hl::categories(from);
    let Some(wanted) = theirs.iter().find(|c| !key.is_empty() && c.key() == key) else {
        return Ok(Vec::new());
    };
    let mut cats = hl::categories(to);
    let before = cats.len();
    for depth in 1..=wanted.path.len() {
        let path = &wanted.path[..depth];
        match cats.iter().find(|c| c.path == path) {
            Some(c) if c.item_type != wanted.item_type => {
                return Err(format!(
                    "Category {} holds {} parts on the other side",
                    c.key(),
                    c.item_type.label()
                ));
            }
            Some(_) => {}
            None => {
                cats = hl::add_category(
                    &cats,
                    &path[..depth - 1],
                    &path[depth - 1],
                    wanted.item_type,
                )?;
            }
        }
    }
    if cats.len() == before {
        return Ok(Vec::new());
    }
    Ok(vec![Change::set(
        to_root,
        hl::CATEGORIES_KEY,
        Value::Text(hl::categories_text(&cats)),
    )])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::harness_library::ItemType;
    use crate::harness_part::{self as hp, NewItem};
    use crate::props::PropertyRegistry;
    use std::cell::Cell;

    thread_local! {
        static NOW: Cell<i64> = const { Cell::new(100) };
    }

    /// Sets the clock both databases stamp with.
    fn at(t: i64) {
        NOW.with(|n| n.set(t));
    }

    fn database(name: &str) -> Session {
        let mut doc = Document::new();
        doc.insert(parts::new_database(name));
        Session::new(doc, PropertyRegistry::standard()).with_rules(Box::new(parts::Stamped {
            now: || NOW.with(Cell::get),
            user: || "me".into(),
        }))
    }

    fn part(s: &mut Session, number: &str, category: &str) -> ObjectId {
        let top = root(&s.doc).unwrap().id;
        let mut changes = Vec::new();
        let mut cats = hl::categories(&s.doc);
        if !cats.iter().any(|c| c.key() == category) {
            cats = hl::add_category(&cats, &[], category, ItemType::Connector).unwrap();
            changes.push(Change::set(
                top,
                hl::CATEGORIES_KEY,
                Value::Text(hl::categories_text(&cats)),
            ));
        }
        let data = NewItem {
            number: number.into(),
            category: category.into(),
            ..NewItem::default()
        };
        let (id, insert) = hp::new_item(&s.doc, top, ItemType::Connector, &data).unwrap();
        changes.push(insert);
        s.commit("part", changes).unwrap();
        id
    }

    fn describe(s: &mut Session, id: ObjectId, text: &str) {
        s.commit(
            "edit",
            vec![Change::set(
                id,
                "part.weight",
                Value::Dec(text.parse().unwrap()),
            )],
        )
        .unwrap();
    }

    /// One pass at time `t`; the actions it made.
    fn pass(l: &mut Session, m: &mut Session, t: i64) -> Vec<Action> {
        at(t);
        let tasks = plan(&l.doc, &m.doc, &BTreeSet::new(), t..=t).tasks;
        for task in &tasks {
            let c = changes(task, &l.doc, &m.doc).unwrap();
            if !c.master.is_empty() {
                m.commit_system("sync", c.master).unwrap();
            }
            l.commit_system("sync", c.library).unwrap();
        }
        tasks.into_iter().map(|t| t.action).collect()
    }

    fn named<'a>(doc: &'a Document, number: &str) -> &'a Object {
        parts::parts(doc)
            .find(|p| Part(p).number() == number)
            .unwrap()
    }

    fn numbers(s: &Session) -> Vec<String> {
        let mut n: Vec<String> = parts::parts(&s.doc)
            .map(|p| Part(p).number().to_string())
            .collect();
        n.sort();
        n
    }

    #[test]
    fn new_changed_and_deleted_parts_go_to_the_other_side_and_the_last_change_wins() {
        at(100);
        let (mut l, mut m) = (database("L"), database("M"));
        let a = part(&mut l, "A", "Plugs");
        part(&mut m, "B", "Sockets");
        assert!(pass(&mut l, &mut m, 100).is_empty(), "changed this second");
        assert_eq!(pass(&mut l, &mut m, 101).len(), 2);
        assert_eq!(numbers(&l), ["A", "B"]);
        assert_eq!(numbers(&m), ["A", "B"]);
        // The category came along, and both sides are quiet.
        assert_eq!(hl::categories(&m.doc).len(), 2);
        assert!(pass(&mut l, &mut m, 102).is_empty());

        // Both sides changed: the later one wins, the renumbered part stays the same part.
        at(110);
        describe(&mut l, a, "1");
        at(111);
        let am = named(&m.doc, "A").id;
        m.commit(
            "renumber",
            vec![Change::set(am, parts::NUMBER_KEY, Value::Text("A2".into()))],
        )
        .unwrap();
        assert_eq!(pass(&mut l, &mut m, 112).len(), 1);
        assert_eq!(numbers(&l), ["A2", "B"]);
        assert_eq!(l.doc.get(a).unwrap().get("part.weight"), None);

        // Deleted here, untouched there: gone on both sides. Edited there: it comes back.
        at(120);
        let b = named(&l.doc, "B").id;
        for id in [a, b] {
            l.commit("delete", crate::command::remove_subtree(&l.doc, id))
                .unwrap();
        }
        describe(&mut m, am, "2");
        pass(&mut l, &mut m, 121);
        assert_eq!(numbers(&m), ["A2"]);
        assert_eq!(numbers(&l), ["A2"]);
        assert!(pass(&mut l, &mut m, 122).is_empty());
    }

    #[test]
    fn a_part_saved_while_the_databases_are_read_waits() {
        // Reading takes from second 99 to second 101; the part may be saved again in 100.
        at(100);
        let (mut l, m) = (database("L"), database("M"));
        part(&mut l, "A", "Plugs");
        let none = BTreeSet::new();
        let during = plan(&l.doc, &m.doc, &none, 99..=101);
        assert!(during.tasks.is_empty() && during.later);
        assert_eq!(plan(&l.doc, &m.doc, &none, 101..=101).tasks.len(), 1);
    }

    #[test]
    fn open_parts_and_drafts_wait_and_waiting_parts_are_known() {
        at(100);
        let (mut l, mut m) = (database("L"), database("M"));
        let a = part(&mut l, "A", "Plugs");
        assert!(waiting(&l.doc).is_empty(), "no master, nothing to wait for");
        let top = root(&l.doc).unwrap().id;
        l.commit(
            "link",
            vec![Change::set(top, MASTER_KEY, Value::Text("m".into()))],
        )
        .unwrap();
        assert_eq!(waiting(&l.doc), BTreeSet::from([a]));
        let open = plan(&l.doc, &m.doc, &BTreeSet::from([a]), 101..=101);
        assert!(open.tasks.is_empty() && open.later);
        pass(&mut l, &mut m, 101);
        assert!(waiting(&l.doc).is_empty());
        at(110);
        let draft = crate::harness_library_ops::DRAFT_KEY;
        l.commit("draft", vec![Change::set(a, draft, Value::Bool(true))])
            .unwrap();
        assert_eq!(
            plan(&l.doc, &m.doc, &BTreeSet::new(), 111..=111),
            Plan::default()
        );
    }

    #[test]
    fn what_is_under_a_part_follows_its_changes() {
        at(100);
        let (mut l, mut m) = (database("L"), database("M"));
        let a = part(&mut l, "A", "Plugs");
        let (keep, drop) = (hp_number(&mut l, a, "1"), hp_number(&mut l, a, "2"));
        pass(&mut l, &mut m, 101);
        assert!(m.doc.get(keep).is_some() && m.doc.get(drop).is_some());
        at(110);
        l.commit("remove", vec![Change::Remove(drop)]).unwrap();
        hp_number(&mut l, a, "3");
        pass(&mut l, &mut m, 111);
        let am = named(&m.doc, "A");
        let mut values: Vec<&str> = m
            .doc
            .children(am.id)
            .filter(|c| c.class == hp::NUMBER_CLASS)
            .map(|c| c.text(hp::NUMBER_VALUE_KEY))
            .collect();
        values.sort_unstable();
        assert_eq!(values, ["1", "3"]);
    }

    fn hp_number(s: &mut Session, part: ObjectId, value: &str) -> ObjectId {
        let mut o = Object::new(hp::NUMBER_CLASS);
        o.parent = Some(part);
        for (k, v) in [
            (hp::NUMBER_TYPE_KEY, hp::NumberType::Supplier.key()),
            (hp::NUMBER_COMPANY_KEY, value),
            (hp::NUMBER_VALUE_KEY, value),
        ] {
            o.props.insert_raw(k, 0, Value::Text(v.into()));
        }
        let id = o.id;
        s.commit("number", vec![Change::Insert(o)]).unwrap();
        id
    }
}
