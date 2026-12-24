//! Structure identifier database (T1.13; spec PDAT-002, PDAT-005).
//!
//! Every identifier a project uses is an object of class `structure_identifiers` under the
//! project: its block, its complete identifier (`A1.B2`), an optional structure description
//! and its position in the block's table. The table order, not the alphabet, decides the
//! order of pages in navigators and page order (PDAT-002). Identifiers entered in page
//! dialogs are added to the table (PDAT-005); deleting pages never removes them.
//!
//! The empty identifier is implicit and always first.

use std::collections::HashMap;

use crate::command::Change;
use crate::identifier::Block;
use crate::identifier::Syntax;
use crate::object::{Document, Object, ObjectId};
use crate::page::NaturalKey;
use crate::value::{Lang, MlText, Value};

/// Object class of a structure identifier.
pub const CLASS: &str = "structure_identifiers";
pub const BLOCK_KEY: &str = "identifier_block";
pub const IDENTIFIER_KEY: &str = "complete_structure_identifier";
pub const DESCRIPTION_KEY: &str = "structure_description";
/// Position in the block's table (0-based).
pub const POSITION_KEY: &str = "identifier_position";

/// Where implicitly created identifiers go in their block's table (PDAT-002).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Placement {
    /// Before the first identifier that sorts after it (natural order).
    #[default]
    Alphabetical,
    /// After the last identifier.
    End,
}

impl Placement {
    pub fn key(self) -> &'static str {
        match self {
            Placement::Alphabetical => "alphabetical",
            Placement::End => "end",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        [Placement::Alphabetical, Placement::End]
            .into_iter()
            .find(|p| p.key() == key)
    }
}

/// Read-only view of an identifier object.
#[derive(Clone, Copy)]
pub struct IdentifierRef<'a>(pub &'a Object);

impl<'a> IdentifierRef<'a> {
    pub fn id(&self) -> ObjectId {
        self.0.id
    }

    pub fn block(&self) -> Option<Block> {
        Block::from_key(self.0.text(BLOCK_KEY))
    }

    pub fn identifier(&self) -> &'a str {
        self.0.text(IDENTIFIER_KEY)
    }

    pub fn position(&self) -> i64 {
        self.0
            .get(POSITION_KEY)
            .and_then(Value::as_int)
            .unwrap_or(i64::MAX)
    }
}

/// The identifiers of one block in table order.
pub fn identifiers(doc: &Document, block: Block) -> Vec<IdentifierRef<'_>> {
    let mut v: Vec<_> = doc
        .of_class(CLASS)
        .map(IdentifierRef)
        .filter(|i| i.block() == Some(block))
        .collect();
    v.sort_by_key(|i| (i.position(), i.identifier().to_string()));
    v
}

/// Table positions of all identifiers, for sorting pages: built once per sort.
#[derive(Debug, Default)]
pub struct IdentifierOrder<'a> {
    rank: HashMap<(Block, &'a str), usize>,
}

impl<'a> IdentifierOrder<'a> {
    pub fn build(doc: &'a Document) -> Self {
        let mut rank = HashMap::new();
        for block in Block::ALL {
            for (n, i) in identifiers(doc, block).into_iter().enumerate() {
                rank.insert((block, i.identifier()), n);
            }
        }
        Self { rank }
    }

    /// Sort key of a block value: the empty identifier first, then table order; values that
    /// are not in the table (projects made before it existed) follow, in natural order.
    pub fn key(&self, block: Block, value: &'a str) -> (usize, NaturalKey<'a>) {
        let rank = if value.is_empty() {
            0
        } else {
            self.rank.get(&(block, value)).map_or(usize::MAX, |r| r + 1)
        };
        (rank, NaturalKey::new(value))
    }
}

/// Changes that add the values not yet in their block's table (PDAT-005), under `project`.
/// Empty values and values already present add nothing.
pub fn register(
    doc: &Document,
    project: ObjectId,
    values: &[(Block, &str)],
    placement: Placement,
) -> Vec<Change> {
    let mut changes = Vec::new();
    // Positions as they will be after the changes so far, per block.
    let mut tables: HashMap<Block, Vec<(ObjectId, String)>> = HashMap::new();
    for &(block, value) in values {
        // ADR-0026: object identifiers have no table of their own.
        if value.is_empty() || block == Block::ObjectIdentifier {
            continue;
        }
        let table = tables.entry(block).or_insert_with(|| {
            identifiers(doc, block)
                .iter()
                .map(|i| (i.id(), i.identifier().to_string()))
                .collect()
        });
        if table.iter().any(|(_, v)| v == value) {
            continue;
        }
        let at = match placement {
            Placement::End => table.len(),
            Placement::Alphabetical => {
                let key = NaturalKey::new(value);
                table
                    .iter()
                    .position(|(_, v)| NaturalKey::new(v) > key)
                    .unwrap_or(table.len())
            }
        };
        let mut obj = Object::new(CLASS);
        obj.parent = Some(project);
        obj.props
            .insert_raw(BLOCK_KEY, 0, Value::Text(block.key().into()));
        obj.props
            .insert_raw(IDENTIFIER_KEY, 0, Value::Text(value.into()));
        obj.props.insert_raw(POSITION_KEY, 0, Value::Int(at as i64));
        table.insert(at, (obj.id, value.to_string()));
        // Identifiers inserted earlier in this call are still in `changes` as inserts;
        // shifting them is done by rewriting their position below.
        changes.push(Change::Insert(obj));
        for (n, (id, _)) in table.iter().enumerate().skip(at + 1) {
            if let Some(Change::Insert(o)) = changes
                .iter_mut()
                .find(|c| matches!(c, Change::Insert(o) if o.id == *id))
            {
                o.props.insert_raw(POSITION_KEY, 0, Value::Int(n as i64));
            } else {
                changes.push(Change::set(*id, POSITION_KEY, Value::Int(n as i64)));
            }
        }
    }
    changes
}

/// The objects whose structure identifiers count as used: pages and logical functions.
/// Identifiers only graphical or external functions carry are neither shown nor stored in
/// the tables (DEV-038).
fn users(doc: &Document) -> impl Iterator<Item = &Object> {
    doc.iter().filter(|o| {
        o.class == crate::props::class::PAGE
            || crate::function::Function::of(o).is_some_and(|f| f.is_logical())
    })
}

/// Changes that add every value pages and devices use but no table holds (projects made
/// before the tables existed), in natural order. Run once when a project is opened for
/// writing.
pub fn register_used(doc: &Document, project: ObjectId) -> Vec<Change> {
    let mut values: Vec<(Block, &str)> = Vec::new();
    for o in users(doc) {
        for block in crate::identifier::PAGE_BLOCKS {
            let v = o.text(block.key());
            if !v.is_empty() && !values.contains(&(block, v)) {
                values.push((block, v));
            }
        }
    }
    values.sort_by_cached_key(|(b, v)| (*b, NaturalKey::new(v)));
    register(doc, project, &values, Placement::Alphabetical)
}

/// One row of the management editor's table (PDAT-003): an identifier as it is being edited.
/// `id` is `None` for a row created in the editor (PDAT-004).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftRow {
    pub id: Option<ObjectId>,
    pub value: String,
    /// Structure description in the editing language.
    pub description: String,
}

/// The block's table as editor rows, descriptions in `lang` (falling back to `source`).
pub fn draft(doc: &Document, block: Block, lang: &Lang, source: &Lang) -> Vec<DraftRow> {
    identifiers(doc, block)
        .iter()
        .map(|i| DraftRow {
            id: Some(i.id()),
            value: i.identifier().to_string(),
            description: i
                .0
                .get(DESCRIPTION_KEY)
                .and_then(Value::as_ml)
                .and_then(|m| m.get(lang, source))
                .unwrap_or("")
                .to_string(),
        })
        .collect()
}

/// How often an identifier is used (PDAT-010).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Usage {
    /// By this many pages and functions.
    Used(usize),
    /// Not used.
    Unused,
    /// Not used itself, but sub-identifiers below it are in the table.
    UnusedWithSubs,
}

impl Usage {
    /// Text of the usage column: the count, "No", or "*".
    pub fn text(self) -> String {
        match self {
            Usage::Used(n) => n.to_string(),
            Usage::Unused => "No".into(),
            Usage::UnusedWithSubs => "*".into(),
        }
    }
}

/// Usage of each value of `rows` by pages and functions, judged by the rows' original
/// values.
pub fn usage(doc: &Document, block: Block, values: &[&str], separator: &str) -> Vec<Usage> {
    let mut count: HashMap<&str, usize> = HashMap::new();
    for o in users(doc) {
        *count.entry(o.text(block.key())).or_default() += 1;
    }
    values
        .iter()
        .map(|v| match count.get(v) {
            Some(&n) if !v.is_empty() => Usage::Used(n),
            _ => {
                let below = format!("{v}{separator}");
                if values.iter().any(|o| o.starts_with(&below)) {
                    Usage::UnusedWithSubs
                } else {
                    Usage::Unused
                }
            }
        })
        .collect()
}

/// The pages and functions using identifier `value` of `block` (PDAT-003: Insert into list
/// of search results).
pub fn users_of(doc: &Document, block: Block, value: &str) -> Vec<ObjectId> {
    if value.is_empty() {
        return Vec::new();
    }
    users(doc)
        .filter(|o| o.text(block.key()) == value)
        .map(|o| o.id)
        .collect()
}

/// The problem of a row, shown in the status column before Apply (PDAT-003, PDAT-008).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowStatus {
    /// The value cannot be applied.
    Error(String),
    /// The row will be merged into an earlier row with the same value.
    MergedInto(usize),
}

/// Status of every row; `None` for rows without problems.
pub fn row_status(rows: &[DraftRow], block: Block, syntax: &Syntax) -> Vec<Option<RowStatus>> {
    let mut first: HashMap<String, usize> = HashMap::new();
    rows.iter()
        .enumerate()
        .map(|(n, r)| {
            let v = syntax.normalize(block, &r.value);
            if v.is_empty() {
                return Some(RowStatus::Error("the designation is empty".into()));
            }
            if let Err(e) = syntax.levels(block, &v) {
                return Some(RowStatus::Error(e.to_string()));
            }
            match first.get(&v) {
                Some(&at) => Some(RowStatus::MergedInto(at)),
                None => {
                    first.insert(v, n);
                    None
                }
            }
        })
        .collect()
}

/// Renames the sub-identifiers of `old` in the draft along with it (PDAT-007 answer "Yes"):
/// `A1.1` becomes `A3.1` when `A1` becomes `A3`.
pub fn rename_subs(rows: &mut [DraftRow], old: &str, new: &str, separator: &str) {
    let prefix = format!("{old}{separator}");
    for r in rows.iter_mut() {
        if let Some(rest) = r.value.strip_prefix(&prefix) {
            r.value = format!("{new}{separator}{rest}");
        }
    }
}

/// Which column find and replace works on (PDAT-009).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Column {
    Designation,
    Description,
}

impl Column {
    /// The cell of row `r` in this column.
    pub fn cell(self, r: &DraftRow) -> &str {
        match self {
            Column::Designation => &r.value,
            Column::Description => &r.description,
        }
    }

    fn cell_mut(self, r: &mut DraftRow) -> &mut String {
        match self {
            Column::Designation => &mut r.value,
            Column::Description => &mut r.description,
        }
    }
}

/// Whether `cell` holds `find`.
fn holds(cell: &str, find: &str, match_case: bool) -> bool {
    if match_case {
        cell.contains(find)
    } else {
        cell.to_lowercase().contains(&find.to_lowercase())
    }
}

/// The first row below `after` (from the top without one) whose cell in `column` holds
/// `find` (PDAT-009: downward only, in the identifying part only).
pub fn find_next(
    rows: &[DraftRow],
    column: Column,
    find: &str,
    match_case: bool,
    after: Option<usize>,
) -> Option<usize> {
    if find.is_empty() {
        return None;
    }
    let start = after.map_or(0, |a| a + 1);
    (start..rows.len()).find(|n| holds(column.cell(&rows[*n]), find, match_case))
}

/// Replaces `find` by `with` in the cell of one row; whether it changed.
pub fn replace_in(
    row: &mut DraftRow,
    column: Column,
    find: &str,
    with: &str,
    match_case: bool,
) -> bool {
    if find.is_empty() {
        return false;
    }
    let cell = column.cell_mut(row);
    let new = if match_case {
        cell.replace(find, with)
    } else {
        replace_ignore_case(cell, find, with)
    };
    let changed = new != *cell;
    *cell = new;
    changed
}

/// Replaces `find` by `with` in one column of every row; the rows that changed.
pub fn replace_all(
    rows: &mut [DraftRow],
    column: Column,
    find: &str,
    with: &str,
    match_case: bool,
) -> Vec<usize> {
    (0..rows.len())
        .filter(|n| replace_in(&mut rows[*n], column, find, with, match_case))
        .collect()
}

fn replace_ignore_case(text: &str, find: &str, with: &str) -> String {
    let lower = text.to_lowercase();
    let needle = find.to_lowercase();
    // Lower-casing can change byte lengths (e.g. 'İ'); fall back to exact matching then.
    if lower.len() != text.len() || needle.len() != find.len() {
        return text.replace(find, with);
    }
    let mut out = String::new();
    let mut last = 0;
    for (at, _) in lower.match_indices(&needle) {
        out.push_str(&text[last..at]);
        out.push_str(with);
        last = at + needle.len();
    }
    out.push_str(&text[last..]);
    out
}

/// The change giving identifier `o` the structure description `text` in `lang`; none when
/// it has it.
fn describe(o: &Object, text: &str, lang: &Lang) -> Option<Change> {
    let old = o.get(DESCRIPTION_KEY).and_then(Value::as_ml);
    let mut m = old.cloned().unwrap_or_default();
    m.set(lang.clone(), text.trim());
    (old.unwrap_or(&MlText::default()) != &m).then(|| Change::SetProp {
        id: o.id,
        key: DESCRIPTION_KEY.into(),
        slot: 0,
        value: (!m.is_empty()).then_some(Value::MlText(m)),
    })
}

/// The changes giving the stored identifiers of `rows` their structure descriptions, and
/// nothing else (PRJ-054: what several users may edit at the same time).
pub fn describe_all(doc: &Document, rows: &[DraftRow], lang: &Lang) -> Vec<Change> {
    rows.iter()
        .filter_map(|r| describe(doc.get(r.id?)?, &r.description, lang))
        .collect()
}

/// The changes that make the block's table equal to `rows` (PDAT-004 to PDAT-010, PDAT-012):
/// new rows are created, rows missing from the draft deleted (refused while pages use them),
/// renamed rows rename the value on every page, rows with equal values merge into the first,
/// and positions and descriptions follow the draft. Refused if two pages would get the same
/// full name.
pub fn apply_draft(
    doc: &Document,
    project: ObjectId,
    block: Block,
    rows: &[DraftRow],
    lang: &Lang,
    st: &crate::page::PageStructure,
) -> Result<Vec<Change>, String> {
    use crate::page::PageRef;
    let syntax = &st.syntax;
    if let Some((n, status)) = row_status(rows, block, syntax)
        .into_iter()
        .enumerate()
        .find_map(|(n, s)| match s {
            Some(RowStatus::Error(e)) => Some((n, e)),
            _ => None,
        })
    {
        return Err(format!("Row {}: {status}", n + 1));
    }
    let current: HashMap<ObjectId, IdentifierRef<'_>> = identifiers(doc, block)
        .into_iter()
        .map(|i| (i.id(), i))
        .collect();
    let mut changes = Vec::new();
    // Old value -> new value for pages.
    let mut renames: HashMap<String, String> = HashMap::new();
    let mut kept: HashMap<String, usize> = HashMap::new();
    let mut position = 0usize;
    for r in rows {
        let value = syntax.normalize(block, &r.value);
        let original = r.id.and_then(|id| current.get(&id)).map(|i| i.identifier());
        if let Some(old) = original
            && old != value
        {
            renames.insert(old.to_string(), value.clone());
        }
        if kept.contains_key(&value) {
            // Merged into an earlier row (PDAT-008): this identifier goes away.
            if let Some(id) = r.id.filter(|id| current.contains_key(id)) {
                changes.push(Change::Remove(id));
            }
            continue;
        }
        kept.insert(value.clone(), position);
        match r.id.and_then(|id| current.get(&id)) {
            Some(i) => {
                let id = i.id();
                if i.identifier() != value {
                    changes.push(Change::set(id, IDENTIFIER_KEY, Value::Text(value.clone())));
                }
                if i.position() != position as i64 {
                    changes.push(Change::set(id, POSITION_KEY, Value::Int(position as i64)));
                }
                changes.extend(describe(i.0, &r.description, lang));
            }
            None => {
                let mut obj = Object::new(CLASS);
                obj.parent = Some(project);
                obj.props
                    .insert_raw(BLOCK_KEY, 0, Value::Text(block.key().into()));
                obj.props
                    .insert_raw(IDENTIFIER_KEY, 0, Value::Text(value.clone()));
                obj.props
                    .insert_raw(POSITION_KEY, 0, Value::Int(position as i64));
                let mut m = MlText::default();
                m.set(lang.clone(), r.description.trim());
                if !m.is_empty() {
                    obj.props.insert_raw(DESCRIPTION_KEY, 0, Value::MlText(m));
                }
                changes.push(Change::Insert(obj));
            }
        }
        position += 1;
    }
    // Rows removed from the draft (PDAT-010): only unused identifiers may go.
    let in_draft: std::collections::HashSet<ObjectId> = rows.iter().filter_map(|r| r.id).collect();
    let pages: Vec<&Object> = doc.of_class(crate::props::class::PAGE).collect();
    for i in current.values().filter(|i| !in_draft.contains(&i.id())) {
        let used = users(doc)
            .filter(|p| p.text(block.key()) == i.identifier())
            .count();
        if used > 0 {
            return Err(format!(
                "{} is used {used} time(s) by pages and devices and cannot be deleted",
                i.identifier()
            ));
        }
        changes.push(Change::Remove(i.id()));
    }
    // Renamed values on functions, graphical and external ones too (DEV-038).
    for f in doc.of_class(crate::function::CLASS) {
        if let Some(new) = renames.get(f.text(block.key())) {
            changes.push(Change::set(f.id, block.key(), Value::Text(new.clone())));
        }
    }
    // Renamed values on pages, checked for clashing page names (PDAT-008).
    let mut names: HashMap<String, usize> = HashMap::new();
    let mut page_changes = Vec::new();
    for p in &pages {
        let mut probe = (*p).clone();
        if let Some(new) = renames.get(p.text(block.key())) {
            probe
                .props
                .insert_raw(block.key(), 0, Value::Text(new.clone()));
            page_changes.push(Change::set(p.id, block.key(), Value::Text(new.clone())));
        }
        // ADR-0026: an object identifier naming the renamed identifier (or one of its
        // sub-identifiers) follows.
        let oi_key = Block::ObjectIdentifier.key();
        let oi = p.text(oi_key);
        let (sign, sep) = (syntax.sign(block), syntax.separator(block));
        if let Some(rest) = oi.strip_prefix(sign)
            && let Some((old, new)) = renames
                .iter()
                .find(|(old, _)| rest == old.as_str() || rest.starts_with(&format!("{old}{sep}")))
        {
            let renamed = format!("{sign}{new}{}", &rest[old.len()..]);
            probe
                .props
                .insert_raw(oi_key, 0, Value::Text(renamed.clone()));
            page_changes.push(Change::set(p.id, oi_key, Value::Text(renamed)));
        }
        *names.entry(PageRef(&probe).full_name(st)).or_default() += 1;
    }
    let mut clashes: Vec<&String> = names
        .iter()
        .filter(|(_, n)| **n > 1)
        .map(|(k, _)| k)
        .collect();
    if !clashes.is_empty() {
        clashes.sort();
        return Err(format!(
            "Pages would get the same name: {}",
            clashes
                .iter()
                .take(crate::page::MAX_CLASHES_LISTED)
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    changes.extend(page_changes);
    Ok(changes)
}

/// The order of identifiers `asked` merged into the existing one (ECM-049): both orders
/// hold in the result unless they contradict each other, where `asked` wins. An asked
/// identifier the table lacks goes after the one before it in `asked`.
pub fn merged_order(existing: &[String], asked: &[String]) -> Vec<String> {
    let mut wanted: Vec<&String> = Vec::new();
    for a in asked.iter().filter(|a| !a.is_empty()) {
        if !wanted.contains(&a) {
            wanted.push(a);
        }
    }
    // The places of the common ones, filled in the asked order.
    let mut common = wanted.iter().filter(|a| existing.contains(a));
    let mut out: Vec<String> = existing
        .iter()
        .map(|e| {
            if wanted.contains(&e) {
                common.next().map_or_else(|| e.clone(), |a| (*a).clone())
            } else {
                e.clone()
            }
        })
        .collect();
    for (k, a) in wanted.iter().enumerate() {
        if out.contains(a) {
            continue;
        }
        let place = |x: &String| out.iter().position(|o| o == x);
        let at = match k.checked_sub(1).and_then(|p| place(wanted[p])) {
            Some(before) => before + 1,
            None => wanted[k + 1..]
                .iter()
                .find_map(|x| place(x))
                .unwrap_or(out.len()),
        };
        out.insert(at, (*a).clone());
    }
    out
}

/// The changes giving `block`'s identifiers the order `order`; those it does not name keep
/// their place behind.
pub fn reorder(doc: &Document, block: Block, order: &[String]) -> Vec<Change> {
    let mut rows: Vec<(usize, ObjectId)> = identifiers(doc, block)
        .iter()
        .map(|i| {
            let at = order.iter().position(|o| o == i.identifier());
            (at.unwrap_or(usize::MAX), i.id())
        })
        .collect();
    rows.sort_by_key(|(at, _)| *at);
    rows.into_iter()
        .enumerate()
        .map(|(k, (_, id))| Change::set(id, POSITION_KEY, Value::Int(k as i64)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::{PropertyRegistry, class};

    fn session() -> (Session, ObjectId) {
        let mut s = Session::new(Document::new(), PropertyRegistry::builtin());
        let proj = Object::new(class::PROJECT);
        let id = proj.id;
        s.commit_system("init", vec![Change::Insert(proj)]).unwrap();
        (s, id)
    }

    fn table(s: &Session, block: Block) -> Vec<String> {
        identifiers(&s.doc, block)
            .iter()
            .map(|i| format!("{}@{}", i.identifier(), i.position()))
            .collect()
    }

    #[test]
    fn placement_end_and_alphabetical() {
        // PDAT-002 acceptance: with "add to end" a new value is the last row; with
        // alphabetical insertion it goes to its place.
        let (mut s, proj) = session();
        let b = Block::LocationDesignation;
        let add = |s: &mut Session, v: &str, p: Placement| {
            let ch = register(&s.doc, proj, &[(b, v)], p);
            s.commit("add", ch).unwrap();
        };
        add(&mut s, "K2", Placement::End);
        add(&mut s, "K10", Placement::End);
        add(&mut s, "K1", Placement::End);
        assert_eq!(table(&s, b), ["K2@0", "K10@1", "K1@2"]);
        add(&mut s, "K3", Placement::Alphabetical);
        assert_eq!(table(&s, b), ["K2@0", "K3@1", "K10@2", "K1@3"]);
        add(&mut s, "A", Placement::Alphabetical);
        assert_eq!(table(&s, b)[0], "A@0");
        assert!(
            register(&s.doc, proj, &[(b, "K3"), (b, "")], Placement::End).is_empty(),
            "known and empty values add nothing"
        );
        assert!(
            table(&s, Block::FunctionDesignation).is_empty(),
            "per block"
        );
    }

    /// A project with pages 1..n whose function designations are `values`.
    fn with_pages(values: &[&str]) -> (Session, ObjectId, crate::page::PageStructure) {
        use crate::page::{NewPage, PageStructure, create_page};
        let (mut s, proj) = session();
        let st = PageStructure::default();
        for (n, v) in values.iter().enumerate() {
            let spec = NewPage {
                name: (n + 1).to_string(),
                page_type: crate::PageType::Overview,
                description: None,
                structure: vec![(Block::FunctionDesignation, v.to_string())],
                grid_mm: None,
                plot_frame: None,
                document: None,
                creator: "u".into(),
                now: 0,
            };
            let (_, ch) = create_page(&s.doc, proj, &spec, &st).unwrap();
            s.commit("page", ch).unwrap();
        }
        (s, proj, st)
    }

    fn en() -> Lang {
        Lang::new("en")
    }

    fn apply(s: &mut Session, proj: ObjectId, rows: &[DraftRow], st: &crate::page::PageStructure) {
        let ch = apply_draft(&s.doc, proj, Block::FunctionDesignation, rows, &en(), st).unwrap();
        s.commit_permanent(ch).unwrap();
    }

    fn values(s: &Session) -> Vec<String> {
        draft(&s.doc, Block::FunctionDesignation, &en(), &en())
            .into_iter()
            .map(|r| r.value)
            .collect()
    }

    fn page_values(s: &Session, st: &crate::page::PageStructure) -> Vec<String> {
        crate::page::pages(&s.doc, st)
            .iter()
            .map(|p| p.full_name(st))
            .collect()
    }

    #[test]
    fn new_rows_move_and_describe() {
        // PDAT-004: a row added above row 3 occupies row 3. PDAT-006: moving the last row
        // first puts its pages first. PDAT-012: the update cannot be undone.
        let (mut s, proj, st) = with_pages(&["A", "B", "C"]);
        let mut rows = draft(&s.doc, Block::FunctionDesignation, &en(), &en());
        rows.insert(
            2,
            DraftRow {
                id: None,
                value: "AB".into(),
                description: "Pumps".into(),
            },
        );
        apply(&mut s, proj, &rows, &st);
        assert_eq!(values(&s), ["A", "B", "AB", "C"]);
        assert_eq!(
            draft(&s.doc, Block::FunctionDesignation, &en(), &en())[2].description,
            "Pumps"
        );
        assert!(!s.history.can_undo(), "PDAT-012: not undoable");
        let mut rows = draft(&s.doc, Block::FunctionDesignation, &en(), &en());
        let last = rows.pop().unwrap();
        rows.insert(0, last);
        apply(&mut s, proj, &rows, &st);
        assert_eq!(page_values(&s, &st), ["=C/3", "=A/1", "=B/2"]);
    }

    #[test]
    fn rename_with_or_without_sub_identifiers() {
        // PDAT-007 acceptance: rename A1 with answer "No" and A1.1 is unchanged; with "Yes"
        // the sub-identifiers follow.
        let (mut s, proj, st) = with_pages(&["A1", "A1.1", "A1.2"]);
        let mut rows = draft(&s.doc, Block::FunctionDesignation, &en(), &en());
        rows[0].value = "A3".into();
        apply(&mut s, proj, &rows, &st);
        assert_eq!(values(&s), ["A3", "A1.1", "A1.2"]);
        assert_eq!(page_values(&s, &st), ["=A3/1", "=A1.1/2", "=A1.2/3"]);
        let mut rows = draft(&s.doc, Block::FunctionDesignation, &en(), &en());
        rows[0].value = "A4".into();
        rename_subs(&mut rows, "A3", "A4", ".");
        rename_subs(&mut rows, "A1", "A4", ".");
        apply(&mut s, proj, &rows, &st);
        assert_eq!(values(&s), ["A4", "A4.1", "A4.2"]);
        assert_eq!(page_values(&s, &st), ["=A4/1", "=A4.1/2", "=A4.2/3"]);
    }

    #[test]
    fn renames_reach_object_identifiers() {
        // PRJ-029, ADR-0026: renaming the function designation A1 to A9 renames the object
        // identifiers =A1 and =A1.X with it; =A10 and +A1 stay.
        let (mut s, proj, st) = with_pages(&["A1"]);
        let pages: Vec<ObjectId> = crate::page::pages(&s.doc, &st)
            .iter()
            .map(|p| p.id())
            .collect();
        let oi = Block::ObjectIdentifier.key();
        let mut extra = Vec::new();
        for (n, v) in ["=A1", "=A1.X", "=A10", "+A1"].iter().enumerate() {
            let mut p = s.doc.get(pages[0]).unwrap().clone();
            p.id = ObjectId::new();
            p.props
                .insert_raw("page_name", 0, Value::Text(format!("x{n}")));
            p.props.insert_raw(oi, 0, Value::Text((*v).into()));
            extra.push(p.id);
            s.commit_system("page", vec![Change::Insert(p)]).unwrap();
        }
        let mut rows = draft(&s.doc, Block::FunctionDesignation, &en(), &en());
        rows[0].value = "A9".into();
        apply(&mut s, proj, &rows, &st);
        let got: Vec<&str> = extra
            .iter()
            .map(|id| s.doc.get(*id).unwrap().text(oi))
            .collect();
        assert_eq!(got, ["=A9", "=A9.X", "=A10", "+A1"]);
    }

    #[test]
    fn renaming_onto_an_existing_value_merges() {
        // PDAT-008 acceptance: rename B2 to the existing B1; the row warns before Apply and
        // both collapse into B1. A merge that makes page names clash is refused.
        let (mut s, proj, st) = with_pages(&["B1", "B2"]);
        let mut rows = draft(&s.doc, Block::FunctionDesignation, &en(), &en());
        rows[1].value = "B1".into();
        assert_eq!(
            row_status(&rows, Block::FunctionDesignation, &st.syntax),
            [None, Some(RowStatus::MergedInto(0))]
        );
        apply(&mut s, proj, &rows, &st);
        assert_eq!(values(&s), ["B1"]);
        assert_eq!(page_values(&s, &st), ["=B1/1", "=B1/2"]);
        let (s2, proj2, st2) = with_pages(&["C1", "C2"]);
        // Both pages are named 1 under their own identifier: merging makes them equal.
        let p2 = crate::page::pages(&s2.doc, &st2)[1].id();
        let mut s2 = s2;
        let e = crate::page::rename_page(&s2.doc, p2, "1", "u", 0, &st2).unwrap();
        s2.commit_edit("rename", e).unwrap();
        let mut rows = draft(&s2.doc, Block::FunctionDesignation, &en(), &en());
        rows[1].value = "C1".into();
        let err = apply_draft(
            &s2.doc,
            proj2,
            Block::FunctionDesignation,
            &rows,
            &en(),
            &st2,
        )
        .unwrap_err();
        assert!(err.contains("=C1/1"), "{err}");
    }

    #[test]
    fn find_and_replace_in_one_column() {
        // PDAT-009: only exact-case matches change with match case on.
        let mut rows: Vec<DraftRow> = ["Ax", "AX", "Bx"]
            .iter()
            .map(|v| DraftRow {
                id: None,
                value: v.to_string(),
                description: "pump x".into(),
            })
            .collect();
        // PDAT-009: find goes downward only from the selected row.
        assert_eq!(
            find_next(&rows, Column::Designation, "x", true, None),
            Some(0)
        );
        assert_eq!(
            find_next(&rows, Column::Designation, "x", true, Some(0)),
            Some(2)
        );
        assert_eq!(
            find_next(&rows, Column::Designation, "x", true, Some(2)),
            None
        );
        assert_eq!(
            find_next(&rows, Column::Designation, "x", false, Some(0)),
            Some(1)
        );
        assert!(replace_in(
            &mut rows[2],
            Column::Designation,
            "x",
            "-",
            true
        ));
        assert_eq!(rows[2].value, "B-");
        rows[2].value = "Bx".into();
        // PDAT-009 acceptance shape: with match case only exact matches change.
        assert_eq!(
            replace_all(&mut rows, Column::Designation, "x", "_", true),
            [0, 2]
        );
        let v: Vec<&str> = rows.iter().map(|r| r.value.as_str()).collect();
        assert_eq!(v, ["A_", "AX", "B_"]);
        assert_eq!(
            replace_all(&mut rows, Column::Designation, "x", "y", false),
            [1]
        );
        assert_eq!(rows[1].value, "Ay");
        assert_eq!(
            replace_all(&mut rows, Column::Description, "PUMP", "Fan", false).len(),
            3
        );
        assert_eq!(rows[0].description, "Fan x");
    }

    #[test]
    fn usage_and_deleting_unused_identifiers() {
        // PDAT-010: usage counts pages; deleting a used identifier is refused, an unused one
        // succeeds; "*" marks an unused identifier with sub-identifiers.
        let (mut s, proj, st) = with_pages(&["A", "A", "B.1"]);
        let ch = register(
            &s.doc,
            proj,
            &[(Block::FunctionDesignation, "B")],
            Placement::End,
        );
        s.commit("add", ch).unwrap();
        let ch = register(
            &s.doc,
            proj,
            &[(Block::FunctionDesignation, "C")],
            Placement::End,
        );
        s.commit("add", ch).unwrap();
        let rows = draft(&s.doc, Block::FunctionDesignation, &en(), &en());
        let vals: Vec<&str> = rows.iter().map(|r| r.value.as_str()).collect();
        assert_eq!(vals, ["A", "B.1", "B", "C"]);
        let u = usage(&s.doc, Block::FunctionDesignation, &vals, ".");
        assert_eq!(
            u,
            [
                Usage::Used(2),
                Usage::Used(1),
                Usage::UnusedWithSubs,
                Usage::Unused
            ]
        );
        assert_eq!(
            u.iter().map(|u| u.text()).collect::<Vec<_>>(),
            ["2", "1", "*", "No"]
        );
        let without_a: Vec<DraftRow> = rows[1..].to_vec();
        let err = apply_draft(
            &s.doc,
            proj,
            Block::FunctionDesignation,
            &without_a,
            &en(),
            &st,
        )
        .unwrap_err();
        assert!(err.contains("A is used 2 time(s)"), "{err}");
        let without_c: Vec<DraftRow> = rows[..3].to_vec();
        apply(&mut s, proj, &without_c, &st);
        assert_eq!(values(&s), ["A", "B.1", "B"]);
    }

    #[test]
    fn devices_use_identifiers_too() {
        // PDAT-010 with devices; DEV-038: graphical functions do not count, but follow
        // renames.
        let (mut s, proj, st) = with_pages(&["A"]);
        let function = |fd: &str, graphical: bool| {
            let mut f = Object::new(crate::function::CLASS);
            f.parent = Some(proj);
            f.props
                .insert_raw("function_designation", 0, Value::Text(fd.into()));
            if graphical {
                let code = crate::function::Representation::Graphical.code();
                f.props
                    .insert_raw(crate::function::REPRESENTATION_KEY, 0, Value::Int(code));
            }
            f
        };
        let logical = function("D", false);
        let drawn = function("D", true);
        let only_drawn = function("G", true);
        let ids = (logical.id, drawn.id);
        s.commit_system(
            "devices",
            vec![
                Change::Insert(logical),
                Change::Insert(drawn),
                Change::Insert(only_drawn),
            ],
        )
        .unwrap();
        let ch = register_used(&s.doc, proj);
        s.commit_permanent(ch).unwrap();
        assert_eq!(values(&s), ["A", "D"], "G is only on a graphical function");
        let u = usage(&s.doc, Block::FunctionDesignation, &["A", "D"], ".");
        assert_eq!(u, [Usage::Used(1), Usage::Used(1)]);
        let mut rows = draft(&s.doc, Block::FunctionDesignation, &en(), &en());
        let err = apply_draft(
            &s.doc,
            proj,
            Block::FunctionDesignation,
            &rows[..1],
            &en(),
            &st,
        )
        .unwrap_err();
        assert!(err.contains("D is used 1 time(s)"), "{err}");
        rows[1].value = "E".into();
        apply(&mut s, proj, &rows, &st);
        for id in [ids.0, ids.1] {
            assert_eq!(s.doc.get(id).unwrap().text("function_designation"), "E");
        }
    }

    #[test]
    fn values_of_older_projects_are_registered() {
        let (mut s, proj) = session();
        for (n, fd) in ["A10", "A2", "A2"].iter().enumerate() {
            let mut page = Object::new(crate::props::class::PAGE);
            page.parent = Some(proj);
            page.props
                .insert_raw("page_name", 0, Value::Text((n + 1).to_string()));
            page.props
                .insert_raw("function_designation", 0, Value::Text(fd.to_string()));
            s.commit_system("legacy", vec![Change::Insert(page)])
                .unwrap();
        }
        let ch = register_used(&s.doc, proj);
        s.commit_permanent(ch).unwrap();
        assert_eq!(table(&s, Block::FunctionDesignation), ["A2@0", "A10@1"]);
        assert!(register_used(&s.doc, proj).is_empty(), "nothing left");
    }

    #[test]
    fn several_new_values_in_one_call_keep_consistent_positions() {
        let (mut s, proj) = session();
        let b = Block::FunctionDesignation;
        let ch = register(
            &s.doc,
            proj,
            &[
                (b, "B"),
                (b, "D"),
                (b, "A"),
                (b, "C"),
                (Block::DocumentType, "EFS"),
            ],
            Placement::Alphabetical,
        );
        s.commit("add", ch).unwrap();
        assert_eq!(table(&s, b), ["A@0", "B@1", "C@2", "D@3"]);
        assert_eq!(table(&s, Block::DocumentType), ["EFS@0"]);
        let order = IdentifierOrder::build(&s.doc);
        assert!(order.key(b, "") < order.key(b, "A"), "empty first");
        assert!(
            order.key(b, "D") < order.key(b, "AA"),
            "unknown values last"
        );
    }

    #[test]
    fn two_orders_merge_unless_they_contradict() {
        // ECM-049: template B, C and request A, C.
        let m = |e: &[&str], a: &[&str]| {
            let v = |x: &[&str]| x.iter().map(|t| (*t).to_string()).collect::<Vec<_>>();
            merged_order(&v(e), &v(a)).join("")
        };
        assert_eq!(m(&["B", "C"], &["A", "C"]), "BAC");
        assert_eq!(m(&[], &["A", "B", "C"]), "ABC");
        assert_eq!(m(&["A", "D"], &["A", "B", "C", "D"]), "ABCD");
        assert_eq!(m(&["A", "B", "X"], &["B", "A"]), "BAX");
        assert_eq!(m(&["A"], &["C", "C", "", "B"]), "ACB");
    }
}
