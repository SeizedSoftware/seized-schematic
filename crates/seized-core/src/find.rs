//! Find (T3.17; spec EDT-032…034): matching texts with wildcards, device tags with or without
//! their structure, and searching a project's texts, functions, pages and project data.
//!
//! Patterns follow the rules of EDT-034: `*` any run of characters, `?` one character, `#`
//! one digit, `[…]` one of a set (`[!…]` none of it, `a-z` a range); a wildcard character in
//! brackets stands for itself (`[?]`, `[*]`, `[#]`, `[[]`). A term matches anywhere in a text
//! unless whole texts are asked for; its words keep their order (EDT-032).

use crate::identifier::{Block, DEVICE_BLOCKS, Syntax};
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    Any,
    One,
    Digit,
    Set {
        negated: bool,
        ranges: Vec<(char, char)>,
    },
    Char(char),
}

/// A compiled search term (EDT-034).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pattern {
    tokens: Vec<Token>,
    match_case: bool,
    whole: bool,
}

impl Pattern {
    /// `term` matched ignoring case unless `match_case`, anywhere in a text unless `whole`.
    pub fn new(term: &str, match_case: bool, whole: bool) -> Pattern {
        let fold = |c: char| if match_case { c } else { lower(c) };
        let chars: Vec<char> = term.chars().collect();
        let mut tokens = Vec::new();
        let mut k = 0;
        while k < chars.len() {
            match chars[k] {
                '*' => tokens.push(Token::Any),
                '?' => tokens.push(Token::One),
                '#' => tokens.push(Token::Digit),
                '[' => {
                    // `[` starts a set closed by the next `]`; without one it is literal.
                    match chars[k + 1..].iter().position(|c| *c == ']') {
                        Some(len) => {
                            let inner = &chars[k + 1..k + 1 + len];
                            let (negated, inner) = match inner.first() {
                                Some('!') => (true, &inner[1..]),
                                _ => (false, inner),
                            };
                            let mut ranges = Vec::new();
                            let mut j = 0;
                            while j < inner.len() {
                                // A hyphen between two characters is a range; first or
                                // last it stands for itself.
                                if j + 2 < inner.len() && inner[j + 1] == '-' {
                                    ranges.push((fold(inner[j]), fold(inner[j + 2])));
                                    j += 3;
                                } else {
                                    ranges.push((fold(inner[j]), fold(inner[j])));
                                    j += 1;
                                }
                            }
                            tokens.push(Token::Set { negated, ranges });
                            k += len + 1;
                        }
                        None => tokens.push(Token::Char('[')),
                    }
                }
                c => tokens.push(Token::Char(fold(c))),
            }
            k += 1;
        }
        Pattern {
            tokens,
            match_case,
            whole,
        }
    }

    /// Whether `text` holds the term (all of it with `whole`).
    pub fn matches(&self, text: &str) -> bool {
        let text: Vec<char> = text
            .chars()
            .map(|c| if self.match_case { c } else { lower(c) })
            .collect();
        if self.whole {
            return matches_at(&self.tokens, &text);
        }
        (0..=text.len()).any(|start| prefix_match(&self.tokens, &text[start..]))
    }

    /// `text` with every match replaced by `with` (EDT-040), or none without a match: the
    /// whole text with `whole`, else each match from the left, shortest first so a `*` does
    /// not swallow the rest.
    pub fn replace(&self, text: &str, with: &str) -> Option<String> {
        if !self.matches(text) {
            return None;
        }
        if self.whole {
            return Some(with.to_string());
        }
        let original: Vec<char> = text.chars().collect();
        let folded: Vec<char> = original
            .iter()
            .map(|c| if self.match_case { *c } else { lower(*c) })
            .collect();
        let mut out = String::new();
        let mut k = 0;
        while k < folded.len() {
            match (k..=folded.len()).find(|end| matches_at(&self.tokens, &folded[k..*end])) {
                // An empty match (a term of only `*`) replaces nothing more.
                Some(end) if end > k => {
                    out.push_str(with);
                    k = end;
                }
                _ => {
                    out.push(original[k]);
                    k += 1;
                }
            }
        }
        Some(out)
    }

    /// Whether the term separates a connection point from its device.
    fn names_a_point(&self) -> bool {
        self.tokens.contains(&Token::Char(':'))
    }

    /// Whether the term has wildcards (a set counts).
    pub fn has_wildcards(&self) -> bool {
        self.tokens.iter().any(|t| !matches!(t, Token::Char(_)))
    }
}

fn lower(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

fn one(t: &Token, c: char) -> bool {
    match t {
        Token::Any => true,
        Token::One => true,
        Token::Digit => c.is_ascii_digit(),
        Token::Set { negated, ranges } => {
            ranges.iter().any(|(a, b)| (*a..=*b).contains(&c)) != *negated
        }
        Token::Char(x) => *x == c,
    }
}

/// Whether `tokens` match all of `text`.
fn matches_at(tokens: &[Token], text: &[char]) -> bool {
    match tokens.split_first() {
        None => text.is_empty(),
        Some((Token::Any, rest)) => (0..=text.len()).any(|k| matches_at(rest, &text[k..])),
        Some((t, rest)) => !text.is_empty() && one(t, text[0]) && matches_at(rest, &text[1..]),
    }
}

/// Whether `tokens` match a beginning of `text`.
fn prefix_match(tokens: &[Token], text: &[char]) -> bool {
    match tokens.split_first() {
        None => true,
        Some((Token::Any, rest)) => (0..=text.len()).any(|k| prefix_match(rest, &text[k..])),
        Some((t, rest)) => !text.is_empty() && one(t, text[0]) && prefix_match(rest, &text[1..]),
    }
}

/// A device tag search term (EDT-033): with a structure, its blocks (as complete from the
/// right of the device's structure) and the device part's pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DtTerm {
    /// The DT without structure is searched.
    Plain(Pattern),
    /// The structure blocks must be the device structure's last ones, equal; the device
    /// part matches the pattern.
    Structured {
        blocks: Vec<(Block, String)>,
        device: Pattern,
    },
    /// A structure that cannot match: incomplete, or with a placeholder.
    Invalid,
}

impl DtTerm {
    pub fn new(term: &str, syntax: &Syntax, match_case: bool, whole: bool) -> DtTerm {
        let structure_blocks: Vec<Block> = DEVICE_BLOCKS
            .iter()
            .copied()
            .filter(|b| *b != Block::Device)
            .collect();
        let starts_structured = structure_blocks
            .iter()
            .any(|b| term.starts_with(syntax.sign(*b)));
        if !starts_structured {
            return DtTerm::Plain(Pattern::new(term, match_case, whole));
        }
        let device_sign = syntax.sign(Block::Device);
        let Some(at) = term.find(device_sign) else {
            return DtTerm::Invalid;
        };
        let (structure, device) = (&term[..at], &term[at + device_sign.len()..]);
        if structure.contains(['*', '?', '#', '[']) {
            return DtTerm::Invalid;
        }
        match syntax.parse_tag(structure, &structure_blocks) {
            Ok(name) => DtTerm::Structured {
                blocks: name.blocks,
                device: Pattern::new(device, match_case, true),
            },
            Err(_) => DtTerm::Invalid,
        }
    }

    /// Whether function `o` matches by its full DT stored on it, or, for a term naming a
    /// connection point (`X1:2`), by its DT with one of its designations (EDT-035).
    pub fn matches(&self, o: &Object, c: &crate::device_tag::Completion) -> bool {
        let device = o.text(Block::Device.key());
        let is = |p: &Pattern| {
            p.matches(device)
                || (p.names_a_point()
                    && designations(o)
                        .iter()
                        .any(|d| p.matches(&format!("{device}:{d}"))))
        };
        match self {
            DtTerm::Plain(p) => is(p),
            DtTerm::Invalid => false,
            DtTerm::Structured { blocks, device } => {
                // The structure the device's category uses, in order; the term must give
                // its last blocks, all of them, equal.
                let scheme = c.structures.for_function(o);
                let used: Vec<Block> = DEVICE_BLOCKS
                    .iter()
                    .copied()
                    .filter(|b| *b != Block::Device && scheme.uses(*b))
                    .collect();
                let given: Vec<Block> = blocks.iter().map(|(b, _)| *b).collect();
                if given.len() > used.len() || used[used.len() - given.len()..] != given[..] {
                    return false;
                }
                blocks
                    .iter()
                    .all(|(b, v)| o.text(b.key()).eq_ignore_ascii_case(v))
                    && is(device)
            }
        }
    }
}

/// What a function's connection points are called: a terminal's or pin's designation, and
/// the designation of each connection point.
fn designations(o: &Object) -> Vec<&str> {
    let points = o
        .props
        .iter()
        .filter(|(k, ..)| *k == crate::symbol::POINT_DESIGNATION)
        .filter_map(|(.., v)| v.as_text());
    [o.text(crate::terminal::DESIGNATION_KEY)]
        .into_iter()
        .chain(points)
        .filter(|d| !d.is_empty())
        .collect()
}

/// Where a search looks (EDT-035).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scope {
    /// What components are called: device tags (EDT-033), with their connection points; the
    /// names of interruption points and potentials, the designations of connection
    /// definition points and PLC addresses.
    pub dt: bool,
    /// Every other text property of components (EDT-035: all properties of all components),
    /// the names and origin of macro boxes and the names of placeholder objects.
    pub properties: bool,
    /// The variables and value sets of placeholder objects.
    pub placeholders: bool,
    /// Segments and planning objects.
    pub planning: bool,
    /// Texts placed on pages.
    pub texts: bool,
    /// Page properties, not the page name (EDT-032).
    pub pages: bool,
    /// Project properties, not the project name.
    pub project: bool,
    /// Unplaced functions too.
    pub unplaced: bool,
    /// Layout spaces too: their data and the 3D items in them.
    pub layout_space: bool,
    /// Only on these pages; empty: every page.
    pub on_pages: Vec<ObjectId>,
    /// Hidden project options too (MAC-029): what switched-off options hold.
    pub hidden_options: bool,
}

impl Default for Scope {
    fn default() -> Self {
        Scope {
            dt: true,
            properties: true,
            placeholders: true,
            planning: true,
            texts: true,
            pages: true,
            project: true,
            unplaced: true,
            layout_space: true,
            on_pages: Vec::new(),
            hidden_options: false,
        }
    }
}

/// One thing found (EDT-037): the object, the property and slot, and the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub id: ObjectId,
    pub key: String,
    pub slot: u16,
    pub text: String,
}

/// Lists of objects and values stored as text, not written by the user.
const DATA_OF_REFERENCES: [&str; 9] = [
    crate::connection::FEEDTHROUGHS_KEY,
    crate::connection::DEFINITION_POINTS_KEY,
    crate::cable::DEFINED_BY_KEY,
    crate::planning::DOCUMENTS_KEY,
    crate::planning::PAGES_KEY,
    crate::planning_macro::VALUES_KEY,
    crate::planning::LINK_KEY,
    crate::segments::DEFINITION_KEY,
    crate::segments::LINK_TARGET_KEY,
];

/// The texts of a macro box a search reads (EDT-035).
const MACRO_BOX_KEYS: [&str; 5] = [
    crate::macro_box::NAME_KEY,
    crate::macro_box::VERSION_KEY,
    crate::macro_box::SOURCE_PROJECT_KEY,
    crate::macro_box::SOURCE_REFERENCE_KEY,
    crate::macro_box::DESCRIPTION_KEY,
];

/// Properties never searched as "all properties" (EDT-032, EDT-035): the DT's parts, the
/// designations and names, searched as what a component is called; what names a page,
/// layout space or project; connection point descriptions; and internal references nobody
/// reads as text (the symbol a component shows, its arrangement, what a segment refers to).
fn excluded(key: &str) -> bool {
    DEVICE_BLOCKS.iter().any(|b| b.key() == key)
        || matches!(key, "page_name" | "project_name")
        || DATA_OF_REFERENCES.contains(&key)
        || [
            crate::layout_space::NAME_KEY,
            crate::terminal::DESIGNATION_KEY,
            crate::connection_data::DESIGNATION_KEY,
            crate::potential::NAME_KEY,
            crate::potential::SIGNAL_KEY,
            crate::symbol::POINT_DESIGNATION,
            crate::function::POINT_DESCRIPTION,
            crate::component::LIBRARY_KEY,
            crate::component::NUMBER_KEY,
            crate::component::VARIANT_KEY,
            crate::arrangement::KEY,
            crate::project_arrangements::REF_KEY,
        ]
        .contains(&key)
}

/// The text values of `o`'s properties, as (key, slot, text); the function definition as
/// its name, the way it is shown.
fn texts(o: &Object) -> Vec<(String, u16, String)> {
    let mut out = Vec::new();
    for (key, slot, value) in o.props.iter() {
        if key == crate::function::DEFINITION_KEY {
            if let Value::Text(k) = value
                && let Some(d) = crate::function_definitions::library().get(k)
            {
                out.push((key.to_string(), slot, d.name().to_string()));
            }
            continue;
        }
        let text = match value {
            Value::Text(t) => t.clone(),
            // Every language is searched (EDT-032: texts in all their languages).
            Value::MlText(m) => m.0.values().cloned().collect::<Vec<_>>().join(" "),
            _ => continue,
        };
        if !text.is_empty() {
            out.push((key.to_string(), slot, text));
        }
    }
    out
}

/// The page an object lies on, through its groups.
pub fn page_of(doc: &Document, o: &Object) -> Option<ObjectId> {
    let mut at = o.parent?;
    loop {
        let p = doc.get(at)?;
        if p.class == crate::props::class::PAGE {
            return Some(p.id);
        }
        at = p.parent?;
    }
}

/// Where an object stands in graphical order (EDT-037): its page's position, then top to
/// bottom, left to right. `None` off the pages.
type GraphicKey = (usize, i64, i64);

fn graphic_key(doc: &Document, o: &Object, page_order: &[ObjectId]) -> Option<GraphicKey> {
    let page = page_of(doc, o)?;
    let k = page_order.iter().position(|x| *x == page)?;
    Some(match crate::graphics::shape_of(o).map(|s| s.bounds().min) {
        Some(p) => (k, -(p.y * 1000.0) as i64, (p.x * 1000.0) as i64),
        None => (k, 0, 0),
    })
}

/// What a Go to list collects (EDT-036).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GoTo {
    /// The cross-referenced functions of the device: its placements in the electrical
    /// representations (multi-line, single-line, overview, pair cross-reference).
    CrossReferenced,
    /// Its placements in every representation type.
    AllRepresentations,
    /// Where the device's parts appear in reports (EDT-036 "part assemblies").
    PartAssemblies,
}

/// The 3D items of the device of `id` (P3D-049), itself included. An element of a model view
/// stands for the item it shows.
pub fn device_items(
    doc: &Document,
    id: ObjectId,
    c: &crate::device_tag::Completion,
) -> Vec<ObjectId> {
    let item = doc.get(id).and_then(|o| crate::model_view::item_of(doc, o));
    crate::function::device_of(doc, item.unwrap_or(id), c)
        .into_iter()
        .filter(|f| doc.get(*f).is_some_and(crate::placement3d::is_item))
        .collect()
}

/// The Go to list of `id` (EDT-036): of a function, the placed functions of its device,
/// itself included, and the report entries read from them; of an interruption point, every
/// point of its name; of a structure box, every box of its DT (EDT-028). A report entry
/// stands for the object it was read from. The model views showing the device's 3D items
/// follow (P3D-049). With [`GoTo::PartAssemblies`], the report
/// entries of the device's parts. In graphical order, then the device's 3D placements.
pub fn go_to_list(
    doc: &Document,
    id: ObjectId,
    which: GoTo,
    c: &crate::device_tag::Completion,
    page_order: &[ObjectId],
) -> Vec<ObjectId> {
    use crate::function::{Function, Representation};
    let electrical = |r: Representation| {
        matches!(
            r,
            Representation::MultiLine
                | Representation::SingleLine
                | Representation::Overview
                | Representation::PairCrossReference
        )
    };
    let Some(mut o) = doc.get(id) else {
        return Vec::new();
    };
    // EDT-038: a report entry leads to its source.
    if let Some(source) = crate::report::source_of(doc, o) {
        o = source;
    }
    if let Some(item) = crate::model_view::item_of(doc, o).and_then(|i| doc.get(i)) {
        o = item;
    }
    let id = o.id;
    // PRE-023: every placement of the segment and the functions linked to it.
    if let Some(seg) = crate::segment_graphics::segment_of(o) {
        return crate::segment_graphics::placements_of(doc, seg)
            .into_iter()
            .map(|p| p.id)
            .chain(
                crate::planning::linked_functions(doc, seg)
                    .into_iter()
                    .filter(|f| doc.get(*f).is_some_and(|f| Function(f).is_placed(doc))),
            )
            .collect();
    }
    if which == GoTo::PartAssemblies {
        let mut parts: Vec<ObjectId> = crate::function::device_of(doc, id, c)
            .into_iter()
            .flat_map(|f| crate::part_reference::references(doc, f))
            .filter_map(|r| {
                crate::part_reference::stored(
                    doc,
                    r.text(crate::part_reference::NUMBER_KEY),
                    r.text(crate::part_reference::VARIANT_KEY),
                )
            })
            .map(|p| p.id)
            .collect();
        parts.sort();
        parts.dedup();
        let mut out: Vec<(GraphicKey, ObjectId)> = parts
            .into_iter()
            .flat_map(|p| crate::report::entries_of(doc, p))
            .filter_map(|t| Some((graphic_key(doc, t, page_order)?, t.id)))
            .collect();
        out.sort();
        return out.into_iter().map(|(_, t)| t).collect();
    }
    let members: Vec<&Object> = if crate::interruption::is(o) {
        crate::interruption::group(doc, o)
    } else if o.class == crate::boxes::STRUCTURE_BOX_CLASS {
        crate::xref::same_boxes(doc, o)
    } else {
        crate::function::device_of(doc, id, c)
            .into_iter()
            .filter_map(|f| doc.get(f))
            .filter(|o| {
                which == GoTo::AllRepresentations || electrical(Function(o).representation())
            })
            .collect()
    };
    // P3D-049: the model views showing the device's 3D items.
    let items = device_items(doc, id, c);
    let views: Vec<&Object> = if items.is_empty() {
        Vec::new()
    } else {
        crate::model_view::showing(doc, &items)
            .into_iter()
            .filter_map(|v| doc.get(v))
            .collect()
    };
    // EDT-036: the report placeholders read from them.
    let entries: Vec<&Object> = members
        .iter()
        .flat_map(|m| crate::report::entries_of(doc, m.id))
        .collect();
    let members: Vec<&Object> = members.into_iter().chain(views).chain(entries).collect();
    let mut out: Vec<(GraphicKey, ObjectId)> = members
        .into_iter()
        .filter_map(|o| Some((graphic_key(doc, o, page_order)?, o.id)))
        .collect();
    out.sort();
    // EDT-036: the device's 3D placements stand on no page.
    out.into_iter().map(|(_, f)| f).chain(items).collect()
}

/// The counterpiece of `id` (EDT-038): of a pair cross-reference contact or its wired twin,
/// the other (EDT-005); of an auxiliary function, its device's main function; of a main
/// function, the main function in the pair cross-reference representation, or back from
/// it; of a structure box, its DT's main placement (EDT-028). Placed ones first.
pub fn counterpiece(
    doc: &Document,
    id: ObjectId,
    c: &crate::device_tag::Completion,
) -> Option<ObjectId> {
    use crate::function::{Function, Representation};
    let o = doc.get(id)?;
    // EDT-038: from a report page to the object an entry was read from.
    if let Some(source) = crate::report::source_of(doc, o) {
        return Some(source.id);
    }
    // P3D-049: from a model view to the 3D item shown.
    if let Some(item) = crate::model_view::item_of(doc, o) {
        return Some(item);
    }
    if o.class == crate::boxes::STRUCTURE_BOX_CLASS {
        return crate::xref::same_boxes(doc, o)
            .into_iter()
            .find(|b| b.id != id && crate::xref::is_main_placement(b))
            .map(|b| b.id);
    }
    if crate::segment_graphics::is(o) {
        return crate::segment_graphics::counterpiece(doc, o);
    }
    if let Some(partner) = crate::xref::pair_partner(doc, o, c) {
        return Some(partner);
    }
    let f = Function::of(o)?;
    let pair = |x: &Function| x.representation() == Representation::PairCrossReference;
    let mut candidates: Vec<&Object> = crate::function::device_of(doc, id, c)
        .into_iter()
        .filter(|x| *x != id)
        .filter_map(|x| doc.get(x))
        .filter(|x| {
            let g = Function(x);
            g.is_main() && (!f.is_main() || pair(&g) != pair(&f))
        })
        .collect();
    // An auxiliary's main function is the schematic one before its pair partner.
    candidates.sort_by_key(|x| (!Function(x).is_placed(doc), pair(&Function(x))));
    candidates.first().map(|x| x.id).or_else(|| {
        // PRE-023: the planning object it is linked to.
        let seg = crate::planning::linked_segment(o)?;
        crate::segment_graphics::placements_of(doc, seg)
            .first()
            .map(|p| p.id)
    })
}

/// A text a search reads: the property, its slot and the text.
type Read = (String, u16, String);

/// What component `o` is called, when the term matches it (EDT-035: DT/designation).
fn names(
    o: &Object,
    dt: &DtTerm,
    pattern: &Pattern,
    c: &crate::device_tag::Completion,
) -> Vec<Read> {
    let own = |keys: &[&str]| -> Vec<Read> {
        texts(o)
            .into_iter()
            .filter(|(k, _, t)| keys.contains(&k.as_str()) && pattern.matches(t))
            .collect()
    };
    let tag = |text: String| (Block::Device.key().to_string(), 0, text);
    match o.class.as_str() {
        crate::function::CLASS => {
            let mut out = own(&[crate::plc::ADDRESS_KEY]);
            if dt.matches(o, c) {
                out.insert(0, tag(crate::function::Function(o).device_tag(&c.syntax)));
            }
            out
        }
        crate::interruption::CLASS if dt.matches(o, c) => {
            vec![tag(crate::interruption::name_text(o, &c.syntax))]
        }
        // A definition point in a cable finds the cable, by the DT it gives.
        crate::definition_point::CLASS => {
            let mut out = own(&[crate::connection_data::DESIGNATION_KEY]);
            if crate::cable::passes_dt(o) && dt.matches(o, c) {
                out.push(tag(crate::device_tag::full(
                    &crate::device_tag::blocks_of(o),
                    &c.syntax,
                )));
            }
            out
        }
        crate::potential::CLASS => own(&[crate::potential::NAME_KEY, crate::potential::SIGNAL_KEY]),
        _ => Vec::new(),
    }
}

/// The texts of `o` the scope reads that match (EDT-035).
fn matching(
    o: &Object,
    scope: &Scope,
    dt: &DtTerm,
    pattern: &Pattern,
    c: &crate::device_tag::Completion,
) -> Vec<Read> {
    use crate::props::class;
    let of = |wanted: &dyn Fn(&str) -> bool| -> Vec<Read> {
        texts(o)
            .into_iter()
            .filter(|(k, _, t)| wanted(k) && pattern.matches(t))
            .collect()
    };
    let all = |k: &str| !excluded(k);
    match o.class.as_str() {
        crate::function::CLASS
        | crate::interruption::CLASS
        | crate::definition_point::CLASS
        | crate::potential::CLASS => {
            let mut out = Vec::new();
            if scope.dt {
                out = names(o, dt, pattern, c);
            }
            if scope.properties {
                // An address found as such is one entry.
                let more = of(&|k| all(k) && !(scope.dt && k == crate::plc::ADDRESS_KEY));
                out.extend(more);
            }
            out
        }
        crate::macro_box::CLASS if scope.properties => of(&|k| MACRO_BOX_KEYS.contains(&k)),
        crate::placeholder::CLASS => {
            let mut out = Vec::new();
            if scope.properties {
                out = of(&|k| k == crate::placeholder::NAME_KEY);
            }
            if scope.placeholders {
                let texts = crate::placeholder::Data::of(o).texts();
                out.extend(
                    (0u16..)
                        .zip(texts)
                        .filter(|(_, t)| pattern.matches(t))
                        .map(|(k, t)| (crate::placeholder::DATA_KEY.to_string(), k, t)),
                );
            }
            out
        }
        crate::segments::CLASS if scope.planning => of(&all),
        class::TEXT if scope.texts => of(&|k| k == crate::text::CONTENT_KEY),
        class::PAGE if scope.pages => of(&all),
        class::PROJECT if scope.project => of(&all),
        crate::layout_space::CLASS if scope.layout_space => of(&all),
        _ => Vec::new(),
    }
}

/// Searches `doc` for `term` (EDT-032…035): hits in graphical order, page by page (top to
/// bottom, left to right), then the unplaced functions, the layout spaces, the
/// pre-planning, the page data in page order and the project data (EDT-037).
pub fn search(
    doc: &Document,
    term: &str,
    match_case: bool,
    whole: bool,
    scope: &Scope,
    c: &crate::device_tag::Completion,
    page_order: &[ObjectId],
) -> Vec<Hit> {
    use crate::props::class;
    let pattern = Pattern::new(term, match_case, whole);
    let dt = DtTerm::new(term, &c.syntax, match_case, whole);
    let in_location = |o: &Object| {
        let page = match o.class.as_str() {
            class::PAGE => Some(o.id),
            _ => page_of(doc, o),
        };
        match page {
            Some(p) => scope.on_pages.is_empty() || scope.on_pages.contains(&p),
            None if crate::placement3d::is_item(o) => scope.layout_space,
            None => o.class != crate::function::CLASS || scope.unplaced,
        }
    };
    // MAC-029: what switched-off options hold only when the search location asks for it.
    let hidden = crate::options::Hidden::of(doc);
    let mut placed: Vec<(GraphicKey, Hit)> = Vec::new();
    let mut rest: Vec<Hit> = Vec::new();
    for o in doc.iter() {
        if (!scope.hidden_options && hidden.hides(doc, o)) || !in_location(o) {
            continue;
        }
        let hits = matching(o, scope, &dt, &pattern, c)
            .into_iter()
            .map(|(key, slot, text)| Hit {
                id: o.id,
                key,
                slot,
                text,
            });
        match graphic_key(doc, o, page_order) {
            Some(k) => placed.extend(hits.map(|h| (k, h))),
            None => rest.extend(hits),
        }
    }
    placed.sort_by_key(|(k, h)| (*k, h.id));
    // After the page objects: the unplaced functions, the layout spaces, the pre-planning,
    // then page data in page order, then project data.
    let rank = |h: &Hit| match doc.get(h.id).map(|o| (o, o.class.as_str())) {
        Some((o, _)) if crate::placement3d::is_item(o) => (1, 0),
        Some((_, crate::function::CLASS)) => (0, 0),
        Some((_, crate::layout_space::CLASS)) => (1, 0),
        Some((_, crate::segments::CLASS)) => (2, 0),
        Some((_, class::PAGE)) => (
            3,
            page_order
                .iter()
                .position(|x| *x == h.id)
                .unwrap_or(usize::MAX),
        ),
        _ => (4, 0),
    };
    rest.sort_by_key(rank);
    placed.into_iter().map(|(.., h)| h).chain(rest).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(term: &str, text: &str) -> bool {
        Pattern::new(term, false, false).matches(text)
    }

    /// A project with one page, coil K1 on it with two contacts, its pair partner, an
    /// unplaced contact and a P&I placement: (doc, page, [coil, contact, contact, pair,
    /// unplaced, p&i]).
    fn device_k1() -> (Document, ObjectId, Vec<ObjectId>) {
        use crate::function::{REPRESENTATION_KEY, Representation, create};
        use crate::identifier::Block;
        const COIL: &str = "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general";
        const NO: &str = "electrical_engineering/coils_contacts_and_protective_circuits/no_contact/no_contact_2_connection_points/no_auxiliary_contact";
        let c = crate::device_tag::Completion::default();
        let mut doc = Document::new();
        let root = Object::new(crate::props::class::PROJECT);
        let root_id = root.id;
        doc.insert(root);
        let mut page = Object::new(crate::props::class::PAGE);
        page.parent = Some(root_id);
        let page_id = page.id;
        doc.insert(page);
        let tag = [(Block::Device, "K1".to_string())];
        let mut ids = Vec::new();
        for (def, parent, repr) in [
            (COIL, page_id, Representation::MultiLine),
            (NO, page_id, Representation::MultiLine),
            (NO, page_id, Representation::MultiLine),
            (COIL, page_id, Representation::PairCrossReference),
            (NO, root_id, Representation::MultiLine),
            (COIL, page_id, Representation::PAndI),
        ] {
            let (id, changes) = create(&doc, parent, def, &tag, &c).unwrap();
            for ch in changes {
                if let crate::command::Change::Insert(mut o) = ch {
                    o.props
                        .insert_raw(REPRESENTATION_KEY, 0, Value::Int(repr.code()));
                    // Each representation has its own main function.
                    if def == COIL {
                        o.props
                            .insert_raw(crate::function::MAIN_KEY, 0, Value::Bool(true));
                    }
                    doc.insert(o);
                }
            }
            ids.push(id);
        }
        (doc, page_id, ids)
    }

    #[test]
    fn go_to_lists_hold_the_device_placements() {
        // EDT-036 acceptance: cross-referenced on a contact lists the coil, all contacts and
        // itself; all representation types adds the P&I placement. Unplaced ones never.
        let (doc, page, ids) = device_k1();
        let c = crate::device_tag::Completion::default();
        let mut cross = go_to_list(&doc, ids[1], GoTo::CrossReferenced, &c, &[page]);
        cross.sort();
        let mut want = vec![ids[0], ids[1], ids[2], ids[3]];
        want.sort();
        assert_eq!(cross, want);
        let all = go_to_list(&doc, ids[1], GoTo::AllRepresentations, &c, &[page]);
        assert_eq!(all.len(), 5);
        assert!(all.contains(&ids[5]) && !all.contains(&ids[4]));
    }

    #[test]
    fn the_counterpiece_of_a_contact_is_its_coil() {
        // EDT-038 acceptance; a main function's counterpiece is its pair partner and back.
        let (doc, _, ids) = device_k1();
        let c = crate::device_tag::Completion::default();
        assert_eq!(counterpiece(&doc, ids[1], &c), Some(ids[0]));
        assert_eq!(counterpiece(&doc, ids[4], &c), Some(ids[0]), "unplaced too");
        assert_eq!(counterpiece(&doc, ids[0], &c), Some(ids[3]));
        assert_eq!(counterpiece(&doc, ids[3], &c), Some(ids[0]));
    }

    #[test]
    fn wildcards_sets_and_literal_brackets() {
        // EDT-034 acceptance: "wa*" finds wax and wait; "[?]" a literal question mark.
        assert!(found("wa*", "wax") && found("wa*", "wait"));
        assert!(
            !Pattern::new("wa*", false, true).matches("swax"),
            "whole text"
        );
        assert!(found("[?]", "Is it?"));
        assert!(!found("[?]", "It is"));
        assert!(found("K?", "K1"));
        assert!(found("K#", "K7") && !found("K#", "KA"));
        assert!(found("[a-c]x", "bx") && !found("[a-c]x", "dx"));
        assert!(found("[!a-c]x", "dx") && !found("[!a-c]x", "ax"));
        assert!(found("[*]", "5 * 3") && !found("[*]", "5 x 3"));
        assert!(found("[[]", "a[1]"));
        assert!(found("a]", "a]"), "] needs no brackets");
        assert!(found("[-a]", "-"), "a hyphen first stands for itself");
    }

    #[test]
    fn words_keep_their_order_and_case_is_optional() {
        // EDT-032 acceptance: "Enclosure control" finds that phrase, not reordered words.
        assert!(found("Enclosure control", "The enclosure control system"));
        assert!(!found("Enclosure control", "control system in enclosure"));
        // EDT-035 acceptance: whole texts only, "Motor" does not match "DC motor".
        assert!(!Pattern::new("Motor", false, true).matches("DC motor"));
        assert!(Pattern::new("Motor", false, true).matches("motor"));
        assert!(
            !Pattern::new("Motor", true, false).matches("DC motor"),
            "match case"
        );
        assert!(Pattern::new("Motor", true, false).matches("Motor protection"));
    }

    #[test]
    fn a_dt_with_structure_must_be_complete_from_the_right() {
        // EDT-033 acceptance: "=A++OO+O-K1" finds K1 in that structure, "=A-K1" none,
        // "=A++O*+O-K1" none; without structure the device part alone is searched.
        let mut c = crate::device_tag::Completion::default();
        let mut o = Object::new(crate::function::CLASS);
        for (b, v) in [
            (Block::FunctionDesignation, "A"),
            (Block::InstallationSite, "OO"),
            (Block::LocationDesignation, "O"),
            (Block::Device, "K1"),
        ] {
            o.props.insert_raw(b.key(), 0, Value::Text(v.into()));
        }
        // The devices use function, installation site and location.
        let scheme = crate::device_structure::DeviceScheme::identifying(&[
            Block::FunctionDesignation,
            Block::InstallationSite,
            Block::LocationDesignation,
        ]);
        for cat in crate::device_structure::DeviceCategory::ALL {
            c.structures.set(cat, scheme.clone());
        }
        let s = c.syntax.clone();
        let term = |t: &str| DtTerm::new(t, &s, false, true);
        assert!(term("=A++OO+O-K1").matches(&o, &c));
        assert!(term("++OO+O-K1").matches(&o, &c));
        assert!(term("+O-K1").matches(&o, &c));
        assert!(!term("=A-K1").matches(&o, &c), "incomplete");
        assert!(matches!(term("=A++O*+O-K1"), DtTerm::Invalid));
        assert!(!term("+X-K1").matches(&o, &c), "another location");
        assert!(term("K1").matches(&o, &c));
        assert!(
            term("+O-K?").matches(&o, &c),
            "a placeholder in the device part"
        );
    }

    #[test]
    fn hits_come_in_graphical_order_with_the_unplaced_last() {
        // EDT-037 acceptance: unplaced functions come after every page object; on a page,
        // top to bottom.
        use crate::command::Change;
        use seized_geom::Point;
        let mut doc = Document::new();
        let root = Object::new(crate::props::class::PROJECT);
        let root_id = root.id;
        doc.insert(root);
        let mut page = Object::new(crate::props::class::PAGE);
        page.parent = Some(root_id);
        page.props
            .insert_raw("page_description", 0, Value::Text("Motor page".into()));
        let page_id = page.id;
        doc.insert(page);
        let text = |y: f64, content: &str| {
            let (_, c) = crate::text::new_text(
                page_id,
                Point::new(10.0, y),
                [(
                    crate::text::CONTENT_KEY,
                    Value::MlText(crate::value::MlText::single(
                        crate::value::Lang::new("en"),
                        content,
                    )),
                )],
            );
            let Change::Insert(o) = c else { unreachable!() };
            o
        };
        let low = text(20.0, "Motor low");
        let high = text(200.0, "Motor high");
        let (low_id, high_id) = (low.id, high.id);
        doc.insert(low);
        doc.insert(high);
        let mut unplaced = Object::new(crate::function::CLASS);
        unplaced.parent = Some(root_id);
        unplaced.props.insert_raw(
            crate::function::FUNCTION_TEXT_KEY,
            0,
            Value::Text("Motor drive".into()),
        );
        let unplaced_id = unplaced.id;
        doc.insert(unplaced);
        let c = crate::device_tag::Completion::default();
        let hits = search(
            &doc,
            "motor",
            false,
            false,
            &Scope::default(),
            &c,
            &[page_id],
        );
        let ids: Vec<ObjectId> = hits.iter().map(|h| h.id).collect();
        assert_eq!(ids, [high_id, low_id, unplaced_id, page_id], "{hits:?}");
        let only_texts = Scope {
            properties: false,
            pages: false,
            unplaced: false,
            ..Scope::default()
        };
        let hits = search(&doc, "motor", false, false, &only_texts, &c, &[page_id]);
        assert_eq!(hits.len(), 2);
        assert!(
            search(
                &doc,
                "Motor",
                false,
                true,
                &Scope::default(),
                &c,
                &[page_id]
            )
            .is_empty(),
            "whole texts"
        );
    }

    #[test]
    fn matches_are_replaced_where_they_are() {
        // EDT-040: "Motor" with "Drive" changes the matching part; a wildcard takes the
        // shortest match; whole texts change entirely.
        let p = Pattern::new("motor", false, false);
        assert_eq!(
            p.replace("Motor protection, motor", "Drive").unwrap(),
            "Drive protection, Drive"
        );
        assert_eq!(p.replace("Pump", "Drive"), None);
        let w = Pattern::new("K?", false, false);
        assert_eq!(w.replace("K1 and K2", "X").unwrap(), "X and X");
        let star = Pattern::new("a*b", false, false);
        assert_eq!(star.replace("a1b a2b", "c").unwrap(), "c c", "shortest");
        assert_eq!(
            Pattern::new("motor", false, true)
                .replace("Motor", "Drive")
                .unwrap(),
            "Drive"
        );
        assert_eq!(
            Pattern::new("Motor", true, false)
                .replace("motor Motor", "X")
                .unwrap(),
            "motor X"
        );
    }

    #[test]
    fn internal_keys_are_not_searched_and_definitions_by_name() {
        // EDT-035: all properties as users see them; a function definition's key is not
        // text, its name is.
        let mut o = Object::new(crate::function::CLASS);
        o.props.insert_raw(
            crate::function::DEFINITION_KEY,
            0,
            Value::Text(
                "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general"
                    .into(),
            ),
        );
        o.props.insert_raw(
            crate::component::LIBRARY_KEY,
            0,
            Value::Text("IEC_Symbol".into()),
        );
        let found: Vec<String> = texts(&o)
            .into_iter()
            .filter(|(k, ..)| !excluded(k))
            .map(|(.., t)| t)
            .collect();
        assert_eq!(found, ["Coil, general"]);
    }

    #[test]
    fn everything_with_a_name_is_found_where_the_scope_says() {
        // EDT-035: terminals as DT:terminal, interruption points, connection and potential
        // definition points, PLC addresses, macro boxes, placeholder objects, pre-planning
        // and layout spaces, each under its own check box.
        use crate::placeholder as ph;
        let (mut doc, page, ids) = device_k1();
        let c = crate::device_tag::Completion::default();
        let root = doc.get(page).unwrap().parent.unwrap();
        let mut set = |id: ObjectId, key: &str, slot: u16, text: &str| {
            let change = crate::command::Change::SetProp {
                id,
                key: key.into(),
                slot,
                value: Some(Value::Text(text.into())),
            };
            crate::compress::apply_to(&mut doc, &change);
        };
        set(ids[0], crate::symbol::POINT_DESIGNATION, 2, "A2");
        set(ids[1], crate::plc::ADDRESS_KEY, 0, "I0.7");
        let mut add = |class: &str, parent: ObjectId, props: &[(&str, &str)]| {
            let mut o = Object::new(class);
            o.parent = Some(parent);
            for (k, v) in props {
                o.props.insert_raw(k, 0, Value::Text((*v).into()));
            }
            let id = o.id;
            doc.insert(o);
            id
        };
        let interruption = add(
            crate::interruption::CLASS,
            page,
            &[(Block::Device.key(), "L1")],
        );
        let point = add(
            crate::definition_point::CLASS,
            page,
            &[(crate::connection_data::DESIGNATION_KEY, "W17")],
        );
        let potential = add(
            crate::potential::CLASS,
            page,
            &[(crate::potential::NAME_KEY, "24V")],
        );
        let macro_box = add(
            crate::macro_box::CLASS,
            page,
            &[(crate::macro_box::NAME_KEY, "Feeder")],
        );
        let data = ph::Data {
            variables: vec![ph::Variable {
                name: "Size".into(),
                modifiable: false,
            }],
            sets: vec![ph::ValueSet {
                name: "Small".into(),
                values: [("Size".to_string(), "Mini".to_string())].into(),
            }],
            ..Default::default()
        };
        let placeholder = add(
            ph::CLASS,
            page,
            &[(ph::NAME_KEY, "Rating"), (ph::DATA_KEY, &data.to_text())],
        );
        let segment = add(
            crate::segments::CLASS,
            root,
            &[(crate::segments::DESIGNATION_KEY, "Boiler")],
        );
        let space = add(
            crate::layout_space::CLASS,
            root,
            &[(crate::layout_space::DESCRIPTION_KEY, "Cabinet door")],
        );
        let find = |term: &str, scope: &Scope| -> Vec<ObjectId> {
            search(&doc, term, false, true, scope, &c, &[page])
                .into_iter()
                .map(|h| h.id)
                .collect()
        };
        let none = Scope {
            dt: false,
            properties: false,
            placeholders: false,
            planning: false,
            layout_space: false,
            texts: false,
            pages: false,
            project: false,
            ..Default::default()
        };
        let named = Scope {
            dt: true,
            ..none.clone()
        };
        let properties = Scope {
            properties: true,
            ..none.clone()
        };
        let placeholders = Scope {
            placeholders: true,
            ..none.clone()
        };
        let planning = Scope {
            planning: true,
            ..none.clone()
        };
        let spaces = Scope {
            layout_space: true,
            ..none.clone()
        };
        for (term, scope, id) in [
            ("K1:A2", &named, ids[0]),
            ("I0.7", &named, ids[1]),
            ("L1", &named, interruption),
            ("W17", &named, point),
            ("24V", &named, potential),
            ("Feeder", &properties, macro_box),
            ("Rating", &properties, placeholder),
            ("Size", &placeholders, placeholder),
            ("Small", &placeholders, placeholder),
            ("Mini", &placeholders, placeholder),
            ("Boiler", &planning, segment),
            ("Cabinet door", &spaces, space),
        ] {
            assert_eq!(find(term, scope), [id], "{term}");
            assert_eq!(find(term, &Scope::default()), [id], "{term} by default");
            assert!(find(term, &none).is_empty(), "{term} without its scope");
        }
        // A plain number is not a connection point.
        assert!(find("A2", &named).is_empty());
        // EDT-040: the value set renamed stays the one assigned last; a variable's name,
        // which expressions refer to, stays.
        let mut o = doc.get(placeholder).unwrap().clone();
        o.props
            .insert_raw(ph::LAST_SET_KEY, 0, Value::Text("Small".into()));
        assert_eq!(data.texts(), ["Size", "Small", "Mini"]);
        assert!(data.clone().set_text(&o, 0, "Width").is_none());
        let changes = data.set_text(&o, 1, "Compact").unwrap();
        assert!(changes.contains(&crate::command::Change::set(
            placeholder,
            ph::LAST_SET_KEY,
            Value::Text("Compact".into()),
        )));
    }
}
