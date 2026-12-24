//! Filters in the user interface (T1.21; spec UI-023, UI-024, PAGE-010, PDAT-013): the
//! filter selector with quick input, the filter dialog, and the identifier picker.

use std::collections::BTreeSet;

use eframe::egui::{self, RichText};
use seized_core::filter::{Criterion, Filter, Operator, Row};
use seized_core::identifier::Block;
use seized_core::identifier_db;
use seized_core::object::Object;
use seized_core::scheme::{SchemeOrigin, SchemeSet};

use crate::i18n::I18n;
use crate::state::AppState;
use crate::widgets::{SchemeCmd, SchemeTarget, run_scheme_cmd, scheme_bar};

/// The filters of one list (a scheme group) and the one in use.
#[derive(Debug, Clone, PartialEq)]
pub struct FilterChoice {
    pub schemes: SchemeSet,
    /// The active filter: its scheme name and its criteria as currently used (quick input
    /// changes them).
    pub active: Option<(String, Filter)>,
    /// The filter deactivated last, for "Activate" in the selector's menu.
    pub last: Option<String>,
}

impl FilterChoice {
    pub fn new(group: &str) -> Self {
        let mut schemes = SchemeSet::new(group, Filter::default().to_values());
        for (name, description, filter) in seized_core::fluid_schemes::filters(group) {
            schemes.ship(name, description, filter.to_values());
        }
        Self {
            schemes,
            active: None,
            last: None,
        }
    }

    pub fn filter(&self) -> Option<&Filter> {
        self.active.as_ref().map(|(_, f)| f)
    }

    /// Activates a scheme (`None`: "Not activated").
    pub fn activate(&mut self, name: Option<&str>) -> Result<(), String> {
        let next = match name {
            None => None,
            Some(n) => {
                let s = self
                    .schemes
                    .get(n)
                    .ok_or_else(|| format!("no filter named {n}"))?;
                Some((n.to_string(), Filter::from_values(&s.values)?))
            }
        };
        if let Some((old, _)) = self.active.take() {
            self.last = Some(old);
        }
        self.active = next;
        Ok(())
    }

    /// Whether `obj` passes the active filter (everything passes without one).
    pub fn passes(&self, obj: &Object, fmt: &seized_core::value::DisplayFormat) -> bool {
        self.filter().is_none_or(|f| f.matches(obj, fmt))
    }
}

/// Which list a filter dialog edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterTarget {
    Pages,
    Identifiers,
    /// Projects in project management (PRJ-020).
    Projects,
    /// Symbols in the symbol selection (DEV-026).
    Symbols,
    /// Functions in the device navigator (FUN-013).
    Functions,
    /// Parts in the parts editor (PART-007).
    Parts,
    /// The objects of a project-data navigator.
    Nav(NavList),
}

/// The project-data navigators with a filter of their own (CON-039, CON-020, CON-044,
/// TRM-028, TRM-043, CAB-029, PLC-015). Each filters the objects its rows stand for: the
/// terminals of strips, the pins of plugs, the functions of cables, the PLC functions,
/// connections, interruption points and potential definition points. A row grouping
/// several of them shows with those that pass, when any does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum NavList {
    Strips,
    Plugs,
    Cables,
    Connections,
    Interruptions,
    Potentials,
    Plc,
    /// The bill of materials navigator (PDAT-023): its entries, as [`seized_core::bom::tested`]
    /// makes them, not objects of the project.
    Bom,
    /// The device list (FUN-023): its entries with their derived values
    /// ([`crate::device_list_ui::tested`]).
    DeviceList,
    /// The macro navigator (MAC-011): its macro boxes.
    Macros,
    /// The pre-planning navigator (PRE-011): its segments.
    Segments,
    /// The segment template navigator (PRE-031): its templates, as the segments they make.
    Templates,
    /// The topology navigator (CAB-058): routing paths, routing points and targets.
    Topology,
    /// The wire harness navigator (CAB-075): definitions and components.
    Harness,
    /// The comments navigator (PRJ-074).
    Comments,
    /// The 2D panel layout navigator (GED-073): the parts of the devices and their
    /// placements, as [`seized_core::panel_tree::tested`] makes them.
    PanelLayout,
    /// The layout space navigator (P3D-003): the items of its layout spaces.
    LayoutSpaces,
    /// The templates of the automatic interpretation (P3D-034).
    Interpretation,
    /// The 3D mounting layout navigator (P3D-006): the main functions of its devices.
    MountingLayout,
    /// The pipings navigator (PRE-058): its piping definition points.
    Pipings,
}

impl NavList {
    pub const ALL: [NavList; 20] = [
        NavList::Strips,
        NavList::Plugs,
        NavList::Cables,
        NavList::Connections,
        NavList::Interruptions,
        NavList::Potentials,
        NavList::Plc,
        NavList::Bom,
        NavList::DeviceList,
        NavList::Macros,
        NavList::Segments,
        NavList::Templates,
        NavList::Topology,
        NavList::Harness,
        NavList::Comments,
        NavList::PanelLayout,
        NavList::LayoutSpaces,
        NavList::Interpretation,
        NavList::MountingLayout,
        NavList::Pipings,
    ];

    /// The scheme group of its filters.
    pub fn group(self) -> &'static str {
        match self {
            NavList::Strips => "filter.terminal_strips",
            NavList::Plugs => "filter.plugs",
            NavList::Cables => "filter.cables",
            NavList::Connections => "filter.connections",
            NavList::Interruptions => "filter.interruption_points",
            NavList::Potentials => "filter.potentials",
            NavList::Plc => "filter.plc",
            NavList::Bom => "filter.bill_of_materials",
            NavList::DeviceList => "filter.device_list",
            NavList::Macros => "filter.macros",
            NavList::Segments => "filter.segments",
            NavList::Templates => "filter.segment_templates",
            NavList::Topology => "filter.topology",
            NavList::Harness => "filter.wire_harnesses",
            NavList::Comments => "filter.comments",
            NavList::PanelLayout => "filter.panel_layout",
            NavList::LayoutSpaces => "filter.layout_spaces",
            NavList::Interpretation => "filter.interpretation_templates",
            NavList::MountingLayout => "filter.mounting_layout_3d",
            NavList::Pipings => "filter.pipings",
        }
    }

    /// The class whose properties the filter offers.
    pub fn class(self) -> &'static str {
        match self {
            NavList::Connections => seized_core::connection::CLASS,
            NavList::Potentials => seized_core::potential::CLASS,
            NavList::Interruptions => seized_core::interruption::CLASS,
            NavList::DeviceList => seized_core::device_list::CLASS,
            NavList::Macros => seized_core::macro_box::CLASS,
            NavList::Segments | NavList::Templates => seized_core::segments::CLASS,
            NavList::Comments => seized_core::comment::CLASS,
            NavList::Pipings => seized_core::piping::CLASS,
            _ => seized_core::function::CLASS,
        }
    }

    /// Whether `o` is one of the objects this navigator lists.
    pub fn lists(self, o: &Object) -> bool {
        use seized_core::{cable, plc, plug, terminal};
        // A harness holds connections besides functions.
        if o.class != self.class() && self != NavList::Harness {
            return false;
        }
        match self {
            NavList::Strips => terminal::is_terminal(o),
            NavList::Plugs => plug::is_pin(o) || plug::is_plug_definition(o),
            // FLU-032: conduits and lines are listed by the device navigator only.
            NavList::Cables => (cable::is_cable(o) && !cable::is_conduit(o)) || cable::is_shield(o),
            NavList::Plc => plc::is_point(o) || plc::is_box(o),
            NavList::Connections | NavList::Interruptions | NavList::Potentials => true,
            NavList::Bom | NavList::PanelLayout | NavList::Templates => false,
            NavList::DeviceList | NavList::Macros | NavList::Segments | NavList::Pipings => true,
            NavList::Topology => seized_core::topology::nav_kind(o).is_some(),
            NavList::Harness => seized_core::harness::is_listed(o),
            NavList::Comments => seized_core::comment::is(o),
            NavList::LayoutSpaces | NavList::Interpretation => seized_core::placement3d::is_item(o),
            NavList::MountingLayout => !seized_core::placement3d::is_item(o),
        }
    }

    /// `o` as the filter tests it: functions with their definition and representation
    /// type by name (FUN-013).
    pub fn tested(self, o: &Object) -> Object {
        if o.class == seized_core::function::CLASS {
            seized_core::filter::function_object(o)
        } else if o.class == seized_core::connection::CLASS {
            seized_core::filter::named_object(o)
        } else {
            o.clone()
        }
    }
}

/// The properties a symbol filter tests, as (key, name) (DEV-026).
pub const SYMBOL_CRITERIA: [(&str, &str); 6] = [
    ("name", "Symbol name"),
    ("number", "Symbol number"),
    ("description", "Description"),
    ("symbol_library", "Symbol library"),
    ("function_definition", "Function definition"),
    ("function_category", "Function category"),
];

/// A symbol of `library` as an object a filter can test (DEV-026).
pub fn symbol_object(library: &str, s: &seized_core::symbol::Symbol) -> Object {
    use seized_core::value::Value;
    let def = s
        .function
        .as_deref()
        .and_then(|k| seized_core::function_definitions::library().get(k));
    let mut o = Object::new(seized_core::project_symbols::SYMBOL_CLASS);
    for (k, v) in [
        ("name", Value::Text(s.name.clone())),
        ("number", Value::Int(i64::from(s.number))),
        ("description", Value::Text(s.description.clone())),
        ("symbol_library", Value::Text(library.to_string())),
        (
            "function_definition",
            Value::Text(def.map(|d| d.path[4].clone()).unwrap_or_default()),
        ),
        (
            "function_category",
            Value::Text(def.map(|d| d.path[2].clone()).unwrap_or_default()),
        ),
    ] {
        o.props.insert_raw(k, 0, v);
    }
    o
}

/// The pseudo-property of the comment filter that says whether a comment lies on a page
/// (PRJ-074).
const COMMENT_PLACED_KEY: &str = "comment.placed";

/// The pseudo-property of the project filter that holds a project's folder (PRJ-020).
pub const DIRECTORY_KEY: &str = "directory";

/// A managed project as an object the filter can test: its properties and its folder.
pub fn project_object(p: &seized_store::management::ManagedProject) -> Object {
    let mut o = Object::new(seized_core::props::class::PROJECT);
    for (k, v) in &p.properties {
        o.props.insert_raw(k, 0, v.clone());
    }
    let dir = p
        .path
        .parent()
        .map(|d| d.display().to_string())
        .unwrap_or_default();
    o.props
        .insert_raw(DIRECTORY_KEY, 0, seized_core::value::Value::Text(dir));
    o
}

/// The filter dialog (UI-024): a scheme's rows being edited.
#[derive(Debug, Clone, PartialEq)]
pub struct FilterDialog {
    pub target: FilterTarget,
    pub scheme: String,
    pub filter: Filter,
    pub name: String,
    pub message: Option<String>,
    /// The find field of the criteria tree (UI-024).
    pub find: String,
    /// The scheme becomes the navigator's filter when saved; not while a working section's
    /// criteria are edited (PRJ-077).
    pub activate: bool,
}

impl FilterDialog {
    /// The dialog editing filter scheme `scheme` of `target`.
    fn new(target: FilterTarget, scheme: String, filter: Filter) -> Self {
        FilterDialog {
            target,
            scheme,
            filter,
            name: String::new(),
            message: None,
            find: String::new(),
            activate: true,
        }
    }
}

/// A property offered as a criterion, under its group in the criteria tree (UI-024).
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub key: String,
    pub label: String,
    /// The tree node it sits under; empty: the listed objects' own properties.
    pub group: &'static str,
}

/// The group of the criteria on functions placed on a page (PAGE-010).
const PLACED_GROUP: &str = "Functions on the page";

/// The identifier picker (PDAT-013) for one block of a structure field.
#[derive(Debug, Clone, PartialEq)]
pub struct IdentifierPicker {
    pub block: Block,
    pub selected: Option<String>,
    /// For the object identifier: the block whose identifiers are listed (PDAT-013, ADR-0026).
    pub source: Option<Block>,
    /// The tree view instead of the list (PDAT-013).
    pub tree: bool,
    /// Tree nodes closed, by identifier.
    pub collapsed: std::collections::HashSet<String>,
}

/// The blocks whose identifiers an object identifier can name (ADR-0026): the identifying
/// ones with identifier tables.
pub const OBJECT_SOURCES: [Block; 6] = [
    Block::FunctionalAssignment,
    Block::FunctionDesignation,
    Block::InstallationSite,
    Block::LocationDesignation,
    Block::UserDefined,
    Block::Device,
];

impl IdentifierPicker {
    pub fn new(block: Block) -> Self {
        IdentifierPicker {
            block,
            selected: None,
            source: (block == Block::ObjectIdentifier).then_some(Block::FunctionDesignation),
            tree: false,
            collapsed: Default::default(),
        }
    }

    /// The block whose identifiers are listed.
    pub fn listed(&self) -> Block {
        self.source.unwrap_or(self.block)
    }
}

/// One row of the identifier picker's tree (PDAT-013): an identifier under the listed one
/// it continues with the block's separator (A1 > A1.B2).
#[derive(Debug, Clone, PartialEq)]
pub struct TreeRow {
    pub depth: usize,
    pub value: String,
    /// The part after its parent and the separator; the whole value at the top.
    pub label: String,
    pub has_children: bool,
}

/// The tree of `values` (in their order, parents before children) by `separator`, without
/// the rows below a node in `collapsed`.
pub fn identifier_tree(
    values: &[String],
    separator: &str,
    collapsed: &std::collections::HashSet<String>,
) -> Vec<TreeRow> {
    let parent = |v: &str| -> Option<String> {
        if separator.is_empty() {
            return None;
        }
        // The nearest listed prefix ending before a separator.
        let mut at = v.len();
        while let Some(k) = v[..at].rfind(separator) {
            let p = &v[..k];
            if values.iter().any(|x| x == p) {
                return Some(p.to_string());
            }
            at = k;
        }
        None
    };
    let parents: Vec<Option<String>> = values.iter().map(|v| parent(v)).collect();
    let mut out = Vec::new();
    let mut depth_of: std::collections::HashMap<&str, usize> = Default::default();
    let mut hidden: std::collections::HashSet<&str> = Default::default();
    for (v, p) in values.iter().zip(&parents) {
        let (depth, label) = match p {
            Some(p) => (
                depth_of.get(p.as_str()).map_or(0, |d| d + 1),
                v[p.len() + separator.len()..].to_string(),
            ),
            None => (0, v.clone()),
        };
        depth_of.insert(v, depth);
        if let Some(p) = p
            && (hidden.contains(p.as_str()) || collapsed.contains(p))
        {
            hidden.insert(v);
            continue;
        }
        out.push(TreeRow {
            depth,
            value: v.clone(),
            label,
            has_children: parents.iter().any(|x| x.as_deref() == Some(v.as_str())),
        });
    }
    out
}

impl AppState {
    pub fn filter_choice(&self, target: FilterTarget) -> &FilterChoice {
        match target {
            FilterTarget::Pages => &self.page_filter,
            FilterTarget::Identifiers => &self.identifier_filter,
            FilterTarget::Projects => &self.project_filter,
            FilterTarget::Functions => &self.function_filter,
            FilterTarget::Symbols => &self.symbol_filter,
            FilterTarget::Parts => &self.parts_filter,
            FilterTarget::Nav(n) => &self.nav_filters[&n],
        }
    }

    fn filter_choice_mut(&mut self, target: FilterTarget) -> &mut FilterChoice {
        match target {
            FilterTarget::Pages => &mut self.page_filter,
            FilterTarget::Identifiers => &mut self.identifier_filter,
            FilterTarget::Projects => &mut self.project_filter,
            FilterTarget::Functions => &mut self.function_filter,
            FilterTarget::Symbols => &mut self.symbol_filter,
            FilterTarget::Parts => &mut self.parts_filter,
            FilterTarget::Nav(n) => self
                .nav_filters
                .get_mut(&n)
                .expect("every navigator has its filters"),
        }
    }

    /// Activates a filter of `target` (`None`: deactivates); the page filter is remembered.
    pub fn activate_filter(
        &mut self,
        target: FilterTarget,
        name: Option<&str>,
    ) -> Result<(), String> {
        match target {
            FilterTarget::Pages => self.activate_page_filter(name),
            _ => self.filter_choice_mut(target).activate(name),
        }
    }

    /// The filter scheme `name` of `target`, as an action's parameter names it.
    pub(crate) fn filter_named(
        &self,
        target: FilterTarget,
        name: &str,
    ) -> Result<Filter, seized_core::action::ActionError> {
        let scheme = self
            .filter_choice(target)
            .schemes
            .get(name)
            .ok_or_else(|| crate::action_params::failed(format!("There is no filter {name}")))?;
        Filter::from_values(&scheme.values).map_err(crate::action_params::failed)
    }

    /// Runs `run` with the filter of `target` that the parameter `name` of an action names in
    /// use, and the user's own back afterwards; without the parameter the user's stays.
    pub(crate) fn with_filter<T>(
        &mut self,
        target: FilterTarget,
        c: &seized_core::action::ActionContext,
        name: &str,
        run: impl FnOnce(&mut Self) -> Result<T, seized_core::action::ActionError>,
    ) -> Result<T, seized_core::action::ActionError> {
        let Some(scheme) = crate::action_params::given(c, name) else {
            return run(self);
        };
        let mine = self.filter_choice(target).clone();
        // Not `activate_filter`, which remembers the page filter as the user's.
        self.filter_choice_mut(target)
            .activate(Some(scheme))
            .map_err(|e| crate::action_params::failed(format!("{name}: {e}")))?;
        let result = run(self);
        *self.filter_choice_mut(target) = mine;
        result
    }

    /// Whether `o` passes navigator `list`'s filter (everything passes without one).
    pub fn nav_passes(&self, list: NavList, o: &Object) -> bool {
        let Some(f) = self.nav_filters[&list].filter() else {
            return true;
        };
        let mut tested = list.tested(o);
        // NEWS-011: an interruption point's check messages are tested as properties.
        if o.class == seized_core::interruption::CLASS
            && let Some(ctx) = self.derived()
        {
            for key in [
                seized_core::check::MESSAGES_AVAILABLE_KEY,
                seized_core::check::MESSAGE_TEXT_KEY,
            ] {
                if let Some(v) = seized_core::derived::value(&ctx, o, key, 0) {
                    tested.props.insert_raw(key, 0, v);
                }
            }
        }
        // PRJ-074: a comment is tested by where it is, too.
        if list == NavList::Comments
            && let Some(doc) = self.session().map(|s| &s.doc)
        {
            let page = seized_core::comment::page_of(doc, o).and_then(|p| doc.get(p));
            let name = page
                .map(|p| seized_core::page::PageRef(p).full_name(&self.page_structure))
                .unwrap_or_default();
            for (key, v) in [
                (
                    seized_core::derived::PAGE_NAME_FULL_KEY,
                    seized_core::value::Value::Text(name),
                ),
                (
                    COMMENT_PLACED_KEY,
                    seized_core::value::Value::Bool(page.is_some()),
                ),
            ] {
                tested.props.insert_raw(key, 0, v);
            }
        }
        f.matches(&tested, &self.display_format())
    }

    /// Whether navigator `list` has an active filter.
    pub fn nav_filtered(&self, list: NavList) -> bool {
        self.nav_filters[&list].active.is_some()
    }

    /// The project's symbols as objects a symbol filter tests (DEV-026).
    pub fn symbol_objects(&self) -> Vec<Object> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        seized_core::project_symbols::libraries(&s.doc)
            .into_iter()
            .flat_map(|l| {
                seized_core::project_symbols::symbols(&s.doc, l.id)
                    .unwrap_or_default()
                    .iter()
                    .map(|x| symbol_object(&l.name, x))
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    /// Activates a page filter (PAGE-010) and remembers it for the next start.
    pub fn activate_page_filter(&mut self, name: Option<&str>) -> Result<(), String> {
        self.page_filter.activate(name)?;
        // An additional navigator's filter is its own (UI-046): only the main one's is kept.
        if self.nav_group.is_some() {
            return Ok(());
        }
        self.set_setting(
            "user.filter.pages",
            seized_core::value::Value::Text(name.unwrap_or_default().into()),
        )
    }

    /// Whether function `o` passes the device navigator's filter (FUN-013).
    pub fn function_visible(&self, o: &Object) -> bool {
        self.function_filter.filter().is_none_or(|f| {
            f.matches(
                &seized_core::filter::function_object(o),
                &self.display_format(),
            )
        })
    }

    /// Whether a page passes the page filter.
    pub fn page_visible(&self, page: &Object) -> bool {
        // ADR-0098: the user's working section limits every navigator.
        self.in_section(page.id)
            && self
                .page_filter
                .filter()
                .is_none_or(|f| self.page_passes(f, page))
    }

    /// Whether `page` passes `filter`: with criteria on placed functions or the search
    /// results, as [`seized_core::filter::page_object`] shows it (PAGE-010).
    pub fn page_passes(&self, filter: &Filter, page: &Object) -> bool {
        let fmt = self.display_format();
        match self.session().filter(|_| filter.tests_placed()) {
            Some(s) => {
                let o =
                    seized_core::filter::page_object(&s.doc, page, self.results_on_page(page.id));
                filter.matches(&o, &fmt)
            }
            None => filter.matches(page, &fmt),
        }
    }

    /// Stores a filter in its scheme (user schemes in the user's file, project schemes in the
    /// project) and makes it the active one.
    pub fn save_filter(
        &mut self,
        target: FilterTarget,
        name: &str,
        filter: &Filter,
    ) -> Result<(), String> {
        let choice = self.filter_choice_mut(target);
        choice
            .schemes
            .save(name, filter.to_values())
            .map_err(|e| e.to_string())?;
        if choice.active.as_ref().is_some_and(|(n, _)| n == name) {
            choice.active = Some((name.to_string(), filter.clone()));
        }
        let set = choice.schemes.clone();
        self.save_scheme_set(&set)
    }

    /// Values of a property among the objects a filter applies to, for the value picker.
    fn filter_values(&self, target: FilterTarget, key: &str) -> Vec<String> {
        let fmt = self.display_format();
        let objects: Vec<Object> = match target {
            FilterTarget::Projects => self
                .managed_projects()
                .unwrap_or_default()
                .iter()
                .map(project_object)
                .collect(),
            FilterTarget::Symbols => self.symbol_objects(),
            FilterTarget::Parts => self.parts.as_ref().map_or_else(Vec::new, |p| {
                seized_core::parts::parts(&p.session.doc).cloned().collect()
            }),
            FilterTarget::Functions => self.session().map_or_else(Vec::new, |s| {
                s.doc
                    .of_class(seized_core::function::CLASS)
                    .map(seized_core::filter::function_object)
                    .collect()
            }),
            FilterTarget::Nav(NavList::Bom) => self.session().map_or_else(Vec::new, |s| {
                self.bom_entries()
                    .iter()
                    .map(|e| seized_core::bom::tested(&s.doc, e))
                    .collect()
            }),
            FilterTarget::Nav(NavList::PanelLayout) => self.session().map_or_else(Vec::new, |s| {
                seized_core::panel_layout::part_rows(&s.doc, &self.completion())
                    .iter()
                    .filter_map(|r| seized_core::panel_tree::tested_row(&s.doc, r))
                    .collect()
            }),
            FilterTarget::Nav(NavList::DeviceList) => self.session().map_or_else(Vec::new, |s| {
                seized_core::device_list::entries(&s.doc)
                    .into_iter()
                    .map(|o| crate::device_list_ui::tested(&s.doc, o))
                    .collect()
            }),
            FilterTarget::Nav(n) => self.session().map_or_else(Vec::new, |s| {
                s.doc
                    .iter()
                    .filter(|o| n.lists(o))
                    .map(|o| n.tested(o))
                    .collect()
            }),
            _ => {
                let Some(s) = self.session() else {
                    return Vec::new();
                };
                if target == FilterTarget::Pages {
                    // Pages as their filter tests them: with their placed functions.
                    s.doc
                        .of_class(seized_core::props::class::PAGE)
                        .map(|p| {
                            seized_core::filter::page_object(&s.doc, p, self.results_on_page(p.id))
                        })
                        .collect()
                } else {
                    s.doc.of_class(identifier_db::CLASS).cloned().collect()
                }
            }
        };
        let set: BTreeSet<String> = objects
            .iter()
            .flat_map(|o| o.props.iter().filter(|(k, _, _)| *k == key))
            .map(|(_, _, v)| v.display(&fmt))
            .filter(|v| !v.is_empty())
            .collect();
        set.into_iter().collect()
    }

    /// Properties offered as criteria, by group: the listed objects' own (for pages, with
    /// whether they are in the search results), then the functions placed on pages
    /// (PAGE-010).
    pub(crate) fn filter_criteria(&self, target: FilterTarget) -> Vec<Choice> {
        let own = |(key, label): (String, String)| Choice {
            key,
            label,
            group: "",
        };
        let class = match target {
            FilterTarget::Pages => seized_core::props::class::PAGE,
            FilterTarget::Identifiers => identifier_db::CLASS,
            FilterTarget::Projects => seized_core::props::class::PROJECT,
            FilterTarget::Functions => seized_core::function::CLASS,
            FilterTarget::Nav(n) => n.class(),
            FilterTarget::Parts => seized_core::parts::CLASS,
            FilterTarget::Symbols => {
                return SYMBOL_CRITERIA
                    .iter()
                    .map(|(k, n)| own((k.to_string(), n.to_string())))
                    .collect();
            }
        };
        // Project management works without an open project: the standard registry then.
        let registry = match (target, self.session()) {
            (FilterTarget::Parts, _) => match &self.parts {
                Some(p) => &p.session.registry,
                None => seized_core::props::PropertyRegistry::shared(),
            },
            (_, Some(s)) => &s.registry,
            (_, None) => seized_core::props::PropertyRegistry::shared(),
        };
        let mut v: Vec<(String, String)> = registry
            .listed(class)
            .map(|d| (d.key.clone(), d.name.clone()))
            .collect();
        if target == FilterTarget::Projects {
            v.push((DIRECTORY_KEY.into(), "Directory".into()));
        }
        if target == FilterTarget::Nav(NavList::Comments) {
            v.push((
                seized_core::derived::PAGE_NAME_FULL_KEY.into(),
                "Page".into(),
            ));
            v.push((COMMENT_PLACED_KEY.into(), "Placed".into()));
        }
        v.sort_by(|a, b| a.1.cmp(&b.1));
        let mut out: Vec<Choice> = v.into_iter().map(own).collect();
        // GED-072: the parts on panels are filtered by their reference data.
        if target == FilterTarget::Nav(NavList::PanelLayout) {
            out.extend(
                registry
                    .listed(seized_core::part_reference::CLASS)
                    .map(|d| Choice {
                        key: d.key.clone(),
                        label: d.name.clone(),
                        group: "Part references",
                    }),
            );
        }
        if target == FilterTarget::Pages {
            out.extend(
                seized_core::filter::placed_criteria()
                    .into_iter()
                    .map(|(k, l)| Choice {
                        key: format!("{}{k}", seized_core::filter::PLACED_PREFIX),
                        label: l.to_string(),
                        group: PLACED_GROUP,
                    }),
            );
        }
        out
    }
}

/// What the filter selector asks for.
#[derive(Debug, Default)]
pub struct SelectorOut {
    /// Activate this filter (`Some(None)`: deactivate).
    pub activate: Option<Option<String>>,
    /// Open the filter dialog.
    pub edit: bool,
    /// A quick-input value was entered: the active filter changed.
    pub quick: bool,
}

/// The filter drop-down with its "…" button, Deactivate/Activate menu (PAGE-010) and the
/// quick-input fields of the active filter (UI-023).
pub fn selector(ui: &mut egui::Ui, i: &I18n, id: &str, choice: &mut FilterChoice) -> SelectorOut {
    let mut out = SelectorOut::default();
    let off = i.tr("- Not activated -").to_string();
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Filter"));
        let current = choice
            .active
            .as_ref()
            .map_or(off.clone(), |(n, _)| n.clone());
        let r = egui::ComboBox::from_id_salt(("filter", id))
            .selected_text(&current)
            .show_ui(ui, |ui| {
                if ui.selectable_label(choice.active.is_none(), &off).clicked() {
                    out.activate = Some(None);
                }
                // Two headings when both kinds exist (UI-023).
                let headings = choice
                    .schemes
                    .iter()
                    .any(|s| s.origin == SchemeOrigin::Project);
                for (origin, heading) in [
                    (SchemeOrigin::Shipped, None),
                    (SchemeOrigin::User, Some("User-specific")),
                    (SchemeOrigin::Project, Some("Project-specific")),
                ] {
                    let names: Vec<String> = choice
                        .schemes
                        .iter()
                        .filter(|s| s.origin == origin)
                        .map(|s| s.name.clone())
                        .collect();
                    if headings
                        && !names.is_empty()
                        && let Some(h) = heading
                    {
                        ui.label(RichText::new(i.tr(h)).weak());
                    }
                    for n in names {
                        if ui.selectable_label(current == n, &n).clicked() {
                            out.activate = Some(Some(n));
                        }
                    }
                }
            })
            .response
            .labelled_by(l.id);
        r.context_menu(|ui| {
            if choice.active.is_some() {
                if ui.button(i.tr("Deactivate")).clicked() {
                    out.activate = Some(None);
                    ui.close();
                }
            } else if let Some(last) = choice.last.clone()
                && ui.button(format!("{} {last}", i.tr("Activate"))).clicked()
            {
                out.activate = Some(Some(last));
                ui.close();
            }
        });
        out.edit = ui
            .small_button("…")
            .on_hover_text(i.tr("Edit filters"))
            .clicked();
    });
    // Quick input: one field per criterion or combined group; Enter applies the value.
    if let Some((_, filter)) = &mut choice.active {
        for (n, rows) in filter.quick_inputs().into_iter().enumerate() {
            let Some(Row::Criterion(c)) = filter.rows.get(rows[0]).cloned() else {
                continue;
            };
            ui.horizontal(|ui| {
                let l = ui.label(format!("{} {}", c.key, c.op.symbol()));
                let key = egui::Id::unique(("quick", id, n));
                let mut text =
                    ui.data_mut(|d| d.get_temp::<String>(key).unwrap_or(c.value.clone()));
                let r = ui.text_edit_singleline(&mut text).labelled_by(l.id);
                if r.lost_focus() && ui.input(|inp| inp.key_pressed(egui::Key::Enter)) {
                    filter.set_values(&rows, text.trim());
                    out.quick = true;
                    ui.data_mut(|d| d.remove::<String>(key));
                } else if r.changed() {
                    ui.data_mut(|d| d.insert_temp(key, text));
                }
            });
        }
    }
    out
}

/// A project-data navigator's filter selector, run against its filters.
pub fn nav_selector(state: &mut AppState, ui: &mut egui::Ui, list: NavList) {
    let i = state.i18n.clone();
    let choice = state
        .nav_filters
        .get_mut(&list)
        .expect("every navigator has its filters");
    let out = selector(ui, &i, list.group(), choice);
    apply_selector(state, FilterTarget::Nav(list), out);
}

/// Runs the selector's requests against `target`'s filters; errors go to the status.
pub fn apply_selector(state: &mut AppState, target: FilterTarget, out: SelectorOut) {
    let result = match out.activate {
        Some(name) => state.activate_filter(target, name.as_deref()),
        None => Ok(()),
    };
    if let Err(e) = result {
        state.status = e;
    }
    // Quick input writes the value back into the scheme when it can be changed (UI-023).
    if out.quick
        && let Some((name, filter)) = state.filter_choice(target).active.clone()
        && state
            .filter_choice(target)
            .schemes
            .get(&name)
            .is_some_and(|s| !s.origin.read_only())
        && let Err(e) = state.save_filter(target, &name, &filter)
    {
        state.report_error(format!("Saving the filter failed: {e}"));
    }
    if out.edit {
        let choice = state.filter_choice(target);
        let (scheme, filter) = choice.active.clone().unwrap_or_else(|| {
            let name = seized_core::scheme::DEFAULT_SCHEME.to_string();
            let f = choice
                .schemes
                .get(&name)
                .and_then(|s| Filter::from_values(&s.values).ok())
                .unwrap_or_default();
            (name, f)
        });
        state.filter_dialog = Some(FilterDialog::new(target, scheme, filter));
    }
}

/// Opens the filter dialog on filter scheme `scheme` of `target`, the default one while it
/// names none, leaving the active filter alone: for a working section (PRJ-077) or a
/// bundling scheme (RTE-032).
pub fn edit_scheme(state: &mut AppState, target: FilterTarget, scheme: &str) {
    let schemes = &state.filter_choice(target).schemes;
    let name = if schemes.get(scheme).is_some() {
        scheme
    } else {
        seized_core::scheme::DEFAULT_SCHEME
    };
    let filter = schemes
        .get(name)
        .and_then(|s| Filter::from_values(&s.values).ok())
        .unwrap_or_default();
    let d = FilterDialog::new(target, name.to_string(), filter);
    state.filter_dialog = Some(FilterDialog {
        activate: false,
        ..d
    });
}

/// The filter dialog (UI-024): scheme toolbar, the rows, OK/Apply/Cancel.
pub fn dialog(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.filter_dialog.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let mut close = false;
    let criteria = state.filter_criteria(d.target);
    egui::Window::new(i.tr("Filter"))
        .open(&mut open)
        .default_width(720.0)
        .show(ctx, |ui| {
            let cmd = scheme_bar(
                ui,
                &i,
                "filter_schemes",
                &state.filter_choice(d.target).schemes,
                &d.scheme,
            );
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Name"));
                ui.text_edit_singleline(&mut d.name).labelled_by(l.id);
            });
            scheme_command(state, &i, &mut d, cmd);
            ui.separator();
            rows_table(state, ui, &i, &mut d);
            ui.horizontal(|ui| {
                if ui.button(i.tr("Add criterion")).clicked() {
                    let key = criteria.first().map(|c| c.key.as_str()).unwrap_or("");
                    d.filter
                        .rows
                        .push(Row::Criterion(Criterion::new(key, Operator::Equal, "")));
                }
                if ui.button(i.tr("Add OR")).clicked() {
                    d.filter.rows.push(Row::Or);
                }
                if ui
                    .button(i.tr("Add (...)"))
                    .on_hover_text(i.tr("Group all following rows"))
                    .clicked()
                {
                    d.filter.rows.push(Row::Bracket);
                }
            });
            if let Some(m) = &d.message {
                ui.colored_label(ui.visuals().warn_fg_color, m);
            }
            ui.separator();
            ui.horizontal(|ui| {
                let ok = ui.button(i.tr("OK")).clicked();
                let apply = ui.button(i.tr("Apply")).clicked();
                if ui.button(i.tr("Cancel")).clicked() {
                    close = true;
                }
                if ok || apply {
                    match save_and_activate(state, &d) {
                        Ok(()) => close |= ok,
                        Err(e) => d.message = Some(e),
                    }
                }
            });
        });
    if open && !close {
        state.filter_dialog = Some(d);
    }
}

fn save_and_activate(state: &mut AppState, d: &FilterDialog) -> Result<(), String> {
    let shipped = state
        .filter_choice(d.target)
        .schemes
        .get(&d.scheme)
        .is_none_or(|s| s.origin.read_only());
    if shipped {
        return Err("Shipped filters cannot be changed: enter a name and click New.".into());
    }
    state.save_filter(d.target, &d.scheme, &d.filter)?;
    if !d.activate {
        return Ok(());
    }
    state.activate_filter(d.target, Some(&d.scheme))
}

fn scheme_command(state: &mut AppState, i: &I18n, d: &mut FilterDialog, cmd: Option<SchemeCmd>) {
    let Some(cmd) = cmd else { return };
    // Filters are user-specific unless saved with the project (UI-023): new ones go to the
    // project when it can be changed, and only one project is open. Project filters belong
    // to the user: they span projects.
    let origin = if state.can_edit()
        && !matches!(
            d.target,
            FilterTarget::Projects | FilterTarget::Symbols | FilterTarget::Parts
        )
        && state.others.is_empty()
    {
        SchemeOrigin::Project
    } else {
        SchemeOrigin::User
    };
    let target = d.target;
    let result = if cmd == SchemeCmd::Save {
        // Saving also refreshes the filter in use.
        state.save_filter(target, &d.scheme.clone(), &d.filter.clone())
    } else {
        let deleting = (cmd == SchemeCmd::Delete).then(|| d.scheme.clone());
        let current = d.filter.to_values();
        let config_root = state.config.root.clone();
        run_scheme_cmd(
            cmd,
            SchemeTarget {
                set: &mut state.filter_choice_mut(target).schemes,
                selected: &d.scheme,
                origin,
                config_root: &config_root,
            },
            &mut d.name,
            || current,
            i,
        )
        .and_then(|out| {
            let choice = state.filter_choice_mut(target);
            if let Some(gone) = &deleting
                && choice.active.as_ref().is_some_and(|(n, _)| n == gone)
            {
                choice.active = None;
            }
            if let Some(n) = out.selected {
                d.filter = choice
                    .schemes
                    .get(&n)
                    .ok_or_else(|| format!("no filter named {n}"))
                    .and_then(|s| Filter::from_values(&s.values))?;
                d.scheme = n;
            }
            if let Some(m) = out.status {
                state.status = m;
            }
            if out.changed {
                let set = state.filter_choice(target).schemes.clone();
                state.save_scheme_set(&set)?;
            }
            Ok(())
        })
    };
    if let Err(e) = result {
        d.message = Some(e);
    }
}

/// The rows of a filter being edited: criteria picked from the target's properties.
pub fn rows_table(state: &AppState, ui: &mut egui::Ui, i: &I18n, d: &mut FilterDialog) {
    let criteria = &state.filter_criteria(d.target);
    let mut remove = None;
    egui::ScrollArea::vertical()
        .max_height(320.0)
        .show(ui, |ui| {
            egui::Grid::new("filter_rows").striped(true).show(ui, |ui| {
                let mut headers = Vec::new();
                for t in [
                    "Active",
                    "Negated",
                    "Criterion",
                    "Operator",
                    "Value",
                    "Language",
                    "Quick input",
                    "Combine",
                ] {
                    headers.push(ui.strong(i.tr(t)).id);
                }
                ui.end_row();
                for (n, row) in d.filter.rows.iter_mut().enumerate() {
                    match row {
                        Row::Or | Row::Bracket => {
                            ui.label("");
                            ui.label("");
                            ui.strong(if *row == Row::Or { "OR" } else { "( ... )" });
                            for _ in 0..5 {
                                ui.label("");
                            }
                        }
                        Row::Criterion(c) => {
                            ui.checkbox(&mut c.active, "").labelled_by(headers[0]);
                            ui.checkbox(&mut c.negated, "").labelled_by(headers[1]);
                            egui::ComboBox::from_id_salt(("criterion", n))
                                .selected_text(choice_label(i, criteria, &c.key))
                                .height(360.0)
                                // The find field takes clicks: choosing closes it.
                                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                                .show_ui(ui, |ui| {
                                    criteria_tree(ui, i, criteria, &mut d.find, &mut c.key);
                                })
                                .response
                                .labelled_by(headers[2]);
                            egui::ComboBox::from_id_salt(("operator", n))
                                .selected_text(c.op.symbol())
                                .width(48.0)
                                .show_ui(ui, |ui| {
                                    for op in Operator::ALL {
                                        ui.selectable_value(&mut c.op, op, op.symbol());
                                    }
                                })
                                .response
                                .labelled_by(headers[3]);
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut c.value).desired_width(100.0),
                                )
                                .labelled_by(headers[4]);
                                // Value picker: values that exist in the project (UI-024).
                                let values = state.filter_values(d.target, &c.key);
                                egui::ComboBox::from_id_salt(("values", n))
                                    .selected_text("")
                                    .width(18.0)
                                    .show_ui(ui, |ui| {
                                        for v in values {
                                            if ui.selectable_label(c.value == v, &v).clicked() {
                                                c.value = v;
                                            }
                                        }
                                    })
                                    .response
                                    .labelled_by(headers[4])
                                    .on_hover_text(i.tr("Values in the project"));
                            });
                            let mut lang = c.lang.clone().unwrap_or_default();
                            ui.add(
                                egui::TextEdit::singleline(&mut lang)
                                    .desired_width(40.0)
                                    .hint_text("*"),
                            )
                            .labelled_by(headers[5])
                            .on_hover_text(i.tr("Empty: all languages"));
                            c.lang = (!lang.trim().is_empty()).then(|| lang.trim().to_string());
                            ui.checkbox(&mut c.quick_input, "").labelled_by(headers[6]);
                            ui.add(egui::TextEdit::singleline(&mut c.combine).desired_width(40.0))
                                .labelled_by(headers[7]);
                        }
                    }
                    if crate::icons::icon_button(ui, crate::icons::ui::REMOVE, i.tr("Remove row"))
                        .clicked()
                    {
                        remove = Some(n);
                    }
                    ui.end_row();
                }
            });
        });
    if let Some(n) = remove {
        d.filter.rows.remove(n);
    }
}

/// How a criterion shows: its label, under its group's name when it has one.
pub(crate) fn choice_label(i: &I18n, criteria: &[Choice], key: &str) -> String {
    match criteria.iter().find(|c| c.key == key) {
        None => key.to_string(),
        Some(c) if c.group.is_empty() => i.tr(&c.label).to_string(),
        Some(c) => format!("{} / {}", i.tr(c.group), i.tr(&c.label)),
    }
}

/// The criteria tree (UI-024): a find field, the own properties, then a node per group;
/// choosing one sets `key` and closes the drop-down.
pub(crate) fn criteria_tree(
    ui: &mut egui::Ui,
    i: &I18n,
    criteria: &[Choice],
    find: &mut String,
    key: &mut String,
) {
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Find"));
        ui.add(egui::TextEdit::singleline(find).desired_width(160.0))
            .labelled_by(l.id);
    });
    let needle = find.trim().to_lowercase();
    let shown = |c: &&Choice| needle.is_empty() || i.tr(&c.label).to_lowercase().contains(&needle);
    let mut groups: Vec<&'static str> = Vec::new();
    for c in criteria {
        if !groups.contains(&c.group) {
            groups.push(c.group);
        }
    }
    for g in groups {
        let mut entries = criteria
            .iter()
            .filter(|c| c.group == g)
            .filter(shown)
            .peekable();
        if entries.peek().is_none() {
            continue;
        }
        let list = |ui: &mut egui::Ui| {
            for c in entries {
                if ui
                    .selectable_value(key, c.key.clone(), i.tr(&c.label))
                    .clicked()
                {
                    // The drop-down, not the group's collapsing header around it.
                    ui.close_kind(egui::UiKind::Menu);
                }
            }
        };
        if g.is_empty() {
            list(ui);
        } else {
            egui::CollapsingHeader::new(i.tr(g))
                .default_open(true)
                .show(ui, list);
        }
    }
}

/// The identifier picker (PDAT-013): the block's identifiers with their descriptions,
/// filtered by the identifier filter. Choosing one hands it to the dialog that asked.
pub fn picker(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut p) = state.identifier_picker.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let mut done = false;
    egui::Window::new(format!(
        "{}: {}",
        i.tr("Select identifier"),
        i.tr(p.block.label())
    ))
    .id(egui::Id::unique("identifier_picker"))
    .open(&mut open)
    .default_width(420.0)
    .show(ctx, |ui| {
        let out = selector(ui, &i, "identifiers", &mut state.identifier_filter);
        apply_selector(state, FilterTarget::Identifiers, out);
        ui.separator();
        // PDAT-013: the object identifier names an identifier of another block, listed by
        // choosing the block first.
        if p.source.is_some() {
            ui.horizontal_wrapped(|ui| {
                for b in OBJECT_SOURCES {
                    let on = p.source == Some(b);
                    if ui.selectable_label(on, i.tr(b.label())).clicked() && !on {
                        p.source = Some(b);
                        p.selected = None;
                    }
                }
            });
            ui.separator();
        }
        ui.horizontal(|ui| {
            ui.selectable_value(&mut p.tree, true, i.tr("Tree"));
            ui.selectable_value(&mut p.tree, false, i.tr("List"));
        });
        let listed = p.listed();
        let fmt = state.display_format();
        let rows: Vec<(String, String)> = state
            .session()
            .map(|s| {
                identifier_db::identifiers(&s.doc, listed)
                    .into_iter()
                    .filter(|id| state.identifier_filter.passes(id.0, &fmt))
                    .map(|id| {
                        let desc =
                            id.0.get(identifier_db::DESCRIPTION_KEY)
                                .map(|v| v.display(&fmt))
                                .unwrap_or_default();
                        (id.identifier().to_string(), desc)
                    })
                    .collect()
            })
            .unwrap_or_default();
        let separator = state.page_structure.syntax.separator(listed).to_string();
        egui::ScrollArea::vertical()
            .max_height(300.0)
            .show(ui, |ui| {
                if p.tree {
                    let values: Vec<String> = rows.iter().map(|(v, _)| v.clone()).collect();
                    for r in identifier_tree(&values, &separator, &p.collapsed) {
                        ui.horizontal(|ui| {
                            ui.add_space(r.depth as f32 * ui.spacing().indent);
                            if r.has_children {
                                let open = !p.collapsed.contains(&r.value);
                                let size = egui::Vec2::splat(ui.spacing().icon_width);
                                let (_, icon) = ui.allocate_exact_size(size, egui::Sense::click());
                                egui::collapsing_header::paint_default_icon(
                                    ui,
                                    if open { 1.0 } else { 0.0 },
                                    &icon,
                                );
                                if icon.clicked() && !p.collapsed.remove(&r.value) {
                                    p.collapsed.insert(r.value.clone());
                                }
                            } else {
                                ui.add_space(ui.spacing().icon_width);
                            }
                            let desc = rows
                                .iter()
                                .find(|(v, _)| *v == r.value)
                                .map(|(_, d)| d.as_str())
                                .unwrap_or("");
                            let text = if desc.is_empty() {
                                r.label.clone()
                            } else {
                                format!("{}  {desc}", r.label)
                            };
                            let resp =
                                ui.selectable_label(p.selected.as_deref() == Some(&r.value), text);
                            if resp.clicked() {
                                p.selected = Some(r.value.clone());
                            }
                            if resp.double_clicked() {
                                p.selected = Some(r.value.clone());
                                done = true;
                            }
                        });
                    }
                    if rows.is_empty() {
                        ui.weak(i.tr("No identifiers match."));
                    }
                    return;
                }
                egui::Grid::new("identifier_picker")
                    .striped(true)
                    .show(ui, |ui| {
                        ui.strong(i.tr("Designation"));
                        ui.strong(i.tr("Structure description"));
                        ui.end_row();
                        for (value, desc) in &rows {
                            let r =
                                ui.selectable_label(p.selected.as_deref() == Some(value), value);
                            if r.clicked() {
                                p.selected = Some(value.clone());
                            }
                            if r.double_clicked() {
                                p.selected = Some(value.clone());
                                done = true;
                            }
                            ui.label(desc);
                            ui.end_row();
                        }
                        if rows.is_empty() {
                            ui.weak(i.tr("No identifiers match."));
                            ui.end_row();
                        }
                    });
            });
        // No Enter/Escape shortcuts: the picker sits on top of another dialog that has them.
        ui.separator();
        ui.horizontal(|ui| {
            if ui
                .add_enabled(p.selected.is_some(), egui::Button::new(i.tr("Select")))
                .clicked()
            {
                done = true;
            }
            if ui.button(i.tr("Cancel")).clicked() {
                p.selected = None;
                done = true;
            }
        });
    });
    if done {
        if let Some(v) = p.selected.take() {
            // The object identifier carries the sign of the block it names (ADR-0026).
            let v = match p.source {
                Some(b) => format!("{}{v}", state.page_structure.syntax.sign(b)),
                None => v,
            };
            state.picked_identifier = Some((p.block, v));
        }
    } else if open {
        state.identifier_picker = Some(p);
    }
}

#[cfg(test)]
mod nav_filter_tests {
    use super::*;

    #[test]
    fn identifiers_nest_by_their_separator() {
        // PDAT-013: the picker's tree view; a collapsed node hides what is below it.
        let values: Vec<String> = ["A1", "A1.B1", "A1.B1.C1", "A1.B2", "A2", "X.Y"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let rows = identifier_tree(&values, ".", &Default::default());
        let shown: Vec<(usize, &str, bool)> = rows
            .iter()
            .map(|r| (r.depth, r.label.as_str(), r.has_children))
            .collect();
        assert_eq!(
            shown,
            [
                (0, "A1", true),
                (1, "B1", true),
                (2, "C1", false),
                (1, "B2", false),
                (0, "A2", false),
                (0, "X.Y", false)
            ]
        );
        let closed = std::collections::HashSet::from(["A1".to_string()]);
        let rows = identifier_tree(&values, ".", &closed);
        let values: Vec<&str> = rows.iter().map(|r| r.value.as_str()).collect();
        assert_eq!(values, ["A1", "A2", "X.Y"]);
    }
    use crate::actions::tests::test_state;
    use seized_core::value::Value;

    fn connection(designation: &str) -> Object {
        let mut o = Object::new(seized_core::connection::CLASS);
        o.props
            .insert_raw("connection_designation", 0, Value::Text(designation.into()));
        o
    }

    #[test]
    fn interruption_points_filter_by_their_check_messages() {
        // NEWS-011 AC: filtered by "check run messages available", only faulty points
        // remain.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let mut points = Vec::new();
        for _ in 0..2 {
            let mut o = Object::new(seized_core::interruption::CLASS);
            o.parent = Some(page);
            points.push(o.clone());
        }
        let mut message = Object::new(seized_core::check::MESSAGE_CLASS);
        message.props.insert_raw(
            seized_core::check::OBJECT_KEY,
            0,
            Value::Text(points[0].id.to_string()),
        );
        message
            .props
            .insert_raw(seized_core::check::NUMBER_KEY, 0, Value::Int(1001));
        let mut changes: Vec<seized_core::command::Change> = points
            .iter()
            .cloned()
            .map(seized_core::command::Change::Insert)
            .collect();
        changes.push(seized_core::command::Change::Insert(message));
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit_system("points", changes)
            .unwrap();
        let list = NavList::Interruptions;
        let mut f = Filter::default();
        f.rows.push(Row::Criterion(Criterion::new(
            seized_core::check::MESSAGES_AVAILABLE_KEY,
            Operator::Equal,
            "Yes",
        )));
        s.nav_filters
            .get_mut(&list)
            .unwrap()
            .schemes
            .create("Faulty", "", SchemeOrigin::Project, f.to_values())
            .unwrap();
        s.activate_filter(FilterTarget::Nav(list), Some("Faulty"))
            .unwrap();
        let doc = s.session().unwrap().doc.clone();
        let passing: Vec<bool> = points
            .iter()
            .map(|p| s.nav_passes(list, doc.get(p.id).unwrap()))
            .collect();
        assert_eq!(passing, [true, false]);
        assert!(
            seized_core::props::PropertyRegistry::shared()
                .get(
                    seized_core::interruption::CLASS,
                    seized_core::check::MESSAGE_TEXT_KEY
                )
                .is_some(),
            "message text is a criterion too"
        );
    }

    #[test]
    fn a_navigator_filter_tests_its_objects_and_stays_with_the_project() {
        // CON-039, TRM-028, CAB-029: each project-data navigator has filters of its own,
        // saved with the project like the device navigator's.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let list = NavList::Connections;
        let mut f = Filter::default();
        f.rows.push(Row::Criterion(Criterion::new(
            "connection_designation",
            Operator::Equal,
            "W1*",
        )));
        s.nav_filters
            .get_mut(&list)
            .unwrap()
            .schemes
            .create("W1", "", SchemeOrigin::Project, f.to_values())
            .unwrap();
        s.save_filter(FilterTarget::Nav(list), "W1", &f).unwrap();
        s.activate_filter(FilterTarget::Nav(list), Some("W1"))
            .unwrap();
        assert!(s.nav_filtered(list));
        assert!(s.nav_passes(list, &connection("W12")));
        assert!(!s.nav_passes(list, &connection("W2")));
        // Another navigator is not filtered by it.
        assert!(!s.nav_filtered(NavList::Cables));
        assert!(s.nav_passes(NavList::Cables, &connection("W2")));

        let path = s.project.as_ref().unwrap().path.clone();
        s.close_project();
        s.open_project(&path, seized_store::project_file::OpenMode::Default)
            .unwrap();
        assert!(s.nav_filters[&list].schemes.get("W1").is_some());
        assert!(s.nav_filters[&NavList::Plugs].schemes.get("W1").is_none());
    }

    #[test]
    fn navigators_list_their_own_objects() {
        let c = connection("W1");
        assert!(NavList::Connections.lists(&c));
        assert!(!NavList::Strips.lists(&c));
        assert_eq!(
            NavList::ALL
                .iter()
                .map(|n| n.group())
                .collect::<BTreeSet<_>>()
                .len(),
            NavList::ALL.len()
        );
    }
}
