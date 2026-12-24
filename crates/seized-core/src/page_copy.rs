//! Copying pages within and between projects (T1.19; spec PAGE-017, PAGE-018, PAGE-019,
//! PRJ-034).
//!
//! Copied pages are taken with everything placed on them ([`PageCopy`]), shown in the
//! structure adaptation table as [`CopyRow`]s whose target values start from the source
//! adapted to the target's page structure, and pasted with fresh object ids. Their
//! components keep their displayed DTs, editable as [`DtRow`]s, and are completed on the
//! pasted pages (ADR-0022).

use std::collections::{HashMap, HashSet};

use crate::command::Change;
use crate::identifier::{Block, PAGE_BLOCKS};
use crate::identifier_db;
use crate::object::{Document, Object, ObjectId};
use crate::page::{self, PageError, PageRef, PageStructure, delete_pages, find_by_full_name};
use crate::value::{Lang, MlText, Value};

/// A copied page: the page object first, then everything placed on it, parents before
/// children.
#[derive(Debug, Clone, PartialEq)]
pub struct PageCopy {
    pub objects: Vec<Object>,
    /// The components' DTs as displayed on the source page (ADR-0022).
    pub dts: crate::adoption::Snapshot,
    /// The embedded reports placed on the page (RPT-017): copied with it, they become the
    /// copy's own.
    pub embedded: Vec<Object>,
    /// The segments drawn on the page, going along with it (PRE-022, PRE-056).
    pub segments: Vec<Object>,
}

impl PageCopy {
    pub fn page(&self) -> PageRef<'_> {
        PageRef(&self.objects[0])
    }
}

/// Copies pages with their content, in page order of `st`, completing DTs by `c`.
pub fn copy_pages(
    doc: &Document,
    ids: &[ObjectId],
    st: &PageStructure,
    c: &crate::device_tag::Completion,
) -> Vec<PageCopy> {
    let mut children: HashMap<ObjectId, Vec<&Object>> = HashMap::new();
    for o in doc.iter() {
        if let Some(parent) = o.parent {
            children.entry(parent).or_default().push(o);
        }
    }
    let wanted: HashSet<ObjectId> = ids.iter().copied().collect();
    page::pages(doc, st)
        .into_iter()
        .filter(|p| wanted.contains(&p.id()))
        .map(|p| {
            let mut objects = vec![p.0.clone()];
            let mut at = 0;
            while at < objects.len() {
                let id = objects[at].id;
                objects.extend(
                    children
                        .get(&id)
                        .into_iter()
                        .flatten()
                        .map(|o| (*o).clone()),
                );
                at += 1;
            }
            let dts = crate::adoption::note(doc, &objects[1..], c);
            let embedded = crate::report::report_blocks(doc)
                .into_iter()
                .filter(|b| crate::report::embedded_page(b) == Some(p.id()))
                .cloned()
                .collect();
            let segments = crate::segment_carry::with(doc, &objects[1..]);
            PageCopy {
                objects,
                dts,
                embedded,
                segments,
            }
        })
        .collect()
}

/// One row of the structure adaptation table (PAGE-019): the source page and what it becomes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyRow {
    /// Source structure values of every page block.
    pub source_structure: Vec<(Block, String)>,
    pub source_name: String,
    pub source_description: String,
    /// Target values of the blocks the target shows (identifying and describing).
    pub structure: Vec<(Block, String)>,
    pub name: String,
    pub description: String,
}

/// Number button of the structure adaptation dialog (PAGE-019): the rows' page names from
/// `start` up by `step`, keeping a non-numeric start's text before its trailing number.
pub fn number_rows(rows: &mut [CopyRow], start: &str, step: u64) {
    let start = start.trim();
    let digits = start.chars().rev().take_while(char::is_ascii_digit).count();
    let (stem, n) = start.split_at(start.len() - digits);
    let first: u64 = n.parse().unwrap_or(1);
    for (k, r) in rows.iter_mut().enumerate() {
        r.name = format!("{stem}{}", first + k as u64 * step.max(1));
    }
}

/// Extras > Edit structures (PAGE-019): the distinct target identifiers of the rows, by
/// block, in the order met.
pub fn row_identifiers(rows: &[CopyRow]) -> Vec<(Block, String)> {
    let mut out: Vec<(Block, String)> = Vec::new();
    for r in rows {
        for (b, v) in &r.structure {
            if !out.iter().any(|(x, w)| x == b && w == v) {
                out.push((*b, v.clone()));
            }
        }
    }
    out
}

/// Every row whose target identifier of `block` is `from` gets `to` (PAGE-019: bulk edit).
pub fn replace_identifier(rows: &mut [CopyRow], block: Block, from: &str, to: &str) {
    for r in rows {
        for (b, v) in r.structure.iter_mut() {
            if *b == block && v == from {
                *v = to.to_string();
            }
        }
    }
}

/// One row of the DT tab (PAGE-019): a copied component with its own DT, the page it is on,
/// its displayed DT and what it is pasted as.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DtRow {
    /// Index of its page among the copies.
    pub page: usize,
    pub id: ObjectId,
    /// The source page's full name.
    pub page_name: String,
    /// Its displayed DT on the source page.
    pub source: String,
    /// The displayed DT it is pasted with.
    pub target: String,
}

/// The DT tab's rows for `copies` of a project with page structure `st`, by page and DT.
pub fn dt_rows(copies: &[PageCopy], st: &PageStructure) -> Vec<DtRow> {
    let mut rows: Vec<DtRow> = copies
        .iter()
        .enumerate()
        .flat_map(|(n, c)| {
            let page_name = c.page().full_name(st);
            c.dts.own.iter().map(move |o| DtRow {
                page: n,
                id: o.id,
                page_name: page_name.clone(),
                source: o.shown.clone(),
                target: o.shown.clone(),
            })
        })
        .collect();
    rows.sort_by(|a, b| {
        a.page.cmp(&b.page).then_with(|| {
            crate::page::NaturalKey::new(&a.source).cmp(&crate::page::NaturalKey::new(&b.source))
        })
    });
    rows
}

/// Gives each copied component the displayed DT its row was edited to.
pub fn apply_dt_rows(copies: &mut [PageCopy], rows: &[DtRow]) {
    for r in rows {
        if let Some(own) = copies
            .get_mut(r.page)
            .and_then(|c| c.dts.own.iter_mut().find(|o| o.id == r.id))
        {
            own.shown = r.target.trim().to_string();
        }
    }
}

/// Adaptation rows for `copies` pasted into a project with structure `target` (PRJ-034):
/// blocks the target does not use are dropped, the others keep their values.
pub fn copy_rows(
    copies: &[PageCopy],
    target: &PageStructure,
    lang: &Lang,
    source: &Lang,
) -> Vec<CopyRow> {
    copies
        .iter()
        .map(|c| {
            let p = c.page();
            let description = p.description(lang, source).to_string();
            CopyRow {
                source_structure: PAGE_BLOCKS
                    .map(|b| (b, p.0.text(b.key()).to_string()))
                    .into(),
                source_name: p.name().to_string(),
                source_description: description.clone(),
                structure: target
                    .shown
                    .iter()
                    .map(|(b, _)| (*b, p.0.text(b.key()).to_string()))
                    .collect(),
                name: p.name().to_string(),
                description,
            }
        })
        .collect()
}

/// Sets every row's name to the next free number in its target structure, in row order
/// (PAGE-019 "Automatic page name").
pub fn automatic_names(doc: &Document, rows: &mut [CopyRow], st: &PageStructure) {
    let mut taken: HashSet<String> = HashSet::new();
    for r in rows.iter_mut() {
        let prefix = prefix_of(&r.structure, st);
        let mut name = page::suggest_name(doc, &r.structure, None, page::SubpageStyle::None, st);
        // Pages pasted in the same step are not in the document yet.
        while taken.contains(&format!("{prefix}/{name}")) {
            name = (name.parse::<u64>().unwrap_or(0) + 1).to_string();
            while find_by_full_name(doc, &format!("{prefix}/{name}"), None, st).is_some() {
                name = (name.parse::<u64>().unwrap_or(0) + 1).to_string();
            }
        }
        taken.insert(format!("{prefix}/{name}"));
        r.name = name;
    }
}

fn prefix_of(structure: &[(Block, String)], st: &PageStructure) -> String {
    st.syntax.format_blocks(st.identifying.iter().map(|b| {
        (
            *b,
            structure
                .iter()
                .find(|(x, _)| x == b)
                .map_or("", |(_, v)| v.trim()),
        )
    }))
}

/// Full names of the rows' target pages that exist in `doc` (to preselect Overwrite).
pub fn existing_targets(doc: &Document, rows: &[CopyRow], st: &PageStructure) -> Vec<String> {
    rows.iter()
        .map(|r| format!("{}/{}", prefix_of(&r.structure, st), r.name.trim()))
        .filter(|full| find_by_full_name(doc, full, None, st).is_some())
        .collect()
}

/// The pages of `doc` that have the rows' full names.
pub fn existing_pages(doc: &Document, rows: &[CopyRow], st: &PageStructure) -> Vec<ObjectId> {
    rows.iter()
        .map(|r| format!("{}/{}", prefix_of(&r.structure, st), r.name.trim()))
        .filter_map(|full| find_by_full_name(doc, &full, None, st))
        .collect()
}

/// Who pastes and when.
#[derive(Debug, Clone, Copy)]
pub struct Stamp<'a> {
    pub creator: &'a str,
    pub now: i64,
    /// Language the target descriptions were edited in.
    pub lang: &'a Lang,
}

/// The changes that paste `copies` as described by `rows` under `project` (PAGE-017 to
/// PAGE-019): fresh ids, target name and structure (checked like a new page), description
/// in the editing language, new identifiers registered (PDAT-005). With `overwrite`,
/// existing pages of the same full name are deleted first; without it they are refused.
/// Returns the new page ids, the changes and the copied components' DTs by the copies' ids,
/// to complete them on their new pages after the changes (ADR-0022), which drops the
/// structure blocks the project does not use (PRJ-034, ADR-0023).
pub fn paste_pages(
    doc: &Document,
    project: ObjectId,
    copies: &[PageCopy],
    rows: &[CopyRow],
    overwrite: bool,
    st: &PageStructure,
    stamp: Stamp<'_>,
) -> Result<(Vec<ObjectId>, Vec<Change>, crate::adoption::Snapshot), PageError> {
    let mut all_ids: HashMap<ObjectId, ObjectId> = HashMap::new();
    let mut noted = crate::adoption::Snapshot::default();
    let mut inserts = Vec::new();
    let mut new_ids = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut replaced = Vec::new();
    let mut identifiers: Vec<(Block, String)> = Vec::new();
    for (copy, row) in copies.iter().zip(rows) {
        let mut page = copy.objects[0].clone();
        page.id = ObjectId::new();
        page.parent = Some(project);
        crate::protection::strip_for_copy(&mut page);
        let p = &mut page.props;
        // A copied report page belongs to no report: updating the original's leaves it.
        p.remove(crate::report::PAGE_BLOCK_KEY, 0);
        p.insert_raw("page_name", 0, Value::Text(page::page_name(&row.name, st)?));
        // Blocks not shown in the target are dropped (PRJ-034).
        for b in PAGE_BLOCKS {
            p.remove(b.key(), 0);
        }
        for (b, v) in &row.structure {
            let v = page::page_identifier(*b, v, &st.syntax)?;
            if !v.is_empty() {
                p.insert_raw(b.key(), 0, Value::Text(v.clone()));
                identifiers.push((*b, v));
            }
        }
        let mut description = p
            .get("page_description", 0)
            .and_then(Value::as_ml)
            .cloned()
            .unwrap_or_else(MlText::new);
        description.set(stamp.lang.clone(), row.description.trim());
        if description.is_empty() {
            p.remove("page_description", 0);
        } else {
            p.insert_raw("page_description", 0, Value::MlText(description));
        }
        for (key, v) in [
            ("creator", Value::Text(stamp.creator.into())),
            ("creation_date", Value::DateTime(stamp.now)),
            ("modification_date_automatic", Value::DateTime(stamp.now)),
            (
                "last_editor_sign_in_name",
                Value::Text(stamp.creator.into()),
            ),
        ] {
            p.insert_raw(key, 0, v);
        }
        let full = PageRef(&page).full_name(st);
        if !seen.insert(full.clone()) {
            return Err(PageError::Duplicate(full));
        }
        if let Some(existing) = find_by_full_name(doc, &full, None, st) {
            if !overwrite {
                return Err(PageError::Duplicate(full));
            }
            replaced.push(existing);
        }
        // Fresh ids for everything on the page; parents follow.
        let ids: HashMap<ObjectId, ObjectId> = copy.objects[1..]
            .iter()
            .map(|o| (o.id, ObjectId::new()))
            .chain([(copy.objects[0].id, page.id)])
            .collect();
        // RPT-017: the page's embedded reports become the copy's, with their objects.
        let blocks: HashMap<String, ObjectId> = copy
            .embedded
            .iter()
            .map(|b| (b.id.to_string(), ObjectId::new()))
            .collect();
        let new_page = page.id;
        new_ids.push(page.id);
        inserts.push(Change::Insert(page));
        for b in &copy.embedded {
            let mut block = b.clone();
            block.id = blocks[&b.id.to_string()];
            block.parent = Some(project);
            block.props.insert_raw(
                crate::report::EMBEDDED_PAGE_KEY,
                0,
                Value::Text(new_page.to_string()),
            );
            inserts.push(Change::Insert(block));
        }
        for o in &copy.objects[1..] {
            let mut obj = o.clone();
            obj.id = ids[&o.id];
            obj.parent = o.parent.map(|p| ids.get(&p).copied().unwrap_or(p));
            crate::protection::strip_for_copy(&mut obj);
            if let Some(b) = blocks.get(o.text(crate::report::EMBEDDED_BLOCK_KEY)) {
                obj.props.insert_raw(
                    crate::report::EMBEDDED_BLOCK_KEY,
                    0,
                    Value::Text(b.to_string()),
                );
            }
            inserts.push(Change::Insert(obj));
        }
        noted.extend(copy.dts.clone());
        all_ids.extend(ids);
    }
    let mut changes = if replaced.is_empty() {
        Vec::new()
    } else {
        delete_pages(doc, &replaced)?
    };
    // ADR-0087, ADR-0088: what macro boxes and placeholder objects name by id follows the
    // copies; a placeholder's project stays.
    for c in &mut inserts {
        if let Change::Insert(o) = c {
            crate::macro_box::remap_members(o, &all_ids);
            crate::multi_line::remap_pairs(o, &all_ids);
            if crate::placeholder::is(o) {
                let data = crate::placeholder::Data::of(o).remapped(&all_ids, |id| id == project);
                o.props
                    .insert_raw(crate::placeholder::DATA_KEY, 0, Value::Text(data.to_text()));
            }
        }
    }
    changes.extend(inserts);
    let values: Vec<(Block, &str)> = identifiers.iter().map(|(b, v)| (*b, v.as_str())).collect();
    changes.extend(identifier_db::register(doc, project, &values, st.placement));
    Ok((new_ids, changes, noted.for_copies(&all_ids)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::identifier::{BlockState, Syntax};
    use crate::page::{NewPage, PageScheme, create_page};
    use crate::props::{PropertyRegistry, class};

    fn session() -> (Session, ObjectId) {
        let mut s = Session::new(Document::new(), PropertyRegistry::builtin());
        let proj = Object::new(class::PROJECT);
        let id = proj.id;
        s.commit_system("init", vec![Change::Insert(proj)]).unwrap();
        (s, id)
    }

    fn two_levels() -> PageStructure {
        PageStructure::new(
            &PageScheme::identifying(&[Block::FunctionDesignation, Block::LocationDesignation]),
            Syntax::default(),
        )
    }

    fn add(
        s: &mut Session,
        proj: ObjectId,
        name: &str,
        fd: &str,
        ld: &str,
        st: &PageStructure,
    ) -> ObjectId {
        let spec = NewPage {
            name: name.into(),
            page_type: crate::PageType::SchematicMultiLine,
            description: Some((Lang::new("en"), format!("Page {name}"))),
            structure: vec![
                (Block::FunctionDesignation, fd.into()),
                (Block::LocationDesignation, ld.into()),
            ],
            grid_mm: None,
            plot_frame: None,
            document: None,
            creator: "anna".into(),
            now: 1,
        };
        let (id, ch) = create_page(&s.doc, proj, &spec, st).unwrap();
        s.commit("page", ch).unwrap();
        // Something placed on the page, and something placed on that.
        let mut a = Object::new("symbol");
        a.parent = Some(id);
        let mut b = Object::new("text");
        b.parent = Some(a.id);
        s.commit_system("content", vec![Change::Insert(a), Change::Insert(b)])
            .unwrap();
        id
    }

    fn stamp(lang: &Lang) -> Stamp<'_> {
        Stamp {
            creator: "ben",
            now: 9,
            lang,
        }
    }

    fn names(s: &Session, st: &PageStructure) -> Vec<String> {
        page::pages(&s.doc, st)
            .iter()
            .map(|p| p.full_name(st))
            .collect()
    }

    #[test]
    fn copy_within_a_project_with_a_new_name() {
        // PAGE-017 acceptance: copy page 3, paste, change the name to 30; the copy appears as
        // page 30 with its content under fresh ids.
        let (mut s, proj) = session();
        let st = two_levels();
        let en = Lang::new("en");
        let three = add(&mut s, proj, "3", "A1", "K1", &st);
        let copies = copy_pages(&s.doc, &[three], &st, &Default::default());
        assert_eq!(copies[0].objects.len(), 3, "page, symbol and its text");
        let mut rows = copy_rows(&copies, &st, &en, &en);
        assert_eq!(rows[0].name, "3");
        assert_eq!(
            paste_pages(&s.doc, proj, &copies, &rows, false, &st, stamp(&en)).unwrap_err(),
            PageError::Duplicate("=A1+K1/3".into()),
            "same name without overwrite"
        );
        rows[0].name = "30".into();
        let (ids, ch, _) =
            paste_pages(&s.doc, proj, &copies, &rows, false, &st, stamp(&en)).unwrap();
        s.commit("paste", ch).unwrap();
        assert_eq!(names(&s, &st), ["=A1+K1/3", "=A1+K1/30"]);
        let copy = s.doc.get(ids[0]).unwrap();
        assert_ne!(copy.id, three);
        assert_eq!(copy.text("creator"), "ben");
        assert_eq!(PageRef(copy).description(&en, &en), "Page 3");
        let on_copy: Vec<&Object> = s.doc.iter().filter(|o| o.parent == Some(copy.id)).collect();
        assert_eq!(on_copy.len(), 1);
        assert_eq!(
            s.doc
                .iter()
                .filter(|o| o.parent == Some(on_copy[0].id))
                .count(),
            1,
            "nested content follows its fresh parent"
        );
    }

    #[test]
    fn pasting_into_a_smaller_structure_drops_missing_blocks() {
        // PAGE-019/PRJ-034 acceptance: a page from a two-level project pasted into a
        // one-level one loses the missing identifier; a describing block keeps its value.
        let (mut source, sp) = session();
        let st2 = two_levels();
        let en = Lang::new("en");
        let page = add(&mut source, sp, "1", "A1", "K1", &st2);
        let copies = copy_pages(&source.doc, &[page], &st2, &Default::default());
        let (mut target, tp) = session();
        let one = PageStructure::new(
            &PageScheme::identifying(&[Block::FunctionDesignation]),
            Syntax::default(),
        );
        let rows = copy_rows(&copies, &one, &en, &en);
        assert_eq!(
            rows[0].structure,
            [(Block::FunctionDesignation, "A1".to_string())]
        );
        let (ids, ch, _) =
            paste_pages(&target.doc, tp, &copies, &rows, false, &one, stamp(&en)).unwrap();
        target.commit("paste", ch).unwrap();
        let p = target.doc.get(ids[0]).unwrap();
        assert_eq!(p.text("location_designation"), "", "not available: dropped");
        assert_eq!(
            identifier_db::identifiers(&target.doc, Block::FunctionDesignation)
                .iter()
                .map(|i| i.identifier())
                .collect::<Vec<_>>(),
            ["A1"],
            "identifiers registered in the target"
        );
        let mut scheme = PageScheme::identifying(&[Block::FunctionDesignation]);
        for (b, s) in scheme.blocks.iter_mut() {
            if *b == Block::LocationDesignation {
                *s = BlockState::Describing;
            }
        }
        let describing = PageStructure::new(&scheme, Syntax::default());
        let rows = copy_rows(&copies, &describing, &en, &en);
        let mut rows2 = rows.clone();
        rows2[0].name = "2".into();
        let (ids, ch, _) = paste_pages(
            &target.doc,
            tp,
            &copies,
            &rows2,
            false,
            &describing,
            stamp(&en),
        )
        .unwrap();
        target.commit("paste", ch).unwrap();
        assert_eq!(
            target.doc.get(ids[0]).unwrap().text("location_designation"),
            "K1",
            "describing: kept"
        );
    }

    #[test]
    fn pasted_components_keep_their_displayed_dt_on_their_new_page() {
        // PAGE-019 DT tab, PRJ-034, ADR-0022: on page =A1+K1/1, -K1 and +L9-M1 (its own
        // location). Pasted as =A2/1 into a project without locations, the first edited to
        // -K5 on the DT tab: =A2-K5 and =A2-M1; the tag as displayed stays, the location
        // goes.
        let (mut source, sp) = session();
        let st2 = two_levels();
        let en = Lang::new("en");
        let page = add(&mut source, sp, "1", "A1", "K1", &st2);
        let component = |s: &mut Session, ld: &str, dt: &str| {
            let mut o = Object::new(crate::function::CLASS);
            o.parent = Some(page);
            o.props.insert_raw(
                crate::graphics::GEOMETRY_KEY,
                0,
                Value::Shape(seized_geom::Shape::Point {
                    at: seized_geom::pt(0.0, 0.0),
                }),
            );
            for (b, v) in [
                (Block::FunctionDesignation, "A1"),
                (Block::LocationDesignation, ld),
                (Block::Device, dt),
            ] {
                o.props.insert_raw(b.key(), 0, Value::Text(v.into()));
            }
            let id = o.id;
            s.commit("component", vec![Change::Insert(o)]).unwrap();
            id
        };
        let (k1, m1) = (
            component(&mut source, "K1", "K1"),
            component(&mut source, "L9", "M1"),
        );
        let c = crate::device_tag::Completion::default();
        let mut copies = copy_pages(&source.doc, &[page], &st2, &c);
        let mut dts = dt_rows(&copies, &st2);
        assert_eq!(
            dts.iter()
                .map(|r| (r.id, r.source.as_str()))
                .collect::<Vec<_>>(),
            [(m1, "+L9-M1"), (k1, "-K1")]
        );
        assert_eq!(dts[0].page_name, "=A1+K1/1");
        dts[1].target = "-K5".into();
        apply_dt_rows(&mut copies, &dts);
        let (mut target, tp) = session();
        let one = PageStructure::new(
            &PageScheme::identifying(&[Block::FunctionDesignation]),
            Syntax::default(),
        );
        let mut rows = copy_rows(&copies, &one, &en, &en);
        rows[0].structure[0].1 = "A2".into();
        let (ids, ch, note) =
            paste_pages(&target.doc, tp, &copies, &rows, false, &one, stamp(&en)).unwrap();
        // The target's devices have no locations either (ADR-0023).
        let mut target_c = c.clone();
        for cat in crate::device_structure::DeviceCategory::ALL {
            target_c.structures.set(
                cat,
                crate::device_structure::DeviceScheme::identifying(&[Block::FunctionDesignation]),
            );
        }
        target
            .commit_edit_then(
                "paste",
                crate::command::Edit {
                    user: ch,
                    system: Vec::new(),
                },
                |doc| crate::adoption::refresh(doc, &note, &target_c),
            )
            .unwrap();
        let mut got: Vec<(String, String, String)> = target
            .doc
            .children(ids[0])
            .filter(|o| o.class == crate::function::CLASS)
            .map(|o| {
                let t = |b: Block| o.text(b.key()).to_string();
                (
                    t(Block::FunctionDesignation),
                    t(Block::LocationDesignation),
                    t(Block::Device),
                )
            })
            .collect();
        got.sort();
        assert_eq!(
            got,
            [
                ("A2".into(), String::new(), "K5".into()),
                ("A2".into(), String::new(), "M1".into())
            ]
        );
    }

    #[test]
    fn overwrite_and_automatic_names() {
        let (mut s, proj) = session();
        let st = two_levels();
        let en = Lang::new("en");
        let a = add(&mut s, proj, "1", "A1", "", &st);
        add(&mut s, proj, "2", "A1", "", &st);
        let copies = copy_pages(&s.doc, &[a], &st, &Default::default());
        let rows = copy_rows(&copies, &st, &en, &en);
        assert_eq!(existing_targets(&s.doc, &rows, &st), ["=A1/1"]);
        let (_, ch, _) = paste_pages(&s.doc, proj, &copies, &rows, true, &st, stamp(&en)).unwrap();
        s.commit("overwrite", ch).unwrap();
        assert_eq!(names(&s, &st), ["=A1/1", "=A1/2"], "replaced, not added");
        let both = copy_pages(
            &s.doc,
            &page::pages(&s.doc, &st)
                .iter()
                .map(PageRef::id)
                .collect::<Vec<_>>(),
            &st,
            &Default::default(),
        );
        let mut rows = copy_rows(&both, &st, &en, &en);
        automatic_names(&s.doc, &mut rows, &st);
        assert_eq!(
            rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
            ["3", "4"]
        );
        let (_, ch, _) = paste_pages(&s.doc, proj, &both, &rows, false, &st, stamp(&en)).unwrap();
        s.commit("paste", ch).unwrap();
        assert_eq!(names(&s, &st).len(), 4);
    }
}

#[cfg(test)]
mod row_tests {
    use super::*;

    fn row(name: &str, block: Block, v: &str) -> CopyRow {
        CopyRow {
            source_structure: vec![(block, v.into())],
            source_name: name.into(),
            source_description: String::new(),
            structure: vec![(block, v.into())],
            name: name.into(),
            description: String::new(),
        }
    }

    #[test]
    fn rows_are_numbered_and_their_identifiers_replaced_together() {
        // PAGE-019: Number from a start by a step; Edit structures changes one identifier
        // in every row holding it.
        let b = Block::FunctionalAssignment;
        let mut rows = vec![row("1", b, "A1"), row("2", b, "A1"), row("7", b, "A2")];
        number_rows(&mut rows, "S10", 5);
        let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["S10", "S15", "S20"]);
        assert_eq!(
            row_identifiers(&rows),
            [(b, "A1".to_string()), (b, "A2".to_string())]
        );
        replace_identifier(&mut rows, b, "A1", "B1");
        let values: Vec<&str> = rows.iter().map(|r| r.structure[0].1.as_str()).collect();
        assert_eq!(values, ["B1", "B1", "A2"]);
    }
}
