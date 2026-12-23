//! Changing the project structure from scripts (T11.52, ADR-0181; spec ECS-014, ECS-019 to
//! ECS-025): deleting placeholder-placed components, the instantiation semantics behind the
//! eight `instantiate` overloads, copying and moving components, and reordering and sorting
//! the components of a placeholder. Every operation returns changes for the caller's unit of
//! work; failures carry the kind a script tells apart.

use std::cmp::Ordering;
use std::fmt;

use crate::command::{Change, apply_raw};
use crate::config_component::{self as cc, Datum};
use crate::config_extension as ce;
use crate::config_formula as cf;
use crate::config_model as cm;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// What went wrong, as a script tells it apart (ECS-020): the text of a failure starts with
/// [`Failure::exception`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// No placeholder of the target takes the class (or none was named and none fits).
    NoMatchingPlaceholder,
    /// The named or given placeholder does not take the class.
    PlaceholderNotMatching,
    /// The target has no placeholder of that name.
    PlaceholderNotExisting,
    /// The placeholder's type has no instantiable class (overload 7).
    NoInstantiableClass,
    /// The placeholder's type has several instantiable classes (overload 7).
    MultipleClassesPossible,
    /// An explicit name is taken and was not to be made unique (overload 8).
    NameNotUnique,
    /// A component that is part of its parent's class, not placed on a placeholder (ECS-014).
    NotPlaceholderPlaced,
    /// Reorder indices outside the placeholder's components (ECS-024).
    IndexOutOfBounds,
    /// A formula failed (ECS-025).
    Evaluation,
    /// Anything else the model's rules refuse (an unknown class, a level rule).
    Model,
}

impl Failure {
    /// The name a script sees at the start of the failure's text.
    pub fn exception(self) -> &'static str {
        match self {
            Failure::NoMatchingPlaceholder => "NoMatchingPlaceholderException",
            Failure::PlaceholderNotMatching => "PlaceholderNotMatchingException",
            Failure::PlaceholderNotExisting => "PlaceholderNotExistingException",
            Failure::NoInstantiableClass => "NoInstantiableClassException",
            Failure::MultipleClassesPossible => "MultipleClassesPossibleException",
            Failure::NameNotUnique => "NameNotUniqueException",
            Failure::NotPlaceholderPlaced => "NotPlaceholderPlacedException",
            Failure::IndexOutOfBounds => "IndexOutOfBoundsException",
            Failure::Evaluation => "EvaluationException",
            Failure::Model => "ModelException",
        }
    }
}

/// A failed operation: its kind and what happened.
#[derive(Debug, Clone, PartialEq)]
pub struct Error {
    pub kind: Failure,
    pub message: String,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.kind.exception(), self.message)
    }
}

impl From<Error> for String {
    fn from(e: Error) -> Self {
        e.to_string()
    }
}

fn fail<T>(kind: Failure, message: impl Into<String>) -> Result<T, Error> {
    Err(Error {
        kind,
        message: message.into(),
    })
}

fn model(message: String) -> Error {
    Error {
        kind: Failure::Model,
        message,
    }
}

/// One instantiation (ECS-019, ECS-020).
#[derive(Debug, Clone, Copy, Default)]
pub struct Instantiation<'a> {
    /// The class by absolute name; none takes it from the placeholder's type (overload 7).
    pub class: Option<&'a str>,
    /// The instance's name; none chooses a unique one after the class.
    pub name: Option<&'a str>,
    /// Whether the new instance's extension points are filled at once.
    pub extensions: bool,
    /// The placeholder of the target by name; none searches the last fitting one.
    pub placeholder: Option<&'a str>,
    /// Whether a taken explicit name is made unique by appending a number (overload 8).
    pub unique: bool,
}

/// A created instance, the changes creating it and what filling its extension points
/// reported.
#[derive(Debug)]
pub struct Placed {
    pub id: ObjectId,
    pub changes: Vec<Change>,
    pub messages: Vec<String>,
}

/// Where new components go: a mechatronic root (directly) or a component (onto one of its
/// placeholders).
enum Parent<'d> {
    Root(ObjectId),
    Component(&'d Object, &'d Object),
}

/// The parent `target` names: a project, a mechatronic root or a project component.
fn parent(doc: &Document, target: ObjectId) -> Result<Parent<'_>, Error> {
    let o = doc
        .get(target)
        .ok_or_else(|| model("The target is gone".into()))?;
    match o.class.as_str() {
        cm::MECHATRONIC_CLASS => Ok(Parent::Root(o.id)),
        cm::ASSEMBLY_CLASS => cm::mechatronic_root_of(doc, o.id)
            .map(Parent::Root)
            .ok_or_else(|| model(format!("{} has no mechatronic root", cm::name(o)))),
        cc::INSTANCE_CLASS => {
            let class = cc::class_named(doc, o.text(cc::OF_KEY))
                .ok_or_else(|| model(format!("The class of {} is gone", cm::name(o))))?;
            Ok(Parent::Component(o, class))
        }
        _ => Err(model(
            "Components are placed on a project, its root or a component".into(),
        )),
    }
}

/// Whether placeholder `ph` takes instances of `class`.
fn fits(doc: &Document, ph: &Object, class: &Object) -> bool {
    cc::is_a(doc, class, ph.text(cc::TYPE_KEY))
}

/// Whether placeholder `ph` of `owner` has room for one more, `except` not counted.
fn room(doc: &Document, owner: ObjectId, ph: &Object, except: Option<ObjectId>) -> bool {
    let held = cc::held(doc, owner, cm::name(ph))
        .into_iter()
        .filter(|o| Some(o.id) != except)
        .count();
    match cc::bounds(ph.text(cc::MULTIPLICITY_KEY)) {
        Some((_, Some(max))) => held < max,
        _ => true,
    }
}

/// The last placeholder of `owner_class` taking `class` with room left (ECS-019: searched
/// from the last one backwards).
fn search<'d>(
    doc: &'d Document,
    owner: ObjectId,
    owner_class: &'d Object,
    class: &Object,
    except: Option<ObjectId>,
) -> Option<&'d Object> {
    cc::placeholders(doc, owner_class)
        .into_iter()
        .rev()
        .find(|p| fits(doc, p, class) && room(doc, owner, p, except))
}

/// Placeholder `name` of `owner_class`.
fn named<'d>(doc: &'d Document, owner_class: &'d Object, name: &str) -> Result<&'d Object, Error> {
    cc::placeholders(doc, owner_class)
        .into_iter()
        .find(|p| cm::name(p) == name)
        .map_or_else(
            || {
                fail(
                    Failure::PlaceholderNotExisting,
                    format!("{} has no placeholder {name}", cm::name(owner_class)),
                )
            },
            Ok,
        )
}

/// Whether `parent` has a component named `name` other than `except`.
fn taken(doc: &Document, parent: ObjectId, name: &str, except: Option<ObjectId>) -> bool {
    doc.children(parent)
        .any(|o| o.class == cc::INSTANCE_CLASS && cm::name(o) == name && Some(o.id) != except)
}

/// `base` if free under `parent`, else with 2, 3, … appended (ECS-019: `Move`, `Move2`,
/// `Move3`; ECS-020: an explicit `Move2` made unique becomes `Move22`).
pub fn appended_name(doc: &Document, parent: ObjectId, base: &str) -> String {
    if !taken(doc, parent, base, None) {
        return base.to_string();
    }
    (2..)
        .map(|n| format!("{base}{n}"))
        .find(|n| !taken(doc, parent, n, None))
        .expect("a free name")
}

/// `name` if free under `parent`, else its trailing number incremented, or 2 appended when it
/// has none, until free (ECS-022, ECS-023: `Move` becomes `Move2`, `Move2` becomes `Move3`).
pub fn incremented_name(
    doc: &Document,
    parent: ObjectId,
    name: &str,
    except: Option<ObjectId>,
) -> String {
    if !taken(doc, parent, name, except) {
        return name.to_string();
    }
    let stem = name.trim_end_matches(|c: char| c.is_ascii_digit());
    let start = name[stem.len()..].parse::<u64>().map_or(2, |n| n + 1);
    (start..)
        .map(|n| format!("{stem}{n}"))
        .find(|n| !taken(doc, parent, n, except))
        .expect("a free name")
}

/// The class placeholder `ph` of `owner` takes when none is named (overload 7): its type
/// when that is instantiable, else its type's only instantiable class visible from `owner`.
fn derived_class(doc: &Document, owner: ObjectId, ph: &Object) -> Result<String, Error> {
    let ty = ph.text(cc::TYPE_KEY);
    let candidates = ce::candidate_classes(doc, owner, ph);
    if candidates.iter().any(|c| c == ty) {
        return Ok(ty.to_string());
    }
    match candidates.as_slice() {
        [] => fail(
            Failure::NoInstantiableClass,
            format!("No class can be instantiated for {ty}"),
        ),
        [one] => Ok(one.clone()),
        more => fail(
            Failure::MultipleClassesPossible,
            format!("{ty} has several classes: {}", more.join(", ")),
        ),
    }
}

/// Creates an instance under `target` (ECS-019, ECS-020): onto the named placeholder, else
/// the last fitting one of a component, else directly onto a root; named as asked or after
/// its class; its extension points filled when asked.
pub fn instantiate(
    doc: &Document,
    target: ObjectId,
    req: &Instantiation<'_>,
) -> Result<Placed, Error> {
    let (parent_id, class, placeholder) = match parent(doc, target)? {
        Parent::Root(root) => {
            if let Some(n) = req.placeholder {
                return fail(
                    Failure::PlaceholderNotExisting,
                    format!("The mechatronic root has no placeholder {n}"),
                );
            }
            let class = req.class.ok_or_else(|| Error {
                kind: Failure::NoMatchingPlaceholder,
                message: "A class is needed on the mechatronic root".into(),
            })?;
            (root, class.to_string(), None)
        }
        Parent::Component(owner, owner_class) => match req.placeholder {
            Some(n) => {
                let ph = named(doc, owner_class, n)?;
                let class = match req.class {
                    Some(c) => c.to_string(),
                    None => derived_class(doc, owner.id, ph)?,
                };
                let c = cc::class_named(doc, &class)
                    .ok_or_else(|| model(format!("There is no class {class}")))?;
                if !fits(doc, ph, c) {
                    return fail(
                        Failure::PlaceholderNotMatching,
                        format!("{n} takes {}, not {class}", ph.text(cc::TYPE_KEY)),
                    );
                }
                (owner.id, class, Some(n.to_string()))
            }
            None => {
                let class = req.class.ok_or_else(|| Error {
                    kind: Failure::NoMatchingPlaceholder,
                    message: "Neither a class nor a placeholder is given".into(),
                })?;
                let c = cc::class_named(doc, class)
                    .ok_or_else(|| model(format!("There is no class {class}")))?;
                let ph = search(doc, owner.id, owner_class, c, None).ok_or_else(|| Error {
                    kind: Failure::NoMatchingPlaceholder,
                    message: format!("No placeholder of {} takes {class}", cm::name(owner)),
                })?;
                (owner.id, class.to_string(), Some(cm::name(ph).to_string()))
            }
        },
    };
    let name = match req.name {
        None => appended_name(doc, parent_id, class.rsplit('.').next().unwrap_or(&class)),
        Some(n) if taken(doc, parent_id, n, None) => {
            if !req.unique {
                return fail(
                    Failure::NameNotUnique,
                    format!("There is a component {n} here already"),
                );
            }
            appended_name(doc, parent_id, n)
        }
        Some(n) => n.to_string(),
    };
    let (id, mut changes) =
        cc::instantiate(doc, parent_id, &class, &name, placeholder.as_deref()).map_err(model)?;
    let mut messages = Vec::new();
    if req.extensions {
        let mut work = doc.clone();
        apply_raw(&mut work, changes.clone());
        let u = ce::update(&work, id, None, ce::Levels::All, false).map_err(model)?;
        changes.extend(u.changes);
        messages = u.messages;
    }
    Ok(Placed {
        id,
        changes,
        messages,
    })
}

/// The changes deleting component `id` (ECS-014): only one placed on a placeholder or an
/// extension point; one that is part of its parent's class is refused.
pub fn delete(doc: &Document, id: ObjectId) -> Result<Vec<Change>, Error> {
    let o = doc
        .get(id)
        .filter(|o| o.class == cc::INSTANCE_CLASS)
        .ok_or_else(|| model("Only project components are deleted from a script".into()))?;
    let ph = o.text(cc::PLACEHOLDER_KEY);
    if ph.is_empty() {
        return fail(
            Failure::NotPlaceholderPlaced,
            format!(
                "{} is not placed on a placeholder and cannot be deleted",
                cm::name(o)
            ),
        );
    }
    if let Some(Parent::Component(_, owner_class)) = o.parent.map(|p| parent(doc, p)).transpose()? {
        named(doc, owner_class, ph)?;
    }
    Ok(cc::remove_instance(doc, id))
}

/// What an absolute name given to copy or move names.
enum Target {
    Root(ObjectId),
    Component(ObjectId),
    Placeholder(ObjectId, String),
}

/// Resolves absolute name `name`: a project, a component, or a component's placeholder
/// (`P.Feeder.Move3.Axes`).
fn target(doc: &Document, name: &str) -> Result<Target, Error> {
    if let Some(p) = cm::assemblies(doc, cm::AssemblyKind::Project)
        .into_iter()
        .find(|a| cm::name(a) == name)
    {
        return cm::mechatronic_root_of(doc, p.id)
            .map(Target::Root)
            .ok_or_else(|| model(format!("{name} has no mechatronic root")));
    }
    if let Some(c) = cf::by_absolute_name(doc, name, true) {
        return Ok(Target::Component(c));
    }
    let not_found = || Error {
        kind: Failure::PlaceholderNotExisting,
        message: format!("There is no project, component or placeholder {name}"),
    };
    let (owner, ph) = name.rsplit_once('.').ok_or_else(not_found)?;
    let owner = cf::by_absolute_name(doc, owner, true).ok_or_else(not_found)?;
    let Parent::Component(_, owner_class) = parent(doc, owner)? else {
        return Err(not_found());
    };
    named(doc, owner_class, ph)?;
    Ok(Target::Placeholder(owner, ph.to_string()))
}

/// Component `name` and its class.
fn component<'d>(doc: &'d Document, name: &str) -> Result<(&'d Object, &'d Object), Error> {
    let id = cf::by_absolute_name(doc, name, true)
        .ok_or_else(|| model(format!("There is no component {name}")))?;
    match parent(doc, id)? {
        Parent::Component(o, c) => Ok((o, c)),
        Parent::Root(_) => Err(model(format!("{name} is no component"))),
    }
}

/// Where a component of `class` goes under `target` (ECS-022): onto a project's root (by the
/// level rules), onto the given placeholder, or onto a component's placeholder named
/// `preferred` when it fits, else its last fitting one.
fn destination(
    doc: &Document,
    target: Target,
    class: &Object,
    preferred: &str,
    except: Option<ObjectId>,
) -> Result<(ObjectId, Option<String>), Error> {
    match target {
        Target::Root(root) => {
            cc::permits(doc, None, class).map_err(model)?;
            Ok((root, None))
        }
        Target::Placeholder(owner, n) => {
            let Parent::Component(_, owner_class) = parent(doc, owner)? else {
                unreachable!("a placeholder's owner is a component");
            };
            let ph = named(doc, owner_class, &n)?;
            if !fits(doc, ph, class) {
                return fail(
                    Failure::PlaceholderNotMatching,
                    format!(
                        "{n} takes {}, not {}",
                        ph.text(cc::TYPE_KEY),
                        cm::name(class)
                    ),
                );
            }
            if !room(doc, owner, ph, except) {
                return fail(Failure::NoMatchingPlaceholder, format!("{n} is full"));
            }
            Ok((owner, Some(n)))
        }
        Target::Component(owner) => {
            let Parent::Component(o, owner_class) = parent(doc, owner)? else {
                unreachable!("a component");
            };
            let same = cc::placeholders(doc, owner_class)
                .into_iter()
                .find(|p| cm::name(p) == preferred)
                .filter(|p| fits(doc, p, class) && room(doc, owner, p, except));
            let ph = same
                .or_else(|| search(doc, owner, owner_class, class, except))
                .ok_or_else(|| Error {
                    kind: Failure::NoMatchingPlaceholder,
                    message: format!(
                        "No placeholder of {} takes {}",
                        cm::name(o),
                        cm::name(class)
                    ),
                })?;
            Ok((owner, Some(cm::name(ph).to_string())))
        }
    }
}

/// Copies component `source` with everything below it under `target` as `new_name`
/// (ECS-022), the name's number incremented while it is taken; the copy goes after the
/// placeholder's other components.
pub fn copy(
    doc: &Document,
    source: &str,
    target_name: &str,
    new_name: &str,
) -> Result<(ObjectId, Vec<Change>), Error> {
    let (src, class) = component(doc, source)?;
    cm::check_name(new_name.trim()).map_err(model)?;
    let (parent, ph) = destination(
        doc,
        target(doc, target_name)?,
        class,
        src.text(cc::PLACEHOLDER_KEY),
        None,
    )?;
    let name = incremented_name(doc, parent, new_name.trim(), None);
    let mut objects = doc.copy_subtree(src.id, Some(parent));
    let root = objects.first_mut().expect("the copied component");
    root.props.insert_raw(cm::NAME_KEY, 0, Value::Text(name));
    root.props.remove(cc::POSITION_KEY, 0);
    match ph {
        Some(p) => {
            root.props
                .insert_raw(cc::PLACEHOLDER_KEY, 0, Value::Text(p));
        }
        None => {
            root.props.remove(cc::PLACEHOLDER_KEY, 0);
        }
    }
    let id = root.id;
    Ok((id, objects.into_iter().map(Change::Insert).collect()))
}

/// Moves component `source` onto placeholder `target_placeholder` (ECS-023), renamed like a
/// copy when its name is taken there; it goes after the placeholder's other components.
pub fn move_to(
    doc: &Document,
    source: &str,
    target_placeholder: &str,
) -> Result<Vec<Change>, Error> {
    let (src, class) = component(doc, source)?;
    let t = target(doc, target_placeholder)?;
    let Target::Placeholder(owner, _) = &t else {
        return fail(
            Failure::PlaceholderNotExisting,
            format!("{target_placeholder} is no placeholder"),
        );
    };
    if doc.subtree(src.id).contains(owner) {
        return Err(model(format!("{} cannot move into itself", cm::name(src))));
    }
    let owner = *owner;
    let (_, ph) = destination(doc, t, class, "", Some(src.id))?;
    let ph = ph.expect("a placeholder target");
    let name = incremented_name(doc, owner, cm::name(src), Some(src.id));
    // The component is older than some it joins, so creation order would not put it last:
    // the placeholder's order is written out with it at the end.
    let mut order: Vec<ObjectId> = cc::held(doc, owner, &ph)
        .into_iter()
        .map(|o| o.id)
        .filter(|id| *id != src.id)
        .collect();
    order.push(src.id);
    let mut out = vec![
        Change::SetParent {
            id: src.id,
            parent: Some(owner),
        },
        Change::set(src.id, cc::PLACEHOLDER_KEY, Value::Text(ph)),
        Change::SetProp {
            id: src.id,
            key: cc::POSITION_KEY.into(),
            slot: 0,
            value: None,
        },
    ];
    if name != cm::name(src) {
        out.push(Change::set(src.id, cm::NAME_KEY, Value::Text(name)));
    }
    let mut moved = doc.clone();
    apply_raw(&mut moved, out.clone());
    out.extend(positions(&moved, &order));
    Ok(out)
}

/// The components of placeholder `name` of `owner`, in order; a missing placeholder is
/// [`Failure::PlaceholderNotExisting`].
fn held_ids(doc: &Document, owner: ObjectId, name: &str) -> Result<Vec<ObjectId>, Error> {
    let Parent::Component(_, owner_class) = parent(doc, owner)? else {
        return fail(
            Failure::PlaceholderNotExisting,
            format!("The mechatronic root has no placeholder {name}"),
        );
    };
    named(doc, owner_class, name)?;
    Ok(cc::held(doc, owner, name)
        .into_iter()
        .map(|o| o.id)
        .collect())
}

/// The changes giving `order` its positions.
fn positions(doc: &Document, order: &[ObjectId]) -> Vec<Change> {
    order
        .iter()
        .zip(0_i64..)
        .filter(|(id, k)| {
            doc.get(**id)
                .and_then(|o| o.get(cc::POSITION_KEY))
                .and_then(Value::as_int)
                != Some(*k)
        })
        .map(|(id, k)| Change::set(*id, cc::POSITION_KEY, Value::Int(k)))
        .collect()
}

/// Moves `count` components of placeholder `name` of `owner` starting at `src` so that they
/// start at `dst` (ECS-024, zero-based). The block must lie inside the list where it starts
/// and where it ends.
pub fn reorder(
    doc: &Document,
    owner: ObjectId,
    name: &str,
    src: i64,
    count: i64,
    dst: i64,
) -> Result<Vec<Change>, Error> {
    let mut v = held_ids(doc, owner, name)?;
    let n = v.len();
    let index = |i: i64| usize::try_from(i).ok();
    let (Some(s), Some(c), Some(d)) = (index(src), index(count), index(dst)) else {
        return fail(
            Failure::IndexOutOfBounds,
            format!("srcIndex {src}, count {count} and dstIndex {dst} must not be negative"),
        );
    };
    if s >= n || s + c > n || d + c > n {
        return fail(
            Failure::IndexOutOfBounds,
            format!("srcIndex {src}, count {count}, dstIndex {dst}: {name} holds {n}"),
        );
    }
    let block: Vec<ObjectId> = v.drain(s..s + c).collect();
    v.splice(d..d, block);
    Ok(positions(doc, &v))
}

/// The order of two sort keys (ECS-025): texts by the configurator's string comparator
/// (ECS-032), numbers by value.
fn key_order(a: &Datum, b: &Datum) -> Result<Ordering, String> {
    let num = |d: &Datum| match d {
        Datum::Int(i) => Some(f64::from(*i)),
        Datum::Real(r) => Some(*r),
        _ => None,
    };
    match (a, b) {
        (Datum::Str(x), Datum::Str(y)) => Ok(cf::natural_cmp(x, y)),
        _ => match (num(a), num(b)) {
            (Some(x), Some(y)) => x
                .partial_cmp(&y)
                .ok_or_else(|| "NaN has no order".to_string()),
            _ => Err(format!(
                "A {} and a {} have no order",
                cf::type_name(a),
                cf::type_name(b)
            )),
        },
    }
}

/// Sorts the components of placeholder `name` of `owner` by `key`, a block as
/// `sortedBy` takes it (`x | x.name`) (ECS-025); equal keys keep their order.
pub fn sort(doc: &Document, owner: ObjectId, name: &str, key: &str) -> Result<Vec<Change>, Error> {
    let v = held_ids(doc, owner, name)?;
    if v.is_empty() {
        return Ok(Vec::new());
    }
    let list = Datum::List(v.iter().copied().map(Datum::Component).collect());
    let block = key.trim().trim_start_matches('=');
    let formula = format!("={}.collect({block})", cf::frozen_formula(doc, &list));
    let evaluation = |m: String| Error {
        kind: Failure::Evaluation,
        message: m,
    };
    let keys = match cf::evaluate(doc, owner, &formula).map_err(evaluation)? {
        Datum::List(k) if k.len() == v.len() => k,
        other => {
            return Err(evaluation(format!(
                "The sort key gives a {}, not one value per component",
                cf::type_name(&other)
            )));
        }
    };
    let mut keyed: Vec<(Datum, ObjectId)> = keys.into_iter().zip(v).collect();
    let mut err = None;
    keyed.sort_by(|a, b| {
        key_order(&a.0, &b.0).unwrap_or_else(|e| {
            err.get_or_insert(e);
            Ordering::Equal
        })
    });
    if let Some(e) = err {
        return Err(evaluation(e));
    }
    let order: Vec<ObjectId> = keyed.into_iter().map(|(_, id)| id).collect();
    Ok(positions(doc, &order))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config_model::AssemblyKind;

    struct M {
        doc: Document,
        project: ObjectId,
        feeder: ObjectId,
    }

    fn apply(doc: &mut Document, cs: Vec<Change>) {
        apply_raw(doc, cs);
    }

    fn class(doc: &mut Document, l: ObjectId, name: &str, ifaces: &[&str]) -> ObjectId {
        let ifaces: Vec<String> = ifaces.iter().map(|s| (*s).to_string()).collect();
        let (id, c) = cc::add_class(doc, l, name, cc::MECHATRONIC, &ifaces).unwrap();
        apply(doc, vec![c]);
        id
    }

    fn placeholder(doc: &mut Document, owner: ObjectId, name: &str, ty: &str, m: &str) {
        let (_, c) = cc::add_placeholder(doc, owner, name, ty, m).unwrap();
        apply(doc, vec![c]);
    }

    /// L: the interface IMover (implemented by Move and Lift), Axis, and Feeder (top level)
    /// with the placeholders Axes (Axis, any number), Movers (IMover, any number) and Spare
    /// (Axis, at most one). Move has the placeholder Axes (Axis). P.F1 is a Feeder.
    fn model() -> M {
        let mut doc = Document::new();
        doc.insert(cm::new_model());
        let (l, cs) = cm::add_assembly(&doc, AssemblyKind::Library, "L", &["Base".into()]).unwrap();
        apply(&mut doc, cs);
        let mover = class(&mut doc, l, "IMover", &[]);
        apply(&mut doc, vec![cc::set_interface(mover, true)]);
        let axis = class(&mut doc, l, "Axis", &[]);
        let mv = class(&mut doc, l, "Move", &["L.IMover"]);
        class(&mut doc, l, "Lift", &["L.IMover"]);
        placeholder(&mut doc, mv, "Axes", "L.Axis", "0..n");
        let feeder = class(&mut doc, l, "Feeder", &[]);
        apply(&mut doc, cc::set_levels(feeder, &[], true));
        placeholder(&mut doc, feeder, "Axes", "L.Axis", "0..n");
        placeholder(&mut doc, feeder, "Movers", "L.IMover", "0..n");
        placeholder(&mut doc, feeder, "Spare", "L.Axis", "0..1");
        let _ = axis;
        let (project, cs) =
            cm::add_assembly(&doc, AssemblyKind::Project, "P", &["L".into()]).unwrap();
        apply(&mut doc, cs);
        let root = cm::mechatronic_root_of(&doc, project).unwrap();
        let (feeder, cs) = cc::instantiate(&doc, root, "L.Feeder", "F1", None).unwrap();
        apply(&mut doc, cs);
        M {
            doc,
            project,
            feeder,
        }
    }

    fn make(m: &mut M, target: ObjectId, req: Instantiation<'_>) -> Result<ObjectId, Error> {
        let p = instantiate(&m.doc, target, &req)?;
        apply(&mut m.doc, p.changes);
        Ok(p.id)
    }

    fn names(m: &M, owner: ObjectId, ph: &str) -> Vec<String> {
        cc::held(&m.doc, owner, ph)
            .into_iter()
            .map(|o| cm::name(o).to_string())
            .collect()
    }

    fn class_req(class: &str) -> Instantiation<'_> {
        Instantiation {
            class: Some(class),
            ..Instantiation::default()
        }
    }

    #[test]
    fn instantiating_searches_names_and_fails_by_kind() {
        let mut m = model();
        let f = m.feeder;
        // ECS-019 AC: two null-name instances are numbered; the search takes the last
        // fitting placeholder (Spare before Axes), then the next one once Spare is full.
        let a = make(&mut m, f, class_req("L.Axis")).unwrap();
        let b = make(&mut m, f, class_req("L.Axis")).unwrap();
        assert_ne!(a, b);
        assert_eq!(names(&m, f, "Spare"), ["Axis"]);
        assert_eq!(names(&m, f, "Axes"), ["Axis2"]);
        // ECS-020 overload 8: an explicit taken name made unique appends a number; without
        // the flag it fails.
        let req = Instantiation {
            name: Some("Move2"),
            placeholder: Some("Movers"),
            unique: true,
            ..class_req("L.Move")
        };
        make(&mut m, f, req).unwrap();
        make(&mut m, f, req).unwrap();
        assert_eq!(names(&m, f, "Movers"), ["Move2", "Move22"]);
        let e = make(
            &mut m,
            f,
            Instantiation {
                unique: false,
                ..req
            },
        )
        .unwrap_err();
        assert_eq!(e.kind, Failure::NameNotUnique);
        assert!(e.to_string().starts_with("NameNotUniqueException: "), "{e}");
        // Overload 2's failures: a placeholder not taking the class, one not existing.
        let wrong = Instantiation {
            placeholder: Some("Axes"),
            ..class_req("L.Move")
        };
        assert_eq!(
            make(&mut m, f, wrong).unwrap_err().kind,
            Failure::PlaceholderNotMatching
        );
        let missing = Instantiation {
            placeholder: Some("Nope"),
            ..class_req("L.Move")
        };
        assert_eq!(
            make(&mut m, f, missing).unwrap_err().kind,
            Failure::PlaceholderNotExisting
        );
        // Overload 1 with no fitting placeholder.
        let feeder_in_feeder = class_req("L.Feeder");
        assert_eq!(
            make(&mut m, f, feeder_in_feeder).unwrap_err().kind,
            Failure::NoMatchingPlaceholder
        );
        // Overload 7: the class from the placeholder's type; an interface with two classes
        // fails, a concrete type is its own class.
        let from_type = |ph| Instantiation {
            placeholder: Some(ph),
            ..Instantiation::default()
        };
        assert_eq!(
            make(&mut m, f, from_type("Movers")).unwrap_err().kind,
            Failure::MultipleClassesPossible
        );
        let id = make(&mut m, f, from_type("Axes")).unwrap();
        assert_eq!(m.doc.get(id).unwrap().text(cc::OF_KEY), "L.Axis");
        // On the project: directly onto its root, by the level rules.
        let project = m.project;
        let f2 = make(&mut m, project, class_req("L.Feeder")).unwrap();
        assert_eq!(cm::name(m.doc.get(f2).unwrap()), "Feeder");
        assert_eq!(
            make(&mut m, project, class_req("L.Axis")).unwrap_err().kind,
            Failure::Model
        );
    }

    #[test]
    fn deleting_only_placeholder_placed_components() {
        // ECS-014 AC.
        let mut m = model();
        let f = m.feeder;
        let axis = make(&mut m, f, class_req("L.Axis")).unwrap();
        let cs = delete(&m.doc, axis).unwrap();
        apply(&mut m.doc, cs);
        assert!(m.doc.get(axis).is_none());
        assert_eq!(
            delete(&m.doc, f).unwrap_err().kind,
            Failure::NotPlaceholderPlaced
        );
    }

    #[test]
    fn copying_and_moving_by_absolute_name() {
        let mut m = model();
        let f = m.feeder;
        let mv = Instantiation {
            placeholder: Some("Movers"),
            ..class_req("L.Move")
        };
        let m1 = make(&mut m, f, mv).unwrap();
        // ECS-022 AC: copying Move into the feeder as Move gives Move2, its axes with it.
        make(&mut m, m1, class_req("L.Axis")).unwrap();
        let (c, cs) = copy(&m.doc, "P.F1.Move", "P.F1", "Move").unwrap();
        apply(&mut m.doc, cs);
        assert_eq!(names(&m, f, "Movers"), ["Move", "Move2"]);
        assert_eq!(names(&m, c, "Axes"), ["Axis"]);
        let (_, cs) = copy(&m.doc, "P.F1.Move2", "P.F1.Movers", "Move2").unwrap();
        apply(&mut m.doc, cs);
        assert_eq!(names(&m, f, "Movers"), ["Move", "Move2", "Move3"]);
        assert_eq!(
            copy(&m.doc, "P.F1.Move", "P.F1.Axes", "X")
                .unwrap_err()
                .kind,
            Failure::PlaceholderNotMatching
        );
        // ECS-023 AC: Move2.Axis moves to Move3.Axes, keeping its name, and is renamed when
        // the name is taken there.
        make(&mut m, c, class_req("L.Axis")).unwrap();
        assert_eq!(names(&m, c, "Axes"), ["Axis", "Axis2"]);
        let cs = move_to(&m.doc, "P.F1.Move2.Axis2", "P.F1.Move3.Axes").unwrap();
        apply(&mut m.doc, cs);
        let m3 = cf::by_absolute_name(&m.doc, "P.F1.Move3", true).unwrap();
        assert_eq!(names(&m, c, "Axes"), ["Axis"]);
        assert_eq!(names(&m, m3, "Axes"), ["Axis", "Axis2"]);
        let cs = move_to(&m.doc, "P.F1.Move2.Axis", "P.F1.Move3.Axes").unwrap();
        apply(&mut m.doc, cs);
        assert_eq!(names(&m, m3, "Axes"), ["Axis", "Axis2", "Axis3"]);
        assert_eq!(
            move_to(&m.doc, "P.F1.Move3", "P.F1.Move3.Axes")
                .unwrap_err()
                .kind,
            Failure::Model,
            "not into itself"
        );
        assert_eq!(
            move_to(&m.doc, "P.F1.Move3", "P.F1").unwrap_err().kind,
            Failure::PlaceholderNotExisting
        );
        // A full placeholder takes nothing more.
        make(&mut m, f, class_req("L.Axis")).unwrap();
        assert_eq!(
            move_to(&m.doc, "P.F1.Move3.Axis", "P.F1.Spare")
                .unwrap_err()
                .kind,
            Failure::NoMatchingPlaceholder
        );
    }

    #[test]
    fn reordering_and_sorting_a_placeholder() {
        let mut m = model();
        let f = m.feeder;
        for n in ["Axis", "Axis3", "Axis2", "Axis10"] {
            let req = Instantiation {
                name: Some(n),
                placeholder: Some("Axes"),
                ..class_req("L.Axis")
            };
            make(&mut m, f, req).unwrap();
        }
        // ECS-024 AC: one from 0 to 1; the bounds.
        let cs = reorder(&m.doc, f, "Axes", 0, 1, 1).unwrap();
        apply(&mut m.doc, cs);
        assert_eq!(names(&m, f, "Axes"), ["Axis3", "Axis", "Axis2", "Axis10"]);
        let cs = reorder(&m.doc, f, "Axes", 0, 2, 2).unwrap();
        apply(&mut m.doc, cs);
        assert_eq!(names(&m, f, "Axes"), ["Axis2", "Axis10", "Axis3", "Axis"]);
        for (s, c, d) in [(4, 1, 0), (-1, 1, 0), (3, 2, 0), (0, 1, 4)] {
            assert_eq!(
                reorder(&m.doc, f, "Axes", s, c, d).unwrap_err().kind,
                Failure::IndexOutOfBounds,
                "{s} {c} {d}"
            );
        }
        assert_eq!(
            reorder(&m.doc, f, "Nope", 0, 1, 0).unwrap_err().kind,
            Failure::PlaceholderNotExisting
        );
        // ECS-025 AC: by name in the string comparator's order (Axis10 after Axis3).
        let cs = sort(&m.doc, f, "Axes", "x | x.name").unwrap();
        apply(&mut m.doc, cs);
        assert_eq!(names(&m, f, "Axes"), ["Axis", "Axis2", "Axis3", "Axis10"]);
        // A new component goes last; a broken key is the evaluation failure.
        make(&mut m, f, class_req("L.Axis")).unwrap();
        assert_eq!(names(&m, f, "Spare"), ["Axis4"]);
        let req = Instantiation {
            name: Some("Axis0"),
            placeholder: Some("Axes"),
            ..class_req("L.Axis")
        };
        make(&mut m, f, req).unwrap();
        assert_eq!(names(&m, f, "Axes").last().unwrap(), "Axis0");
        assert_eq!(
            sort(&m.doc, f, "Axes", "x | x.(").unwrap_err().kind,
            Failure::Evaluation
        );
    }

    #[test]
    fn names_appended_and_incremented() {
        let mut m = model();
        let f = m.feeder;
        assert_eq!(appended_name(&m.doc, f, "Axis"), "Axis");
        assert_eq!(incremented_name(&m.doc, f, "Axis7", None), "Axis7");
        for n in ["Axis", "Axis7"] {
            let req = Instantiation {
                name: Some(n),
                placeholder: Some("Axes"),
                ..class_req("L.Axis")
            };
            make(&mut m, f, req).unwrap();
        }
        assert_eq!(appended_name(&m.doc, f, "Axis"), "Axis2");
        assert_eq!(appended_name(&m.doc, f, "Axis7"), "Axis72");
        assert_eq!(incremented_name(&m.doc, f, "Axis", None), "Axis2");
        assert_eq!(incremented_name(&m.doc, f, "Axis7", None), "Axis8");
    }
}
