//! The configurator component model (T11.2, ADR-0173; spec ECC-002, ECC-003, ECC-007,
//! ECC-008, ECF-001, ECF-002, ECT-011): classes with one superclass and any interfaces,
//! typed parameters with formulas, installed components and placeholders in libraries; level
//! components restricting nesting; instances in projects with their values, evaluated
//! through the most derived formula.

use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::config_model::{self as cm, NAME_KEY};
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

pub const CLASS_CLASS: &str = "config_class";
pub const PARAMETER_CLASS: &str = "config_parameter";
pub const INSTALLED_CLASS: &str = "config_installed";
pub const PLACEHOLDER_CLASS: &str = "config_placeholder";
pub const INSTANCE_CLASS: &str = "config_instance";
pub const VALUE_CLASS: &str = "config_value";

/// A class's superclass and interfaces (absolute names, one per line), whether it is an
/// interface, and for a level component its permitted child levels and the top-level flag.
pub const SUPER_KEY: &str = "config_class.super";
pub const INTERFACES_KEY: &str = "config_class.interfaces";
pub const INTERFACE_KEY: &str = "config_class.is_interface";
pub const PERMITTED_KEY: &str = "config_class.permitted";
pub const TOP_KEY: &str = "config_class.top_level";
/// An abstract class has no instances of its own; its subclasses do (ECT-013).
pub const ABSTRACT_KEY: &str = "config_class.abstract";
/// An architecture component's image (ECT-012), inherited by the classes deriving from it.
pub const IMAGE_KEY: &str = "config_class.image";
/// A parameter's or placeholder's declared type.
pub const TYPE_KEY: &str = "config.type";
/// A parameter's formula (until T11.3: a literal of its type).
pub const FORMULA_KEY: &str = "config.formula";
/// The class an installed component or an instance is of.
pub const OF_KEY: &str = "config.of";
/// Where an installed component stands among its class's own (ECT-014).
pub const INSTALLED_ORDER_KEY: &str = "config_installed.order";
pub const MULTIPLICITY_KEY: &str = "config_placeholder.multiplicity";
/// The placeholder an instance was inserted into.
pub const PLACEHOLDER_KEY: &str = "config_instance.placeholder";
/// An instance's place among the components of its placeholder (ECS-024, ECS-025): set by
/// reordering and sorting; instances without one follow, in creation order.
pub const POSITION_KEY: &str = "config_instance.position";
/// A placeholder that is an extension point (ADR-0189), filled only by an update.
pub const EXTENSION_KEY: &str = "config_placeholder.extension";
/// A placeholder's selection formula (ECM-024): how many of each candidate to insert.
pub const SELECTION_KEY: &str = "config_placeholder.selection";
/// A value's datum, as JSON.
pub const DATUM_KEY: &str = "config_value.datum";
/// A nested component's disabler formula (ECC-006): on an installed component in the
/// library, copied to its instances.
pub const DISABLER_KEY: &str = "config.disabler";

/// The system type level components derive from (ECC-008).
pub const MECHATRONIC: &str = "System.Base.MechatronicComponent";

/// The basic parameter types (ECC-003, ECF-001); any class name is a type too.
/// `Plug` and `Socket` hold the identifiers that link discipline components (ECC-012).
pub const BASIC_TYPES: [&str; 14] = [
    "Boolean",
    "Integer",
    "Real",
    "String",
    "List",
    "Set",
    "Bag",
    "Pair",
    "Map",
    "OrderedMap",
    "BidiMap",
    "Component",
    "Plug",
    "Socket",
];

/// The PLC types (ECM-015) with their value ranges; `None` for those held as text until
/// their formats are built (date, time, addresses, data blocks).
pub const PLC_TYPES: &[(&str, Option<(f64, f64)>)] = &[
    ("BOOL", Some((0.0, 1.0))),
    ("BYTE", Some((0.0, 255.0))),
    ("WORD", Some((0.0, 65_535.0))),
    ("DWORD", Some((0.0, 4_294_967_295.0))),
    ("LWORD", Some((0.0, 18_446_744_073_709_551_615.0))),
    ("SINT", Some((-128.0, 127.0))),
    ("INT", Some((-32_768.0, 32_767.0))),
    ("DINT", Some((-2_147_483_648.0, 2_147_483_647.0))),
    ("USINT", Some((0.0, 255.0))),
    ("UINT", Some((0.0, 65_535.0))),
    ("UDINT", Some((0.0, 4_294_967_295.0))),
    ("ULINT", Some((0.0, 18_446_744_073_709_551_615.0))),
    ("CHAR", Some((0.0, 255.0))),
    ("REAL", None),
    ("LREAL", None),
    ("STRING", None),
    ("DATE", None),
    ("TIME", None),
    ("TIME_OF_DAY", None),
    ("TOD", None),
    ("DT", None),
    ("DATE_AND_TIME", None),
    ("S5TIME", None),
    ("COUNTER", Some((0.0, 999.0))),
    ("TIMER", None),
    ("POINTER", None),
    ("ANY", None),
];

/// The longest PLC `STRING` (ECM-015).
pub const PLC_STRING_MAX: usize = 254;

pub(crate) fn plc_type(ty: &str) -> Option<Option<(f64, f64)>> {
    PLC_TYPES.iter().find(|(n, _)| *n == ty).map(|(_, r)| *r)
}

/// An IEC integer literal: decimal, `16#FF`, `2#1010` or `8#17`, `_` separators allowed.
fn iec_integer(t: &str) -> Option<f64> {
    let t = t.replace('_', "");
    let (radix, digits) = match t.split_once('#') {
        Some((r, d)) => (r.parse::<u32>().ok()?, d.to_string()),
        None => (10, t),
    };
    let (neg, digits) = match digits.strip_prefix('-') {
        Some(d) => (true, d.to_string()),
        None => (false, digits),
    };
    let v = u128::from_str_radix(&digits, radix).ok()? as f64;
    Some(if neg { -v } else { v })
}

/// A whole number as a datum: an Integer when it fits, else a Real (ADR-0188).
fn whole(v: f64) -> Datum {
    if v >= f64::from(i32::MIN) && v <= f64::from(i32::MAX) {
        Datum::Int(v as i32)
    } else {
        Datum::Real(v)
    }
}

/// A configurator value (ADR-0173): null is not the empty string.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", content = "v", rename_all = "snake_case")]
pub enum Datum {
    Null,
    Bool(bool),
    Int(i32),
    Real(f64),
    Str(String),
    List(Vec<Datum>),
    Component(ObjectId),
    /// ECM-013: unique values, the first of equal ones kept in the order written.
    Set(Vec<Datum>),
    /// ECM-013: unordered, duplicates kept.
    Bag(Vec<Datum>),
    Pair(Box<Datum>, Box<Datum>),
    /// ECM-013: unique keys, a repeated key replacing the entry.
    Map(MapKind, Vec<(Datum, Datum)>),
}

/// The map types of ECM-013.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MapKind {
    Map,
    OrderedMap,
    /// Each value at most once, so it can be looked up both ways.
    BidiMap,
}

impl MapKind {
    pub fn name(self) -> &'static str {
        match self {
            MapKind::Map => "Map",
            MapKind::OrderedMap => "OrderedMap",
            MapKind::BidiMap => "BidiMap",
        }
    }
}

/// Constructs collection `kind` (`List`, `Set`, `Bag`, `Pair`, `Map`, `OrderedMap`,
/// `BidiMap`) from `items` (ECM-013).
pub fn construct(kind: &str, items: Vec<Datum>) -> Result<Datum, String> {
    Ok(match kind {
        "List" => Datum::List(items),
        "Bag" => Datum::Bag(items),
        "Set" => {
            let mut out: Vec<Datum> = Vec::new();
            for d in items {
                if !out.contains(&d) {
                    out.push(d);
                }
            }
            Datum::Set(out)
        }
        "Pair" => match <[Datum; 2]>::try_from(items) {
            Ok([a, b]) => Datum::Pair(Box::new(a), Box::new(b)),
            Err(_) => return Err("A Pair holds two values".into()),
        },
        "Map" | "OrderedMap" | "BidiMap" => {
            let k = match kind {
                "Map" => MapKind::Map,
                "OrderedMap" => MapKind::OrderedMap,
                _ => MapKind::BidiMap,
            };
            let mut out: Vec<(Datum, Datum)> = Vec::new();
            for d in items {
                let Datum::Pair(key, value) = d else {
                    return Err(format!("A {kind} is made of Pairs"));
                };
                if k == MapKind::BidiMap && out.iter().any(|(x, v)| *v == *value && *x != *key) {
                    return Err("A BidiMap holds each value once".into());
                }
                match out.iter_mut().find(|(x, _)| *x == *key) {
                    Some(e) => e.1 = *value,
                    None => out.push((*key, *value)),
                }
            }
            Datum::Map(k, out)
        }
        _ => return Err(format!("There is no collection type {kind}")),
    })
}

impl Datum {
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("a datum serializes")
    }

    pub fn from_json(text: &str) -> Option<Datum> {
        serde_json::from_str(text).ok()
    }
}

/// The class named `name` (absolute), if the model has it.
pub fn class_named<'d>(doc: &'d Document, name: &str) -> Option<&'d Object> {
    doc.of_class(CLASS_CLASS)
        .find(|c| cm::absolute_name(doc, c.id) == name)
}

/// Whether `name` is a type of a system library.
pub fn is_system_type(name: &str) -> bool {
    name.strip_prefix("System.")
        .and_then(|r| r.split_once('.'))
        .and_then(|(lib, ty)| cm::system_library(lib).map(|l| l.types.contains(&ty)))
        == Some(true)
}

/// Class `c`'s superclass in the model (none for a class deriving from a system type).
pub fn superclass<'d>(doc: &'d Document, c: &Object) -> Option<&'d Object> {
    class_named(doc, c.text(SUPER_KEY))
}

/// Class `c` and its superclasses, nearest first.
pub fn ancestors<'d>(doc: &'d Document, c: &'d Object) -> Vec<&'d Object> {
    let mut out = vec![c];
    while let Some(s) = superclass(doc, out[out.len() - 1]) {
        if out.iter().any(|o| o.id == s.id) {
            break;
        }
        out.push(s);
    }
    out
}

fn interfaces(c: &Object) -> Vec<&str> {
    c.text(INTERFACES_KEY)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect()
}

/// Whether class `c` is of type `ty`: itself, a superclass, a system type one derives from,
/// or an interface one implements, directly or through interfaces it extends (ADR-0189).
pub fn is_a(doc: &Document, c: &Object, ty: &str) -> bool {
    let chain = ancestors(doc, c);
    if chain
        .iter()
        .any(|a| cm::absolute_name(doc, a.id) == ty || a.text(SUPER_KEY) == ty)
    {
        return true;
    }
    let mut seen: Vec<String> = Vec::new();
    let mut todo: Vec<String> = chain
        .iter()
        .flat_map(|a| interfaces(a))
        .map(String::from)
        .collect();
    while let Some(i) = todo.pop() {
        if i == ty {
            return true;
        }
        if seen.contains(&i) {
            continue;
        }
        if let Some(ic) = class_named(doc, &i) {
            todo.extend(interfaces(ic).into_iter().map(String::from));
        }
        seen.push(i);
    }
    false
}

fn named_child<'d>(
    doc: &'d Document,
    parent: ObjectId,
    class: &str,
    n: &str,
) -> Option<&'d Object> {
    doc.children(parent)
        .find(|o| o.class == class && cm::name(o) == n)
}

fn new_named(class: &str, parent: ObjectId, name: &str) -> Object {
    let mut o = Object::new(class);
    o.parent = Some(parent);
    o.props.insert_raw(NAME_KEY, 0, Value::Text(name.into()));
    o
}

/// New class `name` in library or unit `parent` deriving from `superclass` (a model class or
/// a system type) and implementing `interfaces` (ECC-002, ECC-007, ECF-002).
pub fn add_class(
    doc: &Document,
    parent: ObjectId,
    name: &str,
    superclass: &str,
    interfaces: &[String],
) -> Result<(ObjectId, Change), String> {
    let p = doc
        .get(parent)
        .filter(|o| o.class == cm::ASSEMBLY_CLASS || o.class == cm::UNIT_CLASS)
        .ok_or("A class goes into a library or a unit")?;
    if cm::assembly_of(doc, p.id).and_then(cm::kind) != Some(cm::AssemblyKind::Library) {
        return Err("Classes are defined in libraries".into());
    }
    let name = name.trim();
    cm::check_name(name)?;
    if named_child(doc, parent, CLASS_CLASS, name).is_some() {
        return Err(format!("There is a class named {name} here already"));
    }
    if !is_system_type(superclass) {
        let s = class_named(doc, superclass)
            .ok_or_else(|| format!("There is no class or system type {superclass}"))?;
        if !cm::visible(doc, parent, s.id) {
            return Err(format!(
                "{superclass} lies in a library this one does not import"
            ));
        }
    }
    for i in interfaces {
        if !class_named(doc, i)
            .is_some_and(|c| c.get(INTERFACE_KEY).and_then(Value::as_bool) == Some(true))
        {
            return Err(format!("{i} is no interface"));
        }
    }
    let mut c = new_named(CLASS_CLASS, parent, name);
    c.props
        .insert_raw(SUPER_KEY, 0, Value::Text(superclass.into()));
    c.props
        .insert_raw(INTERFACES_KEY, 0, Value::Text(interfaces.join("\n")));
    Ok((c.id, Change::Insert(c)))
}

/// Marks class `id` as an interface: a set of required parameters with no implementation.
pub fn set_interface(id: ObjectId, on: bool) -> Change {
    Change::set(id, INTERFACE_KEY, Value::Bool(on))
}

/// Marks class `id` abstract (ECT-013): it cannot be instantiated or installed.
pub fn set_abstract(id: ObjectId, on: bool) -> Change {
    Change::set(id, ABSTRACT_KEY, Value::Bool(on))
}

/// Whether class `c` can have instances: neither abstract nor an interface.
pub fn instantiable(c: &Object) -> bool {
    c.get(ABSTRACT_KEY).and_then(Value::as_bool) != Some(true)
        && c.get(INTERFACE_KEY).and_then(Value::as_bool) != Some(true)
}

/// Sets architecture component `id`'s image (ECT-012); refused on other classes, which
/// show the image of the architecture component they derive from (ECT-013).
pub fn set_image(doc: &Document, id: ObjectId, image: &str) -> Result<Change, String> {
    let c = doc
        .get(id)
        .filter(|o| o.class == CLASS_CLASS)
        .ok_or("No such class")?;
    if c.text(SUPER_KEY) != MECHATRONIC {
        return Err(format!(
            "{}: images are assigned on architecture components; this class shows the one of \
             the component it derives from",
            cm::name(c)
        ));
    }
    Ok(Change::set(id, IMAGE_KEY, Value::Text(image.trim().into())))
}

/// The image class `c` shows (ECT-013): its own, else the nearest superclass's.
pub fn image_of<'d>(doc: &'d Document, c: &'d Object) -> Option<&'d str> {
    ancestors(doc, c)
        .into_iter()
        .map(|a| a.text(IMAGE_KEY))
        .find(|i| !i.is_empty())
}

/// Class `id`'s superclass becomes `superclass`; refused when it would make a cycle.
pub fn set_superclass(doc: &Document, id: ObjectId, superclass: &str) -> Result<Change, String> {
    let c = doc
        .get(id)
        .filter(|o| o.class == CLASS_CLASS)
        .ok_or("No such class")?;
    if !is_system_type(superclass) {
        let s = class_named(doc, superclass)
            .ok_or_else(|| format!("There is no class or system type {superclass}"))?;
        if ancestors(doc, s).iter().any(|a| a.id == c.id) {
            return Err(format!("{superclass} derives from this class already"));
        }
    }
    Ok(Change::set(id, SUPER_KEY, Value::Text(superclass.into())))
}

pub(crate) fn is_type(doc: &Document, ty: &str) -> bool {
    BASIC_TYPES.contains(&ty)
        || plc_type(ty).is_some()
        || crate::config_layout3d::base_type(ty).is_some()
        || class_named(doc, ty).is_some()
        || is_system_type(ty)
}

/// Literal `text` read as a value of `ty` (ADR-0173: a formula until T11.3).
pub fn parse_literal(doc: &Document, ty: &str, text: &str) -> Result<Datum, String> {
    let t = text.trim();
    if t.is_empty() || t == "null" {
        return Ok(Datum::Null);
    }
    let bad = || format!("{t} is no {ty}");
    Ok(match ty {
        "Boolean" => match t {
            "true" => Datum::Bool(true),
            "false" => Datum::Bool(false),
            _ => return Err(bad()),
        },
        "Integer" => Datum::Int(t.parse().map_err(|_| bad())?),
        "Real" => Datum::Real(t.parse().map_err(|_| bad())?),
        "String" | "Plug" | "Socket" => Datum::Str(t.trim_matches('"').to_string()),
        "BOOL" => match t {
            "true" | "TRUE" | "1" => Datum::Bool(true),
            "false" | "FALSE" | "0" => Datum::Bool(false),
            _ => return Err(bad()),
        },
        "REAL" | "LREAL" => Datum::Real(t.parse().map_err(|_| bad())?),
        // ECM-014: the 3D text types.
        _ if crate::config_layout3d::base_type(ty) == Some("String") => {
            Datum::Str(t.trim_matches('"').to_string())
        }
        _ => match plc_type(ty) {
            Some(Some(_)) => {
                let d = whole(iec_integer(t).ok_or_else(bad)?);
                if !accepts(doc, ty, &d) {
                    return Err(format!("{t} is out of the range of {ty}"));
                }
                d
            }
            Some(None) => {
                let d = Datum::Str(t.trim_matches('\'').to_string());
                if !accepts(doc, ty, &d) {
                    return Err(format!("{ty} holds at most {PLC_STRING_MAX} characters"));
                }
                d
            }
            None if is_type(doc, ty) => return Err(format!("{ty} values are set on instances")),
            None => return Err(format!("There is no type {ty}")),
        },
    })
}

/// Whether `d` is a value of `ty` (ECF-001): integers are reals too; a component is an
/// instance of a class of the type.
pub fn accepts(doc: &Document, ty: &str, d: &Datum) -> bool {
    // ECM-014: the 3D parameter types by the basic type they are held as.
    if let Some(ok) = crate::config_layout3d::accepts(ty, d) {
        return ok;
    }
    match (ty, d) {
        (_, Datum::Null) => true,
        ("Boolean", Datum::Bool(_))
        | ("Integer", Datum::Int(_))
        | ("Real", Datum::Real(_) | Datum::Int(_))
        | ("String" | "Plug" | "Socket", Datum::Str(_))
        | ("List", Datum::List(_))
        | ("Set", Datum::Set(_))
        | ("Bag", Datum::Bag(_))
        | ("Pair", Datum::Pair(..)) => true,
        (_, Datum::Map(k, _)) => ty == k.name(),
        // ECM-015: PLC numbers within their range.
        ("BOOL", Datum::Bool(_)) | ("REAL" | "LREAL", Datum::Real(_) | Datum::Int(_)) => true,
        (_, Datum::Int(_) | Datum::Real(_)) if matches!(plc_type(ty), Some(Some(_))) => {
            let Some(Some((lo, hi))) = plc_type(ty) else {
                return false;
            };
            let v = match d {
                Datum::Int(i) => f64::from(*i),
                Datum::Real(r) => *r,
                _ => return false,
            };
            v.fract() == 0.0 && v >= lo && v <= hi
        }
        ("STRING", Datum::Str(s)) => s.chars().count() <= PLC_STRING_MAX,
        (_, Datum::Str(_)) if matches!(plc_type(ty), Some(None)) => true,
        // ADR-0185: a connection point holds its address, a sensor's or actuator's
        // connection the point it goes to, both as text.
        (_, Datum::Str(_))
            if class_named(doc, ty).is_some_and(|c| is_a(doc, c, crate::config_io::POINT_TYPE)) =>
        {
            true
        }
        (_, Datum::Component(id)) => {
            let Some(inst) = doc.get(*id).filter(|o| o.class == INSTANCE_CLASS) else {
                return false;
            };
            ty == "Component"
                || class_named(doc, inst.text(OF_KEY)).is_some_and(|c| is_a(doc, c, ty))
        }
        _ => false,
    }
}

/// New parameter `name` of type `ty` on class `class` (ECC-003), with a comment and a
/// formula; the name is new among the class's own parameters.
pub fn add_parameter(
    doc: &Document,
    class: ObjectId,
    name: &str,
    ty: &str,
    comment: &str,
    formula: &str,
) -> Result<(ObjectId, Change), String> {
    doc.get(class)
        .filter(|o| o.class == CLASS_CLASS)
        .ok_or("Parameters belong to classes")?;
    let name = name.trim();
    cm::check_name(name)?;
    if named_child(doc, class, PARAMETER_CLASS, name).is_some() {
        return Err(format!("The class has a parameter {name} already"));
    }
    if !is_type(doc, ty) {
        return Err(format!("There is no type {ty}"));
    }
    if crate::config_formula::is_formula(formula) {
        crate::config_formula::parse(formula)?;
    } else if !formula.trim().is_empty() {
        parse_literal(doc, ty, formula)?;
    }
    let mut p = new_named(PARAMETER_CLASS, class, name);
    p.props.insert_raw(TYPE_KEY, 0, Value::Text(ty.into()));
    p.props
        .insert_raw(cm::COMMENT_KEY, 0, Value::Text(comment.trim().into()));
    p.props
        .insert_raw(FORMULA_KEY, 0, Value::Text(formula.trim().into()));
    Ok((p.id, Change::Insert(p)))
}

/// Renames model object `id` (ECC-002: derived classes see the new name, nothing is copied;
/// ECC-026: every reference to a renamed class, unit, library or parameter definition, and
/// the values held for a renamed parameter, follow it).
pub fn rename(doc: &Document, id: ObjectId, name: &str) -> Result<Vec<Change>, String> {
    let o = doc.get(id).ok_or("No such object")?;
    let name = name.trim();
    cm::check_name(name)?;
    if let Some(p) = o.parent
        && doc
            .children(p)
            .any(|s| s.id != id && s.class == o.class && cm::name(s) == name)
    {
        return Err(format!("There is a {name} here already"));
    }
    let mut out = vec![Change::set(id, NAME_KEY, Value::Text(name.into()))];
    out.extend(crate::config_maintenance::rename_follow_ups(doc, id, name));
    Ok(out)
}

/// Class `c`'s objects of `class` (parameters, installed components, placeholders) with
/// those it inherits, the nearest definition of each name winning (ECF-002), by name.
fn effective<'d>(doc: &'d Document, c: &'d Object, class: &str) -> Vec<&'d Object> {
    let mut out: Vec<&Object> = Vec::new();
    let mut chain: Vec<&Object> = ancestors(doc, c);
    // Interfaces contribute their required parameters (ECC-007).
    let ifaces: Vec<&Object> = chain
        .iter()
        .flat_map(|a| interfaces(a))
        .filter_map(|i| class_named(doc, i))
        .collect();
    chain.extend(ifaces);
    for a in chain {
        for o in doc.children(a.id).filter(|o| o.class == class) {
            if !out.iter().any(|x| cm::name(x) == cm::name(o)) {
                out.push(o);
            }
        }
    }
    out.sort_by(|a, b| cm::name(a).cmp(cm::name(b)));
    out
}

/// Class `c`'s parameters with the inherited ones (ECC-002).
pub fn parameters<'d>(doc: &'d Document, c: &'d Object) -> Vec<&'d Object> {
    effective(doc, c, PARAMETER_CLASS)
}

/// Class `c`'s level component (ECC-008): the nearest of itself and its superclasses that
/// derives from the mechatronic component directly, or from a 3D component type (ECT-029:
/// the 3D chain is kept in order by its levels too).
pub fn level_of<'d>(doc: &'d Document, c: &'d Object) -> Option<&'d Object> {
    ancestors(doc, c).into_iter().find(|a| {
        let s = a.text(SUPER_KEY);
        s == MECHATRONIC
            || crate::config_layout3d::Class3d::ALL
                .iter()
                .any(|k| s == k.system_type())
    })
}

/// The changes setting level component `id`'s permitted child levels and top-level flag
/// (ECC-008, ECT-011).
pub fn set_levels(id: ObjectId, permitted: &[String], top: bool) -> Vec<Change> {
    vec![
        Change::set(id, PERMITTED_KEY, Value::Text(permitted.join("\n"))),
        Change::set(id, TOP_KEY, Value::Bool(top)),
    ]
}

/// Whether a component of class `child` may go into one of class `parent` (none: the
/// project's mechatronic root), by their levels (ECC-008, ECT-011).
pub fn permits(doc: &Document, parent: Option<&Object>, child: &Object) -> Result<(), String> {
    let Some(cl) = level_of(doc, child) else {
        return Ok(());
    };
    let Some(parent) = parent else {
        return if cl.get(TOP_KEY).and_then(Value::as_bool) == Some(true) {
            Ok(())
        } else {
            Err(format!(
                "{} is no top level and cannot go onto the configuration root",
                cm::name(cl)
            ))
        };
    };
    let Some(pl) = level_of(doc, parent) else {
        return Ok(());
    };
    if pl
        .text(PERMITTED_KEY)
        .lines()
        .any(|l| l.trim() == cm::name(cl))
    {
        Ok(())
    } else {
        Err(format!(
            "A {} cannot contain a {} (level configuration)",
            cm::name(pl),
            cm::name(cl)
        ))
    }
}

/// Installs a component of class `of` named `name` in class `class` (ECC-002), by the level
/// rules (ECT-011).
pub fn add_installed(
    doc: &Document,
    class: ObjectId,
    name: &str,
    of: &str,
) -> Result<(ObjectId, Change), String> {
    let c = doc
        .get(class)
        .filter(|o| o.class == CLASS_CLASS)
        .ok_or("Components are installed in classes")?;
    let child = class_named(doc, of).ok_or_else(|| format!("There is no class {of}"))?;
    if !instantiable(child) {
        return Err(format!("{of} is abstract; install one of its subclasses"));
    }
    if !cm::visible(doc, class, child.id) {
        return Err(format!("{of} lies in a library this one does not import"));
    }
    permits(doc, Some(c), child)?;
    let name = name.trim();
    cm::check_name(name)?;
    if named_child(doc, class, INSTALLED_CLASS, name).is_some() {
        return Err(format!("The class has a component {name} already"));
    }
    let mut o = new_named(INSTALLED_CLASS, class, name);
    o.props.insert_raw(OF_KEY, 0, Value::Text(of.into()));
    Ok((o.id, Change::Insert(o)))
}

/// Parameter `p`'s type: its definition's when attached from one (ADR-0188), else its own.
pub fn param_type(doc: &Document, p: &Object) -> String {
    crate::config_param_def::definition_of(doc, p)
        .map_or(p.text(TYPE_KEY), |d| d.text(TYPE_KEY))
        .to_string()
}

/// Class `c`'s installed components, its own and inherited (ECC-002), in order.
pub fn installed<'d>(doc: &'d Document, c: &'d Object) -> Vec<&'d Object> {
    let mut out = effective(doc, c, INSTALLED_CLASS);
    // Stable: those never moved keep the order of their names, after the moved ones.
    out.sort_by_key(|o| {
        o.get(INSTALLED_ORDER_KEY)
            .and_then(Value::as_int)
            .unwrap_or(i64::MAX)
    });
    out
}

/// The changes putting installed components `ids` in this order (ECT-014). An instance of
/// their class gets its components in it.
pub fn order_installed(doc: &Document, ids: &[ObjectId]) -> Vec<Change> {
    ids.iter()
        .zip(0..)
        .filter(|(id, k)| {
            doc.get(**id)
                .and_then(|o| o.get(INSTALLED_ORDER_KEY))
                .and_then(Value::as_int)
                != Some(*k)
        })
        .map(|(id, k)| Change::set(*id, INSTALLED_ORDER_KEY, Value::Int(k)))
        .collect()
}

/// `base`, or `base_1`, `base_2`, … if class `class` has an installed component of that name
/// already (ECT-014: a repeated install gets a numeric suffix).
pub fn free_installed_name(doc: &Document, class: ObjectId, base: &str) -> String {
    let taken: Vec<&str> = doc
        .get(class)
        .map(|c| installed(doc, c).into_iter().map(cm::name).collect())
        .unwrap_or_default();
    if !taken.contains(&base) {
        return base.to_string();
    }
    (1..)
        .map(|n| format!("{base}_{n}"))
        .find(|n| !taken.contains(&n.as_str()))
        .expect("a free name")
}

/// The changes removing installed component `id` with its values (ECC-002).
pub fn remove_installed(doc: &Document, id: ObjectId) -> Result<Vec<Change>, String> {
    doc.get(id)
        .filter(|o| o.class == INSTALLED_CLASS)
        .ok_or("No such installed component")?;
    let mut out: Vec<Change> = doc
        .children(id)
        .filter(|o| o.class == VALUE_CLASS)
        .map(|o| Change::Remove(o.id))
        .collect();
    out.push(Change::Remove(id));
    Ok(out)
}

/// The installed component of class `c`'s superclasses that `inst` stands in place of: a
/// subclass that sets values of an inherited one installs it again under its name (ECM-008).
pub fn overridden<'d>(doc: &'d Document, inst: &Object) -> Option<&'d Object> {
    let c = doc.get(inst.parent?)?;
    ancestors(doc, c)
        .into_iter()
        .skip(1)
        .find_map(|a| named_child(doc, a.id, INSTALLED_CLASS, cm::name(inst)))
}

/// The values instances of class `c` get for installed component `inst` (ECT-017, ECM-008):
/// its own, then those of the ones it stands in place of up the superclasses; each with
/// whether it is `inst`'s own. Values of parameters its class does not have are left out.
pub fn effective_values(doc: &Document, c: &Object, inst: &Object) -> Vec<(String, bool, String)> {
    let known: Vec<&str> = class_named(doc, inst.text(OF_KEY))
        .map(|ic| parameters(doc, ic).into_iter().map(cm::name).collect())
        .unwrap_or_default();
    let mut out: Vec<(String, bool, String)> = Vec::new();
    for a in ancestors(doc, c) {
        let Some(i) = named_child(doc, a.id, INSTALLED_CLASS, cm::name(inst)) else {
            continue;
        };
        for (n, t) in installed_values(doc, i.id) {
            if known.contains(&n.as_str()) && !out.iter().any(|(x, ..)| *x == n) {
                out.push((n, i.id == inst.id, t));
            }
        }
    }
    out.sort();
    out
}

/// The changes putting class `of` in place of installed component `id`'s (ECM-008): its name,
/// disabler and place stay, and the values of parameters the new class has as well.
pub fn replace_installed(doc: &Document, id: ObjectId, of: &str) -> Result<Vec<Change>, String> {
    let i = doc
        .get(id)
        .filter(|o| o.class == INSTALLED_CLASS)
        .ok_or("No such installed component")?;
    let class = i.parent.ok_or("No such installed component")?;
    // The rules of a new one; the name is free once this one is out of the way.
    let mut without = doc.clone();
    crate::command::apply_raw(&mut without, remove_installed(doc, id)?);
    add_installed(&without, class, cm::name(i), of)?;
    let c = class_named(doc, of).ok_or_else(|| format!("There is no class {of}"))?;
    let kept: Vec<(&str, String)> = parameters(doc, c)
        .into_iter()
        .map(|p| (cm::name(p), param_type(doc, p)))
        .collect();
    let mut out = vec![Change::set(id, OF_KEY, Value::Text(of.into()))];
    for v in doc.children(id).filter(|o| o.class == VALUE_CLASS) {
        let text = v.text(FORMULA_KEY);
        let fits = kept.iter().any(|(n, ty)| {
            *n == cm::name(v)
                && (crate::config_formula::is_formula(text) || parse_literal(doc, ty, text).is_ok())
        });
        if !fits {
            out.push(Change::Remove(v.id));
        }
    }
    Ok(out)
}

/// What is wrong with `name` for an object of `class` under `parent` (ECM-008): the name rule,
/// or another object there that has it; `own` is the object being named.
pub fn name_problem(
    doc: &Document,
    parent: ObjectId,
    class: &str,
    name: &str,
    own: Option<ObjectId>,
) -> Option<String> {
    let name = name.trim();
    if let Err(e) = cm::check_name(name) {
        return Some(e);
    }
    doc.children(parent)
        .any(|o| o.class == class && cm::name(o) == name && own != Some(o.id))
        .then(|| format!("There is a {name} here already"))
}

/// The values set on installed component `id` (ECT-017): parameter and text.
pub fn installed_values(doc: &Document, id: ObjectId) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = doc
        .children(id)
        .filter(|o| o.class == VALUE_CLASS)
        .map(|o| (cm::name(o).to_string(), o.text(FORMULA_KEY).to_string()))
        .collect();
    v.sort();
    v
}

/// A multiplicity's bounds (`0..1`, `1..1`, `0..n`, `1..n`); `n` is no maximum.
pub fn bounds(m: &str) -> Option<(usize, Option<usize>)> {
    // ECM-024: `*` is any number.
    if m.trim() == "*" {
        return Some((0, None));
    }
    let (lo, hi) = m.trim().split_once("..")?;
    let lo: usize = lo.parse().ok()?;
    let hi = match hi {
        "n" | "*" => None,
        h => Some(h.parse().ok()?),
    };
    (hi.is_none_or(|h| h >= lo.max(1))).then_some((lo, hi))
}

/// New placeholder `name` of type `ty` and multiplicity `m` on class `class` (ECC-007).
pub fn add_placeholder(
    doc: &Document,
    class: ObjectId,
    name: &str,
    ty: &str,
    m: &str,
) -> Result<(ObjectId, Change), String> {
    doc.get(class)
        .filter(|o| o.class == CLASS_CLASS)
        .ok_or("Placeholders belong to classes")?;
    if class_named(doc, ty).is_none() && !is_system_type(ty) {
        return Err(format!("There is no class or interface {ty}"));
    }
    bounds(m).ok_or_else(|| format!("{m} is no multiplicity (0..1, 1..1, 0..n, 1..n)"))?;
    let name = name.trim();
    cm::check_name(name)?;
    if named_child(doc, class, PLACEHOLDER_CLASS, name).is_some() {
        return Err(format!("The class has a placeholder {name} already"));
    }
    let mut o = new_named(PLACEHOLDER_CLASS, class, name);
    o.props.insert_raw(TYPE_KEY, 0, Value::Text(ty.into()));
    o.props
        .insert_raw(MULTIPLICITY_KEY, 0, Value::Text(m.trim().into()));
    Ok((o.id, Change::Insert(o)))
}

/// The class an instance or installed component is of.
pub fn class_of<'d>(doc: &'d Document, instance: &Object) -> Option<&'d Object> {
    class_named(doc, instance.text(OF_KEY))
}

fn instance_tree(
    doc: &Document,
    parent: ObjectId,
    c: &Object,
    name: &str,
    out: &mut Vec<Change>,
) -> ObjectId {
    let mut i = new_named(INSTANCE_CLASS, parent, name);
    i.props
        .insert_raw(OF_KEY, 0, Value::Text(cm::absolute_name(doc, c.id)));
    let id = i.id;
    out.push(Change::Insert(i));
    // Installed components come with their component (ECC-002), with their disablers
    // (ECC-006).
    for inst in installed(doc, c) {
        if let Some(ic) = class_named(doc, inst.text(OF_KEY)) {
            let child = instance_tree(doc, id, ic, cm::name(inst), out);
            // ECT-017: the installed component's values go with its instance.
            for (n, _, text) in effective_values(doc, c, inst) {
                let mut o = new_named(VALUE_CLASS, child, &n);
                o.props.insert_raw(FORMULA_KEY, 0, Value::Text(text));
                out.push(Change::Insert(o));
            }
            let disabler = inst.text(DISABLER_KEY);
            if !disabler.trim().is_empty() {
                for ch in out.iter_mut() {
                    if let Change::Insert(o) = ch
                        && o.id == child
                    {
                        o.props
                            .insert_raw(DISABLER_KEY, 0, Value::Text(disabler.into()));
                    }
                }
            }
        }
    }
    id
}

/// Sets installed component `installed`'s value of parameter `name` (ECT-017): a literal or
/// a formula with `=`, taken by the instances made from it before their class's default;
/// empty text removes it.
pub fn set_installed_value(
    doc: &Document,
    installed: ObjectId,
    name: &str,
    text: &str,
) -> Result<Change, String> {
    if text.trim().is_empty() {
        return named_child(doc, installed, VALUE_CLASS, name)
            .map(|o| Change::Remove(o.id))
            .ok_or_else(|| format!("No value of {name} is set"));
    }
    let i = doc
        .get(installed)
        .filter(|o| o.class == INSTALLED_CLASS)
        .ok_or("No such installed component")?;
    let c = class_named(doc, i.text(OF_KEY)).ok_or("The installed component's class is gone")?;
    let p = parameters(doc, c)
        .into_iter()
        .find(|p| cm::name(p) == name)
        .ok_or_else(|| format!("{} has no parameter {name}", cm::name(c)))?;
    if crate::config_formula::is_formula(text) {
        crate::config_formula::parse(text)?;
    } else {
        parse_literal(doc, &param_type(doc, p), text)?;
    }
    let v = Value::Text(text.trim().into());
    Ok(match named_child(doc, installed, VALUE_CLASS, name) {
        Some(o) => Change::set(o.id, FORMULA_KEY, v),
        None => {
            let mut o = new_named(VALUE_CLASS, installed, name);
            o.props.insert_raw(FORMULA_KEY, 0, v);
            Change::Insert(o)
        }
    })
}

/// The value formula instance `instance` took from its installed component for parameter
/// `name` (ECT-017), if any.
pub fn override_of<'d>(doc: &'d Document, instance: ObjectId, name: &str) -> Option<&'d str> {
    named_child(doc, instance, VALUE_CLASS, name)
        .map(|v| v.text(FORMULA_KEY))
        .filter(|f| !f.is_empty())
}

/// Marks placeholder `id` an extension point or not and sets its selection formula
/// (ECM-024).
pub fn set_placeholder_options(
    doc: &Document,
    id: ObjectId,
    extension: bool,
    selection: &str,
) -> Result<Vec<Change>, String> {
    doc.get(id)
        .filter(|o| o.class == PLACEHOLDER_CLASS)
        .ok_or("No such placeholder")?;
    if !selection.trim().is_empty() {
        crate::config_formula::parse(selection)?;
    }
    Ok(vec![
        Change::set(id, EXTENSION_KEY, Value::Bool(extension)),
        Change::set(id, SELECTION_KEY, Value::Text(selection.trim().into())),
    ])
}

/// Class `c`'s placeholders, its own and inherited, in definition order (ECS-017): the
/// farthest superclass's first, each class's in the order they were added; a placeholder
/// redefined further down keeps the place of the one it overrides.
pub fn placeholders<'d>(doc: &'d Document, c: &'d Object) -> Vec<&'d Object> {
    let by_name = effective(doc, c, PLACEHOLDER_CLASS);
    let mut chain: Vec<&Object> = ancestors(doc, c);
    chain.reverse();
    chain.extend(
        ancestors(doc, c)
            .iter()
            .flat_map(|a| interfaces(a))
            .filter_map(|i| class_named(doc, i)),
    );
    let mut out: Vec<&Object> = Vec::new();
    for a in chain {
        for o in doc.children(a.id).filter(|o| o.class == PLACEHOLDER_CLASS) {
            // The definition that wins (nearest) stands where its name first appeared.
            let Some(winner) = by_name.iter().find(|w| cm::name(w) == cm::name(o)) else {
                continue;
            };
            if !out.iter().any(|x| cm::name(x) == cm::name(o)) {
                out.push(winner);
            }
        }
    }
    out
}

/// The components placeholder `name` of `owner` holds, in their order (ECS-013, ECS-024):
/// by position, then in creation order.
pub fn held<'d>(doc: &'d Document, owner: ObjectId, name: &str) -> Vec<&'d Object> {
    let mut v: Vec<&Object> = doc
        .children(owner)
        .filter(|o| o.class == INSTANCE_CLASS && o.text(PLACEHOLDER_KEY) == name)
        .collect();
    // `children` yields creation order, so a stable sort keeps it among equal positions.
    v.sort_by_key(|o| {
        o.get(POSITION_KEY)
            .and_then(Value::as_int)
            .unwrap_or(i64::MAX)
    });
    v
}

/// The changes removing instance `id` with everything below it.
pub fn remove_instance(doc: &Document, id: ObjectId) -> Vec<Change> {
    let mut out = Vec::new();
    for k in doc.children(id) {
        out.extend(remove_instance(doc, k.id));
    }
    out.push(Change::Remove(id));
    out
}

/// Sets the disabler formula of installed component or instance `id` (ECC-006).
pub fn set_disabler(doc: &Document, id: ObjectId, formula: &str) -> Result<Change, String> {
    doc.get(id)
        .filter(|o| o.class == INSTALLED_CLASS || o.class == INSTANCE_CLASS)
        .ok_or("Disablers belong to nested components")?;
    if !formula.trim().is_empty() {
        crate::config_formula::parse(formula)?;
    }
    Ok(Change::set(
        id,
        DISABLER_KEY,
        Value::Text(formula.trim().into()),
    ))
}

/// The instance `id` lies in, if its parent is one (`mc`).
pub fn parent_component(doc: &Document, id: ObjectId) -> Option<ObjectId> {
    doc.get(doc.get(id)?.parent?)
        .filter(|o| o.class == INSTANCE_CLASS)
        .map(|o| o.id)
}

/// Whether instance `id` has a parameter `name`.
pub fn has_parameter(doc: &Document, id: ObjectId, name: &str) -> bool {
    doc.get(id)
        .and_then(|i| class_of(doc, i))
        .is_some_and(|c| parameters(doc, c).iter().any(|p| cm::name(p) == name))
}

/// Whether instance `id` is enabled (ECC-006): its disabler, evaluated with `this` the
/// instance and `mc` its parent, is not true. A disabler that fails counts as enabled and
/// its error is returned with it (ADR-0174: the maximum principle).
pub fn is_enabled(doc: &Document, id: ObjectId) -> (bool, Option<String>) {
    // ECM-023: a project with the explicit variant update reads the state it stored.
    if crate::config_project::is_static(doc, id) {
        let off = doc
            .get(id)
            .and_then(|o| o.get(crate::config_project::OFF_KEY))
            .and_then(Value::as_bool)
            == Some(true);
        return (!off, None);
    }
    disabler_result(doc, id)
}

thread_local! {
    /// The instances whose activation formula this thread is evaluating, outermost first.
    static DECIDING: std::cell::RefCell<Vec<ObjectId>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// An entry of [`DECIDING`], taken back when dropped.
struct Deciding;

impl Deciding {
    /// None when `id` is being decided already.
    fn start(id: ObjectId) -> Option<Deciding> {
        DECIDING.with_borrow_mut(|d| {
            (!d.contains(&id)).then(|| {
                d.push(id);
                Deciding
            })
        })
    }
}

impl Drop for Deciding {
    fn drop(&mut self) {
        DECIDING.with_borrow_mut(|d| {
            d.pop();
        });
    }
}

/// Instance `id`'s activation formula evaluated now (ECC-006, ECA-048): a disabler (enabled
/// unless it gives true), or, with the model variable of positive logic, an enabler (enabled
/// when it gives true). Null or no formula is enabled either way.
/// A formula that counts the components around `id` (ECT-025: a second page only for more
/// than eight sensors) comes back to `id` itself: there it counts as enabled.
pub fn disabler_result(doc: &Document, id: ObjectId) -> (bool, Option<String>) {
    let Some(o) = doc.get(id) else {
        return (false, None);
    };
    let f = o.text(DISABLER_KEY);
    if f.trim().is_empty() {
        return (true, None);
    }
    let Some(_deciding) = Deciding::start(id) else {
        return (true, Some("The formula depends on its own result".into()));
    };
    let positive =
        crate::config_model_vars::flag(doc, crate::config_model_vars::POSITIVE_LOGIC_KEY);
    match crate::config_formula::evaluate(doc, id, f) {
        Ok(Datum::Bool(b)) => (b == positive, None),
        Ok(Datum::Null) => (true, None),
        Ok(other) => (
            true,
            Some(format!(
                "The disabler gives a {}, not a Boolean",
                crate::config_formula::type_name(&other)
            )),
        ),
        Err(e) => (true, Some(e)),
    }
}

/// The project structure below `root` (ECC-006): its enabled instances, depth first, a
/// disabled one left out with everything below it.
pub fn structure(doc: &Document, root: ObjectId) -> Vec<ObjectId> {
    let mut out = Vec::new();
    let mut kids: Vec<&Object> = doc
        .children(root)
        .filter(|o| o.class == INSTANCE_CLASS)
        .collect();
    kids.sort_by(|a, b| cm::name(a).cmp(cm::name(b)));
    for k in kids {
        if is_enabled(doc, k.id).0 {
            out.push(k.id);
            out.extend(structure(doc, k.id));
        }
    }
    out
}

/// Instantiates class `of` as `name` under `parent` (a project's or unit's mechatronic root,
/// or an instance), into placeholder `placeholder` of the parent when given (ECC-007,
/// ECC-008, ECF-001).
pub fn instantiate(
    doc: &Document,
    parent: ObjectId,
    of: &str,
    name: &str,
    placeholder: Option<&str>,
) -> Result<(ObjectId, Vec<Change>), String> {
    let p = doc.get(parent).ok_or("No such parent")?;
    let c = class_named(doc, of).ok_or_else(|| format!("There is no class {of}"))?;
    if c.get(INTERFACE_KEY).and_then(Value::as_bool) == Some(true) {
        return Err(format!("{of} is an interface and has no instances"));
    }
    if !instantiable(c) {
        return Err(format!(
            "{of} is abstract; instantiate one of its subclasses"
        ));
    }
    // ECC-009: a project sees only the libraries it imports.
    if !cm::visible(doc, parent, c.id) {
        return Err(format!(
            "{of} lies in a library this project does not import"
        ));
    }
    let parent_class = match p.class.as_str() {
        cm::MECHATRONIC_CLASS => None,
        INSTANCE_CLASS => Some(class_of(doc, p).ok_or("The parent's class is gone")?),
        _ => return Err("Components go onto a mechatronic root or into a component".into()),
    };
    let name = name.trim();
    cm::check_name(name)?;
    if named_child(doc, parent, INSTANCE_CLASS, name).is_some() {
        return Err(format!("There is a component {name} here already"));
    }
    match placeholder {
        Some(ph) => {
            let pc = parent_class.ok_or("The configuration root has no placeholders")?;
            let slot = effective(doc, pc, PLACEHOLDER_CLASS)
                .into_iter()
                .find(|o| cm::name(o) == ph)
                .ok_or_else(|| format!("{} has no placeholder {ph}", cm::name(pc)))?;
            let ty = slot.text(TYPE_KEY);
            if !is_a(doc, c, ty) {
                return Err(format!("{ph} takes components of type {ty}, not {of}"));
            }
            let (_, max) = bounds(slot.text(MULTIPLICITY_KEY)).unwrap_or((0, None));
            let used = held(doc, parent, ph).len();
            if max.is_some_and(|m| used >= m) {
                return Err(format!(
                    "{ph} holds at most {} component(s)",
                    max.unwrap_or(0)
                ));
            }
        }
        None => permits(doc, parent_class, c)?,
    }
    let mut out = Vec::new();
    let id = instance_tree(doc, parent, c, name, &mut out);
    if let (Some(ph), Some(Change::Insert(o))) = (placeholder, out.first_mut()) {
        o.props
            .insert_raw(PLACEHOLDER_KEY, 0, Value::Text(ph.into()));
    }
    Ok((id, out))
}

fn parameter<'d>(
    doc: &'d Document,
    instance: &'d Object,
    name: &str,
) -> Result<&'d Object, String> {
    let c = class_of(doc, instance).ok_or("The component's class is gone")?;
    parameters(doc, c)
        .into_iter()
        .find(|p| cm::name(p) == name)
        .ok_or_else(|| format!("{} has no parameter {name}", cm::name(c)))
}

/// Sets instance `instance`'s parameter `name` to `d` (ECF-001), checked against its type.
pub fn set_value(
    doc: &Document,
    instance: ObjectId,
    name: &str,
    d: &Datum,
) -> Result<Change, String> {
    let i = doc
        .get(instance)
        .filter(|o| o.class == INSTANCE_CLASS)
        .ok_or("Values are set on components of a project")?;
    let p = parameter(doc, i, name)?;
    let ty = param_type(doc, p);
    if !accepts(doc, &ty, d) {
        return Err(format!("{name} takes a {ty}"));
    }
    // ECM-012: selection values restrict what may be set.
    let allowed = crate::config_param_def::selection(doc, p);
    if !allowed.is_empty() && *d != Datum::Null && !allowed.contains(d) {
        return Err(format!("{name} takes one of its selection values"));
    }
    let text = Value::Text(d.to_json());
    Ok(match named_child(doc, instance, VALUE_CLASS, name) {
        Some(v) => Change::set(v.id, DATUM_KEY, text),
        None => {
            let mut v = new_named(VALUE_CLASS, instance, name);
            v.props.insert_raw(DATUM_KEY, 0, text);
            Change::Insert(v)
        }
    })
}

/// The declared type and formula text of instance `instance`'s parameter `name` (ECF-002):
/// those of the most derived class defining it.
pub fn formula_of(
    doc: &Document,
    instance: ObjectId,
    name: &str,
) -> Result<(String, String), String> {
    let i = doc
        .get(instance)
        .filter(|o| o.class == INSTANCE_CLASS)
        .ok_or("No such component")?;
    let p = parameter(doc, i, name)?;
    Ok((param_type(doc, p), p.text(FORMULA_KEY).to_string()))
}

/// Instance `instance`'s own value of parameter `name`, if one was set.
pub fn stored_value(
    doc: &Document,
    instance: ObjectId,
    name: &str,
) -> Option<Result<Datum, String>> {
    named_child(doc, instance, VALUE_CLASS, name)
        .filter(|v| !v.text(DATUM_KEY).is_empty())
        .map(|v| {
            Datum::from_json(v.text(DATUM_KEY))
                .ok_or_else(|| format!("{name} holds a damaged value"))
        })
}

/// Instance `instance`'s parameter `name` (ECF-002, ECC-005): its own value, else the
/// formula of the most derived class defining it, evaluated (ADR-0174).
pub fn value(doc: &Document, instance: ObjectId, name: &str) -> Result<Datum, String> {
    crate::config_formula::Context::new(doc).parameter(instance, name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_installed_component_is_replaced_and_its_inherited_values_set_anew() {
        // ECM-008. L.Box installs motor M (Power 5, Speed 7).
        let mut doc = Document::new();
        doc.insert(cm::new_model());
        let (lib, cs) =
            cm::add_assembly(&doc, cm::AssemblyKind::Library, "L", &["Base".into()]).unwrap();
        crate::command::apply_raw(&mut doc, cs);
        let class = |doc: &mut Document, n: &str, sup: &str, ps: &[&str]| {
            let (id, c) = add_class(doc, lib, n, sup, &[]).unwrap();
            crate::command::apply_raw(doc, vec![c]);
            for p in ps {
                let (_, c) = add_parameter(doc, id, p, "Integer", "", "1").unwrap();
                crate::command::apply_raw(doc, vec![c]);
            }
            id
        };
        class(&mut doc, "Motor", MECHATRONIC, &["Power", "Speed"]);
        class(&mut doc, "Pump", MECHATRONIC, &["Power"]);
        let outer = class(&mut doc, "Box", MECHATRONIC, &[]);
        let levels = set_levels(outer, &["Motor".into(), "Pump".into()], true);
        crate::command::apply_raw(&mut doc, levels);
        let (m, c) = add_installed(&doc, outer, "M", "L.Motor").unwrap();
        crate::command::apply_raw(&mut doc, vec![c]);
        for (n, v) in [("Power", "5"), ("Speed", "7")] {
            let c = set_installed_value(&doc, m, n, v).unwrap();
            crate::command::apply_raw(&mut doc, vec![c]);
        }
        let sub = class(&mut doc, "Big", "L.Box", &[]);
        let made = |doc: &Document, of: &str| {
            let mut out = Vec::new();
            instance_tree(doc, lib, class_named(doc, of).unwrap(), "X", &mut out);
            let mut v: Vec<(String, String)> = out
                .iter()
                .filter_map(|c| match c {
                    Change::Insert(o) if o.class == VALUE_CLASS => {
                        Some((cm::name(o).to_string(), o.text(FORMULA_KEY).to_string()))
                    }
                    _ => None,
                })
                .collect();
            v.sort();
            v
        };
        // The subclass sets one value; the other stays the superclass's, also once that
        // changes.
        let (own, c) = add_installed(&doc, sub, "M", "L.Motor").unwrap();
        crate::command::apply_raw(&mut doc, vec![c]);
        let c = set_installed_value(&doc, own, "Power", "9").unwrap();
        crate::command::apply_raw(&mut doc, vec![c]);
        let c = set_installed_value(&doc, m, "Speed", "8").unwrap();
        crate::command::apply_raw(&mut doc, vec![c]);
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(
            made(&doc, "L.Big"),
            [pair("Power", "9"), pair("Speed", "8")]
        );
        assert_eq!(
            made(&doc, "L.Box"),
            [pair("Power", "5"), pair("Speed", "8")]
        );
        assert_eq!(overridden(&doc, doc.get(own).unwrap()).unwrap().id, m);
        assert!(overridden(&doc, doc.get(m).unwrap()).is_none());
        // Another class in its place: what it has as well stays.
        let cs = replace_installed(&doc, m, "L.Pump").unwrap();
        crate::command::apply_raw(&mut doc, cs);
        assert_eq!(made(&doc, "L.Box"), [pair("Power", "5")]);
        assert!(replace_installed(&doc, m, "L.None").is_err());
        assert!(name_problem(&doc, outer, INSTALLED_CLASS, "M", None).is_some());
        assert!(name_problem(&doc, outer, INSTALLED_CLASS, "M", Some(m)).is_none());
        assert!(name_problem(&doc, outer, INSTALLED_CLASS, "1M", Some(m)).is_some());
    }
    use crate::command::apply_raw;
    use crate::config_model::AssemblyKind;

    struct M {
        doc: Document,
        lib: ObjectId,
    }

    impl M {
        fn new() -> M {
            let mut doc = Document::new();
            doc.insert(cm::new_model());
            let (lib, cs) =
                cm::add_assembly(&doc, AssemblyKind::Library, "L", &["Base".into()]).unwrap();
            apply_raw(&mut doc, cs);
            M { doc, lib }
        }

        fn class(&mut self, name: &str, sup: &str) -> ObjectId {
            let (id, c) = add_class(&self.doc, self.lib, name, sup, &[]).unwrap();
            apply_raw(&mut self.doc, vec![c]);
            id
        }

        fn param(&mut self, c: ObjectId, name: &str, ty: &str, f: &str) -> ObjectId {
            let (id, ch) = add_parameter(&self.doc, c, name, ty, "a comment", f).unwrap();
            apply_raw(&mut self.doc, vec![ch]);
            id
        }

        fn apply(&mut self, cs: Vec<Change>) {
            apply_raw(&mut self.doc, cs);
        }

        fn project(&mut self) -> ObjectId {
            let (p, cs) =
                cm::add_assembly(&self.doc, AssemblyKind::Project, "P", &["L".into()]).unwrap();
            apply_raw(&mut self.doc, cs);
            cm::mechatronic_root_of(&self.doc, p).unwrap()
        }
    }

    fn names(os: &[&Object]) -> Vec<String> {
        os.iter().map(|o| cm::name(o).to_string()).collect()
    }

    #[test]
    fn a_renamed_superclass_parameter_is_renamed_in_derived_classes() {
        // ECC-002 AC, ECC-003 AC.
        let mut m = M::new();
        let motor = m.class("Motor", MECHATRONIC);
        let power = m.param(motor, "Power", "Real", "1.5");
        let a = m.class("AcMotor", "L.Motor");
        let b = m.class("DcMotor", "L.Motor");
        m.param(a, "Phases", "Integer", "3");
        let cs = rename(&m.doc, power, "RatedPower").unwrap();
        m.apply(cs);
        for k in [a, b] {
            let ps = parameters(&m.doc, m.doc.get(k).unwrap());
            assert!(names(&ps).contains(&"RatedPower".to_string()));
        }
        assert_eq!(parameters(&m.doc, m.doc.get(b).unwrap()).len(), 1);
        // Four typed parameters with comments read back typed.
        let t = m.class("Typed", MECHATRONIC);
        for (n, ty, f) in [
            ("B", "Boolean", "true"),
            ("I", "Integer", "7"),
            ("R", "Real", "2.5"),
            ("S", "String", "abc"),
        ] {
            m.param(t, n, ty, f);
        }
        let ps = parameters(&m.doc, m.doc.get(t).unwrap());
        let tys: Vec<&str> = ps.iter().map(|p| p.text(TYPE_KEY)).collect();
        assert_eq!(tys, ["Boolean", "Integer", "Real", "String"]);
        assert!(ps.iter().all(|p| p.text(cm::COMMENT_KEY) == "a comment"));
        assert!(add_parameter(&m.doc, t, "X", "Integer", "", "abc").is_err());
        assert!(add_parameter(&m.doc, t, "Y", "Nope", "", "").is_err());
        // Cycles are refused.
        assert!(set_superclass(&m.doc, motor, "L.AcMotor").is_err());
    }

    #[test]
    fn levels_restrict_nesting_in_libraries_and_projects() {
        // ECC-008 AC, ECT-011 AC.
        let mut m = M::new();
        let machine = m.class("Machine", MECHATRONIC);
        let group = m.class("FunctionGroup", MECHATRONIC);
        let function = m.class("Function", MECHATRONIC);
        m.class("Sensor", MECHATRONIC);
        m.apply(set_levels(machine, &["FunctionGroup".into()], true));
        m.apply(set_levels(group, &["Function".into()], false));
        m.apply(set_levels(
            function,
            &["Function".into(), "Sensor".into()],
            false,
        ));
        m.class("ProximitySensor", "L.Sensor");
        // ECT-011: a sensor into a function group definition is refused, also through a
        // derived class.
        let fg = m.class("Conveying", "L.FunctionGroup");
        assert!(add_installed(&m.doc, fg, "S1", "L.ProximitySensor").is_err());
        let (_, c) = add_installed(&m.doc, fg, "F1", "L.Function").unwrap();
        m.apply(vec![c]);
        let root = m.project();
        // Only top levels go onto the root.
        assert!(instantiate(&m.doc, root, "L.Conveying", "G", None).is_err());
        let (mach, cs) = instantiate(&m.doc, root, "L.Machine", "M1", None).unwrap();
        m.apply(cs);
        // ECC-008 AC: a function directly under a machine is refused with a message.
        let err = instantiate(&m.doc, mach, "L.Function", "F", None).unwrap_err();
        assert!(err.contains("Machine cannot contain a Function"), "{err}");
        let (g, cs) = instantiate(&m.doc, mach, "L.Conveying", "G1", None).unwrap();
        m.apply(cs);
        // The installed function came along.
        assert_eq!(names(&m.doc.children(g).collect::<Vec<_>>()), ["F1"]);
        let f1 = m.doc.children(g).next().unwrap().id;
        let (_, cs) = instantiate(&m.doc, f1, "L.ProximitySensor", "B1", None).unwrap();
        m.apply(cs);
    }

    #[test]
    fn formulas_derive_values_disable_components_and_report_recursion() {
        // ECC-005 AC, ECC-006 AC, ECF-007 AC.
        let mut m = M::new();
        let parent = m.class("Parent", MECHATRONIC);
        m.apply(set_levels(parent, &["Child".into()], true));
        m.param(parent, "B", "Integer", "2");
        m.param(parent, "withoutPLC", "Boolean", "false");
        let child = m.class("Child", MECHATRONIC);
        m.param(child, "A", "Integer", "3");
        m.param(child, "Sum", "Integer", "=$A+mc.$B");
        let (plc, c) = add_installed(&m.doc, parent, "Plc", "L.Child").unwrap();
        m.apply(vec![c]);
        let c = set_disabler(&m.doc, plc, "=mc.$withoutPLC").unwrap();
        m.apply(vec![c]);
        let (_, c) = add_installed(&m.doc, parent, "Other", "L.Child").unwrap();
        m.apply(vec![c]);
        let root = m.project();
        let (p, cs) = instantiate(&m.doc, root, "L.Parent", "P", None).unwrap();
        m.apply(cs);
        let kid = |m: &M, n: &str| m.doc.children(p).find(|o| cm::name(o) == n).unwrap().id;
        let other = kid(&m, "Other");
        // ECC-005: 3 + 2, then following a change of B.
        assert_eq!(value(&m.doc, other, "Sum").unwrap(), Datum::Int(5));
        let c = set_value(&m.doc, p, "B", &Datum::Int(10)).unwrap();
        m.apply(vec![c]);
        assert_eq!(value(&m.doc, other, "Sum").unwrap(), Datum::Int(13));
        // ECC-006: the PLC component leaves the structure while withoutPLC is true.
        assert!(structure(&m.doc, root).contains(&kid(&m, "Plc")));
        let c = set_value(&m.doc, p, "withoutPLC", &Datum::Bool(true)).unwrap();
        m.apply(vec![c]);
        let s = structure(&m.doc, root);
        assert!(!s.contains(&kid(&m, "Plc")));
        assert!(s.contains(&other) && s.contains(&p));
        // ECA-048 AC: with positive logic the same result (true) enables it, false disables.
        let vars = std::collections::BTreeMap::from([(
            crate::config_model_vars::POSITIVE_LOGIC_KEY.to_string(),
            "true".to_string(),
        )]);
        let cs = crate::config_model_vars::set(&m.doc, &vars).unwrap();
        m.apply(cs);
        assert!(structure(&m.doc, root).contains(&kid(&m, "Plc")));
        let c = set_value(&m.doc, p, "withoutPLC", &Datum::Bool(false)).unwrap();
        m.apply(vec![c]);
        assert!(!structure(&m.doc, root).contains(&kid(&m, "Plc")));
        // ECF-007: Result = A * B, B = Result > 21 ? 3 : 4: both report the cycle.
        let cyc = m.class("Cyc", MECHATRONIC);
        m.apply(set_levels(cyc, &[], true));
        m.param(cyc, "A", "Integer", "7");
        m.param(cyc, "Result", "Integer", "=$A * $B");
        m.param(cyc, "B", "Integer", "=$Result > 21 ? 3 : 4");
        let (k, cs) = instantiate(&m.doc, root, "L.Cyc", "K", None).unwrap();
        m.apply(cs);
        for n in ["Result", "B"] {
            let e = value(&m.doc, k, n).unwrap_err();
            assert!(e.starts_with("Recursion:"), "{e}");
            assert!(e.contains("K.Result") && e.contains("K.B"), "{e}");
        }
        assert_eq!(value(&m.doc, k, "A").unwrap(), Datum::Int(7));
        // A formula of the wrong type, and a broken one, are errors on the parameter.
        m.param(cyc, "Wrong", "Integer", "='text'");
        assert!(value(&m.doc, k, "Wrong").is_err());
        assert!(add_parameter(&m.doc, cyc, "Broken", "Integer", "", "=1 +").is_err());
    }

    #[test]
    fn a_disabler_may_count_the_components_around_it() {
        // ECC-006, ECT-025: the formula meets its own component, which then counts.
        let mut m = M::new();
        let parent = m.class("Parent", MECHATRONIC);
        m.apply(set_levels(parent, &["Child".into()], true));
        m.class("Child", MECHATRONIC);
        for n in ["A", "B"] {
            let (i, c) = add_installed(&m.doc, parent, n, "L.Child").unwrap();
            m.apply(vec![c]);
            // Two of them always: B counts itself, and A by A's own count.
            let limit = if n == "A" { 5 } else { 1 };
            let c = set_disabler(&m.doc, i, &format!("=mc.rmos.size > {limit}")).unwrap();
            m.apply(vec![c]);
        }
        let root = m.project();
        let (p, cs) = instantiate(&m.doc, root, "L.Parent", "P", None).unwrap();
        m.apply(cs);
        let kid = |n: &str| m.doc.children(p).find(|o| cm::name(o) == n).unwrap().id;
        assert_eq!(is_enabled(&m.doc, kid("A")), (true, None));
        assert_eq!(is_enabled(&m.doc, kid("B")), (false, None));
    }

    #[test]
    fn placeholders_check_type_and_multiplicity() {
        // ECC-007 AC.
        let mut m = M::new();
        let host = m.class("Host", MECHATRONIC);
        m.apply(set_levels(host, &[], true));
        m.class("Drive", MECHATRONIC);
        m.class("Servo", "L.Drive");
        m.class("Lamp", MECHATRONIC);
        let (_, c) = add_placeholder(&m.doc, host, "DriveSlot", "L.Drive", "0..1").unwrap();
        m.apply(vec![c]);
        assert!(add_placeholder(&m.doc, host, "Bad", "L.Drive", "2..1").is_err());
        let root = m.project();
        let (h, cs) = instantiate(&m.doc, root, "L.Host", "H", None).unwrap();
        m.apply(cs);
        assert!(instantiate(&m.doc, h, "L.Lamp", "X", Some("DriveSlot")).is_err());
        let (_, cs) = instantiate(&m.doc, h, "L.Servo", "D1", Some("DriveSlot")).unwrap();
        m.apply(cs);
        let err = instantiate(&m.doc, h, "L.Servo", "D2", Some("DriveSlot")).unwrap_err();
        assert!(err.contains("at most 1"), "{err}");
    }

    #[test]
    fn typed_values_and_overridden_formulas() {
        // ECF-001 AC, ECF-002 AC.
        let mut m = M::new();
        let parent = m.class("Box", MECHATRONIC);
        m.apply(set_levels(parent, &["Box".into()], true));
        m.param(parent, "Size", "Integer", "5");
        let child = m.class("BigBox", "L.Box");
        m.param(child, "Size", "Integer", "7");
        for (n, ty) in [
            ("Count", "Integer"),
            ("Label", "String"),
            ("Items", "List"),
            ("Peer", "L.Box"),
        ] {
            m.param(parent, n, ty, "");
        }
        let root = m.project();
        let (b, cs) = instantiate(&m.doc, root, "L.Box", "B", None).unwrap();
        m.apply(cs);
        let (bb, cs) = instantiate(&m.doc, root, "L.BigBox", "BB", None).unwrap();
        m.apply(cs);
        assert_eq!(value(&m.doc, b, "Size").unwrap(), Datum::Int(5));
        assert_eq!(value(&m.doc, bb, "Size").unwrap(), Datum::Int(7));
        assert_eq!(value(&m.doc, b, "Count").unwrap(), Datum::Null);
        // Each of the four parameters takes its type and refuses others.
        let ok = [
            ("Count", Datum::Int(3)),
            ("Label", Datum::Str("x".into())),
            ("Items", Datum::List(vec![Datum::Int(1)])),
            ("Peer", Datum::Component(bb)),
        ];
        for (n, d) in &ok {
            let c = set_value(&m.doc, b, n, d).unwrap();
            m.apply(vec![c]);
            assert_eq!(value(&m.doc, b, n).unwrap(), *d);
        }
        for (n, d) in [
            ("Count", Datum::Str("3".into())),
            ("Label", Datum::Int(1)),
            ("Items", Datum::Bool(true)),
            ("Peer", Datum::Int(1)),
            ("Peer", Datum::Component(root)),
        ] {
            assert!(set_value(&m.doc, b, n, &d).is_err(), "{n} {d:?}");
        }
        assert!(set_value(&m.doc, b, "Nope", &Datum::Int(1)).is_err());
    }
}
