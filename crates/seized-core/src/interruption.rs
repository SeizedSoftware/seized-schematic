//! Interruption points (T4.6, ADR-0045; spec CON-016…021, EDT-008, EDT-016).
//!
//! An interruption point continues a connection on another page. It is a connection symbol
//! of the special library ([`crate::connection_symbol::INTERRUPTION_POINT`]) placed as an
//! object of its own class: one connection point at its insertion point, facing the line
//! that ends there, and a device tag like a function's, whose full form is its *name*.
//! Points of one name pair up (CON-016): when one of them is the star source, every other
//! pairs with it; otherwise, in their order (sort code, then page, row and column), the
//! first with the second, the third with the fourth, and so on. Roles are derived: the star
//! source or the first of a pair is the source.
//!
//! The connection update tracks from function points to interruption points (open ends) and
//! joins the ends reached at paired points into one connection spanning both pages (ADR-0037).
//! Cross-references show where the partner lies: `/page.column`, formatted by the project
//! settings of EDT-016.

use crate::command::Change;
use crate::identifier::{Block, DEVICE_BLOCKS};
use crate::object::{Document, Object, ObjectId};
use crate::page::{PageRef, PageStructure};
use crate::symbol::{Symbol, VariantName};
use crate::value::Value;
use seized_geom::{Point, Shape};
use std::rc::Rc;

pub const CLASS: &str = "interruption_point";
/// The sort code (CON-017): 100 sorts by page, row and column; lower first; 0 marks a source.
pub const SORT_KEY: &str = "sort_code_interruption_point";
pub const DESCRIPTION_KEY: &str = "interruption_point_description";
/// The point is the source of a star (CON-016, EDT-008).
pub const STAR_KEY: &str = "star_source";
/// The point shows cross-references to all other points of its name (CON-016).
pub const ALL_KEY: &str = "display_all_cross_references";
/// The default sort code.
pub const DEFAULT_SORT: i64 = 100;

/// Project settings of interruption point cross-references (EDT-016).
pub const DISPLAY_SETTING: &str = "project.cross_references.interruption_points.display";
pub const PAGE_NAMES_ONLY_SETTING: &str =
    "project.cross_references.interruption_points.page_names_only";
pub const FULL_STRUCTURE_SETTING: &str =
    "project.cross_references.interruption_points.full_structure";
pub const BY_COLUMN_SETTING: &str = "project.cross_references.interruption_points.by_column";
pub const PER_LINE_SETTING: &str = "project.cross_references.interruption_points.per_line";
pub const SEPARATOR_SETTING: &str = "project.cross_references.interruption_points.separator";
/// PRJ-033: device boxes pass their structure on to interruption points.
pub const FROM_DEVICE_BOXES_SETTING: &str = crate::boxes::INTERRUPTION_POINTS;

pub const TARGET_AT_PAIR_SETTING: &str =
    "project.cross_references.interruption_points.target_at_pair";
pub const TARGET_AT_STAR_SETTING: &str =
    "project.cross_references.interruption_points.target_at_star";
pub const TARGET_BELOW_SETTING: &str = "project.cross_references.interruption_points.target_below";

/// How cross-references of interruption points are written (EDT-016).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XrefSettings {
    pub display: bool,
    /// A star source's list runs down in columns, else along rows.
    pub by_column: bool,
    /// References per row (or column) of a star source's list.
    pub per_line: usize,
    /// Before each reference.
    pub separator: String,
    /// How a location is written: the project's separators, rows and their order
    /// (EDT-015), with the page names only (column and row left out) or the full structure
    /// identifiers as this page of settings chooses.
    pub format: crate::xref::Format,
    /// The functions the connection reaches beyond a pair's partner, or each point of a
    /// star, are shown with its reference; below it, else beside it.
    pub target_at_pair: bool,
    pub target_at_star: bool,
    pub target_below: bool,
    /// On fluid pages the reference is written as ISO 1219-2 asks (FLU-035): the project
    /// tags its fluid devices after that standard.
    pub iso_1219: bool,
}

impl Default for XrefSettings {
    fn default() -> Self {
        XrefSettings {
            display: true,
            by_column: false,
            per_line: 4,
            separator: "/".into(),
            format: crate::xref::Format {
                before_page: String::new(),
                abbreviate: false,
                ..crate::xref::Format::default()
            },
            target_at_pair: false,
            target_at_star: false,
            target_below: false,
            iso_1219: false,
        }
    }
}

impl XrefSettings {
    pub fn from_settings(s: &crate::settings::Settings) -> Self {
        let general = crate::xref::Format::from_settings(s);
        XrefSettings {
            display: s.bool(DISPLAY_SETTING),
            by_column: s.bool(BY_COLUMN_SETTING),
            per_line: usize::try_from(s.int(PER_LINE_SETTING)).unwrap_or(4).max(1),
            separator: s.text(SEPARATOR_SETTING),
            format: crate::xref::Format {
                before_page: String::new(),
                page_column: general.page_column,
                column_row: general.column_row,
                rows: general.rows,
                swap: general.swap,
                full_structure: s.bool(FULL_STRUCTURE_SETTING),
                abbreviate: false,
                page: crate::xref::PageShown::Always,
                keep_page_separator: false,
                page_only: s.bool(PAGE_NAMES_ONLY_SETTING),
                parentheses: false,
                abbreviate_dts: general.abbreviate_dts,
                suppress_document_type_separator: general.suppress_document_type_separator,
            },
            target_at_pair: s.bool(TARGET_AT_PAIR_SETTING),
            target_at_star: s.bool(TARGET_AT_STAR_SETTING),
            target_below: s.bool(TARGET_BELOW_SETTING),
            iso_1219: s.bool(crate::fluid_tag::MEDIA_CODE_SETTING),
        }
    }
}

/// Whether `o` is an interruption point.
pub fn is(o: &Object) -> bool {
    o.class == CLASS
}

/// Its name: its full DT's blocks, what pairs points (CON-016, EDT-008). Empty for a point
/// without a DT, which pairs with nothing.
pub fn name(o: &Object) -> Vec<(Block, String)> {
    crate::device_tag::blocks_of(o)
}

/// Its name as text, in `syntax`.
pub fn name_text(o: &Object, syntax: &crate::identifier::Syntax) -> String {
    crate::device_tag::full(&name(o), syntax)
}

fn has_name(o: &Object) -> bool {
    name(o).iter().any(|(_, v)| !v.is_empty())
}

pub fn sort_code(o: &Object) -> i64 {
    o.get(SORT_KEY)
        .and_then(Value::as_int)
        .unwrap_or(DEFAULT_SORT)
}

pub fn is_star_source(o: &Object) -> bool {
    matches!(o.get(STAR_KEY), Some(Value::Bool(true)))
}

/// The placed interruption points of the project.
pub fn all(doc: &Document) -> impl Iterator<Item = &Object> {
    doc.of_class(CLASS).filter(|o| {
        o.parent
            .and_then(|p| doc.get(p))
            .is_some_and(|p| p.class == crate::props::class::PAGE)
    })
}

/// The points named like `o`, `o` included, in their order (CON-021): sort code, then page
/// order, then higher first and further left; ids make it total.
pub fn group<'a>(doc: &'a Document, o: &Object) -> Vec<&'a Object> {
    if !has_name(o) {
        return doc.get(o.id).into_iter().collect();
    }
    let key = name(o);
    let mut v: Vec<&Object> = all(doc).filter(|p| name(p) == key).collect();
    sort(doc, &mut v);
    v
}

/// Sorts points of one name into their order (CON-021).
pub fn sort(doc: &Document, v: &mut [&Object]) {
    let mut pages: Vec<PageRef<'_>> = v
        .iter()
        .filter_map(|o| o.parent.and_then(|p| doc.get(p)))
        .map(PageRef)
        .collect();
    pages.dedup_by_key(|p| p.id());
    crate::page::sort_pages(doc, &mut pages, &PageStructure::default());
    let rank = |o: &Object| {
        o.parent
            .and_then(|p| pages.iter().position(|q| q.id() == p))
            .unwrap_or(usize::MAX)
    };
    let at = |o: &Object| crate::component::insertion_point(o).unwrap_or_default();
    v.sort_by(|a, b| {
        sort_code(a)
            .cmp(&sort_code(b))
            .then(rank(a).cmp(&rank(b)))
            .then(at(b).y.total_cmp(&at(a).y))
            .then(at(a).x.total_cmp(&at(b).x))
            .then(a.id.cmp(&b.id))
    });
}

/// The pairs of a group in order (CON-016): with a star source, it with every other; else
/// first with second, third with fourth. A last point without a partner is an open end.
pub fn pairs<'a>(group: &[&'a Object]) -> Vec<(&'a Object, &'a Object)> {
    if let Some(star) = group.iter().find(|o| is_star_source(o)) {
        return group
            .iter()
            .filter(|o| o.id != star.id)
            .map(|o| (*star, *o))
            .collect();
    }
    group
        .as_chunks::<2>()
        .0
        .iter()
        .map(|[a, b]| (*a, *b))
        .collect()
}

/// Every pair of the project's points (CON-016).
pub fn all_pairs(doc: &Document) -> Vec<(ObjectId, ObjectId)> {
    let mut done: std::collections::BTreeSet<ObjectId> = Default::default();
    let mut out = Vec::new();
    for o in all(doc) {
        if done.contains(&o.id) {
            continue;
        }
        let group = group(doc, o);
        done.extend(group.iter().map(|g| g.id));
        out.extend(pairs(&group).into_iter().map(|(a, b)| (a.id, b.id)));
    }
    out
}

/// The points `o` pairs with: the star source, the star source's targets, or its chain
/// partner.
pub fn partners<'a>(doc: &'a Document, o: &Object) -> Vec<&'a Object> {
    pairs(&group(doc, o))
        .into_iter()
        .filter_map(|(a, b)| {
            if a.id == o.id {
                Some(b)
            } else if b.id == o.id {
                Some(a)
            } else {
                None
            }
        })
        .collect()
}

/// Whether `o` is a source (CON-016: derived): the star source, or the first of its pair.
pub fn is_source(doc: &Document, o: &Object) -> bool {
    pairs(&group(doc, o)).iter().any(|(a, _)| a.id == o.id)
}

/// The points that lack a counterpart (CON-016): named, but paired with none. The check
/// run of Phase 5 reports them.
pub fn missing_counterparts(doc: &Document) -> Vec<ObjectId> {
    all(doc)
        .filter(|o| has_name(o) && partners(doc, o).is_empty())
        .map(|o| o.id)
        .collect()
}

/// Where `o` lies, for cross-references (EDT-016): its page's name (with its structure
/// identifiers when the settings say so), then the plot frame column (and row) holding it
/// unless page names only are shown.
pub fn location(doc: &Document, o: &Object, st: &PageStructure, x: &XrefSettings) -> String {
    crate::xref::location(doc, o, None, st, &x.format)
}

/// The functions the connections through point `o` reach on its page (EDT-016 "display
/// target"): their DTs with the connection point, e.g. `-K1:A1`.
pub fn targets(
    doc: &Document,
    o: &Object,
    st: &PageStructure,
    f: &crate::xref::Format,
    from: Option<&Object>,
) -> Vec<String> {
    let Some(page) = o.parent else {
        return Vec::new();
    };
    // EDT-015: abbreviated against the page the reference is shown on (`from`), unless
    // pages are named in full.
    let abbreviate = f.abbreviate_dts && !f.full_structure;
    let context = crate::device_tag::Context::of_page(from);
    let mut out: Vec<String> = crate::connection::page_halves(doc, page, &Default::default())
        .into_iter()
        .filter(|h| h.open_end == o.id)
        .filter_map(|h| {
            let f = doc.get(h.end.function)?;
            let dt = if abbreviate {
                crate::device_tag::displayed(
                    &crate::device_tag::blocks_of(f),
                    &context,
                    &st.syntax,
                    &crate::device_tag::DtSettings::default(),
                )
            } else {
                crate::function::Function(f).device_tag(&st.syntax)
            };
            let point = f
                .props
                // Connection points count from 1, as their designation slots do.
                .get(crate::symbol::POINT_DESIGNATION, h.end.point as u16)
                .and_then(Value::as_text)
                .unwrap_or("");
            Some(if point.is_empty() {
                dt
            } else {
                format!("{dt}:{point}")
            })
        })
        .collect();
    out.dedup();
    out
}

/// The cross-reference shown at `o` (CON-016, EDT-008, EDT-016): its partners' locations; a
/// star source's, or one asking for all, list every other point of its name, `per_line` to
/// a row (or a column). With the settings, each reference shows the functions its point
/// reaches. Empty while the project shows none.
pub fn cross_reference(doc: &Document, o: &Object, st: &PageStructure, x: &XrefSettings) -> String {
    if !x.display || !has_name(o) {
        return String::new();
    }
    let external = o.text(crate::xref::EXTERNAL_KEY);
    let group = group(doc, o);
    // PRJ-079: a pair's counterpart may be in the original project; what the points left in
    // the subproject pair it with instead is not its counterpart.
    let shown = if external.is_empty() || refers_to_all(o) {
        referenced(doc, o)
    } else {
        Vec::new()
    };
    let star = group.iter().any(|p| is_star_source(p));
    let with_targets = if star {
        x.target_at_star
    } else {
        x.target_at_pair
    };
    let iso = x.iso_1219 && on_fluid_page(doc, o);
    let refs: Vec<String> = shown
        .iter()
        .map(|p| {
            if let Some(r) = iso.then(|| iso_1219_location(doc, p)).flatten() {
                return r;
            }
            let mut r = format!("{}{}", x.separator, location(doc, p, st, x));
            let reached = if with_targets {
                targets(doc, p, st, &x.format, o.parent.and_then(|q| doc.get(q)))
            } else {
                Vec::new()
            };
            if !reached.is_empty() {
                r.push(if x.target_below { '\n' } else { ' ' });
                r.push_str(&reached.join(", "));
            }
            r
        })
        .collect();
    let refs = crate::xref::with_external(refs, external);
    crate::xref::layout(&refs, x.per_line, x.by_column)
}

/// The reference ISO 1219-2 writes behind the name of a point on a fluid page (FLU-035):
/// `-P4-B/2` for a counterpart on the pneumatic page 4, row B, column 2.
fn iso_1219_location(doc: &Document, o: &Object) -> Option<String> {
    let page = doc.get(o.parent?)?;
    let at = crate::component::insertion_point(o)?;
    let trade = crate::trade::of_page(page).and_then(crate::fluid_tag::media_code);
    Some(format!(
        "-{}{}-{}/{}",
        trade.unwrap_or_default(),
        crate::page::PageRef(page).name(),
        crate::plot_frame::row_at(doc, page, at.y),
        crate::plot_frame::column_at(doc, page, at.x),
    ))
}

fn on_fluid_page(doc: &Document, o: &Object) -> bool {
    o.parent
        .and_then(|p| doc.get(p))
        .filter(|p| p.class == crate::props::class::PAGE)
        .is_some_and(|p| {
            crate::page::PageRef(p).page_type() == crate::page::PageType::FluidSchematic
        })
}

/// Whether `o` refers to every other point of its name: a star source, or one asked to.
fn refers_to_all(o: &Object) -> bool {
    is_star_source(o) || matches!(o.get(ALL_KEY), Some(Value::Bool(true)))
}

/// The points `o` refers to, in their order.
pub fn referenced<'a>(doc: &'a Document, o: &Object) -> Vec<&'a Object> {
    if refers_to_all(o) {
        let mut all = group(doc, o);
        all.retain(|p| p.id != o.id);
        all
    } else {
        partners(doc, o)
    }
}

/// How a new interruption point is placed.
#[derive(Debug, Clone, PartialEq)]
pub struct Placement {
    /// Its symbol, an interruption point symbol of the special library or the project's.
    pub library: String,
    pub number: u32,
    pub variant: VariantName,
    /// Its full DT's blocks (its name).
    pub name: Vec<(Block, String)>,
    pub description: String,
    pub sort_code: i64,
    pub star_source: bool,
}

impl Placement {
    /// A point `name` in `variant` of the special library's symbol, in its page order.
    pub fn new(variant: VariantName, name: Vec<(Block, String)>) -> Self {
        Placement {
            library: crate::connection_symbol::LIBRARY.into(),
            number: crate::connection_symbol::INTERRUPTION_POINT,
            variant,
            name,
            description: String::new(),
            sort_code: DEFAULT_SORT,
            star_source: false,
        }
    }
}

/// Interruption point symbol `number` of `library`: the project's copy, or the delivered one
/// for the special library.
pub fn symbol(doc: &Document, library: &str, number: u32) -> Option<Rc<Symbol>> {
    if library == crate::connection_symbol::LIBRARY {
        return crate::connection_symbol::symbol(doc, number);
    }
    crate::component::symbol(doc, library, number)
}

/// The connection symbols an interruption point drawn over replaces (CON-007): an angle or a
/// T-node; not the reverse.
pub fn replaces(o: &Object) -> bool {
    crate::component::SymbolRef::of(o).is_some_and(|r| {
        o.class == crate::connection_symbol::CLASS
            && r.library == crate::connection_symbol::LIBRARY
            && matches!(
                r.number,
                crate::connection_symbol::ANGLE | crate::connection_symbol::T_NODE
            )
    })
}

/// Place interruption point `p` on `page` at `at` (CON-017). Drawn over an angle or a
/// T-node, it replaces it (CON-007). The special library's symbol is loaded first when the
/// project lacks it.
pub fn place(
    doc: &Document,
    page: ObjectId,
    at: Point,
    p: &Placement,
) -> Result<(ObjectId, Vec<Change>), String> {
    use crate::connection_symbol as cs;
    let mut changes = if p.library == cs::LIBRARY {
        cs::ensure_symbol(doc, p.number)?
    } else {
        Vec::new()
    };
    if let Some(old) = cs::at_point(doc, page, at) {
        if !replaces(old) {
            return Err("Only an angle or a T-node is replaced by an interruption point".into());
        }
        changes.push(Change::Remove(old.id));
    }
    let mut o = Object::new(CLASS);
    o.parent = Some(page);
    o.props.insert_raw(
        crate::component::LIBRARY_KEY,
        0,
        Value::Text(p.library.clone()),
    );
    o.props.insert_raw(
        crate::component::NUMBER_KEY,
        0,
        Value::Int(i64::from(p.number)),
    );
    o.props.insert_raw(
        crate::component::VARIANT_KEY,
        0,
        Value::Text(p.variant.label().into()),
    );
    o.props.insert_raw(
        crate::graphics::GEOMETRY_KEY,
        0,
        Value::Shape(Shape::Point { at }),
    );
    for (b, v) in &p.name {
        if !v.is_empty() {
            o.props.insert_raw(b.key(), 0, Value::Text(v.clone()));
        }
    }
    o.props.insert_raw(SORT_KEY, 0, Value::Int(p.sort_code));
    if p.star_source {
        o.props.insert_raw(STAR_KEY, 0, Value::Bool(true));
    }
    if !p.description.is_empty() {
        o.props.insert_raw(
            DESCRIPTION_KEY,
            0,
            Value::MlText(crate::value::MlText::single(
                crate::value::Lang::new("en"),
                p.description.clone(),
            )),
        );
    }
    let id = o.id;
    changes.push(Change::Insert(o));
    Ok((id, changes))
}

/// The distinct names of the project's points, with the description of each name's first
/// point (CON-019: the place-existing dialog), sorted naturally.
pub fn names(doc: &Document, syntax: &crate::identifier::Syntax) -> Vec<(String, ObjectId)> {
    let mut seen: Vec<(Vec<(Block, String)>, ObjectId)> = Vec::new();
    for o in all(doc).filter(|o| has_name(o)) {
        let n = name(o);
        if !seen.iter().any(|(k, _)| *k == n) {
            let first = group(doc, o).first().map_or(o.id, |f| f.id);
            seen.push((n, first));
        }
    }
    let mut out: Vec<(String, ObjectId)> = seen
        .into_iter()
        .map(|(n, id)| (crate::device_tag::full(&n, syntax), id))
        .collect();
    out.sort_by(|a, b| crate::page::NaturalKey::new(&a.0).cmp(&crate::page::NaturalKey::new(&b.0)));
    out
}

/// The changes giving the points of one name, in `order`, ascending sort codes (CON-021):
/// 10, 20, 30, … so that their order is the one shown; "Sort graphically" gives every one
/// [`DEFAULT_SORT`].
pub fn set_order(doc: &Document, order: &[ObjectId], graphically: bool) -> Vec<Change> {
    order
        .iter()
        .enumerate()
        .filter_map(|(k, id)| {
            let o = doc.get(*id)?;
            let code = if graphically {
                DEFAULT_SORT
            } else {
                (k as i64 + 1) * 10
            };
            (sort_code(o) != code).then(|| Change::set(*id, SORT_KEY, Value::Int(code)))
        })
        .collect()
}

/// The DT keys of a name, for writing one.
pub fn name_keys() -> impl Iterator<Item = &'static str> {
    DEVICE_BLOCKS.iter().map(|b| b.key())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(dt: &str, sort: i64, star: bool) -> Object {
        let mut o = Object::new(CLASS);
        o.props
            .insert_raw(Block::Device.key(), 0, Value::Text(dt.into()));
        o.props.insert_raw(SORT_KEY, 0, Value::Int(sort));
        if star {
            o.props.insert_raw(STAR_KEY, 0, Value::Bool(true));
        }
        o
    }

    use crate::command::Session;
    use crate::connection::{self, ConnectionRef};
    use crate::props::PropertyRegistry;
    use crate::symbol::Direction;
    use crate::symbol_starter;
    use seized_geom::pt;

    /// A project with `n` schematic pages named 1…n.
    fn pages(n: usize) -> (Session, Vec<ObjectId>) {
        let root = Object::new(crate::props::class::PROJECT);
        let root_id = root.id;
        let mut doc = Document::new();
        doc.insert(root.clone());
        let mut changes = vec![Change::Insert(root)];
        let (_, c) =
            crate::project_symbols::add(&doc, root_id, &symbol_starter::library()).unwrap();
        changes.extend(c);
        let mut ids = Vec::new();
        for k in 0..n {
            let mut page = Object::new(crate::props::class::PAGE);
            page.parent = Some(root_id);
            page.props
                .insert_raw("page_name", 0, Value::Text((k + 1).to_string()));
            ids.push(page.id);
            changes.push(Change::Insert(page));
        }
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("setup", changes).unwrap();
        (s, ids)
    }

    /// A coil at `at` on `page`; its point facing `d`.
    fn coil(s: &mut Session, page: ObjectId, at: Point, d: Direction) -> (ObjectId, Point) {
        let sym = crate::component::symbol(&s.doc, symbol_starter::NAME, 1).unwrap();
        let (id, c) = crate::component::place(
            &s.doc,
            page,
            symbol_starter::NAME,
            &sym,
            VariantName::A,
            at,
            &Default::default(),
        )
        .unwrap();
        s.commit("place", c).unwrap();
        let o = s.doc.get(id).unwrap();
        let (_, v) = crate::component::placed_variant(&s.doc, o).unwrap();
        let p = v.points.iter().find(|p| p.direction == d).unwrap().at;
        (id, p)
    }

    /// An interruption point named `name` at `at`, its point facing `d`.
    fn ip(s: &mut Session, page: ObjectId, at: Point, d: Direction, name: &str) -> ObjectId {
        let variant = match d {
            Direction::Up => VariantName::A,
            Direction::Left => VariantName::B,
            Direction::Down => VariantName::C,
            Direction::Right => VariantName::D,
        };
        let (id, c) = place(
            &s.doc,
            page,
            at,
            &Placement::new(variant, vec![(Block::Device, name.into())]),
        )
        .unwrap();
        s.commit("ip", c).unwrap();
        id
    }

    #[test]
    fn target_dts_are_abbreviated_against_the_referencing_page() {
        // EDT-015: with the abbreviation rules a target's DT leaves out the structure
        // identifiers equal to the page the reference is shown on.
        let (mut s, p) = pages(2);
        for page in &p {
            s.commit_system(
                "structure",
                vec![crate::command::Change::set(
                    *page,
                    Block::LocationDesignation.key(),
                    Value::Text("S1".into()),
                )],
            )
            .unwrap();
        }
        let (_, below) = coil(&mut s, p[0], pt(40.0, 150.0), Direction::Down);
        let a = ip(
            &mut s,
            p[0],
            pt(below.x, below.y - 30.0),
            Direction::Up,
            "L1",
        );
        let (k2, above) = coil(&mut s, p[1], pt(80.0, 150.0), Direction::Up);
        ip(
            &mut s,
            p[1],
            pt(above.x, above.y + 30.0),
            Direction::Down,
            "L1",
        );
        s.commit_system(
            "k2",
            vec![
                crate::command::Change::set(
                    k2,
                    Block::LocationDesignation.key(),
                    Value::Text("S1".into()),
                ),
                crate::command::Change::set(k2, Block::Device.key(), Value::Text("K2".into())),
            ],
        )
        .unwrap();
        let st = PageStructure::default();
        let mut x = XrefSettings {
            target_at_pair: true,
            ..XrefSettings::default()
        };
        let shown = |x: &XrefSettings| cross_reference(&s.doc, s.doc.get(a).unwrap(), &st, x);
        assert!(shown(&x).ends_with(" +S1-K2:A1"), "{}", shown(&x));
        x.format.abbreviate_dts = true;
        assert!(shown(&x).ends_with(" -K2:A1"), "{}", shown(&x));
        // Not with full structure identifiers.
        x.format.full_structure = true;
        assert!(shown(&x).ends_with(" +S1-K2:A1"), "{}", shown(&x));
    }

    #[test]
    fn a_fluid_page_refers_to_the_counterpart_as_iso_1219_2_asks() {
        // FLU-035: the name, the trade and number of the counterpart's page, its row and
        // column.
        let (mut s, p) = pages(2);
        let a = ip(&mut s, p[0], pt(40.0, 150.0), Direction::Up, "001");
        ip(&mut s, p[1], pt(80.0, 150.0), Direction::Down, "001");
        let x = XrefSettings {
            iso_1219: true,
            ..XrefSettings::default()
        };
        let st = PageStructure::default();
        let shown = |s: &Session| cross_reference(&s.doc, s.doc.get(a).unwrap(), &st, &x);
        assert!(
            !shown(&s).contains("-P2"),
            "an electrical page keeps its form"
        );
        let fluid = crate::page::PageType::FluidSchematic.key();
        let trade = crate::format::Choice::code(crate::trade::Trade::Pneumatics);
        let changes = p
            .iter()
            .flat_map(|page| {
                [
                    crate::command::Change::set(*page, "page_type", Value::Text(fluid.into())),
                    crate::command::Change::set(*page, crate::trade::PAGE_KEY, Value::Int(trade)),
                ]
            })
            .collect();
        s.commit_system("fluid", changes).unwrap();
        let text = shown(&s);
        let (page, place) = text.rsplit_once('-').unwrap();
        assert_eq!(page, "-P2");
        assert!(place.contains('/'), "{text}");
    }

    #[test]
    fn a_macro_project_joins_no_pages() {
        // MAC-002: in a macro project connections are made within pages only: paired
        // interruption points on two pages join nothing, each is the target of the
        // connection reaching it; back in a schematic project they join again.
        let (mut s, p) = pages(2);
        let (_, below) = coil(&mut s, p[0], pt(40.0, 150.0), Direction::Down);
        ip(
            &mut s,
            p[0],
            pt(below.x, below.y - 30.0),
            Direction::Up,
            "L1",
        );
        let (_, above) = coil(&mut s, p[1], pt(80.0, 150.0), Direction::Up);
        ip(
            &mut s,
            p[1],
            pt(above.x, above.y + 30.0),
            Direction::Down,
            "L1",
        );
        assert_eq!(connection::connections(&s.doc).count(), 1);
        for (macro_project, want) in [(true, 2), (false, 0)] {
            s.connections.macro_project = macro_project;
            let c = connection::regenerate(&s.doc, &s.connections);
            s.commit_system("type", c).unwrap();
            let at_points = connection::connections(&s.doc)
                .filter(|c| {
                    c.target()
                        .and_then(|e| s.doc.get(e.function))
                        .is_some_and(is)
                })
                .count();
            assert_eq!(at_points, want);
            assert_eq!(
                connection::connections(&s.doc).count(),
                if macro_project { 2 } else { 1 }
            );
        }
    }

    #[test]
    fn paired_points_join_a_connection_across_pages() {
        // CON-016 acceptance: two points named L1 on different pages cross-reference each
        // other, and the connection runs from one page to the other; deleting one leaves the
        // other without a counterpart.
        let (mut s, p) = pages(2);
        let (k1, below) = coil(&mut s, p[0], pt(40.0, 150.0), Direction::Down);
        let a = ip(
            &mut s,
            p[0],
            pt(below.x, below.y - 30.0),
            Direction::Up,
            "L1",
        );
        let (k2, above) = coil(&mut s, p[1], pt(80.0, 150.0), Direction::Up);
        let b = ip(
            &mut s,
            p[1],
            pt(above.x, above.y + 30.0),
            Direction::Down,
            "L1",
        );
        let all: Vec<ConnectionRef<'_>> = connection::connections(&s.doc).collect();
        assert_eq!(all.len(), 1, "one connection across the pages");
        let c = all[0];
        let mut ends = [c.source().unwrap().function, c.target().unwrap().function];
        ends.sort();
        let mut want = [k1, k2];
        want.sort();
        assert_eq!(ends, want);
        assert_eq!(c.pages().len(), 2);
        let st = PageStructure::default();
        let x = XrefSettings::default();
        let ra = cross_reference(&s.doc, s.doc.get(a).unwrap(), &st, &x);
        assert!(ra.starts_with("/2."), "points to page 2: {ra}");
        let rb = cross_reference(&s.doc, s.doc.get(b).unwrap(), &st, &x);
        assert!(rb.starts_with("/1."), "points to page 1: {rb}");
        let mut names_only = XrefSettings::default();
        names_only.format.page_only = true;
        assert_eq!(
            cross_reference(&s.doc, s.doc.get(a).unwrap(), &st, &names_only),
            "/2"
        );
        // EDT-016: the target reached through the partner, beside or below the reference.
        let mut with = XrefSettings {
            target_at_pair: true,
            ..XrefSettings::default()
        };
        let shown = |x: &XrefSettings| cross_reference(&s.doc, s.doc.get(a).unwrap(), &st, x);
        let k2_dt = crate::function::Function(s.doc.get(k2).unwrap()).device_tag(&st.syntax);
        // The partner reaches the coil's upper point, A1.
        assert!(
            shown(&with).ends_with(&format!(" {k2_dt}:A1")),
            "{}",
            shown(&with)
        );
        with.target_below = true;
        assert!(
            shown(&with).contains(&format!("\n{k2_dt}:A1")),
            "{}",
            shown(&with)
        );
        // EDT-036: Go to (cross-referenced) on a point lists every point of its name.
        let list = crate::find::go_to_list(
            &s.doc,
            a,
            crate::find::GoTo::CrossReferenced,
            &Default::default(),
            &p,
        );
        assert_eq!(list, vec![a, b]);
        assert!(missing_counterparts(&s.doc).is_empty());
        assert!(is_source(&s.doc, s.doc.get(a).unwrap()));
        // Deleting one: the connection goes, the other point lacks its counterpart.
        s.commit("delete", vec![Change::Remove(b)]).unwrap();
        assert_eq!(connection::connections(&s.doc).count(), 0);
        assert_eq!(missing_counterparts(&s.doc), vec![a]);
    }

    #[test]
    fn a_star_source_lists_every_other_point() {
        // EDT-008 acceptance: three points named L1; the star source lists both others,
        // which point to it; its connections reach both.
        let (mut s, p) = pages(3);
        let (_, below) = coil(&mut s, p[0], pt(40.0, 150.0), Direction::Down);
        let a = ip(
            &mut s,
            p[0],
            pt(below.x, below.y - 30.0),
            Direction::Up,
            "L1",
        );
        let mut others = Vec::new();
        for page in &p[1..] {
            let (_, above) = coil(&mut s, *page, pt(80.0, 150.0), Direction::Up);
            others.push(ip(
                &mut s,
                *page,
                pt(above.x, above.y + 30.0),
                Direction::Down,
                "L1",
            ));
        }
        assert_eq!(
            connection::connections(&s.doc).count(),
            1,
            "a chain of three: one pair"
        );
        s.commit("star", vec![Change::set(a, STAR_KEY, Value::Bool(true))])
            .unwrap();
        assert_eq!(connection::connections(&s.doc).count(), 2);
        let st = PageStructure::default();
        let x = XrefSettings::default();
        let list = cross_reference(&s.doc, s.doc.get(a).unwrap(), &st, &x);
        assert!(list.contains("/2.") && list.contains("/3."), "{list}");
        for o in &others {
            let r = cross_reference(&s.doc, s.doc.get(*o).unwrap(), &st, &x);
            assert!(r.starts_with("/1."), "{r}");
        }
        // CON-021: a lower sort code puts a point first in a chain.
        s.commit("unstar", vec![Change::set(a, STAR_KEY, Value::Bool(false))])
            .unwrap();
        let changes = set_order(&s.doc, &[others[1], others[0], a], false);
        s.commit("order", changes).unwrap();
        let pair = partners(&s.doc, s.doc.get(others[1]).unwrap());
        assert_eq!(
            pair.iter().map(|o| o.id).collect::<Vec<_>>(),
            vec![others[0]]
        );
    }

    #[test]
    fn an_interruption_point_replaces_an_angle_but_not_the_reverse() {
        // CON-007.
        use crate::connection_symbol as cs;
        let (mut s, p) = pages(1);
        let at = pt(50.0, 50.0);
        let angle = cs::Placement {
            number: cs::ANGLE,
            variant: VariantName::A,
            target_variant: 1,
            specify_targets: true,
            draw_as_point: false,
        };
        let (old, c) = cs::place(&s.doc, p[0], &angle, at).unwrap();
        s.commit("angle", c).unwrap();
        let new = ip(&mut s, p[0], at, Direction::Up, "X");
        assert!(s.doc.get(old).is_none() && s.doc.get(new).is_some());
        assert!(cs::place(&s.doc, p[0], &angle, at).is_err());
    }

    #[test]
    fn points_pair_as_chain_or_star() {
        // CON-016, EDT-008 acceptance: with a star source the others point to it.
        let a = point("L1", 10, false);
        let b = point("L1", 20, false);
        let c = point("L1", 30, false);
        let chain = pairs(&[&a, &b, &c]);
        assert_eq!(chain.len(), 1);
        assert_eq!((chain[0].0.id, chain[0].1.id), (a.id, b.id));
        let s = point("L1", 30, true);
        let star = pairs(&[&a, &b, &s]);
        assert_eq!(star.len(), 2);
        assert!(star.iter().all(|(x, _)| x.id == s.id));
    }
}
