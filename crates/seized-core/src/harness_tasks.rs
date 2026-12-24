//! The tasks list (T10.54, ADR-0162; spec HWS-037, HWS-038): task types in one registry,
//! each with its check and, when it resolves without the user, its resolver; tasks stored
//! per 3D document; processing as one step that keeps user tasks; the cable units checked
//! again with every change; what plugins find; Resolve, Resolve all and
//! Resolve selected (offered only for automatic types); user tasks; filter configurations
//! kept with the document and exchanged as `.sstf` files.

use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::harness_doc as hd;
use crate::harness_doc_exchange::Loader;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// A task, under its document.
pub const CLASS: &str = "harness_task";
pub const TYPE_KEY: &str = "harness_task.type";
pub const OBJECT_KEY: &str = "harness_task.object";
/// The text arguments, one per line.
pub const ARGS_KEY: &str = "harness_task.arguments";
pub const USER_KEY: &str = "harness_task.user";
/// What the object collides with, shown with it.
pub const OTHER_KEY: &str = "harness_task.other";
/// A user task's text.
pub const TEXT_KEY: &str = "harness_task.text";
pub const RESOLVED_KEY: &str = "harness_task.resolved";
/// The document's filter configurations (JSON) and the active one's name.
pub const FILTERS_KEY: &str = "harness_document.task_filters";
pub const ACTIVE_FILTER_KEY: &str = "harness_document.task_filter";
/// The extension of filter configuration files.
pub const FILTER_EXTENSION: &str = "sstf";
/// A user task's type key.
pub const USER_TYPE: &str = "user";
/// The type key of what a plugin found.
pub const PLUGIN_TYPE: &str = "plugin";
/// The type of cable units that are not valid, checked with every change (HWS-040).
const UNIT_TYPE: &str = "invalid_unit";

/// How a task type is resolved (ADR-0162).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    /// By changes alone: offered by Resolve selected.
    Automatic,
    /// With the user: the panel selects the object.
    Interactive,
    /// Manual work only.
    None,
}

/// What a check works on: the document and how placed parts' models load.
pub struct Context<'a> {
    pub doc: &'a Document,
    pub document: ObjectId,
    pub load: &'a Loader<'a>,
    /// The open harness library, for the checks of newer versions.
    pub library: Option<&'a Document>,
    /// The hash of what the file at a path holds now; none when there is no such file.
    pub file_hash: &'a dyn Fn(&str) -> Option<String>,
}

/// One thing a check found: the object concerned, another one it is about, and the text's
/// arguments.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub object: ObjectId,
    pub other: Option<ObjectId>,
    pub args: Vec<String>,
}

/// Words of the program among a task's arguments, which are otherwise names and numbers:
/// English with `{1}`, `{2}` … for its own arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    pub text: &'static str,
    pub args: Vec<String>,
}

/// What begins a [`Said`] in a stored argument, and what divides its parts.
const SAID: char = '\u{2}';
const PART: char = '\u{1f}';

impl Said {
    pub fn new(text: &'static str, args: impl IntoIterator<Item = String>) -> Said {
        let args = args.into_iter().collect();
        Said { text, args }
    }

    /// As it is stored in a task's argument.
    pub fn stored(&self) -> String {
        let mut s = format!("{SAID}{}", self.text);
        for a in &self.args {
            s.push(PART);
            s.push_str(a);
        }
        s
    }

    /// It read in the language `tr` puts texts in.
    pub fn read(&self, tr: &dyn Fn(&str) -> String) -> String {
        filled(tr(self.text), self.args.iter().map(String::as_str))
    }
}

/// `text` with `args` in the places of `{1}`, `{2}` ….
fn filled<'a>(mut text: String, args: impl Iterator<Item = &'a str>) -> String {
    for (k, a) in args.enumerate() {
        text = text.replace(&format!("{{{}}}", k + 1), a);
    }
    text
}

/// Several [`Said`] as one argument.
pub(crate) fn all_said(said: &[Said]) -> String {
    said.iter().map(Said::stored).collect()
}

/// A stored argument read in the language `tr` puts texts in.
fn argument(a: &str, tr: &dyn Fn(&str) -> String) -> String {
    let Some(said) = a.strip_prefix(SAID) else {
        return a.to_string();
    };
    let one = |s: &str| {
        let mut parts = s.split(PART);
        filled(tr(parts.next().unwrap_or_default()), parts)
    };
    said.split(SAID).map(one).collect::<Vec<_>>().join("; ")
}

type Resolver = fn(&Document, ObjectId, ObjectId) -> Result<Vec<Change>, String>;

/// A task type (ADR-0162).
pub struct TaskType {
    pub key: &'static str,
    /// What the filters call it.
    pub name: &'static str,
    /// The English text with `{1}`, `{2}` … for the arguments.
    pub label: &'static str,
    pub resolution: Resolution,
    pub check: fn(&Context) -> Vec<Found>,
    /// For automatic types: the changes resolving the task on its document and object.
    pub resolve: Option<Resolver>,
}

/// The registry: every task type, in the order the panel lists them.
pub fn types() -> &'static [TaskType] {
    crate::harness_task_checks::TYPES
}

/// The type of key `key`.
pub fn task_type(key: &str) -> Option<&'static TaskType> {
    types().iter().find(|t| t.key == key)
}

/// The key and name of everything a filter can choose: the task types and what plugins find.
pub fn choices() -> impl Iterator<Item = (&'static str, &'static str)> {
    let checked = types().iter().map(|t| (t.key, t.name));
    checked.chain([(PLUGIN_TYPE, "Found by plugins")])
}

/// The tasks of `document`, checked and user ones.
pub fn tasks(doc: &Document, document: ObjectId) -> Vec<&Object> {
    doc.children(document)
        .filter(|o| o.class == CLASS)
        .collect()
}

/// Whether task `t` is a user task.
pub fn is_user(t: &Object) -> bool {
    t.get(USER_KEY).and_then(Value::as_bool) == Some(true)
}

/// Whether task `t` is something a plugin found.
pub fn is_plugin(t: &Object) -> bool {
    t.text(TYPE_KEY) == PLUGIN_TYPE
}

/// Whether task `t` is resolved (user tasks; checked tasks go when resolved).
pub fn is_resolved(t: &Object) -> bool {
    t.get(RESOLVED_KEY).and_then(Value::as_bool) == Some(true)
}

/// The object task `t` concerns.
pub fn object(t: &Object) -> Option<ObjectId> {
    ObjectId::parse(t.text(OBJECT_KEY))
}

/// What task `t` is about: its object and the one that collides with.
pub fn objects(t: &Object) -> Vec<ObjectId> {
    let other = ObjectId::parse(t.text(OTHER_KEY));
    object(t).into_iter().chain(other).collect()
}

/// Task `t`'s text: its type's label with the arguments, or a user task's own text.
pub fn text(t: &Object) -> String {
    text_with(t, &str::to_string)
}

/// Task `t`'s text with its type's label put through `tr` (the dialog language) before the
/// arguments go in.
pub fn text_with(t: &Object, tr: &dyn Fn(&str) -> String) -> String {
    if is_user(t) || is_plugin(t) {
        return t.text(TEXT_KEY).to_string();
    }
    let Some(ty) = task_type(t.text(TYPE_KEY)) else {
        return t.text(TYPE_KEY).to_string();
    };
    let args: Vec<String> = t.text(ARGS_KEY).lines().map(|a| argument(a, tr)).collect();
    filled(tr(ty.label), args.iter().map(String::as_str))
}

fn new_task(document: ObjectId, key: &str, object: Option<ObjectId>) -> Object {
    let mut t = Object::new(CLASS);
    t.parent = Some(document);
    t.props.insert_raw(TYPE_KEY, 0, Value::Text(key.into()));
    if let Some(o) = object {
        t.props
            .insert_raw(OBJECT_KEY, 0, Value::Text(o.0.to_string()));
    }
    t
}

/// Perform task processing (HWS-037): the checked tasks found before go, every type's
/// findings now come in; user tasks stay.
pub fn process(ctx: &Context) -> Vec<Change> {
    let mut out: Vec<Change> = tasks(ctx.doc, ctx.document)
        .into_iter()
        .filter(|t| !is_user(t))
        .map(|t| Change::Remove(t.id))
        .collect();
    for ty in types() {
        let found = (ty.check)(ctx).into_iter();
        out.extend(found.map(|f| Change::Insert(checked(ctx.document, ty.key, f))));
    }
    out
}

fn checked(document: ObjectId, key: &str, f: Found) -> Object {
    let mut t = new_task(document, key, Some(f.object));
    if let Some(o) = f.other {
        let id = Value::Text(o.0.to_string());
        t.props.insert_raw(OTHER_KEY, 0, id);
    }
    let args = Value::Text(f.args.join("\n"));
    t.props.insert_raw(ARGS_KEY, 0, args);
    t
}

/// What a plugin found, as tasks: about an object, or without one about `document`.
pub fn plugin_tasks(document: ObjectId, found: Vec<(Option<ObjectId>, String)>) -> Vec<Change> {
    found
        .into_iter()
        .map(|(o, text)| {
            let mut t = new_task(document, PLUGIN_TYPE, o.or(Some(document)));
            t.props.insert_raw(TEXT_KEY, 0, Value::Text(text));
            Change::Insert(t)
        })
        .collect()
}

/// The tasks about cable units that are not valid brought up to date with `doc` (HWS-040:
/// they are checked whenever something is saved, not only by processing).
pub(crate) fn unit_tasks(doc: &Document) -> Vec<Change> {
    use crate::harness_cable_units as cu;
    let mut out = Vec::new();
    let of = |o: &Object| (object(o), o.text(ARGS_KEY).to_string());
    let mut documents: Vec<ObjectId> = Vec::new();
    let units = doc.of_class(cu::CLASS);
    let old = doc
        .of_class(CLASS)
        .filter(|t| t.text(TYPE_KEY) == UNIT_TYPE);
    for d in units.chain(old).filter_map(|o| o.parent) {
        if !documents.contains(&d) {
            documents.push(d);
        }
    }
    for document in documents {
        let now: Vec<Object> = crate::harness_task_more_checks::units_not_valid(doc, document)
            .into_iter()
            .map(|f| checked(document, UNIT_TYPE, f))
            .collect();
        let had = tasks(doc, document)
            .into_iter()
            .filter(|t| t.text(TYPE_KEY) == UNIT_TYPE)
            .collect::<Vec<_>>();
        let gone = had.iter().filter(|t| !now.iter().any(|n| of(n) == of(t)));
        out.extend(gone.map(|t| Change::Remove(t.id)));
        let new = now.iter().filter(|n| !had.iter().any(|t| of(n) == of(t)));
        out.extend(new.map(|n| Change::Insert(n.clone())));
    }
    out
}

/// A user task with `text` (HWS-037), on `object` when given.
pub fn add_user_task(
    document: ObjectId,
    text: &str,
    object: Option<ObjectId>,
) -> Result<(ObjectId, Change), String> {
    if text.trim().is_empty() {
        return Err("A task needs a text".into());
    }
    let mut t = new_task(document, USER_TYPE, object);
    t.props.insert_raw(USER_KEY, 0, Value::Bool(true));
    t.props
        .insert_raw(TEXT_KEY, 0, Value::Text(text.trim().into()));
    Ok((t.id, Change::Insert(t)))
}

/// Whether task `t` resolves without the user.
pub fn automatic(t: &Object) -> bool {
    is_user(t)
        || task_type(t.text(TYPE_KEY)).is_some_and(|ty| ty.resolution == Resolution::Automatic)
}

/// Whether Resolve selected is offered for tasks `ids` (HWS-037): every one automatic.
pub fn can_resolve_selected(doc: &Document, ids: &[ObjectId]) -> bool {
    !ids.is_empty() && ids.iter().all(|i| doc.get(*i).is_some_and(automatic))
}

/// Resolve (HWS-037): each of tasks `ids` that resolves without the user, its object put
/// right and the task removed (a user task marked resolved); the others skipped. Returns
/// the changes and each distinct error once.
pub fn resolve(doc: &Document, document: ObjectId, ids: &[ObjectId]) -> (Vec<Change>, Vec<String>) {
    let mut work = doc.clone();
    let mut out = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    for id in ids {
        let Some(t) = work.get(*id).cloned() else {
            continue;
        };
        let cs = if is_user(&t) {
            Ok(vec![Change::set(t.id, RESOLVED_KEY, Value::Bool(true))])
        } else {
            match (
                task_type(t.text(TYPE_KEY)).and_then(|ty| ty.resolve),
                object(&t),
            ) {
                (Some(f), Some(o)) if work.get(o).is_some() => {
                    f(&work, document, o).map(|mut cs| {
                        cs.push(Change::Remove(t.id));
                        cs
                    })
                }
                // Its object is gone already: the task goes with it.
                (Some(_), _) => Ok(vec![Change::Remove(t.id)]),
                (None, _) => continue,
            }
        };
        match cs {
            Ok(cs) => {
                crate::command::apply_raw(&mut work, cs.clone());
                out.extend(cs);
            }
            Err(e) if !errors.contains(&e) => errors.push(e),
            Err(_) => {}
        }
    }
    (out, errors)
}

/// A filter configuration (HWS-037): a name and the task types it shows.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Filter {
    pub name: String,
    pub types: Vec<String>,
}

/// The filter configurations of `document`.
pub fn filters(doc: &Document, document: ObjectId) -> Vec<Filter> {
    doc.get(document)
        .map(|d| d.text(FILTERS_KEY))
        .filter(|t| !t.is_empty())
        .and_then(|t| serde_json::from_str(t).ok())
        .unwrap_or_default()
}

/// The change storing `filters` on `document`; names must be unique and non-empty.
pub fn set_filters(document: ObjectId, filters: &[Filter]) -> Result<Change, String> {
    for (k, f) in filters.iter().enumerate() {
        if f.name.trim().is_empty() {
            return Err("A filter needs a name".into());
        }
        if filters[..k].iter().any(|g| g.name == f.name) {
            return Err(format!("There is a filter named {} already", f.name));
        }
    }
    Ok(Change::set(
        document,
        FILTERS_KEY,
        Value::Text(serde_json::to_string(filters).expect("filters serialize")),
    ))
}

/// The active filter of `document`, if any.
pub fn active_filter(doc: &Document, document: ObjectId) -> Option<Filter> {
    let name = doc.get(document)?.text(ACTIVE_FILTER_KEY).to_string();
    filters(doc, document).into_iter().find(|f| f.name == name)
}

/// Whether task `t` shows under the active filter (user tasks always do).
pub fn shown(doc: &Document, document: ObjectId, t: &Object) -> bool {
    is_user(t)
        || active_filter(doc, document)
            .is_none_or(|f| f.types.iter().any(|k| k == t.text(TYPE_KEY)))
}

/// Export (HWS-037): filter configurations as file text.
pub fn export_filters(filters: &[Filter]) -> String {
    serde_json::to_string_pretty(filters).expect("filters serialize")
}

/// Import (HWS-037): filter configurations from file text.
pub fn import_filters(text: &str) -> Result<Vec<Filter>, String> {
    serde_json::from_str(text).map_err(|e| format!("This is no task filter file: {e}"))
}

/// The tasks of `document` concerning object `id` (the tree marks them).
pub fn of_object(doc: &Document, document: ObjectId, id: ObjectId) -> Vec<&Object> {
    tasks(doc, document)
        .into_iter()
        .filter(|t| object(t) == Some(id))
        .collect()
}

/// The name an object is reported by.
pub(crate) fn name(doc: &Document, id: ObjectId) -> String {
    doc.get(id)
        .map_or(String::new(), |o| o.text(hd::NAME_KEY).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_library::{self as hl, ItemType};
    use crate::harness_paths::{self as hpa, Draft, End, PathKind};
    use crate::harness_routing as hr;
    use seized_geom::harness_path::Interpolation;

    /// A project with cable part CAB of minimum bending radius 20 mm and one document.
    fn fixture() -> (Document, ObjectId) {
        let mut doc = Document::new();
        let root = Object::new(crate::props::class::PROJECT);
        let mut store = Object::new(crate::parts::DATABASE_CLASS);
        store.parent = Some(root.id);
        let sid = store.id;
        doc.insert(root);
        doc.insert(store);
        let mut p = Object::new(crate::parts::CLASS);
        p.parent = Some(sid);
        p.props
            .insert_raw(crate::parts::NUMBER_KEY, 0, Value::Text("CAB".into()));
        p.props
            .insert_raw(hl::TYPE_KEY, 0, Value::Text(ItemType::Cable.key().into()));
        p.props
            .insert_raw(crate::free_route3d::MIN_RADIUS_KEY, 0, Value::Dec(20.0));
        doc.insert(p);
        let d = Object::new(crate::harness_project::DOCUMENT_CLASS);
        let document = d.id;
        doc.insert(d);
        (doc, document)
    }

    fn path(
        doc: &mut Document,
        document: ObjectId,
        kind: PathKind,
        pts: &[[f64; 3]],
        part: Option<&str>,
    ) -> ObjectId {
        let mut d = Draft::new(kind, Interpolation::RoundedCorners);
        d.start = Some(End::Free(pts[0]));
        d.points = pts[1..pts.len() - 1].to_vec();
        let (id, cs) = hpa::finish(
            doc,
            document,
            &d,
            End::Free(pts[pts.len() - 1]),
            part.map(|n| (n, "")),
        )
        .unwrap();
        apply_raw(doc, cs);
        id
    }

    fn no_models(_: &str) -> Option<std::sync::Arc<seized_geom::model3d::Model>> {
        None
    }

    fn run(doc: &mut Document, document: ObjectId) -> Vec<(String, ObjectId)> {
        let cs = process(&Context {
            doc,
            document,
            load: &no_models,
            library: None,
            file_hash: &|_| None,
        });
        apply_raw(doc, cs);
        tasks(doc, document)
            .iter()
            .filter(|t| !is_user(t))
            .map(|t| (t.text(TYPE_KEY).to_string(), object(t).unwrap()))
            .collect()
    }

    #[test]
    fn a_20_mm_cable_round_a_10_mm_bend_raises_a_bending_radius_task() {
        let (mut doc, document) = fixture();
        let c = path(
            &mut doc,
            document,
            PathKind::Cable,
            &[[0.0; 3], [100.0, 0.0, 0.0], [100.0, 100.0, 0.0]],
            Some("CAB"),
        );
        apply_raw(
            &mut doc,
            vec![Change::set(c, hpa::RADIUS_KEY, Value::Dec(10.0))],
        );
        let found = run(&mut doc, document);
        assert!(
            found.contains(&("bending_radius".to_string(), c)),
            "{found:?}"
        );
        let t = tasks(&doc, document)
            .into_iter()
            .find(|t| t.text(TYPE_KEY) == "bending_radius")
            .unwrap();
        assert!(
            text(t).ends_with("bent to 10 mm where it allows 20 mm"),
            "{}",
            text(t)
        );
        // At 25 mm it is fine.
        apply_raw(
            &mut doc,
            vec![Change::set(c, hpa::RADIUS_KEY, Value::Dec(25.0))],
        );
        assert!(
            !run(&mut doc, document)
                .iter()
                .any(|(k, _)| k == "bending_radius")
        );
    }

    #[test]
    fn resolve_selected_is_offered_for_automatic_tasks_only_and_resolves_them() {
        let (mut doc, document) = fixture();
        let empty = path(
            &mut doc,
            document,
            PathKind::Bundle,
            &[[0.0, 50.0, 0.0], [100.0, 50.0, 0.0]],
            None,
        );
        let c = path(
            &mut doc,
            document,
            PathKind::Cable,
            &[[0.0; 3], [100.0, 0.0, 0.0], [100.0, 100.0, 0.0]],
            Some("CAB"),
        );
        apply_raw(
            &mut doc,
            vec![Change::set(c, hpa::RADIUS_KEY, Value::Dec(10.0))],
        );
        run(&mut doc, document);
        let id_of = |doc: &Document, k: &str| {
            tasks(doc, document)
                .into_iter()
                .find(|t| t.text(TYPE_KEY) == k)
                .unwrap()
                .id
        };
        let auto = id_of(&doc, "empty_bundle");
        let manual = id_of(&doc, "bending_radius");
        assert!(can_resolve_selected(&doc, &[auto]));
        assert!(!can_resolve_selected(&doc, &[auto, manual]));
        assert!(!can_resolve_selected(&doc, &[]));
        let (cs, errors) = resolve(&doc, document, &[auto, manual]);
        assert!(errors.is_empty());
        apply_raw(&mut doc, cs);
        assert!(doc.get(empty).is_none() && doc.get(auto).is_none());
        // The interactive one stays for the user.
        assert!(doc.get(manual).is_some());
    }

    #[test]
    fn a_bundle_through_a_placed_part_collides_unless_hidden() {
        let (mut doc, document) = fixture();
        let (x, c) = hd::new_placement(document, "CAB", "", ItemType::Connector, "X1", [0.0; 3]);
        apply_raw(&mut doc, vec![c]);
        let b = path(
            &mut doc,
            document,
            PathKind::Bundle,
            &[[-100.0, 0.0, 0.0], [100.0, 0.0, 0.0]],
            None,
        );
        let clear = path(
            &mut doc,
            document,
            PathKind::Bundle,
            &[[-100.0, 80.0, 0.0], [100.0, 80.0, 0.0]],
            None,
        );
        let found = run(&mut doc, document);
        assert!(found.contains(&("collision".into(), b)));
        assert!(!found.contains(&("collision".into(), clear)));
        apply_raw(
            &mut doc,
            vec![Change::set(x, hd::HIDDEN_KEY, Value::Bool(true))],
        );
        assert!(
            !run(&mut doc, document)
                .iter()
                .any(|(k, _)| k == "collision")
        );
    }

    #[test]
    fn twists_codes_classes_user_tasks_and_filters() {
        let (mut doc, document) = fixture();
        let b = path(
            &mut doc,
            document,
            PathKind::Bundle,
            &[[0.0; 3], [100.0, 0.0, 0.0]],
            None,
        );
        let tw = path(
            &mut doc,
            document,
            PathKind::Twist,
            &[[0.0, 9.0, 0.0], [100.0, 9.0, 0.0]],
            None,
        );
        let mut cables = Vec::new();
        for (k, code) in ["A", "B"].iter().enumerate() {
            let c = path(
                &mut doc,
                document,
                PathKind::Cable,
                &[[0.0, k as f64, 0.0], [100.0, k as f64, 0.0]],
                None,
            );
            apply_raw(
                &mut doc,
                vec![
                    hr::set_routed(
                        c,
                        &[hr::Segment {
                            organizer: b,
                            index: 0,
                        }],
                    ),
                    Change::set(
                        c,
                        crate::harness_route_class::SEPARATION_KEY,
                        Value::Text((*code).into()),
                    ),
                ],
            );
            cables.push(c);
        }
        // The bundle admits only class X.
        apply_raw(
            &mut doc,
            crate::harness_route_class::set_filter(
                b,
                crate::harness_route_class::Mode::Allow,
                &["X".into()],
            ),
        );
        let (user, c) = add_user_task(document, "Check the clip", Some(b)).unwrap();
        apply_raw(&mut doc, vec![c]);
        let found = run(&mut doc, document);
        assert!(found.contains(&("incorrect_twist".into(), tw)));
        assert!(found.contains(&("separation_code".into(), b)));
        assert_eq!(
            found
                .iter()
                .filter(|(k, _)| k == "electrical_class")
                .count(),
            2
        );
        assert!(!found.iter().any(|(k, _)| k == "empty_bundle"));
        // The user task survives processing and is struck through once resolved.
        assert!(doc.get(user).is_some());
        let (cs, _) = resolve(&doc, document, &[user]);
        apply_raw(&mut doc, cs);
        assert!(is_resolved(doc.get(user).unwrap()));
        // The bundle: the separation code task and the user task (class tasks are on the cables).
        assert_eq!(of_object(&doc, document, b).len(), 2);
        // A filter showing twists only, through a file.
        let f = vec![Filter {
            name: "Twists".into(),
            types: vec!["incorrect_twist".into()],
        }];
        let back = import_filters(&export_filters(&f)).unwrap();
        apply_raw(
            &mut doc,
            vec![
                set_filters(document, &back).unwrap(),
                Change::set(document, ACTIVE_FILTER_KEY, Value::Text("Twists".into())),
            ],
        );
        let shown_kinds: Vec<String> = tasks(&doc, document)
            .into_iter()
            .filter(|t| shown(&doc, document, t))
            .map(|t| t.text(TYPE_KEY).to_string())
            .collect();
        assert!(
            shown_kinds
                .iter()
                .all(|k| k == "incorrect_twist" || k == USER_TYPE)
        );
        assert!(set_filters(document, &[f[0].clone(), f[0].clone()]).is_err());
        assert!(import_filters("nope").is_err());
    }

    #[test]
    fn a_cable_is_bent_along_a_spline_and_runs_into_the_shape_of_a_part() {
        let (mut doc, document) = fixture();
        let c = path(
            &mut doc,
            document,
            PathKind::Cable,
            &[
                [0.0; 3],
                [100.0, 0.0, 0.0],
                [110.0, 10.0, 0.0],
                [110.0, 110.0, 0.0],
            ],
            Some("CAB"),
        );
        let spline = hpa::interpolation_key(Interpolation::Spline);
        let as_spline = Change::set(c, hpa::INTERPOLATION_KEY, Value::Text(spline.into()));
        apply_raw(&mut doc, vec![as_spline]);
        assert!(run(&mut doc, document).contains(&("bending_radius".to_string(), c)));
        // A box 5 mm beside the bundle's middle is only touched by a bundle thick enough.
        let b = path(
            &mut doc,
            document,
            PathKind::Bundle,
            &[[0.0, -50.0, 0.0], [100.0, -50.0, 0.0]],
            None,
        );
        let half = crate::harness_doc_exchange::DEFAULT_SIZE / 2.0;
        let at = [50.0, half - 45.0, 0.0];
        let t = ItemType::Connector;
        let (x, cs) = hd::new_placement(document, "X", "", t, "X1", at);
        apply_raw(&mut doc, vec![cs]);
        for (d, hits) in [(9.0, false), (11.0, true)] {
            apply_raw(
                &mut doc,
                vec![Change::set(b, hpa::DIAMETER_KEY, Value::Dec(d))],
            );
            let found = run(&mut doc, document);
            assert_eq!(found.contains(&("collision".to_string(), b)), hits, "{d}");
        }
        let t = tasks(&doc, document)
            .into_iter()
            .find(|t| t.text(TYPE_KEY) == "collision")
            .unwrap();
        assert_eq!(objects(t), [b, x]);
    }

    #[test]
    fn the_programs_words_among_the_arguments_are_translated() {
        let one = Said::new("start", []);
        let two = Said::new("filled to {1} %", ["120".to_string()]);
        let f = Found {
            object: ObjectId::new(),
            other: None,
            args: vec!["start".into(), one.stored(), all_said(&[one, two])],
        };
        let mut t = checked(ObjectId::new(), "part_versions", f);
        t.props
            .insert_raw(TYPE_KEY, 0, Value::Text(types()[0].key.to_string()));
        let tr = |s: &str| match s {
            "start" => "Anfang".to_string(),
            "filled to {1} %" => "zu {1} % gefüllt".into(),
            _ => "{1}|{2}|{3}".into(),
        };
        assert_eq!(text_with(&t, &tr), "start|Anfang|Anfang; zu 120 % gefüllt");
    }

    #[test]
    fn plugin_findings_are_no_matter_of_resolving() {
        let (mut doc, document) = fixture();
        let found = vec![(None, "Look here".to_string())];
        apply_raw(&mut doc, plugin_tasks(document, found));
        let t = tasks(&doc, document)[0];
        assert_eq!((text(t), object(t)), ("Look here".into(), Some(document)));
        assert!(!can_resolve_selected(&doc, &[t.id]));
    }
}
