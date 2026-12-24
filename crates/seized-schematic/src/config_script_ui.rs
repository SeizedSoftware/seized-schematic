//! Configurator script and native methods (T11.50, ADR-0181; spec ECS-001 to ECS-005,
//! ECS-029, ECT-001, ECT-007): a method run on the script worker of ADR-0093 with `this`,
//! `self`, `obj` and `objects`, engineering objects read and written in a unit of work of its
//! own that `saveChanges()` commits, the message collector whose errors fail the run, loggers,
//! and saving the active editor. Native methods run the action they name.

use std::sync::mpsc;

use rhai::{CallFnOptions, Dynamic, Engine, INT, Scope};
use seized_core::action::{ActionContext, Channel};
use seized_core::command::{Change, apply_raw};
use seized_core::config_component::{self as cc, Datum, MapKind};
use seized_core::config_log::Severity;
use seized_core::config_method as cmeth;
use seized_core::config_model as cm;
use seized_core::object::{Document, ObjectId};

use crate::host_api::{Reply, Request};
use crate::scripting::{Fallible, Host};
use crate::state::AppState;

/// The component this module logs as (ECA-032).
const LOG_COMPONENT: &str = "ScriptRunner";

/// The setting holding the global resource path (ECS-028).
pub const RESOURCE_PATH_SETTING: &str = "user.configurator.global_resource_path";

/// What a method's script asks the main thread for (ADR-0181).
#[derive(Debug, Clone, PartialEq)]
pub enum MethodRequest {
    /// An object's name, for printing it as `<<name>>`.
    Name(ObjectId),
    /// Whether an object is a class (true) or an instance (false); an error for others.
    IsClass(ObjectId),
    Get(ObjectId, String),
    Set(ObjectId, String, Datum),
    Save,
    Delete(ObjectId),
    /// A collector entry: error or info, its category, text and object.
    Log {
        error: bool,
        category: String,
        text: String,
        object: Option<ObjectId>,
    },
    Print(String),
    SaveEditor,
    /// ECS-009: a formula evaluated on a component, as the run's unit of work holds it.
    Eval(ObjectId, String),
    /// ECS-010: a parameter set from a literal or (with `=`) a formula.
    SetText(ObjectId, String, String),
    /// ECS-007: a script method of an object's class run with arguments.
    Perform(ObjectId, String, Vec<Datum>),
    /// ECS-017: the placeholders of a component's class (of a type, by absolute name or as
    /// a class object, if given), as objects.
    Placeholders(ObjectId, Option<Datum>),
    /// ECS-013: the components on a named placeholder.
    PlaceholderObjects(ObjectId, String),
    /// ECS-016: whether a placeholder is an extension point, or a component is placed on a
    /// placeholder (`false`) or an extension point (`true`).
    IsExtension(ObjectId),
    Placed(ObjectId, bool),
    /// ECS-015, ECS-018: extension points emptied, or filled (one level only or all).
    RemoveExtensions(ObjectId),
    UpdateExtensions(ObjectId, bool),
    /// ECS-011: the formula reproducing a value.
    Frozen(Datum),
    /// An object by absolute name (`getObjectByAbsolutePath`, `findType`).
    ByPath(String),
    /// ECS-026 to ECS-028: a query of the project environment, with its arguments.
    Environment(String, Vec<Datum>),
    /// ECS-019, ECS-020: an instance created under a target. The class is an absolute name
    /// or a class object (none: from the placeholder's type), the placeholder a name or a
    /// placeholder object (none: searched).
    Instantiate {
        target: ObjectId,
        class: Option<Datum>,
        name: Option<String>,
        extensions: bool,
        placeholder: Option<Datum>,
        unique: bool,
    },
    /// ECS-022: `CopyHelper::copy` (source, target, new name; absolute names).
    Copy(String, String, String),
    /// ECS-023: `MoveHelper::move` (source, target placeholder; absolute names).
    Move(String, String),
    /// ECS-024: a placeholder (name or object) of a component, srcIndex, count, dstIndex.
    Reorder(ObjectId, Datum, i64, i64, i64),
    /// ECS-025: a placeholder (name or object) of a component sorted by a key block.
    Sort(ObjectId, Datum, String),
}

/// A method run's unit of work (ECS-004): the model as the run sees it, the changes not saved
/// yet, and whether an error was logged.
pub struct ScriptRun {
    work: Document,
    changes: Vec<Change>,
    failed: bool,
    label: String,
}

/// An engineering object in a script (ADR-0181).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Eo(pub ObjectId);

/// A run's unit of work in a script.
#[derive(Debug, Clone, Copy)]
pub struct Uow;

/// The message collector in a script (ECS-005).
#[derive(Debug, Clone, Copy)]
pub struct Collector;

/// A named logger in a script (ECS-005).
#[derive(Debug, Clone)]
pub struct Logger(String);

/// A parameter of a component in a script (ECS-008, ECS-010).
#[derive(Debug, Clone)]
pub struct Param(ObjectId, String);

/// An instantiation context (ECS-021), bound to the target it was created for.
///
/// Placement checks run on scratch copies of the unit of work (ADR-0189), so no speculative
/// instance is ever left behind: the context holds its target only, and its use is checked
/// against it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Context(ObjectId);

/// The context argument of an update or instantiation: none, or one bound to `target`.
fn checked_context(context: &Dynamic, target: ObjectId) -> Fallible<()> {
    if context.is_unit() {
        return Ok(());
    }
    match context.clone().try_cast::<Context>() {
        Some(Context(t)) if t == target => Ok(()),
        Some(_) => Err("The instantiation context belongs to another target".into()),
        None => Err(format!("A {} is no instantiation context", context.type_name()).into()),
    }
}

/// An optional text argument: unit is none.
fn optional_text(d: &Dynamic, what: &str) -> Fallible<Option<String>> {
    if d.is_unit() {
        Ok(None)
    } else if d.is_string() {
        Ok(Some(d.to_string()))
    } else {
        Err(format!("The {what} is a text or (), not a {}", d.type_name()).into())
    }
}

/// Formula data as script data.
fn to_dynamic(d: Datum) -> Dynamic {
    match d {
        Datum::Null => Dynamic::UNIT,
        Datum::Bool(b) => Dynamic::from(b),
        Datum::Int(i) => Dynamic::from(INT::from(i)),
        // Scripts count in 64 bits; what is wider keeps its digits as text.
        Datum::Whole(i) => {
            INT::try_from(i).map_or_else(|_| Dynamic::from(i.to_string()), Dynamic::from)
        }
        Datum::Real(r) => Dynamic::from(r),
        Datum::Str(s) => Dynamic::from(s),
        Datum::Component(c) => Dynamic::from(Eo(c)),
        Datum::List(v) | Datum::Set(v) | Datum::Bag(v) => {
            Dynamic::from(v.into_iter().map(to_dynamic).collect::<rhai::Array>())
        }
        Datum::Pair(a, b) => Dynamic::from(vec![to_dynamic(*a), to_dynamic(*b)]),
        Datum::Map(_, entries) => Dynamic::from(
            entries
                .into_iter()
                .map(|(k, v)| (key_text(&k).into(), to_dynamic(v)))
                .collect::<rhai::Map>(),
        ),
    }
}

fn key_text(k: &Datum) -> String {
    match k {
        Datum::Str(s) => s.clone(),
        other => format!("{other:?}"),
    }
}

/// Script data as formula data.
fn to_datum(d: Dynamic) -> Result<Datum, String> {
    if d.is_unit() {
        return Ok(Datum::Null);
    }
    if let Some(b) = d.clone().try_cast::<bool>() {
        return Ok(Datum::Bool(b));
    }
    if let Some(i) = d.clone().try_cast::<INT>() {
        return Ok(Datum::whole(i.into()));
    }
    if let Some(r) = d.clone().try_cast::<f64>() {
        return Ok(Datum::Real(r));
    }
    if let Some(e) = d.clone().try_cast::<Eo>() {
        return Ok(Datum::Component(e.0));
    }
    if d.is_string() || d.is_char() {
        return Ok(Datum::Str(d.to_string()));
    }
    if let Some(a) = d.clone().try_cast::<rhai::Array>() {
        return a
            .into_iter()
            .map(to_datum)
            .collect::<Result<_, _>>()
            .map(Datum::List);
    }
    if let Some(m) = d.clone().try_cast::<rhai::Map>() {
        return m
            .into_iter()
            .map(|(k, v)| Ok((Datum::Str(k.to_string()), to_datum(v)?)))
            .collect::<Result<_, String>>()
            .map(|e| Datum::Map(MapKind::OrderedMap, e));
    }
    Err(format!("A {} is no configurator value", d.type_name()))
}

/// The method API on the script worker (ADR-0181): the engineering object, unit of work,
/// collector and logger types, `saveActiveEditor()`, and `print` into the message log.
fn install(engine: &mut Engine, host: Host) {
    let ask = move |r: MethodRequest| -> Fallible<Datum> {
        match host.ask(Request::Method(r))? {
            Reply::Method(r) => r.map_err(Into::into),
            _ => Err("unexpected answer".into()),
        }
    };
    let text = |a: &dyn Fn(MethodRequest) -> Fallible<Datum>, id: ObjectId| -> String {
        match a(MethodRequest::Name(id)) {
            Ok(Datum::Str(n)) => format!("<<{n}>>"),
            _ => "<<?>>".into(),
        }
    };
    engine.register_type_with_name::<Eo>("Eo");
    engine.register_type_with_name::<Uow>("UnitOfWork");
    engine.register_type_with_name::<Collector>("Collector");
    engine.register_type_with_name::<Logger>("Logger");
    let a = ask.clone();
    engine.register_fn("to_string", move |e: &mut Eo| text(&a, e.0));
    let a = ask.clone();
    engine.register_fn("to_debug", move |e: &mut Eo| text(&a, e.0));
    let a = ask.clone();
    engine.register_get("name", move |e: &mut Eo| -> Fallible<String> {
        match a(MethodRequest::Name(e.0))? {
            Datum::Str(n) => Ok(n),
            _ => Err("no name".into()),
        }
    });
    engine.register_fn("==", |a: Eo, b: Eo| a == b);
    let a = ask.clone();
    engine.register_fn("get", move |e: &mut Eo, p: &str| -> Fallible<Dynamic> {
        a(MethodRequest::Get(e.0, p.to_string())).map(to_dynamic)
    });
    let a = ask.clone();
    engine.register_fn(
        "set",
        move |e: &mut Eo, p: &str, v: Dynamic| -> Fallible<()> {
            let d = to_datum(v)?;
            a(MethodRequest::Set(e.0, p.to_string(), d)).map(drop)
        },
    );
    for (name, class) in [("isClassEO", true), ("isInstanceEO", false)] {
        let a = ask.clone();
        engine.register_fn(name, move |e: &mut Eo| -> Fallible<bool> {
            match a(MethodRequest::IsClass(e.0))? {
                Datum::Bool(b) => Ok(b == class),
                _ => Ok(false),
            }
        });
    }
    engine.register_fn("getUnitOfWork", |_: &mut Eo| Uow);
    let a = ask.clone();
    engine.register_fn("saveChanges", move |_: &mut Uow| -> Fallible<()> {
        a(MethodRequest::Save).map(drop)
    });
    let a = ask.clone();
    engine.register_fn("delete", move |_: &mut Uow, e: Eo| -> Fallible<()> {
        a(MethodRequest::Delete(e.0)).map(drop)
    });
    // ECS-005: the collector's two operations, the error's with a separate exception text.
    let log = {
        let a = ask.clone();
        move |error: bool, source: Dynamic, category: &str, message: Dynamic| -> Fallible<()> {
            let object = source.clone().try_cast::<Eo>().map(|e| e.0);
            let text = if message.is_string() {
                message.to_string()
            } else if let Some(e) = message.clone().try_cast::<Eo>() {
                text(&a, e.0)
            } else {
                message.to_string()
            };
            a(MethodRequest::Log {
                error,
                category: category.to_string(),
                text,
                object,
            })
            .map(drop)
        }
    };
    let l = log.clone();
    engine.register_fn(
        "addInfo",
        move |_: &mut Collector,
              _scope: Dynamic,
              source: Dynamic,
              _related: Dynamic,
              category: &str,
              message: Dynamic| { l(false, source, category, message) },
    );
    let l = log.clone();
    engine.register_fn(
        "addError",
        move |_: &mut Collector,
              _scope: Dynamic,
              source: Dynamic,
              _related: Dynamic,
              category: &str,
              message: Dynamic| { l(true, source, category, message) },
    );
    let l = log;
    engine.register_fn(
        "addError",
        move |_: &mut Collector,
              _scope: Dynamic,
              source: Dynamic,
              _related: Dynamic,
              category: &str,
              message: &str,
              exception: Dynamic| {
            l(
                true,
                source,
                category,
                Dynamic::from(format!("{message}: {exception}")),
            )
        },
    );
    engine.register_fn("getLogger", |name: &str| Logger(name.to_string()));
    let a = ask.clone();
    engine.register_fn(
        "info",
        move |l: &mut Logger, text: Dynamic| -> Fallible<()> {
            a(MethodRequest::Print(format!("{text} <{}>", l.0))).map(drop)
        },
    );
    let a = ask.clone();
    engine.register_fn("saveActiveEditor", move || -> Fallible<()> {
        a(MethodRequest::SaveEditor).map(drop)
    });
    install_reading(engine, ask.clone());
    let a = ask;
    engine.on_print(move |s| {
        let _ = a(MethodRequest::Print(s.to_string()));
    });
}

/// The method catalogue's reading part and its environment (T11.51; ECS-006 to ECS-013,
/// ECS-026 to ECS-028): parameters, `evaluate`, `perform`, navigation getters, placeholder
/// content, extension updates, literal formulas and the project environment.
fn install_reading(
    engine: &mut Engine,
    ask: impl Fn(MethodRequest) -> Fallible<Datum> + Clone + Send + Sync + 'static,
) {
    engine.register_type_with_name::<Param>("Parameter");
    engine.register_fn("getParameter", |e: &mut Eo, name: &str| {
        Param(e.0, name.to_string())
    });
    engine.register_get("name", |p: &mut Param| p.1.clone());
    let a = ask.clone();
    engine.register_fn(
        "getCalculatedValue",
        move |p: &mut Param| -> Fallible<Dynamic> {
            a(MethodRequest::Eval(p.0, format!("${}", p.1))).map(to_dynamic)
        },
    );
    let a = ask.clone();
    engine.register_fn(
        "setValue",
        move |p: &mut Param, text: Dynamic| -> Fallible<()> {
            a(MethodRequest::SetText(p.0, p.1.clone(), text.to_string())).map(drop)
        },
    );
    let a = ask.clone();
    engine.register_fn(
        "setPrettyValue",
        move |p: &mut Param, f: &str| -> Fallible<()> {
            let f = if f.trim_start().starts_with('=') {
                f.to_string()
            } else {
                format!("={f}")
            };
            a(MethodRequest::SetText(p.0, p.1.clone(), f)).map(drop)
        },
    );
    let a = ask.clone();
    engine.register_fn(
        "evaluate",
        move |e: &mut Eo, f: &str| -> Fallible<Dynamic> {
            a(MethodRequest::Eval(e.0, f.to_string())).map(to_dynamic)
        },
    );
    // ECS-007: up to ten positional arguments, or one array of them.
    let perform = {
        let a = ask.clone();
        move |e: Eo, name: &str, args: Vec<Dynamic>| -> Fallible<Dynamic> {
            let args = match args.as_slice() {
                [one] if one.is_array() => one.clone().cast::<rhai::Array>(),
                _ => args,
            };
            let args = args.into_iter().map(to_datum).collect::<Result<_, _>>()?;
            a(MethodRequest::Perform(e.0, name.to_string(), args)).map(to_dynamic)
        }
    };
    macro_rules! perform {
        ($($arg:ident),*) => {{
            let p = perform.clone();
            engine.register_fn(
                "perform",
                move |e: &mut Eo, name: &str $(, $arg: Dynamic)*| p(*e, name, vec![$($arg),*]),
            );
        }};
    }
    perform!();
    perform!(a1);
    perform!(a1, a2);
    perform!(a1, a2, a3);
    perform!(a1, a2, a3, a4);
    perform!(a1, a2, a3, a4, a5);
    perform!(a1, a2, a3, a4, a5, a6);
    perform!(a1, a2, a3, a4, a5, a6, a7);
    perform!(a1, a2, a3, a4, a5, a6, a7, a8);
    perform!(a1, a2, a3, a4, a5, a6, a7, a8, a9);
    perform!(a1, a2, a3, a4, a5, a6, a7, a8, a9, a10);
    // ECS-012: the formula members as getters.
    for (getter, member) in [
        ("getMos", "mos"),
        ("getRmos", "rmos"),
        ("getMroot", "mroot"),
        ("getDroot", "droot"),
        ("getMc", "mc"),
        ("getProject", "project"),
        ("getParent", "parent"),
    ] {
        let a = ask.clone();
        engine.register_fn(getter, move |e: &mut Eo| -> Fallible<Dynamic> {
            a(MethodRequest::Eval(e.0, member.to_string())).map(to_dynamic)
        });
    }
    for f in ["existsRelRef", "relRef"] {
        let a = ask.clone();
        engine.register_fn(f, move |e: &mut Eo, path: &str| -> Fallible<Dynamic> {
            a(MethodRequest::Eval(
                e.0,
                format!("{f}('{}')", path.replace('\'', "\\'")),
            ))
            .map(to_dynamic)
        });
    }
    let a = ask.clone();
    engine.register_fn("name", move |e: &mut Eo| -> Fallible<String> {
        match a(MethodRequest::Name(e.0))? {
            Datum::Str(n) => Ok(n),
            _ => Err("no name".into()),
        }
    });
    // ECS-013, ECS-016, ECS-017: placeholders and what is on them.
    let placeholders = {
        let a = ask.clone();
        move |e: Eo, ty: Option<Datum>| a(MethodRequest::Placeholders(e.0, ty)).map(to_dynamic)
    };
    let p = placeholders.clone();
    engine.register_fn("getPlaceholders", move |e: &mut Eo| p(*e, None));
    let p = placeholders.clone();
    engine.register_fn("getPlaceholders", move |e: &mut Eo, ty: &str| {
        p(*e, Some(Datum::Str(ty.to_string())))
    });
    let p = placeholders.clone();
    engine.register_fn("getPlaceholders", move |e: &mut Eo, ty: Eo| {
        p(*e, Some(Datum::Component(ty.0)))
    });
    let names = {
        let a = ask.clone();
        move |e: Eo, ty: Option<Datum>| -> Fallible<Dynamic> {
            let Datum::List(v) = a(MethodRequest::Placeholders(e.0, ty))? else {
                return Err("no placeholders".into());
            };
            let mut out = rhai::Array::new();
            for d in v {
                if let Datum::Component(id) = d
                    && let Datum::Str(n) = a(MethodRequest::Name(id))?
                {
                    out.push(Dynamic::from(n));
                }
            }
            Ok(Dynamic::from(out))
        }
    };
    let n = names.clone();
    engine.register_fn("getPlaceholderNames", move |e: &mut Eo| n(*e, None));
    let n = names.clone();
    engine.register_fn("getPlaceholderNames", move |e: &mut Eo, ty: &str| {
        n(*e, Some(Datum::Str(ty.to_string())))
    });
    let n = names;
    engine.register_fn("getPlaceholderNames", move |e: &mut Eo, ty: Eo| {
        n(*e, Some(Datum::Component(ty.0)))
    });
    let a = ask.clone();
    engine.register_fn(
        "getPlaceholderObjects",
        move |e: &mut Eo, name: &str| -> Fallible<Dynamic> {
            a(MethodRequest::PlaceholderObjects(e.0, name.to_string())).map(to_dynamic)
        },
    );
    let a = ask.clone();
    engine.register_fn(
        "getPlaceholderObjects",
        move |e: &mut Eo, ph: Eo| -> Fallible<Dynamic> {
            let Datum::Str(name) = a(MethodRequest::Name(ph.0))? else {
                return Err("no placeholder name".into());
            };
            a(MethodRequest::PlaceholderObjects(e.0, name)).map(to_dynamic)
        },
    );
    let a = ask.clone();
    engine.register_fn("isExtension", move |e: &mut Eo| -> Fallible<Dynamic> {
        a(MethodRequest::IsExtension(e.0)).map(to_dynamic)
    });
    for (f, extension) in [("isPlaceholderPlaced", false), ("isExtensionPlaced", true)] {
        let a = ask.clone();
        engine.register_fn(f, move |e: &mut Eo| -> Fallible<Dynamic> {
            a(MethodRequest::Placed(e.0, extension)).map(to_dynamic)
        });
    }
    // ECS-015, ECS-018: emptying and filling extension points, with a context bound to
    // the object when one is given.
    let a = ask.clone();
    engine.register_fn("removeExtensions", move |e: Eo| -> Fallible<()> {
        a(MethodRequest::RemoveExtensions(e.0)).map(drop)
    });
    for (f, one) in [
        ("updateExtensions", false),
        ("updateExtensionsOneLevelOnly", true),
    ] {
        let a = ask.clone();
        engine.register_fn(f, move |e: Eo| -> Fallible<()> {
            a(MethodRequest::UpdateExtensions(e.0, one)).map(drop)
        });
        let a = ask.clone();
        engine.register_fn(f, move |e: Eo, context: Dynamic| -> Fallible<()> {
            checked_context(&context, e.0)?;
            a(MethodRequest::UpdateExtensions(e.0, one)).map(drop)
        });
    }
    install_changing(engine, ask.clone());
    // ECS-011: the formula reproducing a value, components and classes guarded.
    let a = ask.clone();
    engine.register_fn("literalFormula", move |v: Dynamic| -> Fallible<String> {
        match a(MethodRequest::Frozen(to_datum(v)?))? {
            Datum::Str(f) => Ok(f),
            _ => Err("no formula".into()),
        }
    });
    let a = ask.clone();
    engine.register_fn(
        "getObjectByAbsolutePath",
        move |name: &str, _: Uow| -> Fallible<Dynamic> {
            a(MethodRequest::ByPath(name.to_string())).map(to_dynamic)
        },
    );
    let a = ask.clone();
    engine.register_fn("findType", move |_: Uow, name: &str| -> Fallible<Dynamic> {
        a(MethodRequest::ByPath(name.to_string())).map(to_dynamic)
    });
    // ECS-017: the first and last of a list (`getPlaceholders().last()`), () when empty.
    engine.register_fn("first", |list: &mut rhai::Array| {
        list.first().cloned().unwrap_or(Dynamic::UNIT)
    });
    engine.register_fn("last", |list: &mut rhai::Array| {
        list.last().cloned().unwrap_or(Dynamic::UNIT)
    });
    // ECS-032: natural order (text2 before text10).
    engine.register_fn("sort", |list: rhai::Array| -> rhai::Array {
        let mut v = list;
        v.sort_by(|x, y| seized_core::config_formula::natural_cmp(&x.to_string(), &y.to_string()));
        v
    });
    // ECS-026 to ECS-028: the project environment.
    let env = move |q: &'static str, args: Vec<Dynamic>| -> Fallible<Dynamic> {
        let args = args.into_iter().map(to_datum).collect::<Result<_, _>>()?;
        ask(MethodRequest::Environment(q.to_string(), args)).map(to_dynamic)
    };
    for q in [
        "getAllLibraryNames",
        "getAllProjectNames",
        "getGlobalResourcePath",
    ] {
        let e = env.clone();
        engine.register_fn(q, move || e(q, Vec::new()));
    }
    for q in [
        "getImportedLibraryNames",
        "getAllMechatronicTopLevelComponents",
        "getProperty",
        "getOutputDirectory",
    ] {
        let e = env.clone();
        engine.register_fn(q, move |x: Dynamic| e(q, vec![x]));
    }
    for q in [
        "getOutputDirectory",
        "getOutputDirectoryForProject",
        "getOutputDirectoryForProjectName",
    ] {
        let e = env.clone();
        engine.register_fn(q, move |x: Dynamic, create: bool| {
            e(q, vec![x, Dynamic::from(create)])
        });
    }
}

/// The method catalogue's changing part (T11.52; ECS-019 to ECS-025): the eight
/// `instantiate` overloads, instantiation contexts, `CopyHelper::copy`, `MoveHelper::move`,
/// and reordering and sorting a placeholder's components.
fn install_changing(
    engine: &mut Engine,
    ask: impl Fn(MethodRequest) -> Fallible<Datum> + Clone + Send + Sync + 'static,
) {
    engine.register_type_with_name::<Context>("InstantiationContext");
    engine.register_fn("createInstantiationContext", |target: Eo| Context(target.0));
    // Placement checks leave nothing behind (see `Context`), so there is nothing to clean.
    engine.register_fn("deleteUnusedInstances", |_: &mut Context| ());
    // ECS-020: one request for every overload. `class` is a class object or an absolute
    // name; `placeholder` a placeholder object, its name, or () to search.
    let instantiate = {
        let a = ask.clone();
        move |target: Eo,
              class: Option<Dynamic>,
              name: &Dynamic,
              extensions: bool,
              placeholder: &Dynamic,
              unique: bool|
              -> Fallible<Dynamic> {
            let class = class.map(to_datum).transpose()?;
            let placeholder = match to_datum(placeholder.clone())? {
                Datum::Null => None,
                p @ (Datum::Str(_) | Datum::Component(_)) => Some(p),
                other => {
                    return Err(format!(
                        "A placeholder is a placeholder object or its name, not {other:?}"
                    )
                    .into());
                }
            };
            a(MethodRequest::Instantiate {
                target: target.0,
                class,
                name: optional_text(name, "instance name")?,
                extensions,
                placeholder,
                unique,
            })
            .map(to_dynamic)
        }
    };
    // Overloads 1 and 7 share their shape: a text without a dot is a placeholder name (7),
    // since classes are named absolutely (`L.Axis`) and placeholder names have no dots.
    let i = instantiate.clone();
    engine.register_fn(
        "instantiate",
        move |target: Eo, first: Dynamic, name: Dynamic, extensions: bool| {
            if first.is_string() && !first.to_string().contains('.') {
                i(target, None, &name, extensions, &first, false)
            } else {
                i(
                    target,
                    Some(first),
                    &name,
                    extensions,
                    &Dynamic::UNIT,
                    false,
                )
            }
        },
    );
    // Overloads 2, 3 and 4: a placeholder name, a placeholder object, or a context.
    let i = instantiate.clone();
    engine.register_fn(
        "instantiate",
        move |target: Eo, class: Dynamic, name: Dynamic, extensions: bool, fifth: Dynamic| {
            if fifth.is::<Context>() {
                checked_context(&fifth, target.0)?;
                i(
                    target,
                    Some(class),
                    &name,
                    extensions,
                    &Dynamic::UNIT,
                    false,
                )
            } else {
                i(target, Some(class), &name, extensions, &fifth, false)
            }
        },
    );
    // Overloads 5 and 6 (a placeholder and a context) and 8 (a placeholder and whether a
    // taken name is made unique).
    let i = instantiate;
    engine.register_fn(
        "instantiate",
        move |target: Eo,
              class: Dynamic,
              name: Dynamic,
              extensions: bool,
              placeholder: Dynamic,
              sixth: Dynamic| {
            let unique = match sixth.as_bool() {
                Ok(b) => b,
                Err(_) => {
                    checked_context(&sixth, target.0)?;
                    false
                }
            };
            i(target, Some(class), &name, extensions, &placeholder, unique)
        },
    );
    // ECS-022, ECS-023: the helpers as namespaces (`CopyHelper::copy(uow, …)`).
    let mut copy = rhai::Module::new();
    let a = ask.clone();
    copy.set_native_fn(
        "copy",
        move |_: Uow, source: &str, target: &str, name: &str| -> Fallible<Dynamic> {
            a(MethodRequest::Copy(
                source.into(),
                target.into(),
                name.into(),
            ))
            .map(to_dynamic)
        },
    );
    engine.register_static_module("CopyHelper", copy.into());
    let mut mover = rhai::Module::new();
    let a = ask.clone();
    mover.set_native_fn(
        "move",
        move |_: Uow, source: &str, target: &str| -> Fallible<()> {
            a(MethodRequest::Move(source.into(), target.into())).map(drop)
        },
    );
    engine.register_static_module("MoveHelper", mover.into());
    // ECS-024, ECS-025: a placeholder given by name or as a placeholder object.
    let a = ask.clone();
    engine.register_fn(
        "reorderPlaceholderObjects",
        move |e: Eo, placeholder: Dynamic, src: INT, count: INT, dst: INT| -> Fallible<()> {
            let ph = to_datum(placeholder)?;
            a(MethodRequest::Reorder(e.0, ph, src, count, dst)).map(drop)
        },
    );
    let a = ask;
    engine.register_fn(
        "sortPlaceholderObjects",
        move |e: Eo, placeholder: Dynamic, key: &str| -> Fallible<()> {
            let ph = to_datum(placeholder)?;
            a(MethodRequest::Sort(e.0, ph, key.to_string())).map(drop)
        },
    );
}

/// A class given to a script function: its absolute name, or a class object.
fn class_name(doc: &Document, d: &Datum) -> Result<String, String> {
    match d {
        Datum::Str(s) => Ok(s.clone()),
        Datum::Component(id) => doc
            .get(*id)
            .filter(|o| o.class == cc::CLASS_CLASS)
            .map(|o| cm::absolute_name(doc, o.id))
            .ok_or_else(|| "The type is no class or interface".to_string()),
        other => Err(format!("A type is a class or its name, not {other:?}")),
    }
}

/// A placeholder given to a script function: its name, or a placeholder object.
fn placeholder_name(doc: &Document, d: &Datum) -> Result<String, String> {
    match d {
        Datum::Str(s) => Ok(s.clone()),
        Datum::Component(id) => doc
            .get(*id)
            .filter(|o| o.class == cc::PLACEHOLDER_CLASS)
            .map(|o| cm::name(o).to_string())
            .ok_or_else(|| "The object is no placeholder".to_string()),
        other => Err(format!(
            "A placeholder is a placeholder object or its name, not {other:?}"
        )),
    }
}

/// A Rhai error with the program's line numbers turned back into the body's.
fn body_error(e: &str, p: &cmeth::Program) -> String {
    let mut out = String::new();
    let mut rest = e;
    while let Some(at) = rest.find("line ") {
        out.push_str(&rest[..at + 5]);
        rest = &rest[at + 5..];
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        if let Ok(n) = digits.parse::<usize>() {
            out.push_str(&p.body_line(n).to_string());
            rest = &rest[digits.len()..];
        }
    }
    out.push_str(rest);
    out.replace(&format!("'{}'", cmeth::ENTRY), "the method")
}

/// The parameters of a method's program: the implicit ones, then its arguments.
fn params(method: &seized_core::object::Object) -> Result<Vec<String>, String> {
    Ok(cmeth::IMPLICIT
        .iter()
        .map(|s| (*s).to_string())
        .chain(
            cmeth::arguments_of(method.text(cmeth::ARGUMENTS_KEY))?
                .into_iter()
                .map(|(n, _)| n),
        )
        .collect())
}

/// Checks script method `body` with arguments `params` (ECS-002): it must compile, and its
/// functions may not read top-level variables. The problem with the body's line, if any.
pub fn check_script(body: &str, params: &[String]) -> Result<(), String> {
    let p = cmeth::program(body, params)?;
    let mut e = Engine::new();
    e.set_strict_variables(true);
    e.compile(&p.source)
        .map(drop)
        .map_err(|err| body_error(&err.to_string(), &p))
}

impl AppState {
    /// Answers a method's request (ADR-0181) against the innermost running method's unit of
    /// work.
    pub(crate) fn serve_method(&mut self, r: MethodRequest) -> Result<Datum, String> {
        if let MethodRequest::SaveEditor = r {
            self.save_active_config_editor()?;
            return Ok(Datum::Null);
        }
        if let MethodRequest::Save = r {
            let run = self.script_runs.last_mut().ok_or("No method is running")?;
            let changes = std::mem::take(&mut run.changes);
            let label = run.label.clone();
            if !changes.is_empty() {
                self.config_commit(&label, changes)?;
            }
            return Ok(Datum::Null);
        }
        if let MethodRequest::Print(text) = &r {
            self.log_config(LOG_COMPONENT, Severity::Info, text, None);
            return Ok(Datum::Null);
        }
        if let MethodRequest::Log {
            error,
            category,
            text,
            object,
        } = &r
        {
            let severity = if *error {
                Severity::Error
            } else {
                Severity::Info
            };
            self.log_config(
                LOG_COMPONENT,
                severity,
                &format!("[{category}] {text}"),
                *object,
            );
            if *error && let Some(run) = self.script_runs.last_mut() {
                run.failed = true;
            }
            return Ok(Datum::Null);
        }
        if let Some(answer) = self.serve_model_request(&r) {
            return answer;
        }
        let run = self.script_runs.last_mut().ok_or("No method is running")?;
        let doc = &run.work;
        match r {
            MethodRequest::Name(id) => Ok(Datum::Str(
                doc.get(id)
                    .map(|o| cm::name(o).to_string())
                    .ok_or("The object is gone")?,
            )),
            MethodRequest::IsClass(id) => {
                let o = doc.get(id).ok_or("The object is gone")?;
                Ok(Datum::Bool(o.class == cc::CLASS_CLASS))
            }
            MethodRequest::Get(id, name) => cc::value(doc, id, &name),
            MethodRequest::Set(id, name, d) => {
                let c = cc::set_value(doc, id, &name, &d)?;
                apply_raw(&mut run.work, vec![c.clone()]);
                run.changes.push(c);
                Ok(Datum::Null)
            }
            MethodRequest::Delete(id) => {
                // ECS-014: only placeholder-placed components.
                let cs = seized_core::config_placement::delete(doc, id)?;
                apply_raw(&mut run.work, cs.clone());
                run.changes.extend(cs);
                Ok(Datum::Null)
            }
            _ => unreachable!("answered above"),
        }
    }

    /// Answers the requests that read the run's model as formulas do, change it through the
    /// configurator's own operations, or query the environment (T11.51); none for the
    /// others.
    fn serve_model_request(&mut self, r: &MethodRequest) -> Option<Result<Datum, String>> {
        use seized_core::config_extension as ce;
        use seized_core::config_placement as cp;
        let work = self.script_runs.last()?.work.clone();
        let changed = |s: &mut AppState, cs: Vec<Change>| -> Result<Datum, String> {
            let run = s.script_runs.last_mut().ok_or("No method is running")?;
            apply_raw(&mut run.work, cs.clone());
            run.changes.extend(cs);
            Ok(Datum::Null)
        };
        Some(match r {
            MethodRequest::Eval(id, formula) => {
                let f = if seized_core::config_formula::is_formula(formula) {
                    formula.clone()
                } else {
                    format!("={formula}")
                };
                // ECS-030: a failing formula is the evaluation exception scripts catch.
                seized_core::config_formula::parse(&f)
                    .and_then(|e| self.with_config_context(&work, None, |ctx| ctx.eval(&e, *id)))
                    .map_err(|e| format!("EvaluationException: {e}"))
            }
            MethodRequest::SetText(id, name, text) => {
                seized_core::config_param_def::set_text(&work, *id, name, text)
                    .and_then(|cs| changed(self, cs))
            }
            MethodRequest::Perform(id, name, args) => (|| {
                let o = work.get(*id).ok_or("The object is gone")?;
                let class = if o.class == cc::CLASS_CLASS {
                    o
                } else {
                    cc::class_named(&work, o.text(cc::OF_KEY)).ok_or("The class is gone")?
                };
                let m = cmeth::class_method(&work, class, name)
                    .ok_or_else(|| format!("{} has no method {name}", cm::name(class)))?
                    .id;
                self.run_config_method(m, *id, &[*id], args.clone())
            })(),
            MethodRequest::Placeholders(id, ty) => (|| {
                let o = work.get(*id).ok_or("The object is gone")?;
                let class = if o.class == cc::CLASS_CLASS {
                    o
                } else {
                    cc::class_named(&work, o.text(cc::OF_KEY)).ok_or("The class is gone")?
                };
                let ty = ty.as_ref().map(|t| class_name(&work, t)).transpose()?;
                Ok(Datum::List(
                    cc::placeholders(&work, class)
                        .into_iter()
                        .filter(|p| {
                            ty.as_ref().is_none_or(|t| {
                                cc::class_named(&work, p.text(cc::TYPE_KEY))
                                    .is_some_and(|pt| cc::is_a(&work, pt, t))
                            })
                        })
                        .map(|p| Datum::Component(p.id))
                        .collect(),
                ))
            })(),
            MethodRequest::PlaceholderObjects(id, name) => {
                ce::placeholder_objects(&work, *id, name)
                    .map(|v| Datum::List(v.into_iter().map(Datum::Component).collect()))
            }
            MethodRequest::IsExtension(id) => work
                .get(*id)
                .filter(|o| o.class == cc::PLACEHOLDER_CLASS)
                .map(|o| {
                    Datum::Bool(
                        o.get(cc::EXTENSION_KEY)
                            .and_then(seized_core::value::Value::as_bool)
                            == Some(true),
                    )
                })
                .ok_or_else(|| "isExtension is asked of a placeholder".to_string()),
            MethodRequest::Placed(id, extension) => (|| {
                let o = work.get(*id).ok_or("The object is gone")?;
                let ph = o.text(cc::PLACEHOLDER_KEY);
                if ph.is_empty() {
                    return Ok(Datum::Bool(false));
                }
                if !extension {
                    return Ok(Datum::Bool(true));
                }
                let owner = o.parent.ok_or("The component has no owner")?;
                let class = work
                    .get(owner)
                    .and_then(|w| cc::class_named(&work, w.text(cc::OF_KEY)))
                    .ok_or("The owner's class is gone")?;
                Ok(Datum::Bool(cc::placeholders(&work, class).iter().any(
                    |p| {
                        cm::name(p) == ph
                            && p.get(cc::EXTENSION_KEY)
                                .and_then(seized_core::value::Value::as_bool)
                                == Some(true)
                    },
                )))
            })(),
            MethodRequest::RemoveExtensions(id) => changed(self, ce::remove(&work, *id, None)),
            MethodRequest::UpdateExtensions(id, one) => {
                let levels = if *one {
                    ce::Levels::One
                } else {
                    ce::Levels::All
                };
                ce::update(&work, *id, None, levels, true).and_then(|u| changed(self, u.changes))
            }
            MethodRequest::Frozen(d) => Ok(Datum::Str(format!(
                "={}",
                seized_core::config_formula::frozen_formula(&work, d)
            ))),
            MethodRequest::ByPath(name) => seized_core::config_action::named(&work, name)
                .map(|o| Datum::Component(o.id))
                .ok_or_else(|| format!("There is nothing named {name}")),
            MethodRequest::Environment(q, args) => self.environment(&work, q, args),
            MethodRequest::Instantiate {
                target,
                class,
                name,
                extensions,
                placeholder,
                unique,
            } => (|| {
                let class = class.as_ref().map(|c| class_name(&work, c)).transpose()?;
                let placeholder = placeholder
                    .as_ref()
                    .map(|p| placeholder_name(&work, p))
                    .transpose()?;
                let placed = cp::instantiate(
                    &work,
                    *target,
                    &cp::Instantiation {
                        class: class.as_deref(),
                        name: name.as_deref(),
                        extensions: *extensions,
                        placeholder: placeholder.as_deref(),
                        unique: *unique,
                    },
                )?;
                for m in &placed.messages {
                    self.log_config(LOG_COMPONENT, Severity::Warning, m, Some(placed.id));
                }
                changed(self, placed.changes)?;
                Ok(Datum::Component(placed.id))
            })(),
            MethodRequest::Copy(source, target, name) => cp::copy(&work, source, target, name)
                .map_err(String::from)
                .and_then(|(id, cs)| changed(self, cs).map(|_| Datum::Component(id))),
            MethodRequest::Move(source, target) => cp::move_to(&work, source, target)
                .map_err(String::from)
                .and_then(|cs| changed(self, cs)),
            MethodRequest::Reorder(owner, ph, src, count, dst) => placeholder_name(&work, ph)
                .and_then(|n| {
                    cp::reorder(&work, *owner, &n, *src, *count, *dst).map_err(String::from)
                })
                .and_then(|cs| changed(self, cs)),
            MethodRequest::Sort(owner, ph, key) => placeholder_name(&work, ph)
                .and_then(|n| cp::sort(&work, *owner, &n, key).map_err(String::from))
                .and_then(|cs| changed(self, cs)),
            _ => return None,
        })
    }

    /// The project environment's answers (ECS-026 to ECS-028).
    fn environment(&mut self, doc: &Document, q: &str, args: &[Datum]) -> Result<Datum, String> {
        let names = |k: cm::AssemblyKind| -> Datum {
            Datum::List(
                cm::assemblies(doc, k)
                    .into_iter()
                    .map(|a| Datum::Str(cm::name(a).to_string()))
                    .collect(),
            )
        };
        let text = |d: Option<&Datum>| -> Result<String, String> {
            match d {
                Some(Datum::Str(s)) => Ok(s.clone()),
                Some(Datum::Component(c)) => Ok(cm::assembly_of(doc, *c)
                    .map(|a| cm::name(a).to_string())
                    .unwrap_or_default()),
                _ => Err(format!("{q} needs a project or its name")),
            }
        };
        match q {
            "getAllLibraryNames" => Ok(names(cm::AssemblyKind::Library)),
            "getAllProjectNames" => Ok(names(cm::AssemblyKind::Project)),
            "getImportedLibraryNames" => {
                let p = text(args.first())?;
                let a = cm::assemblies(doc, cm::AssemblyKind::Project)
                    .into_iter()
                    .find(|a| cm::name(a) == p)
                    .ok_or_else(|| format!("There is no project {p}"))?;
                Ok(Datum::List(
                    cm::imports(a).into_iter().map(Datum::Str).collect(),
                ))
            }
            "getAllMechatronicTopLevelComponents" => {
                let libs: Vec<String> = match args.first() {
                    Some(Datum::List(v)) => v
                        .iter()
                        .map(|d| seized_core::config_discipline::text_of(doc, d))
                        .collect(),
                    _ => return Err(format!("{q} takes a list of library names")),
                };
                Ok(Datum::List(
                    doc.of_class(cc::CLASS_CLASS)
                        .filter(|c| {
                            cc::instantiable(c)
                                && c.get(cc::TOP_KEY)
                                    .and_then(seized_core::value::Value::as_bool)
                                    == Some(true)
                                && cm::assembly_of(doc, c.id)
                                    .is_some_and(|a| libs.iter().any(|l| l == cm::name(a)))
                        })
                        .map(|c| Datum::Str(cm::absolute_name(doc, c.id)))
                        .collect(),
                ))
            }
            "getGlobalResourcePath" => Ok(self.runtime_option(RESOURCE_PATH_SETTING)),
            "getProperty" => {
                let name = text(args.first()).unwrap_or_default();
                Ok(self.runtime_option(&name))
            }
            "getOutputDirectory"
            | "getOutputDirectoryForProject"
            | "getOutputDirectoryForProjectName" => {
                let project = text(args.first())?;
                let create = matches!(args.get(1), Some(Datum::Bool(true)));
                let dir = self.config_base_dir().join("output").join(&project);
                if create {
                    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
                }
                Ok(Datum::Str(dir.display().to_string()))
            }
            other => Err(format!("{other} is no environment query")),
        }
    }

    /// A runtime option (ECS-028): the setting of that path, null when unset or unknown.
    fn runtime_option(&self, path: &str) -> Datum {
        match self.settings.get_at(path, 0) {
            Ok(seized_core::value::Value::Text(t)) if t.trim().is_empty() => Datum::Null,
            Ok(v) => Datum::Str(seized_core::settings::value_text(v)),
            Err(_) => Datum::Null,
        }
    }

    /// Saves the active configurator editor (ECS-029): the component editor of the tab in
    /// front, else the model.
    pub fn save_active_config_editor(&mut self) -> Result<(), String> {
        if let Some(crate::dock::Tab::ConfigEditor(id)) = self.focused_tab {
            self.save_config_editor(id)?;
        }
        self.save_model()
    }

    /// Runs method `method` on `this` (ADR-0181), called by `caller` (a command or class: the
    /// script's `self`) with the selection `objects` and `args`; what it returns. A script's
    /// unsaved changes are dropped at its end; an error it logged fails it.
    pub fn run_config_method(
        &mut self,
        method: ObjectId,
        this: ObjectId,
        objects: &[ObjectId],
        args: Vec<Datum>,
    ) -> Result<Datum, String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let m = doc
            .get(method)
            .filter(|o| o.class == cmeth::METHOD_CLASS)
            .ok_or("No such method")?;
        let caller = m.parent.ok_or("The method belongs to nothing")?;
        let label = format!("Method {}", cm::absolute_name(doc, method));
        let declared = cmeth::arguments_of(m.text(cmeth::ARGUMENTS_KEY))?;
        if args.len() != declared.len() {
            return Err(format!(
                "{label} takes {} argument(s), {} given",
                declared.len(),
                args.len()
            ));
        }
        match cmeth::Language::of(m.text(cmeth::LANGUAGE_KEY)) {
            Some(cmeth::Language::Native) => {
                // ECT-005: a plugin's registration implements it; else the action it names.
                let action = match self.native_registration(doc, m) {
                    Some(r) => r?,
                    None => m.text(cmeth::NATIVE_KEY).trim().to_string(),
                };
                if action.is_empty() {
                    return Err(format!(
                        "{label} names no native action and no plug-in registers it"
                    ));
                }
                let mut c = ActionContext::new().with("This", cm::absolute_name(doc, this));
                for (k, a) in args.iter().enumerate() {
                    c.set(
                        &format!("Param{}", k + 1),
                        seized_core::config_action::argument_text(doc, a),
                    );
                }
                self.run_action(Some(Channel::Script), &action, &mut c)
                    .map_err(|e| format!("{label}: {e}"))?;
                Ok(c.get("Result")
                    .map_or(Datum::Null, |r| Datum::Str(r.to_string())))
            }
            Some(cmeth::Language::Script) => {
                let params = params(m)?;
                let program = cmeth::program(m.text(cmeth::BODY_KEY), &params)?;
                let work = doc.clone();
                self.script_runs.push(ScriptRun {
                    work,
                    changes: Vec::new(),
                    failed: false,
                    label: label.clone(),
                });
                let r = self.run_program(&program, this, caller, objects, args);
                let run = self.script_runs.pop().expect("pushed above");
                let value = r.map_err(|e| format!("{label}: {e}"))?;
                if run.failed {
                    return Err(format!("{label} logged an error"));
                }
                Ok(value)
            }
            None => Err(format!("{label} has no language")),
        }
    }

    /// Runs `program` on the script worker, serving its requests until it ends.
    fn run_program(
        &mut self,
        program: &cmeth::Program,
        this: ObjectId,
        caller: ObjectId,
        objects: &[ObjectId],
        args: Vec<Datum>,
    ) -> Result<Datum, String> {
        let source = program.source.clone();
        let mut values: Vec<Dynamic> = vec![
            Dynamic::from(Eo(caller)),
            objects
                .first()
                .map_or(Dynamic::from(Eo(this)), |o| Dynamic::from(Eo(*o))),
            Dynamic::from(
                objects
                    .iter()
                    .map(|o| Dynamic::from(Eo(*o)))
                    .collect::<rhai::Array>(),
            ),
            Dynamic::from("PROJECT".to_string()),
            Dynamic::from("LIBRARY".to_string()),
            Dynamic::from(Collector),
        ];
        let (tx, rx) = mpsc::channel::<(Request, mpsc::Sender<Reply>)>();
        let worker = std::thread::spawn(move || -> Result<Datum, String> {
            values.extend(args.into_iter().map(to_dynamic));
            let host = Host(tx);
            let mut engine = crate::scripting::engine(Some(host.clone()));
            engine.set_strict_variables(true);
            install(&mut engine, host);
            let ast = engine.compile(&source).map_err(|e| e.to_string())?;
            let mut scope = Scope::new();
            let mut this = Dynamic::from(Eo(this));
            let r: Dynamic = engine
                .call_fn_with_options(
                    CallFnOptions::new().bind_this_ptr(&mut this),
                    &mut scope,
                    &ast,
                    cmeth::ENTRY,
                    values,
                )
                .map_err(|e| e.to_string())?;
            to_datum(r)
        });
        for (request, reply) in rx {
            let answer = self.serve_request(seized_store::system_log::modules::SCRIPTS, request);
            let _ = reply.send(answer);
        }
        worker
            .join()
            .map_err(|_| "the method stopped unexpectedly".to_string())?
            .map_err(|e| body_error(&e, program))
    }

    /// Runs the command of absolute name `name` (ADR-0181) with `args`, on the selected
    /// component (else the command itself); none when the model has no such command.
    pub fn run_model_command(&mut self, name: &str, args: &[Datum]) -> Option<Result<(), String>> {
        let doc = self.config_doc()?;
        let command = cmeth::command_named(doc, name)?.id;
        let method = match cmeth::command_method(doc, command) {
            Ok(m) => m.id,
            Err(e) => return Some(Err(e)),
        };
        Some(self.run_command_method(command, method, args))
    }

    /// Runs `method` of `command` with `args`: on the component a leading extra argument
    /// names (as the built-in commands take it), else the selection, else the command.
    fn run_command_method(
        &mut self,
        command: ObjectId,
        method: ObjectId,
        args: &[Datum],
    ) -> Result<(), String> {
        let selected = self.config_workbench.as_ref().and_then(|w| w.selected);
        let extra = args.len() > self.method_takes(method);
        let (this, args) = match args.first() {
            Some(Datum::Component(c)) if extra => (*c, args[1..].to_vec()),
            Some(Datum::Str(n)) if extra => {
                let doc = self.config_doc().ok_or("Choose a model file")?;
                let c = seized_core::config_action::named(doc, n)
                    .map(|o| o.id)
                    .ok_or_else(|| format!("There is nothing named {n}"))?;
                (c, args[1..].to_vec())
            }
            _ => (selected.unwrap_or(command), args.to_vec()),
        };
        self.run_config_method(method, this, &[this], args)
            .map(drop)
    }

    /// How many arguments method `m` declares.
    fn method_takes(&self, m: ObjectId) -> usize {
        self.config_doc()
            .and_then(|d| d.get(m))
            .and_then(|o| cmeth::arguments_of(o.text(cmeth::ARGUMENTS_KEY)).ok())
            .map_or(0, |a| a.len())
    }

    /// Runs `this` component's method `name` (ECU-025: a form's `:name` action), its own
    /// class's or a superclass's, with `args`.
    pub fn run_component_method(
        &mut self,
        this: ObjectId,
        name: &str,
        args: Vec<Datum>,
    ) -> Result<Datum, String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let o = doc.get(this).ok_or("The component is gone")?;
        let class =
            cc::class_named(doc, o.text(cc::OF_KEY)).ok_or("The component's class is gone")?;
        let m = cmeth::class_method(doc, class, name)
            .ok_or_else(|| format!("{} has no method {name}", cm::name(class)))?
            .id;
        self.run_config_method(m, this, &[this], args)
    }

    /// Runs the `afterInstantiation` method of the classes of `created` (ADR-0181), where
    /// they have one; failures go to the message log.
    pub fn after_instantiation(&mut self, created: &[ObjectId]) {
        for id in created {
            let Some(doc) = self.config_doc() else {
                return;
            };
            let method = doc
                .get(*id)
                .and_then(|o| cc::class_named(doc, o.text(cc::OF_KEY)))
                .and_then(|c| cmeth::class_method(doc, c, cmeth::AFTER_INSTANTIATION))
                .map(|m| m.id);
            if let Some(m) = method
                && let Err(e) = self.run_config_method(m, *id, &[*id], Vec::new())
            {
                self.log_config(LOG_COMPONENT, Severity::Error, &e, Some(*id));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::{Checked, test_state};
    use crate::config_workbench_ui::CONNECTION_SETTING;
    use seized_core::config_model::AssemblyKind;
    use seized_core::value::Value;

    struct M {
        s: Checked,
        lib: ObjectId,
        station: ObjectId,
        st: ObjectId,
    }

    /// L.Station (Length, an Integer of 10) and its instance P.Station1.
    fn model(dir: &std::path::Path) -> M {
        let mut s = test_state(dir);
        s.settings
            .set(CONNECTION_SETTING, Value::Text(String::new()))
            .unwrap();
        s.open_configurator().unwrap();
        s.switch_model(&dir.join("m.sscm"), false).unwrap();
        let lib = s
            .new_config_assembly(AssemblyKind::Library, "L", &["Base".into()])
            .unwrap();
        let station = s.new_config_class(lib, "Station", cc::MECHATRONIC).unwrap();
        let doc = s.config_doc().unwrap();
        let (_, c) = cc::add_parameter(doc, station, "Length", "Integer", "", "10").unwrap();
        let mut cs = vec![c];
        cs.extend(cc::set_levels(station, &[], true));
        s.config_commit("station", cs).unwrap();
        let p = s
            .new_config_assembly(AssemblyKind::Project, "P", &["L".into()])
            .unwrap();
        let root = cm::mechatronic_root_of(s.config_doc().unwrap(), p).unwrap();
        let st = s.drop_config_class(root, "L.Station").unwrap();
        s.save_model().unwrap();
        M {
            s,
            lib,
            station,
            st,
        }
    }

    /// A script method `name` on `owner` with `arguments` and `body`.
    fn method(
        s: &mut AppState,
        owner: ObjectId,
        name: &str,
        arguments: &str,
        body: &str,
    ) -> ObjectId {
        let doc = s.config_doc().unwrap();
        let (m, c) = cmeth::add_method(doc, owner, name, cmeth::Language::Script).unwrap();
        s.config_commit("method", vec![c]).unwrap();
        let doc = s.config_doc().unwrap();
        let mut d = cmeth::MethodDraft::of(doc.get(m).unwrap());
        d.arguments = arguments.into();
        d.body = body.into();
        let cs = cmeth::set_method(doc, m, &d).unwrap();
        s.config_commit("method", cs).unwrap();
        m
    }

    /// The texts of the latest action's messages.
    fn messages(s: &AppState) -> Vec<String> {
        let w = s.config_workbench.as_ref().unwrap();
        w.log
            .actions
            .iter()
            .flat_map(|a| a.children.iter().map(|e| e.text.clone()))
            .collect()
    }

    fn length(s: &AppState, st: ObjectId) -> Datum {
        cc::value(s.config_doc().unwrap(), st, "Length").unwrap()
    }

    #[test]
    fn strings_variables_environment_and_return() {
        let tmp = tempfile::tempdir().unwrap();
        let M {
            mut s, station, st, ..
        } = model(tmp.path());
        // ECS-001 AC: the plain string verbatim, the backtick string interpolated.
        let m = method(
            &mut s,
            station,
            "greet",
            "",
            "let w = \"world\";\nprint(\"Hello $w\");\nprint(`Hello ${w}`);",
        );
        s.run_config_method(m, st, &[st], Vec::new()).unwrap();
        let log = messages(&s);
        assert!(log.contains(&"Hello $w".to_string()), "{log:?}");
        assert!(log.contains(&"Hello world".to_string()), "{log:?}");
        // ECS-002 AC: a function reading a top-level variable is flagged; inside main() the
        // same logic runs.
        let top = "let v = 5;\nfn inc() { v + 1 }\nprint(inc());";
        let e = check_script(top, &["self".into()]).unwrap_err();
        assert!(e.contains("line 2"), "{e}");
        assert!(e.contains('v'), "{e}");
        let m = method(&mut s, station, "top", "", top);
        assert!(s.run_config_method(m, st, &[st], Vec::new()).is_err());
        let main = "fn main() { let v = 5; v += 1; print(v); }\nmain();";
        assert!(check_script(main, &["self".into()]).is_ok());
        let m = method(&mut s, station, "main", "", main);
        s.run_config_method(m, st, &[st], Vec::new()).unwrap();
        assert!(messages(&s).contains(&"6".to_string()));
        // ECS-003 AC: this, self and obj print distinct references; arguments and return.
        let m = method(
            &mut s,
            station,
            "who",
            "by: Integer",
            "print(`this ${this}`);\nprint(`self ${self}`);\nprint(`obj ${obj} ${objects.len()}`);\nreturn by * 2;",
        );
        let root = s.config_doc().unwrap().get(st).unwrap().parent.unwrap();
        let other = s.drop_config_class(root, "L.Station").unwrap();
        let r = s.run_config_method(m, st, &[other], vec![Datum::Int(21)]);
        assert_eq!(r, Ok(Datum::Int(42)));
        let log = messages(&s);
        assert!(log.contains(&"this <<Station1>>".to_string()), "{log:?}");
        assert!(log.contains(&"self <<Station>>".to_string()), "{log:?}");
        assert!(log.contains(&"obj <<Station2>> 1".to_string()), "{log:?}");
        assert!(
            s.run_config_method(m, st, &[st], Vec::new()).is_err(),
            "one argument"
        );
    }

    #[test]
    fn the_unit_of_work_and_the_collector() {
        let tmp = tempfile::tempdir().unwrap();
        let M {
            mut s, station, st, ..
        } = model(tmp.path());
        // ECS-004 AC: a change without saving leaves the model; saveChanges() changes it.
        let m = method(
            &mut s,
            station,
            "unsaved",
            "",
            "this.set(\"Length\", 11);\nprint(this.get(\"Length\"));",
        );
        s.run_config_method(m, st, &[st], Vec::new()).unwrap();
        assert!(
            messages(&s).contains(&"11".to_string()),
            "the run sees its change"
        );
        assert_eq!(length(&s, st), Datum::Int(10));
        let m = method(
            &mut s,
            station,
            "saved",
            "",
            "this.set(\"Length\", 12);\nlet uow = self.getUnitOfWork();\nuow.saveChanges();\nprint(`${this.isInstanceEO()} ${self.isClassEO()}`);",
        );
        s.run_config_method(m, st, &[st], Vec::new()).unwrap();
        assert_eq!(length(&s, st), Datum::Int(12));
        assert!(messages(&s).contains(&"true true".to_string()));
        // ECS-005 AC: one info and one error with their category; the run fails and drops
        // its unsaved change; the logger names itself.
        let m = method(
            &mut s,
            station,
            "logs",
            "",
            "collector.addInfo(PROJECT, self, (), \"Scripting\", \"started\");\nthis.set(\"Length\", 99);\ncollector.addError(PROJECT, self, (), \"Error\", \"went wrong\");\ngetLogger(\"My logger\").info(\"logged\");",
        );
        let r = s.run_config_method(m, st, &[st], Vec::new());
        let e = r.unwrap_err();
        assert!(e.contains("logged an error"), "{e}");
        let log = messages(&s);
        assert!(log.contains(&"[Scripting] started".to_string()), "{log:?}");
        assert!(log.contains(&"[Error] went wrong".to_string()), "{log:?}");
        assert!(log.contains(&"logged <My logger>".to_string()), "{log:?}");
        assert_eq!(length(&s, st), Datum::Int(12), "dropped");
        let w = s.config_workbench.as_ref().unwrap();
        assert!(
            w.log
                .actions
                .iter()
                .flat_map(|a| &a.children)
                .any(|e| e.severity == Severity::Error && e.text == "[Error] went wrong")
        );
    }

    #[test]
    fn a_command_from_the_pop_up_and_a_form_button() {
        // ECT-007 AC: the station's pop-up "increment value" changes and keeps the length.
        let tmp = tempfile::tempdir().unwrap();
        let M {
            mut s,
            lib,
            station,
            st,
        } = model(tmp.path());
        let doc = s.config_doc().unwrap();
        let (cmd, c) = cmeth::add_command(doc, lib, "IncrementValue").unwrap();
        s.config_commit("command", vec![c]).unwrap();
        method(
            &mut s,
            cmd,
            cmeth::EXECUTE,
            "",
            "let v = obj.get(\"Length\");\nobj.set(\"Length\", v + 1);\nself.getUnitOfWork().saveChanges();",
        );
        let doc = s.config_doc().unwrap();
        let (action, c) = seized_core::config_action::add_action(
            doc,
            lib,
            "IncrementValueAction",
            "increment value",
            "L.Station",
            "1",
        )
        .unwrap();
        s.config_commit("action", vec![c]).unwrap();
        for call in [
            "config.start_cache",
            "L.IncrementValue",
            "config.stop_cache",
            "config.save",
        ] {
            let doc = s.config_doc().unwrap();
            let c = seized_core::config_action::add_call(doc, action, call, &[]).unwrap();
            s.config_commit("call", vec![c]).unwrap();
        }
        let shown: Vec<String> =
            seized_core::config_action::actions_for(s.config_doc().unwrap(), &[st])
                .iter()
                .map(|a| a.text(seized_core::config_action::LABEL_KEY).to_string())
                .collect();
        assert_eq!(shown, ["increment value"]);
        s.config_workbench.as_mut().unwrap().selected = Some(st);
        let failures = s.run_config_action(action, &[st]).unwrap();
        assert!(failures.is_empty(), "{failures:?}");
        assert_eq!(length(&s, st), Datum::Int(11));
        assert!(!s.config_model_dirty(), "saved");
        s.switch_model(&tmp.path().join("m.sscm"), false).unwrap();
        assert_eq!(length(&s, st), Datum::Int(11), "kept in the file");

        // ECT-001 AC: a native method beside the script, on one command.
        let doc = s.config_doc().unwrap();
        let (nat, c) = cmeth::add_method(doc, cmd, "native", cmeth::Language::Native).unwrap();
        s.config_commit("native", vec![c]).unwrap();
        let doc = s.config_doc().unwrap();
        let mut d = cmeth::MethodDraft::of(doc.get(nat).unwrap());
        d.native = "config.start_cache".into();
        let cs = cmeth::set_method(doc, nat, &d).unwrap();
        s.config_commit("native", cs).unwrap();
        s.run_config_method(nat, st, &[st], Vec::new()).unwrap();
        assert!(
            s.config_cache().is_some(),
            "the native method ran its action"
        );
        s.config_workbench.as_mut().unwrap().selected = Some(st);
        s.run_config_command("L.IncrementValue", &[]).unwrap();
        assert_eq!(
            length(&s, st),
            Datum::Int(12),
            "execute still runs the script"
        );

        // ECS-029 AC: a form button saving the editor prints "Editor saved".
        let doc = s.config_doc().unwrap();
        let (save, c) = cmeth::add_command(doc, lib, "SaveEditor").unwrap();
        s.config_commit("command", vec![c]).unwrap();
        method(
            &mut s,
            save,
            cmeth::EXECUTE,
            "",
            "saveActiveEditor();\nprint(\"Editor saved\");",
        );
        method(&mut s, station, "renamed", "", "print(\"from the class\");");
        s.config_commit(
            "form",
            vec![seized_core::config_form::set_form_ui(
                station,
                r#"<uis><form id="main" title="Main">
  <action name="L.SaveEditor" type="button" arguments="this">Save the editor</action>
  <action name=":renamed" type="button">Class method</action>
</form></uis>"#,
            )],
        )
        .unwrap();
        assert!(s.config_model_dirty());
        s.run_form_action_with(st, "L.SaveEditor", "this", &Default::default(), None)
            .unwrap();
        assert!(messages(&s).contains(&"Editor saved".to_string()));
        assert!(!s.config_model_dirty(), "the editor's model saved");
        s.run_form_action_with(st, ":renamed", "", &Default::default(), None)
            .unwrap();
        assert!(messages(&s).contains(&"from the class".to_string()));
        let _ = station;
    }

    /// The model of [`model`] with Items (List{1, 2, 3}), Label (String) and the placeholder
    /// Pages (L.Station) on L.Station, a second library M with a top-level class, and two
    /// pages placed on Station1.
    fn reading_model(dir: &std::path::Path) -> (M, Vec<ObjectId>) {
        let mut m = model(dir);
        let s = &mut m.s;
        let doc = s.config_doc().unwrap();
        let mut work = doc.clone();
        let mut cs = Vec::new();
        for (n, ty, f) in [("Items", "List", ""), ("Label", "String", "")] {
            let (_, c) = cc::add_parameter(&work, m.station, n, ty, "", f).unwrap();
            apply_raw(&mut work, vec![c.clone()]);
            cs.push(c);
        }
        let (_, c) = cc::add_placeholder(&work, m.station, "Pages", "L.Station", "0..9").unwrap();
        cs.push(c);
        cs.extend(cc::set_levels(m.station, &["Station".into()], true));
        s.config_commit("reading", cs).unwrap();
        let other = s
            .new_config_assembly(AssemblyKind::Library, "M", &["Base".into()])
            .unwrap();
        s.set_config_value(m.st, "Items", "=List{1, 2, 3}").unwrap();
        let cell = s.new_config_class(other, "Cell", cc::MECHATRONIC).unwrap();
        s.config_commit("top", cc::set_levels(cell, &[], true))
            .unwrap();
        let pages = s
            .instantiate_on_placeholder(m.st, "Pages", "L.Station", Some("'Page'"), 2)
            .unwrap();
        s.save_model().unwrap();
        (m, pages)
    }

    #[test]
    fn reading_the_model_from_scripts() {
        let tmp = tempfile::tempdir().unwrap();
        let (
            M {
                mut s, station, st, ..
            },
            pages,
        ) = reading_model(tmp.path());
        let run = |s: &mut AppState, name: &str, args: &str, body: &str, values: Vec<Datum>| {
            let m = method(s, station, name, args, body);
            s.run_config_method(m, st, &[st], values)
        };
        // ECS-006 AC: every name and overload of the catalogue is defined.
        let names = [
            "this.evaluate(\"name\")",
            "this.perform(\"echo\", 1)",
            "getAllLibraryNames()",
            "getAllMechatronicTopLevelComponents([\"L\"])",
            "getAllProjectNames()",
            "getGlobalResourcePath()",
            "getProperty(\"user.configurator.global_resource_path\")",
            "getImportedLibraryNames(\"P\")",
            "getOutputDirectory(\"P\")",
            "getOutputDirectory(\"P\", false)",
            "getOutputDirectoryForProject(this.getProject(), false)",
            "getOutputDirectoryForProjectName(\"P\", false)",
            "this.getPlaceholderNames()",
            "this.getPlaceholderNames(\"L.Station\")",
            "this.getPlaceholders()",
            "this.getPlaceholders(\"L.Station\")",
            "this.getPlaceholderObjects(\"Pages\")",
            "this.getPlaceholderObjects(this.getPlaceholders()[0])",
            "this.getPlaceholders()[0].isExtension()",
            "this.isExtensionPlaced()",
            "this.isPlaceholderPlaced()",
            "removeExtensions(this)",
            "updateExtensions(this)",
            "updateExtensions(this, ())",
            "updateExtensionsOneLevelOnly(this)",
            "updateExtensionsOneLevelOnly(this, ())",
            "this.getUnitOfWork().saveChanges()",
            "saveActiveEditor()",
            // The changing part after the save: the unit of work drops it.
            "instantiate(this, \"L.Station\", (), false)",
            "instantiate(this, \"Pages\", (), false)",
            "instantiate(this, \"L.Station\", (), false, \"Pages\")",
            "instantiate(this, \"L.Station\", (), false, this.getPlaceholders()[0])",
            "instantiate(this, \"L.Station\", (), false, createInstantiationContext(this))",
            "instantiate(this, \"L.Station\", (), false, \"Pages\", createInstantiationContext(this))",
            "instantiate(this, \"L.Station\", (), false, this.getPlaceholders()[0], createInstantiationContext(this))",
            "instantiate(this, \"L.Station\", \"X\", false, this.getPlaceholders()[0], true)",
            "createInstantiationContext(this).deleteUnusedInstances()",
            "CopyHelper::copy(this.getUnitOfWork(), \"P.Station1\", \"P\", \"Copy\")",
            "MoveHelper::move(this.getUnitOfWork(), \"P.Station1.Page\", \"P.Station1.Page1.Pages\")",
            "reorderPlaceholderObjects(this, \"Pages\", 0, 1, 1)",
            "reorderPlaceholderObjects(this, this.getPlaceholders()[0], 0, 1, 1)",
            "sortPlaceholderObjects(this, \"Pages\", \"x | x.name\")",
            "this.getParameter(\"Label\").setValue(\"x\")",
            "this.getParameter(\"Label\").setPrettyValue(\"=this.name\")",
            "sort([\"a10\", \"a2\"])",
            // Last, and not saved: the unit of work drops it.
            "this.getUnitOfWork().delete(this)",
        ];
        let body: String = names
            .iter()
            .map(|c| {
                format!(
                    "try {{ {c}; }} catch(e) {{ if `${{e}}`.contains(\"not found\") {{ print(`UNDEFINED {}`); }} }}\n",
                    c.replace('`', "")
                )
            })
            .collect();
        method(&mut s, station, "echo", "x", "return x;");
        let r = run(&mut s, "conformance", "", &body, Vec::new());
        assert!(r.is_ok(), "{r:?}");
        let undefined: Vec<String> = messages(&s)
            .into_iter()
            .filter(|m| m.starts_with("UNDEFINED"))
            .collect();
        assert!(undefined.is_empty(), "{undefined:?}");
        // ECS-007 AC: A calls B with twelve arguments through an array.
        method(
            &mut s,
            station,
            "sum",
            (1..=12)
                .map(|k| format!("a{k}"))
                .collect::<Vec<_>>()
                .join("\n")
                .as_str(),
            &format!(
                "return {};",
                (1..=12)
                    .map(|k| format!("a{k}"))
                    .collect::<Vec<_>>()
                    .join(" + ")
            ),
        );
        let r = run(
            &mut s,
            "callsum",
            "",
            "let args = [];\nfor k in 1..=12 { args.push(k); }\nreturn this.perform(\"sum\", args);",
            Vec::new(),
        );
        assert_eq!(r, Ok(Datum::Int(78)));
        // ECS-008 AC: a list parameter reads as the formula engine shows it.
        let r = run(
            &mut s,
            "list",
            "",
            "return this.getParameter(\"Items\").getCalculatedValue();",
            Vec::new(),
        );
        let shown = s.evaluate_config_formula(st, "=$Items").unwrap();
        assert_eq!(
            r,
            Ok(Datum::List(vec![
                Datum::Int(1),
                Datum::Int(2),
                Datum::Int(3)
            ]))
        );
        assert_eq!(
            shown,
            Datum::List(vec![Datum::Int(1), Datum::Int(2), Datum::Int(3)])
        );
        // ECS-009 AC: a size formula equals the parameter's; a malformed one raises the
        // evaluation exception.
        let r = run(
            &mut s,
            "size",
            "",
            "let n = this.evaluate(\"$Items.size\");\ntry { this.evaluate(\"$Items.(\"); return -1; } catch(e) { if !`${e}`.contains(\"EvaluationException\") { return -2; } }\nreturn n;",
            Vec::new(),
        );
        assert_eq!(r, Ok(Datum::Int(3)));
        // ECS-010 AC: setPrettyValue("=this.name") and save give the component's name.
        let r = run(
            &mut s,
            "pretty",
            "",
            "let p = this.getParameter(\"Label\");\np.setPrettyValue(\"=this.name\");\nself.getUnitOfWork().saveChanges();\nreturn p.getCalculatedValue();",
            Vec::new(),
        );
        assert_eq!(r, Ok(Datum::Str("Station1".into())));
        // ECS-012 AC: getRmos() holds getMos() and more (a page's own child).
        s.drop_config_class(pages[0], "L.Station").unwrap();
        let r = run(
            &mut s,
            "nav",
            "",
            "let mos = this.getMroot().getMos();\nlet rmos = this.getMroot().getRmos();\nfor m in mos { if !rmos.contains(m) { return false; } }\nreturn rmos.len() > mos.len();",
            Vec::new(),
        );
        assert_eq!(r, Ok(Datum::Bool(true)));
        // ECS-013 AC: two pages in order; a wrong name raises the not-existing exception.
        let r = run(
            &mut s,
            "pages",
            "",
            "let p = this.getPlaceholderObjects(\"Pages\");\ntry { this.getPlaceholderObjects(\"Nope\"); return (); } catch(e) { if !`${e}`.contains(\"does not exist\") { return (); } }\nreturn p;",
            Vec::new(),
        );
        assert_eq!(
            r,
            Ok(Datum::List(
                pages.iter().map(|p| Datum::Component(*p)).collect()
            ))
        );
        // ECS-026 AC: the imported libraries restrict the top-level query.
        let r = run(
            &mut s,
            "tops",
            "",
            "return getAllMechatronicTopLevelComponents(getImportedLibraryNames(this.getProject().name()));",
            Vec::new(),
        );
        assert_eq!(r, Ok(Datum::List(vec![Datum::Str("L.Station".into())])));
        // ECS-027 AC: create=true creates the output folder.
        let r = run(
            &mut s,
            "out",
            "",
            "return getOutputDirectoryForProjectName(\"P\", true);",
            Vec::new(),
        )
        .unwrap();
        let Datum::Str(dir) = r else { panic!("a path") };
        assert!(std::path::Path::new(&dir).is_dir(), "{dir}");
        // ECS-028 AC: an unset resource path is null; set, it is returned.
        let r = run(
            &mut s,
            "res",
            "",
            "return getGlobalResourcePath() == ();",
            Vec::new(),
        );
        assert_eq!(r, Ok(Datum::Bool(true)));
        s.settings
            .set(RESOURCE_PATH_SETTING, Value::Text("res/global".into()))
            .unwrap();
        let r = run(
            &mut s,
            "res2",
            "",
            "return getGlobalResourcePath();",
            Vec::new(),
        );
        assert_eq!(r, Ok(Datum::Str("res/global".into())));
        // ECS-030 AC: a missing parameter inside try logs and the cleanup still runs; the run
        // fails for the error logged.
        let r = run(
            &mut s,
            "missing",
            "",
            "try { this.evaluate(\"$Nope\"); } catch(e) { collector.addError(PROJECT, self, (), \"Error\", `${e}`); }\nprint(\"cleanup\");",
            Vec::new(),
        );
        assert!(r.is_err());
        assert!(messages(&s).contains(&"cleanup".to_string()));
        // ECS-031 AC: a sentinel stops a traversal, one error is logged, the action fails.
        let unknown = s.drop_config_class(st, "L.Station").unwrap();
        s.rename_config_object(unknown, "unknown").unwrap();
        s.drop_config_class(st, "L.Station").unwrap();
        let before = messages(&s).len();
        let r = run(
            &mut s,
            "walk",
            "",
            "fn walk(c) { for k in c.getMos() { if k.name == \"unknown\" { throw \"stop\"; } print(k.name); walk(k); } }\ntry { walk(this); } catch(e) { collector.addError(PROJECT, self, (), \"Error\", `aborted: ${e}`); }",
            Vec::new(),
        );
        assert!(r.unwrap_err().contains("logged an error"));
        let errors: Vec<String> = messages(&s)[before..]
            .iter()
            .filter(|m| m.starts_with("[Error]"))
            .cloned()
            .collect();
        assert_eq!(errors, ["[Error] aborted: stop"]);
    }

    #[test]
    fn a_frozen_list_falls_back_once_its_source_is_gone() {
        // ECS-011 AC.
        let tmp = tempfile::tempdir().unwrap();
        let (
            M {
                mut s, station, st, ..
            },
            pages,
        ) = reading_model(tmp.path());
        let doc = s.config_doc().unwrap();
        let (_, c) = cc::add_parameter(doc, station, "Kept", "List", "", "").unwrap();
        s.config_commit("kept", vec![c]).unwrap();
        let m = method(
            &mut s,
            station,
            "freeze",
            "",
            "let pages = this.getPlaceholderObjects(\"Pages\");\nlet f = literalFormula(pages);\nthis.getParameter(\"Kept\").setPrettyValue(f);\nself.getUnitOfWork().saveChanges();\nreturn f;",
        );
        let f = s.run_config_method(m, st, &[st], Vec::new()).unwrap();
        let Datum::Str(f) = f else {
            panic!("a formula")
        };
        assert!(f.starts_with("=List{if existsRef("), "{f}");
        let kept = |s: &mut AppState| s.evaluate_config_formula(st, "=$Kept").unwrap();
        assert_eq!(
            kept(&mut s),
            Datum::List(pages.iter().map(|p| Datum::Component(*p)).collect())
        );
        s.delete_config_objects(&[pages[0]]).unwrap();
        assert_eq!(
            kept(&mut s),
            Datum::List(vec![Datum::Null, Datum::Component(pages[1])]),
            "the default branch for the one removed"
        );
    }

    /// The model of [`model`] with, in L: the interfaces IPage and IDetail; Detail
    /// (IDetail); PageA (IPage, with the extension point Details of IDetail), PageB and PageC
    /// (IPage); Schematic, Axis, and Move (with the placeholder Axes of Axis). L.Station gets
    /// the placeholders Schematic (Schematic), SchematicPages (an extension point of IPage),
    /// Mover (Axis) and Movers (Move).
    fn changing_model(dir: &std::path::Path) -> M {
        let mut m = model(dir);
        let s = &mut m.s;
        let mut work = s.config_doc().unwrap().clone();
        let mut cs: Vec<Change> = Vec::new();
        let mut push = |work: &mut Document, c: Vec<Change>| {
            apply_raw(work, c.clone());
            cs.extend(c);
        };
        let mut ids = std::collections::BTreeMap::new();
        for (name, ifaces) in [
            ("IPage", &[][..]),
            ("IDetail", &[][..]),
            ("Detail", &["L.IDetail"][..]),
            ("PageA", &["L.IPage"][..]),
            ("PageB", &["L.IPage"][..]),
            ("PageC", &["L.IPage"][..]),
            ("Schematic", &[][..]),
            ("Axis", &[][..]),
            ("Move", &[][..]),
        ] {
            let ifaces: Vec<String> = ifaces.iter().map(|s| (*s).to_string()).collect();
            let (id, c) = cc::add_class(&work, m.lib, name, cc::MECHATRONIC, &ifaces).unwrap();
            push(&mut work, vec![c]);
            if name.starts_with('I') {
                push(&mut work, vec![cc::set_interface(id, true)]);
            }
            ids.insert(name, id);
        }
        let mut placeholder = |work: &mut Document, owner, name, ty, extension| {
            let (ph, c) = cc::add_placeholder(work, owner, name, ty, "0..n").unwrap();
            push(work, vec![c]);
            if extension {
                let c = cc::set_placeholder_options(work, ph, true, "").unwrap();
                push(work, c);
            }
        };
        placeholder(&mut work, ids["PageA"], "Details", "L.IDetail", true);
        placeholder(&mut work, ids["Move"], "Axes", "L.Axis", false);
        placeholder(&mut work, m.station, "Schematic", "L.Schematic", false);
        placeholder(&mut work, m.station, "SchematicPages", "L.IPage", true);
        placeholder(&mut work, m.station, "Mover", "L.Axis", false);
        placeholder(&mut work, m.station, "Movers", "L.Move", false);
        s.config_commit("changing", cs).unwrap();
        s.save_model().unwrap();
        m
    }

    /// The names of the components on placeholder `ph` of the component named `owner`.
    fn on(s: &AppState, owner: &str, ph: &str) -> Vec<String> {
        let doc = s.config_doc().unwrap();
        let o = seized_core::config_formula::by_absolute_name(doc, owner, true).unwrap();
        cc::held(doc, o, ph)
            .into_iter()
            .map(|o| cm::name(o).to_string())
            .collect()
    }

    #[test]
    fn classifying_deleting_and_updating_extensions() {
        let tmp = tempfile::tempdir().unwrap();
        let M {
            mut s, station, st, ..
        } = changing_model(tmp.path());
        let run = |s: &mut AppState, name: &str, body: &str| {
            let m = method(s, station, name, "", body);
            s.run_config_method(m, st, &[st], Vec::new())
        };
        // ECS-016 AC: 3 extension-placed pages and 2 manually placed axes.
        let r = run(
            &mut s,
            "classify",
            "updateExtensions(this);\ninstantiate(this, \"L.Axis\", (), false, \"Mover\");\ninstantiate(this, \"L.Axis\", (), false, \"Mover\");\nlet all = [];\nfor ph in this.getPlaceholders() { all += this.getPlaceholderObjects(ph); }\nlet ext = all.filter(|c| c.isExtensionPlaced());\nlet placed = all.filter(|c| c.isPlaceholderPlaced());\nlet rest = all.filter(|c| !c.isExtensionPlaced());\nlet points = this.getPlaceholders().filter(|p| p.isExtension()).map(|p| p.name);\nself.getUnitOfWork().saveChanges();\nreturn [ext.len(), placed.len(), rest.len(), points];",
        );
        assert_eq!(
            r,
            Ok(Datum::List(vec![
                Datum::Int(3),
                Datum::Int(5),
                Datum::Int(2),
                Datum::List(vec![Datum::Str("SchematicPages".into())]),
            ]))
        );
        // ECS-015 AC: removeExtensions keeps the manually placed axes.
        run(
            &mut s,
            "remove",
            "removeExtensions(this);\nself.getUnitOfWork().saveChanges();",
        )
        .unwrap();
        assert!(on(&s, "P.Station1", "SchematicPages").is_empty());
        assert_eq!(on(&s, "P.Station1", "Mover"), ["Axis", "Axis2"]);
        // ECS-017 AC: filtering by the page interface, by name and as a type object.
        let r = run(
            &mut s,
            "filter",
            "let uow = this.getUnitOfWork();\nreturn [this.getPlaceholderNames(\"L.IPage\"), this.getPlaceholderNames(findType(uow, \"L.IPage\")), this.getPlaceholderNames().last()];",
        );
        let pages = Datum::List(vec![Datum::Str("SchematicPages".into())]);
        assert_eq!(
            r,
            Ok(Datum::List(vec![
                pages.clone(),
                pages,
                Datum::Str("Movers".into())
            ]))
        );
        // ECS-018 AC: the one-level update leaves fewer components than the full one (PageA's
        // own extension point stays empty).
        let r = run(
            &mut s,
            "levels",
            "updateExtensionsOneLevelOnly(this);\nlet one = this.getRmos().len();\nremoveExtensions(this);\nupdateExtensions(this, createInstantiationContext(this));\nlet all = this.getRmos().len();\nreturn [one, all];",
        );
        assert_eq!(r, Ok(Datum::List(vec![Datum::Int(5), Datum::Int(6)])));
        let r = run(
            &mut s,
            "wrong_context",
            "let other = this.getPlaceholderObjects(\"Mover\")[0];\nupdateExtensions(this, createInstantiationContext(other));",
        );
        assert!(
            r.unwrap_err().contains("belongs to another target"),
            "a context is bound to its target"
        );
        // ECS-014 AC: a placeholder-placed axis is deleted after save; a direct child is
        // refused.
        let r = run(
            &mut s,
            "delete",
            "let uow = this.getUnitOfWork();\nuow.delete(this.getPlaceholderObjects(\"Mover\")[0]);\nuow.saveChanges();\ntry { uow.delete(this); return \"deleted\"; } catch(e) { return `${e}`; }",
        );
        let Ok(Datum::Str(e)) = r else {
            panic!("{r:?}")
        };
        assert!(e.contains("NotPlaceholderPlacedException"), "{e}");
        assert_eq!(on(&s, "P.Station1", "Mover"), ["Axis2"]);
        assert!(s.config_doc().unwrap().get(st).is_some());
    }

    #[test]
    fn instantiating_with_overloads_and_contexts() {
        let tmp = tempfile::tempdir().unwrap();
        let M {
            mut s, station, st, ..
        } = changing_model(tmp.path());
        let root = s.config_doc().unwrap().get(st).unwrap().parent.unwrap();
        let st2 = s.drop_config_class(root, "L.Station").unwrap();
        let run = |s: &mut AppState, name: &str, this: ObjectId, body: &str| {
            let m = method(s, station, name, "", body);
            s.run_config_method(m, this, &[this], Vec::new())
        };
        // ECS-019 AC: two null-name instances are numbered.
        run(
            &mut s,
            "two",
            st,
            "let a = instantiate(this, \"L.Axis\", (), false);\nlet b = instantiate(this, findType(this.getUnitOfWork(), \"L.Axis\"), (), false);\nif a == b { throw \"one\"; }\nself.getUnitOfWork().saveChanges();",
        )
        .unwrap();
        assert_eq!(on(&s, "P.Station1", "Mover"), ["Axis", "Axis2"]);
        // ECS-020 AC: overload 8 with Move2 twice, then with the flag false; overloads 2, 3,
        // 7 and their failures by kind.
        let r = run(
            &mut s,
            "eight",
            st,
            "let ph = this.getPlaceholders().filter(|p| p.name == \"Movers\")[0];\ninstantiate(this, \"L.Move\", \"Move2\", false, ph, true);\ninstantiate(this, \"L.Move\", \"Move2\", false, ph, true);\nself.getUnitOfWork().saveChanges();\nlet out = [];\ntry { instantiate(this, \"L.Move\", \"Move2\", false, ph, false); } catch(e) { out.push(`${e}`); }\ntry { instantiate(this, \"L.Move\", (), false, \"Mover\"); } catch(e) { out.push(`${e}`); }\ntry { instantiate(this, \"L.Move\", (), false, \"Nope\"); } catch(e) { out.push(`${e}`); }\ntry { instantiate(this, \"SchematicPages\", (), false); } catch(e) { out.push(`${e}`); }\ntry { instantiate(this, \"L.Station\", (), false); } catch(e) { out.push(`${e}`); }\nreturn out;",
        );
        assert_eq!(on(&s, "P.Station1", "Movers"), ["Move2", "Move22"]);
        let Ok(Datum::List(failures)) = r else {
            panic!("{r:?}")
        };
        let kinds: Vec<String> = failures
            .iter()
            .map(|f| {
                let Datum::Str(t) = f else { panic!() };
                t.split(':').next().unwrap().to_string()
            })
            .collect();
        assert_eq!(
            kinds,
            [
                "NameNotUniqueException",
                "PlaceholderNotMatchingException",
                "PlaceholderNotExistingException",
                "MultipleClassesPossibleException",
                "NoMatchingPlaceholderException",
            ]
        );
        // Overload 7 on a concrete type, with the extension points of the new instance.
        run(
            &mut s,
            "seven",
            st,
            "instantiate(this, \"SchematicPages\", \"Single\", true);\nself.getUnitOfWork().saveChanges();",
        )
        .unwrap_err();
        let doc = s.config_doc().unwrap();
        let (_, c) = cc::add_placeholder(
            doc,
            seized_core::config_component::class_named(doc, "L.Station")
                .unwrap()
                .id,
            "First",
            "L.PageA",
            "0..n",
        )
        .unwrap();
        s.config_commit("first", vec![c]).unwrap();
        run(
            &mut s,
            "seven_concrete",
            st,
            "instantiate(this, \"First\", \"Single\", true);\nself.getUnitOfWork().saveChanges();",
        )
        .unwrap();
        assert_eq!(on(&s, "P.Station1.Single", "Details"), ["Detail1"]);
        // ECS-021 AC: two instances with one context equal two without; nothing is left over.
        let with = "let ctx = createInstantiationContext(this);\nlet made = [];\ntry {\n  made.push(instantiate(this, \"L.Axis\", (), false, \"Mover\", ctx));\n  made.push(instantiate(this, \"L.Axis\", (), false, ctx));\n  self.getUnitOfWork().saveChanges();\n} catch(e) { ctx.deleteUnusedInstances(); throw e; }\nctx.deleteUnusedInstances();\nreturn made.map(|c| c.name);";
        let r = run(&mut s, "with", st2, with);
        assert_eq!(
            r,
            Ok(Datum::List(vec![
                Datum::Str("Axis".into()),
                Datum::Str("Axis2".into())
            ]))
        );
        assert_eq!(
            on(&s, "P.Station2", "Mover"),
            on(&s, "P.Station1", "Mover"),
            "the same as without a context"
        );
        let r = run(
            &mut s,
            "foreign",
            st2,
            "let ctx = createInstantiationContext(this.getPlaceholderObjects(\"Mover\")[0]);\ninstantiate(this, \"L.Axis\", (), false, ctx);",
        );
        assert!(r.unwrap_err().contains("another target"));
        assert_eq!(on(&s, "P.Station2", "Mover").len(), 2, "no leftovers");
    }

    #[test]
    fn copying_moving_reordering_and_sorting() {
        let tmp = tempfile::tempdir().unwrap();
        let M {
            mut s, station, st, ..
        } = changing_model(tmp.path());
        let run = |s: &mut AppState, name: &str, body: &str| {
            let m = method(s, station, name, "", body);
            s.run_config_method(m, st, &[st], Vec::new())
        };
        // ECS-022 AC: copying Move into the station as Move gives Move2.
        let r = run(
            &mut s,
            "copy",
            "let uow = this.getUnitOfWork();\nlet m = instantiate(this, \"L.Move\", \"Move\", false, \"Movers\");\ninstantiate(m, \"L.Axis\", (), false);\ninstantiate(m, \"L.Axis\", (), false);\nlet c = CopyHelper::copy(uow, \"P.Station1.Move\", \"P.Station1\", \"Move\");\ninstantiate(this, \"L.Move\", (), false);\nuow.saveChanges();\nreturn c.name;",
        );
        assert_eq!(r, Ok(Datum::Str("Move2".into())));
        assert_eq!(on(&s, "P.Station1", "Movers"), ["Move", "Move2", "Move3"]);
        assert_eq!(on(&s, "P.Station1.Move2", "Axes"), ["Axis", "Axis2"]);
        // ECS-023 AC: Move2.Axis2 moves to Move3.Axes.
        run(
            &mut s,
            "move",
            "let uow = this.getUnitOfWork();\nMoveHelper::move(uow, \"P.Station1.Move2.Axis2\", \"P.Station1.Move3.Axes\");\nuow.saveChanges();",
        )
        .unwrap();
        assert_eq!(on(&s, "P.Station1.Move2", "Axes"), ["Axis"]);
        assert_eq!(on(&s, "P.Station1.Move3", "Axes"), ["Axis2"]);
        // ECS-024 AC: the documented example; srcIndex equal to the size is out of bounds.
        let r = run(
            &mut s,
            "reorder",
            "let uow = this.getUnitOfWork();\nfor n in [\"Axis\", \"Axis2\", \"Axis3\", \"Axis4\"] { instantiate(this, \"L.Axis\", n, false, \"Mover\"); }\nreorderPlaceholderObjects(this, \"Mover\", 0, 1, 1);\nuow.saveChanges();\nlet ph = this.getPlaceholders().filter(|p| p.name == \"Mover\")[0];\ntry { reorderPlaceholderObjects(this, ph, 4, 1, 0); } catch(e) { return `${e}`; }",
        );
        let Ok(Datum::Str(e)) = r else {
            panic!("{r:?}")
        };
        assert!(e.starts_with("IndexOutOfBoundsException"), "{e}");
        assert_eq!(
            on(&s, "P.Station1", "Mover"),
            ["Axis2", "Axis", "Axis3", "Axis4"]
        );
        // ECS-025 AC: four axes (one added as Axis10) sorted by name with the string
        // comparator; the order is kept in the model file.
        run(
            &mut s,
            "sort",
            "let uow = this.getUnitOfWork();\nreorderPlaceholderObjects(this, \"Mover\", 3, 1, 0);\nthis.getPlaceholderObjects(\"Mover\")[0].set(\"Length\", 1);\nsortPlaceholderObjects(this, \"Mover\", \"x | x.name\");\nuow.saveChanges();",
        )
        .unwrap_err();
        run(
            &mut s,
            "sort_ok",
            "let uow = this.getUnitOfWork();\nreorderPlaceholderObjects(this, \"Mover\", 3, 1, 0);\nsortPlaceholderObjects(this, \"Mover\", \"x | x.name\");\nuow.saveChanges();",
        )
        .unwrap();
        assert_eq!(
            on(&s, "P.Station1", "Mover"),
            ["Axis", "Axis2", "Axis3", "Axis4"]
        );
        run(
            &mut s,
            "reverse",
            "let uow = this.getUnitOfWork();\nreorderPlaceholderObjects(this, \"Mover\", 0, 1, 3);\nuow.saveChanges();",
        )
        .unwrap();
        s.save_model().unwrap();
        s.switch_model(&tmp.path().join("m.sscm"), false).unwrap();
        assert_eq!(
            on(&s, "P.Station1", "Mover"),
            ["Axis2", "Axis3", "Axis4", "Axis"],
            "kept in the model file"
        );
    }
}
