//! Relation analysis and the formula inspector of the configurator (T11.16; spec ECM-021).
//!
//! The analysis view shows an object's relations as a tree: each related object can be
//! expanded in turn, so [`relations`] gives one level and the view asks again. The formula
//! inspector evaluates a parameter with the evaluation recorded (`config_formula::Trace`),
//! reaching into the formulas of every parameter the result depends on.

use crate::config_component as cc;
use crate::config_formula::{self as cf, Expr, Trace};
use crate::config_maintenance as mt;
use crate::config_model as cm;
use crate::config_param_def as pd;
use crate::object::{Document, Object, ObjectId};

/// How an object relates to another (ECM-021), each shown with its own symbol.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Relation {
    /// The class is installed in that one.
    ComponentOf,
    /// The installed or project component is of that class.
    Of,
    SuperClass,
    SubClass,
    /// The class implements that interface.
    Implements,
    ImplementedBy,
    /// The interface extends that interface (ADR-0189).
    Extends,
    ExtendedBy,
    /// The class is the type of that placeholder.
    TypeFor,
    /// The parameter belongs to that class.
    ParameterOf,
    /// The definition is used for that parameter, or the parameter uses that definition.
    UsedFor,
    /// That formula reads the parameter.
    Caller,
    /// The class was copied from that one.
    Original,
    /// That class was copied from it.
    Copy,
}

impl Relation {
    pub fn label(self) -> &'static str {
        match self {
            Relation::ComponentOf => "Component of",
            Relation::Of => "Of class",
            Relation::SuperClass => "Super class",
            Relation::SubClass => "Sub class",
            Relation::Implements => "Implements",
            Relation::ImplementedBy => "Implemented by",
            Relation::Extends => "Extends",
            Relation::ExtendedBy => "Extended by",
            Relation::TypeFor => "Type for placeholder",
            Relation::ParameterOf => "Parameter of",
            Relation::UsedFor => "Used for",
            Relation::Caller => "Caller",
            Relation::Original => "Original",
            Relation::Copy => "Copy",
        }
    }
}

fn is_interface(c: &Object) -> bool {
    c.get(cc::INTERFACE_KEY)
        .and_then(crate::value::Value::as_bool)
        == Some(true)
}

fn lines(o: &Object, key: &str) -> Vec<String> {
    o.text(key)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(String::from)
        .collect()
}

/// The parameters formula `e` reads, each with the component it reads it from: `$Name`,
/// `x.$Name`, `parameter('Name')` and bare names (a bare name is a parameter or a method; a
/// method named like the parameter is counted too).
fn reads<'e>(e: &'e Expr, out: &mut Vec<(&'e Expr, &'e str)>) {
    const THIS: &Expr = &Expr::This;
    let named = |args: &'e [Expr]| match args {
        [Expr::Lit(crate::config_component::Datum::Str(n))] => Some(n.as_str()),
        _ => None,
    };
    match e {
        Expr::Param(n) | Expr::Name(n) => out.push((THIS, n)),
        Expr::Member(t, n) => {
            out.push((t, n));
            reads(t, out);
        }
        Expr::Func(f, args) => {
            if f == "parameter" {
                out.extend(named(args).map(|n| (THIS, n)));
            }
            args.iter().for_each(|a| reads(a, out));
        }
        Expr::Construct(_, items) => items.iter().for_each(|a| reads(a, out)),
        Expr::Call(t, m, args) => {
            if m == "parameter" {
                out.extend(named(args).map(|n| (&**t, n)));
            }
            reads(t, out);
            args.iter().for_each(|a| reads(a, out));
        }
        Expr::Unary(_, x) => reads(x, out),
        Expr::Binary(_, l, r) => {
            reads(l, out);
            reads(r, out);
        }
        Expr::Cond(c, a, b) => {
            reads(c, out);
            reads(a, out);
            reads(b, out);
        }
        Expr::Block(_, body) => reads(body, out),
        Expr::Let(defs, body) => {
            defs.iter().for_each(|(_, e)| reads(e, out));
            reads(body, out);
        }
        Expr::Switch(s, cases, d) => {
            reads(s, out);
            for (labels, r) in cases {
                labels.iter().for_each(|l| reads(l, out));
                reads(r, out);
            }
            reads(d, out);
        }
        Expr::Range(a, b) => {
            reads(a, out);
            reads(b, out);
        }
        Expr::Lit(_) | Expr::This | Expr::Mc | Expr::MRoot => {}
    }
}

/// The classes `this` and `mc` can be of in a formula, where the model says so.
struct Around<'d> {
    this: Option<&'d Object>,
    /// None: unknown.
    mc: Option<Vec<&'d Object>>,
}

/// The classes around the formulas of object `o`.
fn around<'d>(doc: &'d Document, o: &'d Object) -> Around<'d> {
    let parent = o.parent.and_then(|p| doc.get(p));
    let class_of = |x: &Object| cc::class_named(doc, x.text(cc::OF_KEY));
    // The classes a component stands in: a project component's own surroundings are known,
    // an installed one's are the class it is installed in.
    let above = |x: &'d Object| {
        let p = x.parent.and_then(|p| doc.get(p))?;
        match (x.class.as_str(), p.class.as_str()) {
            (cc::INSTALLED_CLASS, _) => Some(vec![p]),
            (cc::INSTANCE_CLASS, cc::INSTANCE_CLASS) => class_of(p).map(|c| vec![c]),
            _ => Some(Vec::new()),
        }
    };
    match (o.class.as_str(), parent) {
        (cc::INSTALLED_CLASS | cc::INSTANCE_CLASS, _) => Around {
            this: class_of(o),
            mc: above(o),
        },
        (cc::VALUE_CLASS, Some(p)) => Around {
            this: class_of(p),
            mc: above(p),
        },
        (_, Some(p)) if p.class == cc::CLASS_CLASS => {
            // Wherever a component of the class, or of one derived from it, can stand.
            let name = cm::absolute_name(doc, p.id);
            let holds = |class: &str, key: &str, fits: &dyn Fn(&Object) -> bool| {
                doc.of_class(class)
                    .filter(|x| cc::class_named(doc, x.text(key)).is_some_and(fits))
                    .filter_map(|x| x.parent.and_then(|c| doc.get(c)))
                    .collect::<Vec<_>>()
            };
            let mut mc = holds(cc::INSTALLED_CLASS, cc::OF_KEY, &|c| {
                cc::is_a(doc, c, &name)
            });
            mc.extend(holds(cc::PLACEHOLDER_CLASS, cc::TYPE_KEY, &|t| {
                cc::is_a(doc, p, &cm::absolute_name(doc, t.id)) || cc::is_a(doc, t, &name)
            }));
            // Put by hand below another project component.
            mc.extend(
                doc.of_class(cc::INSTANCE_CLASS)
                    .filter(|x| class_of(x).is_some_and(|c| cc::is_a(doc, c, &name)))
                    .filter_map(|x| x.parent.and_then(|c| doc.get(c)))
                    .filter_map(class_of),
            );
            Around {
                this: Some(p),
                mc: Some(mc),
            }
        }
        _ => Around {
            this: None,
            mc: None,
        },
    }
}

/// The objects holding formulas that read parameter `p`. Read from `this` or `mc` it has to be
/// a parameter of a component that can stand there; from another expression, whose result is
/// not known before it runs, the name decides.
fn callers(doc: &Document, p: &Object) -> Vec<ObjectId> {
    let Some(owner) = p.parent.and_then(|c| doc.get(c)) else {
        return Vec::new();
    };
    let (name, owner_name) = (cm::name(p), cm::absolute_name(doc, owner.id));
    // A component of class `c` or of one derived from it reads `p` under its name.
    let has = |c: &Object| {
        cc::parameters(doc, c).iter().any(|x| x.id == p.id)
            || cc::is_a(doc, owner, &{ cm::absolute_name(doc, c.id) })
            || cc::is_a(doc, c, &owner_name)
    };
    let mut out = Vec::new();
    for (o, _, f) in mt::formula_texts(doc) {
        let Ok(e) = cf::parse(f) else { continue };
        let mut found = Vec::new();
        reads(&e, &mut found);
        found.retain(|(_, n)| *n == name);
        if found.is_empty() {
            continue;
        }
        let at = around(doc, o);
        if found.iter().any(|(from, _)| match from {
            Expr::This => at.this.is_none_or(has),
            Expr::Mc => at.mc.as_ref().is_none_or(|v| v.iter().any(|c| has(c))),
            _ => true,
        }) {
            out.push(o.id);
        }
    }
    out
}

/// Object `id`'s relations (ECM-021), one level, sorted by relation and absolute name.
pub fn relations(doc: &Document, id: ObjectId) -> Vec<(Relation, ObjectId)> {
    let Some(o) = doc.get(id) else {
        return Vec::new();
    };
    let mut out: Vec<(Relation, ObjectId)> = Vec::new();
    let abs = cm::absolute_name(doc, id);
    match o.class.as_str() {
        cc::CLASS_CLASS => {
            for i in doc
                .of_class(cc::INSTALLED_CLASS)
                .filter(|i| i.text(cc::OF_KEY) == abs)
            {
                out.extend(i.parent.map(|p| (Relation::ComponentOf, p)));
            }
            if let Some(s) = cc::superclass(doc, o) {
                out.push((Relation::SuperClass, s.id));
            }
            for c in doc.of_class(cc::CLASS_CLASS) {
                if c.text(cc::SUPER_KEY) == abs {
                    out.push((Relation::SubClass, c.id));
                }
                if lines(c, cc::INTERFACES_KEY).contains(&abs) {
                    let r = if is_interface(c) {
                        Relation::ExtendedBy
                    } else {
                        Relation::ImplementedBy
                    };
                    out.push((r, c.id));
                }
            }
            let r = if is_interface(o) {
                Relation::Extends
            } else {
                Relation::Implements
            };
            for n in lines(o, cc::INTERFACES_KEY) {
                if let Some(i) = cc::class_named(doc, &n) {
                    out.push((r, i.id));
                }
            }
            if let Some(c) = crate::config_project::original(doc, o) {
                out.push((Relation::Original, c.id));
            }
            out.extend(
                doc.of_class(cc::CLASS_CLASS)
                    .filter(|c| crate::config_project::original(doc, c).is_some_and(|x| x.id == id))
                    .map(|c| (Relation::Copy, c.id)),
            );
            for ph in doc
                .of_class(cc::PLACEHOLDER_CLASS)
                .filter(|p| p.text(cc::TYPE_KEY) == abs)
            {
                out.push((Relation::TypeFor, ph.id));
            }
        }
        cc::INSTALLED_CLASS | cc::INSTANCE_CLASS => {
            if let Some(c) = cc::class_named(doc, o.text(cc::OF_KEY)) {
                out.push((Relation::Of, c.id));
            }
            if o.class == cc::INSTALLED_CLASS {
                out.extend(o.parent.map(|p| (Relation::ComponentOf, p)));
            }
        }
        cc::PARAMETER_CLASS => {
            out.extend(o.parent.map(|p| (Relation::ParameterOf, p)));
            if let Some(d) = pd::definition_of(doc, o) {
                out.push((Relation::UsedFor, d.id));
            }
            out.extend(callers(doc, o).into_iter().map(|c| (Relation::Caller, c)));
        }
        pd::DEF_CLASS => {
            out.extend(
                doc.of_class(cc::PARAMETER_CLASS)
                    .filter(|p| p.text(pd::DEFINITION_KEY) == abs)
                    .map(|p| (Relation::UsedFor, p.id)),
            );
        }
        cc::PLACEHOLDER_CLASS => {
            out.extend(o.parent.map(|p| (Relation::ComponentOf, p)));
            if let Some(c) = cc::class_named(doc, o.text(cc::TYPE_KEY)) {
                out.push((Relation::Of, c.id));
            }
        }
        _ => {}
    }
    out.sort_by_cached_key(|(r, x)| (*r, cm::absolute_name(doc, *x)));
    out.dedup();
    out
}

/// The formula inspector (ECM-021) on project component `instance`'s parameter `name`: its
/// evaluation recorded, the root being the parameter and its child the formula giving it; with
/// `others`, the branches its conditionals do not take evaluated as well (ECA-028).
pub fn inspect(doc: &Document, instance: ObjectId, name: &str, others: bool) -> Trace {
    let mut cx = cf::Context::new(doc).traced().with_other_branches(others);
    // The result is recorded in the trace.
    let _ = cx.eval(&Expr::Param(name.to_string()), instance);
    cx.take_trace()
}

/// The formula inspector on formula `text` (a disabler, a selection) with `this` the
/// component `this`; a formula that does not parse gives a single failed node.
pub fn inspect_formula(doc: &Document, this: ObjectId, text: &str) -> Trace {
    match cf::parse(text) {
        Ok(e) => {
            let mut cx = cf::Context::new(doc).traced();
            let _ = cx.eval(&e, this);
            cx.take_trace()
        }
        Err(err) => {
            let mut t = Trace::default();
            t.nodes.push(cf::TraceNode {
                expr: text.trim().to_string(),
                result: Err(err),
                total: std::time::Duration::ZERO,
                own: std::time::Duration::ZERO,
                children: Vec::new(),
                branch: cf::Branch::Taken,
            });
            t
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::config_component::Datum;
    use crate::config_formula::Branch;
    use crate::config_model::AssemblyKind;

    fn model() -> (Document, ObjectId) {
        let mut doc = Document::new();
        doc.insert(cm::new_model());
        let (lib, cs) =
            cm::add_assembly(&doc, AssemblyKind::Library, "L", &["Base".into()]).unwrap();
        apply_raw(&mut doc, cs);
        (doc, lib)
    }

    #[test]
    fn expand_error_path_opens_exactly_the_failing_branch() {
        // ECM-021 AC.
        let (mut doc, lib) = model();
        let (m, c) = cc::add_class(&doc, lib, "M", cc::MECHATRONIC, &[]).unwrap();
        apply_raw(&mut doc, vec![c]);
        apply_raw(&mut doc, cc::set_levels(m, &[], true));
        for (n, f) in [
            ("Good", "=2 * 3"),
            ("Zero", "=1 - 1"),
            ("Bad", "=10 / $Zero"),
            ("Sum", "=($Good + 1) + $Bad"),
            ("Pick", "=$Zero = 0 ? $Good : $Bad"),
        ] {
            let (_, c) = cc::add_parameter(&doc, m, n, "Integer", "", f).unwrap();
            apply_raw(&mut doc, vec![c]);
        }
        let (p, cs) = cm::add_assembly(&doc, AssemblyKind::Project, "P", &["L".into()]).unwrap();
        apply_raw(&mut doc, cs);
        let root = cm::mechatronic_root_of(&doc, p).unwrap();
        let (i, cs) = cc::instantiate(&doc, root, "L.M", "A", None).unwrap();
        apply_raw(&mut doc, cs);
        let t = inspect(&doc, i, "Sum", true);
        assert_eq!(t.nodes[0].expr, "$Sum");
        assert!(t.nodes[0].result.is_err());
        let path = t.error_path();
        let exprs: Vec<&str> = path.iter().map(|k| t.nodes[*k].expr.as_str()).collect();
        assert_eq!(
            exprs,
            ["$Sum", "($Good + 1) + $Bad", "$Bad", "10 / $Zero"],
            "the root, the sum, the failing parameter and its division"
        );
        // Exactly that branch: the succeeding side is not on it, but expand-all opens it.
        let good = t.nodes.iter().position(|n| n.expr == "$Good + 1").unwrap();
        assert!(!path.contains(&good));
        assert_eq!(t.nodes[good].result, Ok(Datum::Int(7)));
        assert!(t.expand_all(10).contains(&good));
        // The maximum depth limits expand-all.
        assert_eq!(t.expand_all(1), [0]);
        // ECA-028 AC: with depth 3, level-4 nodes (3 below the root) cannot be expanded; 0 is
        // unlimited.
        let mut depth = vec![0; t.nodes.len()];
        for (k, n) in t.nodes.iter().enumerate() {
            for c in &n.children {
                depth[*c] = depth[k] + 1;
            }
        }
        assert!(t.expand_all(3).iter().all(|k| depth[*k] < 3));
        assert!(!crate::config_formula::Trace::expandable(3, 3));
        assert!(crate::config_formula::Trace::expandable(2, 3));
        let deep = t.expand_all(0);
        assert!(deep.iter().any(|k| depth[*k] >= 3), "{depth:?}");
        assert!(crate::config_formula::Trace::expandable(99, 0));
        // Times add up: a node's calculation time is at most its execution time.
        assert!(t.nodes.iter().all(|n| n.own <= n.total));
        // A formula that succeeds has no error path.
        assert!(inspect(&doc, i, "Good", true).error_path().is_empty());
        // ECA-028: what a condition leaves out is evaluated too, marked and without a
        // bearing on the result; or it stands there unevaluated.
        for others in [true, false] {
            let t = inspect(&doc, i, "Pick", others);
            assert_eq!(t.nodes[0].result, Ok(Datum::Int(6)));
            assert!(t.error_path().is_empty(), "$Bad is not part of the result");
            let n = t.nodes.iter().find(|n| n.expr == "$Bad").unwrap();
            assert_eq!(n.branch == Branch::Other, others);
            assert_eq!(n.branch == Branch::Skipped, !others);
            assert_eq!(n.result.is_err(), others);
        }
        // Profiling keeps what takes longer than allowed, with its name.
        use crate::config_formula as cf;
        cf::set_profiling(Some(std::time::Duration::ZERO));
        cf::take_profile();
        cc::value(&doc, i, "Good").unwrap();
        cf::set_profiling(None);
        cc::value(&doc, i, "Zero").unwrap();
        let slow = cf::take_profile();
        assert!(
            !slow.is_empty() && slow.iter().all(|(n, _)| n.contains("Good")),
            "{slow:?}"
        );
        let bad = inspect_formula(&doc, i, "=1 +");
        assert_eq!(bad.error_path(), [0]);
    }

    #[test]
    fn relations_of_classes_parameters_and_definitions() {
        // ECM-021: the analysis relations.
        let (mut doc, lib) = model();
        let mk = |doc: &mut Document, n: &str, sup: &str, ifs: &[String]| {
            let (id, c) = cc::add_class(doc, lib, n, sup, ifs).unwrap();
            apply_raw(doc, vec![c]);
            id
        };
        let i1 = mk(&mut doc, "Movable", cc::MECHATRONIC, &[]);
        apply_raw(&mut doc, vec![cc::set_interface(i1, true)]);
        let i2 = mk(&mut doc, "Rotating", cc::MECHATRONIC, &["L.Movable".into()]);
        apply_raw(&mut doc, vec![cc::set_interface(i2, true)]);
        let motor = mk(&mut doc, "Motor", cc::MECHATRONIC, &["L.Rotating".into()]);
        let ac = mk(&mut doc, "AcMotor", "L.Motor", &[]);
        let line = mk(&mut doc, "Line", cc::MECHATRONIC, &[]);
        apply_raw(&mut doc, cc::set_levels(line, &["Motor".into()], true));
        let (inst, c) = cc::add_installed(&doc, line, "M1", "L.AcMotor").unwrap();
        apply_raw(&mut doc, vec![c]);
        let (ph, c) = cc::add_placeholder(&doc, line, "Spare", "L.Motor", "0..1").unwrap();
        apply_raw(&mut doc, vec![c]);
        let (def, c) = pd::add_definition(&doc, lib, "Power", "Real", "").unwrap();
        apply_raw(&mut doc, vec![c]);
        let (power, c) = pd::attach(&doc, motor, "L.Power", "1.5").unwrap();
        apply_raw(&mut doc, vec![c]);
        let (torque, c) = cc::add_parameter(&doc, ac, "Torque", "Real", "", "=$Power * 2").unwrap();
        apply_raw(&mut doc, vec![c]);
        let has = |id, r, x| relations(&doc, id).contains(&(r, x));
        assert!(has(motor, Relation::SubClass, ac));
        assert!(has(ac, Relation::SuperClass, motor));
        assert!(has(ac, Relation::ComponentOf, line));
        assert!(has(motor, Relation::Implements, i2));
        assert!(has(i2, Relation::ImplementedBy, motor));
        assert!(has(i2, Relation::Extends, i1));
        assert!(has(i1, Relation::ExtendedBy, i2));
        assert!(has(motor, Relation::TypeFor, ph));
        assert!(has(inst, Relation::Of, ac));
        assert!(has(power, Relation::ParameterOf, motor));
        assert!(has(power, Relation::UsedFor, def));
        assert!(has(def, Relation::UsedFor, power));
        assert!(has(power, Relation::Caller, torque));
        // A parameter of the same name elsewhere is another one: read from `this` and `mc`
        // the classes say which is meant, from another expression the name decides.
        let (own, c) = cc::add_parameter(&doc, line, "Power", "Real", "", "1").unwrap();
        apply_raw(&mut doc, vec![c]);
        let (load, c) = cc::add_parameter(&doc, ac, "Load", "Real", "", "=mc.$Power").unwrap();
        apply_raw(&mut doc, vec![c]);
        let (any, c) =
            cc::add_parameter(&doc, ac, "Any", "Real", "", "=mos().first().$Power").unwrap();
        apply_raw(&mut doc, vec![c]);
        let has = |id, r, x| relations(&doc, id).contains(&(r, x));
        assert!(!has(own, Relation::Caller, torque));
        assert!(has(own, Relation::Caller, load));
        assert!(!has(power, Relation::Caller, load));
        assert!(has(own, Relation::Caller, any) && has(power, Relation::Caller, any));
        // A copy knows its original.
        let (copy, cs) = crate::config_project::copy_class(&doc, motor).unwrap();
        apply_raw(&mut doc, cs);
        let has = |id, r, x| relations(&doc, id).contains(&(r, x));
        assert!(has(copy, Relation::Original, motor));
        assert!(has(motor, Relation::Copy, copy));
    }
}
