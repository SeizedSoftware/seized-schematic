//! Synchronizing the project's parts with the parts database (T5.11; spec FUN-045, MD-008,
//! PART-001, FUN-034, PRJ-012).
//!
//! The project holds copies of the parts it uses (ADR-0065), each carrying the modification
//! stamp the database gave it (`parts::MODIFIED_KEY`). Comparing stamps tells which side is
//! newer. Database → project replaces the copy, with its templates and rows; project →
//! database only adds parts the database lacks, so a project never overwrites the database.

use crate::command::Change;
use crate::object::{Document, Object, ObjectId};
use crate::part_data as pd;
use crate::part_reference as pr;
use crate::parts::{self, Part};
use crate::value::Value;

/// How a part stands between project and database (FUN-045's status column).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Identical,
    /// The database's part is newer: Update project takes it.
    SystemNewer,
    /// The project's copy is newer: it is not sent to the database.
    ProjectNewer,
    /// Only in the project: Complete system adds it to the database.
    OnlyProject,
    /// Only in the database: not stored in the project.
    OnlySystem,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Identical => "Identical",
            Status::SystemNewer => "System newer",
            Status::ProjectNewer => "Project newer",
            Status::OnlyProject => "Not in the system",
            Status::OnlySystem => "Not stored",
        }
    }
}

/// One part of the comparison: number, variant, the stamps on both sides and the status.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub number: String,
    pub variant: String,
    pub project: Option<i64>,
    pub system: Option<i64>,
    pub status: Status,
}

fn stamp(o: &Object) -> i64 {
    match o.get(parts::MODIFIED_KEY) {
        Some(Value::DateTime(t)) => *t,
        _ => 0,
    }
}

/// The project's stored parts.
pub fn stored(project: &Document) -> Vec<&Object> {
    match pr::store(project) {
        Some(s) => project
            .children(s.id)
            .filter(|o| o.class == parts::CLASS)
            .collect(),
        None => Vec::new(),
    }
}

/// Every part of project and database with its status (FUN-045), by number then variant.
pub fn rows(project: &Document, central: &Document) -> Vec<Row> {
    let mut out: Vec<Row> = Vec::new();
    for p in stored(project) {
        let (n, v) = (Part(p).number(), Part(p).variant());
        let sys = parts::find(central, n, v);
        let status = match sys {
            None => Status::OnlyProject,
            Some(c) => match stamp(c).cmp(&stamp(p)) {
                std::cmp::Ordering::Equal => Status::Identical,
                std::cmp::Ordering::Greater => Status::SystemNewer,
                std::cmp::Ordering::Less => Status::ProjectNewer,
            },
        };
        out.push(Row {
            number: n.to_string(),
            variant: v.to_string(),
            project: Some(stamp(p)),
            system: sys.map(stamp),
            status,
        });
    }
    for c in parts::parts(central) {
        let (n, v) = (Part(c).number(), Part(c).variant());
        if !out.iter().any(|r| r.number == n && r.variant == v) {
            out.push(Row {
                number: n.to_string(),
                variant: v.to_string(),
                project: None,
                system: Some(stamp(c)),
                status: Status::OnlySystem,
            });
        }
    }
    out.sort_by(|a, b| (&a.number, &a.variant).cmp(&(&b.number, &b.variant)));
    out
}

/// Database → project for `wanted` (FUN-045, MD-008): each project copy replaced by the
/// database's part with its templates and rows; a part not stored yet is stored. Parts the
/// database lacks are skipped.
pub fn to_project(
    project: &Document,
    central: &Document,
    wanted: &[(String, String)],
) -> Result<Vec<Change>, String> {
    let mut out = Vec::new();
    let mut fresh: Vec<(String, String)> = Vec::new();
    // P3D-035: the connection point and drilling patterns of the parts are brought up to date with them.
    let mut patterns: Vec<ObjectId> = Vec::new();
    for (n, v) in wanted {
        let Some(part) = parts::find(central, n, v) else {
            continue;
        };
        for (class, name) in pd::pattern_names(central, part) {
            if pd::pattern_of(central, class, &name).is_some()
                && let Some(old) = pd::pattern_of(project, class, &name)
                && !patterns.contains(&old.id)
            {
                patterns.push(old.id);
                out.extend(crate::command::remove_subtree(project, old.id));
            }
        }
        if let Some(old) = pr::stored(project, n, v) {
            // With everything under it: a grouped pin's virtual pins are grandchildren.
            out.extend(crate::command::remove_subtree(project, old.id));
        }
        fresh.push((n.clone(), v.clone()));
    }
    // The store no longer holds them: storing copies them anew.
    let mut scratch = project.clone();
    for c in &out {
        if let Change::Remove(id) = c {
            scratch.remove(*id);
        }
    }
    out.extend(pr::store_parts(&scratch, central, &fresh)?);
    out.extend(definitions(project, central));
    Ok(out)
}

/// The project's copies of part property definitions brought up to date (EDT-054, EDT-058):
/// each copy takes its database definition's values; a copy whose definition the database
/// no longer has, or marks "do not use anymore", is marked so too.
pub fn definitions(project: &Document, central: &Document) -> Vec<Change> {
    use crate::user_properties as up;
    let mut out = Vec::new();
    for copy in up::all(project).into_iter().filter(|p| p.from_parts) {
        let Some(o) = project.get(copy.id) else {
            continue;
        };
        match up::find(central, &copy.name) {
            Some(src) if !src.do_not_use => {
                let Some(so) = central.get(src.id) else {
                    continue;
                };
                for (k, slot, v) in so.props.iter() {
                    if o.props.get(k, slot) != Some(v) {
                        out.push(Change::SetProp {
                            id: o.id,
                            key: k.into(),
                            slot,
                            value: Some(v.clone()),
                        });
                    }
                }
                for (k, slot, _) in o.props.iter() {
                    if k != up::FROM_PARTS_KEY && so.props.get(k, slot).is_none() {
                        out.push(Change::SetProp {
                            id: o.id,
                            key: k.into(),
                            slot,
                            value: None,
                        });
                    }
                }
            }
            _ if !copy.do_not_use => out.extend(up::mark(&[copy.id], true)),
            _ => {}
        }
    }
    out
}

/// Update project (FUN-045, MD-008): every copy whose database part is newer replaced.
pub fn update_project(project: &Document, central: &Document) -> Result<Vec<Change>, String> {
    let newer: Vec<(String, String)> = rows(project, central)
        .into_iter()
        .filter(|r| r.status == Status::SystemNewer)
        .map(|r| (r.number, r.variant))
        .collect();
    to_project(project, central, &newer)
}

/// Project → database for `wanted` (FUN-045: only parts the database lacks, with their
/// templates and rows; existing ones stay unchanged), under the database `root`.
pub fn to_system(
    project: &Document,
    central: &Document,
    root: ObjectId,
    wanted: &[(String, String)],
) -> Vec<Change> {
    let mut out = Vec::new();
    for (n, v) in wanted {
        if parts::find(central, n, v).is_some() {
            continue;
        }
        let Some(p) = pr::stored(project, n, v) else {
            continue;
        };
        let mut copy = Object::new(parts::CLASS);
        copy.parent = Some(root);
        for (k, slot, val) in p.props.iter().filter(|(k, _, _)| !parts::is_mark(k)) {
            copy.props.insert_raw(k, slot, val.clone());
        }
        let id = copy.id;
        out.push(Change::Insert(copy));
        for c in project.children(p.id) {
            let mut row = Object::new(&c.class);
            row.parent = Some(id);
            for (k, slot, val) in c.props.iter() {
                row.props.insert_raw(k, slot, val.clone());
            }
            out.push(Change::Insert(row));
        }
    }
    out
}

/// Complete current system (FUN-045, MD-008): every project-only part added to the database.
pub fn complete_system(project: &Document, central: &Document, root: ObjectId) -> Vec<Change> {
    let only: Vec<(String, String)> = rows(project, central)
        .into_iter()
        .filter(|r| r.status == Status::OnlyProject)
        .map(|r| (r.number, r.variant))
        .collect();
    to_system(project, central, root, &only)
}

/// Removing duplicate and unused parts on reorganization (PRJ-012): stored copies of one part
/// number and variant beyond the first, and copies no part reference names.
pub fn reorganize(project: &Document) -> Vec<Change> {
    let used: Vec<(String, String)> = project
        .of_class(pr::CLASS)
        .map(|r| {
            (
                r.text(pr::NUMBER_KEY).to_string(),
                r.text(pr::VARIANT_KEY).to_string(),
            )
        })
        .collect();
    let mut seen: Vec<(String, String)> = Vec::new();
    let mut out = Vec::new();
    for p in stored(project) {
        let key = (Part(p).number().to_string(), Part(p).variant().to_string());
        if seen.contains(&key) || !used.contains(&key) {
            out.extend(crate::command::remove_subtree(project, p.id));
        } else {
            seen.push(key);
        }
    }
    out
}

/// The stored parts no device uses: those whose number nothing references, and the unused
/// variants of parts still used otherwise (PRJ-041). Copies stored twice count as unused.
pub fn unused(project: &Document) -> (Vec<ObjectId>, Vec<ObjectId>) {
    let gone: std::collections::BTreeSet<ObjectId> = reorganize(project)
        .iter()
        .filter_map(|c| match c {
            Change::Remove(id) => Some(*id),
            _ => None,
        })
        .collect();
    let numbers: std::collections::BTreeSet<&str> = project
        .of_class(pr::CLASS)
        .map(|r| r.text(pr::NUMBER_KEY))
        .collect();
    stored(project)
        .into_iter()
        .filter(|p| gone.contains(&p.id))
        .map(|p| (p.id, numbers.contains(Part(p).number())))
        .fold(
            Default::default(),
            |(mut parts, mut variants), (id, used)| {
                if used {
                    variants.push(id);
                } else {
                    parts.push(id);
                }
                (parts, variants)
            },
        )
}

/// The scheme group of Delete stored part properties (FUN-047): each scheme names the
/// properties it deletes as keys (value `true`).
pub const DELETE_SCHEME_GROUP: &str = "parts.delete_stored_properties";

/// The shipped scheme, deleting the prices (FUN-047's typical use: before hand-over).
pub fn delete_schemes() -> crate::scheme::SchemeSet {
    let prices = [
        "part.discount",
        "part.price_unit",
        "part.purchase_price_packaging_currency_1",
        "part.purchase_price_packaging_currency_2",
        "part.purchase_price_price_unit_currency_1",
        "part.purchase_price_price_unit_currency_2",
    ];
    crate::scheme::SchemeSet::new(
        DELETE_SCHEME_GROUP,
        prices
            .iter()
            .map(|k| (k.to_string(), Value::Bool(true)))
            .collect(),
    )
}

/// The properties scheme `s` deletes.
pub fn delete_keys(s: &crate::scheme::Scheme) -> Vec<String> {
    s.values
        .iter()
        .filter(|(_, v)| matches!(v, Value::Bool(true)))
        .map(|(k, _)| k.clone())
        .collect()
}

/// Delete stored part properties (FUN-047): every value of `keys` from the project's copies
/// of the parts `functions` reference, or from every copy with `None` (the whole project).
/// The part references keep their data; number and variant, which identify a copy, stay.
pub fn delete_properties(
    project: &Document,
    functions: Option<&[ObjectId]>,
    keys: &[String],
) -> Vec<Change> {
    let wanted: Option<Vec<(String, String)>> = functions.map(|fs| {
        fs.iter()
            .flat_map(|f| pr::rows(project, *f))
            .map(|r| (r.number, r.variant))
            .collect()
    });
    let keys: Vec<&String> = keys
        .iter()
        .filter(|k| !matches!(k.as_str(), parts::NUMBER_KEY | parts::VARIANT_KEY))
        .collect();
    let mut out = Vec::new();
    for part in stored(project) {
        let p = Part(part);
        if wanted
            .as_ref()
            .is_some_and(|w| !w.iter().any(|(n, v)| n == p.number() && v == p.variant()))
        {
            continue;
        }
        for (key, slot, _) in part.props.iter() {
            if keys.iter().any(|k| k.as_str() == key) {
                out.push(Change::SetProp {
                    id: part.id,
                    key: key.into(),
                    slot,
                    value: None,
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::{PropertyRegistry, class};

    fn central() -> (Session, ObjectId) {
        let mut s = Session::new(Document::new(), PropertyRegistry::standard()).with_rules(
            Box::new(parts::Stamped {
                now: || 100,
                user: || "ada".into(),
            }),
        );
        let root = parts::new_database("C");
        let id = root.id;
        s.commit_system("db", vec![Change::Insert(root)]).unwrap();
        (s, id)
    }

    fn project() -> Session {
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(Object::new(class::PROJECT))])
            .unwrap();
        s
    }

    fn store(p: &mut Session, c: &Session, n: &str) {
        let ch = pr::store_parts(&p.doc, &c.doc, &[(n.into(), String::new())]).unwrap();
        p.commit_system("store", ch).unwrap();
    }

    #[test]
    fn updating_a_copy_removes_its_whole_tree() {
        // A grouped pin's virtual pins are grandchildren of the part: refreshing the copy
        // must not leave them behind without a parent.
        let (mut c, root) = central();
        let (a, ch) = parts::new_part(&c.doc, root, "A", "").unwrap();
        c.commit("a", vec![ch]).unwrap();
        let mut group = Object::new("harness_pin");
        group.parent = Some(a);
        let mut member = Object::new("harness_pin");
        member.parent = Some(group.id);
        c.commit_system("pins", vec![Change::Insert(group), Change::Insert(member)])
            .unwrap();
        let mut p = project();
        store(&mut p, &c, "A");
        let before = p.doc.len();
        let ch = to_project(&p.doc, &c.doc, &[("A".into(), String::new())]).unwrap();
        p.commit_system("update", ch).unwrap();
        assert_eq!(p.doc.len(), before);
        assert!(
            p.doc
                .iter()
                .all(|o| o.parent.is_none_or(|x| p.doc.get(x).is_some()))
        );
    }

    #[test]
    fn a_part_brings_its_connection_point_pattern_and_updating_renews_it() {
        // P3D-035: the project's 3D placements read the pattern through the stored part.
        let (mut c, root) = central();
        let (a, ch) = parts::new_part(&c.doc, root, "A", "").unwrap();
        c.commit("a", vec![ch]).unwrap();
        let mut p = project();
        store(&mut p, &c, "A");
        let (pattern, ch) = pd::new_pattern(&c.doc, root);
        c.commit("pattern", vec![ch]).unwrap();
        let (_, ch) = pd::add_point(&c.doc, pattern, "A1");
        c.commit("point", vec![ch]).unwrap();
        c.commit(
            "name",
            vec![Change::set(
                a,
                pd::PATTERN_KEY,
                Value::Text("New(1)".into()),
            )],
        )
        .unwrap();
        let update = |p: &mut Session, c: &Session| {
            let ch = to_project(&p.doc, &c.doc, &[("A".into(), String::new())]).unwrap();
            p.commit_system("update", ch).unwrap();
        };
        let designations = |p: &Session| {
            assert_eq!(p.doc.of_class(pd::PATTERN_CLASS).count(), 1);
            pd::pattern_designations(&p.doc, pr::stored(&p.doc, "A", "").unwrap())
        };
        update(&mut p, &c);
        assert_eq!(designations(&p), ["A1"]);
        let (_, ch) = pd::add_point(&c.doc, pattern, "A2");
        c.commit("point", vec![ch]).unwrap();
        update(&mut p, &c);
        assert_eq!(designations(&p), ["A1", "A2"]);
        // A project that lost its pattern, as those of earlier versions have none, gets it
        // when the part is used again.
        let held = pd::pattern(&p.doc, "New(1)").unwrap().id;
        let ch = crate::command::remove_subtree(&p.doc, held);
        p.commit_system("lost", ch).unwrap();
        store(&mut p, &c, "A");
        assert_eq!(designations(&p), ["A1", "A2"]);
    }

    #[test]
    fn a_part_brings_its_drilling_patterns_and_updating_renews_them() {
        // P3D-011, P3D-018: the holes of placed devices are read in the project.
        use crate::drilling as dr;
        let (mut c, root) = central();
        let (a, ch) = parts::new_part(&c.doc, root, "A", "").unwrap();
        c.commit("a", vec![ch]).unwrap();
        // Stored without drilling patterns, as earlier versions did.
        let mut p = project();
        store(&mut p, &c, "A");
        let (pattern, ch) = dr::new_pattern(&c.doc, root);
        c.commit("pattern", vec![ch]).unwrap();
        let hole = |c: &mut Session| {
            let diameter = (dr::DIMENSION_KEYS[0], Value::Dec(4.5));
            let (_, ch) = dr::ITEMS.add(&c.doc, pattern, &[diameter]);
            c.commit("hole", vec![ch]).unwrap();
        };
        hole(&mut c);
        let name = Value::Text("New(1)".into());
        let (_, ch) = dr::REFS.add(&c.doc, a, &[(dr::REF_NAME_KEY, name)]);
        c.commit("ref", vec![ch]).unwrap();
        let holes = |p: &Session| {
            assert_eq!(p.doc.of_class(dr::PATTERN_CLASS).count(), 1);
            let part = pr::stored(&p.doc, "A", "").unwrap();
            assert_eq!(dr::REFS.of(&p.doc, part.id).len(), 1);
            let pattern = dr::pattern(&p.doc, "New(1)").unwrap();
            dr::ITEMS.of(&p.doc, pattern.id).len()
        };
        store(&mut p, &c, "A");
        assert_eq!(holes(&p), 1, "used again, it gets them");
        store(&mut p, &c, "A");
        assert_eq!(holes(&p), 1, "once");
        hole(&mut c);
        let ch = to_project(&p.doc, &c.doc, &[("A".into(), String::new())]).unwrap();
        p.commit_system("update", ch).unwrap();
        assert_eq!(holes(&p), 2);
        let mut fresh = project();
        store(&mut fresh, &c, "A");
        assert_eq!(holes(&fresh), 2);
    }

    #[test]
    fn statuses_update_and_complete() {
        // MD-008 acceptance: a project part older than the database's is overwritten by
        // Update. FUN-045 acceptance: a project-only part sent to the system appears there;
        // an existing, differing one is unchanged.
        let (mut c, root) = central();
        let (a, ch) = parts::new_part(&c.doc, root, "A", "").unwrap();
        c.commit("a", vec![ch]).unwrap();
        let mut p = project();
        store(&mut p, &c, "A");
        assert_eq!(rows(&p.doc, &c.doc)[0].status, Status::Identical);
        // The database's part changes later.
        c = {
            let doc = c.doc.clone();
            let mut s = Session::new(doc, PropertyRegistry::standard()).with_rules(Box::new(
                parts::Stamped {
                    now: || 200,
                    user: || "ada".into(),
                },
            ));
            s.commit(
                "order",
                vec![Change::set(
                    a,
                    "part.order_number",
                    Value::Text("new".into()),
                )],
            )
            .unwrap();
            s
        };
        assert_eq!(rows(&p.doc, &c.doc)[0].status, Status::SystemNewer);
        let ch = update_project(&p.doc, &c.doc).unwrap();
        p.commit_system("update", ch).unwrap();
        let copy = pr::stored(&p.doc, "A", "").unwrap();
        assert_eq!(copy.text("part.order_number"), "new");
        assert_eq!(rows(&p.doc, &c.doc)[0].status, Status::Identical);
        // A project-only part goes to the system; an existing one does not change there.
        let mut only = Object::new(parts::CLASS);
        only.parent = Some(pr::store(&p.doc).unwrap().id);
        only.props
            .insert_raw(parts::NUMBER_KEY, 0, Value::Text("P".into()));
        p.commit_system("only", vec![Change::Insert(only)]).unwrap();
        let copy_id = pr::stored(&p.doc, "A", "").unwrap().id;
        p.commit_system(
            "local",
            vec![Change::set(
                copy_id,
                "part.order_number",
                Value::Text("local".into()),
            )],
        )
        .unwrap();
        let ch = to_system(
            &p.doc,
            &c.doc,
            root,
            &[("P".into(), String::new()), ("A".into(), String::new())],
        );
        c.commit("complete", ch).unwrap();
        assert!(parts::find(&c.doc, "P", "").is_some());
        assert_eq!(
            parts::find(&c.doc, "A", "")
                .unwrap()
                .text("part.order_number"),
            "new"
        );
        assert!(
            complete_system(&p.doc, &c.doc, root).is_empty(),
            "nothing left"
        );
    }

    #[test]
    fn definition_copies_follow_the_database_and_removed_ones_are_marked() {
        // EDT-054, EDT-058: synchronizing updates the project's copies of part property
        // definitions and marks those the database removed.
        use crate::user_properties::{self as up, UserProperty};
        let (mut c, root) = central();
        let (a, ch) = parts::new_part(&c.doc, root, "A", "").unwrap();
        c.commit("a", vec![ch]).unwrap();
        for name in ["Acme.Color", "Acme.Gone"] {
            let (_, ch) = up::create(&c.doc, root, &UserProperty::for_parts(name)).unwrap();
            c.commit("prop", vec![ch]).unwrap();
            c.commit("v", vec![Change::set(a, name, Value::Text("x".into()))])
                .unwrap();
        }
        let mut p = project();
        store(&mut p, &c, "A");
        assert!(up::find(&p.doc, "Acme.Gone").unwrap().from_parts);
        // In the database: Color gets a description, Gone is removed.
        let color = up::find(&c.doc, "Acme.Color").unwrap();
        let mut changed = color.clone();
        changed.description = crate::value::MlText::single(crate::value::Lang::new("en"), "Paint");
        c.commit_system("describe", up::update(&c.doc, &changed).unwrap())
            .unwrap();
        let gone = up::find(&c.doc, "Acme.Gone").unwrap().id;
        c.commit_system(
            "remove",
            vec![
                Change::SetProp {
                    id: a,
                    key: "Acme.Gone".into(),
                    slot: 0,
                    value: None,
                },
                Change::Remove(gone),
            ],
        )
        .unwrap();
        p.commit_system("sync", definitions(&p.doc, &c.doc))
            .unwrap();
        assert_eq!(
            up::find(&p.doc, "Acme.Color")
                .unwrap()
                .description
                .get_exact(&crate::value::Lang::new("en")),
            Some("Paint")
        );
        assert!(up::find(&p.doc, "Acme.Gone").unwrap().do_not_use);
    }

    #[test]
    fn reorganizing_removes_duplicates_and_unused_copies() {
        // PRJ-012: duplicate parts and parts no device uses go.
        let (mut c, root) = central();
        for n in ["A", "B"] {
            let (_, ch) = parts::new_part(&c.doc, root, n, "").unwrap();
            c.commit("p", vec![ch]).unwrap();
        }
        let mut p = project();
        store(&mut p, &c, "A");
        store(&mut p, &c, "B");
        // A duplicate copy of A.
        let mut dup = Object::new(parts::CLASS);
        dup.parent = Some(pr::store(&p.doc).unwrap().id);
        dup.props
            .insert_raw(parts::NUMBER_KEY, 0, Value::Text("A".into()));
        p.commit_system("dup", vec![Change::Insert(dup)]).unwrap();
        // A is used, B is not.
        let mut r = Object::new(pr::CLASS);
        r.parent = p.doc.of_class(class::PROJECT).next().map(|o| o.id);
        r.props
            .insert_raw(pr::NUMBER_KEY, 0, Value::Text("A".into()));
        p.commit_system("ref", vec![Change::Insert(r)]).unwrap();
        p.commit_system("reorganize", reorganize(&p.doc)).unwrap();
        let left: Vec<&str> = stored(&p.doc).iter().map(|o| Part(o).number()).collect();
        assert_eq!(left, ["A"]);
    }

    #[test]
    fn deleting_stored_prices_keeps_the_references() {
        // FUN-047 acceptance: deleting the price leaves the reference data intact; a scope
        // of functions touches only the parts they reference.
        let (mut c, root) = central();
        for n in ["A", "B"] {
            let (id, ch) = parts::new_part(&c.doc, root, n, "").unwrap();
            c.commit("p", vec![ch]).unwrap();
            c.commit(
                "price",
                vec![Change::set(id, "part.discount", Value::Dec(5.0))],
            )
            .unwrap();
        }
        let mut p = project();
        store(&mut p, &c, "A");
        store(&mut p, &c, "B");
        let mut f = Object::new(crate::function::CLASS);
        f.parent = p.doc.of_class(class::PROJECT).next().map(|o| o.id);
        let fid = f.id;
        let mut r = Object::new(pr::CLASS);
        r.parent = Some(fid);
        r.props
            .insert_raw(pr::NUMBER_KEY, 0, Value::Text("A".into()));
        p.commit_system("ref", vec![Change::Insert(f), Change::Insert(r)])
            .unwrap();
        let keys = delete_keys(delete_schemes().get(crate::scheme::DEFAULT_SCHEME).unwrap());
        assert!(keys.contains(&"part.discount".to_string()));
        p.commit("delete", delete_properties(&p.doc, Some(&[fid]), &keys))
            .unwrap();
        let price = |p: &Session, n: &str| {
            pr::stored(&p.doc, n, "")
                .unwrap()
                .get("part.discount")
                .cloned()
        };
        assert_eq!(price(&p, "A"), None);
        assert!(price(&p, "B").is_some(), "outside the scope");
        assert_eq!(pr::rows(&p.doc, fid)[0].number, "A", "the reference stays");
        p.commit("delete", delete_properties(&p.doc, None, &keys))
            .unwrap();
        assert_eq!(price(&p, "B"), None);
        assert!(pr::stored(&p.doc, "B", "").is_some());
    }
}
