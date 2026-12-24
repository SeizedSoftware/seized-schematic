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

/// A fragment on a socket: the plug parameter's name (its macro's `#<Plug:…>` text), its
/// order and the sockets it offers to further fragments (ECC-013).
#[derive(Debug, Clone, PartialEq)]
pub struct Fragment {
    pub placed: Placed,
    pub plug: String,
    pub order: i64,
    pub sockets: Vec<Socket>,
}

/// A socket of a page or fragment: its parameter's name (the macro's `#<Socket:…>` text), its value and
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
    /// The page number its parameter gives (ECM-042); none: the next free one, or its
    /// chapter's next.
    pub number: Option<String>,
    /// The chapter it is sorted into (ECM-040).
    pub chapter: Option<ObjectId>,
}

impl Page {
    /// The fragments on the page, each before those plugged into it.
    pub fn fragments(&self) -> Vec<&Fragment> {
        let mut out = Vec::new();
        let mut stack: Vec<&Fragment> = Vec::new();
        stack.extend(self.sockets.iter().flat_map(|s| &s.fragments).rev());
        while let Some(f) = stack.pop() {
            out.push(f);
            stack.extend(f.sockets.iter().flat_map(|s| &s.fragments).rev());
        }
        out
    }
}

/// The parameter names and substitutes a schematic is planned with, as the model variables
/// give them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rules {
    /// The parameter ordering siblings (ECC-012).
    pub sort: String,
    /// What a null value generates (ECA-038).
    pub null: String,
    /// The parameter giving a page its number, and a chapter its first one (ECM-040,
    /// ECM-042); empty: none.
    pub page_number: String,
}

impl Default for Rules {
    fn default() -> Rules {
        Rules {
            sort: SORT_ORDER.into(),
            null: String::new(),
            page_number: String::new(),
        }
    }
}

/// What generating the project's schematic does (ADR-0175).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Plan {
    pub template: Option<String>,
    /// The schematic component whose template is used (ADR-0192: its parameters drive the
    /// project's properties and identifier order).
    pub diagram: Option<ObjectId>,
    /// The derived discipline structure: the schematic, its chapters, their pages, the
    /// pages' fragments.
    pub structure: Structure,
    pub pages: Vec<Page>,
    /// The first page number of each chapter that gives one (ECM-040).
    pub chapters: HashMap<ObjectId, String>,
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
        plan(doc, root, &Rules::default()).structure,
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

/// A page or fragment while its schematic is planned: what offers sockets, and where a
/// fragment is plugged in.
struct Member {
    id: ObjectId,
    /// A fragment's plug: its parameter's name and its value.
    plug: Option<(String, String)>,
    order: i64,
    /// The name and value of each socket.
    sockets: Vec<(String, String)>,
    /// The member and the socket of it this fragment is plugged into.
    on: Option<(usize, usize)>,
}

/// Component `id`'s place among its siblings: its sort parameter (ECC-012), 0 without one.
fn order_of(doc: &Document, id: ObjectId, sort_parameter: &str) -> i64 {
    match cc::value(doc, id, sort_parameter) {
        Ok(Datum::Int(i)) => i64::from(i),
        _ => 0,
    }
}

impl Member {
    fn new(doc: &Document, id: ObjectId, sort_parameter: &str) -> Member {
        let text = |n: &str| {
            cc::value(doc, id, n)
                .map(|d| text_of(doc, &d))
                .unwrap_or_default()
        };
        Member {
            id,
            plug: None,
            order: order_of(doc, id, sort_parameter),
            sockets: typed(doc, id, "Socket")
                .into_iter()
                .map(|s| (cm::name(s).to_string(), text(cm::name(s))))
                .collect(),
            on: None,
        }
    }
}

/// The socket among `members` that fragment `f`'s plug names (ECC-012): one of the plug's
/// value, else the first one of the component of that name; the nearest in the structure
/// wins. A fragment never plugs into itself or into what is plugged into it.
fn socket_for(doc: &Document, members: &[Member], f: usize) -> Option<(usize, usize)> {
    let (_, value) = members[f].plug.as_ref()?;
    let below_f = |k: usize| {
        std::iter::successors(Some(k), |x| members[*x].on.map(|(m, _)| m)).any(|x| x == f)
    };
    let open: Vec<(usize, &Member)> = members
        .iter()
        .enumerate()
        .filter(|(k, _)| !below_f(*k))
        .collect();
    let by_value: Vec<(usize, usize)> = open
        .iter()
        .flat_map(|(k, m)| {
            m.sockets
                .iter()
                .enumerate()
                .filter(|(_, (_, v))| !value.is_empty() && v == value)
                .map(|(s, _)| (*k, s))
        })
        .collect();
    let candidates = if by_value.is_empty() {
        open.iter()
            .filter(|(_, m)| !m.sockets.is_empty())
            .filter(|(_, m)| doc.get(m.id).is_some_and(|o| cm::name(o) == value))
            .map(|(k, _)| (*k, 0))
            .collect()
    } else {
        by_value
    };
    candidates
        .into_iter()
        .max_by_key(|(k, _)| closeness(doc, members[f].id, members[*k].id))
}

/// Builds the plan's pages from its members, evaluating the values in the derived structure.
struct Builder<'a> {
    doc: &'a Document,
    members: &'a [Member],
    structure: &'a Structure,
    null: &'a str,
    /// Placeholders share most of what they are calculated from, and the document stays as it is.
    cache: crate::config_formula::Cache,
    messages: Vec<String>,
}

impl Builder<'_> {
    fn placed(&mut self, id: ObjectId) -> Option<Placed> {
        let Some(resource) = resource(self.doc, id) else {
            self.messages.push(format!(
                "{}: its class references no file",
                cm::absolute_name(self.doc, id)
            ));
            return None;
        };
        Some(Placed {
            component: id,
            resource,
            values: values_in(
                self.doc,
                self.structure,
                &self.cache,
                id,
                self.null,
                &mut self.messages,
            ),
        })
    }

    /// The sockets of member `k` with the fragments plugged into them, in order.
    fn sockets(&mut self, k: usize) -> Vec<Socket> {
        let members = self.members;
        let mut out = Vec::new();
        for (s, (name, value)) in members[k].sockets.iter().enumerate() {
            let mut fragments = Vec::new();
            for (f, m) in on_socket(self.doc, members, (k, s)) {
                let Some(placed) = self.placed(m.id) else {
                    continue;
                };
                fragments.push(Fragment {
                    placed,
                    plug: m.plug.as_ref().map(|p| p.0.clone()).unwrap_or_default(),
                    order: m.order,
                    sockets: self.sockets(f),
                });
            }
            out.push(Socket {
                name: name.clone(),
                value: value.clone(),
                fragments,
            });
        }
        out
    }
}

/// The fragments plugged into socket `at`, by their sort parameter, then their name.
fn on_socket<'m>(
    doc: &Document,
    members: &'m [Member],
    at: (usize, usize),
) -> Vec<(usize, &'m Member)> {
    let mut v: Vec<(usize, &Member)> = members
        .iter()
        .enumerate()
        .filter(|(_, m)| m.on == Some(at))
        .collect();
    let name = |m: &Member| doc.get(m.id).map(|o| cm::name(o).to_string());
    v.sort_by(|(_, a), (_, b)| a.order.cmp(&b.order).then_with(|| name(a).cmp(&name(b))));
    v
}

/// The chapter component `id` belongs to (ECM-040): of `chapters`, the one installed in the
/// nearest component above it; the first of several there.
fn chapter_of(doc: &Document, chapters: &[(ObjectId, i64)], id: ObjectId) -> Option<ObjectId> {
    chain(doc, id).into_iter().find_map(|above| {
        chapters
            .iter()
            .map(|(c, _)| *c)
            .find(|c| *c != id && doc.get(*c).and_then(|o| o.parent) == Some(above))
    })
}

/// The schematic discipline structure below configuration root `root` (ADR-0175).
pub fn plan(doc: &Document, root: ObjectId, rules: &Rules) -> Plan {
    let mut out = Plan::default();
    let mut members: Vec<Member> = Vec::new();
    let mut chapters: Vec<(ObjectId, i64)> = Vec::new();
    for id in cc::structure(doc, root) {
        let label = || cm::absolute_name(doc, id);
        match kind_of(doc, id) {
            Some(Kind::Diagram) => {
                if out.template.is_none() {
                    out.template = resource(doc, id);
                    out.diagram = Some(id);
                }
            }
            Some(Kind::Chapter) => chapters.push((id, order_of(doc, id, &rules.sort))),
            Some(Kind::Page) => {
                // ECM-044: a page is not placed on anything.
                if !typed(doc, id, "Plug").is_empty() {
                    out.messages
                        .push(format!("{}: a page has no plug", label()));
                }
                members.push(Member::new(doc, id, &rules.sort));
            }
            Some(Kind::Fragment) => {
                let plugs = typed(doc, id, "Plug");
                let [plug] = plugs.as_slice() else {
                    out.messages
                        .push(format!("{}: a fragment has exactly one plug", label()));
                    continue;
                };
                let value = cc::value(doc, id, cm::name(plug))
                    .map(|d| text_of(doc, &d))
                    .unwrap_or_default();
                members.push(Member {
                    plug: Some((cm::name(plug).to_string(), value)),
                    ..Member::new(doc, id, &rules.sort)
                });
            }
            None => {}
        }
    }
    for f in 0..members.len() {
        let Some((_, value)) = members[f].plug.clone() else {
            continue;
        };
        members[f].on = socket_for(doc, &members, f);
        if members[f].on.is_none() {
            out.messages.push(format!(
                "{}: no page or fragment has the socket {value}",
                cm::absolute_name(doc, members[f].id)
            ));
        }
    }
    let s = arrange(doc, out.diagram, &chapters, &members);
    let number = |id: ObjectId| {
        param(doc, &s, id, &rules.page_number)
            .and_then(Result::ok)
            .map(|d| text_of(doc, &d).trim().to_string())
            .filter(|n| !n.is_empty())
    };
    for (c, _) in &chapters {
        out.chapters.extend(number(*c).map(|n| (*c, n)));
    }
    let mut b = Builder {
        doc,
        members: &members,
        structure: &s,
        null: &rules.null,
        cache: crate::config_formula::Cache::default(),
        messages: Vec::new(),
    };
    // The pages in the structure's order.
    for id in s.all() {
        let Some(k) = members.iter().position(|m| m.id == id && m.plug.is_none()) else {
            continue;
        };
        if let Some(placed) = b.placed(id) {
            let sockets = b.sockets(k);
            out.pages.push(Page {
                placed,
                sockets,
                number: number(id),
                chapter: s
                    .parent(id)
                    .filter(|p| chapters.iter().any(|(c, _)| c == p)),
            });
        }
    }
    out.messages.extend(b.messages);
    out.structure = s;
    out
}

/// The derived structure (ADR-0192): the schematic, its chapters and pages, the pages'
/// fragments; siblings by their sort parameter, equal ones as the model has them.
fn arrange(
    doc: &Document,
    diagram: Option<ObjectId>,
    chapters: &[(ObjectId, i64)],
    members: &[Member],
) -> Structure {
    let mut s = Structure::default();
    s.roots.extend(diagram);
    let mut siblings: Vec<(ObjectId, i64)> = chapters.to_vec();
    siblings.extend(
        members
            .iter()
            .filter(|m| m.plug.is_none())
            .map(|m| (m.id, m.order)),
    );
    siblings.sort_by_key(|(_, order)| *order);
    for (id, _) in siblings {
        // Two chapters side by side do not hold each other.
        let chapter = chapter_of(doc, chapters, id).filter(|c| {
            !chapters.iter().any(|(x, _)| *x == id)
                || doc.get(*c).map(|o| o.parent) != doc.get(id).map(|o| o.parent)
        });
        match chapter.or(diagram) {
            Some(p) => s.attach(id, p),
            None => s.roots.push(id),
        }
    }
    let mut open: Vec<usize> = (0..members.len())
        .filter(|k| members[*k].plug.is_none())
        .collect();
    while let Some(k) = open.pop() {
        for socket in 0..members[k].sockets.len() {
            for (f, m) in on_socket(doc, members, (k, socket)) {
                s.attach(m.id, members[k].id);
                open.push(f);
            }
        }
    }
    s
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

/// The properties component `id` sets (ECM-041, ADR-0192): the project's by the schematic,
/// a page's by its page component.
///
/// Each parameter named the prefix and a property key gives the property's slots: a String
/// slot 0, a List slots 1, 2, …, a Map from Integer index those slots. A parameter of type
/// `PropertyMap` gives any properties by their keys. The supplementary-fields Map wins for
/// `supplementary_field`; its keys are field numbers, or names of user-defined properties.
/// The result is (key, slot, text), with messages for values that cannot be used.
pub fn properties(
    doc: &Document,
    s: &Structure,
    id: ObjectId,
    names: &Names,
) -> (Vec<(String, u16, String)>, Vec<String>) {
    let label = cm::absolute_name(doc, id);
    let mut out: Vec<(String, u16, String)> = Vec::new();
    let mut messages = Vec::new();
    let Some(c) = doc
        .get(id)
        .and_then(|o| cc::class_named(doc, o.text(cc::OF_KEY)))
    else {
        return (out, messages);
    };
    let supplementary = param(doc, s, id, &names.supplementary);
    let prefix = names.property_prefix.trim();
    let mut given: Vec<(String, Datum)> = Vec::new();
    for p in cc::parameters(doc, c) {
        let n = cm::name(p);
        let key = n
            .strip_prefix(prefix)
            .filter(|k| !prefix.is_empty() && !k.is_empty());
        let map = cc::param_type(doc, p) == "PropertyMap";
        if key.is_none() && !map {
            continue;
        }
        match param(doc, s, id, n) {
            Some(Ok(Datum::Map(_, m))) if map => {
                given.extend(m.into_iter().map(|(k, v)| (text_of(doc, &k), v)));
            }
            Some(Ok(d)) => given.extend(key.map(|k| (k.to_string(), d))),
            Some(Err(e)) => messages.push(format!("{label}.{n}: {e}")),
            None => {}
        }
    }
    if supplementary.is_some() {
        given.retain(|(k, _)| k != SUPPLEMENTARY_FIELD);
    }
    match supplementary {
        Some(Ok(Datum::Map(v, m))) => {
            let (numbered, named): (Vec<_>, Vec<_>) =
                m.into_iter().partition(|(k, _)| index_of(k).is_some());
            given.push((SUPPLEMENTARY_FIELD.into(), Datum::Map(v, numbered)));
            given.extend(named.into_iter().map(|(k, v)| (text_of(doc, &k), v)));
        }
        Some(Ok(d)) => given.push((SUPPLEMENTARY_FIELD.into(), d)),
        Some(Err(e)) => messages.push(format!("{label}.{}: {e}", names.supplementary)),
        None => {}
    }
    for g in given {
        match slots(doc, vec![g]) {
            Ok(s) => out.extend(s),
            Err(e) => messages.push(format!("{label}: {e}")),
        }
    }
    (out, messages)
}

/// Property values `given`, by key, as (key, slot, text): a text fills slot 0, a list the
/// slots from 1, a map those its Integer keys name.
pub fn slots(
    doc: &Document,
    given: Vec<(String, Datum)>,
) -> Result<Vec<(String, u16, String)>, String> {
    let mut out = Vec::new();
    for (key, d) in given {
        for (slot, v) in indexed(doc, &d) {
            let k = slot.map_err(|k| format!("{key} takes Integer indexes, not {k}"))?;
            let slot = u16::try_from(k).map_err(|_| format!("{key} has no such index"))?;
            out.push((key.clone(), slot, text_of(doc, v)));
        }
    }
    Ok(out)
}

const SUPPLEMENTARY_FIELD: &str = "supplementary_field";

/// The property index map key `k` gives.
fn index_of(k: &Datum) -> Option<i64> {
    match k {
        Datum::Int(i) => Some(i64::from(*i)),
        Datum::Whole(i) => i64::try_from(*i).ok(),
        Datum::Str(t) => t.trim().parse().ok(),
        _ => None,
    }
}

/// The slots value `d` fills: a list's from 1, a map's by its keys (the key itself when it
/// is no index), any other slot 0.
fn indexed<'d>(doc: &Document, d: &'d Datum) -> Vec<(Result<i64, String>, &'d Datum)> {
    match d {
        Datum::List(l) | Datum::Bag(l) | Datum::Set(l) => l
            .iter()
            .enumerate()
            .map(|(k, v)| (Ok(k as i64 + 1), v))
            .collect(),
        Datum::Map(_, m) => m
            .iter()
            .map(|(k, v)| (index_of(k).ok_or_else(|| text_of(doc, k)), v))
            .collect(),
        other => vec![(Ok(0), other)],
    }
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
        let plan = plan(&doc, root, &Rules::default());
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
        let plan2 = super::plan(&doc, root, &Rules::default());
        assert_eq!(plan2.pages[0].sockets[0].fragments.len(), 2);
        assert_eq!(plan2.messages.len(), 1);
        // By name: a plug naming the page itself.
        let c = cc::set_value(&doc, kid(&doc, "F2"), "EP", &Datum::Str("Page".into())).unwrap();
        apply_raw(&mut doc, vec![c]);
        assert_eq!(
            super::plan(&doc, root, &Rules::default()).pages[0].sockets[0]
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
            let plan = plan(&doc, root, &Rules::default());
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
        let plan = plan(&doc, root, &Rules::default());
        let d = plan.diagram.unwrap();
        let (props, messages) = properties(&doc, &plan.structure, d, &names());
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
        let plan = plan(
            &doc,
            root,
            &Rules {
                null: "n/a".into(),
                ..Rules::default()
            },
        );
        let v: std::collections::HashMap<_, _> =
            plan.pages[0].placed.values.iter().cloned().collect();
        assert_eq!(v["Missing"], "n/a");
        let plan = super::plan(&doc, root, &Rules::default());
        let v: std::collections::HashMap<_, _> =
            plan.pages[0].placed.values.iter().cloned().collect();
        assert_eq!(v["Missing"], "");
    }
}
