//! The insert center (T3.16; spec DEV-001…011): a panel to browse, find and insert what a
//! page takes. Its start view holds the quick-access folders (Recent, Tags, Favorites) and
//! the object-type folders (Symbols, Devices, Window macros / symbol macros); Symbols holds
//! one folder per symbol library of the project. Objects show as tiles; double-click,
//! Enter, or a drag into the editor starts placing them. Devices are the parts with a device
//! definition (T5.9, FUN-027); macros arrive with the macro collection (Phase 6).

use crate::i18n::I18n;
use crate::state::AppState;
use eframe::egui;
use seized_core::project_symbols;
use seized_core::search::Query;
use seized_core::symbol::{Symbol, VariantName};

/// Most entries of the Recent folder (DEV-005).
pub const RECENT_MAX: usize = 20;
/// Most favorites (DEV-006).
pub const FAVORITES_MAX: usize = 5000;
pub(crate) const RECENT_SETTING: &str = "user.insert_center.recent";
const FAVORITES_SETTING: &str = "user.insert_center.favorites";

/// A folder of the insert center.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Folder {
    Recent,
    Tags,
    Favorites,
    Symbols,
    /// A symbol library of the project, under Symbols.
    Library(String),
    /// The objects carrying a tag, under Tags (DEV-007).
    Tag(String),
    Devices,
    Macros,
    /// The window or symbol macros of the collection (DEV-013).
    MacroKind(seized_core::macros::Kind),
    /// A folder of the collection, relative to the macros folder.
    MacroDir(seized_core::macros::Kind, String),
    /// The results of the search last run (DEV-011).
    Search,
}

impl Folder {
    /// The start view's folders, in order (DEV-001).
    pub const HOME: [Folder; 6] = [
        Folder::Recent,
        Folder::Tags,
        Folder::Favorites,
        Folder::Symbols,
        Folder::Devices,
        Folder::Macros,
    ];

    pub fn title(&self) -> String {
        match self {
            Folder::Recent => "Recent".into(),
            Folder::Tags => "Tags".into(),
            Folder::Favorites => "Favorites".into(),
            Folder::Symbols => "Symbols".into(),
            Folder::Library(name) | Folder::Tag(name) => name.clone(),
            Folder::Devices => "Devices".into(),
            Folder::Macros => "Window macros / symbol macros".into(),
            Folder::MacroKind(seized_core::macros::Kind::Symbol) => "Symbol macros".into(),
            Folder::MacroKind(_) => "Window macros".into(),
            Folder::MacroDir(_, dir) => dir.rsplit('/').next().unwrap_or(dir).to_string(),
            Folder::Search => "Search results".into(),
        }
    }
}

/// An object the insert center offers: a symbol of a project library. Devices and macros
/// join it with parts and macros.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Entry {
    pub library: String,
    pub number: u32,
}

/// What decides the tiles of one listing (see `AppState::offer`).
struct Offer {
    scheme: CenterScheme,
    filter: SymbolFilter,
    tags: seized_core::tags::Tags,
    /// Library name to its default variant.
    defaults: std::collections::BTreeMap<String, Option<VariantName>>,
}

impl Offer {
    /// `symbol` as `e`'s tile, unless locked or filtered out (DEV-016, DEV-023).
    fn tile(&self, e: Entry, symbol: Symbol, variant: Option<VariantName>) -> Option<Tile> {
        if symbol.prevent_placement {
            return None;
        }
        let key = seized_core::tags::symbol_key(&e.library, e.number);
        if !self.filter.allows(&e.library, &self.tags.of_object(&key)) {
            return None;
        }
        let library_default = self.defaults.get(&e.library).copied().flatten();
        let variant = variant
            .filter(|v| symbol.variants.contains_key(v))
            .unwrap_or_else(|| symbol.default_variant(library_default));
        Some(Tile {
            entry: e,
            variant,
            symbol,
        })
    }
}

/// An entry with the variant it shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Tile {
    pub entry: Entry,
    pub variant: VariantName,
    pub symbol: Symbol,
}

/// The panel's state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct InsertCenter {
    /// The breadcrumb below Home; empty: the start view.
    pub path: Vec<Folder>,
    pub selected: Option<Entry>,
    /// The variant chosen among an expanded tile's variants.
    pub variant: Option<VariantName>,
    /// The tile whose variants are shown (DEV-002, DEV-009).
    pub expanded: Option<Entry>,
    pub find: String,
    /// The search the Search results folder holds; empty: none.
    pub searched: String,
    /// The parts catalog portal's hits for that search (DEV-012); none when not asked.
    pub portal_hits: Option<usize>,
    /// The Find field takes the focus on the next frame (DEV-011: Insert).
    pub focus_find: bool,
    /// The information table's sort, which the tiles follow (DEV-004).
    pub sort: crate::table::Sort,
    /// The part chosen in the Devices folder.
    pub device: Option<(String, String)>,
    /// What inserting it shows (NEWS-007).
    device_preview: Option<HeldPreview>,
}

/// The preview of a part and the revision of the project it was read at.
#[derive(Debug, Clone, PartialEq)]
struct HeldPreview {
    part: (String, String),
    revision: u64,
    preview: Option<crate::device_insert_ui::DevicePreview>,
}

/// The scheme group of the insert center (DEV-016).
pub const SCHEME_GROUP: &str = "insert_center";
pub const SCHEME_SETTING: &str = "user.insert_center.scheme";

/// The properties a symbol search can look in (DEV-010), as (key, name).
pub const SEARCH_FIELDS: [(&str, &str); 5] = [
    ("name", "Symbol name"),
    ("description", "Description"),
    ("function", "Function definition"),
    ("category", "Function category"),
    ("group", "Function group"),
];

/// Which symbols a page type offers (DEV-016): of these libraries and with one of these
/// tags; empty lists restrict nothing.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct SymbolFilter {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub libraries: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

impl SymbolFilter {
    fn allows(&self, library: &str, tags: &[&str]) -> bool {
        (self.libraries.is_empty() || self.libraries.iter().any(|l| l == library))
            && (self.tags.is_empty() || self.tags.iter().any(|t| tags.contains(&t.as_str())))
    }
}

/// An insert center scheme (DEV-016): whether symbols show in the folders, which
/// properties a search looks in, and a symbol filter per page type.
#[derive(Debug, Clone, PartialEq)]
pub struct CenterScheme {
    pub show_symbols: bool,
    /// The parts catalog portal on the home view and in searches (DEV-012).
    pub show_portal: bool,
    /// Search only `fields`, in their order; off: every property.
    pub restrict: bool,
    pub fields: Vec<String>,
    /// By page type key.
    pub filters: std::collections::BTreeMap<String, SymbolFilter>,
}

impl Default for CenterScheme {
    fn default() -> Self {
        CenterScheme {
            show_symbols: true,
            show_portal: true,
            restrict: false,
            fields: SEARCH_FIELDS.iter().map(|(k, _)| k.to_string()).collect(),
            filters: Default::default(),
        }
    }
}

impl CenterScheme {
    pub fn to_values(&self) -> std::collections::BTreeMap<String, seized_core::value::Value> {
        use seized_core::value::Value;
        let filters = toml::to_string(&self.filters).unwrap_or_default();
        std::collections::BTreeMap::from([
            ("show_symbols".to_string(), Value::Bool(self.show_symbols)),
            ("show_portal".to_string(), Value::Bool(self.show_portal)),
            ("restrict".to_string(), Value::Bool(self.restrict)),
            ("fields".to_string(), Value::Text(self.fields.join(";"))),
            ("filters".to_string(), Value::Text(filters)),
        ])
    }

    pub fn from_values(v: &std::collections::BTreeMap<String, seized_core::value::Value>) -> Self {
        use seized_core::value::Value;
        let d = CenterScheme::default();
        let flag = |k: &str, or: bool| match v.get(k) {
            Some(Value::Bool(b)) => *b,
            _ => or,
        };
        let text = |k: &str| match v.get(k) {
            Some(Value::Text(t)) => Some(t.clone()),
            _ => None,
        };
        CenterScheme {
            show_symbols: flag("show_symbols", d.show_symbols),
            show_portal: flag("show_portal", d.show_portal),
            restrict: flag("restrict", d.restrict),
            fields: text("fields")
                .map(|t| {
                    t.split(';')
                        .filter(|k| SEARCH_FIELDS.iter().any(|(f, _)| f == k))
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or(d.fields),
            filters: text("filters")
                .and_then(|t| toml::from_str(&t).ok())
                .unwrap_or_default(),
        }
    }
}

/// The schemes shipped: Default shows everything.
pub fn default_schemes() -> seized_core::scheme::SchemeSet {
    seized_core::scheme::SchemeSet::new(SCHEME_GROUP, CenterScheme::default().to_values())
}

/// The insert center's customization dialog (DEV-016).
#[derive(Debug, Clone, PartialEq)]
pub struct SchemeDialog {
    pub scheme: String,
    /// Name typed for New, Copy and Import.
    pub name: String,
    pub values: CenterScheme,
    pub tab: usize,
    pub error: Option<String>,
}

/// The information table's columns (DEV-004).
pub const COLUMNS: [&str; 6] = [
    "Symbol number",
    "Symbol name",
    "Description",
    "Symbol library",
    "Function definition",
    "Variants",
];

/// The text of column `k` for tile `t`.
fn cell(t: &Tile, k: usize) -> String {
    match k {
        0 => t.entry.number.to_string(),
        1 => t.symbol.name.clone(),
        2 => t.symbol.description.clone(),
        3 => t.entry.library.clone(),
        4 => t
            .symbol
            .function
            .as_deref()
            .and_then(|key| seized_core::function_definitions::library().get(key))
            .map(|d| d.name().to_string())
            .unwrap_or_default(),
        _ => t.symbol.variants.len().to_string(),
    }
}

/// `tiles` in the table's order (DEV-004): numbers compare as numbers, texts without case.
pub fn sorted(mut tiles: Vec<Tile>, sort: crate::table::Sort) -> Vec<Tile> {
    if let Some((k, descending)) = sort {
        tiles.sort_by(|a, b| {
            let order = match k {
                0 => a.entry.number.cmp(&b.entry.number),
                5 => a.symbol.variants.len().cmp(&b.symbol.variants.len()),
                _ => cell(a, k).to_lowercase().cmp(&cell(b, k).to_lowercase()),
            };
            if descending { order.reverse() } else { order }
        });
    }
    tiles
}

impl InsertCenter {
    /// The folder shown: the last of the breadcrumb, none for Home.
    pub fn folder(&self) -> Option<&Folder> {
        self.path.last()
    }

    /// Opens `folder` below the one shown.
    pub fn open(&mut self, folder: Folder) {
        self.path.push(folder);
        self.expanded = None;
    }

    pub fn home(&mut self) {
        self.path.clear();
        self.expanded = None;
    }

    pub fn up(&mut self) {
        self.path.pop();
        self.expanded = None;
    }
}

/// `number:variant:library`, one per line; the library last so any name survives.
fn entries_to_text(entries: &[(Entry, Option<VariantName>)]) -> String {
    entries
        .iter()
        .map(|(e, v)| {
            format!(
                "{}:{}:{}",
                e.number,
                v.map_or("", VariantName::label),
                e.library
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn entries_from_text(text: &str) -> Vec<(Entry, Option<VariantName>)> {
    text.lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, ':');
            let number = parts.next()?.parse().ok()?;
            let variant = VariantName::parse(parts.next()?);
            let library = parts.next()?.to_string();
            Some((Entry { library, number }, variant))
        })
        .collect()
}

impl AppState {
    /// Whether the insert center can insert: a project page is open in the graphical
    /// editor, and the symbol editor is not in use (DEV-001).
    pub fn insert_center_available(&self) -> bool {
        let somewhere = !self.open_pages().is_empty() || self.mouse_space().is_some();
        self.has_project() && somewhere && !self.editing_symbols()
    }

    /// The insert center scheme in use (DEV-016).
    pub fn center_scheme_name(&self) -> String {
        let name = self.settings.text(SCHEME_SETTING);
        if self.insert_schemes.get(&name).is_some() {
            name.to_string()
        } else {
            seized_core::scheme::DEFAULT_SCHEME.to_string()
        }
    }

    pub fn center_scheme(&self) -> CenterScheme {
        self.insert_schemes
            .get(&self.center_scheme_name())
            .map(|s| CenterScheme::from_values(&s.values))
            .unwrap_or_default()
    }

    /// Uses insert center scheme `name` (DEV-016).
    pub fn use_center_scheme(&mut self, name: &str) -> Result<(), String> {
        if self.insert_schemes.get(name).is_none() {
            return Err(format!("There is no scheme {name}"));
        }
        self.set_setting(SCHEME_SETTING, seized_core::value::Value::Text(name.into()))
    }

    /// The symbol filter of the open page's type (DEV-016).
    fn page_filter(&self, scheme: &CenterScheme) -> SymbolFilter {
        let page_type = self
            .selected_page
            .and_then(|id| self.session()?.doc.get(id))
            .map(|o| seized_core::page::PageRef(o).page_type());
        page_type
            .and_then(|t| scheme.filters.get(t.key()).cloned())
            .unwrap_or_default()
    }

    /// The Recent folder's entries, newest first, with the variant used last (DEV-005).
    pub fn recent_entries(&self) -> Vec<(Entry, Option<VariantName>)> {
        entries_from_text(&self.settings.text(RECENT_SETTING))
    }

    pub fn favorite_entries(&self) -> Vec<Entry> {
        entries_from_text(&self.settings.text(FAVORITES_SETTING))
            .into_iter()
            .map(|(e, _)| e)
            .collect()
    }

    /// Marks `e` as a favorite, or no longer (DEV-006).
    pub fn toggle_favorite(&mut self, e: &Entry) -> Result<(), String> {
        let mut all = self.favorite_entries();
        if let Some(k) = all.iter().position(|x| x == e) {
            all.remove(k);
        } else {
            if all.len() >= FAVORITES_MAX {
                return Err(format!("At most {FAVORITES_MAX} favorites"));
            }
            all.push(e.clone());
        }
        let text = entries_to_text(&all.into_iter().map(|e| (e, None)).collect::<Vec<_>>());
        self.set_setting(FAVORITES_SETTING, seized_core::value::Value::Text(text))
    }

    /// Writes the favorites as XML to `file` (DEV-015).
    pub fn export_favorites(&self, file: &std::path::Path) -> Result<(), String> {
        let keys: Vec<String> = self
            .favorite_entries()
            .iter()
            .map(|e| seized_core::tags::symbol_key(&e.library, e.number))
            .collect();
        std::fs::write(file, seized_store::favorites_xml::to_xml(&keys))
            .map_err(|e| format!("{}: {e}", file.display()))
    }

    /// Adds the favorites of XML `file` to these (DEV-015); how many were new.
    pub fn import_favorites(&mut self, file: &std::path::Path) -> Result<usize, String> {
        let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
        let keys = seized_store::favorites_xml::from_xml(&text)
            .map_err(|e| format!("{}: {e}", file.display()))?;
        let mut all = self.favorite_entries();
        let before = all.len();
        for (library, number) in keys
            .iter()
            .filter_map(|k| seized_core::tags::parse_symbol_key(k))
        {
            let e = Entry {
                library: library.to_string(),
                number,
            };
            if !all.contains(&e) && all.len() < FAVORITES_MAX {
                all.push(e);
            }
        }
        let added = all.len() - before;
        let text = entries_to_text(&all.into_iter().map(|e| (e, None)).collect::<Vec<_>>());
        self.set_setting(FAVORITES_SETTING, seized_core::value::Value::Text(text))?;
        Ok(added)
    }

    /// A key on the selected tile `e`, in every folder, Recent included (DEV-006, NEWS-007):
    /// Enter inserts it, F toggles its favorite, T opens its tag assignment, V shows its
    /// variants.
    pub fn tile_key(&mut self, e: &Entry, key: egui::Key) -> Result<(), String> {
        match key {
            egui::Key::Enter => {
                let v = self.insert_center.variant;
                self.insert_from_center(e, v)?;
            }
            egui::Key::F => self.toggle_favorite(e)?,
            egui::Key::T => {
                let d = self.assign_tags_dialog(&e.library, e.number);
                self.dialog = Some(crate::state::Dialog::AssignTags(d));
            }
            egui::Key::V => {
                let open = self.insert_center.expanded.as_ref() != Some(e);
                self.insert_center.expanded = open.then(|| e.clone());
            }
            _ => {}
        }
        Ok(())
    }

    /// Notes an inserted symbol first in the Recent folder, with its variant (DEV-005).
    pub fn remember_inserted(&mut self, library: &str, number: u32, variant: VariantName) {
        let entry = Entry {
            library: library.to_string(),
            number,
        };
        let mut all = self.recent_entries();
        all.retain(|(e, _)| *e != entry);
        all.insert(0, (entry, Some(variant)));
        all.truncate(RECENT_MAX);
        let text = entries_to_text(&all);
        if let Err(e) = self.set_setting(RECENT_SETTING, seized_core::value::Value::Text(text)) {
            self.report_error(format!("The Recent folder could not be kept: {e}"));
        }
    }

    /// What decides the tiles of one listing, read once: the scheme in use, the open page
    /// type's filter, the tags, and the libraries' default variants.
    fn offer(&self) -> Offer {
        let scheme = self.center_scheme();
        let defaults = self
            .session()
            .map(|s| project_symbols::libraries(&s.doc))
            .unwrap_or_default()
            .into_iter()
            .map(|l| (l.name, l.default_variant))
            .collect();
        Offer {
            filter: self.page_filter(&scheme),
            scheme,
            tags: self.tags(),
            defaults,
        }
    }

    /// The project's copy of `e` as a tile in `variant`, else its default variant: the
    /// symbol's own, else its library's, else A (DEV-002); none when the project does not
    /// hold it, it is locked against placing, or the page type's filter leaves it out.
    fn tile(&self, e: &Entry, variant: Option<VariantName>, offer: &Offer) -> Option<Tile> {
        let doc = &self.session()?.doc;
        let symbol = project_symbols::find(doc, &e.library, e.number)?;
        offer.tile(e.clone(), symbol, variant)
    }

    /// The symbols of library `name`, or of every project library.
    fn library_tiles(&self, name: Option<&str>, offer: &Offer) -> Vec<Tile> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        project_symbols::libraries(doc)
            .into_iter()
            .filter(|l| name.is_none_or(|n| n == l.name))
            .flat_map(|l| {
                project_symbols::symbols(doc, l.id)
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|s| {
                        let e = Entry {
                            library: l.name.clone(),
                            number: s.number,
                        };
                        offer.tile(e, s, None)
                    })
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    /// The tiles folder `f` shows (DEV-002): a folder above others shows all beneath it.
    pub fn insert_center_tiles(&self, f: Option<&Folder>) -> Vec<Tile> {
        let offer = self.offer();
        // DEV-016: a scheme can hide symbols in every folder, not in search results.
        if !offer.scheme.show_symbols && !matches!(f, Some(Folder::Search)) {
            return Vec::new();
        }
        match f {
            None
            | Some(
                Folder::Tags
                | Folder::Devices
                | Folder::Macros
                | Folder::MacroKind(_)
                | Folder::MacroDir(..),
            ) => Vec::new(),
            Some(Folder::Recent) => self
                .recent_entries()
                .iter()
                .filter_map(|(e, v)| self.tile(e, *v, &offer))
                .collect(),
            Some(Folder::Favorites) => self
                .favorite_entries()
                .iter()
                .filter_map(|e| self.tile(e, None, &offer))
                .collect(),
            Some(Folder::Symbols) => self.library_tiles(None, &offer),
            Some(Folder::Library(name)) => self.library_tiles(Some(name), &offer),
            Some(Folder::Tag(name)) => offer
                .tags
                .get(name)
                .map(|t| {
                    t.symbols
                        .iter()
                        .filter_map(|k| seized_core::tags::parse_symbol_key(k))
                        .filter_map(|(library, number)| {
                            let e = Entry {
                                library: library.to_string(),
                                number,
                            };
                            self.tile(&e, None, &offer)
                        })
                        .collect()
                })
                .unwrap_or_default(),
            Some(Folder::Search) => self.search_symbols(&self.insert_center.searched),
        }
    }

    /// The symbols a search finds (DEV-010): by name, description, and function definition
    /// with its category and group names (which describe it); default variants only
    /// (DEV-011).
    pub fn search_symbols(&self, text: &str) -> Vec<Tile> {
        let q = Query::parse(text);
        if q.is_empty() {
            return Vec::new();
        }
        let defs = seized_core::function_definitions::library();
        let offer = self.offer();
        let (tags, scheme) = (&offer.tags, &offer.scheme);
        self.library_tiles(None, &offer)
            .into_iter()
            .filter(|t| {
                let key = seized_core::tags::symbol_key(&t.entry.library, t.entry.number);
                let carried = tags.of_object(&key);
                let s = &t.symbol;
                let def = s.function.as_deref().and_then(|k| defs.get(k));
                // DEV-016: a scheme may restrict the properties searched.
                let field = |k: &str| -> Option<String> {
                    match k {
                        "name" => Some(s.name.clone()),
                        "description" => Some(s.description.clone()),
                        "function" => def.map(|d| d.path[4].clone()),
                        "category" => def.map(|d| d.path[2].clone()),
                        _ => def.map(|d| d.path[3].clone()),
                    }
                };
                let fields: Vec<String> = if scheme.restrict {
                    scheme.fields.iter().filter_map(|k| field(k)).collect()
                } else {
                    SEARCH_FIELDS.iter().filter_map(|(k, _)| field(k)).collect()
                };
                q.matches(&fields, &carried)
            })
            .collect()
    }

    /// Runs the Find field's search (DEV-011): Home > Search results.
    pub fn run_insert_center_search(&mut self) {
        let text = self.insert_center.find.trim().to_string();
        if text.is_empty() {
            self.clear_insert_center_search();
            return;
        }
        // DEV-012: the portal is searched too, with the text as typed.
        self.insert_center.portal_hits = if self.insert_center_portal_icon() {
            self.portal_hits(&text).ok()
        } else {
            None
        };
        self.insert_center.searched = text;
        self.insert_center.path = vec![Folder::Search];
        self.insert_center.expanded = None;
    }

    /// Clears the search and its folder (DEV-011).
    pub fn clear_insert_center_search(&mut self) {
        self.insert_center.find.clear();
        self.insert_center.searched.clear();
        self.insert_center.portal_hits = None;
        self.insert_center.path.retain(|f| *f != Folder::Search);
    }

    /// The tile of `t`'s counterpart of the other representation type, shown beside it when
    /// its variants are (FLU-001).
    fn counterpart_tile(&self, t: &Tile, offer: &Offer) -> Option<Tile> {
        let doc = &self.session()?.doc;
        let (library, number) =
            project_symbols::counterpart(doc, &t.entry.library, t.entry.number)?;
        self.tile(&Entry { library, number }, None, offer)
    }

    /// Starts placing `e` in `variant` from the insert center (DEV-009): it stays on the
    /// cursor for repeated placing until cancelled. The page's type chooses between a
    /// single-line symbol and its multi-line twin (FLU-001); chosen where both are shown
    /// side by side, a symbol is placed as it is.
    pub fn insert_from_center(
        &mut self,
        e: &Entry,
        variant: Option<VariantName>,
    ) -> Result<(), String> {
        if !self.insert_center_available() {
            return Err("Open a project page to insert into".into());
        }
        let offer = self.offer();
        let tile = self
            .tile(e, variant, &offer)
            .ok_or_else(|| format!("Symbol {} of {} cannot be placed", e.number, e.library))?;
        let beside = self
            .insert_center
            .expanded
            .as_ref()
            .and_then(|x| self.counterpart_tile(&self.tile(x, None, &offer)?, &offer))
            .is_some_and(|x| x.entry == *e);
        let (library, number) = if beside {
            (e.library.clone(), e.number)
        } else {
            self.symbol_for_open_page(&e.library, e.number)
        };
        self.start_placing(library, number, tile.variant, Vec::new())
    }
}

/// Moves the selection among `tiles` laid out `columns` wide by key (DEV-003).
fn step_selection(
    tiles: &[Tile],
    selected: Option<&Entry>,
    columns: usize,
    key: egui::Key,
) -> Option<usize> {
    if tiles.is_empty() {
        return None;
    }
    let at = selected.and_then(|e| tiles.iter().position(|t| t.entry == *e));
    let last = tiles.len() - 1;
    let k = match (key, at) {
        (_, None) => 0,
        (egui::Key::ArrowRight, Some(k)) => (k + 1).min(last),
        (egui::Key::ArrowLeft, Some(k)) => k.saturating_sub(1),
        (egui::Key::ArrowDown, Some(k)) => (k + columns).min(last),
        (egui::Key::ArrowUp, Some(k)) => k.saturating_sub(columns),
        (egui::Key::Home, _) => 0,
        (egui::Key::End, _) => last,
        (_, Some(k)) => k,
    };
    Some(k)
}

const TILE: f32 = 84.0;

/// The panel.
pub fn show(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    if !state.insert_center_available() {
        ui.weak(i.tr("Open a project page to insert symbols"));
        return;
    }
    // The scheme in use, and the customization dialog (DEV-016).
    ui.horizontal(|ui| {
        let current = state.center_scheme_name();
        let l = ui.label(i.tr("Scheme"));
        let mut chosen = None;
        egui::ComboBox::from_id_salt("insert_center_scheme")
            .selected_text(&current)
            .show_ui(ui, |ui| {
                for name in state.insert_schemes.names() {
                    if ui.selectable_label(name == current, name).clicked() {
                        chosen = Some(name.to_string());
                    }
                }
            })
            .response
            .labelled_by(l.id);
        if let Some(name) = chosen
            && let Err(e) = state.use_center_scheme(&name)
        {
            state.report_error(e);
        }
        if ui
            .small_button("…")
            .on_hover_text(i.tr("Customize the insert center"))
            .clicked()
        {
            state.dialog = Some(crate::state::Dialog::InsertCenterScheme(Box::new(
                SchemeDialog {
                    values: state.center_scheme(),
                    scheme: current,
                    name: String::new(),
                    tab: 0,
                    error: None,
                },
            )));
        }
    });
    // Find, with Enter to search and a clear button (DEV-011).
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Find"));
        let r = ui
            .add(egui::TextEdit::singleline(&mut state.insert_center.find).desired_width(180.0))
            .labelled_by(l.id);
        if std::mem::take(&mut state.insert_center.focus_find) {
            r.request_focus();
        }
        if r.lost_focus() && ui.input(|inp| inp.key_pressed(egui::Key::Enter)) {
            state.run_insert_center_search();
        }
        if r.has_focus() && ui.input(|inp| inp.key_pressed(egui::Key::Escape)) {
            state.clear_insert_center_search();
            r.surrender_focus();
        }
        if !state.insert_center.searched.is_empty()
            && ui
                .small_button("×")
                .on_hover_text(i.tr("Clear the search"))
                .clicked()
        {
            state.clear_insert_center_search();
        }
    });
    breadcrumb(state, ui, &i);
    ui.separator();
    let folder = state.insert_center.folder().cloned();
    match &folder {
        None => {
            let mut home = Folder::HOME.to_vec();
            if !state.insert_center.searched.is_empty() {
                home.push(Folder::Search);
            }
            folder_list(state, ui, &i, &home);
            // DEV-012: the portal, when signed in, shown and not pre-filtered.
            if state.insert_center_portal_icon()
                && folder_row(ui, i.tr("Parts catalog portal")).clicked()
            {
                let text = state.insert_center.searched.clone();
                if let Err(e) = state.open_portal_search(&text) {
                    state.report_error(e);
                }
            }
            return;
        }
        Some(Folder::Symbols) => {
            let libraries: Vec<Folder> = state
                .session()
                .map(|s| project_symbols::libraries(&s.doc))
                .unwrap_or_default()
                .into_iter()
                .map(|l| Folder::Library(l.name))
                .collect();
            folder_list(state, ui, &i, &libraries);
            ui.separator();
        }
        Some(Folder::Tags) => {
            // DEV-007: one folder per tag with its number of objects.
            let all = state.tags();
            if all.all().is_empty() {
                ui.weak(i.tr("No tags yet"));
            }
            for t in all.all() {
                if folder_row(ui, &format!("{} ({})", t.name, t.count())).clicked() {
                    state.insert_center.open(Folder::Tag(t.name.clone()));
                }
            }
            return;
        }
        Some(Folder::Tag(name)) => {
            // The other tags of the objects shown, above their tiles (DEV-007).
            let all = state.tags();
            let mut others: Vec<String> = all
                .get(name)
                .map(|t| {
                    t.symbols
                        .iter()
                        .flat_map(|k| all.of_object(k))
                        .filter(|n| *n != name.as_str())
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            others.sort();
            others.dedup();
            for other in others {
                let count = all.get(&other).map_or(0, |t| t.count());
                if folder_row(ui, &format!("{other} ({count})")).clicked() {
                    state.insert_center.path.pop();
                    state.insert_center.open(Folder::Tag(other));
                }
            }
            ui.separator();
            let tagged = all.get(name).map(|t| t.symbols.clone()).unwrap_or_default();
            devices_folder(state, ui, &i, Some(&tagged));
        }
        // The list takes the whole height; devices have no tiles.
        Some(Folder::Devices) => {
            devices_folder(state, ui, &i, None);
            return;
        }
        Some(Folder::Favorites) => {
            // DEV-015: favorites go to and come from other workstations as XML.
            ui.horizontal(|ui| {
                if ui.small_button(i.tr("Export…")).clicked()
                    && let Some(f) = state.picker.save_file(
                        &state.projects_dir,
                        "favorites.xml",
                        crate::picker::FileKind::Xml,
                    )
                    && let Err(e) = state.export_favorites(&f)
                {
                    state.report_error(e);
                }
                if ui.small_button(i.tr("Import…")).clicked()
                    && let Some(f) = state
                        .picker
                        .open_file(&state.projects_dir, crate::picker::FileKind::Xml)
                {
                    match state.import_favorites(&f) {
                        Ok(n) => state.status = format!("{n} {}", i.tr("favorite(s) added")),
                        Err(e) => state.report_error(e),
                    }
                }
            });
            let parts = state.favorite_parts();
            devices_folder(state, ui, &i, Some(&parts));
        }
        Some(Folder::Macros) => {
            use seized_core::macros::Kind;
            // P3D-044: 3D macros while a layout space is open.
            let mut kinds = vec![Kind::Window, Kind::Symbol];
            if state.mouse_space().is_some() {
                kinds.push(Kind::Layout3d);
            }
            let folders: Vec<Folder> = kinds.into_iter().map(Folder::MacroKind).collect();
            folder_list(state, ui, &i, &folders);
            if ui.small_button(i.tr("Update macro collection")).clicked() {
                state.update_macro_collection();
            }
            return;
        }
        Some(Folder::MacroKind(kind)) => {
            crate::macro_ui::macro_folder(state, ui, &i, *kind, "");
            return;
        }
        // DEV-012: the portal's hits for the search, opening it on them.
        Some(Folder::Search) => {
            if let Some(n) = state.insert_center.portal_hits
                && folder_row(ui, &format!("{} ({n})", i.tr("Parts catalog portal"))).clicked()
            {
                let text = state.insert_center.searched.clone();
                if let Err(e) = state.open_portal_search(&text) {
                    state.report_error(e);
                }
            }
        }
        Some(Folder::MacroDir(kind, dir)) => {
            crate::macro_ui::macro_folder(state, ui, &i, *kind, dir);
            return;
        }
        _ => {}
    }
    let tiles = sorted(
        state.insert_center_tiles(folder.as_ref()),
        state.insert_center.sort,
    );
    if tiles.is_empty()
        && matches!(
            folder,
            Some(Folder::Search | Folder::Recent | Folder::Favorites)
        )
    {
        ui.weak(i.tr("Nothing here"));
    }
    let table_height = (ui.available_height() * 0.35).clamp(80.0, 260.0);
    ui.allocate_ui(
        // Below a list longer than the panel nothing is left.
        egui::vec2(
            ui.available_width(),
            (ui.available_height() - table_height).max(0.0),
        ),
        |ui| {
            tile_grid(state, ui, &tiles);
        },
    );
    if !tiles.is_empty() {
        ui.separator();
        // The table scrolls sideways within the panel instead of widening it.
        egui::ScrollArea::horizontal()
            .id_salt("insert_center_table_scroll")
            .show(ui, |ui| info_table(state, ui, &i, &tiles));
    }
}

/// The customization dialog (DEV-016): the scheme toolbar, and per object type whether it
/// shows, which properties a search looks in, and a filter per page type; true when it
/// closes. OK stores the values in the scheme (unless shipped) and uses it.
pub fn scheme_dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut SchemeDialog,
) -> bool {
    use crate::widgets::{KeyList, SchemeTarget, run_scheme_cmd, scheme_bar};
    use seized_core::scheme::SchemeOrigin;
    if let Some(cmd) = scheme_bar(
        ui,
        i,
        "insert_center_scheme_bar",
        &state.insert_schemes,
        &d.scheme,
    ) {
        let current = d.values.to_values();
        let config_root = state.config.root.clone();
        let result = run_scheme_cmd(
            cmd,
            SchemeTarget {
                set: &mut state.insert_schemes,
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
                d.values = state
                    .insert_schemes
                    .get(&n)
                    .map(|s| CenterScheme::from_values(&s.values))
                    .unwrap_or_default();
                d.scheme = n;
            }
            if let Some(m) = out.status {
                state.status = m;
            }
            if out.changed {
                state.save_user_schemes(&state.insert_schemes)?;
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
    ui.horizontal(|ui| {
        for (k, t) in ["Symbols", "Devices", "Window macros / symbol macros"]
            .iter()
            .enumerate()
        {
            ui.selectable_value(&mut d.tab, k, i.tr(t));
        }
    });
    ui.separator();
    match d.tab {
        0 => {
            ui.checkbox(&mut d.values.show_symbols, i.tr("Show symbols"));
            ui.add_enabled_ui(d.values.show_symbols, |ui| {
                ui.checkbox(
                    &mut d.values.restrict,
                    i.tr("Restrict the properties searched"),
                );
                ui.add_enabled_ui(d.values.restrict, |ui| {
                    let candidates: Vec<(String, String)> = SEARCH_FIELDS
                        .iter()
                        .map(|(k, n)| (k.to_string(), n.to_string()))
                        .collect();
                    KeyList {
                        id_salt: "insert_center_fields",
                        candidates: &candidates,
                        fixed: &[],
                        editable: true,
                    }
                    .show(ui, i, &mut d.values.fields);
                });
                ui.separator();
                ui.strong(i.tr("Filter per page type"));
                ui.weak(i.tr("Symbol libraries and tags, separated by commas; empty: all"));
                egui::Grid::new("insert_center_filters")
                    .num_columns(3)
                    .striped(true)
                    .show(ui, |ui| {
                        ui.label("");
                        ui.strong(i.tr("Symbol libraries"));
                        ui.strong(i.tr("Tags"));
                        ui.end_row();
                        for t in seized_core::PageType::ALL {
                            let f = d.values.filters.entry(t.key().to_string()).or_default();
                            let mut libraries = f.libraries.join(", ");
                            let mut tags = f.tags.join(", ");
                            let l = ui.label(i.tr(t.label()));
                            let split = |s: &str| -> Vec<String> {
                                s.split(',')
                                    .map(str::trim)
                                    .filter(|x| !x.is_empty())
                                    .map(str::to_string)
                                    .collect()
                            };
                            if ui
                                .text_edit_singleline(&mut libraries)
                                .labelled_by(l.id)
                                .changed()
                            {
                                f.libraries = split(&libraries);
                            }
                            if ui
                                .text_edit_singleline(&mut tags)
                                .labelled_by(l.id)
                                .changed()
                            {
                                f.tags = split(&tags);
                            }
                            ui.end_row();
                        }
                    });
                d.values
                    .filters
                    .retain(|_, f| *f != SymbolFilter::default());
            });
        }
        1 => {
            ui.weak(i.tr("Devices follow the pre-filter of parts management"));
            ui.checkbox(
                &mut d.values.show_portal,
                i.tr("Show the parts catalog portal"),
            );
        }
        _ => {
            ui.weak(i.tr("Macros arrive with the macro collection"));
        }
    }
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            let editable = state
                .insert_schemes
                .get(&d.scheme)
                .is_some_and(|s| !s.origin.read_only());
            let result = (|| -> Result<(), String> {
                if editable {
                    state
                        .insert_schemes
                        .save(&d.scheme, d.values.to_values())
                        .map_err(|e| e.to_string())?;
                    state.save_user_schemes(&state.insert_schemes)?;
                } else if d.values
                    != state
                        .insert_schemes
                        .get(&d.scheme)
                        .map(|s| CenterScheme::from_values(&s.values))
                        .unwrap_or_default()
                {
                    return Err(i
                        .tr("The shipped scheme cannot change: give the new one a name and choose New")
                        .to_string());
                }
                state.use_center_scheme(&d.scheme)
            })();
            match result {
                Ok(()) => true,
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

/// The information table below the tiles (DEV-004): one row per tile, sorted by a
/// double-clicked header (the tiles follow); a row selects its tile, a double-click on it
/// inserts.
fn info_table(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, tiles: &[Tile]) {
    const ID: &str = "insert_center_table";
    let titles: Vec<String> = COLUMNS.iter().map(|t| i.tr(t).to_string()).collect();
    let mut memory = state.table_memory(ID);
    let selected = state
        .insert_center
        .selected
        .as_ref()
        .and_then(|e| tiles.iter().position(|t| t.entry == *e));
    let mut picked = None;
    let mut insert = None;
    let out = crate::table::show(
        ui,
        i,
        ID,
        &titles,
        state.insert_center.sort,
        &mut memory,
        tiles.len(),
        selected,
        crate::table::Features::default(),
        |ui, r, k| {
            let t = &tiles[r];
            let resp = ui.selectable_label(selected == Some(r), cell(t, k));
            if resp.clicked() {
                picked = Some(r);
            }
            if resp.double_clicked() {
                insert = Some(r);
            }
        },
    );
    if let Some(sort) = out.sort_changed {
        state.insert_center.sort = sort;
    }
    if out.memory_changed {
        state.set_table_memory(ID, memory);
    }
    if let Some(r) = picked.or(out.cursor_row) {
        state.insert_center.selected = Some(tiles[r].entry.clone());
        state.insert_center.variant = None;
    }
    if let Some(r) = insert
        && let Err(e) = state.insert_from_center(&tiles[r].entry, None)
    {
        state.status = e;
    }
}

/// Home, up, and the folders of the path, each a step back (DEV-002).
fn breadcrumb(state: &mut AppState, ui: &mut egui::Ui, i: &I18n) {
    ui.horizontal_wrapped(|ui| {
        if ui.small_button(i.tr("Home")).clicked() {
            state.insert_center.home();
        }
        if ui
            .add_enabled(
                !state.insert_center.path.is_empty(),
                egui::Button::new(i.tr("Up")).small(),
            )
            .on_hover_text(i.tr("One level up"))
            .clicked()
        {
            state.insert_center.up();
        }
        let path = state.insert_center.path.clone();
        for (k, f) in path.iter().enumerate() {
            ui.label("›");
            let title = i.tr(&f.title()).to_string();
            if ui.link(title).clicked() {
                state.insert_center.path.truncate(k + 1);
                state.insert_center.expanded = None;
            }
        }
    });
}

/// A folder to open: its icon and name (ADR-0041); the response of the name.
pub(crate) fn folder_row(ui: &mut egui::Ui, name: &str) -> egui::Response {
    ui.horizontal(|ui| {
        crate::icons::badge(ui, crate::icons::ui::FOLDER, "Folder");
        ui.selectable_label(false, name)
    })
    .inner
}

/// Folders to open, as buttons.
fn folder_list(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, folders: &[Folder]) {
    for f in folders {
        if folder_row(ui, i.tr(&f.title())).clicked() {
            state.insert_center.open(f.clone());
        }
    }
}

/// The tiles, wrapped to the panel's width; the expanded tile's variants after it.
fn tile_grid(state: &mut AppState, ui: &mut egui::Ui, tiles: &[Tile]) {
    let columns = ((ui.available_width() / (TILE + 6.0)).floor() as usize).max(1);
    // Keys act on the tiles while no text field has the focus (DEV-003).
    let typing = ui.ctx().memory(|m| m.focused().is_some());
    if !typing {
        for key in [
            egui::Key::ArrowLeft,
            egui::Key::ArrowRight,
            egui::Key::ArrowUp,
            egui::Key::ArrowDown,
            egui::Key::Home,
            egui::Key::End,
        ] {
            if ui.input(|inp| inp.key_pressed(key))
                && let Some(k) =
                    step_selection(tiles, state.insert_center.selected.as_ref(), columns, key)
            {
                state.insert_center.selected = Some(tiles[k].entry.clone());
                state.insert_center.variant = None;
            }
        }
        let chosen = state.insert_center.selected.clone();
        if let Some(e) = chosen.filter(|e| tiles.iter().any(|t| t.entry == *e)) {
            for key in [egui::Key::Enter, egui::Key::F, egui::Key::T, egui::Key::V] {
                if ui.input(|inp| inp.key_pressed(key))
                    && let Err(err) = state.tile_key(&e, key)
                {
                    state.status = err;
                }
            }
        }
    }
    let marks = Marks {
        favorites: state.favorite_entries(),
        tags: state.tags(),
    };
    egui::ScrollArea::vertical()
        .id_salt("insert_center_tiles")
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for t in tiles {
                    tile_ui(state, ui, &marks, t, None);
                    if state.insert_center.expanded.as_ref() == Some(&t.entry) {
                        for v in t
                            .symbol
                            .variants
                            .keys()
                            .copied()
                            .filter(|v| *v != t.variant)
                        {
                            tile_ui(state, ui, &marks, t, Some(v));
                        }
                        if let Some(twin) = state.counterpart_tile(t, &state.offer()) {
                            tile_ui(state, ui, &marks, &twin, None);
                        }
                    }
                }
            });
        });
}

/// What the tiles of a frame mark: favorites and tagged symbols, read once (they are
/// settings text, not worth parsing per tile).
struct Marks {
    favorites: Vec<Entry>,
    tags: seized_core::tags::Tags,
}

/// One tile: the drawing, the name, the favorite star and the variant badge (DEV-002); a
/// variant tile (`shown`) names its variant.
fn tile_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    marks: &Marks,
    t: &Tile,
    shown: Option<VariantName>,
) {
    let variant = shown.unwrap_or(t.variant);
    let selected = state.insert_center.selected.as_ref() == Some(&t.entry)
        && state.insert_center.variant.unwrap_or(t.variant) == variant;
    let favorite = marks.favorites.contains(&t.entry);
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(TILE, TILE + 16.0), egui::Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    let visuals = ui.visuals();
    let stroke = if selected {
        visuals.selection.stroke
    } else {
        visuals.widgets.noninteractive.bg_stroke
    };
    painter.rect_stroke(rect, 3.0, stroke, egui::StrokeKind::Inside);
    let drawing = egui::Rect::from_min_size(
        rect.min + egui::vec2(8.0, 8.0),
        egui::vec2(TILE - 16.0, TILE - 16.0),
    );
    if let Some(v) = t.symbol.variants.get(&variant) {
        crate::symbol_select_ui::paint_variant(ui, &painter, drawing, v);
    }
    let name = match shown {
        Some(v) => v.label().to_string(),
        None => t.symbol.name.clone(),
    };
    painter.text(
        egui::pos2(rect.center().x, rect.bottom() - 4.0),
        egui::Align2::CENTER_BOTTOM,
        name,
        egui::FontId::proportional(11.0),
        visuals.text_color(),
    );
    // The star toggles the favorite; the badge shows the variants.
    let star = egui::Rect::from_min_size(
        rect.right_top() + egui::vec2(-16.0, 2.0),
        egui::vec2(14.0, 14.0),
    );
    let key = if favorite {
        crate::icons::ui::FAVORITE
    } else {
        crate::icons::ui::FAVORITE_OFF
    };
    if let Some(img) = crate::icons::image(ui.ctx(), key, star.height(), visuals.warn_fg_color) {
        img.paint_at(ui, star);
    }
    // The tag marker opens the Assign tags dialog; filled when tagged (DEV-007).
    let tagged = !marks
        .tags
        .of_object(&seized_core::tags::symbol_key(
            &t.entry.library,
            t.entry.number,
        ))
        .is_empty();
    let tag = egui::Rect::from_min_size(
        rect.right_top() + egui::vec2(-16.0, 18.0),
        egui::vec2(14.0, 14.0),
    );
    if shown.is_none() {
        painter.text(
            tag.center(),
            egui::Align2::CENTER_CENTER,
            "#",
            egui::FontId::proportional(12.0),
            if tagged {
                visuals.strong_text_color()
            } else {
                visuals.weak_text_color()
            },
        );
    }
    let count = t.symbol.variants.len();
    let badge = egui::Rect::from_min_size(
        rect.left_top() + egui::vec2(2.0, 2.0),
        egui::vec2(16.0, 14.0),
    );
    if shown.is_none() && count > 1 {
        painter.text(
            badge.center(),
            egui::Align2::CENTER_CENTER,
            count.to_string(),
            egui::FontId::proportional(10.0),
            visuals.weak_text_color(),
        );
    }
    let resp = resp.on_hover_text(format!(
        "{} {}: {}\n{}",
        t.entry.library, t.entry.number, t.symbol.name, t.symbol.description
    ));
    if resp.clicked() {
        let at = resp.interact_pointer_pos();
        if at.is_some_and(|p| star.contains(p)) && shown.is_none() {
            if let Err(e) = state.toggle_favorite(&t.entry) {
                state.status = e;
            }
        } else if at.is_some_and(|p| tag.contains(p)) && shown.is_none() {
            let d = state.assign_tags_dialog(&t.entry.library, t.entry.number);
            state.dialog = Some(crate::state::Dialog::AssignTags(d));
        } else if at.is_some_and(|p| badge.contains(p)) && shown.is_none() && count > 1 {
            let open = state.insert_center.expanded.as_ref() != Some(&t.entry);
            state.insert_center.expanded = open.then(|| t.entry.clone());
        } else {
            state.insert_center.selected = Some(t.entry.clone());
            state.insert_center.variant = shown;
        }
    }
    // Double-click, or a drag into the editor, starts placing it (DEV-009).
    if resp.double_clicked() || resp.drag_started() {
        state.insert_center.selected = Some(t.entry.clone());
        state.insert_center.variant = shown;
        if let Err(e) = state.insert_from_center(&t.entry, Some(variant)) {
            state.status = e;
        }
    }
}

/// The Devices folder (FUN-027): the parts of the parts database with function templates, or
/// with a schematic macro when macros are considered, accessories left out, the parts
/// pre-filter and Find applied; double-click inserts the part's device. With `only`, the devices of these keys, as a tag's or the Favorites folder
/// shows them beside its symbols (DEV-006, DEV-007).
fn devices_folder(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    only: Option<&std::collections::BTreeSet<String>>,
) {
    if only.is_some_and(|keys| {
        !keys
            .iter()
            .any(|k| seized_core::tags::parse_part_key(k).is_some())
    }) {
        return;
    }
    if state.parts_database().is_err() {
        ui.weak(i.tr("Choose a parts database first (Parts database…)"));
        return;
    }
    let fmt = state.display_format();
    let prefilter = {
        let name = state
            .settings
            .text(crate::parts_editor::PREFILTER_SETTING)
            .to_string();
        state
            .parts_filter
            .schemes
            .get(&name)
            .and_then(|s| seized_core::filter::Filter::from_values(&s.values).ok())
    };
    let needle = state.insert_center.find.trim().to_lowercase();
    let consider = state
        .settings
        .bool(crate::device_insert_ui::CONSIDER_MACRO_SETTING);
    let Some(db) = state.parts.as_ref() else {
        return;
    };
    let doc = &db.session.doc;
    let mut devices: Vec<(String, String, String)> = seized_core::parts::parts(doc)
        .filter(|p| !seized_core::part_structure::is_accessory(p))
        // PART-026: supplemental parts are never inserted on their own.
        .filter(|p| !seized_core::parts::is_supplemental(p))
        .filter(|p| {
            !seized_core::function_template::templates(doc, p.id).is_empty()
                || (consider && state.macro_of_part(p).is_some_and(|(f, _)| f.is_file()))
        })
        .filter(|p| prefilter.as_ref().is_none_or(|f| f.matches(p, &fmt)))
        .filter(|p| {
            only.is_none_or(|keys| {
                let part = seized_core::parts::Part(p);
                keys.contains(&seized_core::tags::part_key(part.number(), part.variant()))
            })
        })
        .map(|p| {
            let part = seized_core::parts::Part(p);
            let text = [
                p.text("part.type_number").to_string(),
                p.get("part.description")
                    .map(|v| v.display(&fmt))
                    .unwrap_or_default(),
            ]
            .join("  ");
            (part.number().to_string(), part.variant().to_string(), text)
        })
        .filter(|(n, _, t)| {
            needle.is_empty()
                || n.to_lowercase().contains(&needle)
                || t.to_lowercase().contains(&needle)
        })
        .collect();
    devices.sort();
    if devices.is_empty() && only.is_none() {
        ui.weak(i.tr("No part with function templates"));
    }
    let tags = state.tags();
    let favorites = state.favorite_parts();
    let mut chosen = None;
    let mut favorite = None;
    let mut tag = None;
    // The preview keeps its height, chosen or not: a list moving at the first click would put
    // another device under the second click of a double-click. Beside a folder's symbols the
    // list has half the height and no preview.
    let height = ui.available_height();
    let list_height = if only.is_none() {
        height - (height * 0.35).clamp(0.0, 220.0)
    } else {
        height * 0.5
    };
    egui::ScrollArea::vertical()
        .id_salt("insert_center_devices")
        .auto_shrink(only.is_some())
        .max_height(list_height.max(0.0))
        .show(ui, |ui| {
            for (n, v, t) in &devices {
                let label = if v.is_empty() {
                    format!("{n}  {t}")
                } else {
                    format!("{n} ({v})  {t}")
                };
                let key = seized_core::tags::part_key(n, v);
                let device = Some((n.clone(), v.clone()));
                let r = ui
                    .horizontal(|ui| {
                        let is_favorite = favorites.contains(&key);
                        if ui
                            .selectable_label(is_favorite, if is_favorite { "★" } else { "☆" })
                            .on_hover_text(i.tr("Favorite"))
                            .clicked()
                        {
                            favorite = Some(key.clone());
                        }
                        if ui
                            .selectable_label(!tags.of_object(&key).is_empty(), "#")
                            .on_hover_text(i.tr("Assign tags"))
                            .clicked()
                        {
                            tag = Some((key.clone(), label.clone()));
                        }
                        ui.selectable_label(state.insert_center.device == device, label)
                            .interact(egui::Sense::drag())
                            .on_hover_text(i.tr("Double-click inserts the device"))
                    })
                    .inner;
                // UI-022: dragged onto a page, the device is inserted there.
                crate::device_insert_ui::drag_part(ui, &r, n, v);
                if r.clicked() {
                    state.insert_center.device = device;
                }
                if r.double_clicked() {
                    chosen = Some((n.clone(), v.clone()));
                }
            }
        });
    if let Some(key) = favorite
        && let Err(e) = state.toggle_favorite_part(&key)
    {
        state.status = e;
    }
    if let Some((key, label)) = tag {
        let d = state.assign_tags_to(key, label);
        state.dialog = Some(crate::state::Dialog::AssignTags(d));
    }
    if only.is_none() {
        ui.separator();
        device_preview(state, ui, i);
    }
    if let Some((n, v)) = chosen
        && let Err(e) = state.insert_device(&n, &v)
    {
        state.status = e;
    }
}

/// What inserting the chosen part puts on the cursor (NEWS-007), below the list; read again
/// when the project changed, since the next device gets another DT.
fn device_preview(state: &mut AppState, ui: &mut egui::Ui, i: &I18n) {
    let Some(part) = state.insert_center.device.clone() else {
        ui.weak(i.tr("Click a device to see what will be inserted"));
        return;
    };
    let revision = state.session().map_or(0, |s| s.doc.revision());
    let held = state
        .insert_center
        .device_preview
        .take()
        .filter(|h| h.part == part && h.revision == revision)
        .unwrap_or_else(|| HeldPreview {
            preview: state.device_preview(&part.0, &part.1),
            part,
            revision,
        });
    if let Some(p) = &held.preview {
        egui::ScrollArea::vertical()
            .id_salt("insert_center_device_preview")
            .show(ui, |ui| {
                crate::device_insert_ui::device_preview_ui(state, ui, i, p);
            });
    }
    state.insert_center.device_preview = Some(held);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_geom::pt;

    fn with_page() -> (tempfile::TempDir, crate::actions::tests::Checked) {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        (tmp, s)
    }

    #[test]
    fn folders_tiles_and_search() {
        // DEV-001: the start view's folders; DEV-002: Symbols shows every library's
        // symbols, a library its own; DEV-010/011: Find shows Home > Search results.
        let (_tmp, mut s) = with_page();
        assert!(s.insert_center_available());
        let all = s.insert_center_tiles(Some(&Folder::Symbols));
        let iec = s.insert_center_tiles(Some(&Folder::Library("IEC_Symbol".into())));
        let special = s.insert_center_tiles(Some(&Folder::Library("Special".into())));
        assert!(!iec.is_empty());
        assert_eq!(
            special.len(),
            27,
            "the connection symbols (CON-002), the definition points (CON-011, CON-049), the interruption points (CON-016, CON-038), the bundle connection points (FLU-007), the net definition point (CON-047), the piping definition point (PRE-046), the junctions, arrows, gap and interruption of pipings (PRE-042, PRE-050, PRE-051), and the partial routing paths (CAB-047); not the relevance markers, which are for forms only (PRE-007)"
        );
        let single = s.insert_center_tiles(Some(&Folder::Library(
            seized_core::symbol_starter::SINGLE_LINE_NAME.into(),
        )));
        assert_eq!(
            all.len(),
            iec.len() + single.len() + special.len(),
            "the delivered libraries"
        );
        assert!(s.insert_center_tiles(None).is_empty(), "Home shows folders");
        let numbers = |s: &crate::state::AppState, q: &str| -> Vec<u32> {
            s.search_symbols(q).iter().map(|t| t.entry.number).collect()
        };
        assert_eq!(numbers(&s, "pick-up"), [2], "the description");
        assert_eq!(numbers(&s, "delay -pick-up"), [3]);
        let motors = numbers(&s, "motor");
        assert!(motors.contains(&19) && motors.contains(&20), "{motors:?}");
        let either = numbers(&s, "pick-up | drop-out");
        assert_eq!(either, [2, 3]);
        s.insert_center.find = "pick-up".into();
        s.run_insert_center_search();
        assert_eq!(s.insert_center.path, [Folder::Search]);
        assert_eq!(s.insert_center_tiles(s.insert_center.folder()).len(), 1);
        // Home keeps the search; clearing removes it.
        s.insert_center.home();
        assert_eq!(s.insert_center.searched, "pick-up");
        s.clear_insert_center_search();
        assert!(s.insert_center.searched.is_empty());
    }

    #[test]
    fn recent_keeps_twenty_newest_first_with_their_variant() {
        // DEV-005 acceptance: 21 distinct objects; Recent lists the latest 20 in reverse
        // insertion order, each with the variant used last.
        let (_tmp, mut s) = with_page();
        for n in 1..=21 {
            s.remember_inserted("IEC_Symbol", n, VariantName::B);
        }
        let recent = s.recent_entries();
        assert_eq!(recent.len(), RECENT_MAX);
        assert_eq!(recent[0].0.number, 21);
        assert_eq!(recent[19].0.number, 2);
        assert_eq!(recent[0].1, Some(VariantName::B));
        s.remember_inserted("IEC_Symbol", 5, VariantName::C);
        let recent = s.recent_entries();
        assert_eq!(
            (recent[0].0.number, recent[0].1),
            (5, Some(VariantName::C)),
            "moved to the front"
        );
        assert_eq!(recent.len(), RECENT_MAX);
        let tiles = s.insert_center_tiles(Some(&Folder::Recent));
        assert_eq!(tiles[0].variant, VariantName::C);
        // NEWS-007 AC: T on a Recent tile opens its tag assignment; F marks it a favorite.
        s.tile_key(&tiles[0].entry, egui::Key::T).unwrap();
        assert!(matches!(
            s.dialog,
            Some(crate::state::Dialog::AssignTags(_))
        ));
        s.dialog = None;
        s.tile_key(&tiles[0].entry, egui::Key::F).unwrap();
        assert!(s.favorite_entries().contains(&tiles[0].entry));
    }

    #[test]
    fn placing_from_the_center_fills_recent_and_favorites_persist() {
        // DEV-009: inserting starts placing; the placement goes into Recent. DEV-006: a
        // favorite is a user setting, so it outlives the project.
        let (tmp, mut s) = with_page();
        let page = s.open_pages()[0];
        let coil = Entry {
            library: "IEC_Symbol".into(),
            number: 1,
        };
        s.insert_from_center(&coil, None).unwrap();
        assert!(matches!(
            s.tools.active,
            crate::tools::Tool::PlaceSymbol { .. }
        ));
        s.pick_point(page, pt(100.0, 200.0), false).unwrap();
        assert_eq!(s.recent_entries()[0].0, coil);
        s.toggle_favorite(&coil).unwrap();
        assert!(s.favorite_entries().contains(&coil));
        // Another project: still a favorite.
        s.create_project(tmp.path(), "Q").unwrap();
        assert!(s.favorite_entries().contains(&coil));
        s.toggle_favorite(&coil).unwrap();
        assert!(!s.favorite_entries().contains(&coil));
    }

    #[test]
    fn arrows_move_the_selection_by_tile_and_row() {
        // DEV-003: arrow keys to the neighbouring tile, Home and End to the first and last.
        let (_tmp, s) = with_page();
        let tiles = s.insert_center_tiles(Some(&Folder::Symbols));
        let at = |k: usize| Some(&tiles[k].entry);
        assert_eq!(
            step_selection(&tiles, None, 3, egui::Key::ArrowRight),
            Some(0)
        );
        assert_eq!(
            step_selection(&tiles, at(0), 3, egui::Key::ArrowRight),
            Some(1)
        );
        assert_eq!(
            step_selection(&tiles, at(1), 3, egui::Key::ArrowDown),
            Some(4)
        );
        assert_eq!(
            step_selection(&tiles, at(4), 3, egui::Key::ArrowUp),
            Some(1)
        );
        assert_eq!(
            step_selection(&tiles, at(0), 3, egui::Key::ArrowLeft),
            Some(0)
        );
        assert_eq!(
            step_selection(&tiles, at(2), 3, egui::Key::End),
            Some(tiles.len() - 1)
        );
        assert_eq!(step_selection(&tiles, at(5), 3, egui::Key::Home), Some(0));
    }

    #[test]
    fn stored_entries_survive_odd_library_names() {
        let e = Entry {
            library: "A:B c".into(),
            number: 7,
        };
        let text = entries_to_text(&[(e.clone(), Some(VariantName::D)), (e.clone(), None)]);
        assert_eq!(
            entries_from_text(&text),
            [(e.clone(), Some(VariantName::D)), (e, None)]
        );
    }

    #[test]
    fn tagged_symbols_show_in_tag_folders_and_searches() {
        // DEV-007 acceptance: a motor symbol tagged "Motor": Home > Tags holds "Motor" with
        // it, and searching t:Motor finds it.
        let (_tmp, mut s) = with_page();
        let mut d = s.assign_tags_dialog("IEC_Symbol", 19);
        d.assigned = vec!["Motor".into()];
        s.apply_assigned_tags(&d).unwrap();
        let tiles = s.insert_center_tiles(Some(&Folder::Tag("Motor".into())));
        assert_eq!(
            tiles.iter().map(|t| t.entry.number).collect::<Vec<_>>(),
            [19]
        );
        let found = s.search_symbols("t:Motor");
        assert_eq!(
            found.iter().map(|t| t.entry.number).collect::<Vec<_>>(),
            [19]
        );
        assert!(s.search_symbols("t:Pump").is_empty());
    }

    #[test]
    fn the_table_sorts_and_the_tiles_follow() {
        // DEV-004 acceptance (for symbols): sorting by a column reorders rows and tiles
        // alike; the original order comes back.
        let (_tmp, s) = with_page();
        let tiles = s.insert_center_tiles(Some(&Folder::Symbols));
        let numbers = |t: &[Tile]| t.iter().map(|x| x.entry.number).collect::<Vec<_>>();
        // Both delivered libraries number from 1: equal numbers follow each other.
        let down = sorted(tiles.clone(), Some((0, true)));
        assert!(numbers(&down).windows(2).all(|w| w[0] >= w[1]));
        let by_name = sorted(tiles.clone(), Some((1, false)));
        assert!(
            by_name
                .windows(2)
                .all(|w| w[0].symbol.name.to_lowercase() <= w[1].symbol.name.to_lowercase())
        );
        assert_eq!(numbers(&sorted(tiles.clone(), None)), numbers(&tiles));
        assert_eq!(cell(&tiles[0], 3), "IEC_Symbol");
    }

    #[test]
    fn a_library_added_to_the_project_appears_at_once() {
        // DEV-014 acceptance: the insert center reads the project's libraries each time,
        // so a library added in the settings shows without a restart.
        let (tmp, mut s) = with_page();
        let symbols = tmp.path().join("symbols");
        s.set_setting(
            "user.symbols_dir",
            seized_core::value::Value::Text(symbols.display().to_string()),
        )
        .unwrap();
        let mut other = seized_core::symbol_starter::library();
        other.name = "Other".into();
        seized_store::symbol_store::write(&symbols, &other).unwrap();
        let before = s.insert_center_tiles(Some(&Folder::Symbols)).len();
        let starter = other.symbols.len();
        let mut d = s.symbol_libraries_dialog().unwrap();
        d.rows.push(crate::symbol_libraries_ui::Row {
            id: None,
            name: "Other".into(),
            loaded: None,
            prefix: "O".into(),
            default_variant: None,
            synchronize: true,
        });
        s.apply_symbol_libraries(&d).unwrap();
        assert_eq!(
            s.insert_center_tiles(Some(&Folder::Symbols)).len(),
            before + starter
        );
        assert!(
            !s.insert_center_tiles(Some(&Folder::Library("Other".into())))
                .is_empty()
        );
    }

    #[test]
    fn favorites_go_out_and_come_back_as_xml() {
        // DEV-015: export the favorites, import them on another profile.
        let (tmp, mut s) = with_page();
        let coil = Entry {
            library: "IEC_Symbol".into(),
            number: 1,
        };
        s.toggle_favorite(&coil).unwrap();
        let file = tmp.path().join("favorites.xml");
        s.export_favorites(&file).unwrap();
        s.toggle_favorite(&coil).unwrap();
        assert!(s.favorite_entries().is_empty());
        assert_eq!(s.import_favorites(&file).unwrap(), 1);
        assert_eq!(s.favorite_entries(), [coil]);
        assert_eq!(s.import_favorites(&file).unwrap(), 0, "no doubles");
    }

    #[test]
    fn a_scheme_filters_by_page_type_hides_symbols_and_restricts_search() {
        // DEV-016 acceptance (for symbols): a filter on the open page type takes the hits of
        // other libraries away; hiding symbols empties the folders, not the search; a
        // restricted search looks only in its properties.
        let (_tmp, mut s) = with_page();
        let before = s.search_symbols("motor").len();
        assert!(before > 0);
        let mut filtered = CenterScheme::default();
        filtered.filters.insert(
            seized_core::PageType::SchematicMultiLine.key().to_string(),
            SymbolFilter {
                libraries: vec!["Other".into()],
                tags: Vec::new(),
            },
        );
        s.insert_schemes
            .create(
                "P&I only",
                "",
                seized_core::scheme::SchemeOrigin::User,
                filtered.to_values(),
            )
            .unwrap();
        s.use_center_scheme("P&I only").unwrap();
        assert!(
            s.search_symbols("motor").is_empty(),
            "IEC_Symbol is filtered out"
        );
        assert!(s.insert_center_tiles(Some(&Folder::Symbols)).is_empty());
        let hidden = CenterScheme {
            show_symbols: false,
            ..CenterScheme::default()
        };
        s.insert_schemes
            .create(
                "No symbols",
                "",
                seized_core::scheme::SchemeOrigin::User,
                hidden.to_values(),
            )
            .unwrap();
        s.use_center_scheme("No symbols").unwrap();
        assert!(s.insert_center_tiles(Some(&Folder::Symbols)).is_empty());
        assert_eq!(
            s.search_symbols("motor").len(),
            before,
            "search is not hidden"
        );
        let names_only = CenterScheme {
            restrict: true,
            fields: vec!["name".into()],
            ..CenterScheme::default()
        };
        s.insert_schemes
            .create(
                "Names",
                "",
                seized_core::scheme::SchemeOrigin::User,
                names_only.to_values(),
            )
            .unwrap();
        s.use_center_scheme("Names").unwrap();
        assert!(
            s.search_symbols("pick-up").is_empty(),
            "the description is not searched"
        );
        assert!(!s.search_symbols("K").is_empty());
        assert_eq!(
            CenterScheme::from_values(&names_only.to_values()),
            names_only
        );
        assert!(s.use_center_scheme("Missing").is_err());
    }

    #[test]
    fn every_folder_shows_in_a_low_panel() {
        // A long list of devices or tags left less than nothing for the tiles below it.
        let (_tmp, mut s) = with_page();
        let mut tags = s.tags();
        for n in 0..40 {
            let name = format!("t{n}");
            tags.create(&name, 0, "").unwrap();
            tags.assign(
                &name,
                &seized_core::tags::symbol_key("IEC_Symbol", 1),
                0,
                "",
            )
            .unwrap();
        }
        s.store_tags(&tags).unwrap();
        let mut folders: Vec<Option<Folder>> = vec![None];
        folders.extend(Folder::HOME.into_iter().map(Some));
        folders.push(Some(Folder::Tag("t1".into())));
        for f in folders {
            s.insert_center.path = f.into_iter().collect();
            let ctx = egui::Context::default();
            for _ in 0..2 {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(300.0, 200.0),
                    )),
                    ..Default::default()
                };
                let mut out = ctx.run_ui(input, |ui| show(&mut s, ui));
                out.textures_delta.clear();
            }
        }
    }
}
