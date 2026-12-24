//! Harness projects (T10.5, ADR-0155; spec HPRJ-001, HPRJ-006, HPRJ-007, HPRJ-016, HPRJ-018,
//! HPRJ-020, HPRJ-032, HPRJ-039): a project of type `harness` holding variants, each with its
//! documents (workspaces, workdesks, nailboards, cable drawings, reports, attached documents),
//! project-level attached documents, and the library connections with the active one.

use crate::command::Change;
use crate::object::{Document, Object, ObjectId};
use crate::props::class;
use crate::value::Value;

/// The project type of harness projects (ADR-0155; `project.type`, ADR-0087).
pub const HARNESS_PROJECT: &str = "harness";

pub const VARIANT_CLASS: &str = "harness_variant";
pub const DOCUMENT_CLASS: &str = "harness_document";
/// HPRJ-002: whether switching to the structure view takes over other users' structure
/// changes without saying so.
pub const SUPPRESS_RELOAD_WARNING_SETTING: &str = "user.harness.suppress_reload_warning";
/// HDOC-061: the separator before a file's index in the project folder.
pub const FILE_INDEX_SEPARATOR_SETTING: &str = "user.harness.file_index_separator";
/// HDOC-063: the auto backup (`off`, `simple`, `advanced`) and its interval in minutes.
pub const BACKUP_MODE_SETTING: &str = "user.harness.auto_backup";
pub const BACKUP_INTERVAL_SETTING: &str = "user.harness.auto_backup_interval";
pub const NAME_KEY: &str = "harness.name";
pub const CREATOR_KEY: &str = "harness.creator";
pub const DESCRIPTION_KEY: &str = "harness.description";
pub const CREATED_KEY: &str = "harness.created";
pub const MODIFIED_KEY: &str = "harness.modified";
/// Who made the change [`MODIFIED_KEY`] tells the time of.
pub const EDITOR_KEY: &str = "harness.last_editor";
pub const KIND_KEY: &str = "harness_document.kind";
/// An attached document's file name in the project folder's attached documents folder
/// (HDOC-059).
pub const FILE_KEY: &str = "harness_document.file";
/// The free properties of the project root, a variant or a document (HPRJ-017), as JSON
/// (`harness_part_extras::Free`).
pub const FREE_KEY: &str = "harness.free_properties";
/// The file name of a node's preview image in the project folder's previews folder
/// (HPRJ-017); without one, a document's preview is drawn from its contents.
pub const PREVIEW_KEY: &str = "harness.preview";
/// The library connection files attached to the project, one per line, and the active one
/// (HPRJ-016).
pub const LIBRARIES_KEY: &str = "project.harness_libraries";
pub const ACTIVE_LIBRARY_KEY: &str = "project.harness_active_library";

/// The project's flavour (HPRJ-088), `harness` unless set.
pub const FLAVOUR_KEY: &str = "project.harness_flavour";

/// The configurations of the harness module (HPRJ-088): wire harnesses with their 2D
/// documents, or machine cabling in cablespaces with a reduced project tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Flavour {
    #[default]
    Harness,
    CableAssembly,
}

impl Flavour {
    pub fn key(self) -> &'static str {
        match self {
            Flavour::Harness => "harness",
            Flavour::CableAssembly => "cable_assembly",
        }
    }

    /// Project `doc`'s flavour.
    pub fn of(doc: &Document) -> Flavour {
        match root(doc).map(|r| r.text(FLAVOUR_KEY)) {
            Some("cable_assembly") => Flavour::CableAssembly,
            _ => Flavour::Harness,
        }
    }

    /// The tree's groups under a variant, in the order of HPRJ-018 (HPRJ-088: cablespaces
    /// and attached documents only in the cable-assembly flavour).
    pub fn groups(self) -> &'static [DocKind] {
        match self {
            Flavour::Harness => &[
                DocKind::Workspace,
                DocKind::Workdesk,
                DocKind::Nailboard,
                DocKind::CableDrawing,
                DocKind::Report,
                DocKind::Attached,
            ],
            Flavour::CableAssembly => &[DocKind::Cablespace, DocKind::Attached],
        }
    }

    /// The documents a new variant starts with (HPRJ-007, HPRJ-088).
    fn first_documents(self) -> &'static [(DocKind, &'static str)] {
        match self {
            Flavour::Harness => &[
                (DocKind::Workspace, "Workspace 1"),
                (DocKind::Workdesk, "Workdesk 1"),
            ],
            Flavour::CableAssembly => &[(DocKind::Cablespace, "Cablespace 1")],
        }
    }
}

/// The kinds of document (HPRJ-001, HPRJ-088).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DocKind {
    Workspace,
    Workdesk,
    /// The cable-assembly flavour's 3D document (HPRJ-088).
    Cablespace,
    Nailboard,
    CableDrawing,
    Report,
    Attached,
}

impl DocKind {
    pub const ALL: [DocKind; 7] = [
        DocKind::Workspace,
        DocKind::Workdesk,
        DocKind::Cablespace,
        DocKind::Nailboard,
        DocKind::CableDrawing,
        DocKind::Report,
        DocKind::Attached,
    ];

    /// Whether documents of the kind are 3D documents, opened in the 3D view.
    pub fn is_3d(self) -> bool {
        matches!(
            self,
            DocKind::Workspace | DocKind::Workdesk | DocKind::Cablespace
        )
    }

    pub fn key(self) -> &'static str {
        match self {
            DocKind::Workspace => "workspace",
            DocKind::Workdesk => "workdesk",
            DocKind::Cablespace => "cablespace",
            DocKind::Nailboard => "nailboard",
            DocKind::CableDrawing => "cable_drawing",
            DocKind::Report => "report",
            DocKind::Attached => "attached",
        }
    }

    pub fn of(key: &str) -> Option<DocKind> {
        DocKind::ALL.into_iter().find(|k| k.key() == key)
    }

    /// The name of one document of the kind, and of the tree node grouping them.
    pub fn label(self) -> (&'static str, &'static str) {
        match self {
            DocKind::Workspace => ("Workspace", "Workspaces"),
            DocKind::Workdesk => ("Workdesk", "Workdesks"),
            DocKind::Cablespace => ("Cablespace", "Cablespaces"),
            DocKind::Nailboard => ("Nailboard", "Nailboards"),
            DocKind::CableDrawing => ("Cable drawing", "Cable drawings"),
            DocKind::Report => ("Report", "Reports"),
            DocKind::Attached => ("Attached document", "Attached documents"),
        }
    }
}

/// The project's root.
pub fn root(doc: &Document) -> Option<&Object> {
    doc.of_class(class::PROJECT).find(|o| o.parent.is_none())
}

/// The project's variants in stored order.
pub fn variants(doc: &Document) -> Vec<&Object> {
    let Some(r) = root(doc) else {
        return Vec::new();
    };
    doc.children(r.id)
        .filter(|o| o.class == VARIANT_CLASS)
        .collect()
}

/// The documents of `kind` under `parent` (a variant, or the root for project-level attached
/// documents), in stored order.
pub fn documents(doc: &Document, parent: ObjectId, kind: DocKind) -> Vec<&Object> {
    doc.children(parent)
        .filter(|o| o.class == DOCUMENT_CLASS && o.text(KIND_KEY) == kind.key())
        .collect()
}

/// A document's kind.
pub fn kind(o: &Object) -> Option<DocKind> {
    DocKind::of(o.text(KIND_KEY))
}

/// Refuses making a wire harness or cable unit by hand in cablespace `document`: there they
/// come with an import only (HPRJ-088, HPRJ-091, HPRJ-092).
pub fn groups_by_hand(doc: &Document, document: ObjectId) -> Result<(), String> {
    match doc.get(document).and_then(kind) {
        Some(DocKind::Cablespace) => {
            Err("A cablespace takes its wire harnesses and cable units from an import".into())
        }
        _ => Ok(()),
    }
}

/// Whether document `o` is drawn on a page: a nailboard or a cable drawing.
pub fn is_drawing(o: &Object) -> bool {
    matches!(kind(o), Some(DocKind::Nailboard | DocKind::CableDrawing))
}

fn named(class: &str, name: &str, creator: &str, now: i64) -> Object {
    let mut o = Object::new(class);
    for (k, v) in [
        (NAME_KEY, Value::Text(name.trim().into())),
        (CREATOR_KEY, Value::Text(creator.into())),
        (CREATED_KEY, Value::DateTime(now)),
        (MODIFIED_KEY, Value::DateTime(now)),
    ] {
        o.props.insert_raw(k, 0, v);
    }
    o
}

fn check_name(name: &str) -> Result<&str, String> {
    let n = name.trim();
    if n.is_empty() {
        return Err("A name is needed".into());
    }
    if n.contains(['/', '\\']) {
        return Err("A name cannot contain / or \\".into());
    }
    Ok(n)
}

/// A new document `name` of `kind` under `parent` (HPRJ-032, HPRJ-039); a name is unique among
/// the parent's documents of its kind.
pub fn add_document(
    doc: &Document,
    parent: ObjectId,
    kind: DocKind,
    name: &str,
    creator: &str,
    now: i64,
) -> Result<(ObjectId, Change), String> {
    let o = new_document(doc, parent, kind, name, creator, now)?;
    Ok((o.id, Change::Insert(o)))
}

/// An attached document (HDOC-059) under `parent` (the project root or a variant) for
/// `file`, its file name in the project's attached documents folder, and named after it.
pub fn add_attached(
    doc: &Document,
    parent: ObjectId,
    file: &str,
    creator: &str,
    now: i64,
) -> Result<(ObjectId, Change), String> {
    let mut o = new_document(doc, parent, DocKind::Attached, file, creator, now)?;
    o.props.insert_raw(FILE_KEY, 0, Value::Text(file.into()));
    Ok((o.id, Change::Insert(o)))
}

fn new_document(
    doc: &Document,
    parent: ObjectId,
    kind: DocKind,
    name: &str,
    creator: &str,
    now: i64,
) -> Result<Object, String> {
    let n = check_name(name)?;
    if documents(doc, parent, kind)
        .iter()
        .any(|d| d.text(NAME_KEY).eq_ignore_ascii_case(n))
    {
        return Err(format!(
            "There is a {} named {n} already",
            kind.label().0.to_lowercase()
        ));
    }
    let mut o = named(DOCUMENT_CLASS, n, creator, now);
    o.parent = Some(parent);
    o.props
        .insert_raw(KIND_KEY, 0, Value::Text(kind.key().into()));
    Ok(o)
}

/// A free document name of `kind` under `parent`: `Workspace 2` after `Workspace 1`.
pub fn next_name(doc: &Document, parent: ObjectId, kind: DocKind) -> String {
    let base = kind.label().0;
    let taken: Vec<String> = documents(doc, parent, kind)
        .iter()
        .map(|d| d.text(NAME_KEY).to_lowercase())
        .collect();
    (1..)
        .map(|n| format!("{base} {n}"))
        .find(|c| !taken.contains(&c.to_lowercase()))
        .expect("a free name")
}

/// A new variant `name` with one workspace and one workdesk, or one cablespace in the
/// cable-assembly flavour (HPRJ-007, HPRJ-032, HPRJ-039, HPRJ-088).
pub fn add_variant(
    doc: &Document,
    name: &str,
    creator: &str,
    now: i64,
) -> Result<(ObjectId, Vec<Change>), String> {
    let r = root(doc).ok_or("No project")?;
    let n = check_name(name)?;
    if variants(doc)
        .iter()
        .any(|v| v.text(NAME_KEY).eq_ignore_ascii_case(n))
    {
        return Err(format!("There is a variant named {n} already"));
    }
    let mut v = named(VARIANT_CLASS, n, creator, now);
    v.parent = Some(r.id);
    let id = v.id;
    let mut out = vec![Change::Insert(v)];
    out.extend(started(doc, id, creator, now));
    Ok((id, out))
}

/// The changes making a new project a harness project of `flavour` with `variants`
/// (HPRJ-007, HPRJ-088): the variants with their first documents, and `library` attached
/// and active when given.
pub fn new_project(
    doc: &Document,
    variants: &[String],
    library: Option<&str>,
    flavour: Flavour,
    creator: &str,
    now: i64,
) -> Result<Vec<Change>, String> {
    if variants.is_empty() {
        return Err("A project needs at least one variant".into());
    }
    let r = root(doc).ok_or("No project")?;
    let set = Change::set(r.id, FLAVOUR_KEY, Value::Text(flavour.key().into()));
    // Variants are checked against the ones already planned, in the flavour.
    let mut planned = doc.clone();
    crate::command::apply_raw(&mut planned, vec![set.clone()]);
    let mut out = vec![set];
    for name in variants {
        let (_, changes) = add_variant(&planned, name, creator, now)?;
        for c in &changes {
            if let Change::Insert(o) = c {
                planned.insert(o.clone());
            }
        }
        out.extend(changes);
    }
    if let Some(lib) = library {
        out.push(Change::set(r.id, LIBRARIES_KEY, Value::Text(lib.into())));
        out.push(Change::set(
            r.id,
            ACTIVE_LIBRARY_KEY,
            Value::Text(lib.into()),
        ));
    }
    Ok(out)
}

/// The project's library connection files (HPRJ-016).
pub fn libraries(doc: &Document) -> Vec<String> {
    root(doc)
        .map(|r| {
            r.text(LIBRARIES_KEY)
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(String::from)
                .collect()
        })
        .unwrap_or_default()
}

/// The active library's connection file: the chosen one when it is attached, else the first.
pub fn active_library(doc: &Document) -> Option<String> {
    let libs = libraries(doc);
    let chosen = root(doc).map(|r| r.text(ACTIVE_LIBRARY_KEY).to_string());
    chosen
        .filter(|c| libs.contains(c))
        .or_else(|| libs.first().cloned())
}

/// The changes attaching `connection` (HPRJ-016: Add); the first one becomes active.
pub fn attach_library(doc: &Document, connection: &str) -> Result<Vec<Change>, String> {
    let r = root(doc).ok_or("No project")?;
    let c = connection.trim();
    let mut libs = libraries(doc);
    if libs.iter().any(|l| l == c) {
        return Ok(Vec::new());
    }
    libs.push(c.to_string());
    let mut out = vec![Change::set(
        r.id,
        LIBRARIES_KEY,
        Value::Text(libs.join("\n")),
    )];
    if libs.len() == 1 {
        out.push(Change::set(r.id, ACTIVE_LIBRARY_KEY, Value::Text(c.into())));
    }
    Ok(out)
}

/// The changes detaching `connection` (HPRJ-016: Remove).
pub fn detach_library(doc: &Document, connection: &str) -> Result<Vec<Change>, String> {
    let r = root(doc).ok_or("No project")?;
    let libs: Vec<String> = libraries(doc)
        .into_iter()
        .filter(|l| l != connection)
        .collect();
    Ok(vec![Change::set(
        r.id,
        LIBRARIES_KEY,
        Value::Text(libs.join("\n")),
    )])
}

/// A node of the project structure tab (HPRJ-018).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    Project,
    Variant(ObjectId),
    /// The node grouping a variant's documents of a kind (or the project's attached ones).
    Group(ObjectId, DocKind),
    Document(ObjectId),
    /// A revision node below a document (HPRJ-014), holding its revised documents.
    Revision(ObjectId),
}

/// The commands of the structure tab (HPRJ-018).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Open,
    Copy,
    Add,
    Rename,
    Restore,
    Delete,
    Import,
    Export,
    CreateRevision,
    Promote,
    Update,
    AddFromTemplate,
    SaveAsTemplate,
    HtmlExport,
    Compare,
}

impl Command {
    pub fn label(self) -> &'static str {
        match self {
            Command::Open => "Open",
            Command::Copy => "Copy",
            Command::Add => "Add",
            Command::Rename => "Rename",
            Command::Restore => "Restore",
            Command::Delete => "Delete",
            Command::Import => "Import document",
            Command::Export => "Export document",
            Command::CreateRevision => "Create revision",
            Command::Promote => "Promote",
            Command::Update => "Update",
            Command::AddFromTemplate => "Add from template",
            Command::SaveAsTemplate => "Save as template",
            Command::HtmlExport => "HTML export",
            Command::Compare => "Compare…",
        }
    }
}

/// The commands node `n` offers in its state (HPRJ-018): an open document is not opened,
/// renamed, deleted or restored again; 2D documents update from their source, and nodes
/// holding them update all of them (HPRJ-013); 3D documents export, import into their groups
/// (HPRJ-049) and export to HTML; groups add. A revision node is deleted only; a revised
/// document is opened, promoted, exported when 3D, and deleted, nothing else (HPRJ-014,
/// HPRJ-015).
pub fn commands(doc: &Document, n: &Node, open: bool) -> Vec<Command> {
    use Command::*;
    match n {
        Node::Project => vec![Add, Update, SaveAsTemplate],
        Node::Variant(_) => vec![Add, Copy, Rename, Delete, Update],
        Node::Group(_, DocKind::Attached) => vec![Add],
        Node::Group(_, DocKind::Nailboard | DocKind::CableDrawing | DocKind::Report) => {
            vec![Add, Update]
        }
        Node::Group(_, _) => vec![Add, AddFromTemplate, Import],
        Node::Revision(_) => vec![Delete],
        Node::Document(id) => {
            let Some(k) = doc.get(*id).and_then(kind) else {
                return Vec::new();
            };
            if k == DocKind::Attached {
                return if open {
                    vec![]
                } else {
                    vec![Open, Rename, Delete]
                };
            }
            if crate::harness_revisions::in_revision(doc, *id) {
                let mut out = if open {
                    vec![Promote]
                } else {
                    vec![Open, Promote, Delete]
                };
                if k.is_3d() {
                    out.push(Export);
                }
                return out;
            }
            let mut out = if open {
                vec![Copy, CreateRevision]
            } else {
                vec![Open, Copy, Rename, Restore, Delete, CreateRevision]
            };
            if matches!(
                k,
                DocKind::Nailboard | DocKind::CableDrawing | DocKind::Report
            ) {
                out.push(Update);
            }
            // HDOC-039: a nailboard, with another.
            if k == DocKind::Nailboard {
                out.push(Compare);
            }
            if k.is_3d() {
                out.push(Export);
                out.push(SaveAsTemplate);
                out.push(HtmlExport);
            }
            out
        }
    }
}

/// The out-of-date documents HPRJ-013's Update at `n` updates: the nailboards, cable
/// drawings and reports below it, not revised ones.
pub fn out_of_date(doc: &Document, n: &Node) -> Vec<ObjectId> {
    let old = |d: &Object| match kind(d) {
        Some(DocKind::Report) => crate::harness_report_content::outdated(doc, d),
        _ => crate::harness_nailboard::outdated(doc, d),
    };
    let below = |parent: ObjectId, kinds: &[DocKind]| -> Vec<ObjectId> {
        kinds
            .iter()
            .flat_map(|k| documents(doc, parent, *k))
            .filter(|d| old(d))
            .map(|d| d.id)
            .collect()
    };
    let derived = [DocKind::Nailboard, DocKind::CableDrawing, DocKind::Report];
    match n {
        Node::Project => variants(doc)
            .iter()
            .flat_map(|v| below(v.id, &derived))
            .collect(),
        Node::Variant(v) => below(*v, &derived),
        Node::Group(v, k) if derived.contains(k) => below(*v, &[*k]),
        Node::Document(id) => doc
            .get(*id)
            .filter(|d| kind(d).is_some_and(|k| derived.contains(&k)))
            .filter(|d| !crate::harness_revisions::in_revision(doc, d.id))
            .filter(|d| old(d))
            .map(|d| vec![d.id])
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// A node to copy (HPRJ-018 Copy, HPRJ-014, HPRJ-015): the node, its copy's parent (none:
/// the original's) and the copy's name.
#[derive(Debug, Clone, PartialEq)]
pub struct CopyOf {
    pub id: ObjectId,
    pub parent: Option<ObjectId>,
    pub name: String,
}

/// The objects a copy of `id` takes, parents first: everything below it but its revisions,
/// and the pages of the 2D documents among them with their elements (ADR-0168: a document
/// owns its page).
pub(crate) fn copied(doc: &Document, id: ObjectId) -> Vec<ObjectId> {
    let mut order = vec![id];
    let mut k = 0;
    while k < order.len() {
        order.extend(
            doc.children(order[k])
                .filter(|c| c.class != crate::harness_revisions::CLASS)
                .map(|c| c.id),
        );
        k += 1;
    }
    let pages: Vec<ObjectId> = order.iter().filter_map(|i| page_of(doc, *i)).collect();
    for p in pages {
        order.extend(doc.subtree(p));
    }
    order
}

/// The page 2D document `id` owns (ADR-0158), if it is one and the page is there.
pub fn page_of(doc: &Document, id: ObjectId) -> Option<ObjectId> {
    let o = doc.get(id).filter(|o| o.class == DOCUMENT_CLASS)?;
    ObjectId::parse(o.text(crate::harness_nailboard::PAGE_KEY)).filter(|p| doc.get(*p).is_some())
}

/// Copies of `nodes` with everything below them, in one copy (ADR-0168): references between
/// the copied objects (path ends on placements, routes, groups, a drawing's sources and page,
/// its elements' sources: object ids held as text) are pointed at the copies, so a copy is
/// not linked to its original. Revisions below a node are not copied. Returns the copies'
/// ids in the order of `nodes`.
pub fn copy_nodes(doc: &Document, nodes: &[CopyOf]) -> (Vec<ObjectId>, Vec<Change>) {
    let order: Vec<ObjectId> = nodes.iter().flat_map(|n| copied(doc, n.id)).collect();
    let map: std::collections::HashMap<String, ObjectId> = order
        .iter()
        .map(|old| (old.to_string(), ObjectId::new()))
        .collect();
    let new_of = |old: ObjectId| map.get(&old.to_string()).copied();
    let mut out = Vec::new();
    for cur in &order {
        let Some(o) = doc.get(*cur) else { continue };
        let mut c = o.clone();
        c.id = new_of(*cur).expect("every copied object is mapped");
        if let Some(n) = nodes.iter().find(|n| n.id == *cur) {
            c.parent = n.parent.or(o.parent);
            c.props.insert_raw(NAME_KEY, 0, Value::Text(n.name.clone()));
        } else {
            // A page stays under the project root.
            c.parent = o.parent.map(|p| new_of(p).unwrap_or(p));
        }
        crate::object::remap_ids(&mut c, &map);
        out.push(Change::Insert(c));
    }
    let ids = nodes
        .iter()
        .map(|n| new_of(n.id).expect("every node is mapped"))
        .collect();
    (ids, out)
}

/// A copy of node `id` (a variant or a document) named `name`, beside it (HPRJ-018: Copy;
/// HPRJ-040: a workspace from a workdesk). Returns the copy's id.
pub fn copy_subtree(doc: &Document, id: ObjectId, name: &str) -> (ObjectId, Vec<Change>) {
    let (ids, out) = copy_nodes(
        doc,
        &[CopyOf {
            id,
            parent: None,
            name: name.into(),
        }],
    );
    (ids[0], out)
}

/// The changes deleting node `id` (HPRJ-018 Delete, HPRJ-014): everything below it and the
/// pages of the 2D documents among them.
pub fn delete_node(doc: &Document, id: ObjectId) -> Vec<Change> {
    let mut out = Vec::new();
    for d in doc.subtree(id) {
        if let Some(p) = page_of(doc, d) {
            out.extend(crate::command::remove_subtree(doc, p));
        }
    }
    out.extend(crate::command::remove_subtree(doc, id));
    out
}

/// The free property names used in the project (HPRJ-017), to choose from.
pub fn used_free_names(doc: &Document) -> Vec<String> {
    crate::harness_part_extras::used_names(
        doc.iter().filter(|o| {
            o.class == VARIANT_CLASS
                || o.class == DOCUMENT_CLASS
                || (o.class == class::PROJECT && o.parent.is_none())
        }),
        FREE_KEY,
    )
}

/// What saving project `doc` as a template leaves out (HPRJ-008): every document with its
/// contents and page (the variants stay with their electrical configurations, the project's
/// options, display settings, filters, property tags, active library and description stay),
/// the schematic it exchanges with, the preview images, and, unless `with_free_properties`,
/// the free properties of the project, its variants and the stored parts.
pub fn template_changes(doc: &Document, with_free_properties: bool) -> Vec<Change> {
    let mut out = Vec::new();
    let root = doc
        .of_class(class::PROJECT)
        .filter(|o| o.parent.is_none())
        .collect::<Vec<_>>();
    let nodes: Vec<&Object> = root.iter().copied().chain(variants(doc)).collect();
    for n in &nodes {
        for d in doc.children(n.id).filter(|o| o.class == DOCUMENT_CLASS) {
            out.extend(delete_node(doc, d.id));
        }
    }
    let mut clear = |o: &Object, key: &str| {
        if o.get(key).is_some() {
            out.push(Change::SetProp {
                id: o.id,
                key: key.into(),
                slot: 0,
                value: None,
            });
        }
    };
    for n in &nodes {
        clear(n, PREVIEW_KEY);
        clear(n, crate::harness_hub::SOURCE_KEY);
        clear(n, crate::harness_hub::SOURCE_KIND_KEY);
    }
    if !with_free_properties {
        for n in &nodes {
            clear(n, FREE_KEY);
        }
        for p in doc.of_class(crate::parts::CLASS) {
            clear(p, crate::harness_part_extras::FREE_KEY);
        }
    }
    out
}

/// The first documents of every variant that has none, as a new variant's (HPRJ-007).
pub fn first_documents(doc: &Document, creator: &str, now: i64) -> Vec<Change> {
    let mut out = Vec::new();
    for v in variants(doc) {
        if !doc.children(v.id).any(|o| o.class == DOCUMENT_CLASS) {
            out.extend(started(doc, v.id, creator, now));
        }
    }
    out
}

/// The documents a new variant `variant` starts with.
fn started(doc: &Document, variant: ObjectId, creator: &str, now: i64) -> Vec<Change> {
    let first = Flavour::of(doc).first_documents().iter();
    first
        .map(|(kind, name)| {
            let mut d = named(DOCUMENT_CLASS, name, creator, now);
            d.parent = Some(variant);
            d.props
                .insert_raw(KIND_KEY, 0, Value::Text(kind.key().into()));
            Change::Insert(d)
        })
        .collect()
}

/// `changes` with the time and author of the change on every variant and document they touch
/// (HPRJ-016, HPRJ-020, HPRJ-025). The stamp is on the nearest one only: two users working in
/// two documents of a shared project never write the same object.
pub fn stamped(doc: &Document, mut changes: Vec<Change>, editor: &str, now: i64) -> Vec<Change> {
    use std::collections::{BTreeSet, HashMap};
    let mut inserted: HashMap<ObjectId, (bool, Option<ObjectId>)> = HashMap::new();
    let mut removed = BTreeSet::new();
    let is_node = |o: &Object| [VARIANT_CLASS, DOCUMENT_CLASS].contains(&o.class.as_str());
    for c in &changes {
        match c {
            Change::Insert(o) => {
                inserted.insert(o.id, (is_node(o), o.parent));
            }
            Change::Remove(id) => {
                removed.insert(*id);
            }
            _ => {}
        }
    }
    let mut touched = BTreeSet::new();
    for c in &changes {
        // A new or deleted node changes nothing but the list it is in.
        let mut cur = match c {
            Change::Insert(o) if is_node(o) => None,
            Change::Insert(o) => o.parent,
            c => Some(c.target()),
        };
        while let Some(id) = cur {
            if let Some((node, parent)) = inserted.get(&id) {
                // Its own stamps say when it was made.
                cur = parent.filter(|_| !node);
                continue;
            }
            let Some(o) = doc.get(id) else { break };
            if is_node(o) {
                if !removed.contains(&id) {
                    touched.insert(id);
                }
                break;
            }
            cur = o.parent;
        }
    }
    for id in touched {
        changes.push(Change::set(id, MODIFIED_KEY, Value::DateTime(now)));
        changes.push(Change::set(id, EDITOR_KEY, Value::Text(editor.into())));
    }
    changes
}

/// When and by whom something in node `id` (the project's root, a variant or a document) was
/// changed last.
pub fn last_change(doc: &Document, id: ObjectId) -> Option<(i64, String)> {
    let within = |o: &Object| {
        let mut cur = Some(o);
        while let Some(x) = cur {
            if x.id == id {
                return true;
            }
            cur = x.parent.and_then(|p| doc.get(p));
        }
        false
    };
    doc.of_class(VARIANT_CLASS)
        .chain(doc.of_class(DOCUMENT_CLASS))
        .filter(|o| within(o))
        .filter_map(|o| match o.get(MODIFIED_KEY)? {
            Value::DateTime(t) => Some((*t, o.text(EDITOR_KEY).to_string())),
            _ => None,
        })
        .max()
}

/// The project statistics (HPRJ-010).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Statistics {
    pub documents: usize,
    pub attached: usize,
    pub active_library: Option<String>,
    /// With a 3D document open: the parts it uses, by number and variant, with how often.
    pub parts: Vec<(String, String, usize)>,
}

/// Project `doc`'s statistics (HPRJ-010), with the parts of 3D document `open` (its current,
/// unsaved state: the session's document).
pub fn statistics(doc: &Document, open: Option<ObjectId>) -> Statistics {
    let all: Vec<&Object> = doc.of_class(DOCUMENT_CLASS).collect();
    let mut parts: Vec<(String, String, usize)> = Vec::new();
    if let Some(d) = open {
        for p in doc
            .children(d)
            .filter(|o| o.class == crate::harness_doc::PLACEMENT_CLASS)
        {
            let key = (
                p.text(crate::harness_doc::PART_KEY).to_string(),
                p.text(crate::harness_doc::VARIANT_KEY).to_string(),
            );
            if key.0.is_empty() {
                continue;
            }
            match parts
                .iter_mut()
                .find(|x| (x.0.as_str(), x.1.as_str()) == (key.0.as_str(), key.1.as_str()))
            {
                Some(x) => x.2 += 1,
                None => parts.push((key.0, key.1, 1)),
            }
        }
        parts.sort();
    }
    Statistics {
        documents: all.len(),
        attached: all
            .iter()
            .filter(|o| kind(o) == Some(DocKind::Attached))
            .count(),
        active_library: active_library(doc),
        parts,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;

    fn project() -> Document {
        let mut doc = Document::new();
        doc.insert(Object::new(class::PROJECT));
        doc
    }

    #[test]
    fn the_cable_assembly_flavour_has_cablespaces_and_no_nailboard_or_workdesk_nodes() {
        // HPRJ-088 AC.
        let mut doc = project();
        let c = new_project(
            &doc,
            &["V".to_string()],
            None,
            Flavour::CableAssembly,
            "ada",
            5,
        )
        .unwrap();
        apply_raw(&mut doc, c);
        assert_eq!(Flavour::of(&doc), Flavour::CableAssembly);
        let v = variants(&doc)[0].id;
        assert_eq!(documents(&doc, v, DocKind::Cablespace).len(), 1);
        assert!(documents(&doc, v, DocKind::Workspace).is_empty());
        let groups = Flavour::of(&doc).groups();
        assert!(!groups.contains(&DocKind::Nailboard) && !groups.contains(&DocKind::Workdesk));
        assert_eq!(groups, &[DocKind::Cablespace, DocKind::Attached]);
        // A variant added later starts the same way; a cablespace is a 3D document.
        let (v2, c) = add_variant(&doc, "W", "ada", 6).unwrap();
        apply_raw(&mut doc, c);
        assert_eq!(documents(&doc, v2, DocKind::Cablespace).len(), 1);
        assert!(DocKind::Cablespace.is_3d());
        let cs = documents(&doc, v2, DocKind::Cablespace)[0].id;
        assert!(commands(&doc, &Node::Document(cs), false).contains(&Command::HtmlExport));
        // Its cable units and wire harnesses come with an import only.
        assert!(crate::harness_cable_units::create(&doc, cs, None).is_err());
        assert!(crate::harness_groups::create(&doc, cs, None).is_err());
        assert_eq!(
            crate::harness_cable_units::ensure(&doc, cs, "CU1").1.len(),
            1
        );
        assert_eq!(crate::harness_groups::ensure(&doc, cs, "H1").1.len(), 1);
        // A harness project is the default.
        assert_eq!(Flavour::of(&project()), Flavour::Harness);
    }

    #[test]
    fn a_new_project_has_its_variants_each_with_a_workspace_and_a_workdesk() {
        // HPRJ-007 AC.
        let mut doc = project();
        let names: Vec<String> = ["A", "B", "C"].iter().map(|s| s.to_string()).collect();
        let changes = new_project(
            &doc,
            &names,
            Some("/conn/Lib.toml"),
            Flavour::Harness,
            "ada",
            5,
        )
        .unwrap();
        apply_raw(&mut doc, changes);
        let vs = variants(&doc);
        assert_eq!(vs.len(), 3);
        for v in &vs {
            assert_eq!(documents(&doc, v.id, DocKind::Workspace).len(), 1);
            assert_eq!(documents(&doc, v.id, DocKind::Workdesk).len(), 1);
        }
        assert_eq!(active_library(&doc).as_deref(), Some("/conn/Lib.toml"));
        // Duplicate variant names are refused.
        let dup: Vec<String> = ["A", "a"].iter().map(|s| s.to_string()).collect();
        assert!(new_project(&project(), &dup, None, Flavour::Harness, "ada", 5).is_err());
        assert!(new_project(&project(), &[], None, Flavour::Harness, "ada", 5).is_err());
    }

    #[test]
    fn documents_are_added_with_free_names_and_libraries_attach() {
        let mut doc = project();
        let changes =
            new_project(&doc, &["V".to_string()], None, Flavour::Harness, "ada", 5).unwrap();
        apply_raw(&mut doc, changes);
        let v = variants(&doc)[0].id;
        // HPRJ-032 AC: two workspaces added to a variant both appear.
        for _ in 0..2 {
            let name = next_name(&doc, v, DocKind::Workspace);
            let (_, c) = add_document(&doc, v, DocKind::Workspace, &name, "ada", 6).unwrap();
            apply_raw(&mut doc, vec![c]);
        }
        let names: Vec<&str> = documents(&doc, v, DocKind::Workspace)
            .iter()
            .map(|d| d.text(NAME_KEY))
            .collect();
        assert_eq!(names, vec!["Workspace 1", "Workspace 2", "Workspace 3"]);
        assert!(add_document(&doc, v, DocKind::Workspace, "workspace 2", "ada", 6).is_err());
        // HPRJ-016 AC: two attached libraries; the first stays active.
        let c = attach_library(&doc, "/c/One.toml").unwrap();
        apply_raw(&mut doc, c);
        let c = attach_library(&doc, "/c/Two.toml").unwrap();
        apply_raw(&mut doc, c);
        assert_eq!(libraries(&doc).len(), 2);
        assert_eq!(active_library(&doc).as_deref(), Some("/c/One.toml"));
        let c = detach_library(&doc, "/c/One.toml").unwrap();
        apply_raw(&mut doc, c);
        assert_eq!(active_library(&doc).as_deref(), Some("/c/Two.toml"));
    }

    #[test]
    fn a_copy_refers_to_its_own_objects_not_the_original_s() {
        // HPRJ-018 Copy, HPRJ-040: the copy is not linked to the source.
        let mut doc = project();
        let c = new_project(&doc, &["V".to_string()], None, Flavour::Harness, "ada", 5).unwrap();
        apply_raw(&mut doc, c);
        let v = variants(&doc)[0].id;
        let ws = documents(&doc, v, DocKind::Workspace)[0].id;
        let mut placement = Object::new(crate::harness_doc::PLACEMENT_CLASS);
        placement.parent = Some(ws);
        let mut path = Object::new(crate::harness_doc::PATH_CLASS);
        path.parent = Some(ws);
        path.props.insert_raw(
            crate::harness_paths::END_OWNER_KEYS[0],
            0,
            Value::Text(placement.id.to_string()),
        );
        // A non-id text with characters of several bytes passes unchanged.
        path.props
            .insert_raw(DESCRIPTION_KEY, 0, Value::Text("Länge 5 µm".into()));
        let (p_old, path_old) = (placement.id, path.id);
        apply_raw(
            &mut doc,
            vec![Change::Insert(placement), Change::Insert(path)],
        );
        let (copy, cs) = copy_subtree(&doc, ws, "Copy");
        apply_raw(&mut doc, cs);
        let kids: Vec<&Object> = doc.children(copy).collect();
        assert_eq!(kids.len(), 2);
        let new_placement = kids
            .iter()
            .find(|o| o.class == crate::harness_doc::PLACEMENT_CLASS)
            .unwrap()
            .id;
        let new_path = kids
            .iter()
            .find(|o| o.class == crate::harness_doc::PATH_CLASS)
            .unwrap();
        assert_ne!(new_placement, p_old);
        assert_ne!(new_path.id, path_old);
        assert_eq!(
            new_path.text(crate::harness_paths::END_OWNER_KEYS[0]),
            new_placement.to_string()
        );
        assert_eq!(new_path.text(DESCRIPTION_KEY), "Länge 5 µm");
        assert_eq!(doc.get(copy).unwrap().text(NAME_KEY), "Copy");
        assert_eq!(doc.get(copy).unwrap().parent, Some(v));
    }

    #[test]
    fn a_change_is_stamped_on_the_document_it_is_in() {
        let mut doc = Document::new();
        doc.insert(Object::new(class::PROJECT));
        let root = doc.of_class(class::PROJECT).next().unwrap().id;
        let names = ["V".to_string()];
        let c = new_project(&doc, &names, None, Flavour::Harness, "ada", 5).unwrap();
        apply_raw(&mut doc, c);
        let v = variants(&doc)[0].id;
        let ws = documents(&doc, v, DocKind::Workspace)[0].id;
        let desk = documents(&doc, v, DocKind::Workdesk)[0].id;
        let mut p = Object::new(crate::harness_doc::PLACEMENT_CLASS);
        p.parent = Some(ws);
        let cs = stamped(&doc, vec![Change::Insert(p)], "bob", 9);
        apply_raw(&mut doc, cs);
        assert_eq!(last_change(&doc, ws), Some((9, "bob".into())));
        assert_eq!(last_change(&doc, desk).unwrap().0, 5);
        assert_eq!(last_change(&doc, root), Some((9, "bob".into())));
        // A deleted document is not stamped, nor one made in the same step.
        assert_eq!(stamped(&doc, delete_node(&doc, desk), "bob", 10).len(), 1);
        let (_, cs) = copy_subtree(&doc, ws, "Copy");
        assert_eq!(stamped(&doc, cs.clone(), "bob", 10), cs);
    }

    #[test]
    fn commands_follow_the_node_and_its_state() {
        // HPRJ-018 AC: a closed document offers only its state's commands.
        let mut doc = project();
        let c = new_project(&doc, &["V".to_string()], None, Flavour::Harness, "ada", 5).unwrap();
        apply_raw(&mut doc, c);
        let v = variants(&doc)[0].id;
        let ws = documents(&doc, v, DocKind::Workspace)[0].id;
        let closed = commands(&doc, &Node::Document(ws), false);
        assert!(closed.contains(&Command::Open) && closed.contains(&Command::Delete));
        assert!(!closed.contains(&Command::Update) && !closed.contains(&Command::Promote));
        let open = commands(&doc, &Node::Document(ws), true);
        assert!(!open.contains(&Command::Open) && !open.contains(&Command::Delete));
        let (nb, c) = add_document(&doc, v, DocKind::Nailboard, "N", "ada", 5).unwrap();
        apply_raw(&mut doc, vec![c]);
        assert!(commands(&doc, &Node::Document(nb), false).contains(&Command::Update));
        // HPRJ-001 AC: every node type is offered.
        assert_eq!(Flavour::of(&doc).groups().len(), 6);
        assert_eq!(
            commands(&doc, &Node::Group(v, DocKind::Report), false),
            vec![Command::Add, Command::Update]
        );
        assert_eq!(
            commands(&doc, &Node::Group(v, DocKind::Workspace), false),
            vec![Command::Add, Command::AddFromTemplate, Command::Import]
        );
    }

    #[test]
    fn statistics_count_documents_and_the_open_document_s_unsaved_parts() {
        let mut doc = project();
        let cs = new_project(
            &doc,
            &["V1".to_string()],
            Some("/libs/a.sschlib"),
            Flavour::Harness,
            "ada",
            1,
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let v = variants(&doc)[0].id;
        let (_, c) = add_document(&doc, v, DocKind::Attached, "Spec", "ada", 1).unwrap();
        apply_raw(&mut doc, vec![c]);
        let ws = documents(&doc, v, DocKind::Workspace)[0].id;
        // HPRJ-010 AC: parts placed and not saved count (the statistics read the session).
        for number in ["C-1", "C-1", "W-2"] {
            let mut p = Object::new(crate::harness_doc::PLACEMENT_CLASS);
            p.parent = Some(ws);
            p.props
                .insert_raw(crate::harness_doc::PART_KEY, 0, Value::Text(number.into()));
            doc.insert(p);
        }
        let st = statistics(&doc, Some(ws));
        assert_eq!(st.attached, 1);
        assert!(st.documents >= 3);
        assert_eq!(st.active_library.as_deref(), Some("/libs/a.sschlib"));
        assert_eq!(
            st.parts,
            [
                ("C-1".to_string(), String::new(), 2),
                ("W-2".to_string(), String::new(), 1)
            ]
        );
        // A template leaves the documents out.
        let cs = template_changes(&doc, false);
        apply_raw(&mut doc, cs);
        assert!(doc.of_class(DOCUMENT_CLASS).next().is_none());
        assert_eq!(variants(&doc).len(), 1);
    }
}
