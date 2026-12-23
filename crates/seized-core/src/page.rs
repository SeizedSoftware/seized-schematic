//! Pages (T1.15; spec PAGE-002, PAGE-003, PAGE-004, PAGE-006, PAGE-009).
//!
//! A page is an [`Object`] of class `page` whose parent is the project object. This module
//! holds the page-specific rules: page types, naming, full names, ordering and uniqueness,
//! and builds the [`Change`] lists that create, rename and delete pages.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use crate::command::{Change, Edit};
use crate::identifier::{Block, BlockState, IdentifierError, PAGE_BLOCKS, Syntax};
use crate::identifier_db::{self, IdentifierOrder, Placement};
use crate::object::{Document, Object, ObjectId};
use crate::props::class;
use crate::units::{Quantity, UnitGroup};
use crate::value::{Lang, MlText, Value};

/// Maximum length of the page name (main part).
/// Project setting (UI-037): the page tree shows the substructures of an identifier as
/// levels of their own.
pub const DETACHED_SUBSTRUCTURES_SETTING: &str = "project.display.pages_tree.detached";

pub const MAX_PAGE_NAME: usize = 32;
/// Maximum length of the subpage part.
pub const MAX_SUBPAGE: usize = 16;

/// The kind of a page. It decides which editing rules and reports apply (PAGE-003).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PageType {
    SchematicMultiLine,
    SchematicSingleLine,
    Overview,
    Graphics,
    PanelLayout,
    FluidSchematic,
    ProcessInstrumentation,
    /// A title page or cover sheet (PAGE-003): graphical, drawn by hand, showing project
    /// data through its plot frame or placed texts.
    TitlePage,
    Report,
    External,
    /// Topology (CAB-040, ADR-0110): routing networks; placed functions are topology
    /// functions; nothing autoconnects.
    Topology,
    /// Function overview (fluid power) (FLU-015): simplified fluid functions with
    /// cross-references into the fluid power schematic.
    FluidFunctionOverview,
    /// Graphical pre-planning (PRE-022, ADR-0113): segment boxes; nothing autoconnects.
    PrePlanning,
}

impl PageType {
    pub const ALL: [PageType; 13] = [
        PageType::SchematicMultiLine,
        PageType::SchematicSingleLine,
        PageType::Overview,
        PageType::Graphics,
        PageType::PanelLayout,
        PageType::FluidSchematic,
        PageType::ProcessInstrumentation,
        PageType::TitlePage,
        PageType::Report,
        PageType::External,
        PageType::Topology,
        PageType::FluidFunctionOverview,
        PageType::PrePlanning,
    ];

    pub fn label(self) -> &'static str {
        match self {
            PageType::SchematicMultiLine => "Schematic multi-line",
            PageType::SchematicSingleLine => "Schematic single-line",
            PageType::Overview => "Overview",
            PageType::Graphics => "Graphics",
            PageType::PanelLayout => "Panel layout",
            PageType::FluidSchematic => "Fluid power schematic",
            PageType::ProcessInstrumentation => "P&ID",
            PageType::TitlePage => "Title page / cover sheet",
            PageType::Report => "Report",
            PageType::External => "External document",
            PageType::Topology => "Topology",
            PageType::FluidFunctionOverview => "Function overview (fluid power)",
            PageType::PrePlanning => "Pre-planning",
        }
    }

    /// Stable machine key (stored in the `page_type` property and used in action arguments).
    pub fn key(self) -> &'static str {
        match self {
            PageType::SchematicMultiLine => "schematic",
            PageType::SchematicSingleLine => "single_line",
            PageType::Overview => "overview",
            PageType::Graphics => "graphics",
            PageType::PanelLayout => "panel_layout",
            PageType::FluidSchematic => "fluid",
            PageType::ProcessInstrumentation => "pid",
            PageType::TitlePage => "title_page",
            PageType::Report => "report",
            PageType::External => "external",
            PageType::Topology => "topology",
            PageType::FluidFunctionOverview => "fluid_overview",
            PageType::PrePlanning => "pre_planning",
        }
    }

    pub fn from_key(key: &str) -> Option<PageType> {
        PageType::ALL.into_iter().find(|t| t.key() == key)
    }

    /// Short tag shown in the page navigator.
    pub fn short(self) -> &'static str {
        match self {
            PageType::SchematicMultiLine => "ML",
            PageType::SchematicSingleLine => "SL",
            PageType::Overview => "OV",
            PageType::Graphics => "GR",
            PageType::PanelLayout => "PL",
            PageType::FluidSchematic => "FL",
            PageType::ProcessInstrumentation => "PI",
            PageType::TitlePage => "TP",
            PageType::Report => "RP",
            PageType::External => "EX",
            PageType::Topology => "TO",
            PageType::FluidFunctionOverview => "FO",
            PageType::PrePlanning => "PP",
        }
    }

    /// Logical pages take part in auto-connecting and device logic; graphical pages do not.
    pub fn is_logical(self) -> bool {
        !matches!(
            self,
            PageType::Graphics | PageType::TitlePage | PageType::Report | PageType::External
        )
    }

    /// Pages whose facing connection points autoconnect (CON-001: schematic pages only,
    /// ADR-0037).
    pub fn autoconnects(self) -> bool {
        matches!(
            self,
            PageType::SchematicMultiLine
                | PageType::SchematicSingleLine
                | PageType::FluidSchematic
                | PageType::FluidFunctionOverview
                | PageType::ProcessInstrumentation
        )
    }

    /// Interactive pages are edited by hand; the others are generated or attached.
    pub fn is_interactive(self) -> bool {
        !matches!(self, PageType::Report | PageType::External)
    }

    /// The group whose default grid a new page of this type gets (PAGE-024).
    pub fn grid_group(self) -> GridGroup {
        match self {
            PageType::SchematicMultiLine | PageType::SchematicSingleLine => GridGroup::Electrical,
            PageType::FluidSchematic | PageType::FluidFunctionOverview => GridGroup::Fluid,
            PageType::ProcessInstrumentation => GridGroup::Pid,
            _ => GridGroup::Other,
        }
    }

    /// Default grid in mm of the type's group, as shipped (PAGE-024).
    pub fn default_grid_mm(self) -> f64 {
        self.grid_group().default_mm()
    }
}

/// Page types that share a default grid (PAGE-024).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridGroup {
    Electrical,
    Fluid,
    Pid,
    Other,
}

impl GridGroup {
    pub fn default_mm(self) -> f64 {
        match self {
            GridGroup::Electrical => 4.0,
            GridGroup::Fluid => 2.0,
            GridGroup::Pid => 2.5,
            GridGroup::Other => 1.0,
        }
    }
}

/// How subpages are named, and so how the next name is suggested (PAGE-005).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SubpageStyle {
    /// No subpages: 1, 2, 3.
    None,
    /// 1, 1.a, 1.b.
    #[default]
    Lower,
    /// 1, 1.A, 1.B.
    Upper,
    /// 1, 1.1, 1.2.
    Number,
}

impl SubpageStyle {
    /// The first subpage of a main page; where the project names none, letters.
    pub fn first(self) -> &'static str {
        match self {
            SubpageStyle::None | SubpageStyle::Lower => "a",
            SubpageStyle::Upper => "A",
            SubpageStyle::Number => "1",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Some(match key {
            "none" => SubpageStyle::None,
            "lower" => SubpageStyle::Lower,
            "upper" => SubpageStyle::Upper,
            "number" => SubpageStyle::Number,
            _ => return None,
        })
    }

    /// The subpage after `sub` in this style: `a` → `b`, `z` → `aa`, `4` → `5`. `None` if
    /// `sub` does not belong to the style.
    pub fn next(self, sub: &str) -> Option<String> {
        match self {
            SubpageStyle::None => None,
            SubpageStyle::Number => Some((sub.parse::<u64>().ok()? + 1).to_string()),
            SubpageStyle::Lower | SubpageStyle::Upper => {
                let (first, last) = if self == SubpageStyle::Lower {
                    (b'a', b'z')
                } else {
                    (b'A', b'Z')
                };
                let mut bytes = sub.as_bytes().to_vec();
                if bytes.is_empty() || bytes.iter().any(|b| !(first..=last).contains(b)) {
                    return None;
                }
                // Count like spreadsheet columns: carry from the right.
                for b in bytes.iter_mut().rev() {
                    if *b < last {
                        *b += 1;
                        return String::from_utf8(bytes).ok();
                    }
                    *b = first;
                }
                bytes.insert(0, first);
                String::from_utf8(bytes).ok()
            }
        }
    }
}

/// The name suggested for a new page with the given structure (PAGE-005): with a subpage on
/// `current` (the page the user is on) the subpage series continues (`5.a` gives `5.b`);
/// otherwise the next number after the highest one in the same structure group. An empty
/// group suggests `1`. Names already taken are skipped.
pub fn suggest_name(
    doc: &Document,
    structure: &[(Block, String)],
    current: Option<&str>,
    style: SubpageStyle,
    st: &PageStructure,
) -> String {
    let value = |b: &Block| {
        structure
            .iter()
            .find(|(x, _)| x == b)
            .map_or("", |(_, v)| v.trim())
    };
    let prefix = st
        .syntax
        .format_blocks(st.identifying.iter().map(|b| (*b, value(b))));
    let free = |name: &str| find_by_full_name(doc, &format!("{prefix}/{name}"), None, st).is_none();
    if let Some(cur) = current
        && let Ok((main, Some(sub))) = PageName::split(cur)
    {
        let mut next = style.next(sub);
        for _ in 0..10_000 {
            let Some(s) = next else { break };
            let name = format!("{main}.{s}");
            if free(&name) {
                return name;
            }
            next = style.next(&s);
        }
    }
    let in_group = |p: &PageRef<'_>| st.identifying.iter().all(|b| p.0.text(b.key()) == value(b));
    let mut n = doc
        .of_class(class::PAGE)
        .map(PageRef)
        .filter(in_group)
        .filter_map(|p| PageName::split(p.name()).ok()?.0.parse::<u64>().ok())
        .max()
        .unwrap_or(0)
        + 1;
    while !free(&n.to_string()) {
        n += 1;
    }
    n.to_string()
}

/// A page name split into main part and optional subpage (PAGE-002).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageName {
    pub main: String,
    pub sub: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageNameError {
    Empty,
    MainTooLong(usize),
    SubTooLong(usize),
    InvalidChar(char),
}

impl std::fmt::Display for PageNameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PageNameError::Empty => write!(f, "the page name is empty"),
            PageNameError::MainTooLong(n) => {
                write!(f, "the page name has {n} characters (max {MAX_PAGE_NAME})")
            }
            PageNameError::SubTooLong(n) => {
                write!(f, "the subpage has {n} characters (max {MAX_SUBPAGE})")
            }
            PageNameError::InvalidChar(c) => write!(f, "'{c}' is not allowed in page names"),
        }
    }
}

impl std::error::Error for PageNameError {}

impl PageName {
    /// Parses `5`, `5.a` or `12.1.x` (the leftmost period separates the subpage).
    pub fn parse(text: &str) -> Result<Self, PageNameError> {
        let (main, sub) = Self::split(text)?;
        Ok(Self {
            main: main.into(),
            sub: sub.map(Into::into),
        })
    }

    /// Validates like [`PageName::parse`] and returns the main and subpage parts as slices of
    /// `text`, for hot paths (sorting) that must not allocate.
    pub fn split(text: &str) -> Result<(&str, Option<&str>), PageNameError> {
        let t = text.trim();
        if t.is_empty() {
            return Err(PageNameError::Empty);
        }
        if let Some(c) = t
            .chars()
            .find(|c| c.is_control() || matches!(c, '/' | '=' | '+' | '&' | '#'))
        {
            return Err(PageNameError::InvalidChar(c));
        }
        let (main, sub) = match t.split_once('.') {
            Some((m, s)) => (m, Some(s)),
            None => (t, None),
        };
        if main.is_empty() {
            return Err(PageNameError::Empty);
        }
        let n = main.chars().count();
        if n > MAX_PAGE_NAME {
            return Err(PageNameError::MainTooLong(n));
        }
        if let Some(s) = sub {
            let n = s.chars().count();
            if n > MAX_SUBPAGE {
                return Err(PageNameError::SubTooLong(n));
            }
        }
        Ok((main, sub.filter(|s| !s.is_empty())))
    }
}

impl std::fmt::Display for PageName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.sub {
            Some(s) => write!(f, "{}.{s}", self.main),
            None => f.write_str(&self.main),
        }
    }
}

/// A page structure scheme (PRJ-029): every page block with its state, in the order the
/// blocks appear in full names, navigator trees and dialogs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageScheme {
    pub blocks: Vec<(Block, BlockState)>,
}

impl PageScheme {
    /// Every page block identifying.
    pub fn all_identifying() -> Self {
        Self {
            blocks: PAGE_BLOCKS
                .map(|b| {
                    let st = if b == Block::ObjectIdentifier {
                        BlockState::NotAvailable
                    } else {
                        BlockState::Identifying
                    };
                    (b, st)
                })
                .into(),
        }
    }

    /// The given blocks identifying in this order, the others not available.
    pub fn identifying(blocks: &[Block]) -> Self {
        let mut out: Vec<_> = blocks
            .iter()
            .map(|b| (*b, BlockState::Identifying))
            .collect();
        out.extend(
            PAGE_BLOCKS
                .into_iter()
                .filter(|b| !blocks.contains(b))
                .map(|b| (b, BlockState::NotAvailable)),
        );
        Self { blocks: out }
    }

    /// `block:state` pairs separated by commas, e.g. `function_designation:identifying`.
    pub fn to_text(&self) -> String {
        self.blocks
            .iter()
            .map(|(b, st)| format!("{}:{}", b.key(), st.key()))
            .collect::<Vec<_>>()
            .join(",")
    }

    /// Whether the scheme uses the object identifier for structuring (PRJ-029, ADR-0026).
    pub fn uses_object_identifier(&self) -> bool {
        self.blocks
            .iter()
            .any(|(b, s)| *b == Block::ObjectIdentifier && *s != BlockState::NotAvailable)
    }

    /// The scheme as a project can use it (ADR-0026): with the object identifier for
    /// structuring (only with extended reference identification), the object identifier
    /// first and identifying, then the document type as it is, every other block not
    /// available; without extended reference identification, no object identifier.
    pub fn normalized(&self, extended: bool) -> Self {
        let state = |b: Block| {
            self.blocks
                .iter()
                .find(|(x, _)| *x == b)
                .map_or(BlockState::NotAvailable, |(_, s)| *s)
        };
        if self.uses_object_identifier() && extended {
            let mut blocks = vec![
                (Block::ObjectIdentifier, BlockState::Identifying),
                (Block::DocumentType, state(Block::DocumentType)),
            ];
            blocks.extend(
                PAGE_BLOCKS
                    .into_iter()
                    .filter(|b| !matches!(b, Block::ObjectIdentifier | Block::DocumentType))
                    .map(|b| (b, BlockState::NotAvailable)),
            );
            return Self { blocks };
        }
        Self {
            blocks: self
                .blocks
                .iter()
                .map(|(b, s)| {
                    if *b == Block::ObjectIdentifier {
                        (*b, BlockState::NotAvailable)
                    } else {
                        (*b, *s)
                    }
                })
                .collect(),
        }
    }

    /// Parses [`PageScheme::to_text`]. Page blocks missing from the text are not available.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut blocks: Vec<(Block, BlockState)> = Vec::new();
        for item in text.split(',').map(str::trim).filter(|i| !i.is_empty()) {
            let (b, st) = item
                .split_once(':')
                .ok_or_else(|| format!("'{item}' is not block:state"))?;
            let block = Block::from_key(b.trim())
                .filter(|b| PAGE_BLOCKS.contains(b))
                .ok_or_else(|| format!("'{b}' is not a page block"))?;
            let state = BlockState::from_key(st.trim())
                .ok_or_else(|| format!("'{st}' is not a block state"))?;
            if blocks.iter().any(|(x, _)| *x == block) {
                return Err(format!("'{b}' appears twice"));
            }
            blocks.push((block, state));
        }
        for b in PAGE_BLOCKS {
            if !blocks.iter().any(|(x, _)| *x == b) {
                blocks.push((b, BlockState::NotAvailable));
            }
        }
        Ok(Self { blocks })
    }
}

/// Project setting (PAGE-005): page names are padded to this many characters in reports.
pub const MIN_NAME_LENGTH_SETTING: &str = "project.page.min_name_length";

/// `name` with its main page left-padded with zeros to `len` characters (PAGE-005); the
/// subpage after the first `.` stays as it is.
pub fn padded(name: &str, len: usize) -> String {
    let (main, sub) = name
        .split_once('.')
        .map_or((name, None), |(m, s)| (m, Some(s)));
    let fill = len.saturating_sub(main.chars().count());
    let mut out = "0".repeat(fill);
    out.push_str(main);
    if let Some(sub) = sub {
        out.push('.');
        out.push_str(sub);
    }
    out
}

/// How a project builds full page names (PRJ-026, PRJ-029): the identifying blocks in their
/// order, the blocks shown in dialogs, and the signs and separators.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageStructure {
    pub identifying: Vec<Block>,
    /// Identifying and describing blocks, in scheme order.
    pub shown: Vec<(Block, BlockState)>,
    pub syntax: Syntax,
    /// Where identifiers entered in page dialogs go in their block's table (PDAT-002).
    pub placement: Placement,
    /// Leading zeros typed in page names are dropped (PAGE-005: a minimum name length pads
    /// names in reports instead).
    pub strip_leading_zeros: bool,
}

impl PageStructure {
    /// The page structure the settings describe (PRJ-026, PRJ-031).
    pub fn from_settings(s: &crate::settings::Settings) -> Result<Self, String> {
        let scheme = PageScheme::parse(&s.text("project.structure.page_blocks"))?
            .normalized(s.bool(crate::boxes::EXTENDED_REFERENCE));
        let mut syntax = Syntax::default();
        syntax
            .set_sign(
                Block::FunctionalAssignment,
                &s.text("project.structure.sign_functional_assignment"),
            )
            .and_then(|()| {
                syntax.set_sign(
                    Block::UserDefined,
                    s.text("project.structure.sign_user_defined").trim(),
                )
            })
            .and_then(|()| {
                syntax.set_separator(
                    Block::UserDefined,
                    s.text("project.structure.separator_user_defined").trim(),
                )
            })
            .map_err(|e| e.to_string())?;
        syntax.set_auto_split(s.bool("project.structure.auto_split"));
        // PRJ-031, PRJ-032: the product aspect's own separator and automatic separation.
        if s.bool(crate::boxes::EXTENDED_REFERENCE) && s.bool(crate::boxes::PRODUCT_ASPECT) {
            syntax
                .set_separator(
                    Block::Device,
                    s.text("project.structure.separator_product_aspect").trim(),
                )
                .map_err(|e| e.to_string())?;
            syntax.set_product_aspect(true, s.bool("project.structure.auto_split_product_aspect"));
        }
        syntax.set_uppercase(s.bool("project.devices.uppercase"));
        let mut st = PageStructure::new(&scheme, syntax);
        st.placement =
            Placement::from_key(&s.text("user.structure.new_identifiers")).unwrap_or_default();
        st.strip_leading_zeros = s.int(MIN_NAME_LENGTH_SETTING) > 0;
        Ok(st)
    }

    pub fn new(scheme: &PageScheme, syntax: Syntax) -> Self {
        let shown: Vec<_> = scheme
            .blocks
            .iter()
            .copied()
            .filter(|(_, st)| *st != BlockState::NotAvailable)
            .collect();
        Self {
            identifying: shown
                .iter()
                .filter(|(_, st)| *st == BlockState::Identifying)
                .map(|(b, _)| *b)
                .collect(),
            shown,
            syntax,
            placement: Placement::default(),
            strip_leading_zeros: false,
        }
    }
}

impl Default for PageStructure {
    /// Every page block identifying, default signs.
    fn default() -> Self {
        Self::new(&PageScheme::all_identifying(), Syntax::default())
    }
}

/// How many clashing pages a refused structure change names (PRJ-027).
pub const MAX_CLASHES_LISTED: usize = 10;

/// Checks a change of the page structure (PRJ-027): refused if two pages would get the same
/// full name. Returns the current full names of up to [`MAX_CLASHES_LISTED`] such pages, in
/// page order. Making more blocks identifying can never clash.
pub fn check_structure_change(
    doc: &Document,
    old: &PageStructure,
    new: &PageStructure,
) -> Result<(), Vec<String>> {
    let mut by_name: HashMap<String, usize> = HashMap::new();
    let all = pages(doc, old);
    for p in &all {
        *by_name.entry(p.full_name(new)).or_default() += 1;
    }
    let clashes: Vec<String> = all
        .iter()
        .filter(|p| by_name[&p.full_name(new)] > 1)
        .take(MAX_CLASHES_LISTED)
        .map(|p| p.full_name(old))
        .collect();
    if clashes.is_empty() {
        Ok(())
    } else {
        Err(clashes)
    }
}

/// Page property: when the page was last printed (PAGE-054).
pub const PRINT_DATE_KEY: &str = "print_date";

/// Page property holding the file of an external document page (PAGE-011).
pub const EXTERNAL_DOCUMENT_KEY: &str = "external_document";

/// Read-only view of a page object.
#[derive(Clone, Copy)]
pub struct PageRef<'a>(pub &'a Object);

impl<'a> PageRef<'a> {
    pub fn id(&self) -> ObjectId {
        self.0.id
    }

    pub fn name(&self) -> &'a str {
        self.0.text("page_name")
    }

    pub fn page_type(&self) -> PageType {
        PageType::from_key(self.0.text("page_type")).unwrap_or(PageType::SchematicMultiLine)
    }

    pub fn description(&self, lang: &Lang, source: &Lang) -> &'a str {
        self.0
            .get("page_description")
            .and_then(Value::as_ml)
            .and_then(|m| m.get(lang, source))
            .unwrap_or("")
    }

    /// Identifying structure identifiers with signs, e.g. `=A1+K1`.
    pub fn structure_prefix(&self, st: &PageStructure) -> String {
        st.syntax
            .format_blocks(st.identifying.iter().map(|b| (*b, self.0.text(b.key()))))
    }

    /// Full page name, e.g. `=A1+K1/3.a` (PAGE-002).
    pub fn full_name(&self, st: &PageStructure) -> String {
        format!("{}/{}", self.structure_prefix(st), self.name())
    }

    pub fn grid_mm(&self) -> f64 {
        self.0
            .get("grid")
            .and_then(Value::as_quantity)
            .map(|q| q.base)
            .unwrap_or(self.page_type().default_grid_mm())
    }

    /// The page scale 1:n (GED-004); 1 on page types that have none.
    pub fn scale(&self) -> f64 {
        if !crate::coords::has_scale(self.page_type()) {
            return 1.0;
        }
        self.0
            .get("scale")
            .and_then(Value::as_dec)
            .filter(|s| *s > 0.0)
            .unwrap_or(1.0)
    }

    /// The sheet size in mm: its plot frame's at the page scale (ADR-0014).
    pub fn sheet_mm(&self, doc: &Document) -> (f64, f64) {
        crate::coords::sheet_mm(crate::plot_frame::of(doc, self.0).size_mm, self.scale())
    }

    /// How positions on this page are shown and entered (GED-003).
    pub fn coords(&self, doc: &Document) -> crate::coords::PageCoords {
        crate::coords::PageCoords::new(
            crate::coords::CoordSystem::of(self.page_type()),
            self.grid_mm(),
            self.sheet_mm(doc).1,
            self.scale(),
        )
    }
}

/// Sort key for natural order: runs of ASCII digits compare by value (`2` < `10`), every other
/// character compares on its own, case-insensitively; keys that are equal this way fall back to
/// the raw text (`02` vs `2`). Comparing keys is cheap, so build one key per string and sort by
/// it (`sort_by_cached_key`) rather than re-parsing both strings on every comparison: that cost
/// dominated sorting 20,000 pages (PAGE-001).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct NaturalKey<'a> {
    parts: Vec<NaturalPart<'a>>,
    raw: &'a str,
}

impl<'a> NaturalKey<'a> {
    pub fn new(text: &'a str) -> Self {
        let mut parts = Vec::new();
        let mut rest = text;
        while let Some(c) = rest.chars().next() {
            if c.is_ascii_digit() {
                let end = rest
                    .find(|c: char| !c.is_ascii_digit())
                    .unwrap_or(rest.len());
                let digits = &rest[..end];
                parts.push(NaturalPart::Digits {
                    value: digits.trim_start_matches('0'),
                    first: c,
                });
                rest = &rest[end..];
            } else {
                parts.push(NaturalPart::Char(lowercase(c)));
                rest = &rest[c.len_utf8()..];
            }
        }
        Self { parts, raw: text }
    }
}

/// A character's lowercase form, padded with `\0` (lowercasing yields at most three chars, and
/// the padding makes a shorter form sort first, as comparing the char sequences would).
fn lowercase(c: char) -> [char; 3] {
    let mut out = ['\0'; 3];
    for (slot, l) in out.iter_mut().zip(c.to_lowercase()) {
        *slot = l;
    }
    out
}

#[derive(Debug, Clone, Copy)]
enum NaturalPart<'a> {
    /// A maximal run of ASCII digits: its value without leading zeros, and its first digit.
    Digits {
        value: &'a str,
        first: char,
    },
    Char([char; 3]),
}

impl Ord for NaturalPart<'_> {
    fn cmp(&self, other: &Self) -> Ordering {
        use NaturalPart::*;
        match (self, other) {
            // Equal values with different leading zeros are equal here; the raw text decides.
            (Digits { value: a, .. }, Digits { value: b, .. }) => {
                a.len().cmp(&b.len()).then_with(|| a.cmp(b))
            }
            // A digit meeting another character compares as a character.
            (Digits { first, .. }, Char(c)) => lowercase(*first).cmp(c),
            (Char(c), Digits { first, .. }) => c.cmp(&lowercase(*first)),
            (Char(a), Char(b)) => a.cmp(b),
        }
    }
}

impl PartialOrd for NaturalPart<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for NaturalPart<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for NaturalPart<'_> {}

/// Page order (PAGE-006/009): structure identifiers block by block, then main page, then
/// subpage (pages without subpage first), then creation order. Names that fail validation
/// (only possible in damaged data) sort as a main page without subpage.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct PageKey<'a> {
    /// Per identifying block: table position (PDAT-002), then natural order.
    blocks: [(usize, NaturalKey<'a>); PAGE_BLOCKS.len()],
    main: NaturalKey<'a>,
    sub: Option<NaturalKey<'a>>,
    id: ObjectId,
}

impl<'a> PageKey<'a> {
    fn new(p: &PageRef<'a>, st: &PageStructure, order: &IdentifierOrder<'a>) -> Self {
        let name = p.name();
        let (main, sub) = PageName::split(name).unwrap_or((name, None));
        let mut blocks = PAGE_BLOCKS.map(|_| (0, NaturalKey::new("")));
        for (slot, b) in blocks.iter_mut().zip(&st.identifying) {
            *slot = order.key(*b, p.0.text(b.key()));
        }
        Self {
            blocks,
            main: NaturalKey::new(main),
            sub: sub.map(NaturalKey::new),
            id: p.id(),
        }
    }
}

/// Sorts pages of `doc` into page order.
pub(crate) fn sort_pages<'a>(doc: &'a Document, pages: &mut [PageRef<'a>], st: &PageStructure) {
    let order = IdentifierOrder::build(doc);
    pages.sort_by_cached_key(|p| PageKey::new(p, st, &order));
}

/// All pages of the document in page order. For repeated use (every frame) keep a
/// [`PageIndex`] instead.
pub fn pages<'a>(doc: &'a Document, st: &PageStructure) -> Vec<PageRef<'a>> {
    let mut v: Vec<_> = doc.of_class(class::PAGE).map(PageRef).collect();
    sort_pages(doc, &mut v, st);
    v
}

/// The pages of one document revision in page order, with constant-time position lookup.
/// Building it sorts all pages, so build it once per [`Document::revision`] (PAGE-001).
#[derive(Debug, Clone)]
pub struct PageIndex {
    revision: u64,
    structure: PageStructure,
    order: Vec<ObjectId>,
    position: HashMap<ObjectId, usize>,
}

impl PageIndex {
    pub fn build(doc: &Document, st: &PageStructure) -> Self {
        let order: Vec<ObjectId> = pages(doc, st).iter().map(PageRef::id).collect();
        let position = order.iter().enumerate().map(|(i, id)| (*id, i)).collect();
        Self {
            revision: doc.revision(),
            structure: st.clone(),
            order,
            position,
        }
    }

    /// The document revision this index was built from.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The page structure this index was built with.
    pub fn structure(&self) -> &PageStructure {
        &self.structure
    }

    /// Page ids in page order.
    pub fn order(&self) -> &[ObjectId] {
        &self.order
    }

    /// 0-based position of a page in page order.
    pub fn position(&self, id: ObjectId) -> Option<usize> {
        self.position.get(&id).copied()
    }

    /// 1-based sheet number of a page (PAGE-006), and the total count.
    pub fn sheet_number(&self, id: ObjectId) -> Option<(usize, usize)> {
        self.position(id).map(|i| (i + 1, self.order.len()))
    }

    pub fn len(&self) -> usize {
        self.order.len()
    }

    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }
}

/// Whether a page's full name equals `full`, without building the full name (this runs over
/// every page on each rename or structure edit).
fn has_full_name(p: &PageRef<'_>, full: &str, st: &PageStructure) -> bool {
    let mut rest = full;
    for &b in &st.identifying {
        let v = p.0.text(b.key());
        if v.is_empty() {
            continue;
        }
        match rest
            .strip_prefix(st.syntax.sign(b))
            .and_then(|r| r.strip_prefix(v))
        {
            Some(r) => rest = r,
            None => return false,
        }
    }
    rest.strip_prefix('/') == Some(p.name())
}

/// Finds a page whose full name equals `full`, ignoring `except`.
pub fn find_by_full_name(
    doc: &Document,
    full: &str,
    except: Option<ObjectId>,
    st: &PageStructure,
) -> Option<ObjectId> {
    doc.of_class(class::PAGE)
        .map(PageRef)
        .find(|p| Some(p.id()) != except && has_full_name(p, full, st))
        .map(|p| p.id())
}

/// The full name a page called `name` in `structure` gets, e.g. `=A1/3` (PAGE-002): to
/// find the page a new one would collide with.
pub fn full_name_for(
    name: &str,
    structure: &[(Block, String)],
    st: &PageStructure,
) -> Result<String, PageError> {
    let name = page_name(name, st)?;
    let mut values = Vec::new();
    for (block, value) in structure {
        values.push((*block, page_identifier(*block, value, &st.syntax)?));
    }
    let prefix = st.syntax.format_blocks(st.identifying.iter().map(|b| {
        let v = values.iter().find(|(k, _)| k == b);
        (*b, v.map_or("", |(_, v)| v.as_str()))
    }));
    Ok(format!("{prefix}/{name}"))
}

/// Input for creating a page.
#[derive(Debug, Clone)]
pub struct NewPage {
    pub name: String,
    pub page_type: PageType,
    pub description: Option<(Lang, String)>,
    /// Structure identifiers per block; empty values are left out.
    pub structure: Vec<(Block, String)>,
    /// Grid in mm; `None`: the page type's shipped default.
    pub grid_mm: Option<f64>,
    /// Plot frame; `None` or empty: none.
    pub plot_frame: Option<String>,
    /// The file of an external document page (PAGE-011): a bare name for a file in the
    /// project's documents folder, else a full path; with how it is stored (ADR-0013).
    pub document: Option<crate::files::FileRef>,
    pub creator: String,
    pub now: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageError {
    Name(PageNameError),
    Identifier(IdentifierError),
    Duplicate(String),
    NotAPage(ObjectId),
}

impl std::fmt::Display for PageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PageError::Name(e) => e.fmt(f),
            PageError::Identifier(e) => e.fmt(f),
            PageError::Duplicate(n) => write!(f, "a page named {n} already exists"),
            PageError::NotAPage(id) => write!(f, "{id} is not a page"),
        }
    }
}

impl std::error::Error for PageError {}

impl From<IdentifierError> for PageError {
    fn from(e: IdentifierError) -> Self {
        PageError::Identifier(e)
    }
}

/// A page name as stored: validated, and without leading zeros when the project pads names
/// itself (PAGE-005).
pub(crate) fn page_name(text: &str, st: &PageStructure) -> Result<String, PageError> {
    let mut name = PageName::parse(text)?;
    if st.strip_leading_zeros && name.main.len() > 1 && name.main.starts_with('0') {
        let stripped = name.main.trim_start_matches('0');
        name.main = if stripped.is_empty() { "0" } else { stripped }.to_string();
    }
    Ok(name.to_string())
}

/// A structure identifier of a page, trimmed and checked (PRJ-028).
pub(crate) fn page_identifier(
    block: Block,
    value: &str,
    syntax: &Syntax,
) -> Result<String, PageError> {
    let v = syntax.normalize(block, value);
    syntax.levels(block, &v)?;
    Ok(v)
}

impl From<PageNameError> for PageError {
    fn from(e: PageNameError) -> Self {
        PageError::Name(e)
    }
}

/// Builds the changes that create a page under `project`. Returns the new page id.
pub fn create_page(
    doc: &Document,
    project: ObjectId,
    spec: &NewPage,
    st: &PageStructure,
) -> Result<(ObjectId, Vec<Change>), PageError> {
    let name = page_name(&spec.name, st)?;
    let mut obj = Object::new(class::PAGE);
    obj.parent = Some(project);
    let p = &mut obj.props;
    p.insert_raw("page_name", 0, Value::Text(name));
    p.insert_raw("page_type", 0, Value::Text(spec.page_type.key().into()));
    let mut identifiers = Vec::new();
    for (block, value) in &spec.structure {
        let v = page_identifier(*block, value, &st.syntax)?;
        if !v.is_empty() {
            p.insert_raw(block.key(), 0, Value::Text(v.clone()));
            identifiers.push((*block, v));
        }
    }
    if let Some((lang, text)) = &spec.description
        && !text.is_empty()
    {
        p.insert_raw(
            "page_description",
            0,
            Value::MlText(MlText::single(lang.clone(), text.clone())),
        );
    }
    p.insert_raw(
        "grid",
        0,
        Value::Quantity(Quantity::in_base(
            UnitGroup::Length,
            spec.grid_mm.unwrap_or(spec.page_type.default_grid_mm()),
        )),
    );
    if let Some(frame) = spec.plot_frame.as_deref().filter(|f| !f.is_empty()) {
        p.insert_raw("plot_frame_name", 0, Value::Text(frame.into()));
    }
    if let Some(doc) = spec.document.as_ref().filter(|d| !d.reference.is_empty()) {
        for (k, v) in doc.values(EXTERNAL_DOCUMENT_KEY) {
            p.insert_raw(k, 0, v);
        }
    }
    p.insert_raw("creator", 0, Value::Text(spec.creator.clone()));
    p.insert_raw("creation_date", 0, Value::DateTime(spec.now));
    p.insert_raw("modification_date_automatic", 0, Value::DateTime(spec.now));
    p.insert_raw(
        "last_editor_sign_in_name",
        0,
        Value::Text(spec.creator.clone()),
    );
    let full = PageRef(&obj).full_name(st);
    if find_by_full_name(doc, &full, None, st).is_some() {
        return Err(PageError::Duplicate(full));
    }
    let id = obj.id;
    let mut changes = vec![Change::Insert(obj)];
    changes.extend(register_identifiers(doc, Some(project), &identifiers, st));
    Ok((id, changes))
}

/// Changes that add new structure identifiers of a page to the project's tables (PDAT-005).
fn register_identifiers(
    doc: &Document,
    project: Option<ObjectId>,
    values: &[(Block, String)],
    st: &PageStructure,
) -> Vec<Change> {
    let Some(project) = project else {
        return Vec::new();
    };
    let values: Vec<(Block, &str)> = values.iter().map(|(b, v)| (*b, v.as_str())).collect();
    identifier_db::register(doc, project, &values, st.placement)
}

/// Changes that rename a page, checking the new full name is unique.
pub fn rename_page(
    doc: &Document,
    id: ObjectId,
    new_name: &str,
    editor: &str,
    now: i64,
    st: &PageStructure,
) -> Result<Edit, PageError> {
    let obj = doc
        .get(id)
        .filter(|o| o.class == class::PAGE)
        .ok_or(PageError::NotAPage(id))?;
    let name = page_name(new_name, st)?;
    let mut probe = obj.clone();
    probe
        .props
        .insert_raw("page_name", 0, Value::Text(name.clone()));
    let full = PageRef(&probe).full_name(st);
    if find_by_full_name(doc, &full, Some(id), st).is_some() {
        return Err(PageError::Duplicate(full));
    }
    Ok(Edit {
        user: vec![Change::set(id, "page_name", Value::Text(name))],
        system: touch(id, editor, now),
    })
}

/// Whether a page property takes part in the page's identity (full name).
pub fn is_identity_key(key: &str) -> bool {
    key == "page_name" || page_block(key).is_some()
}

/// The page structure block whose value property is `key`.
fn page_block(key: &str) -> Option<Block> {
    Block::from_key(key).filter(|b| PAGE_BLOCKS.contains(b))
}

/// The changes renaming the DTs on page `page` that carry its old value of structure block
/// `b` (PAGE-023: a page's function designation changed, its devices follow). A function
/// leaving the block empty takes it from the page anyway (ADR-0021).
fn follow_on_page(doc: &Document, page: &Object, b: Block, new: Option<&str>) -> Vec<Change> {
    let old = page.text(b.key());
    if old.is_empty() || new == Some(old) || !crate::identifier::DEVICE_BLOCKS.contains(&b) {
        return Vec::new();
    }
    doc.children(page.id)
        .filter(|o| o.class == crate::function::CLASS && o.text(b.key()) == old)
        .map(|o| Change::SetProp {
            id: o.id,
            key: b.key().into(),
            slot: 0,
            value: new.map(|n| Value::Text(n.to_string())),
        })
        .collect()
}

/// Changes that set one property of a page from the user interface. Name and structure
/// properties are validated (naming rules, unique full name); every change also stamps the
/// automatic modification date and last editor (PAGE-004, PAGE-023).
#[allow(clippy::too_many_arguments)]
pub fn set_page_property(
    doc: &Document,
    id: ObjectId,
    key: &str,
    slot: u16,
    value: Option<Value>,
    editor: &str,
    now: i64,
    st: &PageStructure,
) -> Result<Edit, PageError> {
    if key == "page_name" {
        let name = value.as_ref().and_then(Value::as_text).unwrap_or("");
        return rename_page(doc, id, name, editor, now, st);
    }
    let obj = doc
        .get(id)
        .filter(|o| o.class == class::PAGE)
        .ok_or(PageError::NotAPage(id))?;
    let value = match (page_block(key), value) {
        (Some(b), Some(Value::Text(t))) => Some(Value::Text(page_identifier(b, &t, &st.syntax)?))
            .filter(|v| v.as_text() != Some("")),
        (_, v) => v,
    };
    if is_identity_key(key) {
        let mut probe = obj.clone();
        match &value {
            Some(v) => {
                probe.props.insert_raw(key, slot, v.clone());
            }
            None => {
                probe.props.remove(key, slot);
            }
        }
        let full = PageRef(&probe).full_name(st);
        if find_by_full_name(doc, &full, Some(id), st).is_some() {
            return Err(PageError::Duplicate(full));
        }
    }
    let new_identifier = match (page_block(key), &value) {
        (Some(b), Some(Value::Text(t))) => vec![(b, t.clone())],
        _ => Vec::new(),
    };
    let follow = match page_block(key) {
        Some(b) => follow_on_page(doc, obj, b, value.as_ref().and_then(Value::as_text)),
        None => Vec::new(),
    };
    let mut user = vec![Change::SetProp {
        id,
        key: key.into(),
        slot,
        value,
    }];
    user.extend(follow);
    user.extend(register_identifiers(doc, obj.parent, &new_identifier, st));
    Ok(Edit {
        user,
        system: touch(id, editor, now),
    })
}

/// Changes that delete pages together with everything placed on them (PAGE-014). Objects are
/// removed children-first, so undo restores parents before their children. Objects that are
/// not on a page (unplaced items) are not affected.
///
/// The child lists are built in one pass over the document: asking the document for each
/// page's children would scan every object once per deleted page.
pub fn delete_pages(doc: &Document, ids: &[ObjectId]) -> Result<Vec<Change>, PageError> {
    fn remove_subtree(
        children: &HashMap<ObjectId, Vec<ObjectId>>,
        id: ObjectId,
        out: &mut Vec<Change>,
    ) {
        for &c in children.get(&id).into_iter().flatten() {
            remove_subtree(children, c, out);
        }
        out.push(Change::Remove(id));
    }
    if let Some(&bad) = ids
        .iter()
        .find(|id| doc.get(**id).is_none_or(|o| o.class != class::PAGE))
    {
        return Err(PageError::NotAPage(bad));
    }
    let mut children: HashMap<ObjectId, Vec<ObjectId>> = HashMap::new();
    for o in doc.iter() {
        if let Some(parent) = o.parent {
            children.entry(parent).or_default().push(o.id);
        }
    }
    // DEV-063: device-protected functions on the pages stay, unplaced.
    let kept: Vec<ObjectId> = ids
        .iter()
        .flat_map(|id| descendants(&children, *id))
        .filter(|id| {
            doc.get(*id).is_some_and(|o| {
                crate::protection::device(o) && crate::function::Function(o).can_unplace(doc)
            })
        })
        .collect();
    let mut out = match doc.of_class(class::PROJECT).next() {
        Some(root) => crate::component::unplace(doc, root.id, &kept),
        None => Vec::new(),
    };
    for id in &kept {
        children.values_mut().for_each(|v| v.retain(|c| c != id));
    }
    for &id in ids {
        remove_subtree(&children, id, &mut out);
    }
    Ok(out)
}

/// Every object below `id`, depth first.
fn descendants(children: &HashMap<ObjectId, Vec<ObjectId>>, id: ObjectId) -> Vec<ObjectId> {
    let mut out = Vec::new();
    for &c in children.get(&id).into_iter().flatten() {
        out.push(c);
        out.extend(descendants(children, c));
    }
    out
}

/// Sets several identity properties of one page at once (Full page name dialog, PAGE-013),
/// validating the resulting full name once. Empty values clear a block.
pub fn set_page_identity(
    doc: &Document,
    id: ObjectId,
    values: &[(&str, String)],
    editor: &str,
    now: i64,
    st: &PageStructure,
) -> Result<Edit, PageError> {
    let obj = doc
        .get(id)
        .filter(|o| o.class == class::PAGE)
        .ok_or(PageError::NotAPage(id))?;
    let mut probe = obj.clone();
    let mut user = Vec::new();
    let mut identifiers = Vec::new();
    let mut follow = Vec::new();
    for (key, value) in values {
        let v = if *key == "page_name" {
            Some(Value::Text(page_name(value, st)?))
        } else {
            let v = match page_block(key) {
                Some(b) => page_identifier(b, value, &st.syntax)?,
                None => value.trim().to_string(),
            };
            (!v.is_empty()).then_some(Value::Text(v))
        };
        if obj.get(key) == v.as_ref() {
            continue;
        }
        if let (Some(b), Some(Value::Text(t))) = (page_block(key), &v) {
            identifiers.push((b, t.clone()));
        }
        if let Some(b) = page_block(key) {
            follow.extend(follow_on_page(
                doc,
                obj,
                b,
                v.as_ref().and_then(Value::as_text),
            ));
        }
        match &v {
            Some(x) => {
                probe.props.insert_raw(key, 0, x.clone());
            }
            None => {
                probe.props.remove(key, 0);
            }
        }
        user.push(Change::SetProp {
            id,
            key: (*key).into(),
            slot: 0,
            value: v,
        });
    }
    let full = PageRef(&probe).full_name(st);
    if find_by_full_name(doc, &full, Some(id), st).is_some() {
        return Err(PageError::Duplicate(full));
    }
    let system = if user.is_empty() {
        Vec::new()
    } else {
        touch(id, editor, now)
    };
    user.extend(follow);
    user.extend(register_identifiers(doc, obj.parent, &identifiers, st));
    Ok(Edit { user, system })
}

/// Changes that move pages into a structure (drag and drop in the navigator, UI-022): the
/// given blocks get the given values on every page, other blocks and names stay. Refused if
/// a moved page would get the full name of another page, moved or not. New identifiers are
/// registered (PDAT-005).
pub fn move_pages(
    doc: &Document,
    ids: &[ObjectId],
    assign: &[(Block, String)],
    editor: &str,
    now: i64,
    st: &PageStructure,
) -> Result<Edit, PageError> {
    let moving: HashSet<ObjectId> = ids.iter().copied().collect();
    let mut values = Vec::new();
    for (b, v) in assign {
        values.push((*b, page_identifier(*b, v, &st.syntax)?));
    }
    let mut seen = HashSet::new();
    let mut user = Vec::new();
    let mut system = Vec::new();
    let mut project = None;
    for &id in ids {
        let obj = doc
            .get(id)
            .filter(|o| o.class == class::PAGE)
            .ok_or(PageError::NotAPage(id))?;
        project = project.or(obj.parent);
        let mut probe = obj.clone();
        for (b, v) in &values {
            if obj.text(b.key()) == v {
                continue;
            }
            let value = (!v.is_empty()).then(|| Value::Text(v.clone()));
            match &value {
                Some(x) => probe.props.insert_raw(b.key(), 0, x.clone()),
                None => probe.props.remove(b.key(), 0),
            };
            user.push(Change::SetProp {
                id,
                key: b.key().into(),
                slot: 0,
                value,
            });
        }
        let full = PageRef(&probe).full_name(st);
        let clash = doc
            .of_class(class::PAGE)
            .any(|o| !moving.contains(&o.id) && has_full_name(&PageRef(o), &full, st));
        if clash || !seen.insert(full.clone()) {
            return Err(PageError::Duplicate(full));
        }
        system.extend(touch(id, editor, now));
    }
    if user.is_empty() {
        return Ok(Edit::default());
    }
    let new: Vec<(Block, String)> = values.into_iter().filter(|(_, v)| !v.is_empty()).collect();
    user.extend(register_identifiers(doc, project, &new, st));
    Ok(Edit { user, system })
}

/// What happens to subpages when renumbering (PAGE-020).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubpageMode {
    /// Keep subpages; pages that shared a main number keep sharing the new one.
    Retain,
    /// Keep subpages, named anew from the first one of the style under each main page.
    Consecutive(SubpageStyle),
    /// Drop subpages; every page gets its own number.
    Drop,
}

/// Options of the page numbering command (PAGE-020).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenumberOptions {
    pub start: u64,
    pub increment: u64,
    /// Keep the original spacing; the block is shifted so the first page gets `start`.
    pub keep_interval: bool,
    /// Keep the non-numeric part of page names.
    pub keep_text: bool,
    pub subpages: SubpageMode,
    /// Restart at `start` for each structure group (identifier prefix).
    pub per_structure: bool,
}

impl Default for RenumberOptions {
    fn default() -> Self {
        Self {
            start: 1,
            increment: 1,
            keep_interval: false,
            keep_text: true,
            subpages: SubpageMode::Retain,
            per_structure: true,
        }
    }
}

/// One line of a renumbering plan (the numbering preview, PAGE-021).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenumberRow {
    pub id: ObjectId,
    pub structure: String,
    pub old_name: String,
    pub new_name: String,
    /// The target full name is taken by another page or by another row.
    pub collision: bool,
}

/// Splits a main page name into (text before digits, number, text after digits).
fn split_number(main: &str) -> (String, Option<u64>, String) {
    let start = main.find(|c: char| c.is_ascii_digit());
    match start {
        None => (main.to_string(), None, String::new()),
        Some(s) => {
            let end = main[s..]
                .find(|c: char| !c.is_ascii_digit())
                .map(|e| s + e)
                .unwrap_or(main.len());
            (
                main[..s].to_string(),
                main[s..end].parse().ok(),
                main[end..].to_string(),
            )
        }
    }
}

/// Computes new names for the given pages (in page order) without changing anything.
pub fn plan_renumber(
    doc: &Document,
    ids: &[ObjectId],
    opts: &RenumberOptions,
    st: &PageStructure,
) -> Vec<RenumberRow> {
    let mut selected: Vec<PageRef<'_>> = ids
        .iter()
        .filter_map(|id| doc.get(*id))
        .filter(|o| o.class == class::PAGE)
        .map(PageRef)
        .collect();
    sort_pages(doc, &mut selected, st);
    let increment = opts.increment.max(1);
    let mut rows = Vec::new();
    let mut group = None::<String>;
    let mut next = opts.start;
    let mut first_orig: Option<u64> = None;
    let mut last_main: Option<String> = None;
    // The subpage named last under the main page being numbered.
    let mut last_sub: Option<String> = None;
    for p in &selected {
        let prefix = p.structure_prefix(st);
        if opts.per_structure && group.as_deref() != Some(prefix.as_str()) {
            group = Some(prefix.clone());
            next = opts.start;
            first_orig = None;
            last_main = None;
        }
        let parsed = PageName::parse(p.name()).unwrap_or(PageName {
            main: p.name().to_string(),
            sub: None,
        });
        let (before, num, after) = split_number(&parsed.main);
        let same_main = opts.subpages != SubpageMode::Drop
            && last_main.as_deref() == Some(parsed.main.as_str());
        let number = if opts.keep_interval {
            let orig = num.unwrap_or(0);
            let first = *first_orig.get_or_insert(orig);
            opts.start + orig.saturating_sub(first)
        } else if same_main {
            next - increment
        } else {
            let n = next;
            next += increment;
            n
        };
        if last_main.as_deref() != Some(parsed.main.as_str()) {
            last_sub = None;
        }
        last_main = Some(parsed.main.clone());
        let main = if opts.keep_text {
            format!("{before}{number}{after}")
        } else {
            number.to_string()
        };
        let new_name = match (&parsed.sub, opts.subpages) {
            (Some(s), SubpageMode::Retain) => format!("{main}.{s}"),
            (Some(_), SubpageMode::Consecutive(style)) => {
                // Without a style of its own the project's subpages are letters.
                let style = match style {
                    SubpageStyle::None => SubpageStyle::Lower,
                    s => s,
                };
                let sub = last_sub
                    .as_deref()
                    .and_then(|s| style.next(s))
                    .unwrap_or_else(|| style.first().to_string());
                let name = format!("{main}.{sub}");
                last_sub = Some(sub);
                name
            }
            _ => main,
        };
        rows.push(RenumberRow {
            id: p.id(),
            structure: prefix,
            old_name: p.name().to_string(),
            new_name,
            collision: false,
        });
    }
    mark_collisions(doc, &mut rows, st);
    rows
}

/// Marks rows whose target full name is used by a page outside the plan or by another row.
/// Linear in pages plus rows: renumbering all pages of a large project must not compare every
/// row with every page.
pub fn mark_collisions(doc: &Document, rows: &mut [RenumberRow], st: &PageStructure) {
    let moving: HashSet<ObjectId> = rows.iter().map(|r| r.id).collect();
    let outside: HashSet<String> = doc
        .of_class(class::PAGE)
        .map(PageRef)
        .filter(|p| !moving.contains(&p.id()))
        .map(|p| p.full_name(st))
        .collect();
    let mut seen = HashMap::new();
    for r in rows.iter() {
        *seen
            .entry(format!("{}/{}", r.structure, r.new_name))
            .or_insert(0usize) += 1;
    }
    for r in rows.iter_mut() {
        let full = format!("{}/{}", r.structure, r.new_name);
        r.collision =
            outside.contains(&full) || seen[&full] > 1 || PageName::parse(&r.new_name).is_err();
    }
}

/// Builds the edit that applies a collision-free plan as one step.
pub fn apply_renumber(rows: &[RenumberRow], editor: &str, now: i64) -> Result<Edit, PageError> {
    if let Some(r) = rows.iter().find(|r| r.collision) {
        return Err(PageError::Duplicate(format!(
            "{}/{}",
            r.structure, r.new_name
        )));
    }
    let mut edit = Edit::default();
    for r in rows.iter().filter(|r| r.new_name != r.old_name) {
        edit.user.push(Change::set(
            r.id,
            "page_name",
            Value::Text(r.new_name.clone()),
        ));
        edit.system.extend(touch(r.id, editor, now));
    }
    Ok(edit)
}

/// System changes that stamp the automatic modification date and last editor (PAGE-004).
pub fn touch(id: ObjectId, editor: &str, now: i64) -> Vec<Change> {
    vec![
        Change::set(id, "modification_date_automatic", Value::DateTime(now)),
        Change::set(id, "last_editor_sign_in_name", Value::Text(editor.into())),
    ]
}

/// Project setting (PAGE-024): the page property "Number of pages / Page names per property"
/// compares pages by.
pub const COUNT_PROPERTY_SETTING: &str = "project.page.count_property";
/// Project setting (PAGE-024): the counting runs before a table of contents is generated.
pub const COUNT_BEFORE_TOC_SETTING: &str = "project.page.count_before_table_of_contents";
/// The page properties the counting writes (PAGE-006).
pub const COUNT_KEY: &str = "number_of_pages_per_property";
pub const NAMES_KEY: &str = "page_names_per_property";
pub const COUNTER_KEY: &str = "page_counter_per_property";

/// The changes counting pages by property `key` (PAGE-006): pages with the same value (an
/// empty one included) learn how many they are, their names and their own place among
/// them, in page order. Only what differs is written.
pub fn count_per_property(ctx: &crate::derived::Context<'_>, key: &str) -> Vec<Change> {
    let pages = pages(ctx.doc, &ctx.pages);
    let value = |p: &PageRef<'_>| {
        crate::derived::value(ctx, p.0, key, 0)
            .map(|v| v.display(&ctx.display))
            .unwrap_or_default()
    };
    let mut groups: Vec<(String, Vec<PageRef<'_>>)> = Vec::new();
    for p in pages {
        let v = value(&p);
        match groups.iter_mut().find(|(g, _)| *g == v) {
            Some((_, members)) => members.push(p),
            None => groups.push((v, vec![p])),
        }
    }
    let mut out = Vec::new();
    for (_, members) in &groups {
        let count = i64::try_from(members.len()).unwrap_or(i64::MAX);
        let names = members
            .iter()
            .map(|p| p.name())
            .collect::<Vec<_>>()
            .join(", ");
        for (n, p) in members.iter().enumerate() {
            let counter = i64::try_from(n + 1).unwrap_or(i64::MAX);
            for (k, v) in [
                (COUNT_KEY, Value::Int(count)),
                (NAMES_KEY, Value::Text(names.clone())),
                (COUNTER_KEY, Value::Int(counter)),
            ] {
                if p.0.get(k) != Some(&v) {
                    out.push(Change::set(p.0.id, k, v));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::PropertyRegistry;

    /// A block's identifier table, in order.
    fn table(doc: &Document, block: Block) -> Vec<String> {
        identifier_db::identifiers(doc, block)
            .iter()
            .map(|i| i.identifier().to_string())
            .collect()
    }

    fn st() -> PageStructure {
        PageStructure::default()
    }

    #[test]
    fn devices_follow_their_page_designation() {
        // PAGE-023 acceptance: the page's function designation changes, the DTs on it that
        // carry it follow; other designations and functions taking the page's stay.
        let (mut s, proj) = session();
        let page = add(&mut s, proj, "1", "A1").unwrap();
        let mut fs = Vec::new();
        for fd in ["A1", "B2", ""] {
            let mut f = Object::new(crate::function::CLASS);
            f.parent = Some(page);
            if !fd.is_empty() {
                f.props
                    .insert_raw(Block::FunctionDesignation.key(), 0, Value::Text(fd.into()));
            }
            fs.push(f.id);
            s.commit("f", vec![Change::Insert(f)]).unwrap();
        }
        let edit = set_page_property(
            &s.doc,
            page,
            Block::FunctionDesignation.key(),
            0,
            Some(Value::Text("A9".into())),
            "u",
            2,
            &st(),
        )
        .unwrap();
        s.commit_edit("Set", edit).unwrap();
        let fd = |id| {
            s.doc
                .get(id)
                .unwrap()
                .text(Block::FunctionDesignation.key())
                .to_string()
        };
        assert_eq!([fd(fs[0]), fd(fs[1]), fd(fs[2])], ["A9", "B2", ""]);
        // The dialog's way, all structure fields at once, does the same.
        let edit = set_page_identity(
            &s.doc,
            page,
            &[(Block::FunctionDesignation.key(), "A5".into())],
            "u",
            3,
            &st(),
        )
        .unwrap();
        s.commit_edit("Set", edit).unwrap();
        let fd = |id| {
            s.doc
                .get(id)
                .unwrap()
                .text(Block::FunctionDesignation.key())
                .to_string()
        };
        assert_eq!(fd(fs[0]), "A5");
    }

    fn session() -> (Session, ObjectId) {
        let mut s = Session::new(Document::new(), PropertyRegistry::builtin());
        let proj = Object::new(class::PROJECT);
        let id = proj.id;
        s.commit_system("init", vec![Change::Insert(proj)]).unwrap();
        (s, id)
    }

    fn spec(name: &str, fd: &str) -> NewPage {
        NewPage {
            name: name.into(),
            page_type: PageType::SchematicMultiLine,
            description: Some((Lang::new("en"), format!("Page {name}"))),
            structure: vec![
                (Block::FunctionDesignation, fd.into()),
                (Block::LocationDesignation, "K1".into()),
            ],
            grid_mm: None,
            plot_frame: None,
            document: None,
            creator: "alice".into(),
            now: 100,
        }
    }

    fn add(s: &mut Session, proj: ObjectId, name: &str, fd: &str) -> Result<ObjectId, PageError> {
        let (id, ch) = create_page(&s.doc, proj, &spec(name, fd), &st())?;
        s.commit_system("New page", ch).unwrap();
        Ok(id)
    }

    #[test]
    fn structure_identifiers_are_checked_on_every_edit() {
        // PRJ-028: a value may not contain another block's sign, and sub-identifier levels
        // are limited per block. Empty values stay valid (PDAT-001).
        let (mut s, proj) = session();
        let bad = |e: Result<_, PageError>| matches!(e, Err(PageError::Identifier(_)));
        assert!(bad(
            create_page(&s.doc, proj, &spec("1", "A+B"), &st()).map(|_| ())
        ));
        assert!(bad(create_page(
            &s.doc,
            proj,
            &spec("1", "A.B.C.D.E"),
            &st()
        )
        .map(|_| ())));
        let id = add(&mut s, proj, "1", " A.B.C ").unwrap();
        let page = PageRef(s.doc.get(id).unwrap());
        assert_eq!(page.full_name(&st()), "=A.B.C+K1/1", "trimmed");
        let set = |key: &str, v: &str| {
            set_page_property(
                &s.doc,
                id,
                key,
                0,
                Some(Value::Text(v.into())),
                "u",
                1,
                &st(),
            )
        };
        assert!(bad(set("location_designation", "K1-2").map(|_| ())));
        assert!(bad(set("document_type", "EFS.").map(|_| ())));
        let ok = set("document_type", " EFS 1 ").unwrap();
        assert!(matches!(
            &ok.user[0],
            Change::SetProp { value: Some(Value::Text(t)), .. } if t == "EFS 1"
        ));
        let cleared = set("location_designation", "").unwrap();
        assert!(
            matches!(&cleared.user[0], Change::SetProp { value: None, .. }),
            "an empty value removes the block"
        );
        let values = [("user_defined_structure", "U1#2".to_string())];
        assert!(bad(
            set_page_identity(&s.doc, id, &values, "u", 1, &st()).map(|_| ())
        ));
        let values = [("user_defined_structure", "U1.2.3.4.5".to_string())];
        let edit = set_page_identity(&s.doc, id, &values, "u", 1, &st()).unwrap();
        s.commit("Set", edit.user).unwrap();
        assert_eq!(
            PageRef(s.doc.get(id).unwrap()).full_name(&st()),
            "=A.B.C+K1#U1.2.3.4.5/1"
        );
    }

    #[test]
    fn reducing_the_structure_is_refused_when_pages_clash() {
        // PRJ-027 acceptance: make document type non-identifying where two pages become
        // equal; the change is refused and the pages listed.
        let (mut s, proj) = session();
        let full = PageStructure::new(
            &PageScheme::identifying(&[Block::FunctionDesignation, Block::DocumentType]),
            Syntax::default(),
        );
        for dt in ["EFS", "MCC"] {
            let mut spec = spec("1", "A1");
            spec.structure = vec![
                (Block::FunctionDesignation, "A1".into()),
                (Block::DocumentType, dt.into()),
            ];
            let (_, ch) = create_page(&s.doc, proj, &spec, &full).unwrap();
            s.commit_system("New page", ch).unwrap();
        }
        let reduced = PageStructure::new(
            &PageScheme::identifying(&[Block::FunctionDesignation]),
            Syntax::default(),
        );
        assert_eq!(
            check_structure_change(&s.doc, &full, &reduced),
            Err(vec!["=A1&EFS/1".to_string(), "=A1&MCC/1".to_string()])
        );
        // Describing keeps the value visible but out of the name: still a clash.
        let mut scheme = PageScheme::identifying(&[Block::FunctionDesignation]);
        scheme.blocks[1..].iter_mut().for_each(|(b, st)| {
            if *b == Block::DocumentType {
                *st = BlockState::Describing;
            }
        });
        let describing = PageStructure::new(&scheme, Syntax::default());
        assert_eq!(describing.identifying, [Block::FunctionDesignation]);
        assert!(
            describing
                .shown
                .contains(&(Block::DocumentType, BlockState::Describing))
        );
        assert!(check_structure_change(&s.doc, &full, &describing).is_err());
        // Extending is always allowed, and the order follows the scheme.
        let extended = PageStructure::new(
            &PageScheme::identifying(&[Block::DocumentType, Block::FunctionDesignation]),
            Syntax::default(),
        );
        assert_eq!(check_structure_change(&s.doc, &full, &extended), Ok(()));
        let p = pages(&s.doc, &extended)[0];
        assert_eq!(p.full_name(&extended), "&EFS=A1/1");
    }

    #[test]
    fn page_schemes_round_trip_as_text() {
        let s = PageScheme::identifying(&[Block::LocationDesignation, Block::FunctionDesignation]);
        let text = s.to_text();
        assert!(text.starts_with("location_designation:identifying,function_designation:"));
        assert_eq!(PageScheme::parse(&text), Ok(s));
        let partial = PageScheme::parse("document_type:describing").unwrap();
        assert_eq!(partial.blocks.len(), PAGE_BLOCKS.len());
        assert_eq!(
            partial.blocks[0],
            (Block::DocumentType, BlockState::Describing)
        );
        for bad in [
            "device_identifier:identifying",
            "document_type:x",
            "x",
            "document_type:identifying,document_type:describing",
        ] {
            assert!(PageScheme::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn suggested_names_continue_subpages_or_the_numbering() {
        // PAGE-005 acceptance: lower-case mode with current page 5.a proposes 5.b; an empty
        // group proposes 1; numbering is per structure group.
        let (mut s, proj) = session();
        let fd = |v: &str| vec![(Block::FunctionDesignation, v.to_string())];
        let lower = SubpageStyle::Lower;
        assert_eq!(suggest_name(&s.doc, &fd("A1"), None, lower, &st()), "1");
        for (n, g) in [("5", "A1"), ("5.a", "A1"), ("5.b", "A1"), ("7", "A2")] {
            let mut sp = spec(n, g);
            sp.structure = fd(g);
            let (_, ch) = create_page(&s.doc, proj, &sp, &st()).unwrap();
            s.commit("p", ch).unwrap();
        }
        assert_eq!(
            suggest_name(&s.doc, &fd("A1"), Some("5.a"), lower, &st()),
            "5.c",
            "5.b is taken"
        );
        assert_eq!(suggest_name(&s.doc, &fd("A1"), None, lower, &st()), "6");
        assert_eq!(suggest_name(&s.doc, &fd("A2"), None, lower, &st()), "8");
        assert_eq!(suggest_name(&s.doc, &fd("A3"), None, lower, &st()), "1");
        assert_eq!(
            suggest_name(&s.doc, &fd("A1"), Some("5.a"), SubpageStyle::None, &st()),
            "6",
            "no subpages"
        );
        assert_eq!(SubpageStyle::Number.next("4").as_deref(), Some("5"));
        assert_eq!(SubpageStyle::Lower.next("z").as_deref(), Some("aa"));
        assert_eq!(SubpageStyle::Lower.next("az").as_deref(), Some("ba"));
        assert_eq!(SubpageStyle::Upper.next("A").as_deref(), Some("B"));
        assert_eq!(SubpageStyle::Upper.next("a"), None);
        assert_eq!(SubpageStyle::Number.next("x"), None);
    }

    #[test]
    fn leading_zeros_are_dropped_when_names_are_padded() {
        // PAGE-005: with a minimum name length, typed leading zeros are suppressed.
        let (s, proj) = session();
        let mut padded = st();
        padded.strip_leading_zeros = true;
        let (id, ch) = create_page(&s.doc, proj, &spec("007.a", "A1"), &padded).unwrap();
        let Change::Insert(obj) = &ch[0] else {
            panic!("insert first")
        };
        assert_eq!(obj.id, id);
        assert_eq!(obj.text("page_name"), "7.a");
        let (_, ch) = create_page(&s.doc, proj, &spec("007", "A1"), &st()).unwrap();
        let Change::Insert(obj) = &ch[0] else {
            panic!("insert first")
        };
        assert_eq!(obj.text("page_name"), "007", "kept without padding");
        assert_eq!(PageType::FluidSchematic.default_grid_mm(), 2.0);
        assert_eq!(PageType::ProcessInstrumentation.default_grid_mm(), 2.5);
        assert_eq!(PageType::SchematicSingleLine.default_grid_mm(), 4.0);
        assert_eq!(PageType::Graphics.default_grid_mm(), 1.0);
    }

    #[test]
    fn the_full_name_of_a_new_page_is_known_before_it_is_made() {
        let (s, proj) = session();
        let sp = spec("007.a", "A1");
        let (_, ch) = create_page(&s.doc, proj, &sp, &st()).unwrap();
        let Change::Insert(obj) = &ch[0] else {
            panic!("insert first")
        };
        assert_eq!(
            full_name_for(&sp.name, &sp.structure, &st()).unwrap(),
            PageRef(obj).full_name(&st())
        );
    }

    #[test]
    fn moving_pages_changes_their_structure_and_refuses_clashes() {
        // UI-022: dragged onto =B, the pages take that function designation; a page named
        // like one already there is refused, and so are two moved pages of the same name.
        let (mut s, proj) = session();
        let a1 = add(&mut s, proj, "1", "A").unwrap();
        let a2 = add(&mut s, proj, "2", "A").unwrap();
        add(&mut s, proj, "2", "B").unwrap();
        let to_b = [(Block::FunctionDesignation, "B".to_string())];
        let e = move_pages(&s.doc, &[a1, a2], &to_b, "u", 5, &st()).unwrap_err();
        assert_eq!(e, PageError::Duplicate("=B+K1/2".into()));
        let edit = move_pages(&s.doc, &[a1], &to_b, "u", 5, &st()).unwrap();
        s.commit_edit("Move", edit).unwrap();
        assert_eq!(PageRef(s.doc.get(a1).unwrap()).full_name(&st()), "=B+K1/1");
        let b2 = add(&mut s, proj, "1", "C").unwrap();
        let to_a = [(Block::FunctionDesignation, "A".to_string())];
        let e = move_pages(&s.doc, &[a1, b2], &to_a, "u", 5, &st()).unwrap_err();
        assert_eq!(
            e,
            PageError::Duplicate("=A+K1/1".into()),
            "both moved pages are 1"
        );
        let to_new = [(Block::FunctionDesignation, "Z9".to_string())];
        let edit = move_pages(&s.doc, &[b2], &to_new, "u", 5, &st()).unwrap();
        s.commit_edit("Move", edit).unwrap();
        assert_eq!(
            table(&s.doc, Block::FunctionDesignation)
                .last()
                .map(String::as_str),
            Some("Z9")
        );
    }

    #[test]
    fn page_name_rules() {
        assert_eq!(
            PageName::parse("5.a").unwrap(),
            PageName {
                main: "5".into(),
                sub: Some("a".into())
            }
        );
        assert_eq!(
            PageName::parse("12.1.x").unwrap().sub.as_deref(),
            Some("1.x")
        );
        assert_eq!(
            PageName::parse(&"9".repeat(33)),
            Err(PageNameError::MainTooLong(33))
        );
        assert!(PageName::parse(&"9".repeat(32)).is_ok());
        assert_eq!(
            PageName::parse(&format!("1.{}", "a".repeat(17))),
            Err(PageNameError::SubTooLong(17))
        );
        assert_eq!(PageName::parse("  "), Err(PageNameError::Empty));
        assert_eq!(PageName::parse("a/b"), Err(PageNameError::InvalidChar('/')));
    }

    #[test]
    fn full_name_and_duplicates() {
        let (mut s, proj) = session();
        let id = add(&mut s, proj, "3", "A1").unwrap();
        let page = PageRef(s.doc.get(id).unwrap());
        assert_eq!(page.full_name(&st()), "=A1+K1/3");
        assert_eq!(
            page.description(&Lang::new("de"), &Lang::new("en")),
            "Page 3"
        );
        assert_eq!(
            add(&mut s, proj, "3", "A1"),
            Err(PageError::Duplicate("=A1+K1/3".into()))
        );
        assert!(
            add(&mut s, proj, "3", "A2").is_ok(),
            "same name under another structure"
        );
    }

    #[test]
    fn pages_are_counted_per_property() {
        // PAGE-006 acceptance: three pages share the compared value; each gets count 3, the
        // three names and counters 1, 2, 3. A page of its own value counts 1.
        // The standard registry: the counting properties come from the catalogue.
        let (s, proj) = session();
        let mut s = Session::new(s.doc, PropertyRegistry::standard());
        for (n, fd) in [("1", "A1"), ("2", "A1"), ("3", "A2"), ("4", "A1")] {
            add(&mut s, proj, n, fd).unwrap();
        }
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let fmt = crate::value::DisplayFormat::from_settings(&settings, Lang::new("en"));
        let key = Block::FunctionDesignation.key();
        let c = {
            let ctx = crate::derived::Context::new(&s.doc, &settings, fmt.clone());
            count_per_property(&ctx, key)
        };
        s.commit("count", c).unwrap();
        let of = |name: &str| {
            let p = pages(&s.doc, &st())
                .into_iter()
                .find(|p| p.name() == name)
                .unwrap()
                .0;
            (
                p.get(COUNT_KEY).cloned(),
                p.text(NAMES_KEY).to_string(),
                p.get(COUNTER_KEY).cloned(),
            )
        };
        assert_eq!(
            of("1"),
            (Some(Value::Int(3)), "1, 2, 4".into(), Some(Value::Int(1)))
        );
        assert_eq!(of("2").2, Some(Value::Int(2)));
        assert_eq!(of("4").2, Some(Value::Int(3)));
        assert_eq!(
            of("3"),
            (Some(Value::Int(1)), "3".into(), Some(Value::Int(1)))
        );
        // Counting again changes nothing.
        let ctx = crate::derived::Context::new(&s.doc, &settings, fmt);
        assert!(count_per_property(&ctx, key).is_empty());
    }

    #[test]
    fn page_names_pad_their_main_page() {
        // PAGE-005: padded to the minimum length in reports; the subpage stays.
        assert_eq!(padded("5", 3), "005");
        assert_eq!(padded("5.a", 3), "005.a");
        assert_eq!(padded("1234", 3), "1234");
        assert_eq!(padded("7", 0), "7");
    }

    #[test]
    fn natural_page_order_and_sheet_numbers() {
        let (mut s, proj) = session();
        for (n, fd) in [
            ("10", "A1"),
            ("2", "A1"),
            ("2.b", "A1"),
            ("2.a", "A1"),
            ("1", "A2"),
            ("1", "A10"),
        ] {
            add(&mut s, proj, n, fd).unwrap();
        }
        let order: Vec<_> = pages(&s.doc, &st())
            .iter()
            .map(|p| p.full_name(&st()))
            .collect();
        assert_eq!(
            order,
            [
                "=A1+K1/2",
                "=A1+K1/2.a",
                "=A1+K1/2.b",
                "=A1+K1/10",
                "=A2+K1/1",
                "=A10+K1/1"
            ]
        );
        let index = PageIndex::build(&s.doc, &st());
        let last = *index.order().last().unwrap();
        assert_eq!(index.sheet_number(last), Some((6, 6)));
        assert_eq!(index.position(last), Some(5));
    }

    #[test]
    fn rename_checks_uniqueness_and_stamps_editor() {
        let (mut s, proj) = session();
        let a = add(&mut s, proj, "1", "A1").unwrap();
        add(&mut s, proj, "2", "A1").unwrap();
        assert!(matches!(
            rename_page(&s.doc, a, "2", "bob", 200, &st()),
            Err(PageError::Duplicate(_))
        ));
        let ch = rename_page(&s.doc, a, "1.a", "bob", 200, &st()).unwrap();
        s.commit_edit("Rename", ch).unwrap();
        let p = s.doc.get(a).unwrap();
        assert_eq!(p.text("page_name"), "1.a");
        assert_eq!(p.text("last_editor_sign_in_name"), "bob");
        assert_eq!(
            p.get("modification_date_automatic"),
            Some(&Value::DateTime(200))
        );
    }

    #[test]
    fn delete_and_undo() {
        let (mut s, proj) = session();
        let a = add(&mut s, proj, "1", "A1").unwrap();
        let ch = delete_pages(&s.doc, &[a]).unwrap();
        s.commit("Delete page", ch).unwrap();
        assert!(pages(&s.doc, &st()).is_empty());
        s.undo().unwrap();
        assert_eq!(pages(&s.doc, &st()).len(), 1);
        assert!(delete_pages(&s.doc, &[proj]).is_err());
    }

    #[test]
    fn structure_edits_keep_full_names_unique() {
        let (mut s, proj) = session();
        let a = add(&mut s, proj, "1", "A1").unwrap();
        add(&mut s, proj, "1", "A2").unwrap();
        let clash = set_page_property(
            &s.doc,
            a,
            "function_designation",
            0,
            Some(Value::Text("A2".into())),
            "bob",
            5,
            &st(),
        );
        assert_eq!(clash, Err(PageError::Duplicate("=A2+K1/1".into())));
        let ok = set_page_property(
            &s.doc,
            a,
            "function_designation",
            0,
            Some(Value::Text("A3".into())),
            "bob",
            5,
            &st(),
        )
        .unwrap();
        s.commit_edit("Edit", ok).unwrap();
        assert_eq!(PageRef(s.doc.get(a).unwrap()).full_name(&st()), "=A3+K1/1");
        let desc = set_page_property(
            &s.doc,
            a,
            "scale",
            0,
            Some(Value::Dec(2.0)),
            "bob",
            6,
            &st(),
        )
        .unwrap();
        assert_eq!(
            (desc.user.len(), desc.system.len()),
            (1, 2),
            "value plus modification stamps"
        );
        s.commit_edit("Scale", desc).unwrap();
        s.undo().unwrap();
        assert_eq!(
            s.doc.get(a).unwrap().get("scale"),
            None,
            "one undo step reverts value and stamps"
        );
    }

    #[test]
    fn deleting_a_page_removes_its_placements_only() {
        // PAGE-014 acceptance with generic objects standing in for devices.
        let (mut s, proj) = session();
        let page = add(&mut s, proj, "1", "A1").unwrap();
        let mut placed = Object::new("function");
        placed.parent = Some(page);
        let mut nested = Object::new("text");
        nested.parent = Some(placed.id);
        let mut unplaced = Object::new("function");
        unplaced.parent = Some(proj);
        let (placed_id, nested_id, unplaced_id) = (placed.id, nested.id, unplaced.id);
        s.commit_system(
            "objects",
            vec![
                Change::Insert(placed),
                Change::Insert(nested),
                Change::Insert(unplaced),
            ],
        )
        .unwrap();
        let ch = delete_pages(&s.doc, &[page]).unwrap();
        s.commit("Delete", ch).unwrap();
        assert!(s.doc.get(placed_id).is_none() && s.doc.get(nested_id).is_none());
        assert!(s.doc.get(unplaced_id).is_some(), "unplaced object stays");
        s.undo().unwrap();
        assert!(
            s.doc.get(nested_id).is_some(),
            "undo restores the whole subtree"
        );
    }

    #[test]
    fn full_page_name_edit_validates_once() {
        let (mut s, proj) = session();
        let a = add(&mut s, proj, "1", "A1").unwrap();
        add(&mut s, proj, "5", "B").unwrap();
        let clash = set_page_identity(
            &s.doc,
            a,
            &[
                ("function_designation", "B".into()),
                ("page_name", "5".into()),
            ],
            "u",
            1,
            &st(),
        );
        assert!(matches!(clash, Err(PageError::Duplicate(_))));
        let ok = set_page_identity(
            &s.doc,
            a,
            &[
                ("function_designation", "B".into()),
                ("location_designation", "".into()),
                ("page_name", "6".into()),
            ],
            "u",
            1,
            &st(),
        )
        .unwrap();
        s.commit_edit("Full name", ok).unwrap();
        assert_eq!(PageRef(s.doc.get(a).unwrap()).full_name(&st()), "=B/6");
        // A1 is no longer used by a page but stays in the table (PDAT-002).
        assert_eq!(table(&s.doc, Block::FunctionDesignation), ["A1", "B"]);
    }

    #[test]
    fn page_edits_register_identifiers_and_table_order_sorts_pages() {
        // PDAT-005: new values typed in page edits join the table; PDAT-002: the table
        // order, not the alphabet, decides page order; deleting pages keeps identifiers.
        let (mut s, proj) = session();
        let mut st = st();
        st.placement = Placement::End;
        for fd in ["B", "A"] {
            let (_, ch) = create_page(&s.doc, proj, &spec("1", fd), &st).unwrap();
            s.commit("New page", ch).unwrap();
        }
        assert_eq!(
            table(&s.doc, Block::FunctionDesignation),
            ["B", "A"],
            "added to the end"
        );
        let order: Vec<String> = pages(&s.doc, &st)
            .iter()
            .map(|p| p.full_name(&st))
            .collect();
        assert_eq!(
            order,
            ["=B+K1/1", "=A+K1/1"],
            "table order wins over the alphabet"
        );
        let ids: Vec<ObjectId> = pages(&s.doc, &st).iter().map(PageRef::id).collect();
        let edit = set_page_property(
            &s.doc,
            ids[0],
            "location_designation",
            0,
            Some(Value::Text("k0".into())),
            "u",
            2,
            &st,
        )
        .unwrap();
        s.commit_edit("Set", edit).unwrap();
        assert_eq!(table(&s.doc, Block::LocationDesignation), ["K1", "k0"]);
        s.undo().unwrap();
        assert_eq!(
            table(&s.doc, Block::LocationDesignation),
            ["K1"],
            "undone with the edit"
        );
        let ch = delete_pages(&s.doc, &ids).unwrap();
        s.commit("Delete", ch).unwrap();
        assert_eq!(
            table(&s.doc, Block::FunctionDesignation),
            ["B", "A"],
            "deleting pages keeps identifiers"
        );
        // Upper-case conversion applies to new values (DEV-059).
        st.syntax.set_uppercase(true);
        let (_, ch) = create_page(&s.doc, proj, &spec("2", "c1"), &st).unwrap();
        s.commit("New page", ch).unwrap();
        assert_eq!(table(&s.doc, Block::FunctionDesignation), ["B", "A", "C1"]);
    }

    fn names(s: &Session) -> Vec<String> {
        pages(&s.doc, &st())
            .iter()
            .map(|p| p.name().to_string())
            .collect()
    }

    fn all_ids(s: &Session) -> Vec<ObjectId> {
        pages(&s.doc, &st()).iter().map(PageRef::id).collect()
    }

    #[test]
    fn keep_interval_shifts_the_block() {
        // PAGE-020 acceptance: pages 1,2,3,8 with keep interval and start 2 become 2,3,4,9.
        let (mut s, proj) = session();
        for n in ["1", "2", "3", "8"] {
            add(&mut s, proj, n, "A1").unwrap();
        }
        let opts = RenumberOptions {
            start: 2,
            keep_interval: true,
            ..Default::default()
        };
        let rows = plan_renumber(&s.doc, &all_ids(&s), &opts, &st());
        let targets: Vec<_> = rows.iter().map(|r| r.new_name.as_str()).collect();
        assert_eq!(targets, ["2", "3", "4", "9"]);
        assert!(
            rows.iter().all(|r| !r.collision),
            "shifting within the set is no collision"
        );
        let edit = apply_renumber(&rows, "u", 1).unwrap();
        s.commit_edit("Number pages", edit).unwrap();
        assert_eq!(names(&s), ["2", "3", "4", "9"]);
    }

    #[test]
    fn continuous_numbering_text_and_subpages() {
        let (mut s, proj) = session();
        for n in ["3a", "7", "7.b", "9"] {
            add(&mut s, proj, n, "A1").unwrap();
        }
        let opts = RenumberOptions {
            start: 10,
            increment: 10,
            ..Default::default()
        };
        let targets: Vec<String> = plan_renumber(&s.doc, &all_ids(&s), &opts, &st())
            .into_iter()
            .map(|r| r.new_name)
            .collect();
        assert_eq!(
            targets,
            ["10a", "20", "20.b", "30"],
            "text kept, subpage follows its main"
        );
        let opts = RenumberOptions {
            keep_text: false,
            subpages: SubpageMode::Drop,
            ..Default::default()
        };
        let targets: Vec<String> = plan_renumber(&s.doc, &all_ids(&s), &opts, &st())
            .into_iter()
            .map(|r| r.new_name)
            .collect();
        assert_eq!(targets, ["1", "2", "3", "4"]);
    }

    #[test]
    fn subpages_are_named_anew_under_each_main_page() {
        // PAGE-020: consecutive subpages start again at each main page, in the project's
        // style.
        let (mut s, proj) = session();
        for n in ["1", "1.c", "1.f", "4.b", "4.x"] {
            add(&mut s, proj, n, "A1").unwrap();
        }
        let names = |style| -> Vec<String> {
            let opts = RenumberOptions {
                subpages: SubpageMode::Consecutive(style),
                ..Default::default()
            };
            plan_renumber(&s.doc, &all_ids(&s), &opts, &st())
                .into_iter()
                .map(|r| r.new_name)
                .collect()
        };
        assert_eq!(
            names(SubpageStyle::Number),
            ["1", "1.1", "1.2", "2.1", "2.2"]
        );
        assert_eq!(names(SubpageStyle::Upper)[1..3], ["1.A", "1.B"]);
        assert_eq!(names(SubpageStyle::None)[3..], ["2.a", "2.b"]);
    }

    #[test]
    fn collisions_with_pages_outside_the_selection_are_marked() {
        // PAGE-021 acceptance: a colliding target is marked and applying is refused.
        let (mut s, proj) = session();
        let a = add(&mut s, proj, "1", "A1").unwrap();
        add(&mut s, proj, "5", "A1").unwrap();
        let opts = RenumberOptions {
            start: 5,
            ..Default::default()
        };
        let rows = plan_renumber(&s.doc, &[a], &opts, &st());
        assert!(rows[0].collision);
        assert!(apply_renumber(&rows, "u", 1).is_err());
    }

    #[test]
    fn numbering_restarts_per_structure_group() {
        let (mut s, proj) = session();
        add(&mut s, proj, "4", "A1").unwrap();
        add(&mut s, proj, "6", "A1").unwrap();
        add(&mut s, proj, "9", "A2").unwrap();
        let rows = plan_renumber(&s.doc, &all_ids(&s), &RenumberOptions::default(), &st());
        let targets: Vec<_> = rows.iter().map(|r| r.new_name.as_str()).collect();
        assert_eq!(targets, ["1", "2", "1"]);
    }

    /// Builds `n` pages in `groups` function designations directly (one transaction).
    pub fn bulk_pages(n: usize, groups: usize) -> (Session, ObjectId) {
        let (mut s, proj) = session();
        let objs: Vec<Change> = (0..n)
            .map(|i| {
                let mut o = Object::new(class::PAGE);
                o.parent = Some(proj);
                o.props
                    .insert_raw("page_name", 0, Value::Text(((i / groups) + 1).to_string()));
                o.props.insert_raw(
                    "function_designation",
                    0,
                    Value::Text(format!("A{}", i % groups)),
                );
                o.props
                    .insert_raw("page_type", 0, Value::Text("schematic".into()));
                Change::Insert(o)
            })
            .collect();
        s.commit_system("bulk", objs).unwrap();
        (s, proj)
    }

    /// PAGE-001: the navigator must stay responsive with tens of thousands of pages. Each
    /// operation is timed on its own. Run with
    /// `cargo test --release -p seized-core -- --ignored --nocapture perf_`.
    #[test]
    #[ignore]
    fn perf_page_operations_20k() {
        fn time<T>(what: &str, f: impl FnOnce() -> T) -> T {
            let t = std::time::Instant::now();
            let out = f();
            println!("{what}: {:.1} ms", t.elapsed().as_secs_f64() * 1000.0);
            out
        }
        let (s, _) = bulk_pages(20_000, 100);
        let index = time("PageIndex::build (sort 20,000 pages)", || {
            PageIndex::build(&s.doc, &st())
        });
        let mid = index.order()[index.len() / 2];
        time("find_by_full_name (no match)", || {
            find_by_full_name(&s.doc, "=B5/3", Some(mid), &st())
        });
        time("identifier table", || {
            identifier_db::identifiers(&s.doc, Block::FunctionDesignation)
        });
        let all = index.order().to_vec();
        time("plan_renumber of all pages", || {
            plan_renumber(&s.doc, &all, &RenumberOptions::default(), &st())
        });
        time("delete_pages of all pages", || {
            delete_pages(&s.doc, &all).unwrap()
        });
    }

    #[test]
    fn natural_key_order() {
        let mut v = vec![
            "10", "2", "b", "A", "a", "02", "2a", "2-", "", "x10y", "x9y", "x09y", "ä", "Z",
        ];
        v.sort_by_cached_key(|s| NaturalKey::new(s));
        assert_eq!(
            v,
            [
                "", "02", "2", "2-", "2a", "10", "A", "a", "b", "x09y", "x9y", "x10y", "Z", "ä"
            ],
            "digits by value, then raw text for equal values; letters case-insensitive"
        );
        assert!(
            NaturalKey::new("A") < NaturalKey::new("a"),
            "raw text breaks ties"
        );
        assert!(
            NaturalKey::new("99999999999999999999999")
                < NaturalKey::new("100000000000000000000000"),
            "digit runs of any length"
        );
    }

    #[test]
    fn page_index_follows_document_revisions() {
        let (mut s, proj) = session();
        let empty = PageIndex::build(&s.doc, &st());
        add(&mut s, proj, "1", "A1").unwrap();
        let index = PageIndex::build(&s.doc, &st());
        assert_ne!(
            index.revision(),
            empty.revision(),
            "an edit is a new revision"
        );
        assert_eq!(index.len(), 1);
        let unchanged = PageIndex::build(&s.doc, &st());
        assert_eq!(
            unchanged.revision(),
            index.revision(),
            "reads keep the revision"
        );
        s.undo().unwrap();
        assert_ne!(
            s.doc.revision(),
            index.revision(),
            "undo is a new revision too"
        );

        // Two documents never share a revision once modified, even with identical histories.
        let (mut a, pa) = session();
        let (mut b, pb) = session();
        add(&mut a, pa, "1", "A1").unwrap();
        add(&mut b, pb, "1", "A1").unwrap();
        assert_ne!(a.doc.revision(), b.doc.revision());
    }

    #[test]
    fn page_type_keys_round_trip() {
        for t in PageType::ALL {
            assert_eq!(PageType::from_key(t.key()), Some(t));
        }
        assert!(!PageType::Graphics.is_logical());
        assert!(!PageType::Report.is_interactive());
    }
}
