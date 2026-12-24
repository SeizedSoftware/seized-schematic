//! Page navigator: tree and list views, multi-selection, context menu (T1.17;
//! spec PAGE-001, PAGE-007, PAGE-008, PAGE-025, PRJ-035, UI-018, UI-020, UI-027, UI-037).

use std::collections::{BTreeMap, HashSet};
use std::rc::Rc;

use eframe::egui::{self, RichText};
use indexmap::IndexSet;
use seized_core::PageType;
use seized_core::action::ActionContext;
use seized_core::filter::Filter;
use seized_core::identifier::Block;
use seized_core::object::{Document, ObjectId};
use seized_core::page::{NaturalKey, PageIndex, PageRef, PageStructure};
use seized_core::value::{DisplayFormat, Lang};
use seized_store::project_file::project_name;

use crate::state::AppState;

/// Key of the list view's table memory (UI-031), followed by the column scheme's name.
const LIST_TABLE: &str = "page_navigator_list";
/// Scheme group of the list view's columns (UI-034).
const COLUMN_GROUP: &str = "columns.pages";
/// Value of a column scheme: the column keys, one per line.
const COLUMNS_KEY: &str = "columns";
/// Column of the full page name: not a property, and always shown (PAGE-008: at least the
/// tree information).
pub const FULL_NAME: &str = "full_name";

/// The shipped column scheme: full name, description, page type.
pub fn default_column_schemes() -> seized_core::scheme::SchemeSet {
    seized_core::scheme::SchemeSet::new(
        COLUMN_GROUP,
        columns_value(&[
            FULL_NAME.to_string(),
            "page_description".to_string(),
            "page_type".to_string(),
        ]),
    )
}

/// Scheme values for `columns`.
pub fn columns_value(columns: &[String]) -> BTreeMap<String, seized_core::value::Value> {
    BTreeMap::from([(
        COLUMNS_KEY.to_string(),
        seized_core::value::Value::Text(columns.join("\n")),
    )])
}

/// The columns a scheme's values name, the full name first if the scheme left it out.
fn columns_of(values: &BTreeMap<String, seized_core::value::Value>) -> Vec<String> {
    let mut out: Vec<String> = values
        .get(COLUMNS_KEY)
        .and_then(seized_core::value::Value::as_text)
        .unwrap_or("")
        .lines()
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .map(String::from)
        .collect();
    if !out.iter().any(|k| k == FULL_NAME) {
        out.insert(0, FULL_NAME.to_string());
    }
    out
}

impl AppState {
    /// The page list's column scheme (an unknown name falls back to Default).
    pub fn column_scheme(&self) -> String {
        let name = self.settings.text("user.navigator.columns");
        if self.list_columns.get(&name).is_some() {
            name
        } else {
            seized_core::scheme::DEFAULT_SCHEME.to_string()
        }
    }

    /// The page list's columns (property keys, and [`FULL_NAME`]).
    pub fn page_list_columns(&self) -> Vec<String> {
        self.list_columns
            .get(&self.column_scheme())
            .map(|s| columns_of(&s.values))
            .unwrap_or_else(|| vec![FULL_NAME.to_string()])
    }

    /// Table memory key of the page list: widths and order are kept per column scheme
    /// (UI-034: reselecting a scheme restores its widths).
    pub fn page_list_table(&self) -> String {
        format!("{LIST_TABLE}.{}", self.column_scheme())
    }

    /// Column titles: the property names (translated), or "Full name".
    fn column_title(&self, key: &str) -> String {
        if key == PROJECT_COLUMN {
            return self.i18n.tr("Project").to_string();
        }
        if key == FULL_NAME {
            return self.i18n.tr("Full name").to_string();
        }
        let name = self
            .session()
            .and_then(|s| s.registry.get(seized_core::props::class::PAGE, key))
            .map(|d| d.name.clone())
            .unwrap_or_else(|| key.to_string());
        self.i18n.tr(&name).to_string()
    }
}

#[derive(Debug, Clone, Default)]
pub struct NavUi {
    /// Tree or list, the list's preselection (PAGE-008) and its sorting by header
    /// double-clicks, `None` being page order (UI-031).
    pub mode: crate::nav_commands::ListMode,
    /// Tree groups that are collapsed, by group path (all groups start expanded).
    pub collapsed: HashSet<String>,
    /// Anchor for Shift-range selection.
    pub anchor: Option<ObjectId>,
    /// Show the page type as the first tree level (PAGE-007).
    pub type_level: bool,
    /// Page being renamed in place, with the edited name (PAGE-022).
    pub renaming: Option<(ObjectId, String)>,
    /// List cell being edited in place (PAGE-008): page, property, text.
    pub cell_edit: Option<(ObjectId, String, String)>,
    /// F2 in the list view: edit the cell under the table's cursor (UI-027).
    pub edit_request: bool,
    /// The structure node the tree's keyboard cursor is on (UI-027), by group path; on a page
    /// the cursor is the current page.
    pub cursor_group: Option<String>,
    /// The keyboard (or a command) moved the tree's cursor: scroll its row into view, its
    /// groups opened.
    pub reveal: bool,
    /// Rows of the current view; see [`NavCache`].
    cache: Option<Rc<NavCache>>,
}

impl NavUi {
    /// Forgets the cached rows (another project became current).
    pub fn reset_cache(&mut self) {
        self.cache = None;
        self.cell_edit = None;
        self.renaming = None;
    }
}

/// Tree ordering of page types when the type level is shown (PAGE-007).
fn type_rank(t: PageType) -> u8 {
    match t {
        // PAGE-007: the title page first, above the table of contents.
        PageType::TitlePage => 0,
        PageType::Report => 1,
        PageType::SchematicSingleLine => 2,
        PageType::SchematicMultiLine => 3,
        PageType::FluidSchematic => 4,
        // FLU-015: the fluid function overview beside the fluid power schematic.
        PageType::FluidFunctionOverview => 6,
        PageType::Overview => 5,
        PageType::PanelLayout => 7,
        PageType::Graphics => 8,
        PageType::External => 9,
        PageType::ProcessInstrumentation => 10,
        PageType::Topology => 11,
        PageType::PrePlanning => 12,
    }
}

/// One row of the navigator tree, in display (preorder) order.
#[derive(Debug)]
pub(crate) enum Entry {
    /// A structure level (or page type). `end` is the index just past its subtree, so a
    /// collapsed group skips its rows in one step.
    Group {
        depth: usize,
        label: String,
        path: String,
        end: usize,
        /// The structure values that lead to this group (empty for page-type groups): what
        /// pages dropped on it take (UI-022).
        assign: Vec<(Block, String)>,
    },
    Page {
        depth: usize,
        id: ObjectId,
    },
}

/// Builds the tree: (optional) page type, then each identifier block that is in use
/// (PAGE-007: unused blocks are hidden), then pages in page order. `pages` must be in page
/// order, which keeps every group's pages contiguous at each level.
pub(crate) fn build_tree(
    pages: &[PageRef<'_>],
    type_level: bool,
    detached: bool,
    st: &PageStructure,
) -> Vec<Entry> {
    /// A tree level: an identifier block, with its separator when its substructures are
    /// levels of their own (UI-037).
    #[derive(Clone, Copy)]
    struct Key<'s> {
        block: Block,
        sign: &'s str,
        sep: Option<&'s str>,
    }
    fn level(
        out: &mut Vec<Entry>,
        pages: &[PageRef<'_>],
        keys: &[Key<'_>],
        depth: usize,
        path: &str,
        assign: &[(Block, String)],
    ) {
        let Some((k, rest)) = keys.split_first() else {
            out.extend(pages.iter().map(|p| Entry::Page { depth, id: p.id() }));
            return;
        };
        if let Some(sep) = k.sep {
            segments(out, pages, *k, sep, rest, depth, path, assign, None);
            return;
        }
        let key = k.block.key();
        for run in pages.chunk_by(|a, b| a.0.text(key) == b.0.text(key)) {
            let v = run[0].0.text(key);
            let mut here = assign.to_vec();
            here.push((k.block, v.to_string()));
            if v.is_empty() {
                // Pages without this block sit directly at this level.
                level(out, run, rest, depth, path, &here);
                continue;
            }
            group(
                out,
                depth,
                path,
                format!("{}{v}", k.sign),
                here,
                |out, path, assign| {
                    level(out, run, rest, depth + 1, path, assign);
                },
            );
        }
    }
    /// UI-037: the level of block `k` below `prefix` (none: the top), one node per next
    /// segment of the values; pages whose value is the prefix itself come first.
    #[allow(clippy::too_many_arguments)]
    fn segments(
        out: &mut Vec<Entry>,
        pages: &[PageRef<'_>],
        k: Key<'_>,
        sep: &str,
        rest: &[Key<'_>],
        depth: usize,
        path: &str,
        assign: &[(Block, String)],
        prefix: Option<&str>,
    ) {
        let key = k.block.key();
        let here = prefix.unwrap_or("");
        let (at, below): (Vec<PageRef<'_>>, Vec<PageRef<'_>>) =
            pages.iter().partition(|p| p.0.text(key) == here);
        if !at.is_empty() {
            let mut a = assign.to_vec();
            a.push((k.block, here.to_string()));
            level(out, &at, rest, depth, path, &a);
        }
        // The next segments in the order they first appear, each with its pages in order.
        let mut groups: Vec<(&str, Vec<PageRef<'_>>)> = Vec::new();
        for p in below {
            let v = p.0.text(key);
            let tail = prefix.map_or(v, |pf| &v[pf.len() + sep.len()..]);
            let seg = tail.split(sep).next().unwrap_or(tail);
            match groups.iter_mut().find(|(s, _)| *s == seg) {
                Some((_, ps)) => ps.push(p),
                None => groups.push((seg, vec![p])),
            }
        }
        for (seg, ps) in groups {
            let full = prefix.map_or_else(|| seg.to_string(), |pf| format!("{pf}{sep}{seg}"));
            let label = if prefix.is_none() {
                format!("{}{seg}", k.sign)
            } else {
                seg.to_string()
            };
            let mut a = assign.to_vec();
            a.push((k.block, full.clone()));
            group(out, depth, path, label, a, |out, path, _| {
                segments(out, &ps, k, sep, rest, depth + 1, path, assign, Some(&full));
            });
        }
    }
    /// A group node at `depth` with what `children` adds below it.
    fn group(
        out: &mut Vec<Entry>,
        depth: usize,
        path: &str,
        label: String,
        assign: Vec<(Block, String)>,
        children: impl FnOnce(&mut Vec<Entry>, &str, &[(Block, String)]),
    ) {
        let path = format!("{path}/{label}");
        let at = out.len();
        out.push(Entry::Group {
            depth,
            label,
            path: path.clone(),
            end: 0,
            assign: assign.clone(),
        });
        children(out, &path, &assign);
        let next = out.len();
        if let Entry::Group { end, .. } = &mut out[at] {
            *end = next;
        }
    }
    let used: Vec<Key<'_>> = st
        .identifying
        .iter()
        .filter(|b| pages.iter().any(|p| !p.0.text(b.key()).is_empty()))
        .map(|&b| Key {
            block: b,
            sign: st.syntax.sign(b),
            sep: Some(st.syntax.separator(b)).filter(|s| detached && !s.is_empty()),
        })
        .collect();
    let mut out = Vec::new();
    if type_level {
        let mut by_type: BTreeMap<(u8, &str), Vec<PageRef<'_>>> = BTreeMap::new();
        for p in pages {
            let t = p.page_type();
            by_type
                .entry((type_rank(t), t.label()))
                .or_default()
                .push(*p);
        }
        for ((_, label), ps) in by_type {
            group(
                &mut out,
                0,
                "",
                label.to_string(),
                Vec::new(),
                |out, path, assign| {
                    level(out, &ps, &used, 1, path, assign);
                },
            );
        }
    } else {
        level(&mut out, pages, &used, 0, "", &[]);
    }
    out
}

/// Indices of the tree entries that are visible with the given groups collapsed.
fn visible_rows(tree: &[Entry], collapsed: &HashSet<String>) -> Vec<usize> {
    let mut rows = Vec::new();
    let mut i = 0;
    while i < tree.len() {
        rows.push(i);
        i = match &tree[i] {
            Entry::Group { path, end, .. } if collapsed.contains(path) => *end,
            _ => i + 1,
        };
    }
    rows
}

/// Where the tree's keyboard cursor is (UI-027).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Cursor {
    Group(String),
    Page(ObjectId),
}

/// The tree row of `cursor`, when visible.
fn cursor_row(tree: &[Entry], visible: &[usize], cursor: &Cursor) -> Option<usize> {
    visible.iter().position(|ix| match (&tree[*ix], cursor) {
        (Entry::Group { path, .. }, Cursor::Group(c)) => path == c,
        (Entry::Page { id, .. }, Cursor::Page(c)) => id == c,
        _ => false,
    })
}

fn cursor_of(e: &Entry) -> Cursor {
    match e {
        Entry::Group { path, .. } => Cursor::Group(path.clone()),
        Entry::Page { id, .. } => Cursor::Page(*id),
    }
}

/// Opens the collapsed groups `cursor` lies in, so its row shows (Select in tree).
fn open_to(tree: &[Entry], collapsed: &mut HashSet<String>, cursor: &Cursor) {
    let Some(at) = tree.iter().position(|e| cursor_of(e) == *cursor) else {
        return;
    };
    for e in &tree[..at] {
        if let Entry::Group { path, end, .. } = e
            && at < *end
        {
            collapsed.remove(path);
        }
    }
}

/// Moves the tree's keyboard cursor by `key` (UI-027): Up and Down to the visible row above
/// or below; Right opens a closed node, else goes to its first child; Left closes an open
/// node, else goes to the node above it. Without a cursor, any arrow goes to the first row.
pub(crate) fn tree_key(
    tree: &[Entry],
    collapsed: &mut HashSet<String>,
    cursor: Option<&Cursor>,
    key: egui::Key,
) -> Option<Cursor> {
    use egui::Key;
    let visible = visible_rows(tree, collapsed);
    let Some(at) = cursor.and_then(|c| cursor_row(tree, &visible, c)) else {
        return visible.first().map(|ix| cursor_of(&tree[*ix]));
    };
    let ix = visible[at];
    let depth = |e: &Entry| match e {
        Entry::Group { depth, .. } | Entry::Page { depth, .. } => *depth,
    };
    let next = match (key, &tree[ix]) {
        (Key::ArrowUp, _) => visible[at.saturating_sub(1)],
        (Key::ArrowDown, _) => visible[(at + 1).min(visible.len() - 1)],
        (Key::ArrowRight, Entry::Group { path, end, .. }) => {
            if collapsed.remove(path) {
                ix
            } else if ix + 1 < *end {
                ix + 1
            } else {
                ix
            }
        }
        (Key::ArrowLeft, Entry::Group { path, .. }) if !collapsed.contains(path) => {
            collapsed.insert(path.clone());
            ix
        }
        (Key::ArrowLeft, e) => {
            let d = depth(e);
            visible[..at]
                .iter()
                .rev()
                .copied()
                .find(|i| matches!(tree[*i], Entry::Group { .. }) && depth(&tree[*i]) < d)
                .unwrap_or(ix)
        }
        _ => ix,
    };
    Some(cursor_of(&tree[next]))
}

/// The tree's keys (UI-027): the arrows move the cursor, selecting the page or the node's
/// pages; Enter opens the page under it.
fn tree_keys(state: &mut AppState, ui: &egui::Ui, cache: &NavCache) {
    use egui::Key;
    if state.canvas.has_keys
        || state.list_has_keys
        || state.nav.renaming.is_some()
        || ui.ctx().memory(|m| m.focused().is_some())
    {
        return;
    }
    let cursor = match &state.nav.cursor_group {
        Some(g) => Some(Cursor::Group(g.clone())),
        None => state.selected_page.map(Cursor::Page),
    };
    if let Some(Cursor::Page(id)) = cursor
        && ui.input(|inp| inp.key_pressed(Key::Enter))
    {
        state.open_page(id);
        return;
    }
    let Some(key) = [
        Key::ArrowUp,
        Key::ArrowDown,
        Key::ArrowLeft,
        Key::ArrowRight,
    ]
    .into_iter()
    .find(|k| ui.input(|inp| inp.key_pressed(*k))) else {
        return;
    };
    let next = tree_key(&cache.tree, &mut state.nav.collapsed, cursor.as_ref(), key);
    match next {
        Some(Cursor::Page(id)) => {
            state.nav.cursor_group = None;
            click_page(state, id, &cache.order, egui::Modifiers::NONE);
        }
        Some(Cursor::Group(path)) => {
            if let Some(ix) = cache
                .tree
                .iter()
                .position(|e| matches!(e, Entry::Group { path: p, .. } if *p == path))
                && let Entry::Group { end, .. } = &cache.tree[ix]
            {
                let pages = pages_under(&cache.tree, ix, *end);
                select_pages(state, &pages);
            }
            state.nav.cursor_group = Some(path);
        }
        None => {}
    }
    state.nav.reveal = true;
}

/// What the cached rows depend on besides the document.
#[derive(Debug, Clone, PartialEq)]
struct CacheKey {
    revision: u64,
    /// The index is rebuilt when the page structure changes, with the same revision.
    structure: PageStructure,
    mode: crate::nav_commands::ListMode,
    type_level: bool,
    /// Substructures as levels of their own (UI-037).
    detached: bool,
    /// List view columns; the sort's column index refers to them.
    columns: Vec<String>,
    lang: Lang,
    source: Lang,
    /// The page filter in use (PAGE-010).
    filter: Option<Filter>,
    /// The other open projects the list view shows too, with their revisions (PAGE-008).
    others: Vec<(std::path::PathBuf, u64)>,
}

/// The list view's column naming each page's project when several are open (PAGE-008):
/// not a property, so never stored in a column scheme.
pub const PROJECT_COLUMN: &str = "\u{0}project";

/// The rows of the current view, built once per document revision and view settings: a frame
/// then costs only the rows in view, not one row per page (PAGE-001: 20,000 pages). Row text
/// is formatted when a row is drawn, so rebuilding after an edit does not format every page.
#[derive(Debug)]
struct NavCache {
    key: CacheKey,
    /// Tree view rows (empty in the list view).
    tree: Vec<Entry>,
    /// Page ids in display order: the tree's pages, or the list view's rows. Used for
    /// Shift-range selection and select all.
    order: Vec<ObjectId>,
}

impl NavCache {
    fn build(
        key: CacheKey,
        doc: &Document,
        index: &PageIndex,
        others: &[(&Document, &PageStructure)],
        fmt: &DisplayFormat,
    ) -> Self {
        // ADR-0089: pages of switched-off project options are not listed.
        let hidden = seized_core::options::Hidden::of(doc);
        let pages: Vec<PageRef<'_>> = index
            .order()
            .iter()
            .filter_map(|id| doc.get(*id))
            .filter(|o| !hidden.hides(doc, o))
            .filter(|o| key.filter.as_ref().is_none_or(|f| f.matches(o, fmt)))
            .map(PageRef)
            .collect();
        let mut tree = Vec::new();
        let order = match key.mode.list {
            false => {
                tree = build_tree(&pages, key.type_level, key.detached, index.structure());
                tree.iter()
                    .filter_map(|e| match e {
                        Entry::Page { id, .. } => Some(*id),
                        Entry::Group { .. } => None,
                    })
                    .collect()
            }
            true => {
                let mut pages = pages;
                // PAGE-008: the other open projects' pages after the current one's.
                for (d, st) in others {
                    let hidden = seized_core::options::Hidden::of(d);
                    pages.extend(
                        seized_core::page::pages(d, st)
                            .into_iter()
                            .filter(|p| !hidden.hides(d, p.0))
                            .filter(|p| key.filter.as_ref().is_none_or(|f| f.matches(p.0, fmt))),
                    );
                }
                // The full name sorts in page order and the page type in tree order; any
                // other column by its text, naturally. Sorts are stable.
                // PAGE-008: List with preselection.
                pages.retain(|p| key.mode.shows(p.id()));
                match key
                    .mode
                    .sort
                    .and_then(|(c, _)| key.columns.get(c))
                    .map(String::as_str)
                {
                    None | Some(FULL_NAME) => {}
                    Some("page_type") => pages.sort_by_key(|p| type_rank(p.page_type())),
                    Some(column) => {
                        let texts: Vec<String> =
                            pages.iter().map(|p| cell_text(p, column, fmt)).collect();
                        let keys: Vec<NaturalKey<'_>> =
                            texts.iter().map(|t| NaturalKey::new(t)).collect();
                        let mut idx: Vec<usize> = (0..pages.len()).collect();
                        idx.sort_by(|&a, &b| keys[a].cmp(&keys[b]));
                        pages = idx.into_iter().map(|k| pages[k]).collect();
                    }
                }
                if matches!(key.mode.sort, Some((_, true))) {
                    pages.reverse();
                }
                pages.iter().map(PageRef::id).collect()
            }
        };
        Self { key, tree, order }
    }
}

/// The rows of the current view, rebuilt only when the document or the view settings changed.
fn rows(state: &mut AppState) -> Option<Rc<NavCache>> {
    let index = state.page_index()?;
    let list = state.nav.mode.list;
    let mut columns = state.page_list_columns();
    let others: Vec<(std::path::PathBuf, u64)> = if list {
        state
            .others
            .iter()
            .map(|o| (o.project.path.clone(), o.project.session.doc.revision()))
            .collect()
    } else {
        Vec::new()
    };
    if !others.is_empty() {
        columns.insert(0, PROJECT_COLUMN.to_string());
    }
    let key = CacheKey {
        revision: index.revision(),
        structure: index.structure().clone(),
        mode: state.nav.mode.clone(),
        detached: state
            .settings
            .bool(seized_core::page::DETACHED_SUBSTRUCTURES_SETTING),
        type_level: state.nav.type_level,
        columns,
        lang: state.lang.clone(),
        source: state.source_lang(),
        filter: state.page_filter.filter().cloned(),
        others,
    };
    if let Some(c) = &state.nav.cache
        && c.key == key
    {
        return Some(c.clone());
    }
    let doc = &state.session()?.doc;
    let fmt = state.display_format();
    let others: Vec<(&Document, &PageStructure)> = if key.others.is_empty() {
        Vec::new()
    } else {
        state
            .others
            .iter()
            .map(|o| (&o.project.session.doc, &o.structure))
            .collect()
    };
    let cache = Rc::new(NavCache::build(key, doc, &index, &others, &fmt));
    state.nav.cache = Some(cache.clone());
    Some(cache)
}

/// The pages of the group at `ix` of `tree` (its subtree ends at `end`).
fn pages_under(tree: &[Entry], ix: usize, end: usize) -> Vec<ObjectId> {
    tree[ix + 1..end.min(tree.len())]
        .iter()
        .filter_map(|e| match e {
            Entry::Page { id, .. } => Some(*id),
            Entry::Group { .. } => None,
        })
        .collect()
}

/// Selects `pages`, the first current (RPT-005: a structure node selects the pages under
/// it, which checks and other page commands then cover).
pub(crate) fn select_pages(state: &mut AppState, pages: &[ObjectId]) {
    let Some(first) = pages.first() else {
        return;
    };
    state.selected_page = Some(*first);
    state.extra_selection = if pages.len() > 1 {
        pages.iter().copied().collect()
    } else {
        IndexSet::new()
    };
    state.other_selection.clear();
    state.device_nav.selected.clear();
}

/// Handles a click on a page row: plain, Ctrl (toggle) or Shift (range) selection.
fn click_page(state: &mut AppState, id: ObjectId, order: &[ObjectId], mods: egui::Modifiers) {
    let mut sel: IndexSet<ObjectId> = state.selection().into_iter().collect();
    let mut current = id;
    if mods.command {
        if !sel.shift_remove(&id) {
            sel.insert(id);
        } else if let Some(last) = sel.last() {
            // Ctrl-click deselected the page; the current page must stay selected.
            current = *last;
        }
        state.nav.anchor = Some(id);
    } else if mods.shift {
        let anchor = state.nav.anchor.or(state.selected_page).unwrap_or(id);
        let (a, b) = (
            order.iter().position(|x| *x == anchor).unwrap_or(0),
            order.iter().position(|x| *x == id).unwrap_or(0),
        );
        let (lo, hi) = (a.min(b), a.max(b));
        sel = order[lo..=hi].iter().copied().collect();
    } else {
        sel = IndexSet::from([id]);
        state.nav.anchor = Some(id);
        state.other_selection.clear();
    }
    state.selected_page = Some(current);
    state.extra_selection = if sel.len() > 1 { sel } else { IndexSet::new() };
    state.prop_ui.editing.end();
    // The preview follows the pages again, not the device navigator (UI-040).
    state.device_nav.selected.clear();
}

pub fn show(state: &mut AppState, ui: &mut egui::Ui) {
    // Working in the navigator gives it the keys: Ctrl+C and the like act on pages again.
    if ui.ui_contains_pointer() && ui.input(|i| i.pointer.any_pressed()) {
        state.canvas.has_keys = false;
    }
    let i = state.i18n.clone();
    let Some(p) = &state.project else {
        ui.heading(i.tr("Pages"));
        ui.weak(i.tr("No project open."));
        return;
    };
    let title = if p.is_read_only() {
        format!("{} {}", project_name(p), i.tr("(read-only)"))
    } else {
        project_name(p)
    };
    let title = state.section_title(title);
    // UI-046: an additional navigator shows the open projects of its group only.
    if let Some(g) = state.nav_group
        && state
            .settings
            .int(seized_core::project_groups::PROJECT_SETTING)
            != g
    {
        if state.others.iter().any(|o| o.group == g) {
            other_projects(state, ui);
        } else {
            ui.weak(i.tr("No open project belongs to this group."));
        }
        return;
    }
    let Some(cache) = rows(state) else { return };
    let expand_all = |state: &mut AppState| state.nav.collapsed.clear();
    let collapse_all = |state: &mut AppState| {
        state.nav.collapsed = cache
            .tree
            .iter()
            .filter_map(|e| match e {
                Entry::Group { path, .. } => Some(path.clone()),
                Entry::Page { .. } => None,
            })
            .collect();
    };
    // Page filter with quick input (PAGE-010).
    let out = crate::filter_ui::selector(ui, &i, "pages", &mut state.page_filter);
    crate::filter_ui::apply_selector(state, crate::filter_ui::FilterTarget::Pages, out);
    ui.horizontal(|ui| {
        state.nav.mode.bar(ui, &i);
        if !state.nav.mode.list {
            ui.separator();
            if ui
                .small_button("+")
                .on_hover_text(i.tr("Expand all (numeric keypad *)"))
                .clicked()
            {
                expand_all(state);
            }
            if ui
                .small_button("-")
                .on_hover_text(i.tr("Collapse all (numeric keypad /)"))
                .clicked()
            {
                collapse_all(state);
            }
            ui.checkbox(&mut state.nav.type_level, i.tr("Page types"));
        }
    });
    // UI-027: keypad * expands, keypad / collapses, Ctrl+Tab switches tree and list (when
    // no text field has focus). Into the list, the keyboard goes with it.
    if !ui.ctx().memory(|m| m.focused().is_some()) {
        if ui
            .ctx()
            .input_mut(|inp| inp.consume_key(egui::Modifiers::COMMAND, egui::Key::Tab))
        {
            state.nav.mode.list = !state.nav.mode.list;
            if state.nav.mode.list {
                let row = state
                    .selected_page
                    .and_then(|id| cache.order.iter().position(|x| *x == id))
                    .unwrap_or(0);
                crate::table::activate(ui.ctx(), &state.page_list_table(), row);
            }
        }
        let typed = |c: &str| {
            ui.input(|inp| {
                inp.events
                    .iter()
                    .any(|e| matches!(e, egui::Event::Text(t) if t == c))
            })
        };
        if typed("*") {
            expand_all(state);
        }
        if typed("/") {
            collapse_all(state);
        }
    }
    let project_label = ui.label(RichText::new(title).strong());
    // UI-046: the coloured edge of the project's group.
    if let Some(c) = state.project_color() {
        crate::project_groups_ui::paint_edge(ui, project_label.rect, c);
    }
    project_label.context_menu(|ui| {
        // PAGE-014: selecting the project deletes all pages (after confirmation).
        if ui
            .add_enabled(
                state.can_edit(),
                egui::Button::new(i.tr("Delete all pages…")),
            )
            .clicked()
        {
            let all: Vec<ObjectId> = state
                .page_index()
                .map(|idx| idx.order().to_vec())
                .unwrap_or_default();
            if !all.is_empty() {
                state.selected_page = all.first().copied();
                state.extra_selection = all.iter().copied().collect();
                state.confirm_delete_pages(all);
            }
            ui.close();
        }
    });
    if state
        .others
        .iter()
        .any(|o| state.nav_group.is_none_or(|g| o.group == g))
    {
        other_projects(state, ui);
    }
    ui.separator();
    // The view may have been switched above; draw what the cache was built for this frame
    // and pick up the new view next frame.
    if cache.key.mode.list {
        list(state, ui, &cache);
    } else {
        tree(state, ui, &cache);
    }
}

/// The other open projects (UI-019, PAGE-001): one collapsible level each with its pages in
/// tree order. A click on a page makes its project current and opens the page; Ctrl+click
/// adds it to the selection without switching (a selection spanning projects allows only
/// opening and printing).
fn other_projects(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    let mut switch: Option<(std::path::PathBuf, ObjectId)> = None;
    let mut toggle: Option<(std::path::PathBuf, ObjectId)> = None;
    let ctrl = ui.input(|inp| inp.modifiers.command);
    let groups = state.project_groups();
    let bg =
        seized_core::color::Background::from_key(&state.settings.text("user.graphics.background"));
    for o in state
        .others
        .iter()
        .filter(|o| state.nav_group.is_none_or(|g| o.group == g))
    {
        let p = &o.project;
        let mut name = project_name(p);
        if p.is_read_only() {
            name = format!("{name} {}", i.tr("(read-only)"));
        }
        let (_, header) = crate::widgets::collapsing(
            ui,
            ("other_project", &p.path),
            false,
            &name,
            // UI-020: the project level's icon.
            |ui| {
                crate::icons::badge(ui, crate::icons::ui::PROJECT, i.tr("Project"));
            },
            |ui| {
                let st = &o.structure;
                let pages = seized_core::page::pages(&p.session.doc, st);
                if pages.is_empty() {
                    ui.weak(i.tr("No pages yet."));
                }
                for e in build_tree(&pages, false, false, st) {
                    match e {
                        Entry::Group { depth, label, .. } => {
                            ui.horizontal(|ui| {
                                ui.add_space(depth as f32 * 12.0);
                                ui.weak(label);
                            });
                        }
                        Entry::Page { depth, id } => {
                            let Some(page) = p.session.doc.get(id).map(PageRef) else {
                                continue;
                            };
                            let key = (p.path.clone(), id);
                            let selected = state.other_selection.contains(&key);
                            crate::widgets::protected_row(ui, p.is_read_only(), |ui| {
                                ui.add_space(depth as f32 * 12.0);
                                let t = page.page_type();
                                crate::icons::badge(
                                    ui,
                                    crate::icons::ui::page_type(t),
                                    i.tr(t.label()),
                                );
                                if ui.selectable_label(selected, page.full_name(st)).clicked() {
                                    if ctrl {
                                        toggle = Some(key);
                                    } else {
                                        switch = Some(key);
                                    }
                                }
                            });
                        }
                    }
                }
            },
        );
        // UI-046: the coloured edge of the project's group.
        if let Some(c) = groups.color_of(o.group) {
            crate::project_groups_ui::paint_edge(ui, header, crate::color_ui::color32(c, bg));
        }
    }
    if let Some(key) = toggle {
        if let Some(at) = state.other_selection.iter().position(|k| *k == key) {
            state.other_selection.remove(at);
        } else {
            state.other_selection.push(key);
        }
    }
    if let Some((path, id)) = switch {
        match state.make_current(&path) {
            Ok(()) => {
                state.selected_page = Some(id);
                state.open_page(id);
            }
            Err(e) => state.report_error(e),
        }
    }
}

/// Per-frame facts every visible row needs, computed once per frame instead of per row.
struct RowCtx<'a> {
    order: &'a [ObjectId],
    open: HashSet<ObjectId>,
}

fn page_row(state: &mut AppState, ui: &mut egui::Ui, id: ObjectId, text: &str, cx: &RowCtx<'_>) {
    let i = state.i18n.clone();
    if let Some((rid, buf)) = state.nav.renaming.as_mut()
        && *rid == id
    {
        let resp = ui
            .horizontal(|ui| {
                let l = ui.label(i.tr("Rename page"));
                ui.add(egui::TextEdit::singleline(buf).desired_width(120.0))
                    .labelled_by(l.id)
            })
            .inner;
        resp.request_focus();
        if ui.input(|inp| inp.key_pressed(egui::Key::Escape)) {
            state.nav.renaming = None;
        } else if resp.lost_focus() || ui.input(|inp| inp.key_pressed(egui::Key::Enter)) {
            let name = buf.clone();
            state.nav.renaming = None;
            if let Err(e) = state.rename_page(id, &name) {
                state.status = e;
            }
        }
        return;
    }
    let rich = if cx.open.contains(&id) {
        RichText::new(text).strong()
    } else {
        RichText::new(text)
    };
    let resp = ui
        .selectable_label(state.is_selected(id), rich)
        .interact(egui::Sense::drag());
    // Dragging a selected page drags the selection, any other page itself (UI-022).
    if resp.drag_started() {
        let ids = if state.is_selected(id) {
            state.selection()
        } else {
            vec![id]
        };
        resp.dnd_set_drag_payload(DraggedPages(ids));
    }
    if resp.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    }
    // Dropped on a page: into that page's structure (worked out only while hovered).
    drop_segments(state, &resp, Some(id));
    if resp.dnd_hover_payload::<DraggedPages>().is_some()
        && let Some(p) = state.session().and_then(|s| s.doc.get(id)).map(PageRef)
    {
        let assign: Vec<(Block, String)> = state
            .page_structure
            .identifying
            .iter()
            .map(|b| (*b, p.0.text(b.key()).to_string()))
            .collect();
        let name = p.structure_prefix(&state.page_structure);
        drop_target(state, &resp, &assign, &name);
    }
    if resp.clicked() {
        let mods = ui.input(|inp| inp.modifiers);
        state.nav.cursor_group = None;
        click_page(state, id, cx.order, mods);
    }
    if resp.double_clicked() {
        state.open_page(id);
    }
    resp.context_menu(|ui| {
        if !state.is_selected(id) {
            click_page(state, id, cx.order, egui::Modifiers::NONE);
        }
        let n = state.selection_len();
        if ui.button(i.tr("Open")).clicked() {
            for p in state.selection() {
                state.open_page(p);
            }
            ui.close();
        }
        // UI-016: into the main working window, else a new undocked editor.
        if ui.button(i.tr("Open in new window")).clicked() {
            state.pending_action = Some(("page.open_in_window".into(), ActionContext::new()));
            ui.close();
        }
        if ui
            .add_enabled(state.can_edit(), egui::Button::new(i.tr("New page…")))
            .clicked()
        {
            state.pending_action = Some(("page.new".into(), ActionContext::new()));
            ui.close();
        }
        if ui
            .add_enabled(
                state.can_edit(),
                egui::Button::new(format!("{} ({n})", i.tr("Delete"))),
            )
            .clicked()
        {
            let ids = state.selection();
            state.confirm_delete_pages(ids);
            ui.close();
        }
        if ui
            .add_enabled(
                state.can_edit() && n == 1,
                egui::Button::new(i.tr("Rename")),
            )
            .clicked()
        {
            state.pending_action = Some(("page.rename".into(), ActionContext::new()));
            ui.close();
        }
        if ui
            .add_enabled(state.can_edit(), egui::Button::new(i.tr("Number…")))
            .clicked()
        {
            state.pending_action = Some(("page.number".into(), ActionContext::new()));
            ui.close();
        }
        if ui
            .add_enabled(state.can_edit(), egui::Button::new(i.tr("Properties…")))
            .clicked()
        {
            state.dialog = state.page_properties_dialog();
            ui.close();
        }
        // CAB-046: the connections of the selected pages.
        if ui
            .add_enabled(
                state.can_edit(),
                egui::Button::new(i.tr("Route (topology)")),
            )
            .clicked()
        {
            if let Err(e) = state.route_selection(&state.selection()) {
                state.status = e;
            }
            ui.close();
        }
        if ui.button(i.tr("Select all")).clicked() {
            state.extra_selection = cx.order.iter().copied().collect();
            ui.close();
        }
        crate::plugin_contributions::popup_menu(state, ui, &i);
        // PAGE-008: the shared commands; List with preselection restricts the list to the
        // tree's selection, Select in tree shows the list's page in the tree.
        let these = state.selection();
        if let Some(c) = crate::nav_commands::menu(
            ui,
            &i,
            &these,
            crate::nav_commands::Rows::Other,
            Some(&state.nav.mode),
        ) {
            let mut selected = Vec::new();
            match state.nav.mode.apply(&mut selected, c) {
                Some(other) => crate::nav_commands::run(state, other, None),
                None => {
                    state.nav.cursor_group = None;
                    select_pages(state, &selected);
                    state.nav.reveal = true;
                }
            }
        }
    });
}

/// Formats the text of a visible page row from the page and its description in the current
/// language. `None` if the page is gone (rows are rebuilt on the next document revision).
fn row_text(
    state: &AppState,
    id: ObjectId,
    format: impl FnOnce(&PageRef<'_>, &str) -> String,
) -> Option<String> {
    let p = PageRef(state.project_of(id)?.session.doc.get(id)?);
    Some(format(&p, p.description(&state.lang, &state.source_lang())))
}

/// The structure page `id`'s project names its pages by: the current project's, or another
/// open project's own (PAGE-008).
fn structure_of(state: &AppState, id: ObjectId) -> &PageStructure {
    state
        .others
        .iter()
        .find(|o| o.project.session.doc.get(id).is_some())
        .map_or(&state.page_structure, |o| &o.structure)
}

/// The other open project page `id` belongs to, when it is not the current one's.
fn other_project_of(state: &AppState, id: ObjectId) -> Option<std::path::PathBuf> {
    state
        .others
        .iter()
        .find(|o| o.project.session.doc.get(id).is_some())
        .map(|o| o.project.path.clone())
}

/// Height of one navigator row (all rows must share it for [`egui::ScrollArea::show_rows`]).
fn row_height(ui: &egui::Ui) -> f32 {
    ui.spacing().interact_size.y
}

fn tree(state: &mut AppState, ui: &mut egui::Ui, cache: &NavCache) {
    let i = state.i18n.clone();
    if cache.order.is_empty() {
        ui.weak(i.tr("No pages yet. Use Page > New page."));
        return;
    }
    tree_keys(state, ui, cache);
    let cursor = match &state.nav.cursor_group {
        Some(g) => Some(Cursor::Group(g.clone())),
        None => state.selected_page.map(Cursor::Page),
    };
    if state.nav.reveal
        && let Some(c) = &cursor
    {
        open_to(&cache.tree, &mut state.nav.collapsed, c);
    }
    let visible = visible_rows(&cache.tree, &state.nav.collapsed);
    let cx = RowCtx {
        order: &cache.order,
        open: state.open_pages().into_iter().collect(),
    };
    let indent = ui.spacing().indent;
    // UI-019: a write-protected project's rows on grey.
    let protected = state.project.as_ref().is_some_and(|p| p.is_read_only());
    let reveal = std::mem::take(&mut state.nav.reveal)
        .then(|| {
            cursor
                .as_ref()
                .and_then(|c| cursor_row(&cache.tree, &visible, c))
        })
        .flatten();
    let mut area = egui::ScrollArea::vertical()
        .id_salt("nav_tree")
        .auto_shrink([false, false]);
    let step = row_height(ui) + ui.spacing().item_spacing.y;
    if let Some(row) = reveal {
        // Only when the row is out of view, so moving within the view does not scroll.
        let id = ui.make_persistent_id("nav_tree");
        let shown = egui::scroll_area::State::load(ui.ctx(), id)
            .map(|st| (st.clamped_offset().y, ui.available_height()));
        let top = row as f32 * step;
        match shown {
            Some((y, h)) if top >= y && top + step <= y + h => {}
            Some((y, _)) if top < y => area = area.vertical_scroll_offset(top),
            Some((_, h)) => area = area.vertical_scroll_offset((top + step - h).max(0.0)),
            None => area = area.vertical_scroll_offset(top),
        }
    }
    area.show_rows(ui, row_height(ui), visible.len(), |ui, range| {
        for &ix in &visible[range] {
            match &cache.tree[ix] {
                Entry::Group {
                    depth,
                    label,
                    path,
                    assign,
                    end,
                } => {
                    crate::widgets::protected_row(ui, protected, |ui| {
                        ui.add_space(*depth as f32 * indent);
                        let r = group_row(state, ui, label, path, assign);
                        if r.clicked() {
                            let pages = pages_under(&cache.tree, ix, *end);
                            select_pages(state, &pages);
                            state.nav.cursor_group = Some(path.clone());
                        }
                        drop_segments(state, &r, None);
                        drop_target(state, &r, assign, label);
                    });
                }
                Entry::Page { depth, id } => {
                    let Some(text) =
                        row_text(state, *id, |p, desc| format!("{}  {desc}", p.name()))
                    else {
                        continue;
                    };
                    let badges = page_badges(state, *id);
                    crate::widgets::protected_row(ui, protected, |ui| {
                        // One indent per enclosing group: the text lines up with the
                        // group's label, as under a collapsing header.
                        ui.add_space(*depth as f32 * indent);
                        for (key, tip) in &badges {
                            crate::icons::badge(ui, key, tip);
                        }
                        page_row(state, ui, *id, &text, &cx);
                    });
                }
            }
        }
    });
}

/// The icons before a page row (UI-020): its page type, and for an external document page
/// the kind of its file (PAGE-011), each with its tooltip.
fn page_badges(state: &AppState, id: ObjectId) -> Vec<(&'static str, String)> {
    let Some(p) = state.session().and_then(|s| s.doc.get(id)).map(PageRef) else {
        return Vec::new();
    };
    let i = &state.i18n;
    let t = p.page_type();
    let mut v = vec![(crate::icons::ui::page_type(t), i.tr(t.label()).to_string())];
    if t == PageType::External {
        let r = p.0.text(seized_core::page::EXTERNAL_DOCUMENT_KEY);
        let ext = std::path::Path::new(r)
            .extension()
            .map(|e| e.to_string_lossy().to_uppercase())
            .unwrap_or_else(|| i.tr("Document").to_string());
        v.push((crate::icons::ui::file_kind(r), ext));
    }
    v
}

/// Pages being dragged in the navigator (UI-022).
#[derive(Debug, Clone)]
struct DraggedPages(Vec<ObjectId>);

/// A row pages can be dropped on: they move into `assign` (its structure values), or with
/// Ctrl are copied there through the structure adaptation dialog (UI-022, PAGE-017). The
/// cursor and the status bar say what the drop will do.
fn drop_target(state: &mut AppState, r: &egui::Response, assign: &[(Block, String)], name: &str) {
    let Some(dragged) = r.dnd_hover_payload::<DraggedPages>() else {
        return;
    };
    let i = state.i18n.clone();
    let copy = r.ctx.input(|inp| inp.modifiers.command);
    let allowed = state.can_edit() && !assign.is_empty();
    let n = dragged.0.len();
    let (cursor, hint) = match (allowed, copy) {
        (false, _) => (
            egui::CursorIcon::NotAllowed,
            i.tr("Pages cannot be dropped here").to_string(),
        ),
        (true, true) => (
            egui::CursorIcon::Copy,
            format!("{} {n} {} {name}", i.tr("Copy"), i.tr("page(s) to")),
        ),
        (true, false) => (
            egui::CursorIcon::Grabbing,
            format!("{} {n} {} {name}", i.tr("Move"), i.tr("page(s) to")),
        ),
    };
    r.ctx.set_cursor_icon(cursor);
    state.drag_hint = Some(hint);
    if allowed && let Some(dragged) = crate::widgets::dropped::<DraggedPages>(r) {
        let result = if copy {
            state.copy_pages_to(&dragged.0, assign)
        } else {
            state.move_pages_to(&dragged.0, assign)
        };
        if let Err(e) = result {
            state.status = e;
        }
    }
}

/// Segments dropped on the page navigator (PRE-025): their macros go on `page` while it has
/// room, else on new pages.
fn drop_segments(state: &mut AppState, r: &egui::Response, page: Option<ObjectId>) {
    use crate::segment_nav_ui::DraggedSegments;
    if r.dnd_hover_payload::<DraggedSegments>().is_some() {
        r.ctx.set_cursor_icon(egui::CursorIcon::Copy);
        state.drag_hint = Some(state.i18n.tr("Generate new page from macro").to_string());
    }
    if let Some(d) = crate::widgets::dropped::<DraggedSegments>(r) {
        // A link stands for its segment; templates and PLC addresses have no macro.
        let objects: Vec<ObjectId> = d
            .items
            .iter()
            .filter(|i| i.part.is_none())
            .map(|i| i.segment)
            .collect();
        if let Err(e) = state.generate_from_macros(&objects, page) {
            state.status = e;
        }
    }
}

/// A group header: the triangle and the label both toggle the group. Returns the label's
/// response (a drop target).
fn group_row(
    state: &mut AppState,
    ui: &mut egui::Ui,
    label: &str,
    path: &str,
    assign: &[(Block, String)],
) -> egui::Response {
    let open = !state.nav.collapsed.contains(path);
    let size = egui::Vec2::splat(ui.spacing().icon_width);
    let (_, icon) = ui.allocate_exact_size(size, egui::Sense::click());
    egui::collapsing_header::paint_default_icon(ui, if open { 1.0 } else { 0.0 }, &icon);
    // UI-020: the structure level's icon by its block; a page type group by its type.
    let level = match assign.last() {
        Some((b, _)) => Some((crate::icons::ui::block(*b), b.label().to_string())),
        None => PageType::ALL
            .into_iter()
            .find(|t| t.label() == label)
            .map(|t| (crate::icons::ui::page_type(t), t.label().to_string())),
    };
    if let Some((key, tip)) = level {
        let tip = state.i18n.tr(&tip).to_string();
        crate::icons::badge(ui, key, &tip);
    }
    let text = ui.add(egui::Label::new(state.i18n.tr(label)).sense(egui::Sense::click()));
    // PDAT-007, PDAT-012: a structure node's identifier renamed from the navigator, by
    // double-click or its pop-up menu.
    if let Some((block, value)) = assign.last().filter(|(_, v)| !v.is_empty()) {
        let rename = |state: &mut AppState| {
            state.dialog = Some(crate::state::Dialog::RenameIdentifier {
                block: *block,
                old: value.clone(),
                new: value.clone(),
                subs: state.has_sub_identifiers(*block, value).then_some(true),
                error: None,
            });
        };
        if text.double_clicked() && state.can_edit() {
            rename(state);
        }
        text.context_menu(|ui| {
            if ui
                .add_enabled(
                    state.can_edit(),
                    egui::Button::new(state.i18n.tr("Rename…")),
                )
                .clicked()
            {
                rename(state);
                ui.close();
            }
        });
    }
    // A click opens or closes the node; on the label it also selects the node's pages
    // (RPT-005: a structure node as scope).
    if icon.clicked() || text.clicked() {
        if open {
            state.nav.collapsed.insert(path.to_string());
        } else {
            state.nav.collapsed.remove(path);
        }
    }
    text
}

#[cfg(test)]
impl AppState {
    /// Page ids in the current view's order.
    pub fn nav_rows_for_test(&mut self) -> Vec<ObjectId> {
        rows(self).map(|c| c.order.clone()).unwrap_or_default()
    }
}

/// Text of a list cell: a page property as displayed (the page type by its name).
/// The list view's column titles and the cells of the selected pages in list order (GED-024:
/// copying table cells).
pub(crate) fn selected_cells(state: &mut AppState) -> Option<(Vec<String>, Vec<Vec<String>>)> {
    let cache = rows(state)?;
    let columns = cache.key.columns.clone();
    let titles = columns.iter().map(|k| state.column_title(k)).collect();
    let fmt = state.display_format();
    let doc = &state.session()?.doc;
    let selected: HashSet<ObjectId> = state.selection().into_iter().collect();
    let rows = cache
        .order
        .iter()
        .filter(|id| selected.contains(id))
        .filter_map(|id| doc.get(*id).map(PageRef))
        .map(|p| columns.iter().map(|k| cell_text(&p, k, &fmt)).collect())
        .collect();
    Some((titles, rows))
}

fn cell_text(p: &PageRef<'_>, column: &str, fmt: &DisplayFormat) -> String {
    match column {
        "page_type" => p.page_type().label().to_string(),
        _ => p.0.get(column).map(|v| v.display(fmt)).unwrap_or_default(),
    }
}

/// List view: the columns of the user's column scheme in a table (PAGE-008, UI-031, UI-034).
fn list(state: &mut AppState, ui: &mut egui::Ui, cache: &NavCache) {
    let i = state.i18n.clone();
    let cx = RowCtx {
        order: &cache.order,
        open: state.open_pages().into_iter().collect(),
    };
    let columns = &cache.key.columns;
    let titles: Vec<String> = columns.iter().map(|k| state.column_title(k)).collect();
    let selected = state
        .selected_page
        .and_then(|id| cache.order.iter().position(|x| *x == id));
    let table_id = state.page_list_table();
    let mut memory = state.table_memory(&table_id);
    let sort = state.nav.mode.sort;
    let fmt = state.display_format();
    let mut switch_to: Option<(std::path::PathBuf, ObjectId, bool)> = None;
    let out = crate::table::show(
        ui,
        &i,
        &table_id,
        &titles,
        sort,
        &mut memory,
        cache.order.len(),
        selected,
        crate::table::Features {
            configurable: true,
            keyboard: true,
            ..Default::default()
        },
        |ui, r, k| {
            let id = cache.order[r];
            // UI-019: a write-protected project's rows on grey.
            if state.project_of(id).is_some_and(|p| p.is_read_only()) {
                let at = ui.painter().add(egui::Shape::Noop);
                crate::widgets::protected_background(ui, at, ui.max_rect());
            }
            if columns[k] == PROJECT_COLUMN {
                ui.label(state.project_of(id).map(|p| p.name()).unwrap_or_default());
                return;
            }
            // A page of another open project: a click makes its project current with the
            // page selected; a double-click opens it too (UI-019).
            if let Some(path) = other_project_of(state, id) {
                if columns[k] == FULL_NAME {
                    let name = row_text(state, id, |p, _| p.full_name(structure_of(state, id)))
                        .unwrap_or_default();
                    let resp = ui.add(egui::Label::new(name).sense(egui::Sense::click()));
                    if resp.clicked() || resp.double_clicked() {
                        switch_to = Some((path, id, resp.double_clicked()));
                    }
                } else if let Some(t) = row_text(state, id, |p, _| cell_text(p, &columns[k], &fmt))
                {
                    ui.label(t);
                }
                return;
            }
            if columns[k] == FULL_NAME {
                // The name cell is the row: selection, double-click to open, pop-up menu,
                // rename in place.
                if let Some(name) = row_text(state, id, |p, _| p.full_name(&state.page_structure)) {
                    page_row(state, ui, id, &name, &cx);
                }
                return;
            }
            if state
                .nav
                .cell_edit
                .as_ref()
                .is_some_and(|(e, key, _)| *e == id && *key == columns[k])
            {
                cell_editor(state, ui, &table_id, &fmt);
                return;
            }
            let text = row_text(state, id, |p, _| {
                let t = cell_text(p, &columns[k], &fmt);
                if columns[k] == "page_type" {
                    i.tr(&t).to_string()
                } else {
                    t
                }
            });
            if let Some(t) = text {
                // A click selects the row; a double-click edits the cell (PAGE-008).
                let resp = ui.add(egui::Label::new(t).sense(egui::Sense::click()));
                if resp.clicked() {
                    let mods = ui.input(|inp| inp.modifiers);
                    click_page(state, id, cx.order, mods);
                }
                if resp.double_clicked() {
                    start_cell_edit(state, id, &columns[k], &fmt);
                }
            }
        },
    );
    if let Some((path, id, open)) = switch_to {
        match state.make_current(&path) {
            Ok(()) => {
                state.selected_page = Some(id);
                state.extra_selection.clear();
                if open {
                    state.open_page(id);
                }
            }
            Err(e) => state.status = e,
        }
    }
    // GED-024: while its cell cursor is active (as this frame left it), Copy copies the
    // cells.
    if state.nav_group.is_none() {
        state.list_has_keys = crate::table::cursor(ui.ctx(), &table_id).is_some();
    }
    if let Some(r) = out.cursor_row
        && let Some(id) = cache.order.get(r)
    {
        click_page(state, *id, &cache.order, egui::Modifiers::NONE);
    }
    if std::mem::take(&mut state.nav.edit_request) {
        match crate::table::cursor(ui.ctx(), &table_id)
            .and_then(|(r, k)| Some((*cache.order.get(r)?, columns.get(k)?.clone())))
        {
            Some((id, column)) => start_cell_edit(state, id, &column, &fmt),
            // No cell cursor yet: F2 renames the selected page, as in the tree.
            None => {
                if let Some(id) = state.selected_page {
                    start_cell_edit(state, id, FULL_NAME, &fmt);
                }
            }
        }
    }
    if let Some(s) = out.sort_changed {
        state.nav.mode.sort = s;
    }
    if out.memory_changed {
        state.set_table_memory(&table_id, memory);
    }
    if out.configure {
        state.dialog = Some(crate::state::Dialog::ListColumns(ColumnsDialog::new(state)));
    }
}

/// Starts editing a list cell (F2 or double-click, PAGE-008): the full name renames the page;
/// a property is edited when it can be (not automatic, not a date, project editable).
fn start_cell_edit(state: &mut AppState, id: ObjectId, column: &str, fmt: &DisplayFormat) {
    if column == FULL_NAME {
        if let Some(p) = state.session().and_then(|s| s.doc.get(id)).map(PageRef) {
            state.nav.renaming = Some((id, p.name().to_string()));
        }
        return;
    }
    let def = state
        .session()
        .and_then(|s| s.registry.get(seized_core::props::class::PAGE, column))
        .cloned();
    let editable = state.can_edit()
        && def.as_ref().is_some_and(|d| {
            !d.read_only
                && d.value_type.is_typed()
                && d.value_type != seized_core::value::ValueType::Bool
        })
        && column != "page_type";
    if !editable {
        state.status = state
            .i18n
            .tr("This column cannot be edited in the list.")
            .to_string();
        return;
    }
    let current = state
        .session()
        .and_then(|s| s.doc.get(id))
        .and_then(|o| o.get(column));
    let text = crate::property_panel::edit_text(current, fmt);
    state.nav.cell_edit = Some((id, column.to_string(), text));
}

/// The in-place editor of a list cell: Enter stores and moves down, Escape cancels, leaving
/// the cell stores (unless its pop-up menu is open).
fn cell_editor(state: &mut AppState, ui: &mut egui::Ui, table_id: &str, fmt: &DisplayFormat) {
    let i = state.i18n.clone();
    let Some((id, key, mut text)) = state.nav.cell_edit.clone() else {
        return;
    };
    let resp = ui.add(
        egui::TextEdit::singleline(&mut text)
            .desired_width(f32::INFINITY)
            .id_salt(("cell_edit", id, &key)),
    );
    // Named after its column, which the header shows.
    let title = state.column_title(&key);
    ui.ctx()
        .accesskit_node_builder(resp.id, |n| n.set_label(title));
    crate::widgets::text_menu(&resp, &mut text, &i);
    let menu_open = egui::Popup::is_any_open(ui.ctx());
    let enter = ui.input(|inp| inp.key_pressed(egui::Key::Enter));
    if ui.input(|inp| inp.key_pressed(egui::Key::Escape)) {
        state.nav.cell_edit = None;
        return;
    }
    if enter || (resp.lost_focus() && !menu_open) {
        state.nav.cell_edit = None;
        let def = state
            .session()
            .and_then(|s| s.registry.get(seized_core::props::class::PAGE, &key))
            .cloned();
        if let Some(def) = def {
            let current = state
                .session()
                .and_then(|s| s.doc.get(id))
                .and_then(|o| o.get(&key))
                .cloned();
            let result = seized_core::props::parse_value(&def, &text, current.as_ref(), &fmt.lang)
                .and_then(|v| state.set_property(&[id], &key, 0, v));
            if let Err(e) = result {
                state.status = e;
            }
        }
        if enter {
            crate::table::cursor_down(ui.ctx(), table_id);
        }
        return;
    }
    if !resp.has_focus() && !menu_open {
        resp.request_focus();
    }
    state.nav.cell_edit = Some((id, key, text));
}

/// The "Configure representation" dialog of the page list (UI-034): a column scheme and its
/// columns.
#[derive(Debug, Clone, PartialEq)]
pub struct ColumnsDialog {
    pub scheme: String,
    pub columns: Vec<String>,
    /// Name for New and Copy, or the file to import.
    pub name: String,
    pub error: Option<String>,
}

impl ColumnsDialog {
    pub fn new(state: &AppState) -> Self {
        Self {
            scheme: state.column_scheme(),
            columns: state.page_list_columns(),
            name: String::new(),
            error: None,
        }
    }
}

/// The dialog's body. Returns true when it closes.
pub fn columns_dialog(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    d: &mut ColumnsDialog,
) -> bool {
    use crate::widgets::{KeyList, SchemeTarget, run_scheme_cmd, scheme_bar};
    use seized_core::scheme::SchemeOrigin;
    if let Some(cmd) = scheme_bar(ui, i, "list_columns", &state.list_columns, &d.scheme) {
        let current = columns_value(&d.columns);
        let config_root = state.config.root.clone();
        let result = run_scheme_cmd(
            cmd,
            SchemeTarget {
                set: &mut state.list_columns,
                selected: &d.scheme,
                origin: SchemeOrigin::User,
                config_root: &config_root,
            },
            &mut d.name,
            || current,
            i,
        )
        .and_then(|out| {
            if let Some(n) = out.selected {
                d.columns = state
                    .list_columns
                    .get(&n)
                    .map(|s| columns_of(&s.values))
                    .unwrap_or_default();
                d.scheme = n;
            }
            if let Some(m) = out.status {
                state.status = m;
            }
            if out.changed {
                state.save_user_schemes(&state.list_columns)?;
            }
            Ok(())
        });
        d.error = result.err();
    }
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Name"));
        ui.text_edit_singleline(&mut d.name).labelled_by(l.id);
    });
    ui.separator();
    let mut candidates = vec![(FULL_NAME.to_string(), "Full name".to_string())];
    if let Some(s) = state.session() {
        candidates.extend(
            s.registry
                .class(seized_core::props::class::PAGE)
                .map(|def| (def.key.clone(), def.name.clone())),
        );
    }
    KeyList {
        id_salt: "list_columns_add",
        candidates: &candidates,
        fixed: &[FULL_NAME],
        editable: true,
    }
    .show(ui, i, &mut d.columns);
    ui.weak(i.tr("Many columns slow the list down in large projects."));
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            let result = (|| -> Result<(), String> {
                let stored = state
                    .list_columns
                    .get(&d.scheme)
                    .map(|s| columns_of(&s.values));
                if stored.as_ref() != Some(&d.columns) {
                    // Shipped schemes are read-only (UI-041): keep the columns with New.
                    state
                        .list_columns
                        .save(&d.scheme, columns_value(&d.columns))
                        .map_err(|_| {
                            i.tr("The shipped scheme cannot be changed; keep these columns with New.")
                                .to_string()
                        })?;
                    state.save_user_schemes(&state.list_columns)?;
                }
                state.set_setting(
                    "user.navigator.columns",
                    seized_core::value::Value::Text(d.scheme.clone()),
                )
            })();
            match result {
                Ok(()) => {
                    state.nav.mode.sort = None;
                    true
                }
                Err(e) => {
                    d.error = Some(e);
                    false
                }
            }
        }
        Some(false) => true,
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::page;
    use seized_store::project_file::FixedEnv;

    fn state(dir: &std::path::Path) -> AppState {
        AppState::with_env(
            Box::new(FixedEnv {
                user: "t".into(),
                host: "h".into(),
            }),
            dir.to_path_buf(),
        )
    }

    #[test]
    fn a_structure_node_selects_the_pages_under_it() {
        // RPT-005: a structure node as scope selects its pages, nested groups included.
        let a = ObjectId::new();
        let b = ObjectId::new();
        let c = ObjectId::new();
        let group = |depth, end| Entry::Group {
            depth,
            label: String::new(),
            path: String::new(),
            end,
            assign: Vec::new(),
        };
        let tree = vec![
            group(0, 4),
            Entry::Page { depth: 1, id: a },
            group(1, 4),
            Entry::Page { depth: 2, id: b },
            Entry::Page { depth: 0, id: c },
        ];
        assert_eq!(pages_under(&tree, 0, 4), [a, b]);
        assert_eq!(pages_under(&tree, 2, 4), [b]);
        let tmp = tempfile::tempdir().unwrap();
        let mut st = state(tmp.path());
        select_pages(&mut st, &[a, b]);
        assert_eq!(st.selection(), [a, b]);
        select_pages(&mut st, &[c]);
        assert_eq!(st.selection(), [c]);
    }

    /// Tree rows as indented text; pages show their name.
    fn labels(tree: &[Entry], rows: &[usize], doc: &Document) -> Vec<String> {
        rows.iter()
            .map(|&i| match &tree[i] {
                Entry::Group { depth, label, .. } => format!("{}{label}", " ".repeat(*depth)),
                Entry::Page { depth, id } => format!(
                    "{}{}",
                    " ".repeat(*depth),
                    PageRef(doc.get(*id).unwrap()).name()
                ),
            })
            .collect()
    }

    fn all_rows(tree: &[Entry]) -> Vec<usize> {
        (0..tree.len()).collect()
    }

    fn sample(s: &mut AppState, dir: &std::path::Path) {
        s.create_project(dir, "P").unwrap();
        s.create_page("2", PageType::SchematicMultiLine, "", "A1", "K1")
            .unwrap();
        s.create_page("1", PageType::SchematicMultiLine, "", "A1", "K1")
            .unwrap();
        s.create_page("1", PageType::Overview, "", "A2", "")
            .unwrap();
    }

    #[test]
    fn tree_groups_by_used_identifier_blocks() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = state(tmp.path());
        sample(&mut s, tmp.path());
        let doc = &s.session().unwrap().doc;
        let pages = page::pages(doc, &seized_core::page::PageStructure::default());
        let tree = build_tree(
            &pages,
            false,
            false,
            &seized_core::page::PageStructure::default(),
        );
        assert_eq!(
            labels(&tree, &all_rows(&tree), doc),
            ["=A1", " +K1", "  1", "  2", "=A2", " 1"]
        );
        let tree = build_tree(
            &pages,
            true,
            false,
            &seized_core::page::PageStructure::default(),
        );
        assert_eq!(
            labels(&tree, &all_rows(&tree), doc)[0],
            "Schematic multi-line",
            "multi-line before overview (PAGE-007 order)"
        );
    }

    #[test]
    fn two_open_projects_share_the_page_list() {
        // T6.23 AC (PAGE-008, UI-019): two open projects list their pages in one page list
        // with a project column.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = state(tmp.path());
        s.create_project(tmp.path(), "A").unwrap();
        s.create_page("1", PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.create_project(tmp.path(), "B").unwrap();
        s.create_page("1", PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.create_page("2", PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.nav.mode.list = true;
        let cache = rows(&mut s).unwrap();
        assert_eq!(cache.key.columns[0], PROJECT_COLUMN);
        assert_eq!(cache.order.len(), 3);
        let names: Vec<String> = cache
            .order
            .iter()
            .map(|id| s.project_of(*id).unwrap().name())
            .collect();
        assert_eq!(names, ["B", "B", "A"]);
        // The tree keeps to the current project.
        s.nav.mode.list = false;
        assert_eq!(rows(&mut s).unwrap().order.len(), 2);
    }

    #[test]
    fn a_title_page_is_listed_first() {
        // PAGE-007 acceptance: with the page type shown, a title page is listed above the
        // table of contents (a report page).
        let tmp = tempfile::tempdir().unwrap();
        let mut s = state(tmp.path());
        sample(&mut s, tmp.path());
        s.create_page("3", PageType::Report, "", "A1", "").unwrap();
        s.create_page("0", PageType::TitlePage, "", "", "").unwrap();
        let doc = &s.session().unwrap().doc;
        let pages = page::pages(doc, &seized_core::page::PageStructure::default());
        let tree = build_tree(
            &pages,
            true,
            false,
            &seized_core::page::PageStructure::default(),
        );
        let groups: Vec<String> = labels(&tree, &all_rows(&tree), doc)
            .into_iter()
            .filter(|l| !l.starts_with(' '))
            .collect();
        assert_eq!(groups[..2], ["Title page / cover sheet", "Report"]);
    }

    #[test]
    fn collapsed_groups_hide_their_subtree() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = state(tmp.path());
        sample(&mut s, tmp.path());
        let doc = &s.session().unwrap().doc;
        let tree = build_tree(
            &page::pages(doc, &seized_core::page::PageStructure::default()),
            false,
            false,
            &seized_core::page::PageStructure::default(),
        );
        let collapsed = HashSet::from(["/=A1/+K1".to_string()]);
        assert_eq!(
            labels(&tree, &visible_rows(&tree, &collapsed), doc),
            ["=A1", " +K1", "=A2", " 1"]
        );
        let collapsed = HashSet::from(["/=A1".to_string(), "/=A2".to_string()]);
        assert_eq!(
            labels(&tree, &visible_rows(&tree, &collapsed), doc),
            ["=A1", "=A2"]
        );
    }

    #[test]
    fn arrow_keys_walk_the_tree() {
        // UI-027: arrows move through the visible rows; Right opens a node, then enters it;
        // Left closes it, then goes to the node above.
        use egui::Key;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = state(tmp.path());
        sample(&mut s, tmp.path());
        let doc = &s.session().unwrap().doc;
        let st = seized_core::page::PageStructure::default();
        let tree = build_tree(&page::pages(doc, &st), false, false, &st);
        let mut collapsed = HashSet::from(["/=A1".to_string()]);
        let label = |c: &Cursor| match c {
            Cursor::Group(p) => p.clone(),
            Cursor::Page(id) => PageRef(doc.get(*id).unwrap()).name().to_string(),
        };
        let walk = |collapsed: &mut HashSet<String>, c: Option<&Cursor>, k: Key| {
            tree_key(&tree, collapsed, c, k).unwrap()
        };
        let c = walk(&mut collapsed, None, Key::ArrowDown);
        assert_eq!(label(&c), "/=A1");
        let c2 = walk(&mut collapsed, Some(&c), Key::ArrowDown);
        assert_eq!(label(&c2), "/=A2");
        let c = walk(&mut collapsed, Some(&c), Key::ArrowRight);
        assert_eq!(label(&c), "/=A1");
        let c = walk(&mut collapsed, Some(&c), Key::ArrowRight);
        assert_eq!(label(&c), "/=A1/+K1");
        let c = walk(&mut collapsed, Some(&c), Key::ArrowRight);
        assert!(label(&c).ends_with('1'), "{}", label(&c));
        let page = walk(&mut collapsed, Some(&c), Key::ArrowDown);
        assert!(matches!(page, Cursor::Page(_)));
        assert!(label(&page).ends_with('2'), "{}", label(&page));
        let c = walk(&mut collapsed, Some(&page), Key::ArrowLeft);
        assert_eq!(label(&c), "/=A1/+K1");
        let c = walk(&mut collapsed, Some(&c), Key::ArrowLeft);
        assert_eq!(label(&c), "/=A1/+K1");
        assert!(collapsed.contains("/=A1/+K1"));
        let c = walk(&mut collapsed, Some(&c), Key::ArrowLeft);
        assert_eq!(label(&c), "/=A1");
        let c = walk(&mut collapsed, Some(&c), Key::ArrowUp);
        assert_eq!(label(&c), "/=A1");
    }

    #[test]
    fn list_with_preselection_and_select_in_tree() {
        // PAGE-008: List with preselection lists only the tree's selection; Select in tree
        // goes back to the tree with the page shown, its collapsed groups opened.
        use crate::nav_commands::Common;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = state(tmp.path());
        sample(&mut s, tmp.path());
        let all = s.nav_rows_for_test();
        assert_eq!(all.len(), 3);
        let chosen = vec![all[0], all[2]];
        let mut selected = Vec::new();
        s.nav
            .mode
            .apply(&mut selected, Common::ListPreselect(chosen.clone()));
        assert!(s.nav.mode.list);
        let mut listed = s.nav_rows_for_test();
        listed.sort();
        let mut want = chosen.clone();
        want.sort();
        assert_eq!(listed, want);
        s.nav
            .mode
            .apply(&mut selected, Common::SelectInTree(all[0]));
        assert!(!s.nav.mode.list);
        assert_eq!(selected, [all[0]]);
        assert_eq!(s.nav_rows_for_test(), all);
        let cache = rows(&mut s).unwrap();
        s.nav.collapsed = HashSet::from(["/=A1".to_string(), "/=A1/+K1".to_string()]);
        open_to(&cache.tree, &mut s.nav.collapsed, &Cursor::Page(all[0]));
        assert!(s.nav.collapsed.is_empty());
    }

    #[test]
    fn a_structure_node_renames_its_identifier() {
        // PDAT-012: renaming =A1 from its node rewrites its pages; the tree follows.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = state(tmp.path());
        sample(&mut s, tmp.path());
        s.rename_identifier(Block::FunctionDesignation, "A1", "A9", true)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let functions: Vec<String> = page::pages(doc, &s.page_structure)
            .iter()
            .map(|p| p.0.text(Block::FunctionDesignation.key()).to_string())
            .collect();
        assert_eq!(functions.iter().filter(|f| *f == "A9").count(), 2);
        assert!(!functions.iter().any(|f| f == "A1"));
        // PDAT-007 acceptance: renamed without its sub-identifiers, A9.1 stays.
        let sep = s
            .page_structure
            .syntax
            .separator(Block::FunctionDesignation)
            .to_string();
        let sub = format!("A9{sep}1");
        s.create_page("5", PageType::SchematicMultiLine, "", &sub, "")
            .unwrap();
        assert!(s.has_sub_identifiers(Block::FunctionDesignation, "A9"));
        s.rename_identifier(Block::FunctionDesignation, "A9", "A3", false)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let functions: Vec<String> = page::pages(doc, &s.page_structure)
            .iter()
            .map(|p| p.0.text(Block::FunctionDesignation.key()).to_string())
            .collect();
        assert!(functions.contains(&sub), "{functions:?}");
        assert!(functions.contains(&"A3".to_string()));
        assert!(
            s.rename_identifier(Block::FunctionDesignation, "A2", " ", true)
                .is_err()
        );
    }

    #[test]
    fn substructures_can_be_levels_of_their_own() {
        // UI-037: detached, New.2 is level New with sublevel 2; otherwise one level New.2.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let st = s.page_structure.clone();
        let sep = st.syntax.separator(Block::FunctionDesignation).to_string();
        let sub = format!("New{sep}2");
        for (name, f) in [("1", "New"), ("2", sub.as_str()), ("3", "Old")] {
            s.create_page(name, PageType::SchematicMultiLine, "", f, "")
                .unwrap();
        }
        let doc = &s.session().unwrap().doc;
        let pages = page::pages(doc, &st);
        let sign = st.syntax.sign(Block::FunctionDesignation);
        let groups = |tree: &[Entry]| -> Vec<(usize, String)> {
            tree.iter()
                .filter_map(|e| match e {
                    Entry::Group { depth, label, .. } => Some((*depth, label.clone())),
                    Entry::Page { .. } => None,
                })
                .collect()
        };
        let joined = build_tree(&pages, false, false, &st);
        assert_eq!(
            groups(&joined),
            [
                (0, format!("{sign}New")),
                (0, format!("{sign}{sub}")),
                (0, format!("{sign}Old"))
            ]
        );
        let detached = build_tree(&pages, false, true, &st);
        assert_eq!(
            groups(&detached),
            [
                (0, format!("{sign}New")),
                (1, "2".to_string()),
                (0, format!("{sign}Old"))
            ]
        );
        // The sublevel's pages assign the full identifier when pages are dropped on it.
        let Some(Entry::Group { assign, end, .. }) = detached.get(2) else {
            panic!("{detached:?}")
        };
        assert_eq!(assign.last().unwrap().1, sub);
        assert_eq!(*end, 4, "one page below it");
        // Every page is in the tree once.
        let n = detached
            .iter()
            .filter(|e| matches!(e, Entry::Page { .. }))
            .count();
        assert_eq!(n, 3);
    }

    #[test]
    fn rows_are_rebuilt_only_when_the_document_or_view_changes() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = state(tmp.path());
        sample(&mut s, tmp.path());
        let a = rows(&mut s).unwrap();
        let b = rows(&mut s).unwrap();
        assert!(Rc::ptr_eq(&a, &b), "unchanged: the cached rows are reused");
        s.create_page("3", PageType::SchematicMultiLine, "", "A1", "K1")
            .unwrap();
        let c = rows(&mut s).unwrap();
        assert!(!Rc::ptr_eq(&b, &c), "an edit rebuilds the rows");
        assert_eq!(c.order.len(), 4);
        s.nav.mode.list = true;
        let d = rows(&mut s).unwrap();
        assert!(!Rc::ptr_eq(&c, &d), "another view rebuilds the rows");
        assert_eq!(d.order.len(), 4);
    }

    #[test]
    fn ctrl_and_shift_selection() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let ids: Vec<_> = (1..=5)
            .map(|n| {
                s.create_page(&n.to_string(), PageType::SchematicMultiLine, "", "", "")
                    .unwrap()
            })
            .collect();
        click_page(&mut s, ids[1], &ids, egui::Modifiers::NONE);
        click_page(&mut s, ids[3], &ids, egui::Modifiers::SHIFT);
        assert_eq!(s.selection(), ids[1..=3].to_vec());
        click_page(&mut s, ids[2], &ids, egui::Modifiers::COMMAND);
        assert_eq!(s.selection(), vec![ids[1], ids[3]]);
        assert!(s.is_selected(ids[3]) && !s.is_selected(ids[2]));
        assert_eq!(s.selection_len(), 2);
        click_page(&mut s, ids[3], &ids, egui::Modifiers::COMMAND);
        assert_eq!(
            s.selection(),
            vec![ids[1]],
            "Ctrl-click deselects the page, leaving the other one selected"
        );
        click_page(&mut s, ids[0], &ids, egui::Modifiers::NONE);
        assert_eq!(s.selection(), vec![ids[0]]);
        assert_eq!(s.selection_len(), 1);
    }
}
