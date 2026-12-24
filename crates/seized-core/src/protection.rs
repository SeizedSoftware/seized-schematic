//! Change protection and device protection (T3.21; spec DEV-062…064, DEV-066, DEV-067;
//! ADR-0034).
//!
//! **Change protection** locks an object, and everything below it, against any change and
//! deletion. It has sources that add up (DEV-062): manual protection, and the automatic
//! kinds that later features set (subprojects, pre-planning, working sections, 3D import).
//! Each is set and removed independently; automatic protection can be lifted temporarily.
//! The indicators "change protection" (the object's own) and "change protection
//! (hierarchical)" (its own or inherited from the page or group above) are derived, never
//! stored, so they cannot go stale.
//!
//! **Device protection** keeps a device's functions in the project: deleting a protected
//! placed function only returns its placement, pages deleted around protected functions
//! leave them unplaced, DT adoption leaves their device tags alone, and assigning onto a
//! protected function is refused (DEV-063/064).
//!
//! The session refuses every change that breaks change protection, whatever made it
//! ([`guard`]); only the protection's own properties stay changeable, so protecting, lifting
//! protection and undoing either always work.

use std::collections::HashSet;

use crate::command::Change;
use crate::object::{Document, Object, ObjectId};
use crate::props::class;
use crate::value::Value;

/// The object's own change protection (derived indicator).
pub const CHANGE_KEY: &str = "change_protection";
/// Its own or inherited change protection (derived indicator).
pub const HIERARCHICAL_KEY: &str = "change_protection_hierarchical";
/// The protection sources, comma-separated (hand-written: the spec catalogue has none).
pub const SOURCES_KEY: &str = "change_protection_sources";
/// Automatic protection lifted temporarily (DEV-067).
pub const SUSPENDED_KEY: &str = "change_protection_suspended";
/// Device protection of a function (DEV-063).
pub const DEVICE_KEY: &str = "device_protection";

/// The properties protecting and unprotecting writes: never refused.
const OWN_KEYS: [&str; 3] = [SOURCES_KEY, SUSPENDED_KEY, DEVICE_KEY];

/// The classes that carry change protection of their own (DEV-062/067): pages, functions,
/// structure identifiers, pre-planning segments (PRE-033) and the connection objects
/// (connections, their definition points, potential definition points, interruption points,
/// bundle connection points) and layout spaces (DEV-062).
pub const PROTECTABLE: [&str; 10] = [
    class::PAGE,
    crate::function::CLASS,
    crate::identifier_db::CLASS,
    crate::segments::CLASS,
    crate::connection::CLASS,
    crate::definition_point::CLASS,
    crate::potential::CLASS,
    crate::interruption::CLASS,
    crate::bundle::CLASS,
    crate::layout_space::CLASS,
];

/// The classes that carry device protection (DEV-066: functions, and individual connection
/// objects through the protection dialog; PRE-033: segments).
pub const DEVICE_PROTECTABLE: [&str; 7] = [
    crate::function::CLASS,
    crate::segments::CLASS,
    crate::connection::CLASS,
    crate::definition_point::CLASS,
    crate::potential::CLASS,
    crate::interruption::CLASS,
    crate::bundle::CLASS,
];

/// Where a change protection comes from (DEV-062).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Source {
    /// Set in the protection dialog.
    Manual,
    /// Pages created from macros by pre-planning.
    PrePlanning,
    /// Originals of a filed-off subproject.
    Subproject,
    /// Pages of a completed working section under change tracking.
    WorkingSection,
    /// Objects imported from 3D models of other CAD.
    Import3d,
}

impl Source {
    pub const ALL: [Source; 5] = [
        Source::Manual,
        Source::PrePlanning,
        Source::Subproject,
        Source::WorkingSection,
        Source::Import3d,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Source::Manual => "manual",
            Source::PrePlanning => "pre_planning",
            Source::Subproject => "subproject",
            Source::WorkingSection => "working_section",
            Source::Import3d => "import_3d",
        }
    }

    pub fn from_key(key: &str) -> Option<Source> {
        Source::ALL.into_iter().find(|s| s.key() == key)
    }

    pub fn label(self) -> &'static str {
        match self {
            Source::Manual => "Manual protection",
            Source::PrePlanning => "Pre-planning",
            Source::Subproject => "Filed-off subproject",
            Source::WorkingSection => "Completed working section",
            Source::Import3d => "3D import",
        }
    }

    pub fn automatic(self) -> bool {
        self != Source::Manual
    }
}

/// The change protection sources of `o`.
pub fn sources(o: &Object) -> Vec<Source> {
    o.text(SOURCES_KEY)
        .split(',')
        .filter_map(|k| Source::from_key(k.trim()))
        .collect()
}

/// Whether automatic protection of `o` is lifted for now.
pub fn suspended(o: &Object) -> bool {
    matches!(o.get(SUSPENDED_KEY), Some(Value::Bool(true)))
}

/// Whether `o` is change-protected itself: manually, or automatically and not lifted.
pub fn own(o: &Object) -> bool {
    let s = sources(o);
    s.contains(&Source::Manual) || (s.iter().any(|x| x.automatic()) && !suspended(o))
}

/// Whether `o` is change-protected, itself or through the page or group it lies in.
pub fn protected(doc: &Document, o: &Object) -> bool {
    let mut at = Some(o);
    while let Some(x) = at {
        if own(x) {
            return true;
        }
        at = x.parent.and_then(|p| doc.get(p));
    }
    false
}

/// Whether function `o` is device-protected (DEV-063).
pub fn device(o: &Object) -> bool {
    matches!(o.get(DEVICE_KEY), Some(Value::Bool(true)))
}

/// The change setting source `s` of `o` on or off, the others kept (DEV-062: sources are
/// independent).
pub fn set_source(o: &Object, s: Source, on: bool) -> Change {
    let mut list = sources(o);
    list.retain(|x| *x != s);
    if on {
        list.push(s);
    }
    list.sort_by_key(|x| Source::ALL.iter().position(|y| y == x));
    let text: Vec<&str> = list.iter().map(|x| x.key()).collect();
    Change::SetProp {
        id: o.id,
        key: SOURCES_KEY.into(),
        slot: 0,
        value: (!text.is_empty()).then(|| Value::Text(text.join(","))),
    }
}

/// The change lifting (or restoring) the automatic protection of `o` (DEV-067).
pub fn set_suspended(id: ObjectId, on: bool) -> Change {
    Change::SetProp {
        id,
        key: SUSPENDED_KEY.into(),
        slot: 0,
        value: on.then_some(Value::Bool(true)),
    }
}

/// The change setting device protection of function `id` (DEV-066).
pub fn set_device(id: ObjectId, on: bool) -> Change {
    Change::SetProp {
        id,
        key: DEVICE_KEY.into(),
        slot: 0,
        value: on.then_some(Value::Bool(true)),
    }
}

/// The changes giving every function of the devices of `functions` device protection, or
/// taking it away (DEV-066: the command protects whole devices).
pub fn set_devices(
    doc: &Document,
    functions: &[ObjectId],
    on: bool,
    c: &crate::device_tag::Completion,
) -> Vec<Change> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for f in functions {
        for id in crate::function::device_of(doc, *f, c) {
            if seen.insert(id) && doc.get(id).is_some_and(|o| device(o) != on) {
                out.push(set_device(id, on));
            }
        }
    }
    out
}

/// The devices of `functions` that mix protected and unprotected functions (DEV-064: a
/// device is fully protected only when all its functions are).
pub fn mixed_devices(
    doc: &Document,
    functions: &[ObjectId],
    c: &crate::device_tag::Completion,
) -> Vec<ObjectId> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for f in functions {
        let device_ids = crate::function::device_of(doc, *f, c);
        if !seen.insert(device_ids.clone()) {
            continue;
        }
        let flags: Vec<bool> = device_ids
            .iter()
            .filter_map(|id| doc.get(*id))
            .map(device)
            .collect();
        if flags.iter().any(|b| *b) && flags.iter().any(|b| !*b) {
            out.push(*f);
        }
    }
    out
}

/// Refuses `changes` when one would change, delete, move, or add to a change-protected
/// object, or delete a device-protected function. Protection's own properties are always
/// writable; removing device protection earlier in the same list allows the removal.
pub fn guard(doc: &Document, changes: &[Change]) -> Result<(), String> {
    let refused = |o: &Object| {
        Err(format!(
            "{} is change-protected: lift the protection first",
            describe(doc, o)
        ))
    };
    let mut unprotected: HashSet<ObjectId> = HashSet::new();
    for c in changes {
        match c {
            Change::SetProp { id, key, value, .. } => {
                if OWN_KEYS.contains(&key.as_str()) {
                    if key == DEVICE_KEY && value.is_none() {
                        unprotected.insert(*id);
                    }
                    continue;
                }
                if let Some(o) = doc.get(*id) {
                    if protected(doc, o) {
                        return refused(o);
                    }
                    if let Some(s) = segment_refusal(doc, o, false, &unprotected) {
                        return Err(s);
                    }
                }
            }
            Change::Remove(id) => {
                if let Some(o) = doc.get(*id) {
                    if protected(doc, o) {
                        return refused(o);
                    }
                    if let Some(s) = segment_refusal(doc, o, true, &unprotected) {
                        return Err(s);
                    }
                    if device(o) && !unprotected.contains(id) {
                        let only = if o.class == crate::function::CLASS {
                            "it can only be unplaced"
                        } else {
                            "it cannot be deleted"
                        };
                        return Err(format!("{} is device-protected: {only}", describe(doc, o)));
                    }
                }
            }
            Change::SetParent { id, parent } => {
                if let Some(o) = doc.get(*id) {
                    if protected(doc, o) {
                        return refused(o);
                    }
                    if o.class == crate::segments::CLASS && device(o) && !unprotected.contains(id) {
                        return Err(format!(
                            "{} is device-protected: it cannot be moved",
                            describe(doc, o)
                        ));
                    }
                }
                if let Some(p) = parent.and_then(|p| doc.get(p))
                    && protected(doc, p)
                {
                    return refused(p);
                }
            }
            Change::Insert(o) => {
                if let Some(p) = o.parent.and_then(|p| doc.get(p)) {
                    if protected(doc, p) {
                        return refused(p);
                    }
                    if parts_locked(p, o, &unprotected) {
                        return Err(format!(
                            "{} is device-protected: its parts cannot change",
                            describe(doc, p)
                        ));
                    }
                }
            }
        }
    }
    Ok(())
}

/// Whether `child`, below `parent`, is part data a device-protected segment keeps (PRE-033:
/// its part references and function templates).
fn parts_locked(parent: &Object, child: &Object, unprotected: &HashSet<ObjectId>) -> bool {
    parent.class == crate::segments::CLASS
        && device(parent)
        && !unprotected.contains(&parent.id)
        && [
            crate::part_reference::CLASS,
            crate::function_template::CLASS,
        ]
        .contains(&child.class.as_str())
}

/// Why changing (`remove` false) or deleting `o` breaks a segment's device protection
/// (PRE-033): its part data cannot change, and neither it nor a superior or subordinate
/// segment can be deleted.
fn segment_refusal(
    doc: &Document,
    o: &Object,
    remove: bool,
    unprotected: &HashSet<ObjectId>,
) -> Option<String> {
    let locked = |x: &Object| device(x) && !unprotected.contains(&x.id);
    if let Some(p) = o.parent.and_then(|p| doc.get(p))
        && parts_locked(p, o, unprotected)
    {
        return Some(format!(
            "{} is device-protected: its parts cannot change",
            describe(doc, p)
        ));
    }
    if !remove || o.class != crate::segments::CLASS {
        return None;
    }
    let mut chain = Some(o);
    while let Some(x) = chain.filter(|x| x.class == crate::segments::CLASS) {
        if locked(x) {
            return Some(format!(
                "{} is device-protected: it and its superior segments cannot be deleted",
                describe(doc, x)
            ));
        }
        chain = x.parent.and_then(|p| doc.get(p));
    }
    let below = crate::planning_update::with_descendants(doc, &[o.id]);
    below
        .iter()
        .filter_map(|id| doc.get(*id))
        .find(|x| locked(x))
        .map(|x| {
            format!(
                "{} is device-protected: its superior segments cannot be deleted",
                describe(doc, x)
            )
        })
}

/// How an object is named in messages: a function by its device tag, a page by its name.
fn describe(doc: &Document, o: &Object) -> String {
    let page = |p: &Object| format!("Page {}", p.text("page_name"));
    match o.class.as_str() {
        c if c == crate::function::CLASS => {
            let dt = crate::device_tag::blocks_of(o)
                .into_iter()
                .filter(|(_, v)| !v.is_empty())
                .map(|(_, v)| v)
                .collect::<Vec<_>>()
                .join(".");
            if dt.is_empty() {
                "The function".into()
            } else {
                format!("Function {dt}")
            }
        }
        class::PAGE => page(o),
        c if c == crate::segments::CLASS => {
            format!("Segment {}", crate::segments::full_designation(doc, o))
        }
        c if c == crate::identifier_db::CLASS => format!(
            "Structure identifier {}",
            o.text(crate::identifier_db::IDENTIFIER_KEY)
        ),
        c if c == crate::connection::CLASS => {
            let d = o.text(crate::connection_data::DESIGNATION_KEY);
            if d.is_empty() {
                "The connection".into()
            } else {
                format!("Connection {d}")
            }
        }
        _ => match crate::find::page_of(doc, o).and_then(|p| doc.get(p)) {
            Some(p) => format!("{} (an element on it)", page(p)),
            None => "The object".into(),
        },
    }
}

/// `o` without change protection: a copy is a new object, and what protected the original
/// (a filed-off subproject, a completed revision) says nothing about it. Device protection
/// stays, carried with the main function as the spec wants (DEV-063).
pub fn strip_for_copy(o: &mut Object) {
    o.props.remove(SOURCES_KEY, 0);
    o.props.remove(SUSPENDED_KEY, 0);
}

/// The functions among `ids` that deleting only unplaces (DEV-064), and the rest.
pub fn split_deletion(doc: &Document, ids: &[ObjectId]) -> (Vec<ObjectId>, Vec<ObjectId>) {
    ids.iter().partition(|id| {
        doc.get(**id).is_some_and(|o| {
            o.class == crate::function::CLASS
                && device(o)
                && crate::function::Function(o).can_unplace(doc)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::identifier::Block;
    use crate::props::PropertyRegistry;

    const COIL: &str = "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general";
    const NO: &str = "electrical_engineering/coils_contacts_and_protective_circuits/no_contact/no_contact_2_connection_points/no_auxiliary_contact";

    /// A project with structure segment A1 holding planning object M1 with part P.1:
    /// (session, root, area, object).
    fn segments() -> (Session, ObjectId, ObjectId, ObjectId) {
        use crate::segments as sg;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        s.commit_system("setup", vec![Change::Insert(root)])
            .unwrap();
        let ch = sg::ensure_builtin(&s.doc, root_id);
        s.commit_system("defs", ch).unwrap();
        let (area, ch) = sg::new_segment(
            &s.doc,
            root_id,
            &sg::Basic::StructureSegment.builtin_name(),
            "A1",
        )
        .unwrap();
        s.commit("area", vec![ch]).unwrap();
        let (po, ch) = sg::new_segment(
            &s.doc,
            area,
            &sg::Basic::PlanningObject.builtin_name(),
            "M1",
        )
        .unwrap();
        s.commit("po", vec![ch]).unwrap();
        let ch = crate::part_reference::new_references(
            po,
            &[crate::part_reference::Row::new("P.1", "")],
        )
        .unwrap();
        s.commit("part", ch).unwrap();
        (s, root_id, area, po)
    }

    #[test]
    fn a_change_protected_segment_refuses_edits_and_new_children() {
        // PRE-033 acceptance.
        use crate::segments as sg;
        let (mut s, _, area, po) = segments();
        let o = s.doc.get(area).unwrap().clone();
        s.commit_system("protect", vec![set_source(&o, Source::Manual, true)])
            .unwrap();
        // Its child is protected through it.
        let child = s.doc.get(po).unwrap();
        assert!(protected(&s.doc, child));
        let edit = Change::set(po, "measurand", Value::Text("T".into()));
        assert!(s.commit("edit", vec![edit.clone()]).is_err());
        let (_, ch) = sg::new_segment(
            &s.doc,
            area,
            &sg::Basic::PlanningObject.builtin_name(),
            "M2",
        )
        .unwrap();
        assert!(s.commit("new", vec![ch]).is_err(), "no new child");
        assert!(
            s.commit("delete", crate::segment_tree::delete(&s.doc, &[po]))
                .is_err()
        );
        // Lifted, the edit goes through.
        let o = s.doc.get(area).unwrap().clone();
        s.commit_system("lift", vec![set_source(&o, Source::Manual, false)])
            .unwrap();
        s.commit("edit", vec![edit]).unwrap();
    }

    #[test]
    fn a_device_protected_segment_keeps_its_parts_and_its_branch() {
        // PRE-033: parts fixed, no deletion of it, its superiors or subordinates, no move;
        // other properties stay editable.
        let (mut s, root, area, po) = segments();
        s.commit_system("device", vec![set_device(po, true)])
            .unwrap();
        s.commit(
            "edit",
            vec![Change::set(po, "measurand", Value::Text("T".into()))],
        )
        .unwrap();
        let refs: Vec<Change> = crate::part_reference::references(&s.doc, po)
            .iter()
            .map(|r| Change::Remove(r.id))
            .collect();
        assert!(s.commit("parts", refs).is_err());
        let more = crate::part_reference::new_references(
            po,
            &[crate::part_reference::Row::new("P.2", "")],
        )
        .unwrap();
        assert!(s.commit("parts", more).is_err());
        assert!(
            s.commit("delete", crate::segment_tree::delete(&s.doc, &[area]))
                .is_err()
        );
        assert!(
            s.commit("delete", crate::segment_tree::delete(&s.doc, &[po]))
                .is_err()
        );
        assert!(
            s.commit(
                "move",
                vec![Change::SetParent {
                    id: po,
                    parent: Some(root)
                }]
            )
            .is_err()
        );
        // Removing the protection first allows it.
        let mut ch = vec![set_device(po, false)];
        ch.extend(crate::segment_tree::delete(&s.doc, &[area]));
        s.commit_system("delete", ch).unwrap();
    }

    /// A project with page 1 holding coil K1 and its contact, placed: (session, root, page,
    /// coil, contact).
    fn project() -> (Session, ObjectId, ObjectId, ObjectId, ObjectId) {
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut page = Object::new(class::PAGE);
        page.parent = Some(root_id);
        page.props
            .insert_raw("page_name", 0, Value::Text("1".into()));
        let page_id = page.id;
        s.commit_system("setup", vec![Change::Insert(root), Change::Insert(page)])
            .unwrap();
        let c = crate::device_tag::Completion::default();
        let mut ids = Vec::new();
        for def in [COIL, NO] {
            let (id, changes) =
                crate::function::create(&s.doc, page_id, def, &[(Block::Device, "K1".into())], &c)
                    .unwrap();
            s.commit_system("f", changes).unwrap();
            // Placed: a symbol and an insertion point.
            s.commit_system(
                "place",
                vec![
                    Change::set(id, crate::component::LIBRARY_KEY, Value::Text("L".into())),
                    Change::set(id, crate::component::NUMBER_KEY, Value::Int(1)),
                    Change::set(id, crate::component::VARIANT_KEY, Value::Text("A".into())),
                    Change::set(
                        id,
                        crate::graphics::GEOMETRY_KEY,
                        Value::Shape(seized_geom::Shape::Point {
                            at: seized_geom::pt(10.0 * ids.len() as f64, 0.0),
                        }),
                    ),
                ],
            )
            .unwrap();
            ids.push(id);
        }
        (s, root_id, page_id, ids[0], ids[1])
    }

    #[test]
    fn connections_take_change_and_device_protection() {
        // DEV-066, DEV-067: individual connection objects can be protected; a protected
        // connection cannot be changed or deleted, a device-protected one not deleted.
        let (mut s, root, page, _, _) = project();
        let mut c = Object::new(crate::connection::CLASS);
        c.parent = Some(root);
        let c_id = c.id;
        let mut ip = Object::new(crate::interruption::CLASS);
        ip.parent = Some(page);
        let ip_id = ip.id;
        s.commit_system("insert", vec![Change::Insert(c), Change::Insert(ip)])
            .unwrap();
        let designation = |v: &str| {
            Change::set(
                c_id,
                crate::connection_data::DESIGNATION_KEY,
                Value::Text(v.into()),
            )
        };
        s.commit("name", vec![designation("W1")]).unwrap();

        let o = s.doc.get(c_id).unwrap().clone();
        s.commit_system("protect", vec![set_source(&o, Source::Manual, true)])
            .unwrap();
        let err = s.commit("rename", vec![designation("W2")]).unwrap_err();
        assert!(err.to_string().contains("Connection W1"), "{err}");
        assert!(s.commit("delete", vec![Change::Remove(c_id)]).is_err());
        let o = s.doc.get(c_id).unwrap().clone();
        s.commit_system("lift", vec![set_source(&o, Source::Manual, false)])
            .unwrap();

        s.commit_system(
            "device",
            vec![set_device(c_id, true), set_device(ip_id, true)],
        )
        .unwrap();
        s.commit("rename", vec![designation("W2")]).unwrap();
        let err = s.commit("delete", vec![Change::Remove(c_id)]).unwrap_err();
        assert!(err.to_string().contains("cannot be deleted"), "{err}");
        assert!(s.commit("delete", vec![Change::Remove(ip_id)]).is_err());

        // A protected page protects the interruption points on it.
        s.commit_system("free", vec![set_device(ip_id, false)])
            .unwrap();
        let p = s.doc.get(page).unwrap().clone();
        s.commit_system("protect page", vec![set_source(&p, Source::Manual, true)])
            .unwrap();
        let ip_obj = s.doc.get(ip_id).unwrap();
        assert!(protected(&s.doc, ip_obj));
        assert!(s.commit("delete", vec![Change::Remove(ip_id)]).is_err());
    }

    fn text(s: &Session, id: ObjectId, v: &str) -> Change {
        let _ = s;
        Change::set(
            id,
            "engraving_text",
            Value::MlText(crate::value::MlText::single(
                crate::value::Lang::new("en"),
                v,
            )),
        )
    }

    #[test]
    fn manual_protection_on_a_page_locks_its_functions() {
        // DEV-067 acceptance: manual protection on a page; its functions show hierarchical
        // protection and become read-only.
        let (mut s, _, page, coil, _) = project();
        let p = s.doc.get(page).unwrap().clone();
        s.commit_system("protect", vec![set_source(&p, Source::Manual, true)])
            .unwrap();
        let f = s.doc.get(coil).unwrap();
        assert!(own(s.doc.get(page).unwrap()));
        assert!(!own(f) && protected(&s.doc, f), "hierarchical only");
        let err = s
            .commit_system("edit", vec![text(&s, coil, "x")])
            .unwrap_err();
        assert!(err.to_string().contains("change-protected"), "{err}");
        assert!(
            s.commit_system("delete", vec![Change::Remove(coil)])
                .is_err()
        );
        assert!(
            s.commit_system(
                "rename",
                vec![Change::set(page, "page_name", Value::Text("2".into()))]
            )
            .is_err()
        );
        let mut g = Object::new(class::GRAPHICAL_ELEMENT);
        g.parent = Some(page);
        assert!(
            s.commit_system("add", vec![Change::Insert(g)]).is_err(),
            "nothing joins it"
        );
        // The indicators are derived.
        {
            let settings =
                crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
            let ctx = crate::derived::Context::new(
                &s.doc,
                &settings,
                crate::value::DisplayFormat::from_settings(
                    &settings,
                    crate::value::Lang::new("en"),
                ),
            );
            let f = s.doc.get(coil).unwrap();
            assert_eq!(crate::derived::value(&ctx, f, CHANGE_KEY, 0), None);
            assert_eq!(
                crate::derived::value(&ctx, f, HIERARCHICAL_KEY, 0),
                Some(Value::Bool(true))
            );
        }
        // Lifting it is always possible, and undo returns the protection.
        let p = s.doc.get(page).unwrap().clone();
        s.commit_system("unprotect", vec![set_source(&p, Source::Manual, false)])
            .unwrap();
        s.commit_system("edit", vec![text(&s, coil, "x")]).unwrap();
        s.undo().unwrap();
        s.undo().unwrap();
        assert!(own(s.doc.get(page).unwrap()));
    }

    #[test]
    fn sources_add_up_and_automatic_protection_lifts_temporarily() {
        // DEV-062: each source is removed independently; DEV-067: automatic protection can
        // be lifted for corrections and restored.
        let (mut s, _, page, coil, _) = project();
        let p = || s_doc_page(&s, page);
        fn s_doc_page(s: &Session, page: ObjectId) -> Object {
            s.doc.get(page).unwrap().clone()
        }
        let c1 = set_source(&p(), Source::PrePlanning, true);
        s.commit_system("pre", vec![c1]).unwrap();
        let c2 = set_source(&s_doc_page(&s, page), Source::Subproject, true);
        s.commit_system("sub", vec![c2]).unwrap();
        assert_eq!(
            sources(s.doc.get(page).unwrap()),
            [Source::PrePlanning, Source::Subproject]
        );
        let c3 = set_source(&s_doc_page(&s, page), Source::Subproject, false);
        s.commit_system("back", vec![c3]).unwrap();
        assert!(own(s.doc.get(page).unwrap()), "pre-planning stays");
        s.commit_system("lift", vec![set_suspended(page, true)])
            .unwrap();
        assert!(!protected(&s.doc, s.doc.get(coil).unwrap()));
        s.commit_system("fix", vec![text(&s, coil, "fixed")])
            .unwrap();
        s.commit_system("restore", vec![set_suspended(page, false)])
            .unwrap();
        assert!(protected(&s.doc, s.doc.get(coil).unwrap()));
        // Manual protection cannot be lifted that way.
        let c4 = set_source(&s_doc_page(&s, page), Source::Manual, true);
        s.commit_system("manual", vec![c4, set_suspended(page, true)])
            .unwrap();
        assert!(own(s.doc.get(page).unwrap()));
    }

    #[test]
    fn a_protected_contact_deleted_with_its_page_stays_unplaced() {
        // DEV-063 acceptance: a deleted protected placed contact remains unplaced.
        let (mut s, root, page, coil, contact) = project();
        let c = crate::device_tag::Completion::default();
        let changes = set_devices(&s.doc, &[contact], true, &c);
        assert_eq!(changes.len(), 2, "the whole device");
        s.commit_system("protect", changes).unwrap();
        assert!(device(s.doc.get(coil).unwrap()));
        // Deleting it directly is refused: it can only be unplaced.
        assert!(
            s.commit_system("delete", vec![Change::Remove(contact)])
                .is_err()
        );
        let (unplace, remove) = split_deletion(&s.doc, &[contact, page]);
        assert_eq!((unplace, remove), (vec![contact], vec![page]));
        let changes = crate::page::delete_pages(&s.doc, &[page]).unwrap();
        s.commit_system("delete page", changes).unwrap();
        for id in [coil, contact] {
            let o = s.doc.get(id).expect("kept");
            assert_eq!(o.parent, Some(root), "unplaced");
            assert!(o.get(crate::graphics::GEOMETRY_KEY).is_none());
            assert!(device(o));
        }
        assert!(s.doc.get(page).is_none());
    }

    #[test]
    fn assigning_onto_a_protected_function_is_refused() {
        // DEV-064 acceptance: drag a protected function onto a protected target: refused.
        let (mut s, _, _, coil, contact) = project();
        let c = crate::device_tag::Completion::default();
        s.commit_system(
            "protect",
            vec![set_device(coil, true), set_device(contact, true)],
        )
        .unwrap();
        let err = crate::component::assign(&s.doc, coil, contact, &c).unwrap_err();
        assert!(err.contains("device-protected"), "{err}");
        // An unprotected target takes a protected source's data and protection; the
        // source goes.
        s.commit_system("unprotect", vec![set_device(contact, false)])
            .unwrap();
        let changes = crate::component::assign(&s.doc, coil, contact, &c).unwrap();
        s.commit_system("assign", changes).unwrap();
        assert!(device(s.doc.get(contact).unwrap()));
        assert!(s.doc.get(coil).is_none());
    }

    #[test]
    fn devices_mixing_protection_are_found_and_copies_lose_change_protection() {
        let (mut s, _, page, coil, contact) = project();
        let c = crate::device_tag::Completion::default();
        s.commit_system("half", vec![set_device(coil, true)])
            .unwrap();
        assert_eq!(mixed_devices(&s.doc, &[coil, contact], &c).len(), 1);
        s.commit_system("whole", set_devices(&s.doc, &[coil], true, &c))
            .unwrap();
        assert!(mixed_devices(&s.doc, &[coil, contact], &c).is_empty());
        let p = s.doc.get(page).unwrap().clone();
        s.commit_system("protect", vec![set_source(&p, Source::Manual, true)])
            .unwrap();
        let mut copy = s.doc.get(page).unwrap().clone();
        strip_for_copy(&mut copy);
        assert!(!own(&copy));
        let mut f = s.doc.get(coil).unwrap().clone();
        strip_for_copy(&mut f);
        assert!(device(&f), "device protection travels with copies");
    }
}
