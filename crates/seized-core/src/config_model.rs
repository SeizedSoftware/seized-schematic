//! The configurator model (T11.1, ADR-0172; spec ECM-001, ECM-003, ECA-058): the model root,
//! its assemblies (libraries and configurator projects) with the libraries they import, the
//! units that structure them, the system libraries built into the program, absolute names,
//! and the model connection option.

use crate::command::Change;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// The model's root: what makes a database a model file.
pub const MODEL_CLASS: &str = "config_model";
pub const ASSEMBLY_CLASS: &str = "config_assembly";
pub const UNIT_CLASS: &str = "config_unit";
/// The root of a project's (or a project unit's) mechatronic structure (ECM-003).
pub const MECHATRONIC_CLASS: &str = "config_mechatronic";
/// Every model object's name and comment.
pub const NAME_KEY: &str = "config.name";
pub const COMMENT_KEY: &str = "config.comment";
/// An assembly's kind ([`AssemblyKind::key`]) and the libraries it imports, one per line.
pub const KIND_KEY: &str = "config_assembly.kind";
pub const IMPORTS_KEY: &str = "config_assembly.imports";

/// A library's reuse tier ([`Tier::key`]).
pub const TIER_KEY: &str = "config_assembly.tier";

/// How far a library is meant to be reused (ECC-009).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tier {
    /// For the whole company.
    Standard,
    /// Complete sample configurations, for the whole company.
    Prototype,
    /// For one type of machine.
    MachineType,
    /// For one project.
    Project,
}

impl Tier {
    pub const ALL: [Tier; 4] = [
        Tier::Standard,
        Tier::Prototype,
        Tier::MachineType,
        Tier::Project,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Tier::Standard => "standard",
            Tier::Prototype => "prototype",
            Tier::MachineType => "machine_type",
            Tier::Project => "project",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Tier::Standard => "Standard library",
            Tier::Prototype => "Prototype library",
            Tier::MachineType => "Machine-type library",
            Tier::Project => "Project-special library",
        }
    }

    pub fn of(key: &str) -> Option<Tier> {
        Tier::ALL.into_iter().find(|t| t.key() == key)
    }
}

/// The tier library `o` is given; none until one is.
pub fn tier(o: &Object) -> Option<Tier> {
    Tier::of(o.text(TIER_KEY))
}

/// Where the reuse tiers are not kept (ECC-009, a soft rule): a project-special library that
/// several projects use, and a library that builds on one of a narrower tier.
pub fn tier_problems(doc: &Document) -> Vec<(ObjectId, String)> {
    let mut out = Vec::new();
    let libraries = assemblies(doc, AssemblyKind::Library);
    let projects = assemblies(doc, AssemblyKind::Project);
    for l in &libraries {
        let Some(t) = tier(l) else { continue };
        if t == Tier::Project {
            let users: Vec<&str> = projects
                .iter()
                .filter(|p| reachable(doc, p.id).iter().any(|n| n == name(l)))
                .map(|p| name(p))
                .collect();
            if users.len() > 1 {
                out.push((
                    l.id,
                    format!(
                        "{} is a library for one project, but {} use it",
                        name(l),
                        users.join(", ")
                    ),
                ));
            }
        }
        for i in imports(l) {
            let Some(other) = library_named(doc, &i) else {
                continue;
            };
            // A prototype shows complete configurations, so standard and prototype
            // libraries may build on each other.
            let reach = |t: Tier| t.max(Tier::Prototype);
            if let Some(o) = tier(other)
                && reach(o) > reach(t)
            {
                out.push((
                    l.id,
                    format!(
                        "{} ({}) builds on {i} ({}), which is for less",
                        name(l),
                        t.label(),
                        o.label()
                    ),
                ));
            }
        }
    }
    out
}

/// The model file's extension.
pub const EXTENSION: &str = "sscm";

/// An assembly: a library of the modular system, or a configurator project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssemblyKind {
    Library,
    Project,
}

impl AssemblyKind {
    pub fn key(self) -> &'static str {
        match self {
            AssemblyKind::Library => "library",
            AssemblyKind::Project => "project",
        }
    }

    pub fn of(key: &str) -> Option<AssemblyKind> {
        [AssemblyKind::Library, AssemblyKind::Project]
            .into_iter()
            .find(|k| k.key() == key)
    }
}

/// A system library (ECM-001): built into the program, read-only, offering object types to
/// derive from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SystemLibrary {
    pub name: &'static str,
    pub label: &'static str,
    pub types: &'static [&'static str],
}

/// The system libraries (ECM-001).
pub const SYSTEM_LIBRARIES: &[SystemLibrary] = &[
    SystemLibrary {
        name: "Base",
        label: "Base engineering objects",
        types: &["MechatronicComponent", "Parameter", "Interface", "Unit"],
    },
    SystemLibrary {
        name: "Schematic",
        label: "Schematic",
        types: &[
            "SchematicDiscipline",
            "Chapter",
            "PageMacro",
            "WindowMacro",
            "Placeholder",
        ],
    },
    SystemLibrary {
        name: "Layout3d",
        label: "3D layout",
        types: &[
            "LayoutDiscipline",
            "LayoutMacro",
            "LayoutSpace",
            "Enclosure",
            "EnclosurePart",
            "Plane",
            "MountingPanel",
            "FreeMountingPanel",
            "Area",
            "Cutout",
            "WireDuct",
            "MountingRail",
            "BusBarSystem",
            "Device",
        ],
    },
    SystemLibrary {
        name: "Plc",
        label: "PLC",
        types: &["PlcDiscipline", "PlcCard", "PlcAddress", "FunctionBlock"],
    },
    SystemLibrary {
        name: "DataSource",
        label: "Data sources",
        types: &["DataSource", "Query"],
    },
    SystemLibrary {
        name: "MediaSource",
        label: "Media sources",
        types: &["MediaSource", "Image"],
    },
    SystemLibrary {
        name: "Text",
        label: "Text documents",
        types: &["TextDiscipline", "TextModule"],
    },
    SystemLibrary {
        name: "JobServer",
        label: "Job server",
        types: &["Job", "JobDefinition"],
    },
];

pub fn system_library(name: &str) -> Option<&'static SystemLibrary> {
    SYSTEM_LIBRARIES.iter().find(|l| l.name == name)
}

/// The name rule: a letter, then letters, digits or `_`.
pub fn check_name(name: &str) -> Result<(), String> {
    let mut chars = name.chars();
    match chars.next() {
        None => Err("A name is needed".into()),
        Some(c) if !c.is_alphabetic() => Err(format!("{name}: a name starts with a letter")),
        _ if !chars.all(|c| c.is_alphanumeric() || c == '_') => {
            Err(format!("{name}: a name holds only letters, digits and _"))
        }
        _ => Ok(()),
    }
}

/// A new model root.
pub fn new_model() -> Object {
    Object::new(MODEL_CLASS)
}

/// The model's root.
pub fn root(doc: &Document) -> Option<&Object> {
    doc.of_class(MODEL_CLASS).find(|o| o.parent.is_none())
}

pub fn name(o: &Object) -> &str {
    o.text(NAME_KEY)
}

pub fn kind(o: &Object) -> Option<AssemblyKind> {
    AssemblyKind::of(o.text(KIND_KEY))
}

/// The model's assemblies of `kind` by name: the library or project catalog (ECM-001).
pub fn assemblies(doc: &Document, kind: AssemblyKind) -> Vec<&Object> {
    let Some(r) = root(doc) else {
        return Vec::new();
    };
    let mut v: Vec<&Object> = doc
        .children(r.id)
        .filter(|o| o.class == ASSEMBLY_CLASS && self::kind(o) == Some(kind))
        .collect();
    v.sort_by(|a, b| name(a).cmp(name(b)));
    v
}

/// How a catalogue lists what is below a node (ECA-029): units first, then the other
/// objects, each group alphabetical or in the order it was made (ids are time-ordered).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CatalogueOrder {
    pub units_alphabetical: bool,
    pub objects_alphabetical: bool,
}

impl Default for CatalogueOrder {
    fn default() -> Self {
        CatalogueOrder {
            units_alphabetical: true,
            objects_alphabetical: true,
        }
    }
}

impl CatalogueOrder {
    /// `objects` in this order.
    pub fn sort(self, mut objects: Vec<&Object>) -> Vec<&Object> {
        objects.sort_by(|a, b| {
            let (ua, ub) = (a.class == UNIT_CLASS, b.class == UNIT_CLASS);
            let alphabetical = if ua {
                self.units_alphabetical
            } else {
                self.objects_alphabetical
            };
            ub.cmp(&ua).then_with(|| {
                if ua == ub && alphabetical {
                    name(a).cmp(name(b)).then(a.id.cmp(&b.id))
                } else {
                    a.id.cmp(&b.id)
                }
            })
        });
        objects
    }
}

/// Assembly `o`'s imports, in order.
pub fn imports(o: &Object) -> Vec<String> {
    o.text(IMPORTS_KEY)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(String::from)
        .collect()
}

/// The model's library named `n`.
pub fn library_named<'d>(doc: &'d Document, n: &str) -> Option<&'d Object> {
    assemblies(doc, AssemblyKind::Library)
        .into_iter()
        .find(|o| name(o) == n)
}

/// Checks `imports` for assembly `name`: each a system library or another library of the
/// model, once.
fn check_imports(doc: &Document, own: &str, imports: &[String]) -> Result<(), String> {
    for (k, i) in imports.iter().enumerate() {
        if i == own {
            return Err(format!("{own} cannot import itself"));
        }
        if imports[..k].contains(i) {
            return Err(format!("{i} is imported twice"));
        }
        if system_library(i).is_none() && library_named(doc, i).is_none() {
            return Err(format!("There is no library named {i}"));
        }
        if closure(doc, vec![i.clone()]).iter().any(|n| n == own) {
            return Err(format!(
                "{i} imports {own} already: the imports would form a cycle"
            ));
        }
    }
    Ok(())
}

fn mechatronic_root(parent: ObjectId) -> Object {
    let mut m = Object::new(MECHATRONIC_CLASS);
    m.parent = Some(parent);
    m
}

/// `imports` with the system libraries the others need, which a project imports by itself
/// (ECM-004).
fn with_system_libraries(doc: &Document, imports: &[String]) -> Vec<String> {
    let mut out = imports.to_vec();
    for n in closure(doc, imports.to_vec()) {
        if system_library(&n).is_some() && !out.contains(&n) {
            out.push(n);
        }
    }
    out
}

/// The changes deleting library or project `id` with everything in it (ECM-005); refused for
/// a library others import.
pub fn delete_assembly(doc: &Document, id: ObjectId) -> Result<Vec<Change>, String> {
    let a = doc
        .get(id)
        .filter(|o| o.class == ASSEMBLY_CLASS)
        .ok_or("No such library or project")?;
    let users: Vec<&str> = [AssemblyKind::Library, AssemblyKind::Project]
        .into_iter()
        .flat_map(|k| assemblies(doc, k))
        .filter(|o| {
            kind(a) == Some(AssemblyKind::Library) && imports(o).iter().any(|i| i == name(a))
        })
        .map(name)
        .collect();
    if !users.is_empty() {
        return Err(format!(
            "{} is imported by {}; remove those imports first",
            name(a),
            users.join(", ")
        ));
    }
    fn below(doc: &Document, id: ObjectId, out: &mut Vec<Change>) {
        for k in doc.children(id) {
            below(doc, k.id, out);
        }
        out.push(Change::Remove(id));
    }
    let mut out = Vec::new();
    below(doc, id, &mut out);
    Ok(out)
}

/// The libraries of `edges` in columns (ECM-004: the drawn graph): each to the right of all
/// that import it.
pub fn graph_columns(edges: &[(String, String)]) -> Vec<Vec<String>> {
    let mut column: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for (a, b) in edges {
        column.entry(a).or_default();
        column.entry(b).or_default();
    }
    // Imports form no cycle, so this settles after as many rounds as the longest chain; the
    // bound only guards against a damaged model.
    for _ in 0..column.len() {
        let mut moved = false;
        for (a, b) in edges {
            let least = column[a.as_str()] + 1;
            if column[b.as_str()] < least {
                column.insert(b, least);
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    let mut out = vec![Vec::new(); column.values().max().map_or(0, |m| m + 1)];
    for (n, c) in column {
        out[c].push(n.to_string());
    }
    out
}

/// A new library or project `name` importing `imports` (ECM-001): the name follows the rule
/// and no assembly has it; a project gets its mechatronic root (ECM-003).
pub fn add_assembly(
    doc: &Document,
    kind: AssemblyKind,
    name: &str,
    imports: &[String],
) -> Result<(ObjectId, Vec<Change>), String> {
    let r = root(doc).ok_or("No model is open")?;
    let name = name.trim();
    check_name(name)?;
    if doc
        .children(r.id)
        .any(|o| o.class == ASSEMBLY_CLASS && self::name(o) == name)
    {
        return Err(format!(
            "There is a library or project named {name} already"
        ));
    }
    check_imports(doc, name, imports)?;
    let imports = match kind {
        AssemblyKind::Library => imports.to_vec(),
        AssemblyKind::Project => with_system_libraries(doc, imports),
    };
    let mut a = Object::new(ASSEMBLY_CLASS);
    a.parent = Some(r.id);
    a.props.insert_raw(NAME_KEY, 0, Value::Text(name.into()));
    a.props
        .insert_raw(KIND_KEY, 0, Value::Text(kind.key().into()));
    a.props
        .insert_raw(IMPORTS_KEY, 0, Value::Text(imports.join("\n")));
    let id = a.id;
    let mut out = vec![Change::Insert(a)];
    if kind == AssemblyKind::Project {
        out.push(Change::Insert(mechatronic_root(id)));
    }
    Ok((id, out))
}

/// The changes setting library `id`'s imports.
pub fn set_imports(doc: &Document, id: ObjectId, imports: &[String]) -> Result<Change, String> {
    let o = doc
        .get(id)
        .filter(|o| o.class == ASSEMBLY_CLASS)
        .ok_or("No such library")?;
    check_imports(doc, name(o), imports)?;
    let imports = match kind(o) {
        Some(AssemblyKind::Project) => with_system_libraries(doc, imports),
        _ => imports.to_vec(),
    };
    Ok(Change::set(
        id,
        IMPORTS_KEY,
        Value::Text(imports.join("\n")),
    ))
}

/// The assembly `id` lies in (itself for an assembly).
pub fn assembly_of(doc: &Document, id: ObjectId) -> Option<&Object> {
    let mut cur = doc.get(id)?;
    loop {
        if cur.class == ASSEMBLY_CLASS {
            return Some(cur);
        }
        cur = doc.get(cur.parent?)?;
    }
}

/// New unit `name` under assembly or unit `parent` (ECM-003): the name follows the rule and
/// is unique among the parent's units; in a project the unit has its own mechatronic root.
pub fn add_unit(
    doc: &Document,
    parent: ObjectId,
    name: &str,
    comment: &str,
) -> Result<(ObjectId, Vec<Change>), String> {
    let p = doc
        .get(parent)
        .filter(|o| o.class == ASSEMBLY_CLASS || o.class == UNIT_CLASS)
        .ok_or("A unit goes into a library, a project or a unit")?;
    let name = name.trim();
    check_name(name)?;
    if doc
        .children(p.id)
        .any(|o| o.class == UNIT_CLASS && self::name(o) == name)
    {
        return Err(format!("There is a unit named {name} here already"));
    }
    let mut u = Object::new(UNIT_CLASS);
    u.parent = Some(parent);
    u.props.insert_raw(NAME_KEY, 0, Value::Text(name.into()));
    if !comment.trim().is_empty() {
        u.props
            .insert_raw(COMMENT_KEY, 0, Value::Text(comment.trim().into()));
    }
    let id = u.id;
    let mut out = vec![Change::Insert(u)];
    if assembly_of(doc, parent).and_then(kind) == Some(AssemblyKind::Project) {
        out.push(Change::Insert(mechatronic_root(id)));
    }
    Ok((id, out))
}

/// The units directly under `parent`, by name.
pub fn units(doc: &Document, parent: ObjectId) -> Vec<&Object> {
    let mut v: Vec<&Object> = doc
        .children(parent)
        .filter(|o| o.class == UNIT_CLASS)
        .collect();
    v.sort_by(|a, b| name(a).cmp(name(b)));
    v
}

/// The mechatronic root of project or project unit `id` (ECM-003).
pub fn mechatronic_root_of(doc: &Document, id: ObjectId) -> Option<ObjectId> {
    doc.children(id)
        .find(|o| o.class == MECHATRONIC_CLASS)
        .map(|o| o.id)
}

/// Object `id`'s absolute name (ADR-0172): its named ancestors' names from its assembly
/// down, joined with `.`.
pub fn absolute_name(doc: &Document, id: ObjectId) -> String {
    let mut parts = Vec::new();
    let mut cur = doc.get(id);
    while let Some(o) = cur {
        if !name(o).is_empty() {
            parts.push(name(o).to_string());
        }
        if o.class == ASSEMBLY_CLASS {
            break;
        }
        cur = o.parent.and_then(|p| doc.get(p));
    }
    parts.reverse();
    parts.join(".")
}

/// The imported-libraries view's edges (ECM-001): each library to each library it imports.
pub fn import_edges(doc: &Document) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for kind in [AssemblyKind::Library, AssemblyKind::Project] {
        for a in assemblies(doc, kind) {
            for i in imports(a) {
                out.push((name(a).to_string(), i));
            }
        }
    }
    out
}

/// The object types assembly `id` may derive from (ECM-001): those of the system libraries
/// it imports, directly or through the model's libraries it imports, as (library, type).
pub fn derivable_types(doc: &Document, id: ObjectId) -> Vec<(&'static str, &'static str)> {
    let mut out: Vec<(&'static str, &'static str)> = reachable(doc, id)
        .iter()
        .filter_map(|n| system_library(n))
        .flat_map(|s| s.types.iter().map(|t| (s.name, *t)))
        .collect();
    out.sort();
    out
}

/// The libraries assembly `id` imports, directly or through the model's libraries it
/// imports (ECC-009: its modular system), sorted.
pub fn reachable(doc: &Document, id: ObjectId) -> Vec<String> {
    closure(doc, doc.get(id).map(imports).unwrap_or_default())
}

/// `names` with every library they import, directly or not, sorted.
fn closure(doc: &Document, names: Vec<String>) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    let mut todo = names;
    while let Some(n) = todo.pop() {
        if seen.contains(&n) {
            continue;
        }
        if let Some(l) = library_named(doc, &n) {
            todo.extend(imports(l));
        }
        seen.push(n);
    }
    seen.sort();
    seen
}

/// The libraries chosen in the creation wizard with those they depend on (ECM-004:
/// selecting a library marks every library it imports).
pub fn with_dependencies(doc: &Document, chosen: &[String]) -> Vec<String> {
    closure(doc, chosen.to_vec())
}

/// The imported-libraries graph of assembly `id` (ECM-004): its edges as (importer,
/// imported); with `direct_only` only the assembly's own imports, else every import among
/// the libraries it reaches.
pub fn import_graph(doc: &Document, id: ObjectId, direct_only: bool) -> Vec<(String, String)> {
    let Some(a) = doc.get(id) else {
        return Vec::new();
    };
    let mut out: Vec<(String, String)> = imports(a)
        .into_iter()
        .map(|i| (name(a).to_string(), i))
        .collect();
    if !direct_only {
        for n in reachable(doc, id) {
            if let Some(l) = library_named(doc, &n) {
                out.extend(imports(l).into_iter().map(|i| (n.clone(), i)));
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Whether object `target` (a class) can be used from `from` (ECC-009): it lies in the
/// same assembly or in a library `from`'s assembly reaches.
pub fn visible(doc: &Document, from: ObjectId, target: ObjectId) -> bool {
    let (Some(a), Some(t)) = (assembly_of(doc, from), assembly_of(doc, target)) else {
        return false;
    };
    a.id == t.id || reachable(doc, a.id).iter().any(|n| n == name(t))
}

/// The model connection option (ECA-058).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Connection {
    /// No option: the model file chosen before.
    Remembered,
    /// `empty`: a model in memory with only the system libraries.
    Empty,
    /// `any`: a file asked for at start.
    Any,
    /// A model file, read-only unless `;mode=read-write` follows.
    File { path: String, read_write: bool },
    /// `server://<host>/<name>`: a model on the server the program is connected to, read-only
    /// unless `;mode=read-write` follows (ADR-0289).
    Server {
        host: String,
        name: String,
        read_write: bool,
    },
}

/// What the address of a model on a server begins with.
pub const SERVER_SCHEME: &str = "server://";

/// Parses the connection option's text (environment and path variables already expanded).
pub fn parse_connection(text: &str) -> Result<Connection, String> {
    let t = text.trim();
    match t {
        "" => return Ok(Connection::Remembered),
        "empty" => return Ok(Connection::Empty),
        "any" => return Ok(Connection::Any),
        _ => {}
    }
    let mut parts = t.split(';');
    let first = parts.next().unwrap_or_default().trim();
    let path = match first.split_once(':') {
        // A scheme, not a drive letter (`C:\…`).
        Some((scheme, rest)) if scheme.len() > 1 => match scheme {
            "file" => rest.trim_start_matches("//"),
            "server" => rest.trim_start_matches("//"),
            other => return Err(format!("Unknown model connection scheme {other}")),
        },
        _ => first,
    };
    let mut read_write = false;
    for opt in parts {
        match opt.trim().split_once('=') {
            Some(("mode", "read-write")) => read_write = true,
            Some(("mode", "read-only")) => read_write = false,
            // ECA-058's validation and initial-plus-selection options need nothing here: an
            // older file is migrated when opened writable.
            Some(("validate" | "initial", _)) => {}
            _ => return Err(format!("Unknown model connection option {opt}")),
        }
    }
    if path.is_empty() {
        return Err("The model connection names no file".into());
    }
    if first.starts_with("server:") {
        let (host, name) = path
            .split_once('/')
            .filter(|(h, n)| !h.is_empty() && !n.is_empty())
            .ok_or("A model on a server is written server://host/name")?;
        return Ok(Connection::Server {
            host: host.to_string(),
            name: name.to_string(),
            read_write,
        });
    }
    Ok(Connection::File {
        path: path.to_string(),
        read_write,
    })
}

/// `path` first in history `history` (one per line), each once, at most `max` (ECM-002).
pub fn remember(history: &str, path: &str, max: usize) -> String {
    std::iter::once(path)
        .chain(history.lines().map(str::trim).filter(|l| *l != path))
        .filter(|l| !l.is_empty())
        .take(max)
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;

    fn model() -> Document {
        let mut doc = Document::new();
        doc.insert(new_model());
        doc
    }

    #[test]
    fn catalogues_list_units_alphabetically_or_as_made() {
        // ECA-029 AC: with alphabetical sort on, library units list A–Z.
        let mut doc = model();
        let (lib, cs) = add_assembly(&doc, AssemblyKind::Library, "L", &[]).unwrap();
        apply_raw(&mut doc, cs);
        for n in ["Motors", "Axes", "Sensors"] {
            let (_, cs) = add_unit(&doc, lib, n, "").unwrap();
            apply_raw(&mut doc, cs);
        }
        let names = |order: CatalogueOrder| -> Vec<String> {
            order
                .sort(doc.children(lib).collect())
                .into_iter()
                .map(|o| name(o).to_string())
                .collect()
        };
        assert_eq!(
            names(CatalogueOrder::default()),
            ["Axes", "Motors", "Sensors"]
        );
        let made = CatalogueOrder {
            units_alphabetical: false,
            objects_alphabetical: true,
        };
        assert_eq!(names(made), ["Motors", "Axes", "Sensors"]);
    }

    #[test]
    fn a_library_importing_the_schematic_library_can_derive_its_types() {
        // ECM-001 AC.
        let mut doc = model();
        let (lib, cs) =
            add_assembly(&doc, AssemblyKind::Library, "Feeder", &["Schematic".into()]).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(
            import_edges(&doc),
            [("Feeder".to_string(), "Schematic".to_string())]
        );
        let types = derivable_types(&doc, lib);
        assert!(types.contains(&("Schematic", "PageMacro")));
        assert!(!types.iter().any(|(l, _)| *l == "Plc"));
        // Through a library that imports it.
        let (p, cs) =
            add_assembly(&doc, AssemblyKind::Project, "Order1", &["Feeder".into()]).unwrap();
        apply_raw(&mut doc, cs);
        assert!(derivable_types(&doc, p).contains(&("Schematic", "WindowMacro")));
        assert!(add_assembly(&doc, AssemblyKind::Library, "Feeder", &[]).is_err());
        assert!(add_assembly(&doc, AssemblyKind::Library, "1x", &[]).is_err());
        assert!(add_assembly(&doc, AssemblyKind::Library, "X", &["Nope".into()]).is_err());
        assert!(set_imports(&doc, lib, &["Feeder".into()]).is_err());
        assert_eq!(
            assemblies(&doc, AssemblyKind::Project)
                .iter()
                .map(|o| name(o))
                .collect::<Vec<_>>(),
            ["Order1"]
        );
    }

    #[test]
    fn a_project_unit_has_its_own_mechatronic_root() {
        // ECM-003 AC.
        let mut doc = model();
        let (p, cs) = add_assembly(&doc, AssemblyKind::Project, "Plant", &[]).unwrap();
        apply_raw(&mut doc, cs);
        assert!(mechatronic_root_of(&doc, p).is_some());
        let (u, cs) = add_unit(&doc, p, "Hall2", "second hall").unwrap();
        apply_raw(&mut doc, cs);
        let m = mechatronic_root_of(&doc, u).unwrap();
        assert_ne!(Some(m), mechatronic_root_of(&doc, p));
        let (inner, cs) = add_unit(&doc, u, "Line_A", "").unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(absolute_name(&doc, inner), "Plant.Hall2.Line_A");
        assert!(add_unit(&doc, p, "Hall2", "").is_err());
        assert!(add_unit(&doc, m, "X", "").is_err());
        // A library's units have no mechatronic root.
        let (l, cs) = add_assembly(&doc, AssemblyKind::Library, "Lib", &[]).unwrap();
        apply_raw(&mut doc, cs);
        let (lu, cs) = add_unit(&doc, l, "Motors", "").unwrap();
        apply_raw(&mut doc, cs);
        assert!(mechatronic_root_of(&doc, lu).is_none());
    }

    #[test]
    fn projects_import_what_they_need_and_assemblies_go_unless_used() {
        // ECM-004, ECM-005, ECC-009.
        let mut doc = model();
        let add = |doc: &mut Document, k, n: &str, im: &[&str]| {
            let im: Vec<String> = im.iter().map(|s| (*s).to_string()).collect();
            let (id, cs) = add_assembly(doc, k, n, &im).unwrap();
            apply_raw(doc, cs);
            id
        };
        let l = AssemblyKind::Library;
        let a = add(&mut doc, l, "A", &["Base", "Plc"]);
        let b = add(&mut doc, l, "B", &["A"]);
        let p = add(&mut doc, AssemblyKind::Project, "P", &["B"]);
        assert_eq!(imports(doc.get(p).unwrap()), ["B", "Base", "Plc"]);
        assert_eq!(
            graph_columns(&import_graph(&doc, p, false)),
            [vec!["P"], vec!["B"], vec!["A"], vec!["Base", "Plc"]]
        );
        let e = delete_assembly(&doc, a).unwrap_err();
        assert!(e.contains("imported by B"), "{e}");
        // Project-special for two projects; a standard library on a machine type's.
        let q = add(&mut doc, AssemblyKind::Project, "Q", &["B"]);
        let set = |doc: &mut Document, id, t: Tier| {
            apply_raw(
                doc,
                vec![Change::set(id, TIER_KEY, Value::Text(t.key().into()))],
            )
        };
        set(&mut doc, b, Tier::Project);
        assert!(tier_problems(&doc)[0].1.contains("P, Q use it"));
        set(&mut doc, b, Tier::Standard);
        set(&mut doc, a, Tier::Prototype);
        assert!(tier_problems(&doc).is_empty());
        set(&mut doc, a, Tier::MachineType);
        assert_eq!(tier_problems(&doc).len(), 1);
        let cs = delete_assembly(&doc, q).unwrap();
        apply_raw(&mut doc, cs);
        assert!(doc.get(q).is_none() && assemblies(&doc, AssemblyKind::Project).len() == 1);
    }

    #[test]
    fn connection_options_and_history() {
        // ECA-058, ECM-002.
        assert_eq!(parse_connection("").unwrap(), Connection::Remembered);
        assert_eq!(parse_connection("empty").unwrap(), Connection::Empty);
        assert_eq!(parse_connection("any").unwrap(), Connection::Any);
        assert_eq!(
            parse_connection("file:///m/a.sscm;mode=read-write").unwrap(),
            Connection::File {
                path: "/m/a.sscm".into(),
                read_write: true
            }
        );
        assert_eq!(
            parse_connection(r"C:\models\a.sscm").unwrap(),
            Connection::File {
                path: r"C:\models\a.sscm".into(),
                read_write: false
            }
        );
        assert_eq!(
            parse_connection("server://host:8443/Plant 1;mode=read-write").unwrap(),
            Connection::Server {
                host: "host:8443".into(),
                name: "Plant 1".into(),
                read_write: true
            }
        );
        assert!(parse_connection("server://host").is_err());
        assert!(parse_connection("a.sscm;speed=fast").is_err());
        let h = remember("", "/a", 5);
        let h = remember(&h, "/b", 5);
        assert_eq!(remember(&h, "/a", 5), "/a\n/b");
        assert_eq!(remember("/1\n/2\n/3", "/4", 2), "/4\n/1");
        assert!(check_name("Motor_1").is_ok());
        assert!(check_name("_x").is_err());
        assert!(check_name("a b").is_err());
    }

    #[test]
    fn imports_reach_transitively_and_bound_what_a_project_sees() {
        // ECM-004 AC, ECC-009 AC.
        use crate::command::apply_raw;
        use crate::config_component as cc;
        let mut doc = Document::new();
        doc.insert(new_model());
        let lib = |doc: &mut Document, n: &str, im: &[&str]| {
            let im: Vec<String> = im.iter().map(|s| (*s).to_string()).collect();
            let (id, cs) = add_assembly(doc, AssemblyKind::Library, n, &im).unwrap();
            apply_raw(doc, cs);
            id
        };
        lib(&mut doc, "X", &["Base"]);
        let a = lib(&mut doc, "A", &["Base", "X"]);
        let b = lib(&mut doc, "B", &["Base"]);
        let c = lib(&mut doc, "C", &["A", "B"]);
        assert_eq!(reachable(&doc, c), ["A", "B", "Base", "X"]);
        let nodes = |edges: &[(String, String)]| -> Vec<String> {
            let mut v: Vec<String> = edges
                .iter()
                .flat_map(|(x, y)| [x.clone(), y.clone()])
                .collect();
            v.sort();
            v.dedup();
            v
        };
        let all = import_graph(&doc, c, false);
        assert!(all.contains(&("A".into(), "X".into())));
        assert_eq!(nodes(&all), ["A", "B", "Base", "C", "X"]);
        let direct = import_graph(&doc, c, true);
        assert_eq!(
            nodes(&direct),
            ["A", "B", "C"],
            "transitive libraries hidden"
        );
        assert_eq!(with_dependencies(&doc, &["A".into()]), ["A", "Base", "X"]);
        // A project importing A sees A's classes (and X's), not B's.
        let class = |doc: &mut Document, l: ObjectId, n: &str| {
            let (id, ch) = cc::add_class(doc, l, n, cc::MECHATRONIC, &[]).unwrap();
            apply_raw(doc, vec![ch]);
            apply_raw(doc, cc::set_levels(id, &[], true));
            id
        };
        let in_a = class(&mut doc, a, "Pump");
        let in_b = class(&mut doc, b, "Fan");
        let (p, cs) = add_assembly(&doc, AssemblyKind::Project, "P", &["A".into()]).unwrap();
        apply_raw(&mut doc, cs);
        let root = mechatronic_root_of(&doc, p).unwrap();
        assert!(visible(&doc, root, in_a) && !visible(&doc, root, in_b));
        assert!(cc::instantiate(&doc, root, "A.Pump", "P1", None).is_ok());
        let e = cc::instantiate(&doc, root, "B.Fan", "F1", None).unwrap_err();
        assert!(e.contains("does not import"), "{e}");
        // A library deriving from or installing another's class must import it.
        assert!(cc::add_class(&doc, a, "BigFan", "B.Fan", &[]).is_err());
        assert!(cc::add_installed(&doc, in_a, "Fan", "B.Fan").is_err());
        assert!(cc::add_class(&doc, c, "BigFan", "B.Fan", &[]).is_ok());
    }
}
