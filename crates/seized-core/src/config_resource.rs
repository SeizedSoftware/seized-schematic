//! Discipline resources (T11.31; spec ECM-009, ECM-010, ECT-024, ECA-036, ECA-042, ECT-027):
//! the parameter interface a resource offers (a macro's placeholder variables, sockets and
//! plugs; a text resource's parameter sequences), components created from a folder of
//! resources with units for its subfolders, parameters resolved against a global and a
//! discipline unit, synchronization when a resource changed, internal resources, the macro
//! parameter structure, and capsules whose interface parameters keep their formulas.

use std::collections::BTreeMap;

use crate::command::{Change, apply_raw, remove_subtree};
use crate::config_component::{self as cc, Datum};
use crate::config_model as cm;
use crate::config_param_def as pd;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// A parameter created from its class's resource: synchronization may remove it (ECM-010).
pub const FROM_RESOURCE_KEY: &str = "config_parameter.from_resource";
/// An internalized resource's content (ECM-010), base64; the path keeps its file name.
pub const CONTENT_KEY: &str = "config_class.resource_content";

/// One parameter a resource offers: its name and type, and the default and comment a text
/// token gives it (ECM-043).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Offered {
    pub name: String,
    pub ty: String,
    pub default: String,
    pub comment: String,
    /// The only values it may take (ECM-043); empty: any.
    pub choices: Vec<String>,
    /// What a PLC resource makes of it (ADR-0193).
    pub kind: Option<crate::config_plc::Kind>,
}

/// What a resource offers (ECM-010): its parameters, by name, a description, and a
/// macro's parameter structure (ECA-042).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Interface {
    pub parameters: Vec<Offered>,
    pub description: String,
    pub structure: Option<Datum>,
}

fn text(t: &str) -> Datum {
    Datum::Str(t.into())
}

fn map(pairs: Vec<(&str, Datum)>) -> Datum {
    Datum::Map(
        crate::config_component::MapKind::Map,
        pairs.into_iter().map(|(k, v)| (text(k), v)).collect(),
    )
}

/// The interface of a macro file's document (ECT-024, ECA-042): the variables of its
/// placeholder objects as Strings, its `#<Socket:…>` texts as Sockets and `#<Plug:…>` texts
/// as Plugs, over all its variants, by name; its structure a list of one map per variant.
pub fn macro_interface(doc: &Document) -> Result<Interface, String> {
    let variants = crate::macros::variants(doc);
    if variants.is_empty() {
        return Err("The macro holds no variant".into());
    }
    let mut params: BTreeMap<String, String> = BTreeMap::new();
    let mut details: BTreeMap<String, (String, String)> = BTreeMap::new();
    let mut choices: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut structure = Vec::new();
    let mut description = String::new();
    for v in &variants {
        let Some(loaded) = crate::macros::load_variant(doc, v.letter) else {
            continue;
        };
        if description.is_empty() {
            description.clone_from(&v.description);
        }
        let mut markers = Vec::new();
        let mut variables = Vec::new();
        let mut sets = Vec::new();
        for o in &loaded.objects {
            if o.class == crate::placeholder::CLASS {
                let d = crate::placeholder::Data::of(o);
                // ECM-043: `#<Name>` takes a whole value set, which parameter Name chooses.
                if let Some(n) = crate::config_macro::value_set_parameter(o) {
                    params.entry(n.to_string()).or_insert("String".into());
                    let offered = choices.entry(n.to_string()).or_default();
                    for s in &d.sets {
                        if !offered.contains(&s.name) {
                            offered.push(s.name.clone());
                        }
                    }
                    sets.extend(d.sets.iter().map(|s| text(&s.name)));
                    continue;
                }
                for var in &d.variables {
                    params
                        .entry(var.name.clone())
                        .or_insert_with(|| "String".into());
                    variables.push(text(&var.name));
                }
                sets.extend(d.sets.iter().map(|s| text(&s.name)));
            }
            let t = o.text(crate::text::CONTENT_KEY);
            // ECM-043: `<Type:Name=Default//Comment>` in a text, each part but the name
            // optional; `#<…>` is a plug's or a socket's.
            for tok in text_tokens(t) {
                params.insert(tok.name.clone(), tok.ty.clone());
                details.insert(tok.name, (tok.default, tok.comment));
            }
            for (prefix, ty) in [("#<Socket:", "Socket"), ("#<Plug:", "Plug")] {
                let mut rest = t;
                while let Some(k) = rest.find(prefix) {
                    let after = &rest[k + prefix.len()..];
                    let Some(e) = after.find('>') else { break };
                    let name = after[..e].trim();
                    if cm::check_name(name).is_ok() {
                        params.insert(name.to_string(), ty.into());
                        markers.push(text(&format!("{prefix}{name}>")));
                    }
                    rest = &after[e + 1..];
                }
            }
        }
        structure.push(map(vec![
            ("variant", text(&v.letter.to_string())),
            ("description", text(&v.description)),
            (
                "representation",
                v.representation
                    .and_then(|r| i32::try_from(r).ok())
                    .map_or(Datum::Null, Datum::Int),
            ),
            ("markers", Datum::List(markers)),
            ("variables", Datum::List(variables)),
            ("valueSets", Datum::List(sets)),
        ]));
    }
    Ok(Interface {
        parameters: params
            .into_iter()
            .map(|(name, ty)| {
                let (mut default, comment) = details.remove(&name).unwrap_or_default();
                let choices = choices.remove(&name).unwrap_or_default();
                if default.is_empty() {
                    default = choices.first().cloned().unwrap_or_default();
                }
                Offered {
                    name,
                    ty,
                    default,
                    comment,
                    choices,
                    kind: None,
                }
            })
            .collect(),
        description,
        structure: Some(Datum::List(structure)),
    })
}

/// The parameter tokens of a macro text (ECM-043): `<Type:Name=Default//Comment>`, every
/// part but the name optional, type String and default and comment empty when not given;
/// `#<…>` is no such token.
pub fn text_tokens(text: &str) -> Vec<Offered> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(k) = rest.find('<') {
        let hash = k > 0 && rest[..k].ends_with('#');
        let after = &rest[k + 1..];
        let Some(e) = after.find('>') else { break };
        let inner = &after[..e];
        rest = &after[e + 1..];
        if hash {
            continue;
        }
        let (head, comment) = inner.split_once("//").unwrap_or((inner, ""));
        let (decl, default) = head.split_once('=').unwrap_or((head, ""));
        let (ty, name) = decl.split_once(':').unwrap_or(("", decl));
        let name = name.trim();
        if cm::check_name(name).is_ok() {
            out.push(Offered {
                name: name.to_string(),
                ty: match ty.trim() {
                    "" => "String".into(),
                    t => t.to_string(),
                },
                default: default.trim().to_string(),
                comment: comment.trim().to_string(),
                choices: Vec::new(),
                kind: None,
            });
        }
    }
    out
}

/// `text` with the parameter tokens ([`text_tokens`]) whose value `value` knows replaced by
/// it (ECM-012); none when there is no such token.
pub fn fill_tokens(text: &str, value: impl Fn(&str) -> Option<String>) -> Option<String> {
    let (mut out, mut rest, mut any) = (String::new(), text, false);
    while let Some(k) = rest.find('<') {
        let Some(e) = rest[k..].find('>').map(|e| k + e) else {
            break;
        };
        let value = text_tokens(&rest[k..=e])
            .first()
            .filter(|_| !rest[..k].ends_with('#'))
            .and_then(|t| value(&t.name));
        out.push_str(&rest[..k]);
        match value {
            Some(v) => {
                out.push_str(&v);
                any = true;
            }
            None => out.push_str(&rest[k..=e]),
        }
        rest = &rest[e + 1..];
    }
    out.push_str(rest);
    any.then_some(out)
}

/// The interface of a text resource (ECM-036): its parameter sequences as their types
/// (String if none), defaults and comments, the first of each name; in a PLC discipline the
/// type slot gives the variable kind first (ADR-0193).
pub fn text_interface(
    text: &str,
    parser: &crate::config_text_discipline::Parser,
    plc: bool,
) -> Interface {
    let mut parameters: Vec<Offered> = Vec::new();
    for s in crate::config_text_discipline::sequences(text, parser) {
        if parameters.iter().any(|p| p.name == s.name) {
            continue;
        }
        let (kind, ty) = if plc {
            let (k, t) = crate::config_plc::split_type(s.ty.as_deref());
            (Some(k), t)
        } else {
            (None, s.ty)
        };
        // A quoted text default is the text: the quotes mark it, as in a formula.
        let default = s.default.unwrap_or_default();
        let default = default
            .strip_prefix('\'')
            .and_then(|x| x.strip_suffix('\''))
            .unwrap_or(&default)
            .to_string();
        parameters.push(Offered {
            name: s.name,
            ty: ty.unwrap_or_else(|| "String".into()),
            default,
            comment: s.comment.unwrap_or_default(),
            kind,
            ..Offered::default()
        });
    }
    Interface {
        parameters,
        ..Interface::default()
    }
}

/// How the parameters of a resource are resolved (ECA-036).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Resolution {
    /// The unit searched first, by absolute name; empty for none.
    pub global_unit: String,
    /// The discipline's parameter unit, by absolute name, where missing ones are created.
    pub discipline_unit: String,
    /// Create a missing parameter's definition in the discipline unit.
    pub create_parameters: bool,
    /// Create the discipline unit when it is missing.
    pub create_units: bool,
    /// ECA-042: the parameter receiving a macro's structure; empty: none.
    pub structure_parameter: String,
}

/// A model being changed step by step, with the changes made.
pub struct Work {
    pub doc: Document,
    pub changes: Vec<Change>,
    pub messages: Vec<String>,
}

impl Work {
    pub fn new(doc: &Document) -> Work {
        Work {
            doc: doc.clone(),
            changes: Vec::new(),
            messages: Vec::new(),
        }
    }

    fn apply(&mut self, cs: Vec<Change>) {
        apply_raw(&mut self.doc, cs.clone());
        self.changes.extend(cs);
    }
}

/// The unit of absolute name `name`, created with the units above it below their library
/// when `create` (ECA-036).
fn unit(w: &mut Work, name: &str, create: bool) -> Result<Option<ObjectId>, String> {
    if name.trim().is_empty() {
        return Ok(None);
    }
    if let Some(o) = crate::config_action::named(&w.doc, name.trim())
        .filter(|o| o.class == cm::UNIT_CLASS || o.class == cm::ASSEMBLY_CLASS)
    {
        return Ok(Some(o.id));
    }
    if !create {
        return Ok(None);
    }
    let mut parts = name.trim().split('.');
    let lib = parts.next().unwrap_or_default();
    let mut cur = cm::assemblies(&w.doc, cm::AssemblyKind::Library)
        .into_iter()
        .find(|a| cm::name(a) == lib)
        .map(|a| a.id)
        .ok_or_else(|| format!("There is no library {lib} for the unit {name}"))?;
    for p in parts {
        let existing = w
            .doc
            .children(cur)
            .find(|o| o.class == cm::UNIT_CLASS && cm::name(o) == p)
            .map(|o| o.id);
        cur = match existing {
            Some(u) => u,
            None => {
                let (u, cs) = cm::add_unit(&w.doc, cur, p, "")?;
                w.apply(cs);
                u
            }
        };
    }
    Ok(Some(cur))
}

/// Parameter `id`'s selection values become those its resource offers (ECM-043).
fn set_choices(id: ObjectId, choices: &[String]) -> Change {
    Change::set(
        id,
        pd::RESOURCE_SELECTION_KEY,
        Value::Text(choices.join("\n")),
    )
}

/// The changes giving class `class` parameter `p` (ECA-036): attached to the definition of
/// its name in the global unit, else in the discipline unit, else to one created there when
/// allowed, else a parameter of the class itself; marked as coming from the resource.
fn add_offered(w: &mut Work, class: ObjectId, p: &Offered, res: &Resolution) -> Result<(), String> {
    if cc::parameters(&w.doc, w.doc.get(class).ok_or("The class is gone")?)
        .iter()
        .any(|x| cm::name(x) == p.name)
    {
        return Ok(());
    }
    let visible_def = |doc: &Document, unit: &str| {
        let n = format!("{}.{}", unit.trim(), p.name);
        pd::named(doc, &n)
            .filter(|d| cm::visible(doc, class, d.id))
            .map(|_| n)
    };
    let mut def = [&res.global_unit, &res.discipline_unit]
        .iter()
        .filter(|u| !u.trim().is_empty())
        .find_map(|u| visible_def(&w.doc, u));
    if def.is_none()
        && res.create_parameters
        && let Some(u) = unit(w, &res.discipline_unit, res.create_units)?
    {
        let (_, c) = pd::add_definition(&w.doc, u, &p.name, &p.ty, "")?;
        w.apply(vec![c]);
        def = visible_def(&w.doc, &res.discipline_unit);
        if def.is_none() {
            w.messages.push(format!(
                "{}: {} is not visible from the class",
                p.name, res.discipline_unit
            ));
        }
    }
    let (id, c) = match &def {
        Some(d) => pd::attach(&w.doc, class, d, &p.default)?,
        None => cc::add_parameter(&w.doc, class, &p.name, &p.ty, &p.comment, &p.default)?,
    };
    w.apply(vec![
        c,
        Change::set(id, FROM_RESOURCE_KEY, Value::Bool(true)),
    ]);
    if !p.choices.is_empty() {
        w.apply(vec![set_choices(id, &p.choices)]);
    }
    if let Some(k) = p.kind {
        w.apply(vec![crate::config_plc::set_kind(id, k)]);
    }
    Ok(())
}

/// The parameters the sequences of `text` name and class `class` lacks (ECM-036), resolved as
/// `res` says: created in its unit when it names one, else on the class.
pub fn parameters_from_text(
    doc: &Document,
    class: ObjectId,
    text: &str,
    parser: &crate::config_text_discipline::Parser,
    plc: bool,
    res: &Resolution,
) -> Result<Vec<Change>, String> {
    doc.get(class)
        .filter(|o| o.class == cc::CLASS_CLASS)
        .ok_or("Parameters are created on a class")?;
    let mut w = Work::new(doc);
    adopt(&mut w, class, &text_interface(text, parser, plc), res)?;
    Ok(w.changes)
}

/// Class `class` given interface `iface`'s parameters (ECM-009, ECA-036) and, when asked,
/// the macro's structure (ECA-042).
pub fn adopt(
    w: &mut Work,
    class: ObjectId,
    iface: &Interface,
    res: &Resolution,
) -> Result<(), String> {
    for p in &iface.parameters {
        add_offered(w, class, p, res)?;
    }
    if let (false, Some(s)) = (res.structure_parameter.trim().is_empty(), &iface.structure) {
        let name = res.structure_parameter.trim();
        let c = w.doc.get(class).ok_or("The class is gone")?;
        let existing = cc::parameters(&w.doc, c)
            .into_iter()
            .find(|p| cm::name(p) == name)
            .map(|p| p.id);
        let f = crate::config_formula::literal_formula(s)
            .ok_or("The macro structure holds a component")?;
        match existing {
            Some(p) => w.apply(vec![Change::set(p, cc::FORMULA_KEY, Value::Text(f))]),
            None => {
                let (_, ch) = cc::add_parameter(&w.doc, class, name, "List", "", &f)?;
                w.apply(vec![ch]);
            }
        }
    }
    Ok(())
}

/// One resource of a folder to create a component from (ECM-009).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// The resource, as the component will reference it.
    pub resource: String,
    /// The units below the target, from the resource's subfolders.
    pub units: Vec<String>,
    pub name: String,
    /// The superclass.
    pub class: String,
    /// Whether a component of the name is there already.
    pub existing: bool,
}

/// The kind of data source file `file` makes, by its extension (ECM-026).
fn source_kind(file: &str) -> Option<crate::config_source::Kind> {
    use crate::config_source::Kind;
    let ext = std::path::Path::new(file).extension()?;
    match ext.to_string_lossy().to_lowercase().as_str() {
        "csv" => Some(Kind::Csv),
        "sqlite" | "sqlite3" | "db" | "db3" => Some(Kind::Sqlite),
        "odb" => Some(Kind::Office),
        _ => None,
    }
}

/// The default superclass of a resource by its extension: page macros pages, window macros
/// fragments; data files data sources, pictures images; none for other files (they are left to choose).
pub fn default_class(file: &str) -> Option<&'static str> {
    let ext = std::path::Path::new(file)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())?;
    match ext.as_str() {
        "sschpm" => Some(crate::config_discipline::PAGE),
        "sschwm" | "ema" => Some(crate::config_discipline::FRAGMENT),
        _ if source_kind(file).is_some() => Some(DATA_SOURCE),
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "ico" => Some(IMAGE),
        _ => None,
    }
}

/// What rows are created as besides components (ECM-026, ECM-027): their class column.
pub const DATA_SOURCE: &str = "Data source";
pub const IMAGE: &str = "Image";

/// The rows for resources `files` (paths relative to the folder, `/`-separated, with the
/// resource each is referenced as) under library or unit `at` (ECM-009): named after the
/// file, its folders as units, `existing` when the unit holds a class of the name.
pub fn rows(doc: &Document, at: ObjectId, files: &[(String, String)]) -> Vec<Row> {
    files
        .iter()
        .filter_map(|(rel, resource)| {
            let parts: Vec<&str> = rel.split('/').filter(|p| !p.is_empty()).collect();
            let (file, folders) = parts.split_last()?;
            let name = std::path::Path::new(file)
                .file_stem()?
                .to_string_lossy()
                .replace(|c: char| !c.is_alphanumeric() && c != '_', "_");
            let units: Vec<String> = folders
                .iter()
                .map(|f| f.replace(|c: char| !c.is_alphanumeric() && c != '_', "_"))
                .collect();
            let mut parent = Some(at);
            for u in &units {
                parent = parent.and_then(|p| {
                    doc.children(p)
                        .find(|o| o.class == cm::UNIT_CLASS && cm::name(o) == u)
                        .map(|o| o.id)
                });
            }
            let existing = parent.is_some_and(|p| doc.children(p).any(|o| cm::name(o) == name));
            Some(Row {
                resource: resource.clone(),
                units,
                name,
                class: default_class(file).unwrap_or_default().to_string(),
                existing,
            })
        })
        .collect()
}

/// Components for `rows` under library or unit `at` (ECM-009): units for their folders, a
/// class per row deriving its class, referencing its resource, with the parameters its
/// interface offers. Rows of an existing component, or without a class, are left out with a
/// message. `interface` reads a row's resource.
pub fn create(
    doc: &Document,
    at: ObjectId,
    rows: &[Row],
    res: &Resolution,
    interface: &mut dyn FnMut(&Row) -> Result<Interface, String>,
) -> Result<Work, String> {
    let mut w = Work::new(doc);
    for r in rows {
        if r.existing {
            w.messages
                .push(format!("{}: there is a component of the name", r.name));
            continue;
        }
        if r.class.trim().is_empty() {
            w.messages.push(format!("{}: no class chosen", r.resource));
            continue;
        }
        let mut parent = at;
        for u in &r.units {
            let existing = w
                .doc
                .children(parent)
                .find(|o| o.class == cm::UNIT_CLASS && cm::name(o) == u)
                .map(|o| o.id);
            parent = match existing {
                Some(x) => x,
                None => {
                    let (x, cs) = cm::add_unit(&w.doc, parent, u, "")?;
                    w.apply(cs);
                    x
                }
            };
        }
        let made = match r.class.as_str() {
            IMAGE => Some(crate::config_source::add_image(
                &w.doc,
                parent,
                &r.name,
                &r.resource,
            )?),
            DATA_SOURCE => {
                let Some(kind) = source_kind(&r.resource) else {
                    w.messages
                        .push(format!("{}: no file of a data source", r.resource));
                    continue;
                };
                let (id, c) = crate::config_source::add_source(&w.doc, parent, &r.name, kind)?;
                w.apply(vec![c]);
                let file = Value::Text(r.resource.clone());
                Some((id, Change::set(id, crate::config_source::FILE_KEY, file)))
            }
            _ => None,
        };
        if let Some((_, c)) = made {
            w.apply(vec![c]);
            continue;
        }
        let (class, c) = cc::add_class(&w.doc, parent, &r.name, &r.class, &[])?;
        w.apply(vec![
            c,
            crate::config_discipline::set_resource(class, &r.resource),
        ]);
        match interface(r) {
            Ok(iface) => {
                if !iface.description.is_empty() {
                    w.apply(vec![Change::set(
                        class,
                        cm::COMMENT_KEY,
                        Value::Text(iface.description.clone()),
                    )]);
                }
                adopt(&mut w, class, &iface, res)?;
            }
            Err(e) => w.messages.push(format!("{}: {e}", r.resource)),
        }
    }
    Ok(w)
}

/// What synchronizing a class with its changed resource changes (ECM-010).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Diff {
    pub class: ObjectId,
    pub added: Vec<Offered>,
    /// Parameters from the resource it no longer offers.
    pub removed: Vec<String>,
    pub unchanged: Vec<String>,
    /// Parameters whose selection values the resource offers differently (ECM-043).
    pub choices: Vec<(String, Vec<String>)>,
    pub description: (String, String),
}

impl Diff {
    pub fn is_empty(&self) -> bool {
        self.added.is_empty()
            && self.removed.is_empty()
            && self.choices.is_empty()
            && self.description.0 == self.description.1
    }
}

fn own_parameters(doc: &Document, class: ObjectId) -> Vec<&Object> {
    doc.children(class)
        .filter(|o| o.class == cc::PARAMETER_CLASS)
        .collect()
}

/// The difference between class `class`'s parameters and its resource's interface
/// `iface`: what it offers that the class lacks is added; parameters that came from the
/// resource and are no longer offered are removed; the class's own others stay.
pub fn diff(doc: &Document, class: ObjectId, iface: &Interface) -> Result<Diff, String> {
    let c = doc
        .get(class)
        .filter(|o| o.class == cc::CLASS_CLASS)
        .ok_or("Synchronizing works on classes")?;
    let all: Vec<String> = cc::parameters(doc, c)
        .iter()
        .map(|p| cm::name(p).to_string())
        .collect();
    let offered: Vec<&str> = iface.parameters.iter().map(|p| p.name.as_str()).collect();
    let mut d = Diff {
        class,
        description: (
            c.text(cm::COMMENT_KEY).to_string(),
            iface.description.clone(),
        ),
        ..Diff::default()
    };
    if iface.description.is_empty() {
        d.description.1.clone_from(&d.description.0);
    }
    for p in &iface.parameters {
        if all.contains(&p.name) {
            if own_parameters(doc, class).iter().any(|o| {
                cm::name(o) == p.name && o.text(pd::RESOURCE_SELECTION_KEY) != p.choices.join("\n")
            }) {
                d.choices.push((p.name.clone(), p.choices.clone()));
            }
            d.unchanged.push(p.name.clone());
        } else {
            d.added.push(p.clone());
        }
    }
    for p in own_parameters(doc, class) {
        let n = cm::name(p);
        if p.get(FROM_RESOURCE_KEY).and_then(Value::as_bool) == Some(true) && !offered.contains(&n)
        {
            d.removed.push(n.to_string());
        }
    }
    Ok(d)
}

/// Applies `d` (ECM-010: "save" in the synchronization view).
pub fn apply(doc: &Document, d: &Diff, res: &Resolution) -> Result<Work, String> {
    let mut w = Work::new(doc);
    for n in &d.removed {
        if let Some(p) = own_parameters(&w.doc, d.class)
            .into_iter()
            .find(|p| cm::name(p) == n)
            .map(|p| p.id)
        {
            let cs = remove_subtree(&w.doc, p);
            w.apply(cs);
        }
    }
    for p in &d.added {
        add_offered(&mut w, d.class, p, res)?;
    }
    for (n, choices) in &d.choices {
        if let Some(id) = own_parameters(&w.doc, d.class)
            .into_iter()
            .find(|p| cm::name(p) == n)
            .map(|p| p.id)
        {
            w.apply(vec![set_choices(id, choices)]);
        }
    }
    if d.description.0 != d.description.1 {
        w.apply(vec![Change::set(
            d.class,
            cm::COMMENT_KEY,
            Value::Text(d.description.1.clone()),
        )]);
    }
    Ok(w)
}

/// The property naming the file of `o`, when it is managed as a resource: a discipline
/// component's (ECM-010), a file data source's (ECM-026) or an image's (ECM-027).
pub fn path_key(o: &Object) -> Option<&'static str> {
    use crate::config_source as cs;
    match o.class.as_str() {
        cc::CLASS_CLASS => Some(crate::config_discipline::RESOURCE_KEY),
        cs::IMAGE_CLASS => Some(cs::IMAGE_FILE_KEY),
        cs::SOURCE_CLASS => cs::Kind::of(o.text(cs::KIND_KEY))
            .is_some_and(cs::Kind::is_file)
            .then_some(cs::FILE_KEY),
        _ => None,
    }
}

/// The file object `id` names, empty when it names none.
pub fn path(doc: &Document, id: ObjectId) -> String {
    doc.get(id)
        .and_then(|o| path_key(o).map(|k| o.text(k).trim().to_string()))
        .unwrap_or_default()
}

/// Everything of `scope` (a library, unit, class, data source or image) that has a file, for
/// taking files into the model and out of it: the resource classes, file sources and images.
pub fn with_files(doc: &Document, scope: ObjectId) -> Vec<ObjectId> {
    let mut out: Vec<ObjectId> = doc
        .subtree(scope)
        .into_iter()
        .filter(|id| !path(doc, *id).is_empty())
        .collect();
    out.sort_by_key(|c| cm::absolute_name(doc, *c));
    out
}

/// The resource classes of `scope` (a library, unit or class) that reference a resource,
/// for synchronizing (ECM-010).
pub fn resource_classes(doc: &Document, scope: ObjectId) -> Vec<ObjectId> {
    let mut out = Vec::new();
    let mut todo = vec![scope];
    while let Some(id) = todo.pop() {
        if let Some(o) = doc.get(id)
            && o.class == cc::CLASS_CLASS
            && !o
                .text(crate::config_discipline::RESOURCE_KEY)
                .trim()
                .is_empty()
        {
            out.push(id);
        }
        todo.extend(
            doc.children(id)
                .filter(|o| o.class == cm::UNIT_CLASS || o.class == cc::CLASS_CLASS)
                .map(|o| o.id),
        );
    }
    out.sort_by_key(|c| cm::absolute_name(doc, *c));
    out
}

/// ECM-010: internalizing class `class`'s resource with its content `bytes`.
pub fn internalize(class: ObjectId, bytes: &[u8]) -> Change {
    use base64::Engine;
    Change::set(
        class,
        CONTENT_KEY,
        Value::Text(base64::engine::general_purpose::STANDARD.encode(bytes)),
    )
}

/// The internal content of class `class`'s resource, if it is internal.
pub fn internal(doc: &Document, class: ObjectId) -> Option<Result<Vec<u8>, String>> {
    use base64::Engine;
    let t = doc.get(class)?.text(CONTENT_KEY);
    (!t.is_empty()).then(|| {
        base64::engine::general_purpose::STANDARD
            .decode(t)
            .map_err(|e| format!("The internal resource is damaged: {e}"))
    })
}

/// ECM-010: externalizing the file of `id` to `path`: the content dropped, the path
/// referenced.
pub fn externalize(doc: &Document, id: ObjectId, path: &str) -> Vec<Change> {
    let Some(key) = doc.get(id).and_then(path_key) else {
        return Vec::new();
    };
    vec![
        Change::set(id, CONTENT_KEY, Value::Text(String::new())),
        Change::set(id, key, Value::Text(path.into())),
    ]
}

/// ECT-027: capsule class `capsule` given a parameter of the same name and type for every
/// parameter of its installed component `installed`, whose values become references to
/// them (`=mc.$Name`); the capsule's parameters keep their formulas when the installed
/// component's class is synchronized.
pub fn add_interface_parameters(
    doc: &Document,
    capsule: ObjectId,
    installed: ObjectId,
) -> Result<Vec<Change>, String> {
    let i = doc
        .get(installed)
        .filter(|o| o.class == cc::INSTALLED_CLASS && o.parent == Some(capsule))
        .ok_or("The capsule installs no such component")?;
    let class = cc::class_named(doc, i.text(cc::OF_KEY)).ok_or("The installed class is gone")?;
    let mut w = Work::new(doc);
    let capsule_obj = doc.get(capsule).ok_or("The capsule is gone")?;
    let have: Vec<String> = cc::parameters(doc, capsule_obj)
        .iter()
        .map(|p| cm::name(p).to_string())
        .collect();
    for p in cc::parameters(doc, class) {
        let n = cm::name(p).to_string();
        if !have.contains(&n) {
            let (_, c) = cc::add_parameter(&w.doc, capsule, &n, &cc::param_type(doc, p), "", "")?;
            w.apply(vec![c]);
        }
        let c = cc::set_installed_value(&w.doc, installed, &n, &format!("=mc.${n}"))?;
        w.apply(vec![c]);
    }
    Ok(w.changes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config_model::AssemblyKind;

    fn library() -> (Document, ObjectId) {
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
        (doc, lib)
    }

    fn offered(names: &[(&str, &str)]) -> Interface {
        Interface {
            parameters: names
                .iter()
                .map(|(n, t)| Offered {
                    name: (*n).into(),
                    ty: (*t).into(),
                    ..Offered::default()
                })
                .collect(),
            ..Interface::default()
        }
    }

    fn param<'d>(doc: &'d Document, class: &str, n: &str) -> &'d Object {
        let c = cc::class_named(doc, class).unwrap();
        cc::parameters(doc, c)
            .into_iter()
            .find(|p| cm::name(p) == n)
            .unwrap_or_else(|| panic!("{class} has no {n}"))
    }

    #[test]
    fn parameters_resolve_against_the_global_then_the_discipline_unit() {
        // ECA-036 AC: Position from the pool, Location from the ECAD unit, Page created there.
        let (mut doc, lib) = library();
        for (u, p) in [("Parameter_pool", "Position"), ("ECAD", "Location")] {
            let (unit, cs) = cm::add_unit(&doc, lib, u, "").unwrap();
            apply_raw(&mut doc, cs);
            let (_, c) = pd::add_definition(&doc, unit, p, "String", "").unwrap();
            apply_raw(&mut doc, vec![c]);
        }
        let (class, c) =
            cc::add_class(&doc, lib, "Sheet", crate::config_discipline::PAGE, &[]).unwrap();
        apply_raw(&mut doc, vec![c]);
        let res = Resolution {
            global_unit: "L.Parameter_pool".into(),
            discipline_unit: "L.ECAD".into(),
            create_parameters: true,
            create_units: true,
            structure_parameter: String::new(),
        };
        let mut w = Work::new(&doc);
        adopt(
            &mut w,
            class,
            &offered(&[
                ("Position", "String"),
                ("Location", "String"),
                ("Page", "String"),
            ]),
            &res,
        )
        .unwrap();
        let d = &w.doc;
        let def = |n: &str| param(d, "L.Sheet", n).text(pd::DEFINITION_KEY).to_string();
        assert_eq!(def("Position"), "L.Parameter_pool.Position");
        assert_eq!(def("Location"), "L.ECAD.Location");
        assert_eq!(def("Page"), "L.ECAD.Page");
        assert!(
            pd::named(d, "L.ECAD.Page").is_some(),
            "created in the discipline unit"
        );
        // Without creating on demand a missing one is the class's own.
        let res = Resolution {
            create_parameters: false,
            ..res
        };
        let mut w = Work::new(&doc);
        adopt(&mut w, class, &offered(&[("Other", "Integer")]), &res).unwrap();
        let p = param(&w.doc, "L.Sheet", "Other");
        assert_eq!(p.text(pd::DEFINITION_KEY), "");
        assert_eq!(cc::param_type(&w.doc, p), "Integer");
        // A discipline unit created on demand, with its parent units.
        let res = Resolution {
            global_unit: String::new(),
            discipline_unit: "L.Parameters.ECAD".into(),
            create_parameters: true,
            create_units: true,
            structure_parameter: String::new(),
        };
        let mut w = Work::new(&doc);
        adopt(&mut w, class, &offered(&[("Fresh", "String")]), &res).unwrap();
        assert!(pd::named(&w.doc, "L.Parameters.ECAD.Fresh").is_some());
    }

    #[test]
    fn a_folder_of_macros_gives_components_in_units() {
        // ECM-009 AC: five macros in two subfolders give five components in two units.
        let (doc, lib) = library();
        let files: Vec<(String, String)> = [
            "Page/Page.sschpm",
            "PLC_Inputs/Sensor1.sschwm",
            "PLC_Inputs/Sensor2.sschwm",
            "PLC_Inputs/Sensor3.sschwm",
            "PLC_Inputs/Sensor 4.sschwm",
        ]
        .iter()
        .map(|f| ((*f).to_string(), format!("macros/{f}")))
        .collect();
        let rows = rows(&doc, lib, &files);
        assert_eq!(rows.len(), 5);
        assert_eq!(rows[0].class, crate::config_discipline::PAGE);
        assert_eq!(rows[4].name, "Sensor_4");
        let res = Resolution::default();
        let w = create(&doc, lib, &rows, &res, &mut |r| {
            Ok(if r.name == "Page" {
                Interface {
                    description: "A page".into(),
                    ..offered(&[("Functiontext1", "String"), ("Input1", "Socket")])
                }
            } else {
                offered(&[("DT", "String"), ("IP", "Plug")])
            })
        })
        .unwrap();
        let d = &w.doc;
        let units: Vec<&str> = d
            .children(lib)
            .filter(|o| o.class == cm::UNIT_CLASS)
            .map(cm::name)
            .collect();
        assert_eq!(units.len(), 2, "{units:?}");
        let classes = d.of_class(cc::CLASS_CLASS).count();
        assert_eq!(classes, 5);
        assert_eq!(
            cc::param_type(d, param(d, "L.Page.Page", "Input1")),
            "Socket"
        );
        assert_eq!(
            cc::param_type(d, param(d, "L.PLC_Inputs.Sensor2", "IP")),
            "Plug"
        );
        assert_eq!(
            d.get(cc::class_named(d, "L.Page.Page").unwrap().id)
                .unwrap()
                .text(cm::COMMENT_KEY),
            "A page"
        );
        // Again: every row is there already now.
        let again = super::rows(d, lib, &files);
        assert!(again.iter().all(|r| r.existing));
        let w2 = create(d, lib, &again, &res, &mut |_| Ok(Interface::default())).unwrap();
        assert_eq!(w2.messages.len(), 5);
        assert!(w2.changes.is_empty());
    }

    #[test]
    fn synchronizing_adds_and_removes_what_the_resource_changed() {
        // ECM-010 AC: a parameter added to the resource shows as added and is applied on
        // save; one it no longer offers is removed; the class's own others stay. ECT-027 AC:
        // a capsule's formulas survive the re-synchronization. ECA-042 AC: the structure
        // parameter is a list.
        let (mut doc, lib) = library();
        let (class, c) =
            cc::add_class(&doc, lib, "Sensor", crate::config_discipline::FRAGMENT, &[]).unwrap();
        apply_raw(&mut doc, vec![c]);
        let res = Resolution {
            structure_parameter: "MacroStructure".into(),
            ..Resolution::default()
        };
        let first = Interface {
            structure: Some(Datum::List(vec![map(vec![("variant", text("A"))])])),
            ..offered(&[("DT", "String"), ("IP", "Plug")])
        };
        let mut w = Work::new(&doc);
        adopt(&mut w, class, &first, &res).unwrap();
        let mut doc = w.doc;
        let (_, c) = cc::add_parameter(&doc, class, "Manual", "Integer", "", "1").unwrap();
        apply_raw(&mut doc, vec![c]);
        let s = param(&doc, "L.Sensor", "MacroStructure");
        assert_eq!(cc::param_type(&doc, s), "List");
        // A capsule installing the sensor, with a formula on its interface parameter.
        let (capsule, c) = cc::add_class(&doc, lib, "SensorCapsule", cc::MECHATRONIC, &[]).unwrap();
        apply_raw(&mut doc, vec![c]);
        let (inst, c) = cc::add_installed(&doc, capsule, "Sensor", "L.Sensor").unwrap();
        apply_raw(&mut doc, vec![c]);
        let cs = add_interface_parameters(&doc, capsule, inst).unwrap();
        apply_raw(&mut doc, cs);
        let dt = param(&doc, "L.SensorCapsule", "DT").id;
        apply_raw(
            &mut doc,
            vec![Change::set(
                dt,
                cc::FORMULA_KEY,
                Value::Text("='B' + 1".into()),
            )],
        );
        assert_eq!(
            cc::installed_values(&doc, inst)
                .into_iter()
                .find(|(n, _)| n == "DT")
                .map(|(_, v)| v),
            Some("=mc.$DT".to_string())
        );
        // The resource changed: IP gone, Pos new.
        let changed = offered(&[("DT", "String"), ("Pos", "Integer")]);
        let d = diff(&doc, class, &changed).unwrap();
        assert_eq!(d.added, changed.parameters[1..].to_vec());
        assert_eq!(d.removed, ["IP"]);
        assert_eq!(d.unchanged, ["DT"]);
        let w = apply(&doc, &d, &res).unwrap();
        let doc = w.doc;
        let c = cc::class_named(&doc, "L.Sensor").unwrap();
        let names: Vec<&str> = cc::parameters(&doc, c)
            .iter()
            .map(|p| cm::name(p))
            .collect();
        assert!(
            names.contains(&"Pos") && !names.contains(&"IP") && names.contains(&"Manual"),
            "{names:?}"
        );
        assert_eq!(
            param(&doc, "L.SensorCapsule", "DT").text(cc::FORMULA_KEY),
            "='B' + 1"
        );
        assert!(diff(&doc, class, &changed).unwrap().is_empty());
        // The structure's literal reads back as the same value.
        let f = crate::config_formula::literal_formula(&Datum::List(vec![
            map(vec![("a", text("it's"))]),
            Datum::Int(2),
        ]))
        .unwrap();
        assert_eq!(
            crate::config_formula::evaluate(&doc, class, &f).unwrap(),
            Datum::List(vec![map(vec![("a", text("it's"))]), Datum::Int(2)])
        );
    }

    #[test]
    fn internal_resources_round_trip() {
        let (mut doc, lib) = library();
        let (class, c) =
            cc::add_class(&doc, lib, "Page1", crate::config_discipline::PAGE, &[]).unwrap();
        apply_raw(
            &mut doc,
            vec![c, crate::config_discipline::set_resource(class, "p.sschpm")],
        );
        assert!(internal(&doc, class).is_none());
        apply_raw(&mut doc, vec![internalize(class, b"\x00macro\xff")]);
        assert_eq!(internal(&doc, class), Some(Ok(b"\x00macro\xff".to_vec())));
        let out = externalize(&doc, class, "lib/p.sschpm");
        apply_raw(&mut doc, out);
        assert!(internal(&doc, class).is_none());
        assert_eq!(
            crate::config_discipline::resource(&doc, class),
            None,
            "a class is no instance"
        );
        assert_eq!(
            doc.get(class)
                .unwrap()
                .text(crate::config_discipline::RESOURCE_KEY),
            "lib/p.sschpm"
        );
        assert_eq!(resource_classes(&doc, lib), [class]);
    }

    #[test]
    fn text_tokens_are_filled() {
        let v = |n: &str| (n == "ID").then(|| "P-7".to_string());
        assert_eq!(
            fill_tokens(
                "Project <String:ID=x//The project>, <ID> <Other> #<Plug:ID>",
                v
            ),
            Some("Project P-7, P-7 <Other> #<Plug:ID>".into())
        );
        assert_eq!(fill_tokens("a < b and <Other>", v), None);
    }

    #[test]
    fn text_tokens_give_parameter_details() {
        // ECM-043: `<Type:Name=Default//Comment>`, each part but the name optional; `#<…>`
        // is a plug's or socket's.
        let toks = text_tokens("a <Integer:Count=3//How many> b <Plain> #<Plug:IP> <bad name>");
        assert_eq!(
            toks,
            [
                Offered {
                    name: "Count".into(),
                    ty: "Integer".into(),
                    default: "3".into(),
                    comment: "How many".into(),
                    ..Offered::default()
                },
                Offered {
                    name: "Plain".into(),
                    ty: "String".into(),
                    ..Offered::default()
                },
            ]
        );
        // Adopted with its default and comment.
        let (mut doc, lib) = library();
        let (class, c) =
            cc::add_class(&doc, lib, "Box", crate::config_discipline::FRAGMENT, &[]).unwrap();
        apply_raw(&mut doc, vec![c]);
        let mut w = Work::new(&doc);
        let iface = Interface {
            parameters: toks,
            ..Interface::default()
        };
        adopt(&mut w, class, &iface, &Resolution::default()).unwrap();
        let p = param(&w.doc, "L.Box", "Count");
        assert_eq!(p.text(cc::FORMULA_KEY), "3");
        assert_eq!(p.text(cm::COMMENT_KEY), "How many");
    }
}
