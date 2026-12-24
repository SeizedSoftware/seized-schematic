//! The schematic discipline structure of a configured project (T11.5, ADR-0175; spec ECC-011,
//! ECC-012, ECC-013, ECM-044): its wiring diagram, pages and fragments found among the enabled
//! components, each fragment attached to the page whose socket its plug names, in sort order,
//! with every component's parameters evaluated for the placeholders of its macro. Also the
//! discipline structure every discipline derives (ADR-0180, ADR-0192) and the parameters a
//! schematic reads for its project's properties, identifiers and device tags (T11.32).

use std::collections::HashMap;

use crate::command::Change;
use crate::config_component::{self as cc, Datum};
use crate::config_model as cm;
use crate::identifier::Block;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// A discipline class's resource: the template or macro file it references.
pub const RESOURCE_KEY: &str = "config_class.resource";
/// The system types of the schematic discipline (ECC-013).
pub const DIAGRAM: &str = "System.Schematic.SchematicDiscipline";
pub const PAGE: &str = "System.Schematic.PageMacro";
pub const FRAGMENT: &str = "System.Schematic.WindowMacro";
/// A structuring level of the schematic without resource (ECM-039).
pub const CHAPTER: &str = "System.Schematic.Chapter";
/// The order parameter's name unless the settings name another (ECC-012).
pub const SORT_ORDER: &str = "SortOrder";

/// What a schematic discipline component is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Diagram,
    Chapter,
    Page,
    Fragment,
}

/// The kind of project component `id`, when it is a schematic discipline component.
pub fn kind_of(doc: &Document, id: ObjectId) -> Option<Kind> {
    let o = doc.get(id)?;
    let c = cc::class_named(doc, o.text(cc::OF_KEY))?;
    class_kind(doc, c)
}

/// The kind of schematic discipline class `c`, if it is one.
pub fn class_kind(doc: &Document, c: &Object) -> Option<Kind> {
    [
        (Kind::Diagram, DIAGRAM),
        (Kind::Chapter, CHAPTER),
        (Kind::Page, PAGE),
        (Kind::Fragment, FRAGMENT),
    ]
    .into_iter()
    .find(|(_, t)| cc::is_a(doc, c, t))
    .map(|(k, _)| k)
}

/// ECM-039: a schematic, page or fragment class is saved with a resource or as abstract.
pub fn check_resource(doc: &Document, c: &Object) -> Result<(), String> {
    let needs = matches!(
        class_kind(doc, c),
        Some(Kind::Diagram | Kind::Page | Kind::Fragment)
    );
    if needs && cc::instantiable(c) && c.text(RESOURCE_KEY).trim().is_empty() {
        // A resource inherited from a superclass serves too.
        let inherited = cc::ancestors(doc, c)
            .iter()
            .any(|a| !a.text(RESOURCE_KEY).trim().is_empty());
        if !inherited {
            return Err(format!(
                "{} needs a resource, or it is saved as abstract",
                cm::name(c)
            ));
        }
    }
    Ok(())
}

/// Sets class `id`'s resource file (a template or macro).
pub fn set_resource(id: ObjectId, path: &str) -> Change {
    Change::set(id, RESOURCE_KEY, Value::Text(path.trim().into()))
}

/// The resource of component `id`: its class's, else the nearest superclass's.
pub fn resource(doc: &Document, id: ObjectId) -> Option<String> {
    let o = doc.get(id)?;
    let c = cc::class_named(doc, o.text(cc::OF_KEY))?;
    cc::ancestors(doc, c)
        .into_iter()
        .map(|a| a.text(RESOURCE_KEY))
        .find(|r| !r.trim().is_empty())
        .map(str::to_string)
}

/// A datum as a placeholder variable's text.
pub fn text_of(doc: &Document, d: &Datum) -> String {
    match d {
        Datum::Null => String::new(),
        Datum::Bool(b) => b.to_string(),
        Datum::Int(i) => i.to_string(),
        Datum::Whole(i) => i.to_string(),
        Datum::Real(r) => r.to_string(),
        Datum::Str(s) => s.clone(),
        Datum::List(l) | Datum::Set(l) | Datum::Bag(l) => l
            .iter()
            .map(|x| text_of(doc, x))
            .collect::<Vec<_>>()
            .join(", "),
        Datum::Component(c) => doc
            .get(*c)
            .map(|o| cm::name(o).to_string())
            .unwrap_or_default(),
        Datum::Pair(a, b) => format!("{}={}", text_of(doc, a), text_of(doc, b)),
        Datum::Map(_, m) => m
            .iter()
            .map(|(k, v)| format!("{}={}", text_of(doc, k), text_of(doc, v)))
            .collect::<Vec<_>>()
            .join(", "),
    }
}

/// A discipline structure (ADR-0180, ADR-0192): the discipline's components arranged below
/// each other as generating derives them. Nothing is written into the model; formulas
/// navigate it with `dos`, `dc`, `droot` and `rdos` while the discipline generates.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Structure {
    /// The components with no discipline parent, in order.
    pub roots: Vec<ObjectId>,
    parents: HashMap<ObjectId, ObjectId>,
    children: HashMap<ObjectId, Vec<ObjectId>>,
    /// Problems that do not stop the rest: a plug no socket takes.
    pub messages: Vec<String>,
}

impl Structure {
    /// `child` below `parent`, after its other children.
    pub fn attach(&mut self, child: ObjectId, parent: ObjectId) {
        self.parents.insert(child, parent);
        self.children.entry(parent).or_default().push(child);
    }

    /// Every list of siblings and the roots sorted by `key`.
    pub fn sort_by_key<K: Ord>(&mut self, key: impl Fn(&ObjectId) -> K) {
        for v in self.children.values_mut() {
            v.sort_by_key(&key);
        }
        self.roots.sort_by_key(&key);
    }

    pub fn contains(&self, c: ObjectId) -> bool {
        self.roots.contains(&c) || self.parents.contains_key(&c)
    }

    /// The discipline parent of `c`.
    pub fn parent(&self, c: ObjectId) -> Option<ObjectId> {
        self.parents.get(&c).copied()
    }

    /// Whether `c` is `top` or lies below it.
    pub fn is_below(&self, c: ObjectId, top: ObjectId) -> bool {
        std::iter::successors(Some(c), |x| self.parent(*x)).any(|x| x == top)
    }

    /// The discipline children of `c`, in order.
    pub fn children(&self, c: ObjectId) -> &[ObjectId] {
        self.children.get(&c).map_or(&[], Vec::as_slice)
    }

    /// Every component, parents before their children.
    pub fn all(&self) -> Vec<ObjectId> {
        let mut out = Vec::new();
        let mut stack: Vec<ObjectId> = self.roots.iter().rev().copied().collect();
        while let Some(c) = stack.pop() {
            out.push(c);
            stack.extend(self.children(c).iter().rev());
        }
        out
    }
}

/// A component to place: it, its resource, its parameters by name as text.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub component: ObjectId,
    pub resource: String,
    pub values: Vec<(String, String)>,
}

/// A fragment on a socket: the plug parameter's name (its macro's `#<Plug:…>` text) and its
/// order.
#[derive(Debug, Clone, PartialEq)]
pub struct Fragment {
    pub placed: Placed,
    pub plug: String,
    pub order: i64,
}

/// A socket of a page: its parameter's name (the page's `#<Socket:…>` text), its value and
/// the fragments plugged into it, in order.
#[derive(Debug, Clone, PartialEq)]
pub struct Socket {
    pub name: String,
    pub value: String,
    pub fragments: Vec<Fragment>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub placed: Placed,
    pub sockets: Vec<Socket>,
}

/// What generating the project's schematic does (ADR-0175).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Plan {
    pub template: Option<String>,
    /// The schematic component whose template is used (ADR-0192: its parameters drive the
    /// project's properties and identifier order).
    pub diagram: Option<ObjectId>,
    /// The derived discipline structure: the schematic, its pages, their fragments.
    pub structure: Structure,
    pub pages: Vec<Page>,
    /// Problems that do not stop the rest: a missing resource, a plug with no socket, a
    /// formula error.
    pub messages: Vec<String>,
}

fn typed<'d>(doc: &'d Document, id: ObjectId, ty: &str) -> Vec<&'d Object> {
    doc.get(id)
        .and_then(|o| cc::class_named(doc, o.text(cc::OF_KEY)))
        .map(|c| {
            cc::parameters(doc, c)
                .into_iter()
                .filter(|p| cc::param_type(doc, p) == ty)
                .collect()
        })
        .unwrap_or_default()
}

fn placed(doc: &Document, id: ObjectId, messages: &mut Vec<String>) -> Option<Placed> {
    let label = cm::absolute_name(doc, id);
    let Some(resource) = resource(doc, id) else {
        messages.push(format!("{label}: its class references no file"));
        return None;
    };
    Some(Placed {
        component: id,
        resource,
        values: Vec::new(),
    })
}

/// The parameters of component `id` as text, evaluated in the discipline structure `s`
/// (ADR-0192: `droot.$X`, `dc` work in placeholder values).
/// ECA-038: a null value becomes `null`, so the generation goes on.
fn values_in(
    doc: &Document,
    s: &Structure,
    cache: &crate::config_formula::Cache,
    id: ObjectId,
    null: &str,
    messages: &mut Vec<String>,
) -> Vec<(String, String)> {
    let label = cm::absolute_name(doc, id);
    let mut values = Vec::new();
    let Some(c) = doc
        .get(id)
        .and_then(|o| cc::class_named(doc, o.text(cc::OF_KEY)))
    else {
        return values;
    };
    let mut ctx = crate::config_formula::Context::new(doc)
        .in_structure(s)
        .cached(Some(cache));
    for p in cc::parameters(doc, c) {
        let n = cm::name(p);
        match ctx.parameter(id, n) {
            Ok(Datum::Null) => values.push((n.to_string(), null.to_string())),
            Ok(d) => values.push((n.to_string(), text_of(doc, &d))),
            Err(e) => messages.push(format!("{label}.{n}: {e}")),
        }
    }
    values
}

/// The ancestors of `id` up to the configuration root, nearest first.
fn chain(doc: &Document, id: ObjectId) -> Vec<ObjectId> {
    let mut out = Vec::new();
    let mut cur = doc.get(id).and_then(|o| o.parent);
    while let Some(c) = cur {
        out.push(c);
        cur = doc.get(c).and_then(|o| o.parent);
    }
    out
}

/// How close `a` and `b` are in the structure: the depth of their nearest common ancestor.
fn closeness(doc: &Document, a: ObjectId, b: ObjectId) -> usize {
    let ca = chain(doc, a);
    let cb = chain(doc, b);
    ca.iter()
        .find(|x| cb.contains(x))
        .map_or(0, |common| chain(doc, *common).len() + 1)
}

/// What a structure is generated from (ECA-032: the structure generator's debug output): the
/// value of every plug and socket below configuration root `root`.
pub fn plugs_and_sockets(doc: &Document, root: ObjectId) -> Vec<String> {
    let mut out = Vec::new();
    for id in cc::structure(doc, root) {
        for ty in ["Plug", "Socket"] {
            for p in typed(doc, id, ty) {
                let n = cm::name(p);
                let shown = match cc::value(doc, id, n) {
                    Ok(d) => text_of(doc, &d),
                    Err(e) => e,
                };
                out.push(format!("{ty} {}.{n} = {shown}", cm::absolute_name(doc, id)));
            }
        }
    }
    out
}

/// Every discipline structure below configuration root `root`: the schematic's, the 3D
/// layout's and each text discipline's.
pub fn structures(doc: &Document, root: ObjectId) -> Vec<Structure> {
    use crate::config_text_discipline as td;
    let mut out = vec![
        plan(doc, root, SORT_ORDER, "").structure,
        crate::config_layout3d::structure(doc, root),
    ];
    out.extend(
        td::disciplines(doc)
            .iter()
            .filter_map(|n| td::discipline(doc, n))
            .map(|d| td::structure(doc, root, &d)),
    );
    out
}

/// The schematic discipline structure below configuration root `root` (ADR-0175).
pub fn plan(doc: &Document, root: ObjectId, sort_parameter: &str, null: &str) -> Plan {
    let mut out = Plan::default();
    let structure = cc::structure(doc, root);
    let mut pages: Vec<Page> = Vec::new();
    let mut fragments: Vec<ObjectId> = Vec::new();
    for id in &structure {
        match kind_of(doc, *id) {
            Some(Kind::Diagram) => {
                if out.template.is_none() {
                    out.template = resource(doc, *id);
                    out.diagram = Some(*id);
                }
            }
            Some(Kind::Chapter) => {}
            Some(Kind::Page) => {
                if let Some(p) = placed(doc, *id, &mut out.messages) {
                    let sockets = typed(doc, *id, "Socket")
                        .into_iter()
                        .map(|s| Socket {
                            name: cm::name(s).to_string(),
                            value: cc::value(doc, *id, cm::name(s))
                                .map(|d| text_of(doc, &d))
                                .unwrap_or_default(),
                            fragments: Vec::new(),
                        })
                        .collect();
                    pages.push(Page { placed: p, sockets });
                }
            }
            Some(Kind::Fragment) => fragments.push(*id),
            None => {}
        }
    }
    for f in fragments {
        let label = cm::absolute_name(doc, f);
        let plugs = typed(doc, f, "Plug");
        let [plug] = plugs.as_slice() else {
            out.messages
                .push(format!("{label}: a fragment has exactly one plug"));
            continue;
        };
        let value = cc::value(doc, f, cm::name(plug))
            .map(|d| text_of(doc, &d))
            .unwrap_or_default();
        // ECC-012: socket values first, then names; the nearest page wins.
        let by_value: Vec<(usize, usize)> = pages
            .iter()
            .enumerate()
            .flat_map(|(pi, p)| {
                p.sockets
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| !value.is_empty() && s.value == value)
                    .map(move |(si, _)| (pi, si))
            })
            .collect();
        let candidates = if by_value.is_empty() {
            pages
                .iter()
                .enumerate()
                .filter(|(_, p)| {
                    doc.get(p.placed.component)
                        .is_some_and(|o| cm::name(o) == value)
                })
                .filter(|(_, p)| !p.sockets.is_empty())
                .map(|(pi, _)| (pi, 0))
                .collect()
        } else {
            by_value
        };
        let Some(&(pi, si)) = candidates
            .iter()
            .max_by_key(|(pi, _)| closeness(doc, f, pages[*pi].placed.component))
        else {
            out.messages
                .push(format!("{label}: no page has the socket {value}"));
            continue;
        };
        let order = match cc::value(doc, f, sort_parameter) {
            Ok(Datum::Int(i)) => i64::from(i),
            _ => 0,
        };
        if let Some(p) = placed(doc, f, &mut out.messages) {
            pages[pi].sockets[si].fragments.push(Fragment {
                placed: p,
                plug: cm::name(plug).to_string(),
                order,
            });
        }
    }
    for p in &mut pages {
        for s in &mut p.sockets {
            s.fragments.sort_by(|a, b| {
                a.order.cmp(&b.order).then_with(|| {
                    let n = |x: &Fragment| {
                        doc.get(x.placed.component)
                            .map(|o| cm::name(o).to_string())
                            .unwrap_or_default()
                    };
                    n(a).cmp(&n(b))
                })
            });
        }
    }
    // ADR-0192: the derived structure, then the values evaluated in it.
    let mut s = Structure::default();
    if let Some(d) = out.diagram {
        s.roots.push(d);
    }
    for p in &pages {
        let page = p.placed.component;
        match out.diagram {
            Some(d) => s.attach(page, d),
            None => s.roots.push(page),
        }
        for socket in &p.sockets {
            for f in &socket.fragments {
                s.attach(f.placed.component, page);
            }
        }
    }
    let mut messages = Vec::new();
    // Placeholders share most of what they are calculated from, and the document stays as it is.
    let cache = crate::config_formula::Cache::default();
    for p in &mut pages {
        p.placed.values = values_in(doc, &s, &cache, p.placed.component, null, &mut messages);
        for socket in &mut p.sockets {
            for f in &mut socket.fragments {
                f.placed.values =
                    values_in(doc, &s, &cache, f.placed.component, null, &mut messages);
            }
        }
    }
    out.messages.extend(messages);
    out.pages = pages;
    out.structure = s;
    out
}

/// The parameter names a schematic reads (ADR-0192, ECA-039, ECA-046, ECA-037, ECM-041), as
/// the preferences give them; an empty name reads nothing.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Names {
    /// Parameters named this followed by a project property's key set that property.
    pub property_prefix: String,
    /// A Map parameter from field number to text for the supplementary fields.
    pub supplementary: String,
    /// A parameter per identifier block, on pages and fragments.
    pub blocks: Vec<(Block, String)>,
    /// The device identifier's letters (the code), prefix digits and counter.
    pub code: String,
    pub id_prefix: String,
    pub counter: String,
    /// A list parameter per block on the schematic, ordering its identifiers.
    pub orders: Vec<(Block, String)>,
}

/// Component `id`'s parameter `name`, evaluated in `s`; none when it has no such parameter
/// or no value.
fn param(doc: &Document, s: &Structure, id: ObjectId, name: &str) -> Option<Result<Datum, String>> {
    if name.trim().is_empty() || !cc::has_parameter(doc, id, name.trim()) {
        return None;
    }
    match crate::config_formula::Context::new(doc)
        .in_structure(s)
        .parameter(id, name.trim())
    {
        Ok(Datum::Null) => None,
        r => Some(r),
    }
}

/// The project properties schematic component `diagram` sets (ECM-041, ADR-0192): each
/// parameter named the prefix and a property key gives the property's slots, a String slot
/// 0, a List slots 1, 2, …, a Map from Integer index those slots; the supplementary-fields
/// Map wins for `supplementary_field`. As (key, slot, text), with messages for values that
/// cannot be used.
pub fn project_properties(
    doc: &Document,
    s: &Structure,
    diagram: ObjectId,
    names: &Names,
) -> (Vec<(String, u16, String)>, Vec<String>) {
    let mut out: Vec<(String, u16, String)> = Vec::new();
    let mut messages = Vec::new();
    let label = cm::absolute_name(doc, diagram);
    // A value's slots: a String slot 0, a list slots 1, 2, …, a map its Integer indexes.
    let slots = |key: &str,
                 d: &Datum,
                 out: &mut Vec<(String, u16, String)>,
                 messages: &mut Vec<String>| {
        let indexed: Vec<(Result<i64, String>, &Datum)> = match d {
            Datum::List(l) | Datum::Bag(l) | Datum::Set(l) => l
                .iter()
                .enumerate()
                .map(|(k, v)| (Ok(k as i64 + 1), v))
                .collect(),
            Datum::Map(_, m) => m
                .iter()
                .map(|(k, v)| {
                    let i = match k {
                        Datum::Int(i) => Ok(i64::from(*i)),
                        Datum::Str(t) => t.trim().parse::<i64>().map_err(|_| t.clone()),
                        other => Err(text_of(doc, other)),
                    };
                    (i, v)
                })
                .collect(),
            other => vec![(Ok(0), other)],
        };
        for (i, v) in indexed {
            match i.map(u16::try_from) {
                Ok(Ok(slot)) => out.push((key.to_string(), slot, text_of(doc, v))),
                Ok(Err(_)) => messages.push(format!("{label}: {key} has no such index")),
                Err(k) => messages.push(format!("{label}: {key} takes Integer indexes, not {k}")),
            }
        }
    };
    let Some(c) = doc
        .get(diagram)
        .and_then(|o| cc::class_named(doc, o.text(cc::OF_KEY)))
    else {
        return (out, messages);
    };
    let prefix = names.property_prefix.trim();
    if !prefix.is_empty() {
        for p in cc::parameters(doc, c) {
            let n = cm::name(p);
            let Some(key) = n.strip_prefix(prefix).filter(|k| !k.is_empty()) else {
                continue;
            };
            if key == "supplementary_field"
                && param(doc, s, diagram, &names.supplementary).is_some()
            {
                continue;
            }
            match param(doc, s, diagram, n) {
                Some(Ok(d)) => slots(key, &d, &mut out, &mut messages),
                Some(Err(e)) => messages.push(format!("{label}.{n}: {e}")),
                None => {}
            }
        }
    }
    match param(doc, s, diagram, &names.supplementary) {
        Some(Ok(d)) => slots("supplementary_field", &d, &mut out, &mut messages),
        Some(Err(e)) => messages.push(format!("{label}.{}: {e}", names.supplementary)),
        None => {}
    }
    (out, messages)
}

/// The identifier blocks component `id` sets (ECA-039): each block whose parameter it has
/// with a value, and the device identifier composed of prefix, code and counter on top of
/// `existing` (a part not given keeps the existing one's).
pub fn blocks(
    doc: &Document,
    s: &Structure,
    id: ObjectId,
    names: &Names,
    existing: &str,
) -> Vec<(Block, String)> {
    let text = |n: &str| match param(doc, s, id, n) {
        Some(Ok(d)) => Some(text_of(doc, &d)),
        _ => None,
    };
    let mut out: Vec<(Block, String)> = names
        .blocks
        .iter()
        .filter_map(|(b, n)| text(n).map(|v| (*b, v)))
        .collect();
    let (code, prefix, counter) = (
        text(&names.code),
        text(&names.id_prefix),
        text(&names.counter),
    );
    if code.is_some() || prefix.is_some() || counter.is_some() {
        let mut d = crate::device_tag::DeviceIdentifier::parse(existing);
        if let Some(c) = code {
            d.letters = c;
        }
        if let Some(p) = prefix {
            d.prefix = p;
        }
        if let Some(c) = counter {
            d.counter = c;
        }
        out.push((Block::Device, d.to_string()));
    }
    out
}

/// An identifier order: identifiers in order, each with its description.
pub type Order = Vec<(String, String)>;

/// The identifier order lists of schematic component `diagram` (ECM-049, ECA-046): per
/// block its identifiers in order, each with its description (`de_DE@Text;en_US@Text;`
/// kept as written).
pub fn order_lists(
    doc: &Document,
    s: &Structure,
    diagram: ObjectId,
    names: &Names,
) -> (Vec<(Block, Order)>, Vec<String>) {
    let mut out = Vec::new();
    let mut messages = Vec::new();
    for (b, n) in &names.orders {
        match param(doc, s, diagram, n) {
            Some(Ok(Datum::List(l) | Datum::Bag(l) | Datum::Set(l))) => {
                let items = l
                    .iter()
                    .map(|x| match x {
                        Datum::Pair(a, d) => (text_of(doc, a), text_of(doc, d)),
                        Datum::List(v) if !v.is_empty() => (
                            text_of(doc, &v[0]),
                            v.get(1).map(|d| text_of(doc, d)).unwrap_or_default(),
                        ),
                        other => (text_of(doc, other), String::new()),
                    })
                    .filter(|(i, _)| !i.trim().is_empty())
                    .collect();
                out.push((*b, items));
            }
            Some(Ok(other)) => messages.push(format!(
                "{}.{n}: an order is a list, not {}",
                cm::absolute_name(doc, diagram),
                text_of(doc, &other)
            )),
            Some(Err(e)) => messages.push(format!("{}.{n}: {e}", cm::absolute_name(doc, diagram))),
            None => {}
        }
    }
    (out, messages)
}

/// The comment shown for object `o` (ECA-037): its own, else the default; the default is
/// never stored, so changing it changes only the empty ones.
pub fn shown_comment<'a>(o: &'a Object, default: &'a str) -> &'a str {
    match o.text(cm::COMMENT_KEY) {
        "" => default,
        own => own,
    }
}

/// The anchor token of a socket or plug in a macro's free texts (ECM-044).
pub fn socket_token(name: &str) -> String {
    format!("#<Socket:{name}>")
}

pub fn plug_token(name: &str) -> String {
    format!("#<Plug:{name}>")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::config_model::AssemblyKind;

    #[test]
    fn fragments_attach_to_their_socket_in_sort_order() {
        // ECC-012 AC, ECC-011 AC (the plan).
        let mut doc = Document::new();
        doc.insert(cm::new_model());
        let (lib, cs) = cm::add_assembly(
            &doc,
            AssemblyKind::Library,
            "L",
            &["Base".into(), "Schematic".into()],
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let class = |doc: &mut Document, n: &str, sup: &str, res: &str| {
            let (id, c) = cc::add_class(doc, lib, n, sup, &[]).unwrap();
            apply_raw(doc, vec![c]);
            if !res.is_empty() {
                apply_raw(doc, vec![set_resource(id, res)]);
            }
            id
        };
        let param = |doc: &mut Document, c: ObjectId, n: &str, ty: &str, f: &str| {
            let (_, ch) = cc::add_parameter(doc, c, n, ty, "", f).unwrap();
            apply_raw(doc, vec![ch]);
        };
        let machine = class(&mut doc, "Machine", cc::MECHATRONIC, "");
        apply_raw(&mut doc, cc::set_levels(machine, &[], true));
        let page = class(&mut doc, "MotorPage", PAGE, "motor.sschpm");
        param(&mut doc, page, "S1", "Socket", "P");
        param(&mut doc, page, "Title", "String", "Motors");
        let frag = class(&mut doc, "Starter", FRAGMENT, "starter.sschwm");
        param(&mut doc, frag, "EP", "Plug", "P");
        param(&mut doc, frag, SORT_ORDER, "Integer", "0");
        class(&mut doc, "Diagram", DIAGRAM, "basic.zw9");
        for (n, of) in [
            ("D", "L.Diagram"),
            ("Page", "L.MotorPage"),
            ("F1", "L.Starter"),
            ("F2", "L.Starter"),
            ("F3", "L.Starter"),
        ] {
            let (_, c) = cc::add_installed(&doc, machine, n, of).unwrap();
            apply_raw(&mut doc, vec![c]);
        }
        let (p, cs) = cm::add_assembly(&doc, AssemblyKind::Project, "P1", &["L".into()]).unwrap();
        apply_raw(&mut doc, cs);
        let root = cm::mechatronic_root_of(&doc, p).unwrap();
        let (m, cs) = cc::instantiate(&doc, root, "L.Machine", "M", None).unwrap();
        apply_raw(&mut doc, cs);
        let kid = |doc: &Document, n: &str| doc.children(m).find(|o| cm::name(o) == n).unwrap().id;
        // F1 last, F3 first.
        for (n, o) in [("F1", 3), ("F2", 2), ("F3", 1)] {
            let c = cc::set_value(&doc, kid(&doc, n), SORT_ORDER, &Datum::Int(o)).unwrap();
            apply_raw(&mut doc, vec![c]);
        }
        // ECU-063: clearing the page clears what the structure puts below it.
        let mut cleared = doc.clone();
        let cs = crate::config_param_def::clear_values(&doc, kid(&doc, "Page"));
        apply_raw(&mut cleared, cs);
        assert_eq!(
            cc::value(&cleared, kid(&cleared, "F2"), SORT_ORDER),
            Ok(Datum::Int(0))
        );
        let plan = plan(&doc, root, SORT_ORDER, "");
        assert_eq!(plan.template.as_deref(), Some("basic.zw9"));
        assert_eq!(plan.pages.len(), 1);
        let s = &plan.pages[0].sockets[0];
        assert_eq!((s.name.as_str(), s.value.as_str()), ("S1", "P"));
        let order: Vec<ObjectId> = s.fragments.iter().map(|f| f.placed.component).collect();
        assert_eq!(order, [kid(&doc, "F3"), kid(&doc, "F2"), kid(&doc, "F1")]);
        assert!(
            plan.pages[0]
                .placed
                .values
                .contains(&("Title".to_string(), "Motors".to_string()))
        );
        assert!(plan.messages.is_empty(), "{:?}", plan.messages);
        // A plug no socket takes is a message, not a failure.
        let c = cc::set_value(&doc, kid(&doc, "F2"), "EP", &Datum::Str("Q".into())).unwrap();
        apply_raw(&mut doc, vec![c]);
        let plan2 = super::plan(&doc, root, SORT_ORDER, "");
        assert_eq!(plan2.pages[0].sockets[0].fragments.len(), 2);
        assert_eq!(plan2.messages.len(), 1);
        // By name: a plug naming the page itself.
        let c = cc::set_value(&doc, kid(&doc, "F2"), "EP", &Datum::Str("Page".into())).unwrap();
        apply_raw(&mut doc, vec![c]);
        assert_eq!(
            super::plan(&doc, root, SORT_ORDER, "").pages[0].sockets[0]
                .fragments
                .len(),
            3
        );
    }

    /// A machine installing a schematic D (constants Plant, Location when `location`,
    /// supplementary fields, an identifier order), an abstract page with two derived pages and
    /// a fragment with a device code.
    fn schematic(location: bool) -> (Document, ObjectId) {
        let mut doc = Document::new();
        doc.insert(cm::new_model());
        let (lib, cs) = cm::add_assembly(
            &doc,
            AssemblyKind::Library,
            "L",
            &["Base".into(), "Schematic".into()],
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let class = |doc: &mut Document, n: &str, sup: &str, res: &str| {
            let (id, c) = cc::add_class(doc, lib, n, sup, &[]).unwrap();
            apply_raw(doc, vec![c]);
            if !res.is_empty() {
                apply_raw(doc, vec![set_resource(id, res)]);
            }
            id
        };
        let param = |doc: &mut Document, c: ObjectId, n: &str, ty: &str, f: &str| {
            let (_, ch) = cc::add_parameter(doc, c, n, ty, "", f).unwrap();
            apply_raw(doc, vec![ch]);
        };
        let machine = class(&mut doc, "Machine", cc::MECHATRONIC, "");
        apply_raw(&mut doc, cc::set_levels(machine, &[], true));
        let d = class(&mut doc, "Diagram", DIAGRAM, "basic.zw9");
        param(&mut doc, d, "Plant", "String", "Line 1");
        param(
            &mut doc,
            d,
            "SupplementaryFields",
            "Map",
            "=Map{Pair{1, '110 VAC'}, Pair{2, '230 VAC'}}",
        );
        param(&mut doc, d, "Prop_project_description", "String", "A line");
        param(
            &mut doc,
            d,
            "Prop_supplementary_field",
            "List",
            "=List{'ignored'}",
        );
        param(
            &mut doc,
            d,
            "FunctionDesignationOrder",
            "List",
            "=List{'3', Pair{'1', 'de_DE@Eins;en_US@One;'}}",
        );
        if location {
            param(&mut doc, d, "Location", "String", "");
        }
        let abstract_page = class(&mut doc, "AbstractPage", PAGE, "");
        apply_raw(&mut doc, vec![cc::set_abstract(abstract_page, true)]);
        param(
            &mut doc,
            abstract_page,
            "Title",
            "String",
            "=droot.$Plant + ' pages'",
        );
        param(
            &mut doc,
            abstract_page,
            "Numbering",
            "String",
            "=if dc.parameter('Location').isNull() then 'by number' else 'by location' endif",
        );
        param(&mut doc, abstract_page, "S1", "Socket", "P");
        let a = class(&mut doc, "PageA", "L.AbstractPage", "a.sschpm");
        class(&mut doc, "PageB", "L.AbstractPage", "b.sschpm");
        let frag = class(&mut doc, "Relay", FRAGMENT, "relay.sschwm");
        param(&mut doc, frag, "EP", "Plug", "P");
        param(&mut doc, frag, "FunctionCode", "String", "K");
        param(
            &mut doc,
            frag,
            "FunctionDesignation",
            "String",
            "=droot.$Plant.substring(0, 3)",
        );
        let _ = a;
        for (n, of) in [
            ("D", "L.Diagram"),
            ("PA", "L.PageA"),
            ("PB", "L.PageB"),
            ("F1", "L.Relay"),
        ] {
            let (_, c) = cc::add_installed(&doc, machine, n, of).unwrap();
            apply_raw(&mut doc, vec![c]);
        }
        let (p, cs) = cm::add_assembly(&doc, AssemblyKind::Project, "P1", &["L".into()]).unwrap();
        apply_raw(&mut doc, cs);
        let root = cm::mechatronic_root_of(&doc, p).unwrap();
        let (_, cs) = cc::instantiate(&doc, root, "L.Machine", "M", None).unwrap();
        apply_raw(&mut doc, cs);
        (doc, root)
    }

    fn names() -> Names {
        Names {
            property_prefix: "Prop_".into(),
            supplementary: "SupplementaryFields".into(),
            blocks: vec![(Block::FunctionDesignation, "FunctionDesignation".into())],
            code: "FunctionCode".into(),
            id_prefix: "FunctionPrefix".into(),
            counter: "FunctionCounter".into(),
            orders: vec![(
                Block::FunctionDesignation,
                "FunctionDesignationOrder".into(),
            )],
        }
    }

    #[test]
    fn a_schematic_class_needs_a_resource_unless_abstract() {
        // ECM-039 AC.
        let (doc, _) = schematic(false);
        let c = |n: &str| cc::class_named(&doc, n).unwrap();
        assert!(
            check_resource(&doc, c("L.AbstractPage")).is_ok(),
            "abstract"
        );
        assert!(check_resource(&doc, c("L.PageA")).is_ok(), "with its own");
        assert!(
            check_resource(&doc, c("L.Machine")).is_ok(),
            "not a schematic class"
        );
        let mut bare = doc.clone();
        let lib = cc::class_named(&doc, "L.Machine").unwrap().parent.unwrap();
        let (id, ch) = cc::add_class(&bare, lib, "Bare", PAGE, &[]).unwrap();
        apply_raw(&mut bare, vec![ch]);
        let e = check_resource(&bare, bare.get(id).unwrap()).unwrap_err();
        assert!(e.contains("resource"), "{e}");
        // A chapter needs none.
        let (ch_id, ch) = cc::add_class(&bare, lib, "Chap", CHAPTER, &[]).unwrap();
        apply_raw(&mut bare, vec![ch]);
        assert!(check_resource(&bare, bare.get(ch_id).unwrap()).is_ok());
        assert_eq!(
            class_kind(&bare, bare.get(ch_id).unwrap()),
            Some(Kind::Chapter)
        );
    }

    #[test]
    fn pages_inherit_formulas_and_read_the_schematic_through_the_structure() {
        // ECM-040 AC: both derived pages inherit the abstract page's formulas; ECM-047 AC:
        // they read the schematic's constant through droot; ECM-042 AC: with a location
        // parameter on the schematic the page formula branches to location numbering.
        for (location, numbering) in [(false, "by number"), (true, "by location")] {
            let (doc, root) = schematic(location);
            let plan = plan(&doc, root, SORT_ORDER, "");
            assert!(plan.messages.is_empty(), "{:?}", plan.messages);
            assert_eq!(plan.pages.len(), 2);
            let d = plan.diagram.unwrap();
            assert_eq!(plan.structure.roots, [d]);
            for p in &plan.pages {
                let v: std::collections::HashMap<_, _> = p.placed.values.iter().cloned().collect();
                assert_eq!(v["Title"], "Line 1 pages");
                assert_eq!(v["Numbering"], numbering);
                assert_eq!(plan.structure.parent(p.placed.component), Some(d));
            }
            let f = plan
                .pages
                .iter()
                .flat_map(|p| &p.sockets[0].fragments)
                .next()
                .unwrap();
            let v: std::collections::HashMap<_, _> = f.placed.values.iter().cloned().collect();
            assert_eq!(v["FunctionDesignation"], "Line");
        }
    }

    #[test]
    fn properties_identifiers_and_device_tags_from_parameters() {
        // ECM-041 AC: the Map fills supplementary fields 1 and 2 (and wins over the prefixed
        // property); ECA-039 AC: code K gives identifier K; ECA-046 AC: the list orders.
        let (doc, root) = schematic(false);
        let plan = plan(&doc, root, SORT_ORDER, "");
        let d = plan.diagram.unwrap();
        let (props, messages) = project_properties(&doc, &plan.structure, d, &names());
        assert!(messages.is_empty(), "{messages:?}");
        assert!(props.contains(&("supplementary_field".into(), 1, "110 VAC".into())));
        assert!(props.contains(&("supplementary_field".into(), 2, "230 VAC".into())));
        assert!(props.contains(&("project_description".into(), 0, "A line".into())));
        assert!(!props.iter().any(|(_, _, v)| v == "ignored"));
        let f = plan
            .pages
            .iter()
            .flat_map(|p| &p.sockets[0].fragments)
            .next()
            .unwrap()
            .placed
            .component;
        let b = blocks(&doc, &plan.structure, f, &names(), "Q12");
        assert!(b.contains(&(Block::Device, "K12".into())), "{b:?}");
        assert!(b.contains(&(Block::FunctionDesignation, "Line".into())));
        let (orders, messages) = order_lists(&doc, &plan.structure, d, &names());
        assert!(messages.is_empty());
        assert_eq!(
            orders,
            [(
                Block::FunctionDesignation,
                vec![
                    ("3".to_string(), String::new()),
                    ("1".to_string(), "de_DE@Eins;en_US@One;".to_string())
                ]
            )]
        );
    }

    #[test]
    fn the_default_comment_is_shown_for_empty_ones_only() {
        // ECA-037 AC: an edited comment keeps its text when the default changes.
        let mut a = Object::new(cc::CLASS_CLASS);
        let b = Object::new(cc::CLASS_CLASS);
        a.props
            .insert_raw(cm::COMMENT_KEY, 0, Value::Text("edited".into()));
        assert_eq!(shown_comment(&a, "first"), "edited");
        assert_eq!(shown_comment(&b, "first"), "first");
        assert_eq!(shown_comment(&a, "second"), "edited");
        assert_eq!(shown_comment(&b, "second"), "second");
    }

    #[test]
    fn a_null_value_generates_the_replacement() {
        // ECA-038 AC.
        let (mut doc, root) = schematic(false);
        let page = cc::class_named(&doc, "L.AbstractPage").unwrap().id;
        let (_, c) = cc::add_parameter(&doc, page, "Missing", "String", "", "=null").unwrap();
        apply_raw(&mut doc, vec![c]);
        let plan = plan(&doc, root, SORT_ORDER, "n/a");
        let v: std::collections::HashMap<_, _> =
            plan.pages[0].placed.values.iter().cloned().collect();
        assert_eq!(v["Missing"], "n/a");
        let plan = super::plan(&doc, root, SORT_ORDER, "");
        let v: std::collections::HashMap<_, _> =
            plan.pages[0].placed.values.iter().cloned().collect();
        assert_eq!(v["Missing"], "");
    }
}
