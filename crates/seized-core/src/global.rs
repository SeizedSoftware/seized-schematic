//! Global editing (T4.26, ADR-0062; spec EDT-059, EDT-060, EDT-062, EDT-063, DEV-050): a
//! function and its *representations* (the same function drawn single-line, on an overview,
//! as a pair cross-reference …) edited, synchronised and corrected together.
//!
//! * The representations of function `f` are the logical functions of its device with its
//!   definition and connection point designations; PLC points match by their identity
//!   (ADR-0040), distributed terminals by their association (ADR-0053).
//! * Values are read in a fixed representation order, the first non-empty one winning, a
//!   flag true when any representation has it (EDT-060).
//! * An edit is written only where the representations already have a value; empty stays
//!   empty (EDT-060).

use crate::command::Change;
use crate::device_tag::Completion;
use crate::function::{self, Function, Representation};
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// The order values are taken in (EDT-060): multi-line first.
pub const ORDER: [Representation; 12] = [
    Representation::MultiLine,
    Representation::Overview,
    Representation::PairCrossReference,
    Representation::AdditionalMultiLine,
    Representation::AdditionalFluidPower,
    Representation::AdditionalPAndI,
    Representation::SingleLine,
    Representation::PAndI,
    Representation::Topology,
    Representation::Functional,
    Representation::FluidPower,
    Representation::FluidFunctionOverview,
];

fn rank(r: Representation) -> usize {
    ORDER.iter().position(|x| *x == r).unwrap_or(ORDER.len())
}

/// Properties that are never edited or synchronised globally (EDT-059): what places the
/// component, its own display and format, and what tells its representations apart.
pub fn is_local(key: &str) -> bool {
    crate::component::PLACEMENT_KEYS.contains(&key)
        || matches!(
            key,
            function::REPRESENTATION_KEY
                | function::DEFINITION_KEY
                | function::MAIN_KEY
                | crate::xref::DISPLAY_KEY
                | crate::block_format::FORMAT_KEY
                | crate::layers::LAYER_KEY
                | crate::format::COLOR_KEY
                | crate::format::VISIBILITY_KEY
                | crate::format::LINE_TYPE_KEY
                | crate::format::FILL_KEY
                | crate::symbol::POINT_DESIGNATION
                | "automatically_generated"
                | "macro_id"
                | crate::protection::CHANGE_KEY
        )
        || crate::identifier::DEVICE_BLOCKS
            .iter()
            .any(|b| b.key() == key)
}

fn designations(o: &Object) -> Vec<String> {
    crate::xref::designations(o)
}

/// Function `f` and its representations (EDT-059), in [`ORDER`]: for a PLC point those with
/// its identity, else the logical functions of its device with its definition and connection
/// point designations. A function without a DT is its only representation.
pub fn representations<'a>(doc: &'a Document, f: &'a Object, c: &Completion) -> Vec<&'a Object> {
    // TRM-017: distributed terminals are one terminal shown several times.
    if crate::distributed::is_distributed(f) {
        let g = crate::distributed::group_of(doc, f);
        if g.len() > 1 {
            let mut v: Vec<&Object> = g.iter().filter_map(|id| doc.get(*id)).collect();
            v.sort_by_key(|o| (rank(Function(o).representation()), o.id));
            return v;
        }
    }
    let mut out: Vec<&Object> =
        if crate::plc::is_point(f) && crate::plc::identity(doc, f, c).is_some() {
            let mut v = vec![f];
            v.extend(crate::plc::counterparts(doc, f, c));
            v
        } else {
            let key = Function(f).device_key(c);
            if key.is_empty() || !Function(f).is_logical() {
                return vec![f];
            }
            let def = Function(f).definition_key();
            let ds = designations(f);
            doc.of_class(function::CLASS)
                .filter(|o| {
                    o.id == f.id
                        || (Function(o).is_logical()
                            && Function(o).definition_key() == def
                            && Function(o).device_key(c) == key
                            && designations(o) == ds
                            && Function(o).representation() != Function(f).representation())
                })
                .collect()
        };
    out.sort_by_key(|o| (rank(Function(o).representation()), o.id));
    out
}

fn empty(v: Option<&Value>) -> bool {
    match v {
        None => true,
        Some(Value::Text(t)) => t.is_empty(),
        Some(Value::MlText(m)) => m.is_empty(),
        _ => false,
    }
}

/// The representations of connection `id` (EDT-059, EDT-060): connections whose ends are
/// representations of its ends at the same connection points, either way round, it first.
pub fn connection_representations(doc: &Document, id: ObjectId, c: &Completion) -> Vec<ObjectId> {
    let Some(k) = doc.get(id).and_then(crate::connection::ConnectionRef::of) else {
        return vec![id];
    };
    // FLU-015: a connection of a function overview (fluid power) has no counterpart.
    let overview = |x: crate::connection::ConnectionRef| {
        x.representation() == crate::connection::ConnectionRepresentation::FunctionOverview
    };
    if overview(k) {
        return vec![id];
    }
    let (Some(a), Some(b)) = (k.source(), k.target()) else {
        return vec![id];
    };
    let reps_of = |e: crate::connection::End| -> Vec<ObjectId> {
        doc.get(e.function)
            .map(|f| representations(doc, f, c).iter().map(|o| o.id).collect())
            .unwrap_or_default()
    };
    let (ra, rb) = (reps_of(a), reps_of(b));
    let mut out = vec![id];
    for x in crate::connection::connections(doc) {
        if x.0.id == id || overview(x) {
            continue;
        }
        let (Some(s), Some(t)) = (x.source(), x.target()) else {
            continue;
        };
        let matches = |s: crate::connection::End, t: crate::connection::End| {
            s.point == a.point
                && t.point == b.point
                && ra.contains(&s.function)
                && rb.contains(&t.function)
        };
        if matches(s, t) || matches(t, s) {
            out.push(x.0.id);
        }
    }
    out
}

/// The global value of `key` (EDT-060): the first non-empty value in [`ORDER`]; for a flag,
/// true when any representation has it.
pub fn value(reps: &[&Object], key: &str) -> Option<Value> {
    if reps
        .iter()
        .any(|o| matches!(o.get(key), Some(Value::Bool(_))))
    {
        return Some(Value::Bool(
            reps.iter()
                .any(|o| matches!(o.get(key), Some(Value::Bool(true)))),
        ));
    }
    reps.iter()
        .map(|o| o.get(key))
        .find(|v| !empty(*v))
        .flatten()
        .cloned()
}

/// The changes writing `value` of `key` globally (EDT-060): into the representations whose
/// value is not empty (empty stays empty); when every one is empty, into `edited`, the one
/// the dialog was opened on. Local properties go to `edited` alone.
pub fn write(reps: &[&Object], edited: ObjectId, key: &str, value: Option<Value>) -> Vec<Change> {
    let set = |id| Change::SetProp {
        id,
        key: key.into(),
        slot: 0,
        value: value.clone(),
    };
    if is_local(key) {
        return vec![set(edited)];
    }
    let filled: Vec<&&Object> = reps.iter().filter(|o| !empty(o.get(key))).collect();
    if filled.is_empty() {
        return vec![set(edited)];
    }
    filled
        .into_iter()
        .filter(|o| o.get(key) != value.as_ref())
        .map(|o| set(o.id))
        .collect()
}

/// The changes making `ids` main functions (EDT-062): each becomes main and the other main
/// functions of its device in its representation type become auxiliary.
pub fn assign_main(doc: &Document, ids: &[ObjectId], c: &Completion) -> Vec<Change> {
    let mut out = Vec::new();
    for o in ids.iter().filter_map(|id| doc.get(*id)) {
        let key = Function(o).device_key(c);
        let r = Function(o).representation();
        if !Function(o).is_main() {
            out.push(Change::set(o.id, function::MAIN_KEY, Value::Bool(true)));
        }
        if key.is_empty() {
            continue;
        }
        for x in doc.of_class(function::CLASS) {
            if x.id != o.id
                && !ids.contains(&x.id)
                && Function(x).is_main()
                && Function(x).representation() == r
                && Function(x).device_key(c) == key
            {
                out.push(Change::set(x.id, function::MAIN_KEY, Value::Bool(false)));
            }
        }
    }
    out
}

/// The correction run (EDT-062): per device and representation type with more than one main
/// function, the first in that type stays main, the others become auxiliary; a device with
/// main functions in several types keeps them only in `priority` (when it has one there).
/// Main terminals of one strip and designation are corrected the same way. Returns the changes.
pub fn correct_mains(doc: &Document, c: &Completion, priority: Representation) -> Vec<Change> {
    use std::collections::BTreeMap;
    let mut by_device: BTreeMap<String, Vec<&Object>> = BTreeMap::new();
    for o in doc.of_class(function::CLASS) {
        let f = Function(o);
        if f.is_logical() && f.is_main() && !f.device_key(c).is_empty() {
            by_device.entry(f.device_key(c)).or_default().push(o);
        }
    }
    let mut out = Vec::new();
    for (_, mut mains) in by_device {
        if mains.len() < 2 {
            continue;
        }
        mains.sort_by_key(|o| {
            let r = Function(o).representation();
            (r != priority, rank(r), o.id)
        });
        for o in &mains[1..] {
            out.push(Change::set(o.id, function::MAIN_KEY, Value::Bool(false)));
        }
    }
    // Surplus main terminals: one per strip and designation.
    let mut terminals: BTreeMap<(String, String), Vec<&Object>> = BTreeMap::new();
    for o in doc.of_class(function::CLASS) {
        if crate::terminal::is_terminal(o) && crate::terminal::is_main(o) {
            terminals
                .entry((
                    Function(o).device_key(c),
                    crate::terminal::designation(o).to_string(),
                ))
                .or_default()
                .push(o);
        }
    }
    for (_, mut v) in terminals {
        if v.len() < 2 {
            continue;
        }
        v.sort_by_key(|o| {
            let r = Function(o).representation();
            (r != priority, rank(r), o.id)
        });
        for o in &v[1..] {
            out.push(Change::set(
                o.id,
                function::MAIN_TERMINAL_KEY,
                Value::Bool(false),
            ));
        }
    }
    out
}

/// The changes synchronising the representations of `functions` from `source` (EDT-063):
/// every function of representation type `source` among them passes its properties, except
/// the local ones, to its other representations. With `copy_empty` a property the source
/// lacks is cleared in them too; else it stays.
pub fn synchronise(
    doc: &Document,
    functions: &[ObjectId],
    source: Representation,
    copy_empty: bool,
    c: &Completion,
) -> Vec<Change> {
    let mut out = Vec::new();
    let mut done = std::collections::HashSet::new();
    for o in functions.iter().filter_map(|id| doc.get(*id)) {
        for s in representations(doc, o, c) {
            if Function(s).representation() != source || !done.insert(s.id) {
                continue;
            }
            for t in representations(doc, s, c) {
                if t.id == s.id {
                    continue;
                }
                let mut keys: Vec<(String, u16)> = s
                    .props
                    .iter()
                    .map(|(k, slot, _)| (k.to_string(), slot))
                    .collect();
                if copy_empty {
                    keys.extend(t.props.iter().map(|(k, slot, _)| (k.to_string(), slot)));
                }
                keys.sort();
                keys.dedup();
                for (k, slot) in keys {
                    if is_local(&k) {
                        continue;
                    }
                    let want = s.props.get(&k, slot);
                    if want.is_none() && !copy_empty {
                        continue;
                    }
                    if t.props.get(&k, slot) != want {
                        out.push(Change::SetProp {
                            id: t.id,
                            key: k.clone(),
                            slot,
                            value: want.cloned(),
                        });
                    }
                }
            }
        }
    }
    out
}

/// Project setting (EDT-063): synchronising clears properties the source representation lacks.
pub const COPY_EMPTY_SETTING: &str = "project.editing.synchronize_empty_properties";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Change, Session};
    use crate::identifier::Block;
    use crate::props::PropertyRegistry;
    use crate::value::{Lang, MlText};

    const COIL: &str = "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general";
    const MOTOR: &str = COIL;

    fn session() -> (Session, ObjectId) {
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        let root = Object::new(crate::props::class::PROJECT);
        let id = root.id;
        s.commit_system("root", vec![Change::Insert(root)]).unwrap();
        (s, id)
    }

    fn add(
        s: &mut Session,
        root: ObjectId,
        r: Representation,
        main: bool,
        props: &[(&str, Value)],
    ) -> ObjectId {
        let mut o = Object::new(function::CLASS);
        o.parent = Some(root);
        o.props
            .insert_raw(function::DEFINITION_KEY, 0, Value::Text(COIL.into()));
        o.props
            .insert_raw(Block::Device.key(), 0, Value::Text("K1".into()));
        o.props
            .insert_raw(function::REPRESENTATION_KEY, 0, Value::Int(r.code()));
        o.props.insert_raw(function::MAIN_KEY, 0, Value::Bool(main));
        for (k, v) in props {
            o.props.insert_raw(k, 0, v.clone());
        }
        let id = o.id;
        s.commit("f", vec![Change::Insert(o)]).unwrap();
        id
    }

    fn ml(t: &str) -> Value {
        Value::MlText(MlText::single(Lang::new("en"), t))
    }

    #[test]
    fn a_global_edit_reaches_every_representation_with_a_value() {
        // EDT-059 acceptance: function text changed on the single-line coil changes it on the
        // multi-line and overview ones. EDT-060 acceptance: an empty one stays empty.
        let (mut s, root) = session();
        let t = function::FUNCTION_TEXT_KEY;
        let ml_coil = add(
            &mut s,
            root,
            Representation::MultiLine,
            true,
            &[(t, ml("Pump"))],
        );
        let sl = add(
            &mut s,
            root,
            Representation::SingleLine,
            true,
            &[(t, ml("Pump"))],
        );
        let ov = add(
            &mut s,
            root,
            Representation::Overview,
            false,
            &[(t, ml("Pump"))],
        );
        let c = Completion::default();
        let reps = representations(&s.doc, s.doc.get(sl).unwrap(), &c);
        assert_eq!(
            reps.iter().map(|o| o.id).collect::<Vec<_>>(),
            vec![ml_coil, ov, sl],
            "multi-line first"
        );
        let changes = write(&reps, sl, t, Some(ml("Pump 1")));
        s.commit("edit", changes).unwrap();
        for id in [ml_coil, sl, ov] {
            assert_eq!(s.doc.get(id).unwrap().get(t), Some(&ml("Pump 1")));
        }
        // An empty multi-line text: the overview's shows and the multi-line stays empty.
        s.commit(
            "clear",
            vec![Change::SetProp {
                id: ml_coil,
                key: t.into(),
                slot: 0,
                value: None,
            }],
        )
        .unwrap();
        s.commit("ov", vec![Change::set(ov, t, ml("Overview"))])
            .unwrap();
        let reps = representations(&s.doc, s.doc.get(ml_coil).unwrap(), &c);
        assert_eq!(value(&reps, t), Some(ml("Overview")));
        let changes = write(&reps, ml_coil, t, Some(ml("New")));
        s.commit("edit", changes).unwrap();
        assert_eq!(s.doc.get(ml_coil).unwrap().get(t), None);
        assert_eq!(s.doc.get(ov).unwrap().get(t), Some(&ml("New")));
        // Flags: true if any.
        s.commit(
            "flag",
            vec![Change::set(ov, "safety_function", Value::Bool(true))],
        )
        .unwrap();
        let reps = representations(&s.doc, s.doc.get(ml_coil).unwrap(), &c);
        assert_eq!(value(&reps, "safety_function"), Some(Value::Bool(true)));
    }

    #[test]
    fn a_connection_and_its_representation() {
        // EDT-059: the multi-line wire K1:1–K2:1 and the single-line one between the same
        // points are representations of each other.
        let (mut s, root) = session();
        let k1m = add(
            &mut s,
            root,
            Representation::MultiLine,
            true,
            &[(crate::symbol::POINT_DESIGNATION, Value::Text("A1".into()))],
        );
        let k1s = add(
            &mut s,
            root,
            Representation::SingleLine,
            false,
            &[(crate::symbol::POINT_DESIGNATION, Value::Text("A1".into()))],
        );
        let mut other = |dt: &str, r| {
            let id = add(&mut s, root, r, true, &[]);
            s.commit(
                "dt",
                vec![Change::set(id, Block::Device.key(), Value::Text(dt.into()))],
            )
            .unwrap();
            id
        };
        let k2m = other("K2", Representation::MultiLine);
        let k2s = other("K2", Representation::SingleLine);
        let wire = |s: &mut Session, a: ObjectId, b: ObjectId| {
            let mut o = Object::new(crate::connection::CLASS);
            o.parent = Some(root);
            for (k, v) in [
                (
                    crate::connection::SOURCE_FUNCTION_KEY,
                    Value::Text(a.to_string()),
                ),
                (crate::connection::SOURCE_POINT_KEY, Value::Int(1)),
                (
                    crate::connection::TARGET_FUNCTION_KEY,
                    Value::Text(b.to_string()),
                ),
                (crate::connection::TARGET_POINT_KEY, Value::Int(1)),
            ] {
                o.props.insert_raw(k, 0, v);
            }
            let id = o.id;
            s.commit("wire", vec![Change::Insert(o)]).unwrap();
            id
        };
        let m = wire(&mut s, k1m, k2m);
        let sl = wire(&mut s, k2s, k1s);
        let c = Completion::default();
        assert_eq!(connection_representations(&s.doc, m, &c), vec![m, sl]);
    }

    #[test]
    fn surplus_main_functions_are_corrected_by_priority() {
        // EDT-062 acceptance.
        let (mut s, root) = session();
        let a = add(&mut s, root, Representation::SingleLine, true, &[]);
        let b = add(&mut s, root, Representation::MultiLine, true, &[]);
        let c = Completion::default();
        let changes = correct_mains(&s.doc, &c, Representation::MultiLine);
        s.commit("correct", changes).unwrap();
        assert!(Function(s.doc.get(b).unwrap()).is_main());
        assert!(!Function(s.doc.get(a).unwrap()).is_main());
        // Assign main function: the auxiliary becomes main, the old one auxiliary.
        let aux = add(&mut s, root, Representation::MultiLine, false, &[]);
        let changes = assign_main(&s.doc, &[aux], &c);
        s.commit("assign", changes).unwrap();
        assert!(Function(s.doc.get(aux).unwrap()).is_main());
        assert!(!Function(s.doc.get(b).unwrap()).is_main());
    }

    #[test]
    fn synchronising_from_single_line_overwrites_multi_line_data() {
        // EDT-063 acceptance: 5.5 kW on the single-line motor reaches the multi-line one.
        let (mut s, root) = session();
        let k = "technical_characteristics";
        let ml_m = add(
            &mut s,
            root,
            Representation::MultiLine,
            true,
            &[(k, Value::Text("2.2".into()))],
        );
        let sl = add(
            &mut s,
            root,
            Representation::SingleLine,
            false,
            &[(k, Value::Text("5.5".into()))],
        );
        let c = Completion::default();
        let changes = synchronise(&s.doc, &[ml_m, sl], Representation::SingleLine, false, &c);
        s.commit("sync", changes).unwrap();
        assert_eq!(
            s.doc.get(ml_m).unwrap().get(k),
            Some(&Value::Text("5.5".into()))
        );
        assert!(
            Function(s.doc.get(ml_m).unwrap()).is_main(),
            "main flags stay"
        );
        let _ = MOTOR;
    }
}
