//! Master data of a project against the pool (T5.33, ADR-0085; spec MD-001, MD-002, MD-009,
//! PRJ-039): the symbol libraries, forms and plot frames a project keeps copies of, compared
//! by name (case-insensitive), content and modification date with the user's master data
//! folders; what a project references but does not store; the changes storing a pool item
//! in the project.
//!
//! Files are the store's business; this module sees an item as its category, name and data,
//! with the modification date its copy or file carries.

use std::collections::{BTreeMap, BTreeSet};

use crate::command::Change;
use crate::form::{self, Form};
use crate::object::{Document, ObjectId};
use crate::plot_frame::{self, PlotFrame};
use crate::project_symbols;
use crate::symbol::SymbolLibrary;
use crate::value::Value;

/// When a project copy was last changed or taken from the pool, seconds since 1970 (on the
/// copy's form, plot frame or symbol library object).
pub const MODIFIED_KEY: &str = "master_data_modified";

/// MD-002: the master switch of synchronizing a project's master data with the pool when
/// it is opened; nothing synchronizes automatically while it is off.
pub const SYNC_SETTING: &str = "project.master_data.synchronize_on_open";
/// MD-002: the plot frames used are synchronized too (with the master switch on).
pub const SYNC_FRAMES_SETTING: &str = "project.master_data.synchronize_plot_frames";
/// EDT-058: the property configurations forms and plot frames bring are taken over.
pub const PROPERTIES_SETTING: &str = "project.master_data.use_property_configurations";

/// The date of the master data shipped with this version (MD-007), 2026-12-26: raised
/// whenever a shipped symbol library, plot frame or form changes, so a newer program's data
/// compare as newer than the copies an older one put into the folders.
pub const SHIPPED_DATE: i64 = 1_798_243_200;
/// The [`SHIPPED_DATE`] whose data the user's folders were last brought up to (MD-007: the
/// first start after installing a new version).
pub const SHIPPED_SETTING: &str = "user.master_data.shipped";
/// The [`SHIPPED_DATE`] whose macros, sample basic projects and sample parts were last
/// installed (ADR-0234): these are drawn, which takes longer than the first start should.
pub const CONTENT_SETTING: &str = "user.master_data.delivered_content";
/// The directory schemes (MD-003): named sets of the folder settings, user schemes.
pub const DIRECTORY_SCHEMES: &str = "user.directories";
/// The directory scheme in use.
pub const DIRECTORY_SCHEME_SETTING: &str = "user.directories.scheme";
/// The folder settings a directory scheme holds (MD-003).
pub const DIRECTORY_SETTINGS: [&str; 6] = [
    "user.projects_dir",
    "user.templates_dir",
    "user.symbols_dir",
    "user.forms_dir",
    "user.plot_frames_dir",
    "user.macros_dir",
];

/// The master data shipped with the program (MD-007): the starter symbol library and the
/// built-in plot frames, dated [`SHIPPED_DATE`].
pub fn shipped() -> Vec<Item> {
    let dated = |data| Item {
        data,
        modified: Some(SHIPPED_DATE),
    };
    std::iter::once(dated(Data::Library(crate::symbol_starter::library())))
        .chain(
            plot_frame::built_in()
                .iter()
                .map(|f| dated(Data::PlotFrame(Box::new(f.clone())))),
        )
        .collect()
}

/// The filter of the system master data synchronization (MD-007): rows of the user's items
/// (the project side of [`compare`]) against the shipped ones (its system side).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShippedFilter {
    /// Not activated.
    #[default]
    All,
    Differences,
    /// The user's items older than the shipped ones.
    SystemOlder,
    /// The shipped items older than the user's.
    ShippedOlder,
    /// Only in the shipped data.
    Extensions,
    SystemOlderAndExtensions,
}

impl ShippedFilter {
    pub const ALL: [ShippedFilter; 6] = [
        ShippedFilter::All,
        ShippedFilter::Differences,
        ShippedFilter::SystemOlder,
        ShippedFilter::ShippedOlder,
        ShippedFilter::Extensions,
        ShippedFilter::SystemOlderAndExtensions,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ShippedFilter::All => "Not activated",
            ShippedFilter::Differences => "Show differences",
            ShippedFilter::SystemOlder => "System master data older",
            ShippedFilter::ShippedOlder => "Shipped master data older",
            ShippedFilter::Extensions => "Extensions",
            ShippedFilter::SystemOlderAndExtensions => "System older and extensions",
        }
    }

    pub fn passes(self, r: &Row) -> bool {
        match self {
            ShippedFilter::All => true,
            ShippedFilter::Differences => r.status != Status::Identical,
            ShippedFilter::SystemOlder => r.status == Status::SystemNewer,
            ShippedFilter::ShippedOlder => r.status == Status::ProjectNewer,
            ShippedFilter::Extensions => r.status == Status::OnlySystem,
            ShippedFilter::SystemOlderAndExtensions => {
                matches!(r.status, Status::SystemNewer | Status::OnlySystem)
            }
        }
    }
}

/// The master data a project keeps copies of (MD-001).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Category {
    SymbolLibrary,
    Form,
    PlotFrame,
}

impl Category {
    pub const ALL: [Category; 3] = [Category::SymbolLibrary, Category::Form, Category::PlotFrame];

    pub fn label(self) -> &'static str {
        match self {
            Category::SymbolLibrary => "Symbol library",
            Category::Form => "Form",
            Category::PlotFrame => "Plot frame",
        }
    }
}

/// One item's data.
#[derive(Debug, Clone, PartialEq)]
pub enum Data {
    Library(SymbolLibrary),
    Form(Box<Form>),
    PlotFrame(Box<PlotFrame>),
}

impl Data {
    /// The property configurations it brings (EDT-058), as exchange XML.
    pub fn properties(&self) -> &str {
        match self {
            Data::Library(_) => "",
            Data::Form(f) => &f.properties,
            Data::PlotFrame(f) => &f.properties,
        }
    }

    pub fn category(&self) -> Category {
        match self {
            Data::Library(_) => Category::SymbolLibrary,
            Data::Form(_) => Category::Form,
            Data::PlotFrame(_) => Category::PlotFrame,
        }
    }

    pub fn name(&self) -> &str {
        match self {
            Data::Library(l) => &l.name,
            Data::Form(f) => &f.name,
            Data::PlotFrame(f) => &f.name,
        }
    }

    /// The text two items are compared by: equal text, identical data.
    pub fn content(&self) -> String {
        match self {
            Data::Library(l) => l
                .symbols
                .values()
                .map(|s| s.to_toml())
                .collect::<Vec<_>>()
                .join("\n"),
            // The name is the item's identity, compared without case apart from this.
            // The property definitions it carries depend on the project it was saved from.
            Data::Form(f) => Form {
                name: String::new(),
                properties: String::new(),
                ..(**f).clone()
            }
            .to_toml()
            .unwrap_or_default(),
            Data::PlotFrame(f) => PlotFrame {
                name: String::new(),
                properties: String::new(),
                ..(**f).clone()
            }
            .to_toml()
            .unwrap_or_default(),
        }
    }

    /// The type as the lists show it (PRJ-039: "form for title page").
    pub fn kind(&self) -> String {
        match self {
            Data::Form(f) if !f.form_type.is_empty() => format!("Form ({})", f.form_type),
            d => d.category().label().to_string(),
        }
    }
}

/// A master data item of the project or the pool.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub data: Data,
    /// Seconds since 1970; none when the copy records no date.
    pub modified: Option<i64>,
}

impl Item {
    fn key(&self) -> (Category, String) {
        key(self.data.category(), self.data.name())
    }
}

/// The identity of an item: category and name, case-insensitive (MD-002).
pub fn key(category: Category, name: &str) -> (Category, String) {
    (category, name.to_lowercase())
}

/// Whether two names are one (MD-002: case-insensitive).
pub fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// How a project item stands against the pool's (PRJ-039).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Identical,
    /// The project's is newer than the pool's.
    ProjectNewer,
    /// The pool's is newer than the project's.
    SystemNewer,
    /// They differ and no date tells which is newer.
    Different,
    /// Only in the project.
    OnlyProject,
    /// Only in the pool: not stored in the project.
    OnlySystem,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Identical => "Identical",
            Status::ProjectNewer => "Project newer",
            Status::SystemNewer => "System newer",
            Status::Different => "Different",
            Status::OnlyProject => "Only in project",
            Status::OnlySystem => "Not stored",
        }
    }
}

/// An item of both lists (PRJ-039), by category and name.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub category: Category,
    pub name: String,
    pub project: Option<Item>,
    pub system: Option<Item>,
    pub status: Status,
}

impl Row {
    pub fn kind(&self) -> String {
        self.project
            .as_ref()
            .or(self.system.as_ref())
            .map(|i| i.data.kind())
            .unwrap_or_default()
    }
}

/// The project's items against the pool's (PRJ-039, MD-009), sorted by name.
pub fn compare(project: Vec<Item>, system: Vec<Item>) -> Vec<Row> {
    let mut rows: BTreeMap<(String, Category), Row> = BTreeMap::new();
    for (is_project, items) in [(true, project), (false, system)] {
        for item in items {
            let (category, lower) = item.key();
            let row = rows.entry((lower, category)).or_insert_with(|| Row {
                category,
                name: item.data.name().to_string(),
                project: None,
                system: None,
                status: Status::Identical,
            });
            if is_project {
                row.project = Some(item);
            } else {
                row.system = Some(item);
            }
        }
    }
    rows.into_values()
        .map(|mut r| {
            r.status = status(r.project.as_ref(), r.system.as_ref());
            r
        })
        .collect()
}

fn status(project: Option<&Item>, system: Option<&Item>) -> Status {
    let (p, s) = match (project, system) {
        (Some(p), Some(s)) => (p, s),
        (Some(_), None) => return Status::OnlyProject,
        (None, _) => return Status::OnlySystem,
    };
    if p.data.content() == s.data.content() {
        return Status::Identical;
    }
    match (p.modified, s.modified) {
        (Some(a), Some(b)) if a > b => Status::ProjectNewer,
        (Some(a), Some(b)) if a < b => Status::SystemNewer,
        // A copy without a date was taken before dates were kept: the file is newer.
        (None, Some(_)) => Status::SystemNewer,
        _ => Status::Different,
    }
}

/// The filter of the synchronization lists (PRJ-039, MD-007).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Filter {
    /// Not activated.
    #[default]
    All,
    /// Every item that differs.
    Differences,
    /// Project items older than the pool's.
    ProjectOlder,
    /// Pool items older than the project's.
    SystemOlder,
}

impl Filter {
    pub const ALL: [Filter; 4] = [
        Filter::All,
        Filter::Differences,
        Filter::ProjectOlder,
        Filter::SystemOlder,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Filter::All => "Not activated",
            Filter::Differences => "Show differences",
            Filter::ProjectOlder => "Project master data",
            Filter::SystemOlder => "System master data",
        }
    }

    pub fn passes(self, r: &Row) -> bool {
        match self {
            Filter::All => true,
            Filter::Differences => r.status != Status::Identical,
            Filter::ProjectOlder => r.status == Status::SystemNewer,
            Filter::SystemOlder => r.status == Status::ProjectNewer,
        }
    }
}

fn modified_of(o: &crate::object::Object) -> Option<i64> {
    match o.get(MODIFIED_KEY) {
        Some(Value::DateTime(t)) => Some(*t),
        _ => None,
    }
}

/// The master data the project stores (MD-001).
pub fn project_items(doc: &Document) -> Vec<Item> {
    let mut out = Vec::new();
    for l in project_symbols::libraries(doc) {
        let Ok(symbols) = project_symbols::symbols(doc, l.id) else {
            continue;
        };
        let mut lib = SymbolLibrary::new(&l.name, "");
        lib.symbols = symbols.into_iter().map(|s| (s.number, s)).collect();
        out.push(Item {
            data: Data::Library(lib),
            modified: doc.get(l.id).and_then(modified_of),
        });
    }
    for o in doc.of_class(form::CLASS) {
        if let Some(f) = form::project_copy(doc, o.text(form::NAME_KEY)) {
            out.push(Item {
                data: Data::Form(Box::new(f)),
                modified: modified_of(o),
            });
        }
    }
    for o in doc.of_class(plot_frame::CLASS) {
        if let Some(f) = plot_frame::project_copy(doc, o.text(plot_frame::NAME_KEY)) {
            out.push(Item {
                data: Data::PlotFrame(Box::new((*f).clone())),
                modified: modified_of(o),
            });
        }
    }
    out
}

/// The master data the project's objects name (MD-009: Complete project): the symbol
/// libraries of components, the forms of report pages and blocks and the plot frames of
/// pages; `extra`, what the project's settings name, besides.
pub fn referenced(
    doc: &Document,
    extra: impl IntoIterator<Item = (Category, String)>,
) -> BTreeSet<(Category, String)> {
    let mut out: BTreeSet<(Category, String)> = extra
        .into_iter()
        .filter(|(_, n)| !n.trim().is_empty())
        .collect();
    for o in doc.iter() {
        let mut add = |c: Category, key: &str| {
            let n = o.text(key);
            if !n.trim().is_empty() {
                out.insert((c, n.to_string()));
            }
        };
        add(Category::SymbolLibrary, crate::component::LIBRARY_KEY);
        add(Category::Form, crate::report::FORM_KEY);
        add(Category::Form, crate::report::RECORD_FORM_KEY);
        add(Category::PlotFrame, plot_frame::FRAME_KEY);
    }
    // MD-029, MD-027: a stored form's conditional and next forms.
    for o in doc.of_class(form::CLASS) {
        if let Some(f) = form::project_copy(doc, o.text(form::NAME_KEY)) {
            out.extend(
                f.sub_forms
                    .into_iter()
                    .map(|s| s.form)
                    .chain(f.next_forms.into_iter().map(|n| n.form))
                    .filter(|n| !n.trim().is_empty())
                    .map(|n| (Category::Form, n)),
            );
        }
    }
    // EDT-012: the embedded forms of components' own contact images.
    for o in doc.of_class(crate::function::CLASS) {
        if let Some(c) = crate::contact_image::of(doc, o).filter(|c| c.user_defined)
            && !c.options.embedded_form.trim().is_empty()
        {
            out.insert((Category::Form, c.options.embedded_form));
        }
    }
    out
}

/// What the project references but does not store (MD-009), by case-insensitive name.
pub fn missing(
    doc: &Document,
    extra: impl IntoIterator<Item = (Category, String)>,
) -> Vec<(Category, String)> {
    let stored: BTreeSet<(Category, String)> = project_items(doc)
        .iter()
        .map(Item::key)
        .chain(
            // The special library and the built-in frames come with the program.
            [key(
                Category::SymbolLibrary,
                crate::connection_symbol::LIBRARY,
            )],
        )
        .chain(
            plot_frame::built_in()
                .iter()
                .map(|f| key(Category::PlotFrame, &f.name)),
        )
        .collect();
    referenced(doc, extra)
        .into_iter()
        .filter(|(c, n)| !stored.contains(&key(*c, n)))
        .collect()
}

/// The changes storing pool item `item` in the project (MD-009, PRJ-039): a new copy, or
/// the project's replaced, dated as the pool's. A symbol library already in the project
/// takes the pool's graphics only where they fit (DEV-021); its messages say where not, and
/// then nothing is changed (MD-009: the update stops).
pub fn store(doc: &Document, item: &Item) -> Result<Vec<Change>, String> {
    let date = |id: ObjectId| {
        item.modified
            .map(|t| Change::set(id, MODIFIED_KEY, Value::DateTime(t)))
    };
    let by_name = |class: &str, key: &str| {
        doc.of_class(class)
            .find(|o| same(o.text(key), item.data.name()))
            .map(|o| o.id)
    };
    // MD-002: the copy of the same name in another case is the one replaced, its name kept.
    let existing = |class: &str, key: &str| {
        doc.of_class(class)
            .map(|o| o.text(key))
            .find(|n| same(n, item.data.name()))
            .map(str::to_string)
    };
    let mut changes = match &item.data {
        Data::Form(f) => {
            let mut f = f.clone();
            f.name = existing(form::CLASS, form::NAME_KEY).unwrap_or(f.name);
            form::store_copy(doc, &f)?
        }
        Data::PlotFrame(f) => {
            let mut f = f.clone();
            f.name = existing(plot_frame::CLASS, plot_frame::NAME_KEY).unwrap_or(f.name);
            plot_frame::store_copy(doc, &f)?
        }
        Data::Library(lib) => {
            match project_symbols::libraries(doc)
                .into_iter()
                .find(|l| same(&l.name, &lib.name))
            {
                Some(l) => {
                    let u = project_symbols::update_graphics(doc, l.id, lib);
                    if !u.messages.is_empty() {
                        return Err(format!("{}: {}", lib.name, u.messages.join("; ")));
                    }
                    u.changes
                }
                None => {
                    let root = doc
                        .of_class(crate::props::class::PROJECT)
                        .next()
                        .ok_or("No project")?
                        .id;
                    project_symbols::add(doc, root, lib)?.1
                }
            }
        }
    };
    // The copy's date: on the object that exists, or on the one inserted.
    let target = match &item.data {
        Data::Form(_) => by_name(form::CLASS, form::NAME_KEY),
        Data::PlotFrame(_) => by_name(plot_frame::CLASS, plot_frame::NAME_KEY),
        Data::Library(_) => by_name(project_symbols::LIBRARY_CLASS, project_symbols::NAME_KEY),
    };
    match target {
        Some(id) => changes.extend(date(id)),
        None => {
            if let Some(t) = item.modified {
                let class = match item.data.category() {
                    Category::Form => form::CLASS,
                    Category::PlotFrame => plot_frame::CLASS,
                    Category::SymbolLibrary => project_symbols::LIBRARY_CLASS,
                };
                for c in &mut changes {
                    if let Change::Insert(o) = c
                        && o.class == class
                    {
                        o.props.insert_raw(MODIFIED_KEY, 0, Value::DateTime(t));
                    }
                }
            }
        }
    }
    Ok(changes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::object::Object;
    use crate::props::PropertyRegistry;

    fn project() -> Session {
        let root = Object::new(crate::props::class::PROJECT);
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("root", vec![Change::Insert(root)]).unwrap();
        s
    }

    fn form(name: &str, ty: &str) -> Item {
        Item {
            data: Data::Form(Box::new(Form::new(name, ty))),
            modified: Some(100),
        }
    }

    #[test]
    fn items_compare_by_name_content_and_date() {
        // PRJ-039, MD-002: names compare case-insensitively; identical content is identical
        // whatever the dates; otherwise the newer side says the status.
        let mut s = project();
        let c = store(&s.doc, &form("Parts", "parts_list")).unwrap();
        s.commit_system("f", c).unwrap();
        let project = project_items(&s.doc);
        assert_eq!(project[0].modified, Some(100));
        let mut newer = form("PARTS", "parts_list");
        newer.modified = Some(200);
        let rows = compare(project.clone(), vec![newer.clone()]);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].status, Status::Identical);
        if let Data::Form(f) = &mut newer.data {
            f.description = "changed".into();
        }
        let rows = compare(
            project.clone(),
            vec![newer.clone(), form("Cables", "cable")],
        );
        let parts = rows.iter().find(|r| r.name == "Parts").unwrap();
        assert_eq!(parts.status, Status::SystemNewer);
        assert!(Filter::ProjectOlder.passes(parts));
        assert!(!Filter::SystemOlder.passes(parts));
        let cables = rows.iter().find(|r| r.name == "Cables").unwrap();
        assert_eq!(cables.status, Status::OnlySystem);
        assert_eq!(cables.kind(), "Form (cable)");
        // Storing the newer replaces the copy and takes its date.
        let c = store(&s.doc, &newer).unwrap();
        s.commit_system("u", c).unwrap();
        let rows = compare(project_items(&s.doc), vec![newer]);
        assert_eq!(rows[0].status, Status::Identical);
        assert_eq!(rows[0].project.as_ref().unwrap().modified, Some(200));
    }

    #[test]
    fn referenced_master_data_the_project_lacks_is_missing() {
        // MD-009 Complete project: a page naming a frame and a form the project lacks.
        let mut s = project();
        let root = s
            .doc
            .of_class(crate::props::class::PROJECT)
            .next()
            .unwrap()
            .id;
        let mut page = Object::new(crate::props::class::PAGE);
        page.parent = Some(root);
        page.props
            .insert_raw(plot_frame::FRAME_KEY, 0, Value::Text("Company A3".into()));
        page.props
            .insert_raw(crate::report::FORM_KEY, 0, Value::Text("Parts".into()));
        s.commit_system("p", vec![Change::Insert(page)]).unwrap();
        let built_in = plot_frame::built_in()[0].name.clone();
        let missing = missing(
            &s.doc,
            [
                (Category::PlotFrame, built_in),
                (Category::Form, "parts".into()),
            ],
        );
        assert_eq!(
            missing,
            vec![
                (Category::Form, "Parts".into()),
                (Category::Form, "parts".into()),
                (Category::PlotFrame, "Company A3".into())
            ]
        );
        let c = store(&s.doc, &form("PARTS", "parts_list")).unwrap();
        s.commit_system("f", c).unwrap();
        assert_eq!(
            super::missing(&s.doc, []),
            vec![(Category::PlotFrame, "Company A3".into())]
        );
    }
}
